//! Axum HTTP + WebSocket routes, Host/Origin DNS-rebinding guard, pre-compressed static
//! asset serving, zero-copy `GET /`, streaming byte-range GIF clips, and cached ffmpeg MP4.

use crate::adapters::world_models;
use crate::db;
use crate::fsread;
use crate::store::{AppStore, PrebuiltPayload};
use crate::tfevents::ClipEntry;
use crate::ws::{ClientMsg, OutboundFrame};
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as AxPath, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, RwLock};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

pub mod embedded {
    include!(concat!(env!("OUT_DIR"), "/assets_generated.rs"));
}

pub struct HttpState {
    pub store: Arc<AppStore>,
    pub allowed_tailnet_ips: Arc<RwLock<HashSet<String>>>,
}

pub fn build_router(store: Arc<AppStore>, allowed_tailnet_ips: Arc<RwLock<HashSet<String>>>) -> Router {
    let state = Arc::new(HttpState {
        store,
        allowed_tailnet_ips,
    });
    Router::new()
        .route("/", get(get_index))
        .route("/assets/{*path}", get(get_asset))
        .route("/fonts/{*path}", get(get_font))
        .route("/api/snapshot", get(get_snapshot))
        .route("/api/runs/{id}/series.bin", get(get_run_series_bin))
        .route("/api/runs/{id}/config", get(get_run_config))
        .route("/api/runs/{id}/log", get(get_run_log))
        .route("/api/runs/{id}/proc", get(get_run_proc))
        .route("/api/sys", get(get_sys_history))
        .route("/api/health", get(get_health))
        .route("/api/events/ack", post(post_ack_events))
        .route("/clip/{run_id}/{tag}/{file}", get(get_clip))
        .route("/ws", get(ws_upgrade))
        .layer(middleware::from_fn_with_state(state.clone(), host_guard))
        .with_state(state)
}

pub fn is_allowed_host(host: &str, tailnet_ips: &HashSet<String>) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    // Strip optional :port (handling IPv6 [::1]:7878)
    let bare = if h.starts_with('[') {
        h.split(']').next().map(|s| format!("{s}]")).unwrap_or(h.clone())
    } else {
        h.split(':').next().unwrap_or(&h).to_string()
    };

    if bare == "localhost"
        || bare == "127.0.0.1"
        || bare == "[::1]"
        || bare == "cthulhu-wsl"
        || bare == "cthulhu"
    {
        return true;
    }
    if bare.starts_with("cthulhu-wsl.") && bare.ends_with(".ts.net") {
        return true;
    }
    if bare.starts_with("cthulhu.") && bare.ends_with(".ts.net") {
        return true;
    }
    if tailnet_ips.contains(&bare) || tailnet_ips.contains(bare.trim_matches(&['[', ']'][..])) {
        return true;
    }
    false
}

pub fn is_allowed_origin(origin: &str, tailnet_ips: &HashSet<String>) -> bool {
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .unwrap_or("");
    if rest.is_empty() {
        return false;
    }
    let host_part = rest.split('/').next().unwrap_or("");
    is_allowed_host(host_part, tailnet_ips)
}

async fn host_guard(
    State(st): State<Arc<HttpState>>,
    req: Request,
    next: Next,
) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let allowed = {
        let ips = st.allowed_tailnet_ips.read().unwrap();
        is_allowed_host(host, &ips)
    };
    if !allowed {
        return (StatusCode::FORBIDDEN, "forbidden host").into_response();
    }
    next.run(req).await
}

fn negotiate_encoding(headers: &HeaderMap) -> &'static str {
    let ae = headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if ae.contains("br") {
        "br"
    } else if ae.contains("gzip") {
        "gzip"
    } else {
        "identity"
    }
}

