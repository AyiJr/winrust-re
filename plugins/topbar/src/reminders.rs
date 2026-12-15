//! Calendar reminders: what they are, how a typed line is read, when they ring, and the file they are kept in
//! (`%APPDATA%\WinRust\reminders.txt`, next to the alarms'). `ui::cal_popup` shows and edits them; `alarms_live` aims its one
//! timer at the next one and rings it with the alarms' card and sound.
//!
//! Times: a reminder is a local date and a minute of the day, turned into UTC each time it is looked at, so it keeps its local
//! time over a daylight saving change, another time zone or a changed clock. A time in the hour the clocks skip rings an hour
//! later; one in the hour lived twice rings the first time.
//!
//! Each rings once: that it rang is written to the file before its card comes up, so a restart of the bar does not ring it again.
//! One whose time passed while the PC was off or asleep rings when it is seen: more than [`al::GRACE_MS`] late its card comes
//! without sound, more than [`KEEP_MS`] late there is no card and it only stays on its day in the calendar.
use crate::alarms::{self as al, Kind, Ring, Sound, Tz};
use crate::alarms_live as live;
use std::cell::RefCell;

/// How late a reminder may be seen and still show its card: a week.
pub(crate) const KEEP_MS: i64 = 7 * 86_400_000;
/// «Snooze», minutes.
pub(crate) const SNOOZE_MIN: u8 = 10;
/// The longest text, characters.
pub(crate) const MAX_TEXT: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// Its time (or its snooze) is still to come.
    Wait,
    /// It rang and nobody has answered yet.
    Rang,
    /// «Done» was pressed.
    Done,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Reminder {
    pub id: u32,
    /// The local date as a day number ([`al::days_from_civil`]) and the minute of that day.
    pub day: i64,
    pub min: i32,
    pub text: String,
    pub state: State,
    /// Snoozed: rings again then (UTC ms).
    pub snoozed: Option<i64>,
}

impl Reminder {
    /// When it rings (UTC ms).
    fn at(&self, tz: &dyn Tz) -> i64 {
        self.snoozed.unwrap_or_else(|| tz.to_utc(self.day * 86_400 + i64::from(self.min) * 60))
    }
}

/// «15:30».
pub(crate) fn hhmm(min: i32) -> String {
    format!("{:02}:{:02}", min / 60, min % 60)
}

/// A typed line: the time it starts with («15:30», «9.05», an IME's full-width «１５：３０»), if there is one, and the text after it.
pub(crate) fn parse(line: &str) -> (Option<i32>, &str) {
    let s = line.trim();
    let digit = |c: char| match c {
        '0'..='9' => Some(c as i32 - '0' as i32),
        '０'..='９' => Some(c as i32 - '０' as i32),
        _ => None,
    };
    let mut it = s.chars().peekable();
    let mut used = 0;
    let mut number = |it: &mut std::iter::Peekable<std::str::Chars>, most: usize| {
        let (mut v, mut n) = (0, 0);
        while n < most && let Some(d) = it.peek().copied().and_then(digit) {
            used += it.next().map_or(0, char::len_utf8);
            (v, n) = (v * 10 + d, n + 1);
        }
        (v, n)
    };
    let (h, hn) = number(&mut it, 2);
    let Some(colon) = it.next().filter(|c| matches!(c, ':' | '.' | '：')) else { return (None, s) };
    let (m, mn) = number(&mut it, 2);
    if hn == 0 || mn != 2 || h > 23 || m > 59 {
        return (None, s);
    }
    (Some(h * 60 + m), s[used + colon.len_utf8()..].trim())
}

/// The time a line without one gets: 09:00, today the first full hour at least an hour from `now` (minutes of the day).
pub(crate) fn default_min(today: bool, now: i32) -> i32 {
    if today { ((now + 60 + 59) / 60 * 60).min(23 * 60 + 59) } else { 9 * 60 }
}

/// Everything in the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Book {
    pub items: Vec<Reminder>,
    /// Lines that could not be read (a newer version's, a damaged one): written back as they are.
    other: Vec<String>,
    next_id: u32,
}

impl Book {
    pub(crate) fn get(&mut self, id: u32) -> Option<&mut Reminder> {
        self.items.iter_mut().find(|r| r.id == id)
    }

