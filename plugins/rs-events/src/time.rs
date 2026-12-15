//! An event's time (UTC, 100 ns steps since 1601) as the user's clock showed it when the event was written: the offset of that day, not
//! of today, so an event of July reads the same in January.
use std::ptr::null;

use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime, SystemTimeToTzSpecificLocalTimeEx, TIME_ZONE_INFORMATION};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Local {
    pub y: u16,
    pub mo: u8,
    pub d: u8,
    pub h: u8,
    pub mi: u8,
    pub s: u8,
}

impl Local {
    fn from(t: &SYSTEMTIME) -> Self {
        Self { y: t.wYear, mo: t.wMonth as u8, d: t.wDay as u8, h: t.wHour as u8, mi: t.wMinute as u8, s: t.wSecond as u8 }
    }

    pub fn now() -> Self {
        // SAFETY: fills a local.
        unsafe {
            let mut t = std::mem::zeroed();
            GetLocalTime(&mut t);
            Self::from(&t)
        }
    }

    /// The time `ft` in the PC's time zone.
    pub fn of(ft: u64) -> Self {
        Self::in_zone(ft, None)
    }

    /// No zone is the PC's own with its history of rules (..Ex with none); a zone given is its one rule (the tests).
    fn in_zone(ft: u64, zone: Option<&TIME_ZONE_INFORMATION>) -> Self {
        let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
        // SAFETY: plain conversions between locals; no zone is the current one.
        unsafe {
            let (mut utc, mut loc): (SYSTEMTIME, SYSTEMTIME) = (std::mem::zeroed(), std::mem::zeroed());
            if FileTimeToSystemTime(&f, &mut utc) == 0 {
                return Self::default();
            }
            let ok = match zone {
                Some(z) => SystemTimeToTzSpecificLocalTime(z, &utc, &mut loc),
                None => SystemTimeToTzSpecificLocalTimeEx(null(), &utc, &mut loc),
            };
            if ok == 0 {
                loc = utc;
            }
            Self::from(&loc)
        }
    }

    pub fn same_day(&self, o: &Self) -> bool {
        (self.y, self.mo, self.d) == (o.y, o.mo, o.d)
    }

    /// The day before this one, at the same hour.
    pub fn day_before(&self) -> Self {
        let t = SYSTEMTIME { wYear: self.y, wMonth: self.mo.into(), wDay: self.d.into(), wHour: 12, ..zeroed() };
        let mut f = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        // SAFETY: plain conversions between locals.
        unsafe {
            if SystemTimeToFileTime(&t, &mut f) == 0 {
                return *self;
            }
            let n = (u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime)) - 864_000_000_000;
            let f = FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 };
            let mut t: SYSTEMTIME = std::mem::zeroed();
            FileTimeToSystemTime(&f, &mut t);
            Self { h: self.h, mi: self.mi, s: self.s, ..Self::from(&t) }
        }
    }

    pub fn clock(&self) -> String {
        format!("{:02}:{:02}:{:02}", self.h, self.mi, self.s)
    }

    /// 2026-12-15
    pub fn date(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.mo, self.d)
    }

    /// 2026-12-15 16:02:41, as the details of an event show it.
    pub fn full(&self) -> String {
        format!("{} {}", self.date(), self.clock())
    }

    /// The heading over a day's events: "Today", "Yesterday", "13 Dec"; a day of another year has its year.
    pub fn heading(&self, today: &Self) -> String {
        if self.same_day(today) {
            return t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天").into();
        }
        if self.same_day(&today.day_before()) {
            return t!("Вчера", "Yesterday", ja: "昨日", pt: "Ontem", zh: "昨天").into();
        }
        let months = t!("янв фев мар апр мая июн июл авг сен окт ноя дек", "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec", ja: "1月 2月 3月 4月 5月 6月 7月 8月 9月 10月 11月 12月", pt: "jan fev mar abr mai jun jul ago set out nov dez", zh: "1月 2月 3月 4月 5月 6月 7月 8月 9月 10月 11月 12月");
        let m = months.split(' ').nth(usize::from(self.mo.max(1) - 1)).unwrap_or_default();
        let (d, y) = (self.d, self.y);
        if self.y == today.y { tf!("{d} {m}", "{d} {m}", ja: "{m}{d}日", pt: "{d} {m}", zh: "{m}{d}日") } else { tf!("{d} {m} {y}", "{d} {m} {y}", ja: "{y}年{m}{d}日", pt: "{d} {m} {y}", zh: "{y}年{m}{d}日") }
    }
}

fn zeroed() -> SYSTEMTIME {
    // SAFETY: eight plain numbers.
    unsafe { std::mem::zeroed() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ft(y: u16, mo: u16, d: u16, h: u16, mi: u16) -> u64 {
        let t = SYSTEMTIME { wYear: y, wMonth: mo, wDay: d, wHour: h, wMinute: mi, ..zeroed() };
        let mut f = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        unsafe { SystemTimeToFileTime(&t, &mut f) };
        u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime)
    }

    /// Berlin: UTC+1, and +2 from the last Sunday of March 02:00 to the last Sunday of October 03:00.
    fn berlin() -> TIME_ZONE_INFORMATION {
        let mut z: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
        z.Bias = -60;
        z.DaylightBias = -60;
        z.StandardDate = SYSTEMTIME { wMonth: 10, wDay: 5, wHour: 3, ..zeroed() };
        z.DaylightDate = SYSTEMTIME { wMonth: 3, wDay: 5, wHour: 2, ..zeroed() };
        z
    }

    #[test]
    fn an_event_keeps_the_hour_of_its_own_day_over_the_change_of_the_clocks() {
        let z = berlin();
        let at = |f| Local::in_zone(f, Some(&z)).full();
        assert_eq!(at(ft(2026, 1, 15, 12, 0)), "2026-01-15 13:00:00");
        assert_eq!(at(ft(2026, 7, 15, 12, 0)), "2026-07-15 14:00:00");
        // the night of the change: 00:59 UTC is 01:59, a minute later it is 03:00; in autumn the hour from 02:00 comes twice
        assert_eq!(at(ft(2026, 3, 29, 0, 59)), "2026-03-29 01:59:00");
        assert_eq!(at(ft(2026, 3, 29, 1, 0)), "2026-03-29 03:00:00");
        assert_eq!(at(ft(2026, 10, 25, 0, 30)), "2026-10-25 02:30:00");
        assert_eq!(at(ft(2026, 10, 25, 1, 30)), "2026-10-25 02:30:00");
        // a late evening in UTC is the next day here
        assert_eq!(at(ft(2026, 12, 31, 23, 30)), "2027-01-01 00:30:00");
    }

    #[test]
    fn days_are_named_from_today() {
        let today = Local { y: 2026, mo: 3, d: 1, h: 0, mi: 5, s: 0 };
        let day = |y, mo, d| Local { y, mo, d, h: 23, mi: 59, s: 59 }.heading(&today);
        assert_eq!(day(2026, 3, 1), "Сегодня");
        assert_eq!(day(2026, 2, 28), "Вчера");
        assert_eq!(day(2026, 2, 27), "27 фев");
        assert_eq!(day(2025, 12, 31), "31 дек 2025");
    }
}
