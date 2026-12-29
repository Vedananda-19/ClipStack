//! Hybrid logical clock. Versions are strings that sort in causal order:
//! `<milliseconds>-<counter>-<device>`.
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub struct Clock {
    device: String,
    last: Mutex<(i64, u32)>,
}

impl Clock {
    pub fn new(device: &str) -> Self {
        Self { device: device.chars().filter(|c| c.is_ascii_alphanumeric()).take(12).collect(), last: Mutex::new((0, 0)) }
    }

    pub fn tick(&self) -> String {
        self.tick_at(now_ms())
    }

    pub fn tick_at(&self, now: i64) -> String {
        let mut last = self.last.lock().unwrap();
        *last = if now > last.0 { (now, 0) } else { (last.0, last.1 + 1) };
        format!("{:015}-{:06}-{}", last.0, last.1, self.device)
    }

    /// Moves the clock past a version seen from another device (or a stored one).
    pub fn observe(&self, version: &str) {
        if let Some(seen) = parse(version) {
            let mut last = self.last.lock().unwrap();
            if seen > *last {
                *last = seen;
            }
        }
    }
}

pub fn parse(version: &str) -> Option<(i64, u32)> {
    let mut parts = version.splitn(3, '-');
    let ms = parts.next()?;
    let n = parts.next()?;
    let device = parts.next()?;
    let ok = ms.len() == 15 && n.len() == 6 && !device.is_empty() && device.len() <= 12
        && device.bytes().all(|b| b.is_ascii_alphanumeric());
    if !ok { return None; }
    Some((ms.parse().ok()?, n.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_always_increase_even_if_the_wall_clock_goes_back() {
        let c = Clock::new("dev-a");
        let a = c.tick_at(1_000);
        let b = c.tick_at(500);
        let d = c.tick_at(2_000);
        assert!(a < b && b < d);
    }

    #[test]
    fn edits_made_after_seeing_a_remote_version_sort_after_it() {
        let ahead = Clock::new("ahead");
        let behind = Clock::new("behind");
        let remote = ahead.tick_at(9_000);
        behind.observe(&remote);
        assert!(behind.tick_at(1_000) > remote);
    }
}
