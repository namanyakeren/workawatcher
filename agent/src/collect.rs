use crate::config::{now_ts, Config, Shared};
use crate::report::{self, DiskSummary, Metrics, ProcessSummary, Report, SystemSummary};
use crate::schedule;
use crate::winprobe;
use chrono::Local;
use std::collections::HashMap;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{Disks, ProcessesToUpdate, System};

const SAMPLE_EVERY: Duration = Duration::from_secs(15);
const TICK: Duration = Duration::from_secs(2);
const SEND_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Default)]
struct ProcAgg {
    name: String,
    pid: u32,
    cpu_sum: f64,
    cpu_peak: f64,
    peak_at: i64,
    mem_peak: u64,
}

#[derive(Default)]
struct Aggregator {
    samples: u32,
    cpu_sum: f64,
    cpu_peak: f64,
    mem_peak: u64,
    mem_total_mb: u64,
    process_count: usize,
    procs: HashMap<String, ProcAgg>,
    disks: Vec<DiskSummary>,
}

impl Aggregator {
    fn sample(&mut self, system: &System, disks: Option<&Disks>, sample_no: u32) {
        let now = Local::now().timestamp();
        let cores = system.cpus().len().max(1) as f64;
        let cpu = system.global_cpu_usage() as f64;

        self.samples += 1;
        self.cpu_sum += cpu;
        self.cpu_peak = self.cpu_peak.max(cpu);
        self.mem_total_mb = system.total_memory() / 1024 / 1024;
        self.mem_peak = self.mem_peak.max(system.used_memory());
        self.process_count = system.processes().len();

        for (pid, process) in system.processes() {
            let name = process.name().to_string_lossy().to_string();
            if name.is_empty() {
                continue;
            }
            let cpu = (process.cpu_usage() as f64 / cores).min(100.0);
            let entry = self
                .procs
                .entry(name.to_ascii_lowercase())
                .or_insert_with(|| ProcAgg {
                    name: name.clone(),
                    pid: pid.as_u32(),
                    ..Default::default()
                });
            entry.pid = pid.as_u32();
            entry.cpu_sum += cpu;
            if cpu >= entry.cpu_peak {
                entry.cpu_peak = cpu;
                entry.peak_at = now;
            }
            entry.mem_peak = entry.mem_peak.max(process.memory());
        }

        // Disk space tidak perlu dicek sesering CPU.
        if sample_no % 4 == 1 {
            if let Some(disks) = disks {
                self.disks = disks
                    .iter()
                    .map(|disk| {
                        let total = disk.total_space() as f64;
                        let free = disk.available_space() as f64;
                        DiskSummary {
                            mount: disk.mount_point().display().to_string(),
                            total_gb: total / 1e9,
                            free_gb: free / 1e9,
                            free_percent: if total > 0.0 {
                                free / total * 100.0
                            } else {
                                0.0
                            },
                        }
                    })
                    .collect();
            }
        }
    }

    fn metrics(&self) -> Metrics {
        let windows = self.samples.max(1) as f64;
        let mut processes: Vec<ProcessSummary> = self
            .procs
            .values()
            .map(|p| ProcessSummary {
                name: p.name.clone(),
                pid: p.pid,
                cpu_avg: p.cpu_sum / windows,
                cpu_peak: p.cpu_peak,
                peak_at: p.peak_at,
                mem_peak_mb: p.mem_peak / 1024 / 1024,
            })
            .filter(|p| p.cpu_peak >= 0.5 || p.mem_peak_mb >= 50)
            .collect();
        processes.sort_by(|a, b| {
            b.cpu_peak
                .total_cmp(&a.cpu_peak)
                .then(b.mem_peak_mb.cmp(&a.mem_peak_mb))
        });
        processes.truncate(15);

        Metrics {
            system: SystemSummary {
                cpu_avg: self.cpu_sum / windows,
                cpu_peak: self.cpu_peak,
                mem_used_mb: self.mem_peak / 1024 / 1024,
                mem_total_mb: self.mem_total_mb,
                mem_percent: if self.mem_total_mb > 0 {
                    self.mem_peak as f64 / (self.mem_total_mb as f64 * 1024.0 * 1024.0) * 100.0
                } else {
                    0.0
                },
                uptime_hours: System::uptime().unwrap_or(0) as f64 / 3600.0,
                process_count: self.process_count,
            },
            processes,
            disks: self.disks.clone(),
            ..Default::default()
        }
    }

