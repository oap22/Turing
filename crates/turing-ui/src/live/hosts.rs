//! One live connection per device that runs `turingd` (ADR 0013 decision 4).
//!
//! - `probe`: ask a device for `/api/snapshot` with a short timeout and say whether a
//!   Turing server answered. Behind `HttpClient`, so a test can pass a fake.
//! - `reconcile`: which connections to open and close after a scan. Pure.
//! - `Hosts`: the registry entity. `refresh` scans (Tailscale + `TURING_HOSTS`), probes
//!   every device at once, and keeps one `Live` per server, keyed by `Device::name`.
//! - `check`: `turing-ui --tailnet-check`, the same with no window.

use super::client::{Live, Status};
use super::model::Model;
use super::tailnet::{self, Device};
use futures::AsyncReadExt;
use gpui::{App, AppContext, Context, Entity};
use http_client::{AsyncBody, HttpClient, HttpRequestExt, Request};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// How long a device gets to answer `/api/snapshot` before it counts as "no server".
/// 5 s: a 262 KB snapshot over the tailnet took over 2 s in 1 of 9 runs.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// What a device's snapshot holds, for the picker and the check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub seq: u64,
    pub batches: usize,
    pub runs: usize,
    /// Sum of the batches' `running_count`.
    pub running: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Probe {
    Checking,
    /// Tailscale says the device is offline; it was not asked.
    Offline,
    /// Online, but no Turing server answered on :7878. The text says why.
    NoServer(String),
    /// `turingd` answered with a snapshot.
    Server(Counts),
}

/// GET `<base>/api/snapshot` within `PROBE_TIMEOUT`. Offline devices are not asked.
pub async fn probe(http: &dyn HttpClient, device: &Device) -> Probe {
    if !device.online {
        return Probe::Offline;
    }
    let url = format!("{}/api/snapshot", device.base_url());
    match snapshot(http, &url).await.and_then(|b| Model::from_snapshot(&b)) {
        Ok(m) => Probe::Server(Counts {
            seq: m.seq,
            batches: m.batches.len(),
            runs: m.runs.len(),
            running: m.batches.iter().map(|b| b.running_count).sum(),
        }),
        Err(e) => Probe::NoServer(format!("{e:#}")),
    }
}

async fn snapshot(http: &dyn HttpClient, url: &str) -> anyhow::Result<Vec<u8>> {
    let req = Request::builder().uri(url).timeout(PROBE_TIMEOUT).body(AsyncBody::empty())?;
    let mut resp = http.send(req).await?;
    anyhow::ensure!(resp.status().is_success(), "HTTP {}", resp.status());
    let mut body = Vec::new();
    resp.body_mut().read_to_end(&mut body).await?;
    Ok(body)
}

/// One scanned device and what its probe found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub device: Device,
    pub probe: Probe,
}

/// Connections to open (`name`, `base_url`) and to close (`name`) after a scan.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub start: Vec<(String, String)>,
    pub stop: Vec<String>,
}

/// Open a connection to each new server. Close one when its device left the list or is
/// online with no server. Keep it while the device is offline: `Live` retries by itself
/// and keeps the last data on screen.
pub fn reconcile<'a>(connected: impl IntoIterator<Item = &'a str>, found: &[Host]) -> Plan {
    let connected: Vec<&str> = connected.into_iter().collect();
    let mut plan = Plan::default();
    for h in found {
        let name = h.device.name();
        if matches!(h.probe, Probe::Server(_)) && !connected.contains(&name) {
            plan.start.push((name.to_string(), h.device.base_url()));
        }
    }
    for name in connected {
        match found.iter().find(|h| h.device.name() == name) {
            Some(Host { probe: Probe::NoServer(_), .. }) | None => plan.stop.push(name.to_string()),
            Some(_) => {}
        }
    }
    plan
}

pub struct Hosts {
    /// Every device from the last scan, in `tailnet::devices` order.
    pub hosts: Vec<Host>,
    /// Why the Tailscale CLI gave no list, if it failed.
    pub cli_error: Option<String>,
    pub scanning: bool,
    live: BTreeMap<String, Entity<Live>>,
    http: Arc<dyn HttpClient>,
}

impl Hosts {
    /// Start the registry and its first scan. Call once, from the app's setup.
    pub fn start(cx: &mut App) -> Entity<Self> {
        gpui_tokio::init(cx);
        let http: Arc<dyn HttpClient> = Arc::new(reqwest_client::ReqwestClient::user_agent("turing-ui").expect("HTTP client"));
        Self::with_http(http, cx)
    }

    pub fn with_http(http: Arc<dyn HttpClient>, cx: &mut App) -> Entity<Self> {
        cx.new(|cx: &mut Context<Self>| {
            let mut hosts = Self { hosts: vec![], cli_error: None, scanning: false, live: BTreeMap::new(), http };
            hosts.refresh(cx);
            hosts
        })
    }

