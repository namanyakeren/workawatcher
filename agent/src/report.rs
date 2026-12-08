use chrono::{Local, TimeZone};
use serde::Serialize;

#[derive(Serialize, Clone, Default)]
pub struct SystemSummary {
    pub cpu_avg: f64,
    pub cpu_peak: f64,
    pub mem_used_mb: u64,
    pub mem_total_mb: u64,
    pub mem_percent: f64,
    pub uptime_hours: f64,
    pub process_count: usize,
}

#[derive(Serialize, Clone)]
pub struct ProcessSummary {
    pub name: String,
    pub pid: u32,
    pub cpu_avg: f64,
    pub cpu_peak: f64,
    pub peak_at: i64,
    pub mem_peak_mb: u64,
}

#[derive(Serialize, Clone, Default)]
pub struct DiskSummary {
    pub mount: String,
    pub total_gb: f64,
    pub free_gb: f64,
    pub free_percent: f64,
}

#[derive(Serialize, Clone)]
pub struct PrintJob {
    pub name: String,
    pub status: String,
    pub minutes_waiting: u64,
}

#[derive(Serialize, Clone, Default)]
pub struct SpoolerSummary {
    pub service: String,
    pub job_count: u32,
    pub stuck_count: u32,
    pub jobs: Vec<PrintJob>,
}

#[derive(Serialize, Clone)]
pub struct EventEntry {
    pub entry_type: String,
    pub source: String,
    pub event_id: u32,
    pub message: String,
}

#[derive(Serialize, Clone)]
pub struct EventSource {
    pub source: String,
    pub count: u32,
}

#[derive(Serialize, Clone, Default)]
pub struct EventSummary {
    pub error_count: u32,
    pub warning_count: u32,
    pub top_sources: Vec<EventSource>,
    pub recent: Vec<EventEntry>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Anomaly {
    pub severity: &'static str,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Default)]
pub struct Metrics {
    pub system: SystemSummary,
    pub processes: Vec<ProcessSummary>,
    pub disks: Vec<DiskSummary>,
    pub spooler: SpoolerSummary,
    pub events: EventSummary,
}

#[derive(Serialize)]
pub struct Report {
    pub agent_version: String,
    pub hostname: String,
    pub os: String,
    pub collected_at: i64,
    pub window_minutes: u32,
    pub samples: u32,
    pub system: SystemSummary,
    pub processes: Vec<ProcessSummary>,
    pub disks: Vec<DiskSummary>,
    pub spooler: SpoolerSummary,
    pub events: EventSummary,
    pub anomalies: Vec<Anomaly>,
    pub recommendations: Vec<String>,
    pub summary: String,
}

fn clock(ts: i64) -> String {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|t| t.format("%H:%M").to_string())
        .unwrap_or_else(|| "-".into())
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.iter().any(|existing| existing == &item) {
        list.push(item);
    }
}

fn is_security_process(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "msmpeng",
        "ccsvchst",
        "avp",
        "mcshield",
        "savservice",
        "ekrn",
        "avguard",
        "bdagent",
    ]
    .iter()
    .any(|needle| name.contains(needle))
}