    fn reset(&mut self) {
        let empty = Aggregator::default();
        *self = empty;
    }
}

/// Loop utama: sampling tiap 15 detik, kirim laporan tiap slot (default 30 menit)
/// hanya di dalam jam operasional. Berjalan terus sampai proses dimatikan.
pub fn run(shared: Arc<Shared>) -> ! {
    let mut system = System::new_all()
        .unwrap_or_else(|_| System::new().expect("tidak bisa menginisialisasi sysinfo"));
    let mut disks = Disks::new_with_refreshed_list().ok();
    let mut acc = Aggregator::default();
    let mut last_sample: Option<Instant> = None;
    let initial = shared.config();
    // Mulai dari slot berjalan supaya agent yang baru dinyalakan tidak
    // mengirim laporan setengah jendela; pengiriman pertama di slot berikutnya.
    let mut last_slot = schedule::current_slot(
        Local::now(),
        initial.interval_minutes,
        initial.window_start_hour,
        initial.window_end_hour,
    )
    .map(|slot| slot.key)
    .unwrap_or_default();
    let mut sample_no = 0u32;

    loop {
        let config = shared.config();
        if config.running {
            let due = last_sample.map_or(true, |at| at.elapsed() >= SAMPLE_EVERY);
            if due {
                sample_no += 1;
                system.refresh_cpu_usage();
                system.refresh_memory();
                system.refresh_processes(ProcessesToUpdate::All, true);
                if let Some(disks) = disks.as_mut() {
                    if sample_no % 4 == 1 {
                        disks.refresh(true);
                    }
                }
                acc.sample(&system, disks.as_ref(), sample_no);
                last_sample = Some(Instant::now());
                shared.status_mut(|status| {
                    status.last_sample_at = Some(now_ts());
                    status.samples = acc.samples;
                });
            }

            let now = Local::now();
            let slot = schedule::current_slot(
                now,
                config.interval_minutes,
                config.window_start_hour,
                config.window_end_hour,
            );
            if let Some(slot) = slot {
                if slot.key != last_slot {
                    last_slot = slot.key;
                    match send_window(&shared, &config, &acc) {
                        Ok(code) => {
                            shared.status_mut(|status| {
                                status.last_sent_at = Some(now_ts());
                                status.last_http_status = Some(code);
                                status.last_error = None;
                                status.samples = 0;
                            });
                            acc.reset();
                        }
                        Err(error) => {
                            // Data tidak dibuang: jendela berikutnya mengirim akumulasi,
                            // supaya bukti kejadian tidak hilang saat dashboard down.
                            shared.status_mut(|status| {
                                status.last_sent_at = Some(now_ts());
                                status.last_http_status = None;
                                status.last_error = Some(error);
                            });
                        }
                    }
                }
            }

            let next = schedule::next_send_label(
                now,
                config.interval_minutes,
                config.window_start_hour,
                config.window_end_hour,
            );
            shared.status_mut(|status| status.next_send_at = next);
        } else {
            shared.status_mut(|status| status.next_send_at = None);
        }

        thread::sleep(TICK);
    }
}

fn send_window(shared: &Shared, config: &Config, acc: &Aggregator) -> Result<u16, String> {
    let mut metrics = acc.metrics();
    metrics.spooler = winprobe::spooler();
    metrics.events = winprobe::events();
    let (anomalies, recommendations, summary) = report::analyze(&metrics);
    let report = Report {
        agent_version: crate::config::VERSION.to_string(),
        hostname: shared.hostname.clone(),
        os: shared.os.clone(),
        collected_at: now_ts(),
        window_minutes: config.interval_minutes,
        samples: acc.samples,
        system: metrics.system,
        processes: metrics.processes,
        disks: metrics.disks,
        spooler: metrics.spooler,
        events: metrics.events,
        anomalies,
        recommendations,
        summary,
    };

    let url = format!("{}/api/report", config.dashboard_url.trim_end_matches('/'));
    match ureq::post(&url)
        .timeout(SEND_TIMEOUT)
        .set("x-agent-id", &shared.id)
        .send_json(&report)
    {
        Ok(response) => Ok(response.status()),
        Err(ureq::Error::Status(code, response)) => {
            let body = response.into_string().unwrap_or_default();
            let body: String = body.chars().take(200).collect();
            Err(format!("HTTP {code}: {body}"))
        }
        Err(error) => Err(error.to_string()),
    }
}
