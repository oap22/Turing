//! The live connection to `turingd` (docs/design/CLIENT-API.md §1), on Zed's stack:
//! `http_client` + `reqwest_client` for HTTP, `async-tungstenite` for `/ws`, both on
//! the Tokio runtime that `gpui_tokio` owns.
//!
//! Flow: fetch `/api/snapshot`, then listen on `/ws`. After a drop, reconnect with
//! `{"t":"resume","seq":n}`; fetch the snapshot again only when the server answers
//! `resync`. Chart data is fetched per run when a pane asks for it (`want_series`).

use super::model::{Applied, Model, RunId};
use super::series_bin::RunSeries;
use anyhow::Context as _;
use futures::{AsyncReadExt, SinkExt, StreamExt, channel::mpsc};
use gpui::{App, AppContext, AsyncApp, Context, Entity, WeakEntity};
use http_client::{AsyncBody, HttpClient};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

/// Where `turingd` listens. `TURING_TURINGD_URL` overrides it.
pub const DEFAULT_URL: &str = "http://cthulhu-wsl:7878";

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Connecting,
    Live,
    /// Not reachable; the text says why. The client keeps retrying.
    Offline(String),
}

pub struct Live {
    pub model: Model,
    pub status: Status,
    base: String,
    http: Arc<dyn HttpClient>,
    /// Runs whose series is loaded or on its way.
    asked: HashSet<RunId>,
    /// Counts snapshots, so chart data fetched for an older one is dropped.
    snap_no: u64,
}

impl Live {
    /// Start the connection. Call once, from the app's setup.
    pub fn start(cx: &mut App) -> Entity<Self> {
        let base = std::env::var("TURING_TURINGD_URL").unwrap_or_else(|_| DEFAULT_URL.into());
        gpui_tokio::init(cx);
        let http: Arc<dyn HttpClient> = Arc::new(reqwest_client::ReqwestClient::user_agent("turing-ui").expect("HTTP client"));
        Self::start_at(base, http, cx)
    }

    /// Connect to the `turingd` at `base` (`http://host:7878`). One per host; the
    /// registry in `hosts.rs` calls it. `gpui_tokio::init(cx)` must have run once.
    pub fn start_at(base: String, http: Arc<dyn HttpClient>, cx: &mut App) -> Entity<Self> {
        cx.new(|cx: &mut Context<Self>| {
            cx.spawn(async move |this, cx| run(this, cx).await).detach();
            Self { model: Model::default(), status: Status::Connecting, base, http, asked: HashSet::new(), snap_no: 0 }
        })
    }

    /// Drop all chart data and the record of what was asked; fetches in flight are ignored.
    /// The bench uses it to open a Chart cold.
    pub fn forget_series(&mut self) {
        self.model.forget_series();
        self.asked.clear();
        self.snap_no += 1;
    }

