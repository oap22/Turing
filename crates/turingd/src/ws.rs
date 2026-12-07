//! WebSocket hub: monotonic seq numbers, 5000-message replay ring, bounded per-client
//! queues with `sys` coalescing and `resync` fallback, and per-run log/proc subscriptions.

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::mpsc;

pub const SCHEMA_VERSION: u32 = 1;
const REPLAY_RING_CAP: usize = 5000;
const CLIENT_QUEUE_CAP: usize = 256;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    Sub {
        run: String,
        #[serde(default)]
        log: Option<String>,
    },
    Unsub,
    Resume {
        seq: u64,
    },
}

#[derive(Debug, Clone)]
pub enum OutboundFrame {
    Text(Bytes),
}

struct ClientHandle {
    tx: mpsc::Sender<OutboundFrame>,
    sub_run: Option<String>,
    sub_log: Option<String>,
    needs_resync: AtomicBool,
}

pub struct WsHub {
    seq: AtomicU64,
    next_client_id: AtomicU64,
    sub_version: AtomicU64,
    replay: Mutex<VecDeque<(u64, Bytes)>>,
    clients: RwLock<HashMap<u64, Arc<ClientHandle>>>,
}

impl WsHub {
    pub fn new() -> Self {
        Self {
            seq: AtomicU64::new(1),
            next_client_id: AtomicU64::new(1),
            sub_version: AtomicU64::new(1),
            replay: Mutex::new(VecDeque::with_capacity(REPLAY_RING_CAP)),
            clients: RwLock::new(HashMap::new()),
        }
    }

    #[inline]
    pub fn sub_version(&self) -> u64 {
        self.sub_version.load(Ordering::Acquire)
    }

    pub fn current_seq(&self) -> u64 {
        self.seq.load(Ordering::Relaxed)
    }

    pub fn client_count(&self) -> usize {
        self.clients.read().unwrap().len()
    }

    pub fn register(&self) -> (u64, mpsc::Receiver<OutboundFrame>) {
        let id = self.next_client_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel(CLIENT_QUEUE_CAP);
        let handle = Arc::new(ClientHandle {
            tx,
            sub_run: None,
            sub_log: None,
            needs_resync: AtomicBool::new(false),
        });
        self.clients.write().unwrap().insert(id, handle);
        (id, rx)
    }

    pub fn unregister(&self, id: u64) {
        if self.clients.write().unwrap().remove(&id).is_some() {
            self.sub_version.fetch_add(1, Ordering::Release);
        }
    }

    pub fn set_subscription(&self, id: u64, run: Option<String>, log: Option<String>) {
        let mut guard = self.clients.write().unwrap();
        if let Some(old) = guard.get(&id) {
            let updated = Arc::new(ClientHandle {
                tx: old.tx.clone(),
                sub_run: run,
                sub_log: log,
                needs_resync: AtomicBool::new(old.needs_resync.load(Ordering::Relaxed)),
            });
            guard.insert(id, updated);
            self.sub_version.fetch_add(1, Ordering::Release);
        }
    }

    pub fn has_log_subscriber(&self, run_id: &str, log_kind: &str) -> bool {
        let guard = self.clients.read().unwrap();
        guard.values().any(|c| {
            c.sub_run.as_deref() == Some(run_id)
                && (c.sub_log.is_none() || c.sub_log.as_deref() == Some(log_kind))
        })
    }

    pub fn has_any_subscriber(&self) -> bool {
        let guard = self.clients.read().unwrap();
        guard.values().any(|c| c.sub_run.is_some())
    }

