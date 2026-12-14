mod app;
mod core;
mod modules;
mod subsystems;
mod ui;
mod utils;

use std::path::Path;

use tracing_subscriber::EnvFilter;

use crate::app::ScannerStudioApp;
use crate::core::config::{AppConfig, DEFAULT_CONFIG_PATH};

fn init_logging(level: &str) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(format!("scanner_studio={level},warn")));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .try_init();
}

fn main() -> anyhow::Result<()> {
    let config_path = Path::new(DEFAULT_CONFIG_PATH);
    let (config, startup_warning) = match AppConfig::load_from_file(config_path) {
        Ok(cfg) => (cfg, None),
        Err(err) => {
            let msg = err.user_message();
            (AppConfig::default(), Some(format!("{err} ({msg})")))
        }
    };

    init_logging(&config.logging.level);

    if let Some(warn_msg) = &startup_warning {
        tracing::warn!(config_path = DEFAULT_CONFIG_PATH, detail = %warn_msg, "Using fallback configuration");
    } else {
        tracing::info!(config_path = DEFAULT_CONFIG_PATH, "Loaded application configuration");
    }

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        workspace = %config.app.workspace_name,
        "Starting 3D Scanner Studio"
    );

    let native_options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("3D Scanner Studio")
            .with_inner_size([config.app.window_width, config.app.window_height])
            .with_min_inner_size([1024.0, 640.0]),
        ..Default::default()
    };

    eframe::run_native(
        "3D Scanner Studio",
        native_options,
        Box::new(move |cc| {
            let app = ScannerStudioApp::new(cc, config, startup_warning)?;
            Ok(Box::new(app))
        }),
    )
    .map_err(|err| anyhow::anyhow!("eframe application exited with error: {err}"))?;

    Ok(())
}