    /// The reminders of a day by their time.
    pub(crate) fn on(&self, day: i64) -> Vec<Reminder> {
        let mut v: Vec<Reminder> = self.items.iter().filter(|r| r.day == day).cloned().collect();
        v.sort_by_key(|r| r.min);
        v
    }

    /// A new reminder, or new words and time for reminder `id`; it waits for its time (again). Its id.
    pub(crate) fn set(&mut self, id: Option<u32>, day: i64, min: i32, text: &str) -> u32 {
        let text = al::one_line(text).trim().chars().take(MAX_TEXT).collect();
        let id = id.filter(|&i| self.get(i).is_some()).unwrap_or_else(|| {
            self.next_id += 1;
            self.next_id
        });
        self.items.retain(|r| r.id != id);
        self.items.push(Reminder { id, day, min, text, state: State::Wait, snoozed: None });
        id
    }

    /// The next time one of them rings (UTC ms).
    pub(crate) fn next_due(&self, tz: &dyn Tz) -> Option<i64> {
        self.items.iter().filter(|r| r.state == State::Wait).map(|r| r.at(tz)).min()
    }

    /// Takes what is due: each as `(when it was due, the reminder)`, the earliest first, and none of them a second time.
    pub(crate) fn take_due(&mut self, now: i64, tz: &dyn Tz) -> Vec<(i64, Reminder)> {
        let mut due = Vec::new();
        for r in self.items.iter_mut().filter(|r| r.state == State::Wait) {
            let at = r.at(tz);
            if at <= now {
                (r.state, r.snoozed) = (State::Rang, None);
                due.push((at, r.clone()));
            }
        }
        due.sort_by_key(|d| d.0);
        due
    }

    /// The card's answer: again at `again` (UTC ms), or done.
    pub(crate) fn answer(&mut self, id: u32, again: Option<i64>) {
        if let Some(r) = self.get(id) {
            (r.state, r.snoozed) = (if again.is_some() { State::Wait } else { State::Done }, again);
        }
    }

    /// The next one still to come on the local day of `now`: its minute (where its snooze put it) and its text.
    pub(crate) fn next_on_day(&self, now: i64, tz: &dyn Tz) -> Option<(i32, &str)> {
        let today = tz.to_local(now).div_euclid(86_400);
        let (at, r) = self.items.iter().filter(|r| r.state == State::Wait).map(|r| (r.at(tz), r)).filter(|x| x.0 > now).min_by_key(|x| x.0)?;
        let l = tz.to_local(at);
        (l.div_euclid(86_400) == today).then(|| ((l.rem_euclid(86_400) / 60) as i32, r.text.as_str()))
    }

    // -- the file

    /// One line for each, the text last on its line.
    pub(crate) fn save(&self) -> String {
        let mut s = String::from("winrust-reminders 1\r\n");
        for r in &self.items {
            let (y, m, d) = al::civil_from_days(r.day);
            let state = match r.state {
                State::Wait => "wait",
                State::Rang => "rang",
                State::Done => "done",
            };
            s += &format!("reminder id={} at={y:04}-{m:02}-{d:02}T{} state={state} snoozed={} text={}\r\n", r.id, hhmm(r.min), r.snoozed.unwrap_or(0), r.text);
        }
        for l in &self.other {
            s += &format!("{l}\r\n");
        }
        s
    }

    pub(crate) fn load(text: &str) -> Self {
        let mut b = Self::default();
        for line in text.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty() && !l.starts_with("winrust-reminders ")) {
            match read(line).filter(|r| b.items.iter().all(|x| x.id != r.id)) {
                Some(r) => {
                    b.next_id = b.next_id.max(r.id);
                    b.items.push(r);
                }
                None => b.other.push(line.to_string()),
            }
        }
        b
    }
}

