//! Lumen server executable: bootstrap, background indexing and graceful shutdown.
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
        eprintln!("\nLumen could not start: {error}\n");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let config = Config::from_env();
    std::fs::create_dir_all(&config.data_dir).map_err(|e| format!("cannot create data directory {}: {e}", config.data_dir.display()))?;
    let db_path = config.data_dir.join("lumen.db");
    let db = Db::open(&db_path).map_err(|e| format!("cannot open database {}: {e}", db_path.display()))?;
    let (admin, generated_password) = db.ensure_admin(&config.admin_user, config.admin_password.as_deref())?;
    let admin_name = admin.name.clone();
    let state = AppState::new(db, config)?;

    // Optional first-run libraries from LUMEN_MOVIES / LUMEN_TVSHOWS / LUMEN_MUSIC.
    let existing: Vec<String> = state.db.list_libraries()?.into_iter().map(|l| l.name.to_ascii_lowercase()).collect();
    for seed in &state.config.seed_libraries {
        if existing.contains(&seed.name.to_ascii_lowercase()) { continue; }
        let paths: Vec<String> = seed.paths.iter().filter(|p| p.is_dir()).map(|p| p.to_string_lossy().to_string()).collect();
        if paths.is_empty() { log::warn!("Skipping seed library '{}': none of its folders exist", seed.name); continue; }
        match state.db.add_library(&seed.name, &seed.collection_type, &paths) {
            Ok(lib) => log::info!("Added library '{}' ({} folder(s))", lib.name, paths.len()),
            Err(e) => log::warn!("Could not add library '{}': {e}", seed.name),
        }
    }

    if state.config.scan_on_start {
        let scan_state = Arc::clone(&state);
        tokio::spawn(async move {
            match scan_state.db.list_libraries() {
                Ok(libs) => for lib in libs {
                    match scan_library(&scan_state, &lib.id).await {
                        Ok(summary) => log::info!("Scanned '{}': {} items, {} media files in {} ms", summary.library_name, summary.item_count, summary.media_files, summary.duration_ms),
                        Err(e) => log::warn!("Scan of '{}' failed: {e}", lib.name),
                    }
                },
                Err(e) => log::warn!("Cannot list libraries for startup scan: {e}"),
            }
        });
    }

    let listener = tokio::net::TcpListener::bind(&state.config.bind).await.map_err(|e| format!("cannot listen on {}: {e}", state.config.bind))?;
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(8096);
    let router = build_router(Arc::clone(&state));
    println!();
    println!("  LUMEN MEDIA SERVER  v{}", env!("CARGO_PKG_VERSION"));
    println!("  ──────────────────────────────────────────────────────");
    println!("  Web console   http://localhost:{port}");
    println!("  Emby API      http://localhost:{port}/emby");
    println!("  Health        http://localhost:{port}/health");
    println!("  Data folder   {}", state.config.data_dir.display());
    println!("  Transcoding   {}", if state.transcodes.enabled() { "ffmpeg available (HLS on demand)" } else { "direct play only (ffmpeg not found)" });
    println!("  Server ID     {}", state.server_id);
    if let Some(password) = &generated_password {
        println!("  ──────────────────────────────────────────────────────");
        println!("  FIRST-RUN ADMINISTRATOR (shown once — save it now)");
        println!("  Username: {admin_name}");
        println!("  Password: {password}");
        println!("  Change it after signing in. Set LUMEN_ADMIN_PASSWORD to choose your own.");
    }
    println!();
    let _ = std::io::stdout().flush();

    axum::serve(listener, router).with_graceful_shutdown(shutdown_signal()).await?;
    log::info!("Shutting down; stopping transcoders");
    state.transcodes.shutdown().await;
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