    #[cfg(all(feature="shot",target_os="macos"))]
    pub fn preview(live: Entity<Live>,cx:&mut App)->Entity<Self>{
        let devices=tailnet::parse(include_bytes!("../../fixtures/tailscale-status.json")).unwrap();
        let http=live.read(cx).http.clone();
        let runs=live.read(cx).model.runs.len();
        let hosts=devices.into_iter().map(|device|{
            let probe=if !device.online {Probe::Offline} else if device.name()=="cthulhu-wsl" {
                Probe::Server(Counts{seq:0,batches:2,runs,running:0})
            } else {Probe::NoServer(String::new())};
            Host{device,probe}
        }).collect();
        cx.new(|_|Self{hosts,http,live:BTreeMap::new(),scanning:false,cli_error:None})
    }

    /// The live connection to a device's server, by `Device::name`.
    pub fn live(&self, name: &str) -> Option<&Entity<Live>> {
        self.live.get(name)
    }

    /// Scan again: list devices, probe them all at once, open and close connections.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        let http = self.http.clone();
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async { tailnet::devices() }).await;
            // Show SSH destinations immediately, even if a dashboard times out.
            use futures::{stream::FuturesUnordered, StreamExt};
            if this.update(cx, |h, cx| {
                h.hosts = found.devices.iter().cloned().map(|device| Host {
                    probe: if device.online { Probe::Checking } else { Probe::Offline },
                    device,
                }).collect();
                h.cli_error = found.cli_error;
                cx.notify();
            }).is_err() { return; }
            let mut pending = found.devices.into_iter().enumerate().map(|(i, d)| {
                let http = http.clone();
                async move { (i, probe(&*http, &d).await) }
            }).collect::<FuturesUnordered<_>>();
            while let Some((i, result)) = pending.next().await {
                if this.update(cx, |h, cx| {
                    h.hosts[i].probe = result;
                    let plan = reconcile(h.live.keys().map(String::as_str), &h.hosts);
                    for name in plan.stop { h.live.remove(&name); }
                    for (name, base) in plan.start {
                        h.live.insert(name, Live::start_at(base, h.http.clone(), cx));
                    }
                    cx.notify();
                }).is_err() { return; }
            }
            this.update(cx, |h, cx| {
                if h.hosts.is_empty() { h.live.clear(); }
                h.scanning = false;
                cx.notify();
            }).ok();
        })
        .detach();
    }
}

/// `turing-ui --tailnet-check`: scan with no window, connect to every server found,
/// print each device and what answered, and exit (0 = at least one server, all live).
pub fn check(app: gpui::Application) {
    use std::time::Instant;
    app.run(|cx: &mut App| {
        let hosts = Hosts::start(cx);
        let t0 = Instant::now();
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(200)).await;
                let done = hosts.update(cx, |h, cx| {
                    let late = t0.elapsed() > Duration::from_secs(20);
                    if h.scanning && !late {
                        return None;
                    }
                    let state = |name: &str| h.live(name).map(|l| l.read(cx).status.clone());
                    let servers: Vec<&Host> = h.hosts.iter().filter(|x| matches!(x.probe, Probe::Server(_))).collect();
                    let all_live = servers.iter().all(|x| state(x.device.name()) == Some(Status::Live));
                    if !all_live && !late {
                        return None;
                    }
                    let ok = !h.scanning && !servers.is_empty() && all_live;
                    println!("tailnet-check: {} in {:.1} s: {} devices, {} with a Turing server", if ok { "OK" } else { "FAILED" }, t0.elapsed().as_secs_f64(), h.hosts.len(), servers.len());
                    if let Some(e) = &h.cli_error {
                        println!("  tailscale: {e}");
                    }
                    for x in &h.hosts {
                        let d = &x.device;
                        let me = if d.is_self { "self" } else { "" };
                        let online = if d.online { "online" } else { "offline" };
                        let server = match &x.probe {
                            Probe::Checking => "checking".into(),
                            Probe::Offline => "-".to_string(),
                            Probe::NoServer(why) => format!("no server ({})", short(why)),
                            Probe::Server(c) => {
                                let live = match h.live(d.name()) {
                                    Some(l) => {
                                        let l = l.read(cx);
                                        match &l.status {
                                            Status::Live => format!("live, {} runs, seq {}", l.model.runs.len(), l.model.seq),
                                            s => format!("{s:?}"),
                                        }
                                    }
                                    None => "no connection".into(),
                                };
                                format!("turingd at {}: {} batches, {} runs, {} running, seq {} | {live}", d.base_url(), c.batches, c.runs, c.running, c.seq)
                            }
                        };
                        println!("  {:<18} {:<8} {:<8} {:<5} {server}", d.name(), d.os, online, me);
                    }
                    Some(if ok { 0 } else { 1 })
                });
                if let Some(code) = done {
                    std::process::exit(code);
                }
            }
        })
        .detach();
    });
}