/// Analisis heuristik dari data satu jendela sampling. Bukan diagnosis pasti:
/// tujuannya menunjuk tersangka dan langkah pemeriksaan berikutnya.
pub fn analyze(m: &Metrics) -> (Vec<Anomaly>, Vec<String>, String) {
    let mut anomalies: Vec<Anomaly> = Vec::new();
    let mut recs: Vec<String> = Vec::new();
    let mut flagged: Vec<String> = Vec::new();

    let sys = &m.system;
    let top_cpu = m
        .processes
        .iter()
        .max_by(|a, b| a.cpu_peak.total_cmp(&b.cpu_peak));
    let top_mem = m.processes.iter().max_by_key(|p| p.mem_peak_mb);

    if sys.cpu_avg >= 70.0 || sys.cpu_peak >= 95.0 {
        let severity = if sys.cpu_avg >= 85.0 || sys.cpu_peak >= 99.0 {
            "critical"
        } else {
            "warning"
        };
        let who = top_cpu
            .map(|p| {
                format!(
                    " Proses teratas: {} (puncak {:.0}% pukul {}).",
                    p.name,
                    p.cpu_peak,
                    clock(p.peak_at)
                )
            })
            .unwrap_or_default();
        anomalies.push(Anomaly {
            severity,
            title: "Penggunaan CPU tinggi".into(),
            detail: format!(
                "Rata-rata {:.0}%, puncak {:.0}%.{}",
                sys.cpu_avg, sys.cpu_peak, who
            ),
        });
        push_unique(
            &mut recs,
            "Tutup atau restart aplikasi teratas di luar jam transaksi, lalu bandingkan beban CPU setelahnya."
                .into(),
        );
    }

    for p in m.processes.iter().filter(|p| p.cpu_peak >= 70.0).take(2) {
        flagged.push(p.name.to_ascii_lowercase());
        anomalies.push(Anomaly {
            severity: if p.cpu_peak >= 90.0 {
                "warning"
            } else {
                "info"
            },
            title: format!("{} membebani CPU", p.name),
            detail: format!(
                "Rata-rata {:.0}%, puncak {:.0}% pukul {}. RAM puncak {} MB.",
                p.cpu_avg,
                p.cpu_peak,
                clock(p.peak_at),
                p.mem_peak_mb
            ),
        });
    }

    for p in m
        .processes
        .iter()
        .filter(|p| p.cpu_peak >= 25.0 && p.cpu_peak >= p.cpu_avg * 3.0)
        .filter(|p| !flagged.contains(&p.name.to_ascii_lowercase()))
        .take(3)
    {
        anomalies.push(Anomaly {
            severity: "info",
            title: format!("Lonjakan CPU mendadak: {}", p.name),
            detail: format!(
                "Dari rata-rata {:.1}% melonjak ke {:.0}% pukul {}.",
                p.cpu_avg,
                p.cpu_peak,
                clock(p.peak_at)
            ),
        });
        push_unique(
            &mut recs,
            format!(
                "Cek jadwal task, backup, update, atau scan yang berjalan pukul {} dan geser ke luar jam operasional.",
                clock(p.peak_at)
            ),
        );
    }

    if sys.mem_percent >= 80.0 {
        let severity = if sys.mem_percent >= 90.0 {
            "critical"
        } else {
            "warning"
        };
        let who = top_mem
            .map(|p| format!(" Pemakai RAM terbesar: {} ({} MB).", p.name, p.mem_peak_mb))
            .unwrap_or_default();
        anomalies.push(Anomaly {
            severity,
            title: "RAM hampir penuh".into(),
            detail: format!(
                "Puncak {} MB dari {} MB ({:.0}%).{}",
                sys.mem_used_mb, sys.mem_total_mb, sys.mem_percent, who
            ),
        });
        push_unique(
            &mut recs,
            "Restart aplikasi pemakai RAM terbesar dan kurangi aplikasi yang berjalan bersamaan di background."
                .into(),
        );
    }

    for disk in &m.disks {
        if disk.free_gb < 2.0 || disk.free_percent < 5.0 {
            anomalies.push(Anomaly {
                severity: "critical",
                title: format!("Disk {} hampir penuh", disk.mount),
                detail: format!(
                    "Sisa {:.1} GB dari {:.1} GB ({:.0}%).",
                    disk.free_gb, disk.total_gb, disk.free_percent
                ),
            });
            push_unique(
                &mut recs,
                format!(
                    "Bersihkan log, file temp, dan backup lama di {} sampai tersisa minimal 10% ruang.",
                    disk.mount
                ),
            );
        } else if disk.free_percent < 10.0 {
            anomalies.push(Anomaly {
                severity: "warning",
                title: format!("Ruang disk {} menipis", disk.mount),
                detail: format!("Sisa {:.1} GB ({:.0}%).", disk.free_gb, disk.free_percent),
            });
        }
    }

    let spooler = &m.spooler;
    if !spooler.service.is_empty() && !spooler.service.eq_ignore_ascii_case("running") {
        anomalies.push(Anomaly {
            severity: "critical",
            title: "Layanan Print Spooler tidak berjalan".into(),
            detail: format!("Status service: {}.", spooler.service),
        });
        push_unique(
            &mut recs,
            "Jalankan layanan Print Spooler (services.msc, startup type Automatic) lalu cetak ulang."
                .into(),
        );
    }

    if spooler.stuck_count > 0 {
        let oldest = spooler
            .jobs
            .iter()
            .map(|j| j.minutes_waiting)
            .max()
            .unwrap_or(0);
        let severity = if spooler.stuck_count >= 3 || oldest >= 15 {
            "critical"
        } else {
            "warning"
        };
        let example = spooler
            .jobs
            .iter()
            .max_by_key(|j| j.minutes_waiting)
            .map(|j| {
                format!(
                    " Terlama: {} ({} menit, status {}).",
                    j.name, j.minutes_waiting, j.status
                )
            })
            .unwrap_or_default();
        anomalies.push(Anomaly {
            severity,
            title: "Antrian printer macet".into(),
            detail: format!(
                "{} job menunggu lebih dari 5 menit.{}",
                spooler.stuck_count, example
            ),
        });
        push_unique(
            &mut recs,
            "Hapus job macet di Printers & Devices, restart layanan Print Spooler, lalu cek koneksi LAN printer (ping IP printer, kabel, dan port)."
                .into(),
        );
    }

    if spooler.job_count >= 10 {
        anomalies.push(Anomaly {
            severity: "warning",
            title: "Antrian printer menumpuk".into(),
            detail: format!("{} job menunggu di spooler.", spooler.job_count),
        });
    }

    if m.events.error_count >= 8 {
        let sources = m
            .events
            .top_sources
            .iter()
            .take(3)
            .map(|s| format!("{} ({})", s.source, s.count))
            .collect::<Vec<_>>()
            .join(", ");
        anomalies.push(Anomaly {
            severity: if m.events.error_count >= 25 {
                "critical"
            } else {
                "warning"
            },
            title: "Error sistem berulang".into(),
            detail: format!(
                "{} error dan {} warning dalam 30 menit. Sumber teratas: {}.",
                m.events.error_count,
                m.events.warning_count,
                if sources.is_empty() { "-" } else { &sources }
            ),
        });
        push_unique(
            &mut recs,
            "Buka Event Viewer > Windows Logs > System, urutkan level Error, lalu tangani sumber error teratas."
                .into(),
        );
    }

    if let Some(p) = m
        .processes
        .iter()
        .find(|p| is_security_process(&p.name) && p.cpu_peak >= 30.0)
    {
        anomalies.push(Anomaly {
            severity: "info",
            title: "Antivirus memakai CPU cukup besar".into(),
            detail: format!(
                "{} mencapai {:.0}% CPU pukul {}.",
                p.name,
                p.cpu_peak,
                clock(p.peak_at)
            ),
        });
        push_unique(
            &mut recs,
            "Jadwalkan scan antivirus di luar jam operasional dan kecualikan folder aplikasi POS bila aman."
                .into(),
        );
    }

    let mut parts = vec![format!(
        "CPU rata-rata {:.0}% (puncak {:.0}%), RAM {:.0}%.",
        sys.cpu_avg, sys.cpu_peak, sys.mem_percent
    )];
    if let Some(p) = top_cpu.filter(|p| p.cpu_peak >= 20.0) {
        parts.push(format!(
            "Beban CPU tertinggi dari {} (puncak {:.0}% pukul {}).",
            p.name,
            p.cpu_peak,
            clock(p.peak_at)
        ));
    }
    if let Some(p) = top_mem.filter(|p| p.mem_peak_mb >= 300) {
        parts.push(format!(
            "RAM terbesar dipakai {} ({} MB).",
            p.name, p.mem_peak_mb
        ));
    }
    if spooler.stuck_count > 0 {
        parts.push(format!("{} job printer macet.", spooler.stuck_count));
    }
    if m.events.error_count > 0 {
        parts.push(format!("{} error sistem tercatat.", m.events.error_count));
    }
    if anomalies.is_empty() {
        parts.insert(0, "Tidak ada anomali signifikan.".into());
    }

    (anomalies, recs, parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(name: &str, avg: f64, peak: f64) -> ProcessSummary {
        ProcessSummary {
            name: name.into(),
            pid: 1,
            cpu_avg: avg,
            cpu_peak: peak,
            peak_at: 0,
            mem_peak_mb: 50,
        }
    }

    #[test]
    fn metrik_sehat_tanpa_anomali() {
        let m = Metrics {
            system: SystemSummary {
                cpu_avg: 12.0,
                cpu_peak: 30.0,
                mem_percent: 40.0,
                mem_used_mb: 1200,
                mem_total_mb: 3000,
                ..Default::default()
            },
            processes: vec![proc("pos.exe", 4.0, 12.0)],
            disks: vec![DiskSummary {
                mount: "D:".into(),
                total_gb: 200.0,
                free_gb: 100.0,
                free_percent: 50.0,
            }],
            ..Default::default()
        };
        let (anomalies, _, summary) = analyze(&m);
        assert!(anomalies.is_empty(), "{anomalies:?}");
        assert!(summary.contains("Tidak ada anomali"));
    }

    #[test]
    fn cpu_tinggi_dan_spike_terdeteksi() {
        let m = Metrics {
            system: SystemSummary {
                cpu_avg: 75.0,
                cpu_peak: 99.0,
                mem_percent: 50.0,
                ..Default::default()
            },
            processes: vec![proc("pos.exe", 5.0, 95.0)],
            ..Default::default()
        };
        let (anomalies, recs, summary) = analyze(&m);
        assert!(anomalies.iter().any(|a| a.title.contains("CPU tinggi")));
        assert!(anomalies.iter().any(|a| a.title.contains("pos.exe")));
        assert!(!recs.is_empty());
        assert!(summary.contains("pos.exe"));
    }

    #[test]
    fn printer_macet_jadi_kritis() {
        let m = Metrics {
            system: SystemSummary::default(),
            spooler: SpoolerSummary {
                service: "Running".into(),
                job_count: 3,
                stuck_count: 3,
                jobs: vec![PrintJob {
                    name: "Struk, 1".into(),
                    status: "".into(),
                    minutes_waiting: 20,
                }],
            },
            ..Default::default()
        };
        let (anomalies, _, _) = analyze(&m);
        let a = anomalies
            .iter()
            .find(|a| a.title.contains("Antrian printer macet"))
            .unwrap();
        assert_eq!(a.severity, "critical");
        assert!(a.detail.contains("20 menit"));
    }

    #[test]
    fn disk_penuh_jadi_kritis() {
        let m = Metrics {
            disks: vec![DiskSummary {
                mount: "D:".into(),
                total_gb: 100.0,
                free_gb: 1.0,
                free_percent: 1.0,
            }],
            ..Default::default()
        };
        let (anomalies, _, _) = analyze(&m);
        assert!(anomalies
            .iter()
            .any(|a| a.title.contains("D:") && a.severity == "critical"));
    }

    #[test]
    fn error_sistem_berulang() {
        let m = Metrics {
            events: EventSummary {
                error_count: 30,
                warning_count: 4,
                top_sources: vec![EventSource {
                    source: "disk".into(),
                    count: 12,
                }],
                recent: vec![],
            },
            ..Default::default()
        };
        let (anomalies, _, _) = analyze(&m);
        let a = anomalies
            .iter()
            .find(|a| a.title.contains("Error sistem"))
            .unwrap();
        assert_eq!(a.severity, "critical");
        assert!(a.detail.contains("disk"));
    }
}