    /// Ask for one run's chart data. Fetched once per snapshot; live `pt` messages keep it
    /// current. Cheap to call on every frame.
    pub fn want_series(&mut self, id: &RunId, cx: &mut Context<Self>) {
        if !self.asked.insert(id.clone()) {
            return;
        }
        self.model.want(id);
        let url = format!("{}/api/runs/{}/series.bin", self.base, encode(&id.0));
        let http = self.http.clone();
        let id = id.clone();
        let snap_no = self.snap_no;
        cx.spawn(async move |this, cx| {
            let got = get(&http, &url).await.and_then(|b| RunSeries::decode(&b));
            let failed = this
                .update(cx, |live, cx| {
                    if live.snap_no != snap_no {
                        return false; // a newer snapshot replaced the model; the panes ask again
                    }
                    match got {
                        Ok(s) => {
                            live.model.insert_series(id.clone(), s);
                            cx.notify();
                            false
                        }
                        Err(e) => {
                            log::warn!("series for {}: {e:#}", id.0);
                            true
                        }
                    }
                })
                .unwrap_or(false);
            // Let the panes ask again in 5 s (they ask on every frame, so not sooner).
            if failed {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                this.update(cx, |live, cx| {
                    if live.snap_no == snap_no {
                        live.asked.remove(&id);
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }
}

async fn run(this: WeakEntity<Live>, cx: &mut AsyncApp) {
    let Ok((base, http)) = this.read_with(cx, |l, _| (l.base.clone(), l.http.clone())) else { return };
    let ws_url = format!("{}/ws", base.replacen("http", "ws", 1));
    let mut need_snapshot = true;
    loop {
        if need_snapshot {
            match get(&http, &format!("{base}/api/snapshot")).await.and_then(|b| Model::from_snapshot(&b)) {
                Ok(mut fresh) => {
                    let alive = this.update(cx, |l, cx| {
                        // Keep the loaded series: `pt` will continue them. After a resync they may
                        // miss points, so drop them and let the panes ask again.
                        fresh.series.clear();
                        l.asked.clear();
                        l.snap_no += 1;
                        l.model = fresh;
                        l.status = Status::Live;
                        cx.notify();
                    });
                    if alive.is_err() {
                        return;
                    }
                    need_snapshot = false;
                }
                Err(e) => {
                    if set_status(&this, cx, Status::Offline(format!("{e:#}"))).is_err() {
                        return;
                    }
                    cx.background_executor().timer(Duration::from_secs(3)).await;
                    continue;
                }
            }
        }

        let Ok(seq) = this.read_with(cx, |l, _| l.model.seq) else { return };
        let (tx, mut rx) = mpsc::unbounded::<String>();
        let url = ws_url.clone();
        let socket = gpui_tokio::Tokio::spawn(cx, listen(url, seq, tx));
        // Apply everything that has arrived, then redraw once.
        while let Some(first) = rx.next().await {
            let mut batch = vec![first];
            while let Ok(Some(m)) = rx.try_next() {
                batch.push(m);
            }
            let Ok(resync) = this.update(cx, |l, cx| {
                let mut changed = false;
                for m in &batch {
                    match l.model.apply(m) {
                        Applied::Changed => changed = true,
                        Applied::Resync => return true,
                        Applied::Nothing => {}
                    }
                }
                // Data is flowing again: clear "reconnecting" (a resume needs no new snapshot).
                if l.status != Status::Live {
                    l.status = Status::Live;
                    changed = true;
                }
                if changed {
                    cx.notify();
                }
                false
            }) else {
                return;
            };
            if resync {
                need_snapshot = true;
                break;
            }
        }
        drop(socket);
        let why = "connection to turingd closed; reconnecting".to_string();
        if set_status(&this, cx, Status::Offline(why)).is_err() {
            return;
        }
        cx.background_executor().timer(Duration::from_secs(1)).await;
    }
}

/// Runs on Tokio: connect, resume from `seq`, and forward each text message.
async fn listen(url: String, seq: u64, tx: mpsc::UnboundedSender<String>) {
    use async_tungstenite::tungstenite::Message;
    let Ok((mut ws, _)) = async_tungstenite::tokio::connect_async(url.as_str()).await else { return };
    if seq > 0 && ws.send(Message::text(format!(r#"{{"t":"resume","seq":{seq}}}"#))).await.is_err() {
        return;
    }
    while let Some(Ok(msg)) = ws.next().await {
        match msg {
            Message::Text(t) => {
                if tx.unbounded_send(t.to_string()).is_err() {
                    return;
                }
            }
            Message::Close(_) => return,
            _ => {}
        }
    }
}

fn set_status(this: &WeakEntity<Live>, cx: &mut AsyncApp, s: Status) -> anyhow::Result<()> {
    this.update(cx, |l, cx| {
        if l.status != s {
            l.status = s;
            cx.notify();
        }
    })
}

async fn get(http: &Arc<dyn HttpClient>, url: &str) -> anyhow::Result<Vec<u8>> {
    let mut resp = http.get(url, AsyncBody::empty(), false).await.with_context(|| format!("GET {url}"))?;
    anyhow::ensure!(resp.status().is_success(), "GET {url}: HTTP {}", resp.status());
    let mut body = Vec::new();
    resp.body_mut().read_to_end(&mut body).await?;
    Ok(body)
}

/// Percent-encode a run id for a URL path segment (`~` and `.` stay as they are).
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
