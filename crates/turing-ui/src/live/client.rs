//! The live connection to `turingd` (docs/design/CLIENT-API.md §1), on Zed's stack:
//! `http_client` + `reqwest_client` for HTTP, `async-tungstenite` for `/ws`, both on
//! the Tokio runtime that `gpui_tokio` owns.
//!
//! Flow: fetch `/api/snapshot`, then listen on `/ws`. After a drop, reconnect with
//! `{"t":"resume","seq":n}`; fetch the snapshot again only when the server answers
//! `resync`. Chart data is fetched per run when a pane asks for it (`want_series`), and
//! loaded ahead after each snapshot for the runs a Chart is likely to show (`PREFETCH_CAP`),
//! so a Chart usually opens from data already here.

use super::model::{Applied, Model, RunId};
use super::series_bin::RunSeries;
use anyhow::Context as _;
use futures::{AsyncReadExt, SinkExt, StreamExt, channel::mpsc};
use gpui::{App, AppContext, AsyncApp, Context, Entity, WeakEntity};
use http_client::{AsyncBody, HttpClient};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

/// Runs whose chart data is loaded ahead after a snapshot (about 110 KB each), and how
/// many of those fetches run at once, so a pane's own request is not stuck behind them.
pub const PREFETCH_CAP: usize = 120;
pub const PREFETCH_PARALLEL: usize = 4;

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
    pub(crate) base: String,
    pub(crate) http: Arc<dyn HttpClient>,
    /// Runs whose series is loaded or on its way.
    asked: HashSet<RunId>,
    /// Counts snapshots, so chart data fetched for an older one is dropped.
    snap_no: u64,
    /// Runs to load ahead, and how many of those fetches are running.
    queue: VecDeque<RunId>,
    in_flight: usize,
    /// Load-ahead runs already retried once after a failure.
    retried: HashSet<RunId>,
}

/// A series fetch that has not finished by then fails, so a stalled request does not hold
/// a load-ahead slot forever (the HTTP client has no read timeout of its own).
const FETCH_TIMEOUT: Duration = Duration::from_secs(20);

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
            Self::empty(base,http)
        })
    }

    fn empty(base: String, http: Arc<dyn HttpClient>) -> Self {
        Self { model: Model::default(), status: Status::Connecting, base, http, asked: HashSet::new(), snap_no: 0, queue: VecDeque::new(), in_flight: 0, retried: HashSet::new() }
    }

    #[cfg(all(feature="shot",target_os="macos"))]
    pub fn preview(cx: &mut App) -> Entity<Self> {
        cx.new(|_| {
            let mut live=Self::empty(DEFAULT_URL.into(),Arc::new(reqwest_client::ReqwestClient::user_agent("preview").unwrap()));
            live.model=Model::from_snapshot(include_bytes!("../../fixtures/snapshot.json")).unwrap();
            live.status=Status::Live;
            live
        })
    }

    /// Drop all chart data and the record of what was asked; fetches in flight are ignored.
    /// The bench uses it to open a Chart cold.
    pub fn forget_series(&mut self) {
        self.model.forget_series();
        self.asked.clear();
        self.retried.clear();
        self.queue.clear();
        self.in_flight = 0;
        self.snap_no += 1;
    }

    /// A new snapshot replaced the model: start loading chart data ahead.
    fn after_snapshot(&mut self, cx: &mut Context<Self>) {
        self.asked.clear();
        self.retried.clear();
        self.in_flight = 0;
        self.snap_no += 1;
        self.queue = super::view::prefetch_order(&self.model, PREFETCH_CAP).into();
        self.pump(cx);
    }

    /// Start queued fetches up to `PREFETCH_PARALLEL`.
    fn pump(&mut self, cx: &mut Context<Self>) {
        while self.in_flight < PREFETCH_PARALLEL {
            let Some(id) = self.queue.pop_front() else { break };
            if !self.asked.contains(&id) {
                self.in_flight += 1;
                self.fetch(id, true, cx);
            }
        }
    }

    /// Ask for one run's chart data. Fetched once per snapshot; live `pt` messages keep it
    /// current. Cheap to call on every frame.
    pub fn want_series(&mut self, id: &RunId, cx: &mut Context<Self>) {
        self.model.show(id);
        if self.asked.contains(id) {
            return;
        }
        self.fetch(id.clone(), false, cx);
    }

    /// Fetch one run's series. `ahead`: a prefetch, counted in `in_flight`.
    fn fetch(&mut self, id: RunId, ahead: bool, cx: &mut Context<Self>) {
        self.asked.insert(id.clone());
        self.model.want(&id);
        let url = format!("{}/api/runs/{}/series.bin", self.base, encode(&id.0));
        let http = self.http.clone();
        let snap_no = self.snap_no;
        cx.spawn(async move |this, cx| {
            // Decode off the main thread: a frame must not wait for it (DESIGN C11).
            let timeout = cx.background_executor().timer(FETCH_TIMEOUT);
            let fetched = {
                let fetch = get(&http, &url);
                futures::pin_mut!(fetch);
                match futures::future::select(fetch, timeout).await {
                    futures::future::Either::Left((r, _)) => r,
                    futures::future::Either::Right(_) => Err(anyhow::anyhow!("GET {url}: no answer in {FETCH_TIMEOUT:?}")),
                }
            };
            let got = match fetched {
                Ok(b) => cx.background_executor().spawn(async move { RunSeries::decode(&b) }).await,
                Err(e) => Err(e),
            };
            let failed = this
                .update(cx, |live, cx| {
                    if live.snap_no != snap_no {
                        return false; // a newer snapshot replaced the model; the panes ask again
                    }
                    if ahead {
                        live.in_flight = live.in_flight.saturating_sub(1);
                        live.pump(cx);
                    }
                    match got {
                        Ok(s) => {
                            live.model.insert_series(id.clone(), s);
                            if live.model.is_shown(&id) {
                                cx.notify();
                            }
                            false
                        }
                        Err(e) => {
                            log::warn!("series for {}: {e:#}", id.0);
                            true
                        }
                    }
                })
                .unwrap_or(false);
            // Ask again in 5 s: a pane asks on its next frame; a load-ahead run goes back
            // in the queue once.
            if failed {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                this.update(cx, |live, cx| {
                    if live.snap_no == snap_no {
                        live.asked.remove(&id);
                        if ahead && live.retried.insert(id.clone()) {
                            live.queue.push_back(id.clone());
                            live.pump(cx);
                        }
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
                        l.model = fresh;
                        l.after_snapshot(cx);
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