    pub fn subscribed_runs(&self) -> Vec<String> {
        let guard = self.clients.read().unwrap();
        let mut out: Vec<String> = guard
            .values()
            .filter_map(|c| c.sub_run.clone())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    pub fn hello_frame(&self) -> Bytes {
        let seq = self.current_seq();
        let s = serde_json::json!({
            "t": "hello",
            "v": SCHEMA_VERSION,
            "seq": seq,
            "srv_ms": now_ms(),
        })
        .to_string();
        Bytes::from(s)
    }

    /// Replay missed messages since `from_seq`, or return `None` if too far behind (`resync`).
    pub fn replay_since(&self, from_seq: u64) -> Option<Vec<Bytes>> {
        let cur = self.current_seq();
        if from_seq >= cur {
            return Some(Vec::new());
        }
        let ring = self.replay.lock().unwrap();
        let oldest = ring.front().map(|(s, _)| *s)?;
        if from_seq + 1 < oldest {
            return None;
        }
        let frames: Vec<Bytes> = ring
            .iter()
            .filter(|(s, _)| *s > from_seq)
            .map(|(_, b)| b.clone())
            .collect();
        Some(frames)
    }

    pub fn resync_frame(&self) -> Bytes {
        Bytes::from(
            serde_json::json!({
                "t": "resync",
                "seq": self.current_seq(),
                "srv_ms": now_ms(),
            })
            .to_string(),
        )
    }

    /// Broadcast a global delta (`sys`, `run`, `batch`, `pt`, `clip`, `ev`) with a new seq.
    pub fn broadcast(&self, msg_type: &str, payload: &impl Serialize) -> u64 {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed) + 1;
        let Ok(raw) = serde_json::to_string(payload) else {
            return seq;
        };
        let bytes = wrap_ws_envelope(msg_type, seq, &raw);

        // Record in replay ring
        {
            let mut ring = self.replay.lock().unwrap();
            if ring.len() >= REPLAY_RING_CAP {
                ring.pop_front();
            }
            ring.push_back((seq, bytes.clone()));
        }

        // Fan out to all clients with bounded queue backpressure
        let is_sys = msg_type == "sys";
        let guard = self.clients.read().unwrap();
        if guard.is_empty() {
            return seq;
        }
        for client in guard.values() {
            if client.needs_resync.load(Ordering::Relaxed) {
                continue;
            }
            match client.tx.try_send(OutboundFrame::Text(bytes.clone())) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(_)) => {
                    if is_sys {
                        // Coalesce/drop transient 1 Hz sys tick when client is momentarily behind
                    } else {
                        client.needs_resync.store(true, Ordering::Relaxed);
                        let _ = client.tx.try_send(OutboundFrame::Text(self.resync_frame()));
                    }
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {}
            }
        }
        seq
    }

    /// Send a run-scoped message (`log` or `proc`) only to clients subscribed to `run_id`.
    pub fn send_to_subscribers(
        &self,
        run_id: &str,
        log_filter: Option<&str>,
        msg_type: &str,
        payload: &impl Serialize,
    ) {
        let guard = self.clients.read().unwrap();
        if guard.is_empty() {
            return;
        }
        let mut bytes: Option<Bytes> = None;
        for c in guard.values() {
            if c.sub_run.as_deref() == Some(run_id)
                && (log_filter.is_none()
                    || c.sub_log.is_none()
                    || c.sub_log.as_deref() == log_filter)
            {
                let b = bytes.get_or_insert_with(|| {
                    let seq = self.current_seq();
                    let raw = serde_json::to_string(payload).unwrap_or_else(|_| "{}".into());
                    wrap_ws_envelope(msg_type, seq, &raw)
                });
                let _ = c.tx.try_send(OutboundFrame::Text(b.clone()));
            }
        }
    }
}

/// Fast zero-DOM JSON envelope injection: turns `{"a":1}` into `{"t":"...","seq":N,"srv_ms":M,"a":1}`.
fn wrap_ws_envelope(msg_type: &str, seq: u64, raw: &str) -> Bytes {
    let ms = now_ms();
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('{') {
        if rest == "}" {
            Bytes::from(format!("{{\"t\":\"{msg_type}\",\"seq\":{seq},\"srv_ms\":{ms}}}"))
        } else {
            let mut s = String::with_capacity(trimmed.len() + 48);
            use std::fmt::Write;
            let _ = write!(s, "{{\"t\":\"{msg_type}\",\"seq\":{seq},\"srv_ms\":{ms},{rest}");
            Bytes::from(s)
        }
    } else {
        Bytes::from(format!(
            "{{\"t\":\"{msg_type}\",\"seq\":{seq},\"srv_ms\":{ms},\"d\":{trimmed}}}"
        ))
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
