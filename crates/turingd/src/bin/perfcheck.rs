//! Speed-gate benchmark binary (`perfcheck`, SPEC sections 3 & 12).
//!
//! Spawns the real standalone `turingd` release binary on a spare port against
//! (a) the real world-models archive (if present) and (b) a live fake batch from
//! `scripts/fake_run.py`, measures every section 3 budget on the isolated daemon
//! process with 3 external WebSocket clients connected, prints a pass/fail table,
//! and exits non-zero on any miss.

use futures_util::{SinkExt, StreamExt};
use turingd::http::embedded;
use std::fs::OpenOptions;
use std::io::Write;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

struct GateResult {
    name: &'static str,
    measured: String,
    budget: &'static str,
    pass: bool,
}

fn read_pid_rss_mb(pid: u32) -> f64 {
    let Ok(statm) = std::fs::read_to_string(format!("/proc/{pid}/statm")) else {
        return 0.0;
    };
    let pages: u64 = statm
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let psz = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as f64;
    (pages as f64 * psz) / (1024.0 * 1024.0)
}

fn read_pid_cpu_secs(pid: u32) -> f64 {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return 0.0;
    };
    let Some(rp) = stat.rfind(')') else { return 0.0 };
    let fields: Vec<&str> = stat[rp + 2..].split_whitespace().collect();
    let utime: u64 = fields.get(11).and_then(|s| s.parse().ok()).unwrap_or(0);
    let stime: u64 = fields.get(12).and_then(|s| s.parse().ok()).unwrap_or(0);
    let tck = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(100) as f64;
    (utime + stime) as f64 / tck
}

fn pick_free_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

async fn http_get_timed(addr: SocketAddr, path: &str, ae: &str) -> (Duration, Duration, Vec<u8>) {
    let t0 = Instant::now();
    let mut s = TcpStream::connect(addr).await.unwrap();
    let _ = s.set_nodelay(true);
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAccept-Encoding: {ae}\r\nConnection: close\r\n\r\n",
        addr.port()
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut first = [0u8; 512];
    let n1 = s.read(&mut first).await.unwrap();
    let ttfb = t0.elapsed();
    let mut all = Vec::with_capacity(n1 + 4096);
    all.extend_from_slice(&first[..n1]);
    s.read_to_end(&mut all).await.unwrap();
    let total = t0.elapsed();
    (ttfb, total, all)
}

fn http_body(raw: &[u8]) -> &[u8] {
    let pos = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(0);
    &raw[pos + 4..]
}

fn find_runviewer_bin() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let dir = exe.parent().unwrap();
    let cand = dir.join("turingd");
    if cand.is_file() {
        cand
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/release/turingd")
    }
}

struct ChildGuard(Option<Child>);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(ref mut c) = self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let soak_secs: u64 = args
        .windows(2)
        .find(|w| w[0] == "--soak-secs")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(15);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();

    let exit_code = rt.block_on(run_perfcheck(soak_secs));
    std::process::exit(exit_code);
}

