use std::collections::BTreeMap;
use std::process::Command;

// "HH:MM" -> minutes since midnight
fn minutes(t: &str) -> Option<u32> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

// The mood whose time came last, wrapping to yesterday's last entry before the
// first one of the day.
pub fn pick<'a>(times: &'a BTreeMap<String, String>, now: &str) -> Option<&'a str> {
    let now = minutes(now)?;
    let mut entries: Vec<(u32, &str)> = times.iter().filter_map(|(t, m)| Some((minutes(t)?, m.as_str()))).collect();
    entries.sort();
    entries.iter().rev().find(|(t, _)| *t <= now).or(entries.last()).map(|(_, m)| *m)
}

pub fn valid(t: &str) -> bool {
    minutes(t).is_some()
}

pub fn now(fmt: &str) -> String {
    Command::new("date")
        .arg(format!("+{fmt}"))
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub fn timer(times: &BTreeMap<String, String>) -> String {
    let mut s = String::from("[Unit]\nDescription=Switch the mood at the times in omg/schedule.toml\n\n[Timer]\n");
    for t in times.keys().filter(|t| valid(t)) {
        s += &format!("OnCalendar=*-*-* {}:00\n", t.trim());
    }
    s += "Persistent=true\n\n[Install]\nWantedBy=timers.target\n";
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times() -> BTreeMap<String, String> {
        [("07:00", "day"), ("19:30", "night"), ("bad", "x")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn picks_last_passed() {
        let t = times();
        assert_eq!(pick(&t, "12:00"), Some("day"));
        assert_eq!(pick(&t, "07:00"), Some("day"));
        assert_eq!(pick(&t, "19:30"), Some("night"));
        assert_eq!(pick(&t, "23:59"), Some("night"));
        assert_eq!(pick(&t, "03:00"), Some("night"));
        assert_eq!(pick(&BTreeMap::new(), "03:00"), None);
    }

    #[test]
    fn timer_lines() {
        let s = timer(&times());
        assert!(s.contains("OnCalendar=*-*-* 07:00:00\n"));
        assert!(s.contains("OnCalendar=*-*-* 19:30:00\n"));
        assert!(!s.contains("bad"));
    }
}
