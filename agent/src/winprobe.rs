use crate::report::{EventEntry, EventSource, EventSummary, PrintJob, SpoolerSummary};
use chrono::NaiveDateTime;

const STUCK_MINUTES: u64 = 5;

#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_spooler(text: &str, now: NaiveDateTime) -> SpoolerSummary {
    let mut summary = SpoolerSummary::default();
    for line in text.lines() {
        let line = line.trim();
        if let Some(service) = line.strip_prefix("SVC=") {
            summary.service = service.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("JOB|") {
            let mut parts = rest.splitn(3, '|');
            let name = parts.next().unwrap_or_default().trim().to_string();
            let status = parts.next().unwrap_or_default().trim().to_string();
            let submitted = parts.next().unwrap_or_default();
            summary.job_count += 1;
            let minutes = waiting_minutes(submitted, now);
            if minutes > STUCK_MINUTES {
                summary.stuck_count += 1;
            }
            summary.jobs.push(PrintJob {
                name: if name.is_empty() {
                    "(tanpa nama)".into()
                } else {
                    name
                },
                status,
                minutes_waiting: minutes,
            });
        }
    }
    summary
        .jobs
        .sort_by(|a, b| b.minutes_waiting.cmp(&a.minutes_waiting));
    summary.jobs.truncate(8);
    summary
}

#[cfg_attr(not(windows), allow(dead_code))]
fn waiting_minutes(submitted: &str, now: NaiveDateTime) -> u64 {
    let digits: String = submitted.chars().take(14).collect();
    if digits.len() != 14 {
        return 0;
    }
    NaiveDateTime::parse_from_str(&digits, "%Y%m%d%H%M%S")
        .map(|at| now.signed_duration_since(at).num_minutes().max(0) as u64)
        .unwrap_or(0)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_events(text: &str) -> EventSummary {
    let mut summary = EventSummary::default();
    let mut sources: Vec<EventSource> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("EVT|") else {
            continue;
        };
        let mut parts = rest.splitn(4, '|');
        let entry_type = parts.next().unwrap_or_default().trim().to_string();
        let source = parts.next().unwrap_or_default().trim().to_string();
        let event_id = parts.next().unwrap_or_default().trim().parse().unwrap_or(0);
        let message = parts
            .next()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(200)
            .collect::<String>();

        match entry_type.to_ascii_lowercase().as_str() {
            "error" => summary.error_count += 1,
            "warning" => summary.warning_count += 1,
            _ => {}
        }
        if let Some(found) = sources.iter_mut().find(|s| s.source == source) {
            found.count += 1;
        } else if !source.is_empty() {
            sources.push(EventSource {
                source: source.clone(),
                count: 1,
            });
        }
        if summary.recent.len() < 5 {
            summary.recent.push(EventEntry {
                entry_type,
                source,
                event_id,
                message,
            });
        }
    }
    sources.sort_by(|a, b| b.count.cmp(&a.count));
    sources.truncate(5);
    summary.top_sources = sources;
    summary
}

#[cfg(windows)]
pub fn spooler() -> SpoolerSummary {
    let script = r#"
$ErrorActionPreference='SilentlyContinue'
$s=(Get-Service Spooler).Status
Write-Output "SVC=$s"
Get-WmiObject Win32_PrintJob | ForEach-Object { Write-Output ("JOB|" + $_.Name + "|" + $_.Status + "|" + $_.TimeSubmitted) }
"#;
    parse_spooler(&run_powershell(script), chrono::Local::now().naive_local())
}

#[cfg(not(windows))]
pub fn spooler() -> SpoolerSummary {
    SpoolerSummary::default()
}

#[cfg(windows)]
pub fn events() -> EventSummary {
    let script = r#"
$ErrorActionPreference='SilentlyContinue'
Get-EventLog -LogName System -EntryType Error,Warning -After (Get-Date).AddMinutes(-31) |
  Select-Object -First 40 |
  ForEach-Object { Write-Output ("EVT|" + $_.EntryType + "|" + $_.Source + "|" + $_.EventID + "|" + ($_.Message -replace '\r?\n', ' ')) }
"#;
    parse_events(&run_powershell(script))
}

#[cfg(not(windows))]
pub fn events() -> EventSummary {
    EventSummary::default()
}

#[cfg(windows)]
fn run_powershell(script: &str) -> String {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    match std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> NaiveDateTime {
        NaiveDateTime::parse_from_str("20261208120000", "%Y%m%d%H%M%S").unwrap()
    }

    #[test]
    fn antrian_printer_dihitung() {
        let text = "SVC=Running\n\
                    JOB|EPSON TM-U220, 1|Printing|20261208115000.000000+420\n\
                    JOB|EPSON TM-T82, 2||20261208115930.000000+420\n\
                    JOB|rusak||bukan-tanggal\n";
        let spooler = parse_spooler(text, now());
        assert_eq!(spooler.service, "Running");
        assert_eq!(spooler.job_count, 3);
        assert_eq!(spooler.stuck_count, 1);
        assert_eq!(spooler.jobs[0].minutes_waiting, 10);
        assert_eq!(spooler.jobs.len(), 3);
    }

    #[test]
    fn event_log_diringkas() {
        let text = "EVT|Error|disk|7|bad block\n\
                    EVT|Error|disk|7|bad block\n\
                    EVT|Warning|Service Control Manager|7000|start failed\n\
                    EVT|Information|aplikasi|100|abaikan\n";
        let events = parse_events(text);
        assert_eq!(events.error_count, 2);
        assert_eq!(events.warning_count, 1);
        assert_eq!(events.top_sources[0].source, "disk");
        assert_eq!(events.top_sources[0].count, 2);
        assert_eq!(events.recent.len(), 4);
    }
}
