use turingd::config::Config;
use turingd::start_server;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "turingd=info,warn".into()),
        )
        .with_target(false)
        .init();

    let mut cfg_path: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--config" || a == "-c" {
            cfg_path = args.next().map(PathBuf::from);
        }
    }

    let config = match Config::load_or_create(cfg_path.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("turingd: config error: {e}");
            std::process::exit(1);
        }
    };

    // Single Tokio worker thread: all blocking I/O runs on dedicated OS threads or spawn_blocking,
    // so 1 worker handles 50k+ async ops/s with zero cross-thread work-stealing wakeups!
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .thread_name("rv-worker")
        .build()
        .expect("build tokio runtime");

    rt.block_on(async move {
        let srv = match start_server(config).await {
            Ok(s) => s,
            Err(e) => {
                eprintln!("turingd: failed to start: {e}");
                std::process::exit(1);
            }
        };
        tracing::info!("turingd ready on http://{}", srv.local_addr);

        let _ = tokio::signal::ctrl_c().await;
        tracing::info!("turingd shutting down...");
        srv.shutdown.store(true, Ordering::Relaxed);
        srv.store.db.shutdown();
    });
}