fn respond_prebuilt(
    payload: &PrebuiltPayload,
    content_type: &'static str,
    cache_control: &'static str,
    headers: &HeaderMap,
) -> Response {
    let enc = negotiate_encoding(headers);
    let (body, enc_hdr) = match enc {
        "br" => (payload.br.clone(), Some("br")),
        "gzip" => (payload.gz.clone(), Some("gzip")),
        _ => (payload.raw.clone(), None),
    };
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, cache_control)
        .header(header::VARY, "Accept-Encoding")
        .header(header::CONTENT_LENGTH, body.len());
    if let Some(eh) = enc_hdr {
        builder = builder.header(header::CONTENT_ENCODING, eh);
    }
    builder.body(Body::from(body)).unwrap()
}

async fn get_index(State(st): State<Arc<HttpState>>, headers: HeaderMap) -> Response {
    let pre = st.store.get_prebuilt_index();
    respond_prebuilt(&pre, "text/html; charset=utf-8", "no-cache", &headers)
}

async fn get_snapshot(State(st): State<Arc<HttpState>>, headers: HeaderMap) -> Response {
    let pre = st.store.get_prebuilt_snapshot();
    respond_prebuilt(
        &pre,
        "application/json; charset=utf-8",
        "no-cache",
        &headers,
    )
}

async fn get_asset(AxPath(path): AxPath<String>, headers: HeaderMap) -> Response {
    serve_embedded(&format!("assets/{path}"), &headers)
}

async fn get_font(AxPath(path): AxPath<String>, headers: HeaderMap) -> Response {
    serve_embedded(&format!("fonts/{path}"), &headers)
}

fn serve_embedded(rel: &str, headers: &HeaderMap) -> Response {
    let Some(asset) = embedded::ASSETS.iter().find(|a| a.path == rel) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let enc = negotiate_encoding(headers);
    let (bytes, enc_hdr) = match enc {
        "br" if asset.br.is_some() => (asset.br.unwrap(), Some("br")),
        "gzip" if asset.gz.is_some() => (asset.gz.unwrap(), Some("gzip")),
        _ => (asset.raw, None),
    };
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, asset.content_type)
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .header(header::VARY, "Accept-Encoding")
        .header(header::CONTENT_LENGTH, bytes.len());
    if let Some(eh) = enc_hdr {
        builder = builder.header(header::CONTENT_ENCODING, eh);
    }
    builder.body(Body::from(Bytes::from_static(bytes))).unwrap()
}

