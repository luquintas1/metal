//! One timer. It only knows when it ends: whoever shows it asks how much is left.
use std::time::{Duration, Instant};

const LONGEST: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timer {
    pub total: Duration,
    ends: Option<Instant>, // None while it is paused
    left: Duration,        // When it was paused
}

impl Timer {
    pub fn new(total: Duration, now: Instant) -> Self {
        Timer { total, ends: Some(now + total), left: total }
    }

    pub fn left(&self, now: Instant) -> Duration {
        self.ends.map_or(self.left, |e| e.saturating_duration_since(now))
    }

    /// None while it is paused
    pub fn ends(&self) -> Option<Instant> {
        self.ends
    }

    pub fn toggle(&mut self, now: Instant) {
        self.left = self.left(now);
        self.ends = if self.ends.is_some() { None } else { Some(now + self.left) };
    }

    pub fn add(&mut self, more: Duration) {
        self.total = (self.total + more).min(LONGEST);
        self.left = (self.left + more).min(LONGEST);
        self.ends = self.ends.map(|e| e + more);
    }
}

/// "10" and "10m" are minutes, and there are also "90s", "1h30", "2m30" and "1:30". Zero stops the
/// timer. None for what is not a time
pub fn parse(text: &str) -> Option<Duration> {
    let text = text.trim().to_lowercase();
    if text.is_empty() {
        return None;
    }
    let seconds = if text.contains(':') {
        let parts = text.split(':').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<_>>>()?;
        if parts.len() > 3 {
            return None;
        }
        parts.iter().try_fold(0u64, |all, p| all.checked_mul(60)?.checked_add(*p))?
    } else {
        // Without a unit: minutes, or what comes after the unit before it
        let (mut all, mut number, mut next) = (0u64, String::new(), 60);
        let mut rest = text.replace("min", "m");
        rest.retain(|c| !c.is_whitespace());
        for c in rest.chars() {
            let unit = match c {
                '0'..='9' => {
                    number.push(c);
                    continue;
                }
                'h' => 3600,
                'm' => 60,
                's' => 1,
                _ => return None,
            };
            all = all.checked_add(number.parse::<u64>().ok()?.checked_mul(unit)?)?;
            number.clear();
            next = (unit / 60).max(1);
        }
        if !number.is_empty() {
            all = all.checked_add(number.parse::<u64>().ok()?.checked_mul(next)?)?;
        }
        all
    };
    Some(Duration::from_secs(seconds)).filter(|d| *d <= LONGEST)
}

/// Seconds that have not ended yet count whole, so it shows 0:00 only at the end
pub fn show(left: Duration) -> String {
    crate::yt::clock(left.as_millis().div_ceil(1000) as u64)
}

/// Of something that goes up: seconds count only when they have ended
pub fn show_down(at: Duration) -> String {
    crate::yt::clock(at.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_times() {
        let s = |t: &str| parse(t).map(|d| d.as_secs());
        assert_eq!(["10", "10m", "10 min", "90s", "1h30", "1h", "2m30", "2m30s", "1:30", "1:00:00", "0"].map(s),
            [600, 600, 600, 90, 5400, 3600, 150, 150, 90, 3600, 0].map(Some));
        assert_eq!(["", "abc", "10x", "m", "1:x", "1:2:3:4", "25h", "99999999999999999999", "99999999999999999h"].map(s), [None; 9]);
    }

    #[test]
    fn stops_while_paused() {
        let start = Instant::now();
        let after = |s: u64| start + Duration::from_secs(s);
        let mut t = Timer::new(Duration::from_secs(60), start);
        assert_eq!(t.left(after(10)).as_secs(), 50);
        t.toggle(after(10));
        assert_eq!((t.left(after(500)).as_secs(), t.ends()), (50, None));
        t.add(Duration::from_secs(60));
        t.toggle(after(500));
        assert_eq!((t.left(after(520)).as_secs(), t.total.as_secs()), (90, 120));
        t.add(Duration::from_secs(60));
        assert_eq!(t.left(after(520)).as_secs(), 150);
        assert_eq!(t.left(after(9999)), Duration::ZERO);
    }

    #[test]
    fn shows_zero_only_at_the_end() {
        assert_eq!([0, 1, 1000, 1001, 60_000].map(|ms| show(Duration::from_millis(ms))), ["0:00", "0:01", "0:01", "0:02", "1:00"]);
    }
}
