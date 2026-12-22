//! The host's local time, as the original's date formatters show it.
use sdl3::sys::time::{SDL_DateTime, SDL_GetCurrentTime, SDL_TimeToDateTime};

pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const NS_PER_SEC: i64 = 1_000_000_000;

pub struct Local(SDL_DateTime);

fn convert(ns: i64) -> Local {
    let mut out = SDL_DateTime::default();
    // SAFETY: `out` is a valid SDL_DateTime; neither call needs SDL_Init. On
    // failure it stays zeroed.
    unsafe { SDL_TimeToDateTime(ns, &mut out, true) };
    Local(out)
}

pub fn now() -> Local {
    let mut ns = 0;
    // SAFETY: `ns` is a valid SDL_Time.
    unsafe { SDL_GetCurrentTime(&mut ns) };
    convert(ns)
}

/// `secs` seconds after the Unix epoch.
pub fn at(secs: u64) -> Local {
    convert((secs as i64).saturating_mul(NS_PER_SEC))
}

impl Local {
    fn month_name(&self) -> &'static str {
        MONTHS[(self.0.month.clamp(1, 12) - 1) as usize]
    }
    /// "HH:mm:ss".
    pub fn time(&self) -> String {
        let t = &self.0;
        format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second)
    }
    /// cmdTime's "HH:mm:ss.SS" (0x1000b7120).
    pub fn dos_time(&self) -> String {
        format!("{}.{:02}", self.time(), self.0.nanosecond / 10_000_000)
    }
    /// cmdDate's "dd.MM.yyyy" (0x1000b6d7d).
    pub fn dos_date(&self) -> String {
        let t = &self.0;
        format!("{:02}.{:02}.{}", t.day, t.month, t.year)
    }
    /// The command log's "yyyy-MM-dd HH:mm:ss" (0x1000c988d).
    pub fn log_stamp(&self) -> String {
        let t = &self.0;
        format!("{}-{:02}-{:02} {}", t.year, t.month, t.day, self.time())
    }
    /// journalctl's "MMM dd HH:mm:ss".
    pub fn stamp(&self) -> String {
        format!("{} {:02} {}", self.month_name(), self.0.day, self.time())
    }
    /// "EEE MMM dd HH:mm:ss yyyy" (0x100147600), with a zone field before the
    /// year (0x100089a76) when `zone` is set. en_US_POSIX names most zones
    /// "GMT+h"; its US abbreviations are not reproduced.
    pub fn unix(&self, zone: bool) -> String {
        let weekday = WEEKDAYS[(self.0.day_of_week.clamp(0, 6)) as usize];
        let zone = if zone {
            zone_name(self.0.utc_offset) + " "
        } else {
            String::new()
        };
        format!(
            "{weekday} {} {:02} {} {zone}{}",
            self.month_name(),
            self.0.day,
            self.time(),
            self.0.year
        )
    }
}

fn zone_name(offset: i32) -> String {
    let (sign, minutes) = (if offset < 0 { '-' } else { '+' }, offset.abs() / 60);
    match (minutes / 60, minutes % 60) {
        (0, 0) => "GMT".into(),
        (h, 0) => format!("GMT{sign}{h}"),
        (h, m) => format!("GMT{sign}{h}:{m:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        let t = Local(SDL_DateTime {
            year: 2026,
            month: 3,
            day: 7,
            hour: 9,
            minute: 5,
            second: 4,
            nanosecond: 71_000_000,
            day_of_week: 6,
            utc_offset: -19_800,
        });
        assert_eq!(t.dos_date(), "07.03.2026");
        assert_eq!(t.dos_time(), "09:05:04.07");
        assert_eq!(t.stamp(), "Mar 07 09:05:04");
        assert_eq!(t.unix(true), "Sat Mar 07 09:05:04 GMT-5:30 2026");
        assert_eq!(zone_name(0), "GMT");
        assert_eq!(zone_name(3600), "GMT+1");
        // Within a day of the epoch in any zone.
        assert!(matches!(at(0).0.year, 1969 | 1970));
    }
}
