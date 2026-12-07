pub mod adapters;
pub mod collectors;
pub mod config;
pub mod db;
pub mod eta;
pub mod fsread;
pub mod health;
pub mod http;
pub mod store;
pub mod tail;
pub mod tfevents;
pub mod ws;

use crate::adapters::ProcSample;
use crate::collectors::discovery::DiscoveryRunner;
use crate::collectors::processes::ProcessCollector;
use crate::collectors::system::SystemCollector;
use crate::collectors::tails::TailCollector;
use crate::config::Config;
use crate::db::{DbHandle, DbMsg, now_unix};
use crate::http::{build_router, embedded};
use crate::store::AppStore;
use crate::ws::WsHub;
use hyper::body::Incoming;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder as AutoHttpBuilder;
use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tower::ServiceExt;

pub struct RunningServer {
    pub store: Arc<AppStore>,
    pub local_addr: SocketAddr,
    pub shutdown: Arc<AtomicBool>,
}

/// Detect `tailscale0` IP addresses via `libc::getifaddrs` (never hard-coded, never spawns `ip`).
pub fn find_tailscale_ips() -> Vec<IpAddr> {
    let mut out = Vec::new();
    let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut ifap) } != 0 {
        return out;
    }
    let mut cur = ifap;
    while !cur.is_null() {
        unsafe {
            let ifa = &*cur;
            if !ifa.ifa_name.is_null() && !ifa.ifa_addr.is_null() {
                let name = std::ffi::CStr::from_ptr(ifa.ifa_name).to_string_lossy();
                if name == "tailscale0" {
                    let fam = (*ifa.ifa_addr).sa_family as i32;
                    if fam == libc::AF_INET {
                        let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                        let ip = std::net::Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
                        out.push(IpAddr::V4(ip));
                    } else if fam == libc::AF_INET6 {
                        let sin6 = &*(ifa.ifa_addr as *const libc::sockaddr_in6);
                        let ip = std::net::Ipv6Addr::from(sin6.sin6_addr.s6_addr);
                        // Skip link-local fe80::
                        if (ip.segments()[0] & 0xffc0) != 0xfe80 {
                            out.push(IpAddr::V6(ip));
                        }
                    }
                }
            }
            cur = ifa.ifa_next;
        }
    }
    unsafe { libc::freeifaddrs(ifap) };
    out
}

pub fn check_ffmpeg_libx264() -> bool {
    Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("libx264"))
        .unwrap_or(false)
}

fn load_index_template() -> String {
    if let Some(asset) = embedded::ASSETS.iter().find(|a| a.path == "index.html") {
        return String::from_utf8_lossy(asset.raw).into_owned();
    }
    "<!doctype html><html><head><title>Run Viewer</title></head><body><script id=\"__BOOT__\" type=\"application/json\">__BOOT_SNAPSHOT__</script><div id=\"app\">Run Viewer UI not built yet.</div></body></html>".to_string()
}

fn load_tls_acceptor(cert_path: &Path, key_path: &Path) -> Result<TlsAcceptor, String> {
    let cert_bytes = std::fs::read(cert_path).map_err(|e| format!("read tls_cert: {e}"))?;
    let key_bytes = std::fs::read(key_path).map_err(|e| format!("read tls_key: {e}"))?;
    let mut cert_reader = std::io::Cursor::new(cert_bytes);
    let certs: Vec<_> = rustls_pemfile::certs(&mut cert_reader)
        .collect::<Result<_, _>>()
        .map_err(|e| format!("parse tls_cert: {e}"))?;
    let mut key_reader = std::io::Cursor::new(key_bytes);
    let key = rustls_pemfile::private_key(&mut key_reader)
        .map_err(|e| format!("parse tls_key: {e}"))?
        .ok_or_else(|| "no private key found in tls_key".to_string())?;

    let mut cfg = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| format!("rustls config: {e}"))?;
    cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(cfg)))
}

async fn serve_listener(
    listener: TcpListener,
    router: axum::Router,
    tls: Option<TlsAcceptor>,
) {
    loop {
        let Ok((stream, _peer)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        };
        let _ = stream.set_nodelay(true);
        let app = router.clone();
        let tls_c = tls.clone();
        tokio::spawn(async move {
            let service = hyper::service::service_fn(move |req: hyper::Request<Incoming>| {
                let app = app.clone();
                async move { app.oneshot(req).await }
            });
            let builder = AutoHttpBuilder::new(TokioExecutor::new());
            if let Some(acceptor) = tls_c {
                if let Ok(tls_stream) = acceptor.accept(stream).await {
                    let _ = builder
                        .serve_connection_with_upgrades(TokioIo::new(tls_stream), service)
                        .await;
                }
            } else {
                let _ = builder
                    .serve_connection_with_upgrades(TokioIo::new(stream), service)
                    .await;
            }
        });
    }
}