async fn get_run_series_bin(
    State(st): State<Arc<HttpState>>,
    AxPath(id): AxPath<String>,
) -> Response {
    let store = st.store.clone();
    let res = tokio::task::spawn_blocking(move || {
        let parsed_lock = store.get_or_parse_run_sync(&id)?;
        let parsed = parsed_lock.read().unwrap();
        Some(world_models::encode_series_binary(&parsed))
    })
    .await
    .ok()
    .flatten();

    match res {
        Some(bin) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .header(header::CACHE_CONTROL, "no-cache")
            .header(header::CONTENT_LENGTH, bin.len())
            .body(Body::from(bin))
            .unwrap(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn get_run_config(
    State(st): State<Arc<HttpState>>,
    AxPath(id): AxPath<String>,
) -> Response {
    let store = st.store.clone();
    let res = tokio::task::spawn_blocking(move || {
        let files = store.run_files(&id)?;
        let ld = files.logdir?;
        Some(world_models::read_run_config_payload(&ld))
    })
    .await
    .ok()
    .flatten();

    match res {
        Some(cfg) => axum::Json(cfg).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
struct LogQuery {
    #[serde(default = "default_log_file")]
    file: String,
    before: Option<u64>,
    #[serde(default = "default_log_limit")]
    limit: usize,
}
fn default_log_file() -> String {
    "train".into()
}
fn default_log_limit() -> usize {
    400
}

async fn get_run_log(
    State(st): State<Arc<HttpState>>,
    AxPath(id): AxPath<String>,
    Query(q): Query<LogQuery>,
) -> Response {
    let store = st.store.clone();
    let res = tokio::task::spawn_blocking(move || {
        let files = store.run_files(&id)?;
        let path: PathBuf = match q.file.as_str() {
            "train" => files.train_log?,
            "post" => files.post_log?,
            "queue" => files.queue_log?,
            "console" => files.console_log?,
            _ => return None,
        };
        let (lines, next_before, has_more, size) =
            fsread::read_log_chunk(&path, q.before, q.limit).ok()?;
        Some(serde_json::json!({
            "file": q.file,
            "lines": lines,
            "next_before": next_before,
            "has_more": has_more,
            "size": size,
        }))
    })
    .await
    .ok()
    .flatten();

    match res {
        Some(v) => axum::Json(v).into_response(),
        None => axum::Json(serde_json::json!({
            "file": "missing",
            "lines": [],
            "next_before": 0,
            "has_more": false,
            "size": 0,
        }))
        .into_response(),
    }
}

#[derive(Deserialize)]
struct SpanQuery {
    from: Option<f64>,
    to: Option<f64>,
}

async fn get_run_proc(
    State(st): State<Arc<HttpState>>,
    AxPath(id): AxPath<String>,
    Query(q): Query<SpanQuery>,
) -> Response {
    let store = st.store.clone();
    let now = db::now_unix();
    let from = q.from.unwrap_or(now - 3600.0 * 4.0);
    let to = q.to.unwrap_or(now);
    let rows = tokio::task::spawn_blocking(move || store.db.query_proc_history(&id, from, to))
        .await
        .unwrap_or_default();
    axum::Json(rows).into_response()
}

async fn get_sys_history(
    State(st): State<Arc<HttpState>>,
    Query(q): Query<SpanQuery>,
) -> Response {
    let store = st.store.clone();
    let now = db::now_unix();
    let to = q.to.unwrap_or(now);
    let from = q.from.unwrap_or(to - 3600.0);
    let res = tokio::task::spawn_blocking(move || store.db.query_sys_history(from, to))
        .await
        .ok()
        .and_then(|r| r.ok());
    match res {
        Some(data) => axum::Json(data).into_response(),
        None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn post_ack_events(State(st): State<Arc<HttpState>>) -> Response {
    st.store.ack_all_events();
    StatusCode::NO_CONTENT.into_response()
}

async fn get_health(State(st): State<Arc<HttpState>>) -> Response {
    let (p50, p99) = st.store.loop_lag.lock().unwrap().percentiles();
    let rss_mb = read_self_rss_mb();
    let uptime_s = st.store.start_instant.elapsed().as_secs_f64();
    let (runs_count, batches_count) = {
        let s = st.store.state.read().unwrap();
        (s.runs.len(), s.batches.len())
    };
    axum::Json(serde_json::json!({
        "ok": true,
        "uptime_s": uptime_s,
        "loop_lag_p50_ms": p50,
        "loop_lag_p99_ms": p99,
        "rss_mb": rss_mb,
        "clients": st.store.ws.client_count(),
        "seq": st.store.ws.current_seq(),
        "batches": batches_count,
        "runs": runs_count,
        "ffmpeg_ok": st.store.ffmpeg_ok.load(std::sync::atomic::Ordering::Relaxed),
        "last_sys_ts": st.store.last_sys_ts.load(std::sync::atomic::Ordering::Relaxed),
        "last_proc_ts": st.store.last_proc_ts.load(std::sync::atomic::Ordering::Relaxed),
        "last_disc_ts": st.store.last_disc_ts.load(std::sync::atomic::Ordering::Relaxed),
        "last_tail_ts": st.store.last_tail_ts.load(std::sync::atomic::Ordering::Relaxed),
    }))
    .into_response()
}

fn read_self_rss_mb() -> f64 {
    let Ok(statm) = std::fs::read_to_string("/proc/self/statm") else {
        return 0.0;
    };
    let rss_pages: u64 = statm
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let page_sz = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as f64;
    (rss_pages as f64 * page_sz) / (1024.0 * 1024.0)
}

#[derive(Deserialize)]
struct ClipQuery {
    dl: Option<u8>,
    scale: Option<u32>,
}

async fn get_clip(
    State(st): State<Arc<HttpState>>,
    AxPath((run_id, tag, file)): AxPath<(String, String, String)>,
    Query(q): Query<ClipQuery>,
) -> Response {
    let (step_str, is_mp4) = if let Some(s) = file.strip_suffix(".gif") {
        (s, false)
    } else if let Some(s) = file.strip_suffix(".mp4") {
        (s, true)
    } else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(step) = step_str.parse::<i64>() else {
        return StatusCode::BAD_REQUEST.into_response();
    };

    // Resolve ClipEntry (retry once with cache invalidation on inode/magic mismatch per SPEC 7.3)
    let store = st.store.clone();
    let rid_c = run_id.clone();
    let tag_c = tag.clone();
    let resolved = tokio::task::spawn_blocking(move || {
        resolve_valid_clip(&store, &rid_c, &tag_c, step)
    })
    .await
    .ok()
    .flatten();

    let Some((clip, run_short_name)) = resolved else {
        return StatusCode::NOT_FOUND.into_response();
    };

    if is_mp4 {
        return serve_clip_mp4(st, clip, &run_short_name, q.scale).await;
    }

    // Stream GIF directly from event file's byte range in 64 KB chunks for <0.5 ms TTFB!
    let total_len = clip.gif_len;
    let file_path = clip.path.clone();
    let base_off = clip.gif_offset;
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(8);

    tokio::task::spawn_blocking(move || {
        let Ok(f) = fsread::open_ro(&file_path) else {
            return;
        };
        let mut remaining = total_len;
        let mut off = base_off;
        while remaining > 0 {
            let chunk_sz = remaining.min(65536) as usize;
            let mut buf = vec![0u8; chunk_sz];
            match fsread::read_at_exact(&f, off, &mut buf) {
                Ok(()) => {
                    if tx.blocking_send(Ok(Bytes::from(buf))).is_err() {
                        break;
                    }
                    off += chunk_sz as u64;
                    remaining -= chunk_sz as u64;
                }
                Err(e) => {
                    let _ = tx.blocking_send(Err(e));
                    break;
                }
            }
        }
    });

    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    });

    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/gif")
        .header(header::CONTENT_LENGTH, total_len)
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable");

    if q.dl == Some(1) {
        let safe_run = sanitize_filename(&run_short_name);
        let safe_tag = sanitize_filename(&tag);
        let disp = format!("attachment; filename=\"{safe_run}_{safe_tag}_{step:08}.gif\"");
        if let Ok(hv) = HeaderValue::from_str(&disp) {
            builder = builder.header(header::CONTENT_DISPOSITION, hv);
        }
    }

    builder.body(Body::from_stream(stream)).unwrap()
}

fn resolve_valid_clip(
    store: &Arc<AppStore>,
    run_id: &str,
    tag: &str,
    step: i64,
) -> Option<(ClipEntry, String)> {
    let run_short = store
        .state
        .read()
        .unwrap()
        .runs
        .get(run_id)
        .map(|r| r.name.clone())
        .unwrap_or_else(|| run_id.to_string());

    for attempt in 0..2 {
        if attempt == 1 {
            store.invalidate_run_cache(run_id);
        }
        let parsed_lock = store.get_or_parse_run_sync(run_id)?;
        let clip_opt = parsed_lock
            .read()
            .unwrap()
            .clips
            .get(&(tag.to_string(), step))
            .cloned();
        let Some(clip) = clip_opt else {
            continue;
        };
        if validate_clip_on_disk(&clip) {
            return Some((clip, run_short));
        }
    }
    None
}

fn validate_clip_on_disk(clip: &ClipEntry) -> bool {
    let Ok(f) = fsread::open_ro(&clip.path) else {
        return false;
    };
    let Ok(meta) = f.metadata() else {
        return false;
    };
    let id = fsread::FileIdentity::from_meta(&meta);
    if id.dev != clip.dev || id.ino != clip.ino {
        return false;
    }
    if clip.gif_len < 6 || clip.gif_offset.saturating_add(clip.gif_len) > id.size {
        return false;
    }
    let mut magic = [0u8; 4];
    fsread::read_at_exact(&f, clip.gif_offset, &mut magic).is_ok() && &magic == b"GIF8"
}

fn default_mp4_scale(clip: &ClipEntry) -> u32 {
    if clip.tag == "open_loop" {
        return 4;
    }
    let short = clip.width.min(clip.height);
    if short > 0 {
        ((512 + short - 1) / short).clamp(1, 16)
    } else {
        8
    }
}

async fn serve_clip_mp4(
    st: Arc<HttpState>,
    clip: ClipEntry,
    run_short_name: &str,
    scale_req: Option<u32>,
) -> Response {
    if !st.store.ffmpeg_ok.load(std::sync::atomic::Ordering::Relaxed) {
        return (StatusCode::SERVICE_UNAVAILABLE, "ffmpeg unavailable").into_response();
    }
    let scale = scale_req
        .map(|s| s.clamp(1, 16))
        .unwrap_or_else(|| default_mp4_scale(&clip));

    let cache_dir = st.store.config.mp4_cache_dir();
    if let Err(e) = db::ensure_mp4_cache_dir(&cache_dir) {
        return (StatusCode::INTERNAL_SERVER_ERROR, e).into_response();
    }
    let cache_key = format!(
        "{}_{}_{}_{}_{}_s{}",
        clip.dev, clip.ino, clip.gif_offset, clip.gif_len, clip.step, scale
    );
    let dest = cache_dir.join(format!("{cache_key}.mp4"));

    if !dest.is_file() {
        // One conversion at a time (SPEC 9.11)
        let _permit = match st.store.mp4_sem.acquire().await {
            Ok(p) => p,
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        };

        // Re-check cache after acquiring semaphore
        if !dest.is_file() {
            // Read GIF bytes from source on blocking thread (ffmpeg never receives a path in world-models!)
            let clip_c = clip.clone();
            let gif_bytes = match tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
                let f = fsread::open_ro(&clip_c.path).map_err(|e| e.to_string())?;
                let mut buf = vec![0u8; clip_c.gif_len as usize];
                fsread::read_at_exact(&f, clip_c.gif_offset, &mut buf)
                    .map_err(|e| e.to_string())?;
                Ok(buf)
            })
            .await
            {
                Ok(Ok(b)) => b,
                _ => return StatusCode::NOT_FOUND.into_response(),
            };

            let tmp = db::mp4_temp_path(&cache_dir, &cache_key);
            let vf = format!("scale=iw*{scale}:ih*{scale}:flags=neighbor");
            let mut child = match Command::new("nice")
                .args([
                    "-n",
                    "19",
                    "ffmpeg",
                    "-y",
                    "-loglevel",
                    "error",
                    "-f",
                    "gif",
                    "-i",
                    "pipe:0",
                    "-vf",
                    &vf,
                    "-c:v",
                    "libx264",
                    "-preset",
                    "veryfast",
                    "-crf",
                    "18",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                    "-threads",
                    "2",
                ])
                .arg(&tmp)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    return (StatusCode::INTERNAL_SERVER_ERROR, format!("spawn ffmpeg: {e}"))
                        .into_response();
                }
            };

            if let Some(mut stdin) = child.stdin.take() {
                let write_res = tokio::time::timeout(
                    std::time::Duration::from_secs(30),
                    stdin.write_all(&gif_bytes),
                )
                .await;
                drop(stdin);
                if write_res.is_err() {
                    let _ = child.kill().await;
                    db::remove_temp_file(&tmp);
                    return (StatusCode::GATEWAY_TIMEOUT, "ffmpeg stdin timeout").into_response();
                }
            }

            let wait_res = tokio::time::timeout(
                std::time::Duration::from_secs(60),
                child.wait_with_output(),
            )
            .await;

            match wait_res {
                Ok(Ok(out)) if out.status.success() => {
                    let max_b = st.store.config.storage.mp4_cache_max_bytes;
                    if let Err(e) = db::finalize_mp4_cache(&tmp, &dest, &cache_dir, max_b) {
                        db::remove_temp_file(&tmp);
                        return (StatusCode::INTERNAL_SERVER_ERROR, e).into_response();
                    }
                }
                Ok(Ok(out)) => {
                    db::remove_temp_file(&tmp);
                    let msg = String::from_utf8_lossy(&out.stderr).into_owned();
                    return (StatusCode::INTERNAL_SERVER_ERROR, format!("ffmpeg failed: {msg}"))
                        .into_response();
                }
                _ => {
                    db::remove_temp_file(&tmp);
                    return (StatusCode::GATEWAY_TIMEOUT, "ffmpeg conversion timed out")
                        .into_response();
                }
            }
        }
    }

    let dest_c = dest.clone();
    let mp4_bytes = match tokio::task::spawn_blocking(move || std::fs::read(&dest_c)).await {
        Ok(Ok(b)) => b,
        _ => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let safe_run = sanitize_filename(run_short_name);
    let safe_tag = sanitize_filename(&clip.tag);
    let disp = format!(
        "attachment; filename=\"{safe_run}_{safe_tag}_{:08}_{scale}x.mp4\"",
        clip.step
    );
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "video/mp4")
        .header(header::CONTENT_LENGTH, mp4_bytes.len())
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .header(header::CONTENT_DISPOSITION, disp)
        .body(Body::from(mp4_bytes))
        .unwrap()
}

fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

async fn ws_upgrade(
    State(st): State<Arc<HttpState>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        let ips = st.allowed_tailnet_ips.read().unwrap().clone();
        if !is_allowed_origin(origin, &ips) {
            return (StatusCode::FORBIDDEN, "forbidden origin").into_response();
        }
    }
    ws.on_upgrade(move |socket| handle_ws(st, socket))
}

