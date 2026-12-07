fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,ui_wgpu=info")).init();
        let args: Vec<String> = std::env::args().skip(1).collect();
        ui_wgpu::run(ui_wgpu::Opts::parse(&args));
    }
}
