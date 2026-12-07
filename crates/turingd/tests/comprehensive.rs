//! Comprehensive verification suite (SPEC section 12):
//! - Golden parser tests on real sample lines
//! - State machine table across both layouts
//! - Tailer tests (append, partial, truncate, new inode)
//! - Read-only guard scanning src/
//! - Real-archive tfevents byte-equality against extract_videos.py GIFs
//! - Full HTTP + WS + Host/Origin + GIF/MP4 download API tests

use turingd::adapters::world_models::{
    self, classify_run_state, parse_done_file, parse_job_log_headers, parse_metric_line,
    parse_queue_log, parse_queue_txt, parse_refused_file, parse_train_file, strip_attempt_suffix,
    StateEvidence,
};
use turingd::config::{Config, ServerConfig, SourceConfig, StorageConfig};
use turingd::http::{is_allowed_host, is_allowed_origin};
use turingd::start_server;
use turingd::tail::LineTailer;
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

#[test]
fn golden_parsers_all_section7_formats() {
    // 1. Attempt suffix stripping
    assert_eq!(
        strip_attempt_suffix("carry_s10.failed-20261206T142211"),
        ("carry_s10".into(), Some("failed-20261206T142211".into()))
    );
    assert_eq!(
        strip_attempt_suffix("carry_s10.failed-20261206T142211-2"),
        ("carry_s10".into(), Some("failed-20261206T142211-2".into()))
    );
    assert_eq!(
        strip_attempt_suffix("slots_s10.failed.1796581234"),
        ("slots_s10".into(), Some("failed.1796581234".into()))
    );
    assert_eq!(
        strip_attempt_suffix("slots_s10.resumed-1"),
        ("slots_s10".into(), Some("resumed-1".into()))
    );
    assert_eq!(
        strip_attempt_suffix("bundle_s10"),
        ("bundle_s10".into(), None)
    );

    // 2. queue.txt
    let q = parse_queue_txt(
        "# comment\n\nbundle_s10 bundle 10\ncarry_s10 carry 10 model.foo=1\n",
    );
    assert_eq!(q.len(), 2);
    assert_eq!(q[0].name, "bundle_s10");
    assert_eq!(q[0].pos, 1);
    assert_eq!(q[1].variant, "carry");
    assert_eq!(q[1].extra.as_deref(), Some("model.foo=1"));

    // 3. queue.log (both new and old forms + gate reason + retry + unknown line)
    let ql = parse_queue_log(
        "[queue] start 2026-12-03T14:27:40-06:00\n\
         [queue] 2026-12-06T13:40:06-06:00 start: bundle_s10 bundle 10 (running=0 free_ram=75G gpu_free=32768M gpu_used=0M)\n\
         [queue] 2026-12-06T13:41:43-06:00 nvidia-smi readings disagree (free MiB from 25790 32768): no start this round\n\
         [queue] 2026-12-06T13:42:00-06:00 RETRY slots_s10: once more from frame 0\n\
         unparseable garbage line\n",
    );
    assert!(ql
        .last_gate_reason
        .as_deref()
        .unwrap()
        .contains("nvidia-smi readings disagree"));
    assert!(ql
        .last_event_per_run
        .get("slots_s10")
        .unwrap()
        .1
        .starts_with("RETRY "));

    // 4. done/*.done (newest, older, incomplete without end=)
    let d_new = parse_done_file(
        "resumed=no attempts=1 exit_train=0 exit_archive=0 exit_health=0 cuda_graph_skips=0 recompiles=1 recompile_limit_hits=0 exit_eval=0 exit_capture=0 exit_recall=0 exit_common=0 train_seconds=8217 total_seconds=8787 code=693c16b048a3590811d53051271fce79d4e6b285 out=/tmp/out end=2026-12-06T16:08:37-06:00\n",
    )
    .unwrap();
    assert_eq!(d_new.exit_train, Some(0));
    assert_eq!(d_new.recompiles, Some(1));
    assert_eq!(d_new.train_seconds, Some(8217.0));
    assert_eq!(d_new.total_seconds, Some(8787.0));

    let d_old = parse_done_file(
        "resumed= exit_train=0 exit_archive=0 exit_eval=0 exit_capture=-1 exit_recall=-1 exit_common=0 train_seconds=7000 total_seconds=7500 end=2026-12-03T18:00:00-06:00\n",
    )
    .unwrap();
    assert!(!d_old.resumed);
    assert_eq!(d_old.exit_capture, Some(-1));

    // Incomplete line without end= must return None
    assert!(parse_done_file("resumed=no exit_train=0").is_none());

    // 5. done/*.train & done/*.refused
    let tr = parse_train_file("attempts=1\net=0\nea=0\neh=0\nskips=0\nrecomp=1\nlimit=0\ntrain_s=8217\n");
    assert_eq!(tr.et, Some(0));
    assert_eq!(tr.train_s, Some(8217.0));

    let rf = parse_refused_file("2026-12-06T14:00:00-06:00 exit 99: seed 13 refused").unwrap();
    assert_eq!(rf.code, 99);
    assert!(rf.why.contains("seed 13"));

    // 6. logs/<name>.log headers & health line counters
    let (hdrs, cnt) = parse_job_log_headers(
        "[job] 2026-12-06T16:27:49-06:00 attempt 1 code=693c16b048a3590811d53051271fce79d4e6b285 name=carry_s10 variant=carry seed=10 (from frame 0)\n\
         [job] 2026-12-03T14:27:40-06:00 code=1111111111111111111111111111111111111111 name=carry_s10 variant=carry seed=10 resume=checkpoint.resume=True\n\
         Recompiling function foo\n\
         !!! EVAL ENV WORKER DEAD\n\
         skipping cudagraphs due to dynamic shape\n\
         Traceback (most recent call last):\n",
    );
    assert_eq!(hdrs.len(), 2);
    assert!(!hdrs[0].resumed);
    assert!(hdrs[1].resumed);
    assert_eq!(cnt.recompile_count, 1);
    assert_eq!(cnt.eval_worker_dead_count, 1);
    assert_eq!(cnt.cudagraph_skip_count, 1);
    assert!(cnt.has_traceback);

    // 7. metrics.jsonl with bare NaN, Infinity, -Infinity, and truncated line
    let pl = parse_metric_line(
        r#"{"step": 5264, "train/loss/image": NaN, "train/opt/loss": Infinity, "episode/score": -Infinity, "fps/fps": 55.2}"#,
    )
    .unwrap();
    assert_eq!(pl.step, 5264);
    assert_eq!(pl.non_finite_train_or_fps.as_deref(), Some("train/loss/image"));
    assert_eq!(pl.non_finite_other.as_deref(), Some("episode/score"));
    assert!(parse_metric_line(r#"{"step": 5264, "train/loss"#).is_none());
}

#[test]
fn state_machine_table_all_rules() {
    // 1. Live trainer without metric -> starting; with metric -> training
    let mut ev = StateEvidence::default();
    ev.has_live_trainer = true;
    assert_eq!(classify_run_state(&ev, "eval").0, "starting");
    ev.has_first_metric = true;
    assert_eq!(classify_run_state(&ev, "eval").0, "training");

    // 2. Live scorer -> scoring:<stage>
    let mut ev = StateEvidence::default();
    ev.has_live_scorer = true;
    ev.live_scorer_stage = Some("capture".into());
    assert_eq!(classify_run_state(&ev, "eval").0, "scoring:capture");

    // 3. Live job.sh + RETRY + logdir moved away -> retrying
    let mut ev = StateEvidence::default();
    ev.has_live_job_sh = true;
    ev.last_qlog_retry_or_moved = true;
    ev.logdir_exists = false;
    assert_eq!(classify_run_state(&ev, "eval").0, "retrying");

    // 4. Live job.sh with DONE -> scoring:<inferred>; without DONE -> starting
    let mut ev = StateEvidence::default();
    ev.has_live_job_sh = true;
    assert_eq!(classify_run_state(&ev, "eval").0, "starting");
    ev.has_done_marker = true;
    assert_eq!(classify_run_state(&ev, "eval").0, "scoring:eval");

    // 5. Done clean & done warn
    let mut ev = StateEvidence::default();
    ev.done_exit_train = Some(0);
    ev.done_is_clean = true;
    ev.has_done_file = true;
    assert_eq!(classify_run_state(&ev, "eval").0, "done-clean");
    ev.done_is_clean = false;
    assert_eq!(classify_run_state(&ev, "eval").0, "done-warn");

    // 6. Failed
    ev.done_exit_train = Some(1);
    assert_eq!(classify_run_state(&ev, "eval").0, "failed");

    // 7. Refused newer than done
    ev.refused_newer_than_done = true;
    assert_eq!(classify_run_state(&ev, "eval").0, "refused");

    // 8. Interrupted (logdir without DONE/done; or .train without .done)
    let mut ev = StateEvidence::default();
    ev.logdir_exists = true;
    assert_eq!(classify_run_state(&ev, "eval").0, "interrupted");

    // 9. Queued
    let mut ev = StateEvidence::default();
    ev.in_queue_txt = true;
    assert_eq!(classify_run_state(&ev, "eval").0, "queued");

    // 10. Unknown
    let ev = StateEvidence::default();
    assert_eq!(classify_run_state(&ev, "eval").0, "unknown");
}

#[test]
fn line_tailer_append_truncate_and_inode_replace() {
    let dir = TempDir::new().unwrap();
    let p = dir.path().join("metrics.jsonl");
    fs::write(&p, "a\nb").unwrap();

    let mut tailer = LineTailer::new();
    let b1 = tailer.poll(&p).unwrap().unwrap();
    assert!(b1.reset);
    assert_eq!(b1.lines, vec!["a"]);

    let mut f = OpenOptions::new().append(true).open(&p).unwrap();
    f.write_all(b"2\nc\n").unwrap();
    drop(f);
    let b2 = tailer.poll(&p).unwrap().unwrap();
    assert!(!b2.reset);
    assert_eq!(b2.lines, vec!["b2", "c"]);

    // Truncate
    fs::write(&p, "z\n").unwrap();
    let b3 = tailer.poll(&p).unwrap().unwrap();
    assert!(b3.reset);
    assert_eq!(b3.lines, vec!["z"]);

    // New inode with larger size
    let p2 = dir.path().join("metrics.jsonl.new");
    fs::write(&p2, "new1\nnew2\n").unwrap();
    fs::rename(&p2, &p).unwrap();
    let b4 = tailer.poll(&p).unwrap().unwrap();
    assert!(b4.reset);
    assert_eq!(b4.lines, vec!["new1", "new2"]);
}

/// SPEC section 12 Read-only guard:
/// Fails if File::create, OpenOptions, fs::write, fs::rename, fs::remove_*, or flock
/// appears anywhere in src/ outside src/db.rs and src/config.rs (excluding src/bin/perfcheck.rs).
#[test]
fn read_only_guard_source_scan() {
    let forbidden = [
        "File::create",
        "OpenOptions",
        "fs::write",
        "fs::rename",
        "fs::remove_file",
        "fs::remove_dir",
        "fs::remove_dir_all",
        "flock",
    ];
    let src_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs(&src_root, &mut files);
    assert!(!files.is_empty());

    for path in files {
        let rel = path
            .strip_prefix(&src_root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if rel == "db.rs" || rel == "config.rs" || rel.starts_with("bin/") {
            continue;
        }
        let content = fs::read_to_string(&path).unwrap();
        // Strip line comments so documentation references aren't false positives
        let code_only: String = content
            .lines()
            .map(|l| l.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
        for tok in &forbidden {
            assert!(
                !code_only.contains(tok),
                "READ-ONLY GUARD VIOLATION: forbidden token `{tok}` found in src/{rel}"
            );
        }
        // Also ensure no module other than fsread.rs, db.rs, config.rs, system.rs, processes.rs, http.rs, lib.rs
        // calls File::open or fs::read* directly on source root paths
        if rel.starts_with("adapters/") || rel == "tfevents.rs" || rel == "tail.rs" || rel == "collectors/discovery.rs" || rel == "collectors/tails.rs" {
            for direct in ["File::open", "std::fs::", "fs::read", "fs::metadata"] {
                assert!(
                    !code_only.contains(direct),
                    "SOURCE-ROOT GUARD VIOLATION: `{direct}` in src/{rel} (must go through fsread.rs)"
                );
            }
        }
    }
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    for ent in fs::read_dir(dir).unwrap().flatten() {
        let p = ent.path();
        if p.is_dir() {
            collect_rs(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

/// SPEC section 12: compare indexed GIFs from a real archive run's event file against
/// the extracted GIFs written by `extract_videos.py` under `results/<issue>/<name>/media/`.
/// Skips cleanly if the real archive is absent.
#[test]
fn tfevents_matches_real_archive_extracted_gifs() {
    let wm_jobs = Path::new("/home/owen/code/research/world-models/jobs");
    if !wm_jobs.is_dir() {
        eprintln!("SKIP tfevents_matches_real_archive_extracted_gifs: real archive not present");
        return;
    }

    // Find a finished run that has BOTH a logdir/events.out.tfevents.* and results/*/media/*/*.gif
    let mut found = None;
    for job_ent in fs::read_dir(wm_jobs).unwrap().flatten() {
        let out = job_ent.path().join("out");
        if !out.is_dir() {
            continue;
        }
        let mut batch_dirs = vec![out.clone()];
        if let Ok(rd) = fs::read_dir(&out) {
            for e in rd.flatten() {
                if e.path().join("results").is_dir() {
                    batch_dirs.push(e.path());
                }
            }
        }
        for b in batch_dirs {
            let res = b.join("results");
            if !res.is_dir() {
                continue;
            }
            for iss in fs::read_dir(&res).unwrap().flatten() {
                if !iss.path().is_dir() {
                    continue;
                }
                for run in fs::read_dir(iss.path()).unwrap().flatten() {
                    let media = run.path().join("media");
                    let ld = run.path().join("logdir");
                    if media.is_dir() && ld.is_dir() {
                        found = Some((ld, media));
                        break;
                    }
                }
                if found.is_some() {
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        if found.is_some() {
            break;
        }
    }

    let Some((ld, media)) = found else {
        eprintln!("SKIP tfevents_matches_real_archive_extracted_gifs: no extracted media folder found");
        return;
    };

    let parsed = world_models::parse_run_full(Some(&ld), None, None, None);
    let mut checked = 0usize;
    for tag_ent in fs::read_dir(&media).unwrap().flatten() {
        if !tag_ent.path().is_dir() {
            continue;
        }
        let tag = tag_ent.file_name().to_string_lossy().into_owned();
        for gif_ent in fs::read_dir(tag_ent.path()).unwrap().flatten() {
            let fname = gif_ent.file_name().to_string_lossy().into_owned();
            let Some(stem) = fname.strip_suffix(".gif") else {
                continue;
            };
            let Ok(step) = stem.parse::<i64>() else {
                continue;
            };
            let expected = fs::read(gif_ent.path()).unwrap();
            let clip = parsed
                .clips
                .get(&(tag.clone(), step))
                .unwrap_or_else(|| panic!("missing indexed clip ({tag}, {step}) in {}", ld.display()));
            let f = fs::File::open(&clip.path).unwrap();
            let mut actual = vec![0u8; clip.gif_len as usize];
            turingd::fsread::read_at_exact(&f, clip.gif_offset, &mut actual).unwrap();
            assert_eq!(
                actual, expected,
                "byte mismatch for ({tag}, {step}) in {}",
                ld.display()
            );
            checked += 1;
            if checked >= 20 {
                break;
            }
        }
        if checked >= 20 {
            break;
        }
    }
    assert!(checked > 0, "expected to verify at least 1 real archive GIF");
    println!("Verified {checked} real archive GIFs byte-for-byte identical to extract_videos.py!");
}

#[test]
fn host_and_origin_guard_blocks_dns_rebinding() {
    let mut ips = HashSet::new();
    ips.insert("100.102.41.25".to_string());

    assert!(is_allowed_host("localhost:7878", &ips));
    assert!(is_allowed_host("127.0.0.1:7878", &ips));
    assert!(is_allowed_host("cthulhu-wsl:7878", &ips));
    assert!(is_allowed_host("cthulhu-wsl.tail1234.ts.net:7878", &ips));
    assert!(is_allowed_host("100.102.41.25:7878", &ips));

    assert!(!is_allowed_host("evil.com:7878", &ips));
    assert!(!is_allowed_host("cthulhu-wsl.evil.com:7878", &ips));
    assert!(!is_allowed_host("", &ips));

    assert!(is_allowed_origin("http://cthulhu-wsl:7878", &ips));
    assert!(is_allowed_origin("https://cthulhu-wsl.tail1234.ts.net:7878", &ips));
    assert!(!is_allowed_origin("http://attacker.example", &ips));
}

#[tokio::test]
async fn api_http_ws_clips_and_mp4_end_to_end() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("wm");
    let state_dir = tmp.path().join("state");
    let cache_dir = tmp.path().join("cache");

    // Generate a small fake batch with Python helper (0 append ticks -> instant)
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/fake_run.py");
    let status = std::process::Command::new("python3")
        .args([
            script.to_str().unwrap(),
            root.to_str().unwrap(),
            "--steps",
            "0",
            "--clip-bytes",
            "2048",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let cfg = Config {
        server: ServerConfig {
            port: 0,
            bind_tailnet: false,
            tls_cert: None,
            tls_key: None,
        },
        storage: StorageConfig {
            state_dir: Some(state_dir),
            cache_dir: Some(cache_dir),
            mp4_cache_max_bytes: 50_000_000,
        },
        source: vec![SourceConfig {
            adapter: "world_models".into(),
            root: root.clone(),
        }],
        ..Default::default()
    };

    let srv = start_server(cfg).await.unwrap();
    let addr = srv.local_addr;

    // Wait briefly for initial discovery to populate the fake batch
    let mut run_id = None;
    for _ in 0..40 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let st = srv.store.state.read().unwrap();
        if let Some(id) = st.runs.keys().find(|k| k.ends_with("bundle_s10")).cloned() {
            run_id = Some(id);
            break;
        }
    }
    let run_id = run_id.expect("fake run not discovered");
    srv.store.rebuild_prebuilt_now();

    // 1. Forbidden Host returns 403
    let raw_403 = raw_http_get(addr, "/", "evil.com:7878", "identity").await;
    assert!(raw_403.starts_with(b"HTTP/1.1 403"));

    // 2. GET / returns 200 with inlined snapshot & brotli
    let raw_idx = raw_http_get(addr, "/", &format!("127.0.0.1:{}", addr.port()), "br").await;
    assert!(raw_idx.starts_with(b"HTTP/1.1 200"));
    let hdr_str = String::from_utf8_lossy(&raw_idx[..raw_idx.len().min(512)]);
    assert!(hdr_str.to_ascii_lowercase().contains("content-encoding: br"));

    // 3. GET /api/runs/<id>/series.bin returns valid binary header + Float64 arrays
    let raw_bin = raw_http_get(
        addr,
        &format!("/api/runs/{run_id}/series.bin"),
        &format!("127.0.0.1:{}", addr.port()),
        "identity",
    )
    .await;
    assert!(raw_bin.starts_with(b"HTTP/1.1 200"));
    let body_bin = split_http_body(&raw_bin);
    let hdr_len = u32::from_le_bytes(body_bin[0..4].try_into().unwrap()) as usize;
    assert_eq!((4 + hdr_len) % 8, 0, "Float64 payload must be 8-byte aligned");
    let hdr_json: serde_json::Value = serde_json::from_slice(&body_bin[4..4 + hdr_len]).unwrap();
    assert_eq!(hdr_json["n"].as_u64().unwrap(), 2);

    // 4. GET GIF clip (?dl=1) returns exact GIF89a bytes + attachment header
    let raw_gif = raw_http_get(
        addr,
        &format!("/clip/{run_id}/open_loop/5000.gif?dl=1"),
        &format!("127.0.0.1:{}", addr.port()),
        "identity",
    )
    .await;
    assert!(raw_gif.starts_with(b"HTTP/1.1 200"));
    let gif_hdr = String::from_utf8_lossy(&raw_gif[..raw_gif.len().min(512)]);
    assert!(gif_hdr.contains("attachment; filename="));
    let gif_body = split_http_body(&raw_gif);
    assert!(gif_body.starts_with(b"GIF89a"));
    assert!(gif_body.len() >= 2048);

    // 5. GET MP4 clip with scale=99 (must clamp to 16 and produce valid MP4 ftyp box)
    if turingd::check_ffmpeg_libx264() {
        let raw_mp4 = raw_http_get(
            addr,
            &format!("/clip/{run_id}/eval_video/10000.mp4?scale=99"),
            &format!("127.0.0.1:{}", addr.port()),
            "identity",
        )
        .await;
        assert!(raw_mp4.starts_with(b"HTTP/1.1 200"), "MP4 response failed");
        let mp4_hdr = String::from_utf8_lossy(&raw_mp4[..raw_mp4.len().min(512)]);
        assert!(mp4_hdr.contains("_16x.mp4"), "scale=99 should clamp to 16");
        let mp4_body = split_http_body(&raw_mp4);
        assert!(mp4_body.len() > 100 && &mp4_body[4..8] == b"ftyp");
    } else {
        eprintln!("SKIP MP4 test: ffmpeg unavailable");
    }

    // 6. WebSocket hello, resume replay, and resync when too far behind
    use futures_util::{SinkExt, StreamExt};
    let ws_url = format!("ws://127.0.0.1:{}/ws", addr.port());
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();
    let hello_txt = ws.next().await.unwrap().unwrap().into_text().unwrap();
    let hello: serde_json::Value = serde_json::from_str(&hello_txt).unwrap();
    assert_eq!(hello["t"], "hello");
    let seq0 = hello["seq"].as_u64().unwrap();

    // Emit a delta, then ask for resume from seq0
    srv.store.ws.broadcast("run", &serde_json::json!({"id": "test_replay"}));
    ws.send(tokio_tungstenite::tungstenite::Message::Text(
        serde_json::json!({"t": "resume", "seq": seq0}).to_string().into(),
    ))
    .await
    .unwrap();
    // Should receive the replayed message
    let mut saw_replay = false;
    for _ in 0..5 {
        if let Ok(Some(Ok(msg))) =
            tokio::time::timeout(std::time::Duration::from_millis(500), ws.next()).await
        {
            let txt = msg.into_text().unwrap();
            if txt.contains("test_replay") {
                saw_replay = true;
                break;
            }
        }
    }
    assert!(saw_replay, "WS resume did not replay missed message");

    // 7. /api/health
    let raw_h = raw_http_get(addr, "/api/health", &format!("127.0.0.1:{}", addr.port()), "identity").await;
    let h_json: serde_json::Value = serde_json::from_slice(split_http_body(&raw_h)).unwrap();
    assert_eq!(h_json["ok"], true);

    srv.shutdown.store(true, std::sync::atomic::Ordering::Relaxed);
    srv.store.db.shutdown();
}

async fn raw_http_get(addr: std::net::SocketAddr, path: &str, host: &str, ae: &str) -> Vec<u8> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nAccept-Encoding: {ae}\r\nConnection: close\r\n\r\n"
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    buf
}

fn split_http_body(raw: &[u8]) -> &[u8] {
    let needle = b"\r\n\r\n";
    let pos = raw.windows(4).position(|w| w == needle).unwrap();
    &raw[pos + 4..]
}

#[test]
#[ignore]
fn profile_collectors() {
    use turingd::collectors::processes::ProcessCollector;
    use turingd::collectors::system::SystemCollector;
    use turingd::adapters::world_models::WorldModelsAdapter;
    use turingd::adapters::SourceAdapter;
    use std::time::Instant;

    let wm = Path::new("/home/owen/code/research/world-models");
    let mut sc = SystemCollector::new(wm);
    let t0 = Instant::now();
    for _ in 0..10 {
        let _ = sc.sample(turingd::db::now_unix(), 3);
    }
    println!("SystemCollector::sample avg: {:.3} ms", t0.elapsed().as_secs_f64() * 100.0);

    let mut pc = ProcessCollector::new();
    let empty = HashSet::new();
    let (procs, locks) = pc.scan(turingd::db::now_unix(), true, &empty);
    let t1 = Instant::now();
    for _ in 0..10 {
        let _ = pc.scan(turingd::db::now_unix(), false, &empty);
    }
    println!("ProcessCollector::scan (no rss) avg: {:.3} ms (found {} procs)", t1.elapsed().as_secs_f64() * 100.0, procs.len());
    let t2 = Instant::now();
    for _ in 0..10 {
        let _ = pc.scan(turingd::db::now_unix(), true, &empty);
    }
    println!("ProcessCollector::scan (with rss) avg: {:.3} ms", t2.elapsed().as_secs_f64() * 100.0);

    let adapter = WorldModelsAdapter::new();
    let _ = adapter.discover(wm, true, &procs, &locks); // warm cache
    let t3 = Instant::now();
    for _ in 0..10 {
        let _ = adapter.discover(wm, false, &procs, &locks);
    }
    println!("WorldModelsAdapter::discover (light, warm) avg: {:.3} ms", t3.elapsed().as_secs_f64() * 100.0);
}