async fn handle_ws(st: Arc<HttpState>, socket: WebSocket) {
    let hub = st.store.ws.clone();
    let (client_id, mut rx) = hub.register();
    let (mut sender, mut receiver) = socket.split();

    // Send hello immediately
    let hello = hub.hello_frame();
    if sender
        .send(Message::Text(String::from_utf8_lossy(&hello).into_owned().into()))
        .await
        .is_err()
    {
        hub.unregister(client_id);
        return;
    }

    let (direct_tx, mut direct_rx) = tokio::sync::mpsc::channel::<Bytes>(64);

    let send_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                Some(b) = direct_rx.recv() => {
                    let s = String::from_utf8_lossy(&b).into_owned();
                    if sender.send(Message::Text(s.into())).await.is_err() {
                        break;
                    }
                }
                Some(OutboundFrame::Text(b)) = rx.recv() => {
                    let s = String::from_utf8_lossy(&b).into_owned();
                    if sender.send(Message::Text(s.into())).await.is_err() {
                        break;
                    }
                }
                else => break,
            }
        }
    });

    while let Some(Ok(msg)) = receiver.next().await {
        match msg {
            Message::Text(txt) => {
                if let Ok(cm) = serde_json::from_str::<ClientMsg>(&txt) {
                    match cm {
                        ClientMsg::Sub { run, log } => {
                            hub.set_subscription(client_id, Some(run), log);
                        }
                        ClientMsg::Unsub => {
                            hub.set_subscription(client_id, None, None);
                        }
                        ClientMsg::Resume { seq } => match hub.replay_since(seq) {
                            Some(frames) => {
                                for f in frames {
                                    if direct_tx.send(f).await.is_err() {
                                        break;
                                    }
                                }
                            }
                            None => {
                                let _ = direct_tx.send(hub.resync_frame()).await;
                            }
                        },
                    }
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    send_task.abort();
    hub.unregister(client_id);
}
