//! Lumen: 局域网媒体中心。启动、后台索引、自动化任务与优雅退出。
use lumen::config::Config;
use lumen::db::Db;
use lumen::scanner::scan_library;
use lumen::state::AppState;
use lumen::build_router;
use std::error::Error;
use std::io::Write;
use std::sync::Arc;

#[tokio::main]
async fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    if let Err(error) = run().await {
        eprintln!("\nLumen 无法启动：{error}\n");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let config = Config::from_env();
    std::fs::create_dir_all(&config.data_dir).map_err(|e| format!("无法创建数据目录 {}：{e}", config.data_dir.display()))?;
    let db_path = config.data_dir.join("lumen.db");
    let db = Db::open(&db_path).map_err(|e| format!("无法打开数据库 {}：{e}", db_path.display()))?;
    let state = AppState::new(db, config)?;

    let existing: Vec<String> = state.db.list_libraries()?.into_iter().map(|l| l.name.to_ascii_lowercase()).collect();
    for seed in &state.config.seed_libraries {
        if existing.contains(&seed.name.to_ascii_lowercase()) { continue; }
        let paths: Vec<String> = seed.paths.iter().filter(|p| p.is_dir()).map(|p| p.to_string_lossy().to_string()).collect();
        if paths.is_empty() { log::warn!("跳过预置媒体库「{}」：目录不存在", seed.name); continue; }
        match state.db.add_library(&seed.name, &seed.collection_type, &paths) {
            Ok(lib) => log::info!("已添加媒体库「{}」（{} 个目录）", lib.name, paths.len()),
            Err(e) => log::warn!("无法添加媒体库「{}」：{e}", seed.name),
        }
    }

    if state.config.scan_on_start {
        let scan_state = Arc::clone(&state);
        tokio::spawn(async move {
            if let Ok(libs) = scan_state.db.list_libraries() {
                for lib in libs {
                    match scan_library(&scan_state, &lib.id).await {
                        Ok(s) => log::info!("已扫描「{}」：{} 个条目、{} 个媒体文件，耗时 {} ms", s.library_name, s.item_count, s.media_files, s.duration_ms),
                        Err(e) => log::warn!("扫描「{}」失败：{e}", lib.name),
                    }
                }
            }
        });
    }

    lumen::automation::spawn_worker(Arc::clone(&state));

    let listener = tokio::net::TcpListener::bind(&state.config.bind).await.map_err(|e| format!("无法监听 {}：{e}", state.config.bind))?;
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(8096);
    let router = build_router(Arc::clone(&state));
    println!();
    println!("  LUMEN 轻量媒体中心  v{}", env!("CARGO_PKG_VERSION"));
    println!("  ──────────────────────────────────────────────────────");
    println!("  网页入口    http://localhost:{port}");
    println!("  Emby API    http://localhost:{port}/emby");
    println!("  数据目录    {}", state.config.data_dir.display());
    println!("  访问模式    局域网免登录（无需账号、密码或 HTTPS）");
    println!("  播放方式    原文件直连；纯 Rust 原生探测，不含转码或外部媒体工具");
    println!("  自动化      订阅 / Telegram / 115 官方接口 / 直链 / 字幕站");
    println!("  服务 ID     {}", state.server_id);
    println!();
    let _ = std::io::stdout().flush();

    axum::serve(listener, router).with_graceful_shutdown(shutdown_signal()).await?;
    log::info!("正在退出");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async { let _ = tokio::signal::ctrl_c().await; };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) { signal.recv().await; }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = terminate => {} }
}
