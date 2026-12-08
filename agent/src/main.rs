mod collect;
mod config;
mod report;
mod schedule;
mod tray;
mod ui;
mod winprobe;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn main() {
    let dir = base_dir();
    let cfg_path = dir.join("config.json");
    let cfg = config::Config::load(&cfg_path).unwrap_or_default();
    let id = config::load_or_create_id(&dir.join("agent-id.txt"));

    let shared = Arc::new(config::Shared {
        cfg: Mutex::new(cfg),
        status: Mutex::new(config::Status {
            ui_port: config::UI_PORT,
            ..Default::default()
        }),
        cfg_path,
        id,
        hostname: sysinfo::System::host_name().unwrap_or_else(|_| "unknown".into()),
        os: sysinfo::System::long_os_version().unwrap_or_default(),
    });

    ui::start(shared.clone());
    tray::start();
    collect::run(shared);
}