/// A reminder from its line of the file.
fn read(line: &str) -> Option<Reminder> {
    let (head, text) = line.strip_prefix("reminder ")?.split_once(" text=")?;
    let get = |k: &str| head.split_whitespace().filter_map(|w| w.split_once('=')).find(|x| x.0 == k).map(|x| x.1);
    let (date, time) = get("at")?.split_once('T')?;
    let mut n = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (n.next()??, n.next()??, n.next()??);
    let day = al::days_from_civil(y, m, d);
    let (Some(min), "") = parse(time) else { return None };
    // a date that is not in the calendar (February 30) comes back as another one
    ((1601..=9999).contains(&y) && (1..=12).contains(&m) && al::civil_from_days(day) == (y, m, d)).then_some(())?;
    Some(Reminder {
        id: get("id")?.parse().ok().filter(|&i| i < 1 << 29)?, // the calendar's controls are numbered by it
        day,
        min,
        text: text.to_string(),
        state: match get("state")? {
            "wait" => State::Wait,
            "rang" => State::Rang,
            "done" => State::Done,
            _ => return None,
        },
        snoozed: get("snoozed").and_then(|v| v.parse().ok()).filter(|&v| v > 0),
    })
}

// ---------------------------------------------------------------------------------------------------------------------
// the one book of the bar

thread_local! {
    static BOOK: RefCell<Option<Book>> = const { RefCell::new(None) };
}

/// The user's file; none in a picture (`--render`) and in tests.
fn path() -> Option<std::path::PathBuf> {
    if cfg!(test) || live::is_demo() {
        return None;
    }
    std::env::var_os("APPDATA").map(|p| std::path::PathBuf::from(p).join("WinRust").join("reminders.txt"))
}

/// The book; read from the file the first time.
pub(crate) fn with<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    BOOK.with_borrow_mut(|b| {
        f(b.get_or_insert_with(|| {
            let Some(p) = path() else { return Book::default() };
            match std::fs::read(&p) {
                Ok(t) => Book::load(&String::from_utf8_lossy(&t)),
                Err(_) => {
                    // a file that is there and cannot be read now: what is written next must not take its place
                    let _ = std::fs::rename(&p, p.with_extension("unread.txt"));
                    Book::default()
                }
            }
        }))
    })
}

fn save() {
    if let Some(p) = path() {
        al::write_atomic(&p, &with(|b| b.save()));
    }
}

/// Adds a reminder, or changes reminder `id` (see [`Book::set`]): kept, and the timer aims at the next one.
pub(crate) fn set(id: Option<u32>, day: i64, min: i32, text: &str) {
    let id = with(|b| b.set(id, day, min, text));
    changed(id);
}

pub(crate) fn delete(id: u32) {
    with(|b| b.items.retain(|r| r.id != id));
    changed(id);
}

/// What the user changed is kept, and a card that still shows how it was goes.
fn changed(id: u32) {
    save();
    live::with(|s| s.drop_ring(Kind::Reminder, id));
    // SAFETY: our own bar windows and their timer.
    unsafe {
        live::arm();
        crate::bars::invalidate_all();
    }
}

/// The ring card was answered.
pub(crate) fn answer(id: u32, again: Option<i64>) {
    with(|b| b.answer(id, again));
    save();
}

/// What fell due, as rings for the alarms' queue; that they rang is in the file before they do.
pub(crate) fn due(now: i64) -> Vec<Ring> {
    let due = with(|b| b.take_due(now, live::tz()));
    if !due.is_empty() {
        save();
    }
    let (snd, vol) = live::with(|s| (s.prefs.snd, s.prefs.vol));
    rings(due, now, snd, vol)
}

fn rings(due: Vec<(i64, Reminder)>, now: i64, snd: Sound, vol: u8) -> Vec<Ring> {
    due.into_iter()
        .filter(|(at, _)| now - at <= KEEP_MS)
        .map(|(at, r)| Ring {
            kind: Kind::Reminder,
            id: r.id,
            label: r.text,
            h: (r.min / 60) as u8,
            m: (r.min % 60) as u8,
            total: 0,
            snd,
            vol,
            fade: false,
            snz: SNOOZE_MIN,
            since: now,
            day: r.day,
            quiet: now - at > al::GRACE_MS,
        })
        .collect()
}

/// When the next one rings (UTC ms).
pub(crate) fn next_due() -> Option<i64> {
    with(|b| b.next_due(live::tz()))
}

/// The next reminder still to come today, for the Dynamic Island: its time («15:30») and its text. The bar is painted again
/// whenever the answer may have changed (one added, changed, deleted, answered, or rung).
#[allow(dead_code)] // the island is made on another branch
pub(crate) fn next_today() -> Option<(String, String)> {
    with(|b| b.next_on_day(live::now(), live::tz()).map(|(min, text)| (hhmm(min), text.to_string())))
}