/// Start the daemon with all collectors and listeners. Returns immediately once bound & ready.
pub async fn start_server(config: Config) -> Result<RunningServer, String> {
    let db = DbHandle::open(&config.state_dir())?;
    let ws = Arc::new(WsHub::new());
    let index_template = load_index_template();
    // Check ffmpeg asynchronously in background so daemon ready time stays ~10 ms!
    let store = AppStore::new(config.clone(), db, ws, index_template, true);
    {
        let st_ff = store.clone();
        tokio::spawn(async move {
            let ok = tokio::task::spawn_blocking(check_ffmpeg_libx264)
                .await
                .unwrap_or(false);
            st_ff.ffmpeg_ok.store(ok, Ordering::Relaxed);
            if !ok {
                st_ff.mark_dirty();
            }
        });
    }
    let allowed_ips: Arc<RwLock<HashSet<String>>> = Arc::new(RwLock::new(HashSet::new()));
    let router = build_router(store.clone(), allowed_ips.clone());

    let tls = match (&config.server.tls_cert, &config.server.tls_key) {
        (Some(c), Some(k)) => Some(load_tls_acceptor(c, k)?),
        _ => None,
    };

    // Always bind 127.0.0.1:<port> first so server is ready in milliseconds
    let local_bind = SocketAddr::from(([127, 0, 0, 1], config.server.port));
    let local_listener = TcpListener::bind(local_bind)
        .await
        .map_err(|e| format!("bind {local_bind}: {e}"))?;
    let local_addr = local_listener.local_addr().map_err(|e| e.to_string())?;
    tokio::spawn(serve_listener(local_listener, router.clone(), tls.clone()));

    // Bind tailscale0 IP(s) dynamically and retry every 5 s if not yet up (NEVER bind 0.0.0.0)
    if config.server.bind_tailnet {
        let port = config.server.port;
        let router_ts = router.clone();
        let tls_ts = tls.clone();
        let allowed_ts = allowed_ips.clone();
        tokio::spawn(async move {
            let mut bound: HashSet<IpAddr> = HashSet::new();
            loop {
                let ips = find_tailscale_ips();
                for ip in ips {
                    allowed_ts.write().unwrap().insert(ip.to_string());
                    if !bound.contains(&ip) {
                        let addr = SocketAddr::new(ip, port);
                        if let Ok(listener) = TcpListener::bind(addr).await {
                            tracing::info!("listening on tailscale0 {addr}");
                            bound.insert(ip);
                            tokio::spawn(serve_listener(
                                listener,
                                router_ts.clone(),
                                tls_ts.clone(),
                            ));
                        }
                    }
                }
                if !bound.is_empty() {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                } else {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        });
    }

    let shutdown = Arc::new(AtomicBool::new(false));
    let running_trainers = Arc::new(AtomicU32::new(0));

    // 1. Watchdog: measure TRUE Tokio event-loop wakeup-to-poll scheduling lag every 250 ms
    //    (atomic timestamp + Notify = zero mpsc allocations, zero 1 ms timer-wheel ceiling bias!)
    {
        let st = store.clone();
        let sd = shutdown.clone();
        let notify = Arc::new(tokio::sync::Notify::new());
        let fired_ns = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let epoch = Instant::now();
        let notify_rx = notify.clone();
        let fired_rx = fired_ns.clone();
        tokio::spawn(async move {
            loop {
                notify_rx.notified().await;
                if sd.load(Ordering::Relaxed) {
                    break;
                }
                let t0 = fired_rx.load(Ordering::Acquire);
                let now_ns = epoch.elapsed().as_nanos() as u64;
                let lag_us = now_ns.saturating_sub(t0) / 1000;
                st.loop_lag.lock().unwrap().record(lag_us);
            }
        });
        let sd2 = shutdown.clone();
        let _ = std::thread::Builder::new()
            .name("rv-watchdog".into())
            .stack_size(64 * 1024)
            .spawn(move || {
                while !sd2.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(500));
                    fired_ns.store(epoch.elapsed().as_nanos() as u64, Ordering::Release);
                    notify.notify_one();
                }
                notify.notify_one();
            });
    }

    // 2. Pre-built boot HTML + snapshot rebuilder (5 s check cadence after initial boot, 60 s sys/metric)
    {
        let st = store.clone();
        let sd = shutdown.clone();
        tokio::spawn(async move {
            let mut last_rebuild = Instant::now() - Duration::from_secs(60);
            let mut builds = 0u64;
            while !sd.load(Ordering::Relaxed) {
                let sleep_d = if builds < 2 {
                    Duration::from_millis(500)
                } else {
                    Duration::from_secs(5)
                };
                tokio::time::sleep(sleep_d).await;
                let structural = st.dirty_snapshot.load(Ordering::Acquire);
                let struct_due = structural
                    && (builds < 2 || last_rebuild.elapsed() >= Duration::from_secs(5));
                let sys_due = st.dirty_sys_only.load(Ordering::Acquire)
                    && last_rebuild.elapsed() >= Duration::from_secs(60);
                if struct_due || sys_due {
                    last_rebuild = Instant::now();
                    builds += 1;
                    let st_c = st.clone();
                    let _ = tokio::task::spawn_blocking(move || st_c.rebuild_prebuilt_now()).await;
                }
            }
        });
    }

    // 3. Dedicated OS thread for 1 Hz System collector (zero tokio worker jitter!)
    {
        let st = store.clone();
        let sd = shutdown.clone();
        let rt = running_trainers.clone();
        let disk_root = config
            .source
            .first()
            .map(|s| s.root.clone())
            .unwrap_or_else(|| std::path::PathBuf::from("/"));
        let _ = std::thread::Builder::new()
            .name("rv-sys".into())
            .spawn(move || {
                let mut collector = SystemCollector::new(&disk_root);
                let mut prev_stale = false;
                let mut prev_throttle = false;
                let mut prev_disk_low = false;
                while !sd.load(Ordering::Relaxed) {
                    let tick_start = Instant::now();
                    let trainers = rt.load(Ordering::Relaxed);
                    let (sample, clear_since) = collector.sample(now_unix(), trainers);

                    if sample.gpu_stale && !prev_stale {
                        st.push_event(
                            "amber",
                            "gpu_unavailable",
                            "GPU data unavailable (NVML error)".into(),
                            None,
                            None,
                        );
                    }
                    prev_stale = sample.gpu_stale;

                    if sample.gpu_throttle && !prev_throttle {
                        st.push_event(
                            "amber",
                            "gpu_throttle",
                            format!(
                                "possible GPU throttle ({:.0} MHz at {:.0}% util)",
                                sample.gpu_clock_mhz.unwrap_or(0.0),
                                sample.gpu_util.unwrap_or(0.0)
                            ),
                            None,
                            None,
                        );
                    }
                    prev_throttle = sample.gpu_throttle;

                    let disk_low = sample.disk_free_gb > 0.0 && sample.disk_free_gb < 50.0;
                    if disk_low && !prev_disk_low {
                        let sev = if sample.disk_free_gb < 20.0 { "red" } else { "amber" };
                        st.push_event(
                            sev,
                            "disk_low",
                            format!("disk free low: {:.1} GB remaining", sample.disk_free_gb),
                            None,
                            None,
                        );
                    }
                    prev_disk_low = disk_low;

                    st.push_sys_sample(sample, clear_since);

                    let rem = Duration::from_secs(1).saturating_sub(tick_start.elapsed());
                    if !rem.is_zero() {
                        std::thread::sleep(rem);
                    }
                }
            });
    }

    // 4. Dedicated OS thread for Processes (2 s) + Discovery (5 s light / 10 min deep) + active-batch clip warm-up
    {
        let st = store.clone();
        let sd = shutdown.clone();
        let rt = running_trainers.clone();
        let _ = std::thread::Builder::new()
            .name("rv-proc-disc".into())
            .spawn(move || {
                let mut proc_col = ProcessCollector::new();
                let mut disc_runner = DiscoveryRunner::new();
                let mut last_disc = Instant::now() - Duration::from_secs(60);
                let mut last_deep = Instant::now() - Duration::from_secs(700);
                let mut last_proc_db = Instant::now() - Duration::from_secs(10);
                let mut warmed_clips = false;

                while !sd.load(Ordering::Relaxed) {
                    let tick_start = Instant::now();
                    let persist_proc = last_proc_db.elapsed() >= Duration::from_secs(5);
                    if persist_proc {
                        last_proc_db = Instant::now();
                    }
                    let sub_logdirs: HashSet<std::path::PathBuf> = {
                        let sub_ids = st.ws.subscribed_runs();
                        let guard = st.state.read().unwrap();
                        sub_ids
                            .iter()
                            .filter_map(|id| guard.run_files.get(id)?.logdir.clone())
                            .collect()
                    };

                    let (procs, locks) = proc_col.scan(now_unix(), persist_proc, &sub_logdirs);
                    let trainer_cnt = procs
                        .iter()
                        .filter(|p| p.role == crate::adapters::ProcRole::Trainer)
                        .count() as u32;
                    rt.store(trainer_cnt, Ordering::Relaxed);
                    let ts = now_unix();
                    st.last_proc_ts.store(ts as u64, Ordering::Relaxed);

                    let proc_samples: Vec<ProcSample> = {
                        let mut guard = st.state.write().unwrap();
                        guard.live_procs = procs.clone();
                        let mut samples = Vec::new();
                        for p in &procs {
                            if p.role != crate::adapters::ProcRole::Trainer
                                && p.role != crate::adapters::ProcRole::Scorer
                            {
                                continue;
                            }
                            if let Some(ref ld) = p.run_logdir {
                                let ld_str = ld.to_string_lossy();
                                if let Some(run_id) = guard
                                    .runs
                                    .values()
                                    .find(|r| r.logdir.as_deref() == Some(ld_str.as_ref()))
                                    .map(|r| r.id.clone())
                                {
                                    let is_sampled = persist_proc || sub_logdirs.contains(ld);
                                    let prev = guard.proc_latest.get(&run_id).cloned();
                                    let ps = ProcSample {
                                        ts,
                                        run_id: run_id.clone(),
                                        pid: p.pid,
                                        cpu_pct: if is_sampled { p.cpu_pct } else { prev.as_ref().map(|x| x.cpu_pct).unwrap_or(p.cpu_pct) },
                                        rss_anon_mb: if p.rss_anon_mb > 0.0 { p.rss_anon_mb } else { prev.as_ref().map(|x| x.rss_anon_mb).unwrap_or(0.0) },
                                        threads: if is_sampled { p.threads } else { prev.as_ref().map(|x| x.threads).unwrap_or(p.threads) },
                                        procs: if is_sampled { p.proc_count } else { prev.as_ref().map(|x| x.procs).unwrap_or(p.proc_count) },
                                    };
                                    guard.proc_latest.insert(run_id, ps.clone());
                                    if is_sampled {
                                        samples.push(ps);
                                    }
                                }
                            }
                        }
                        samples
                    };
                    for ps in proc_samples {
                        st.ws.send_to_subscribers(&ps.run_id, None, "proc", &ps);
                        if persist_proc {
                            st.db.send(DbMsg::ProcSample(ps));
                        }
                    }

                    // Discovery every 5 s (deep every 10 min)
                    if last_disc.elapsed() >= Duration::from_secs(5) {
                        let deep = last_deep.elapsed() >= Duration::from_secs(600);
                        last_disc = Instant::now();
                        if deep {
                            last_deep = Instant::now();
                        }
                        disc_runner.run_once(&st, deep, &procs, &locks);

                        // One-time gentle warm-up of clip indexes for live runs (already tailed) so their
                        // latest clips are ready at t=0 without extra RAM/CPU for closed runs!
                        if !warmed_clips {
                            warmed_clips = true;
                            let live_ids: Vec<String> = {
                                let guard = st.state.read().unwrap();
                                guard
                                    .runs
                                    .values()
                                    .filter(|r| {
                                        crate::store::is_live_state(&r.state)
                                            && r.latest_open_loop.is_none()
                                    })
                                    .take(6)
                                    .map(|r| r.id.clone())
                                    .collect()
                            };
                            for rid in live_ids {
                                if sd.load(Ordering::Relaxed) {
                                    break;
                                }
                                let _ = st.get_or_parse_run_sync(&rid);
                            }
                            st.mark_dirty();
                        }
                    }

                    let rem = Duration::from_secs(2).saturating_sub(tick_start.elapsed());
                    if !rem.is_zero() {
                        std::thread::sleep(rem);
                    }
                }
            });
    }

    // 5. Dedicated OS thread for fast live tailer (250 ms when log subscribed, 750 ms otherwise!)
    {
        let st = store.clone();
        let sd = shutdown.clone();
        let _ = std::thread::Builder::new()
            .name("rv-tail".into())
            .spawn(move || {
                let mut tail_col = TailCollector::new();
                while !sd.load(Ordering::Relaxed) {
                    let tick_start = Instant::now();
                    let has_sub = tail_col.poll_once(&st);
                    let period = if has_sub {
                        Duration::from_millis(250)
                    } else {
                        Duration::from_millis(750)
                    };
                    let rem = period.saturating_sub(tick_start.elapsed());
                    if !rem.is_zero() {
                        std::thread::sleep(rem);
                    }
                }
            });
    }

    // 6. Rollup task (60 s)
    {
        let st = store.clone();
        let sd = shutdown.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(60));
            interval.tick().await;
            while !sd.load(Ordering::Relaxed) {
                interval.tick().await;
                st.db.send(DbMsg::RunRollup);
            }
        });
    }

    Ok(RunningServer {
        store,
        local_addr,
        shutdown,
    })
}