async fn run_perfcheck(soak_secs: u64) -> i32 {
    let tmp_root = PathBuf::from(format!("/tmp/rv-perfcheck-{}", std::process::id()));
    let fake_wm = tmp_root.join("fake_wm");
    let state_dir = tmp_root.join("state");
    let cache_dir = tmp_root.join("cache");
    let _ = std::fs::remove_dir_all(&tmp_root);
    std::fs::create_dir_all(&fake_wm).unwrap();

    // 1. Create fake batch with 2 MB clip
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/fake_run.py");
    let st = Command::new("python3")
        .args([
            script.to_str().unwrap(),
            fake_wm.to_str().unwrap(),
            "--steps",
            "0",
            "--clip-bytes",
            "2097152",
        ])
        .status()
        .expect("run fake_run.py");
    assert!(st.success(), "fake_run.py failed");

    // 2. Spawn a harmless sleeping fake trainer process (`train.py logdir=...`) so the
    //    real ProcessCollector + DiscoveryRunner mark fake_bench/bundle_s10 as live `training`!
    let fake_batch = fake_wm.join("jobs/fake_bench/out/batch-deadbee");
    let fake_ld = fake_batch.join("logdir/bundle_s10");
    let stub_train = tmp_root.join("train.py");
    std::fs::write(&stub_train, "import time\ntime.sleep(300)\n").unwrap();
    let trainer_child = Command::new("python3")
        .arg(&stub_train)
        .arg(format!("logdir={}", fake_ld.display()))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn stub train.py");
    let trainer_pid = trainer_child.id();
    let _trainer_guard = ChildGuard(Some(trainer_child));

    // Rename fake event file to carry stub trainer's PID so the PID-reuse guard matches!
    let ev_old = std::fs::read_dir(&fake_ld)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("events.out.tfevents."))
        .unwrap()
        .path();
    let ev_path = fake_ld.join(format!(
        "events.out.tfevents.{}.fake.{trainer_pid}.0",
        turingd::db::now_unix() as i64
    ));
    std::fs::rename(&ev_old, &ev_path).unwrap();

    // 3. Write temporary config.toml pointing at fake_wm + real world-models archive
    let port = pick_free_port();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let cfg_path = tmp_root.join("config.toml");
    let real_wm = PathBuf::from("/home/owen/code/research/world-models");
    let mut cfg_toml = format!(
        "[server]\nport = {port}\nbind_tailnet = false\n\n\
         [storage]\nstate_dir = {:?}\ncache_dir = {:?}\n\n\
         [[source]]\nadapter = \"world_models\"\nroot = {:?}\n",
        state_dir.to_string_lossy(),
        cache_dir.to_string_lossy(),
        fake_wm.to_string_lossy()
    );
    if real_wm.is_dir() {
        cfg_toml.push_str(&format!(
            "\n[[source]]\nadapter = \"world_models\"\nroot = {:?}\n",
            real_wm.to_string_lossy()
        ));
    }
    std::fs::write(&cfg_path, cfg_toml).unwrap();

    // 4. Spawn real standalone `turingd` daemon & time ready-to-serve!
    let rv_bin = find_runviewer_bin();
    let t_spawn = Instant::now();
    let rv_child = Command::new(&rv_bin)
        .args(["--config", cfg_path.to_str().unwrap()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|e| panic!("spawn {}: {e}", rv_bin.display()));
    let rv_pid = rv_child.id();
    let _rv_guard = ChildGuard(Some(rv_child));

    let mut ready_ms = 9999.0;
    for _ in 0..300 {
        if let Ok(mut s) = TcpStream::connect(addr).await {
            let req = format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
            if s.write_all(req.as_bytes()).await.is_ok() {
                let mut buf = [0u8; 64];
                if let Ok(n) = s.read(&mut buf).await {
                    if n > 12 && buf[..n].starts_with(b"HTTP/1.1 200") {
                        ready_ms = t_spawn.elapsed().as_secs_f64() * 1000.0;
                        break;
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }

    // Wait for initial discovery to complete & snapshot to include fake_bench~batch-deadbee~bundle_s10
    let fake_run_id = "fake_bench~batch-deadbee~bundle_s10".to_string();
    for _ in 0..80 {
        let (_, _, raw) = http_get_timed(addr, "/api/snapshot", "identity").await;
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(http_body(&raw)) {
            if let Some(arr) = v["runs"].as_array() {
                if arr.iter().any(|r| r["id"] == fake_run_id && r["state"] == "training") {
                    break;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    // 5. Measure GET / time (median of 25 requests) and compressed sizes
    let mut get_root_times = Vec::new();
    let mut html_br_bytes = 0usize;
    for _ in 0..25 {
        let (_ttfb, tot, raw) = http_get_timed(addr, "/", "br").await;
        get_root_times.push(tot.as_secs_f64() * 1000.0);
        html_br_bytes = http_body(&raw).len();
    }
    let (_, _, raw_gz) = http_get_timed(addr, "/", "gzip").await;
    let html_gz_bytes = http_body(&raw_gz).len();
    get_root_times.sort_by(|a, b| a.total_cmp(b));
    let get_root_med_ms = get_root_times[get_root_times.len() / 2];

    // 6. JS bundle & font sizes
    let mut js_gz = 0usize;
    let mut js_br = 0usize;
    let mut font_total = 0usize;
    for a in embedded::ASSETS {
        if a.path.starts_with("assets/index-") && a.path.ends_with(".js") {
            js_gz = a.gz.map(|b| b.len()).unwrap_or(a.raw.len());
            js_br = a.br.map(|b| b.len()).unwrap_or(a.raw.len());
        }
        if a.path.starts_with("fonts/") && a.path.ends_with(".woff2") {
            font_total += a.raw.len();
        }
    }
    let first_paint_gz = html_gz_bytes + js_gz;
    let first_paint_br = html_br_bytes + js_br;

    // 7. Series.bin fetch time (cold & warm)
    let (_, ser_cold, _) = http_get_timed(addr, &format!("/api/runs/{fake_run_id}/series.bin"), "identity").await;
    let (_, ser_warm, _) = http_get_timed(addr, &format!("/api/runs/{fake_run_id}/series.bin"), "identity").await;

    // 8. 2 MB clip TTFB (median of 10)
    let mut clip_ttfbs = Vec::new();
    for _ in 0..10 {
        let (ttfb, _tot, raw) = http_get_timed(addr, &format!("/clip/{fake_run_id}/open_loop/5000.gif"), "identity").await;
        assert!(http_body(&raw).len() >= 2_000_000);
        clip_ttfbs.push(ttfb.as_secs_f64() * 1000.0);
    }
    clip_ttfbs.sort_by(|a, b| a.total_cmp(b));
    let clip_ttfb_ms = clip_ttfbs[clip_ttfbs.len() / 2];

    // 9. Connect 3 external WS clients & measure disk-to-WS latency for metrics, log, clip
    let ws_url = format!("ws://127.0.0.1:{port}/ws");
    let (mut ws1, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();
    let (mut ws2, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();
    let (mut ws3, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();
    ws1.send(tokio_tungstenite::tungstenite::Message::Text(
        serde_json::json!({"t": "sub", "run": fake_run_id, "log": "train"})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    while let Ok(Some(_)) = tokio::time::timeout(Duration::from_millis(50), ws1.next()).await {}

    let metrics_path = fake_ld.join("metrics.jsonl");
    let log_path = fake_batch.join("logs/bundle_s10.log");
    let t_write = Instant::now();
    {
        let mut mf = OpenOptions::new().append(true).open(&metrics_path).unwrap();
        writeln!(mf, r#"{{"step": 15000, "episode/eval_score": -10.5, "fps/fps": 55.0}}"#).unwrap();
    }
    {
        let mut lf = OpenOptions::new().append(true).open(&log_path).unwrap();
        writeln!(lf, "[15000] perfcheck_log_probe").unwrap();
    }
    append_synthetic_gif_record(&ev_path, 15000);

    let mut pt_lat_ms = 9999.0;
    let mut log_lat_ms = 9999.0;
    let mut clip_lat_ms = 9999.0;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && (pt_lat_ms > 5000.0 || log_lat_ms > 5000.0 || clip_lat_ms > 5000.0) {
        if let Ok(Some(Ok(msg))) = tokio::time::timeout(Duration::from_millis(150), ws1.next()).await {
            if let Ok(txt) = msg.into_text() {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                    let elapsed = t_write.elapsed().as_secs_f64() * 1000.0;
                    if v["t"] == "pt" && v["step"] == 15000 && pt_lat_ms > 5000.0 {
                        pt_lat_ms = elapsed;
                    } else if v["t"] == "log" && txt.contains("perfcheck_log_probe") && log_lat_ms > 5000.0 {
                        log_lat_ms = elapsed;
                    } else if v["t"] == "clip" && v["step"] == 15000 && clip_lat_ms > 5000.0 {
                        clip_lat_ms = elapsed;
                    }
                }
            }
        }
    }

    // 10. Steady-state soak: measure REAL standalone daemon CPU %, RSS, and loop lag p99!
    // Unsub log probe so soak reflects normal dashboard viewing (or keep 1 subscribed!)
    let t_drain = tokio::spawn(async move {
        let _ = tokio::join!(
            async { while let Some(Ok(_)) = ws1.next().await {} },
            async { while let Some(Ok(_)) = ws2.next().await {} },
            async { while let Some(Ok(_)) = ws3.next().await {} },
        );
    });
    // Wait 1s for initial discovery/warm-up jitter to settle before timing steady-state CPU
    tokio::time::sleep(Duration::from_secs(1)).await;
    let cpu0 = read_pid_cpu_secs(rv_pid);
    let wall0 = Instant::now();
    tokio::time::sleep(Duration::from_secs(soak_secs)).await;
    let wall_dt = wall0.elapsed().as_secs_f64().max(0.1);
    let cpu_pct = ((read_pid_cpu_secs(rv_pid) - cpu0) / wall_dt) * 100.0;
    let rss_mb = read_pid_rss_mb(rv_pid);

    let (_, _, raw_health) = http_get_timed(addr, "/api/health", "identity").await;
    let health_json: serde_json::Value = serde_json::from_slice(http_body(&raw_health)).unwrap();
    let lag_p99 = health_json["loop_lag_p99_ms"].as_f64().unwrap_or(99.0);
    let lag_p50 = health_json["loop_lag_p50_ms"].as_f64().unwrap_or(99.0);

    t_drain.abort();
    drop(_rv_guard);
    drop(_trainer_guard);
    let _ = std::fs::remove_dir_all(&tmp_root);

    let gates = vec![
        GateResult {
            name: "Daemon ready to serve",
            measured: format!("{ready_ms:.1} ms"),
            budget: "<= 300 ms",
            pass: ready_ms <= 300.0,
        },
        GateResult {
            name: "GET / server time (median)",
            measured: format!("{get_root_med_ms:.3} ms"),
            budget: "<= 1.0 ms",
            pass: get_root_med_ms <= 1.0,
        },
        GateResult {
            name: "First paint payload (HTML+CSS+JS+data, gz / br)",
            measured: format!(
                "{:.1} KB gz / {:.1} KB br",
                first_paint_gz as f64 / 1024.0,
                first_paint_br as f64 / 1024.0
            ),
            budget: "<= 200 KB",
            pass: first_paint_gz <= 200 * 1024,
        },
        GateResult {
            name: "JS bundle (gz / br)",
            measured: format!("{:.1} KB gz / {:.1} KB br", js_gz as f64 / 1024.0, js_br as f64 / 1024.0),
            budget: "<= 80 KB",
            pass: js_gz <= 80 * 1024,
        },
        GateResult {
            name: "Self-hosted fonts total",
            measured: format!("{:.1} KB", font_total as f64 / 1024.0),
            budget: "<= 75 KB",
            pass: font_total <= 75 * 1024,
        },
        GateResult {
            name: "Series.bin fetch (cold / warm)",
            measured: format!(
                "{:.2} ms / {:.2} ms",
                ser_cold.as_secs_f64() * 1000.0,
                ser_warm.as_secs_f64() * 1000.0
            ),
            budget: "<= 50 ms",
            pass: ser_warm.as_secs_f64() * 1000.0 <= 50.0,
        },
        GateResult {
            name: "Clip 2 MB TTFB (median)",
            measured: format!("{clip_ttfb_ms:.3} ms"),
            budget: "<= 5.0 ms",
            pass: clip_ttfb_ms <= 5.0,
        },
        GateResult {
            name: "Disk-to-WS metrics line latency",
            measured: format!("{pt_lat_ms:.1} ms"),
            budget: "<= 1500 ms",
            pass: pt_lat_ms <= 1500.0,
        },
        GateResult {
            name: "Disk-to-WS log line latency",
            measured: format!("{log_lat_ms:.1} ms"),
            budget: "<= 500 ms",
            pass: log_lat_ms <= 500.0,
        },
        GateResult {
            name: "Disk-to-WS clip announce latency",
            measured: format!("{clip_lat_ms:.1} ms"),
            budget: "<= 1500 ms",
            pass: clip_lat_ms <= 1500.0,
        },
        GateResult {
            name: "Daemon scheduling lag (p50 / p99)",
            measured: format!("{lag_p50:.3} ms / {lag_p99:.3} ms"),
            budget: "<= 2.0 ms p99",
            pass: lag_p99 <= 2.0,
        },
        GateResult {
            name: "Daemon memory (RSS)",
            measured: format!("{rss_mb:.1} MB"),
            budget: "<= 60 MB",
            pass: rss_mb <= 60.0,
        },
        GateResult {
            name: "Daemon CPU steady state (3 clients)",
            measured: format!("{cpu_pct:.2}%"),
            budget: "<= 0.50%",
            pass: cpu_pct <= 0.50,
        },
    ];

    println!("\n=== Run Viewer Speed Gate (standalone daemon, soak={soak_secs}s) ===");
    println!("{:<48} | {:<26} | {:<14} | {}", "Metric", "Measured", "Budget", "Status");
    println!("{:-<48}-+-{:-<26}-+-{:-<14}-+-{:-<6}", "", "", "", "");
    let mut all_pass = true;
    for g in &gates {
        if !g.pass {
            all_pass = false;
        }
        println!(
            "{:<48} | {:<26} | {:<14} | {}",
            g.name,
            g.measured,
            g.budget,
            if g.pass { "PASS" } else { "FAIL" }
        );
    }
    println!();
    if all_pass { 0 } else { 1 }
}

fn append_synthetic_gif_record(path: &Path, step: i64) {
    let gif = b"GIF89a\x02\x00\x02\x00\x80\x00\x00\xff\x00\x00\x00\xff\x00,\x00\x00\x00\x00\x02\x00\x02\x00\x00\x02\x02D\x01\x00;";
    fn varint(mut v: u64, o: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 { b |= 0x80; }
            o.push(b);
            if v == 0 { break; }
        }
    }
    let mut img = Vec::new();
    img.push(0x08); varint(192, &mut img);
    img.push(0x10); varint(384, &mut img);
    img.push(0x18); varint(3, &mut img);
    img.push(0x22); varint(gif.len() as u64, &mut img);
    img.extend_from_slice(gif);

    let mut val = Vec::new();
    val.push(0x0a); varint(9, &mut val);
    val.extend_from_slice(b"open_loop");
    val.push(0x22); varint(img.len() as u64, &mut val);
    val.extend_from_slice(&img);

    let mut sum = Vec::new();
    sum.push(0x0a); varint(val.len() as u64, &mut sum);
    sum.extend_from_slice(&val);

    let mut ev = Vec::new();
    ev.push(0x09);
    ev.extend_from_slice(&turingd::db::now_unix().to_le_bytes());
    ev.push(0x10); varint(step as u64, &mut ev);
    ev.push(0x2a); varint(sum.len() as u64, &mut ev);
    ev.extend_from_slice(&sum);

    let lb = (ev.len() as u64).to_le_bytes();
    let lcrc = turingd::tfevents::mask_crc32c(crc32c::crc32c(&lb));
    let dcrc = turingd::tfevents::mask_crc32c(crc32c::crc32c(&ev));
    let mut f = OpenOptions::new().append(true).open(path).unwrap();
    f.write_all(&lb).unwrap();
    f.write_all(&lcrc.to_le_bytes()).unwrap();
    f.write_all(&ev).unwrap();
    f.write_all(&dcrc.to_le_bytes()).unwrap();
    f.flush().unwrap();
}
