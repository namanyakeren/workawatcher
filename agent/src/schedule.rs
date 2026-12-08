use chrono::{DateTime, Local, Timelike};

pub struct Slot {
    pub key: String,
    #[allow(dead_code)] // dipakai untuk label status di UI
    pub label: String,
}

fn window(start_hour: u32, end_hour: u32) -> Option<(u32, u32)> {
    if start_hour > 23 || end_hour > 23 || end_hour < start_hour {
        return None;
    }
    Some((start_hour * 60, end_hour * 60))
}

fn hhmm(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Slot pengiriman yang sedang berjalan. Slot jatuh tepat pada kelipatan
/// `interval` menit dihitung dari tengah malam, di dalam jam operasional.
pub fn current_slot(
    now: DateTime<Local>,
    interval: u32,
    start_hour: u32,
    end_hour: u32,
) -> Option<Slot> {
    let interval = interval.clamp(5, 120);
    let (start, end) = window(start_hour, end_hour)?;
    let minutes = now.hour() * 60 + now.minute();
    if minutes < start || minutes > end {
        return None;
    }
    let slot = minutes - minutes % interval;
    Some(Slot {
        key: format!("{}-{}", now.format("%Y%m%d"), slot),
        label: hhmm(slot),
    })
}

/// Label pengiriman berikutnya untuk ditampilkan di UI.
pub fn next_send_label(
    now: DateTime<Local>,
    interval: u32,
    start_hour: u32,
    end_hour: u32,
) -> Option<String> {
    let interval = interval.clamp(5, 120);
    let (start, end) = window(start_hour, end_hour)?;
    let minutes = now.hour() * 60 + now.minute();
    let next = if minutes < start {
        start
    } else {
        (minutes / interval + 1) * interval
    };
    if next >= start && next <= end {
        Some(hhmm(next))
    } else {
        Some(format!("besok {}", hhmm(start)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(hour: u32, minute: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 12, 8, hour, minute, 0)
            .single()
            .unwrap()
    }

    #[test]
    fn slot_hanya_di_jam_operasional() {
        assert!(current_slot(at(8, 59), 30, 9, 22).is_none());
        assert_eq!(current_slot(at(9, 0), 30, 9, 22).unwrap().label, "09:00");
        assert_eq!(current_slot(at(12, 7), 30, 9, 22).unwrap().label, "12:00");
        assert_eq!(current_slot(at(12, 45), 30, 9, 22).unwrap().label, "12:30");
        assert_eq!(current_slot(at(22, 0), 30, 9, 22).unwrap().label, "22:00");
        assert!(current_slot(at(22, 1), 30, 9, 22).is_none());
    }

    #[test]
    fn slot_berbeda_per_jendela() {
        let a = current_slot(at(12, 7), 30, 9, 22).unwrap();
        let b = current_slot(at(12, 37), 30, 9, 22).unwrap();
        assert_ne!(a.key, b.key);
    }

    #[test]
    fn label_pengiriman_berikutnya() {
        assert_eq!(next_send_label(at(8, 0), 30, 9, 22).unwrap(), "09:00");
        assert_eq!(next_send_label(at(12, 7), 30, 9, 22).unwrap(), "12:30");
        assert_eq!(next_send_label(at(21, 45), 30, 9, 22).unwrap(), "22:00");
        assert_eq!(
            next_send_label(at(22, 5), 30, 9, 22).unwrap(),
            "besok 09:00"
        );
    }
}
