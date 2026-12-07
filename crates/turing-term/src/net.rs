//! Client side of the turingd connection, with an artificial latency knob.
//!
//! `delay_ms` is added round-trip time: half is added to each direction, so
//! a key's echo comes back `delay_ms` later than it would on plain localhost.
//! It can be changed live (it applies to messages queued after the change).

use std::collections::VecDeque;
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::proto;

pub enum Incoming {
    Frame(u8, Vec<u8>),
    Disconnected,
    Connected,
}

pub struct Net {
    pub delay_ms: Arc<AtomicU64>,
    inbox: Arc<Mutex<VecDeque<(Instant, Incoming)>>>,
    out_tx: Arc<Mutex<Option<Sender<(Instant, Vec<u8>)>>>>,
    pub connected: Arc<AtomicBool>,
}

impl Net {
    /// Connects in the background and keeps reconnecting (with `resume` = the
    /// last seq the client has) if the daemon goes away. `wake` is called
    /// whenever something lands in the inbox.
    pub fn start(
        dir: PathBuf,
        delay_ms: u64,
        size: Arc<Mutex<(u16, u16)>>,
        resume_seq: Arc<Mutex<Option<u64>>>,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Net {
        let net = Net {
            delay_ms: Arc::new(AtomicU64::new(delay_ms)),
            inbox: Arc::new(Mutex::new(VecDeque::new())),
            out_tx: Arc::new(Mutex::new(None)),
            connected: Arc::new(AtomicBool::new(false)),
        };
        let delay = net.delay_ms.clone();
        let inbox = net.inbox.clone();
        let out_tx = net.out_tx.clone();
        let connected = net.connected.clone();
        std::thread::spawn(move || {
            loop {
                let (c, r) = *size.lock().unwrap();
                let resume = *resume_seq.lock().unwrap();
                match proto::connect(&dir, c, r, resume) {
                    Ok(s) => {
                        connected.store(true, Ordering::SeqCst);
                        inbox.lock().unwrap().push_back((Instant::now(), Incoming::Connected));
                        wake();
                        run_conn(s, &delay, &inbox, &out_tx, &*wake);
                        connected.store(false, Ordering::SeqCst);
                        *out_tx.lock().unwrap() = None;
                        let half = Duration::from_millis(delay.load(Ordering::Relaxed) / 2);
                        inbox.lock().unwrap().push_back((Instant::now() + half, Incoming::Disconnected));
                        wake();
                    }
                    Err(_) => {}
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        });
        net
    }

    pub fn send(&self, kind: u8, payload: &[u8]) {
        let half = Duration::from_millis(self.delay_ms.load(Ordering::Relaxed) / 2);
        if let Some(tx) = self.out_tx.lock().unwrap().as_ref() {
            let _ = tx.send((Instant::now() + half, proto::frame(kind, payload)));
        }
    }

    pub fn next_due(&self) -> Option<Instant> {
        self.inbox.lock().unwrap().front().map(|x| x.0)
    }

    /// Pop everything that is due. Returns the time the next item is due.
    pub fn drain_due(&self, out: &mut Vec<Incoming>) -> Option<Instant> {
        let now = Instant::now();
        let mut q = self.inbox.lock().unwrap();
        while let Some((due, _)) = q.front() {
            if *due <= now {
                out.push(q.pop_front().unwrap().1);
            } else {
                return Some(*due);
            }
        }
        None
    }
}

fn run_conn(
    s: TcpStream,
    delay: &Arc<AtomicU64>,
    inbox: &Arc<Mutex<VecDeque<(Instant, Incoming)>>>,
    out_tx: &Arc<Mutex<Option<Sender<(Instant, Vec<u8>)>>>>,
    wake: &(dyn Fn() + Send + Sync),
) {
    let (tx, rx) = mpsc::channel::<(Instant, Vec<u8>)>();
    *out_tx.lock().unwrap() = Some(tx);
    let mut w = s.try_clone().unwrap();
    // writer: holds each frame until it is due (keeps order)
    std::thread::spawn(move || {
        use std::io::Write;
        while let Ok((due, buf)) = rx.recv() {
            let now = Instant::now();
            if due > now {
                std::thread::sleep(due - now);
            }
            if w.write_all(&buf).is_err() {
                return;
            }
        }
    });
    let mut r = s;
    loop {
        match proto::read_frame(&mut r) {
            Ok((k, p)) => {
                let half = Duration::from_millis(delay.load(Ordering::Relaxed) / 2);
                let mut q = inbox.lock().unwrap();
                // keep FIFO order even if the delay was lowered
                let due = (Instant::now() + half).max(q.back().map(|b| b.0).unwrap_or(Instant::now()));
                q.push_back((due, Incoming::Frame(k, p)));
                drop(q);
                wake();
            }
            Err(_) => {
                *out_tx.lock().unwrap() = None;
                return;
            }
        }
    }
}
