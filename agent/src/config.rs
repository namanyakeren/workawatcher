use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Mutex, MutexGuard};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_URL: &str = "http://127.0.0.1:8787";
pub const UI_PORT: u16 = 47810;
pub static CURRENT_UI_PORT: AtomicU16 = AtomicU16::new(UI_PORT);

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub dashboard_url: String,
    pub interval_minutes: u32,
    pub window_start_hour: u32,
    pub window_end_hour: u32,
    pub running: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            dashboard_url: DEFAULT_URL.to_string(),
            interval_minutes: 30,
            window_start_hour: 9,
            window_end_hour: 22,
            running: true,
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap_or_default()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let config = Self::default();
                config.save(path)?;
                Ok(config)
            }
            Err(error) => Err(error),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = serde_json::to_string_pretty(self).unwrap_or_default();
        std::fs::write(path, text + "\n")
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.dashboard_url.starts_with("http://") {
            return Err("dashboard_url harus diawali http://".into());
        }
        if !(5..=120).contains(&self.interval_minutes) {
            return Err("interval_minutes harus 5 sampai 120".into());
        }
        if self.window_start_hour > 23 || self.window_end_hour > 23 {
            return Err("jam mulai/selesai harus 0 sampai 23".into());
        }
        if self.window_end_hour < self.window_start_hour {
            return Err("jam selesai tidak boleh lebih awal dari jam mulai".into());
        }
        Ok(())
    }
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    pub last_sample_at: Option<i64>,
    pub last_sent_at: Option<i64>,
    pub last_http_status: Option<u16>,
    pub last_error: Option<String>,
    pub next_send_at: Option<String>,
    pub samples: u32,
    pub ui_port: u16,
}

pub struct Shared {
    pub cfg: Mutex<Config>,
    pub status: Mutex<Status>,
    pub cfg_path: PathBuf,
    pub id: String,
    pub hostname: String,
    pub os: String,
}

impl Shared {
    pub fn config(&self) -> Config {
        lock(&self.cfg).clone()
    }

    pub fn update_config(&self, config: Config) -> io::Result<()> {
        config.save(&self.cfg_path)?;
        *lock(&self.cfg) = config;
        Ok(())
    }

    pub fn status_mut<R>(&self, f: impl FnOnce(&mut Status) -> R) -> R {
        let mut status = lock(&self.status);
        f(&mut status)
    }
}

pub fn load_or_create_id(path: &Path) -> String {
    if let Ok(text) = std::fs::read_to_string(path) {
        let id = text.trim().to_string();
        if id.len() >= 8 {
            return id;
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let id = format!(
        "{:016x}{:08x}{:08x}",
        nanos as u64,
        std::process::id(),
        (nanos >> 32) as u32
    );
    let _ = std::fs::write(path, &id);
    id
}

pub fn now_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn set_ui_port(port: u16) {
    CURRENT_UI_PORT.store(port, Ordering::Relaxed);
}