/// The mockup's reminders for pictures and tests: two today (26 November 2026), one two days later, six on 3 December.
pub(crate) fn demo() {
    let mut b = Book::default();
    let day = al::days_from_civil(2026, 11, 26);
    for (d, min, text) in [
        (0, 930, "Call mom"),
        (0, 1140, "Pay for hosting"),
        (2, 540, "Send the invoice to Anastasia"),
        (7, 510, "Passport photos"),
        (7, 600, "Design review: v0.8.3 island"),
        (7, 780, "Lunch with Dima"),
        (7, 1005, "Pick up the parcel"),
        (7, 1080, "Gym"),
        (7, 1290, "Back up the laptop"),
    ] {
        b.set(None, day + d, min, text);
    }
    BOOK.set(Some(b));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zone an hour east of UTC with summer time from 29 March to 25 October 2026, 01:00 UTC, reading local times as Windows does.
    struct Zone;

    fn at(mo: i64, d: i64, h: i64, mi: i64) -> i64 {
        al::days_from_civil(2026, mo, d) * 86_400 + h * 3600 + mi * 60
    }

    impl Tz for Zone {
        fn to_local(&self, utc: i64) -> i64 {
            utc.div_euclid(1000) + if (at(3, 29, 1, 0)..at(10, 25, 1, 0)).contains(&utc.div_euclid(1000)) { 7200 } else { 3600 }
        }
        fn to_utc(&self, local: i64) -> i64 {
            let summer = (local - 7200) * 1000;
            if self.to_local(summer) == local { summer } else { (local - 3600) * 1000 }
        }
    }

    fn day(mo: i64, d: i64) -> i64 {
        al::days_from_civil(2026, mo, d)
    }

    #[test]
    fn a_typed_line_is_a_time_and_a_text() {
        for (line, min, text) in [
            ("15:30 call mom", Some(930), "call mom"),
            ("  9.05   позвонить маме ", Some(545), "позвонить маме"),
            ("１５：３０ 母に電話", Some(930), "母に電話"),
            ("15:30给妈妈打电话", Some(930), "给妈妈打电话"),
            ("00:00", Some(0), ""),
            ("24:00 late", None, "24:00 late"),
            ("12:60 late", None, "12:60 late"),
            ("12:5 short", None, "12:5 short"),
            (":30 half", None, ":30 half"),
            ("buy milk at 18:00", None, "buy milk at 18:00"),
            ("", None, ""),
        ] {
            assert_eq!(parse(line), (min, text), "{line:?}");
        }
        // without a time: 09:00, today the first full hour at least an hour ahead, and never past midnight
        assert_eq!(default_min(false, 1000), 540);
        assert_eq!((default_min(true, 237), default_min(true, 240), default_min(true, 23 * 60)), (300, 300, 1439));
    }

    #[test]
    fn it_fires_once_also_after_a_restart_and_snoozes() {
        let mut b = Book::default();
        let id = b.set(None, day(11, 26), 930, "Call mom");
        let due = at(11, 26, 14, 30) * 1000;
        assert_eq!(b.next_due(&Zone), Some(due));
        assert!(b.take_due(due - 1, &Zone).is_empty());
        assert_eq!(b.take_due(due, &Zone).len(), 1);
        assert!(b.take_due(due + 1, &Zone).is_empty());
        // the bar starts again before it was answered, or the clock is set back: not a second time
        let mut b = Book::load(&b.save());
        assert!(b.take_due(due - 3_600_000, &Zone).is_empty() && b.take_due(due + 60_000, &Zone).is_empty());
        assert_eq!((b.next_due(&Zone), b.items[0].state), (None, State::Rang));
        // the snooze is kept over a restart too, and rings once
        b.answer(id, Some(due + 600_000));
        let mut b = Book::load(&b.save());
        assert_eq!(b.next_due(&Zone), Some(due + 600_000));
        assert_eq!(b.take_due(due + 700_000, &Zone).len(), 1);
        b.answer(id, None);
        assert_eq!((b.next_due(&Zone), b.items[0].state), (None, State::Done));
        // a new time makes it wait again
        assert_eq!(b.set(Some(id), day(11, 27), 600, "Call mom"), id);
        assert_eq!((b.items.len(), b.next_due(&Zone)), (1, Some(at(11, 27, 9, 0) * 1000)));
    }

    #[test]
    fn missed_ones_show_late_without_sound_and_very_old_ones_only_on_their_day() {
        let mut b = Book::default();
        for (d, min, text) in [(26, 900, "just now"), (26, 600, "this morning"), (20, 600, "six days"), (10, 600, "two weeks")] {
            b.set(None, day(11, d), min, text);
        }
        let now = at(11, 26, 14, 2) * 1000; // 15:02: the PC woke
        let due = b.take_due(now, &Zone);
        assert_eq!(due.len(), 4);
        let r = rings(due, now, Sound::Chime, 70);
        assert_eq!(r.iter().map(|r| (r.label.as_str(), r.quiet)).collect::<Vec<_>>(), [("six days", true), ("this morning", true), ("just now", false)]);
        // in the alarms' queue the one on time comes first, with its sound
        let mut s = al::Store::new(now);
        s.queue(r, now);
        assert_eq!((s.rings[0].label.as_str(), s.rings[0].quiet), ("just now", false));
        // nobody answers it: after ten minutes it goes quiet and waits, it does not go away as an alarm does
        assert!(s.expire(now + al::RING_LIMIT_MS + 1) && !s.expire(now + 5 * al::RING_LIMIT_MS));
        assert!(s.rings.len() == 3 && s.rings.iter().all(|r| r.quiet));
    }

    #[test]
    fn local_time_is_kept_over_daylight_saving() {
        let utc = |d, min| Reminder { id: 1, day: d, min, text: String::new(), state: State::Wait, snoozed: None }.at(&Zone);
        // written in winter for a summer day: 09:00 summer time
        assert_eq!(utc(day(7, 1), 540), at(7, 1, 7, 0) * 1000);
        assert_eq!(utc(day(10, 26), 540), at(10, 26, 8, 0) * 1000);
        // 02:30 twice: the first; 02:30 skipped: an hour later on the clock
        assert_eq!(utc(day(10, 25), 150), at(10, 25, 0, 30) * 1000);
        assert_eq!(Zone.to_local(utc(day(3, 29), 150)), at(3, 29, 3, 30));
    }

    #[test]
    fn the_next_one_today() {
        let mut b = Book::default();
        b.set(None, day(11, 26), 1140, "Pay for hosting");
        let first = b.set(None, day(11, 26), 930, "Call mom");
        b.set(None, day(11, 27), 480, "Tomorrow");
        let t = |h: i64, m| at(11, 26, h - 1, m) * 1000;
        assert_eq!(b.next_on_day(t(4, 0), &Zone), Some((930, "Call mom")));
        b.take_due(t(15, 30), &Zone);
        assert_eq!(b.next_on_day(t(15, 30), &Zone), Some((1140, "Pay for hosting")));
        b.answer(first, Some(t(15, 40)));
        assert_eq!(b.next_on_day(t(15, 30), &Zone), Some((940, "Call mom")), "where the snooze put it");
        b.take_due(t(20, 0), &Zone);
        assert_eq!(b.next_on_day(t(20, 0), &Zone), None, "tomorrow's is not today's");
    }

    #[test]
    fn the_file_keeps_what_it_does_not_know() {
        let mut b = Book::default();
        b.set(None, day(11, 26), 930, "Позвонить маме text=x");
        let id = b.set(None, day(12, 3), 5, "two\nlines");
        b.answer(id, Some(123));
        let text = b.save() + "repeat id=1 every=week\r\nreminder id=3 at=2026-02-30T10:00 state=wait snoozed=0 text=no such day\r\nreminder id=4 at=2026-1";
        let mut back = Book::load(&text);
        assert_eq!(back.items, b.items);
        assert_eq!(back.items[1].text, "two lines");
        assert_eq!(back.other.len(), 3);
        assert_eq!(Book::load(&back.save()), back);
        assert!(back.set(None, 0, 0, "new") > id, "ids are not used twice");
        assert_eq!(back.set(None, 0, 0, &"я".repeat(100)), 4);
        assert_eq!(back.items.last().unwrap().text.chars().count(), MAX_TEXT);
        assert_eq!(Book::load(""), Book::default());
    }
}