/// The end of an error's first line (where the cause is), cut to fit one terminal row.
fn short(s: &str) -> String {
    let line: Vec<char> = s.lines().next().unwrap_or("").chars().collect();
    if line.len() > 70 { format!("...{}", line[line.len() - 70..].iter().collect::<String>()) } else { line.iter().collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::future::BoxFuture;
    use http_client::http::HeaderValue;
    use http_client::{Response, Url};
    use std::sync::Mutex;

    const SNAPSHOT: &[u8] = include_bytes!("../../fixtures/snapshot.json");

    enum Reply {
        Ok(u16, &'static [u8]),
        Fail(&'static str),
    }

    /// Answers every request the same way and records the URL and timeout it was asked for.
    struct Fake {
        reply: Reply,
        seen: Mutex<Vec<(String, Option<Duration>)>>,
    }

    impl Fake {
        fn new(reply: Reply) -> Self {
            Self { reply, seen: Mutex::new(vec![]) }
        }
    }

    impl HttpClient for Fake {
        fn user_agent(&self) -> Option<&HeaderValue> {
            None
        }
        fn proxy(&self) -> Option<&Url> {
            None
        }
        fn send(&self, req: Request<AsyncBody>) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
            let timeout = req.extensions().get::<http_client::RequestTimeout>().map(|t| t.0);
            self.seen.lock().unwrap().push((req.uri().to_string(), timeout));
            let r = match self.reply {
                Reply::Ok(code, body) => Ok(Response::builder().status(code).body(AsyncBody::from(body)).unwrap()),
                Reply::Fail(why) => Err(anyhow::anyhow!(why)),
            };
            Box::pin(async move { r })
        }
    }

    fn device(name: &str, online: bool) -> Device {
        Device { host: name.into(), dns: format!("{name}.tail0example.ts.net"), ips: vec![], os: "linux".into(), online, is_self: false }
    }

    fn host(name: &str, probe: Probe) -> Host {
        Host { device: device(name, probe != Probe::Offline), probe }
    }

    fn counts() -> Counts {
        Counts { seq: 1, batches: 1, runs: 1, running: 1 }
    }

    #[test]
    fn probe_reads_the_snapshot_counts() {
        let http = Fake::new(Reply::Ok(200, SNAPSHOT));
        let p = futures::executor::block_on(probe(&http, &device("cthulhu-wsl", true)));
        assert_eq!(p, Probe::Server(Counts { seq: 132248, batches: 2, runs: 14, running: 0 }));
        let seen = http.seen.lock().unwrap();
        assert_eq!(*seen, [("http://cthulhu-wsl.tail0example.ts.net:7878/api/snapshot".to_string(), Some(Duration::from_secs(5)))]);
    }

    #[test]
    fn probe_does_not_ask_an_offline_device() {
        let http = Fake::new(Reply::Ok(200, SNAPSHOT));
        let p = futures::executor::block_on(probe(&http, &device("jetson-1", false)));
        assert_eq!(p, Probe::Offline);
        assert!(http.seen.lock().unwrap().is_empty());
    }

    #[test]
    fn probe_says_no_server_when_nothing_listens() {
        let http = Fake::new(Reply::Fail("connection refused"));
        let p = futures::executor::block_on(probe(&http, &device("cthulhu", true)));
        assert_eq!(p, Probe::NoServer("connection refused".into()));
    }

    #[test]
    fn probe_says_no_server_on_an_http_error() {
        let http = Fake::new(Reply::Ok(404, b"not found"));
        let p = futures::executor::block_on(probe(&http, &device("cthulhu", true)));
        assert_eq!(p, Probe::NoServer("HTTP 404 Not Found".into()));
    }

    #[test]
    fn probe_says_no_server_when_something_else_answers() {
        let http = Fake::new(Reply::Ok(200, b"<html>some other web app</html>"));
        let p = futures::executor::block_on(probe(&http, &device("cthulhu", true)));
        assert!(matches!(p, Probe::NoServer(_)), "{p:?}");
    }

    #[test]
    fn reconcile_opens_new_servers_only() {
        let found = [host("a", Probe::Server(counts())), host("b", Probe::Server(counts())), host("c", Probe::NoServer("refused".into())), host("d", Probe::Offline)];
        let plan = reconcile(["a"], &found);
        assert_eq!(plan, Plan { start: vec![("b".into(), "http://b.tail0example.ts.net:7878".into())], stop: vec![] });
    }

    #[test]
    fn reconcile_keeps_offline_and_closes_gone_or_serverless() {
        let found = [host("a", Probe::Offline), host("b", Probe::NoServer("refused".into()))];
        let plan = reconcile(["a", "b", "gone"], &found);
        assert_eq!(plan, Plan { start: vec![], stop: vec!["b".into(), "gone".into()] });
    }
}
