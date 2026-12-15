//! What is asked of a log, and how its answer is read: the XPath of the level chips (and of `/f:`), and one page of events at a time,
//! the next page beginning right after the last event of the one before.
use crate::evt::Res;
use crate::values::Kind;

/// The chips over the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    All,
    /// Critical and errors.
    Errors,
    Warnings,
    Info,
    Verbose,
}

pub const LEVELS: [Level; 5] = [Level::All, Level::Errors, Level::Warnings, Level::Info, Level::Verbose];

/// The keyword of a failed audit of the Security log: its events have the level 0, and a failure is drawn as a warning.
pub const AUDIT_FAILURE: u64 = 0x0010_0000_0000_0000;

impl Level {
    pub fn takes(self, k: Kind) -> bool {
        match self {
            Level::All => true,
            Level::Errors => matches!(k, Kind::Critical | Kind::Error),
            Level::Warnings => k == Kind::Warning,
            Level::Info => k == Kind::Info,
            Level::Verbose => k == Kind::Verbose,
        }
    }

    /// The condition on an event's `System` part. Event Log's XPath has no `not()`, so `Info` also brings failed audits, which are
    /// dropped when they are read (`takes`).
    fn condition(self) -> Option<&'static str> {
        match self {
            Level::All => None,
            Level::Errors => Some("(Level=1 or Level=2)"),
            Level::Warnings => Some("(Level=3 or band(Keywords,4503599627370496))"),
            Level::Info => Some("(Level=0 or Level=4)"),
            Level::Verbose => Some("(Level>=5)"),
        }
    }
}

/// `base` is one `*[ .. ]`: its brackets close only at the very end.
fn single_step(base: &str) -> Option<&str> {
    let inner = base.strip_prefix("*[")?.strip_suffix(']')?;
    let (mut depth, mut quote) = (0i32, None);
    for c in inner.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, '[') => depth += 1,
            (None, ']') => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    (depth == 0 && quote.is_none()).then_some(inner)
}

/// The query for a level, in the last `hours` if given, within `base` (the XPath of `/f:`). A base of another shape than `*[ .. ]` is asked
/// as it is and the level is then applied to what comes.
pub fn xpath(level: Level, hours: Option<u32>, base: Option<&str>) -> String {
    let mut sys: Vec<String> = level.condition().map(String::from).into_iter().collect();
    if let Some(h) = hours {
        sys.push(format!("TimeCreated[timediff(@SystemTime) <= {}]", u64::from(h) * 3_600_000));
    }
    let base = base.map(str::trim).filter(|b| !b.is_empty() && *b != "*");
    if sys.is_empty() {
        return base.unwrap_or("*").to_owned();
    }
    let sys = format!("System[{}]", sys.join(" and "));
    match base {
        None => format!("*[{sys}]"),
        Some(b) => single_step(b).map_or_else(|| b.to_owned(), |inner| format!("*[({inner}) and {sys}]")),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// a page

/// How many events a page has.
pub const PAGE: usize = 1000;
/// How many are shown as soon as they are there: more than a screen holds.
pub const FIRST: usize = 48;
/// How many are asked for at once.
const BATCH: usize = 256;

/// RPC_S_INVALID_BOUND: the events of a batch were too big together. ERROR_EVT_QUERY_RESULT_STALE: the log changed under the query.
const TOO_BIG: u32 = 1734;
const STALE: u32 = 15011;

/// An open query as the page reader needs it.
pub trait Source {
    type Ev;
    /// The next events, at most `max`; none at the end.
    fn next(&mut self, max: usize) -> Res<Vec<Self::Ev>>;
    /// Opens the query again right after `last` (from the top without one). False: that event is gone from the log.
    fn reopen(&mut self, last: Option<&Self::Ev>) -> Res<bool>;
}

/// Reads up to `want` events that `keep` takes and hands them to `sink`, the first few at once. `Some(last)` is the last event read
/// when the log has more behind it: the next page begins after it.
pub fn read_page<S: Source, R>(src: &mut S, want: usize, keep: &mut dyn FnMut(S::Ev) -> (Option<R>, S::Ev), sink: &mut dyn FnMut(Vec<R>)) -> Res<Option<S::Ev>> {
    let (mut got, mut out, mut last, mut size) = (0, Vec::new(), None, BATCH);
    let mut first = true;
    while got < want {
        let ask = (want - got).min(size).min(if first { FIRST } else { usize::MAX });
        let batch = match src.next(ask) {
            Ok(b) => b,
            Err(TOO_BIG | STALE) if size > 1 => {
                size = (ask / 2).max(1);
                if src.reopen(last.as_ref())? {
                    continue;
                }
                Vec::new()
            }
            Err(e) => {
                // what was read before the error is shown
                if got == 0 {
                    return Err(e);
                }
                sink(std::mem::take(&mut out));
                return if e == crate::evt::CANCELLED { Err(e) } else { Ok(None) };
            }
        };
        if batch.is_empty() {
            sink(out);
            return Ok(None);
        }
        for ev in batch {
            let (row, ev) = keep(ev);
            if let Some(r) = row {
                out.push(r);
                got += 1;
            }
            last = Some(ev);
        }
        if first && got >= FIRST.min(want) {
            first = false;
            sink(std::mem::take(&mut out));
        }
    }
    sink(out);
    // one look further, so that "Load older" is offered only when there is something older
    let more = src.next(1).is_ok_and(|b| !b.is_empty());
    Ok(if more { last } else { None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chips_become_conditions_on_the_whole_log() {
        assert_eq!(xpath(Level::All, None, None), "*");
        assert_eq!(xpath(Level::Errors, None, None), "*[System[(Level=1 or Level=2)]]");
        assert_eq!(xpath(Level::Warnings, None, None), format!("*[System[(Level=3 or band(Keywords,{AUDIT_FAILURE}))]]"));
        assert_eq!(xpath(Level::Info, None, None), "*[System[(Level=0 or Level=4)]]");
        assert_eq!(xpath(Level::Verbose, None, None), "*[System[(Level>=5)]]");
        assert_eq!(xpath(Level::Errors, Some(24), None), "*[System[(Level=1 or Level=2) and TimeCreated[timediff(@SystemTime) <= 86400000]]]");
        assert_eq!(xpath(Level::All, Some(1), None), "*[System[TimeCreated[timediff(@SystemTime) <= 3600000]]]");
    }

    #[test]
    fn a_filter_of_the_command_line_is_kept_under_the_chips() {
        let f = "*[System[(EventID=41 or EventID=6008)]]";
        assert_eq!(xpath(Level::All, None, Some(f)), f);
        assert_eq!(xpath(Level::Errors, None, Some(f)), "*[(System[(EventID=41 or EventID=6008)]) and System[(Level=1 or Level=2)]]");
        assert_eq!(xpath(Level::All, None, Some(" * ")), "*");
        // a bracket inside a quoted value is not the end of the step
        let q = "*[EventData[Data='a]b']]";
        assert_eq!(xpath(Level::Info, None, Some(q)), "*[(EventData[Data='a]b']) and System[(Level=0 or Level=4)]]");
        // two steps, another shape: asked as it is
        for odd in ["*[System][EventData]", "Event/System[EventID=1]", "*[System"] {
            assert_eq!(xpath(Level::Errors, None, Some(odd)), odd);
        }
    }

    #[test]
    fn what_a_chip_takes_is_what_the_rows_show() {
        for k in [Kind::Critical, Kind::Error, Kind::Warning, Kind::Info, Kind::Verbose] {
            assert_eq!(LEVELS[1..].iter().filter(|l| l.takes(k)).count(), 1, "{k:?} belongs to one chip");
            assert!(Level::All.takes(k));
        }
    }

    /// A log of numbered events, newest first. `bad` batches bigger than 1 fail when they hold that event; `cleared_at` empties the log
    /// when the reading is there; `stop_at` cancels.
    struct Fake {
        log: Vec<u32>,
        at: usize,
        bad: Option<u32>,
        cleared_at: Option<usize>,
        stop_at: Option<usize>,
        reopened: usize,
    }

    fn fake(n: u32) -> Fake {
        Fake { log: (1..=n).rev().collect(), at: 0, bad: None, cleared_at: None, stop_at: None, reopened: 0 }
    }

    impl Source for Fake {
        type Ev = u32;
        fn next(&mut self, max: usize) -> Res<Vec<u32>> {
            if self.stop_at.is_some_and(|s| self.at >= s) {
                return Err(crate::evt::CANCELLED);
            }
            if self.cleared_at.is_some_and(|s| self.at >= s) {
                self.log.clear();
                self.cleared_at = None;
                return Err(STALE);
            }
            let end = (self.at + max).min(self.log.len());
            let b = self.log[self.at..end].to_vec();
            if b.len() > 1 && self.bad.is_some_and(|n| b.contains(&n)) {
                self.at = usize::MAX / 2; // the place is lost with the error
                return Err(TOO_BIG);
            }
            self.at = end;
            Ok(b)
        }
        fn reopen(&mut self, last: Option<&u32>) -> Res<bool> {
            self.reopened += 1;
            let Some(last) = last else {
                self.at = 0;
                return Ok(true);
            };
            let Some(i) = self.log.iter().position(|n| n == last) else { return Ok(false) };
            self.at = i + 1;
            Ok(true)
        }
    }

    fn page(f: &mut Fake, want: usize) -> (Res<Option<u32>>, Vec<Vec<u32>>) {
        let mut parts = Vec::new();
        let r = read_page(f, want, &mut |e| (Some(e), e), &mut |p| parts.push(p));
        (r, parts)
    }

    #[test]
    fn pages_follow_each_other_without_gaps_or_doubles_while_new_events_come() {
        let mut f = fake(2500);
        let (mut all, mut pages, mut last) = (Vec::new(), 0, None);
        loop {
            if pages > 0 {
                // new events arrived at the top between two pages
                f.log.splice(0..0, [9000 + pages, 8000 + pages]);
                assert!(f.reopen(last.as_ref()).unwrap());
            }
            let (r, parts) = page(&mut f, PAGE);
            assert_eq!(parts[0].len(), FIRST, "the first screen comes on its own");
            all.extend(parts.concat());
            pages += 1;
            last = r.unwrap();
            if last.is_none() {
                break;
            }
        }
        assert_eq!(pages, 3);
        assert_eq!(all, (1..=2500).rev().collect::<Vec<_>>());
    }

    #[test]
    fn older_events_are_offered_only_when_there_are_some() {
        assert_eq!(page(&mut fake(1000), 1000).0, Ok(None));
        assert_eq!(page(&mut fake(1001), 1000).0, Ok(Some(2)), "the page ended at event 2, event 1 is older");
        let (r, parts) = page(&mut fake(0), 1000);
        assert_eq!((r, parts.concat().len(), parts.len()), (Ok(None), 0, 1), "an empty log says so once");
    }

    #[test]
    fn events_too_big_for_a_batch_are_read_in_smaller_ones_from_where_it_stopped() {
        let mut f = fake(900);
        f.bad = Some(500);
        let (r, parts) = page(&mut f, 1000);
        assert_eq!(r, Ok(None));
        assert_eq!(parts.concat(), (1..=900).rev().collect::<Vec<_>>());
        assert!(f.reopened > 0);
    }

    #[test]
    fn a_log_cleared_while_it_is_read_keeps_what_was_read_and_has_nothing_older() {
        let mut f = fake(900);
        f.cleared_at = Some(300);
        let (r, parts) = page(&mut f, 1000);
        assert_eq!(r, Ok(None));
        assert_eq!(parts.concat(), (597..=900).rev().collect::<Vec<_>>());
    }

    #[test]
    fn a_cancelled_reading_ends_with_the_cancel_and_not_as_a_short_log() {
        let mut f = fake(900);
        f.stop_at = Some(0);
        assert_eq!(page(&mut f, 1000), (Err(crate::evt::CANCELLED), Vec::new()));
        let mut f = fake(900);
        f.stop_at = Some(300);
        assert_eq!(page(&mut f, 1000).0, Err(crate::evt::CANCELLED));
    }

    #[test]
    fn what_is_not_kept_does_not_count_and_is_not_read_again() {
        let mut f = fake(400);
        let mut got = Vec::new();
        let last = read_page(&mut f, 100, &mut |e| ((e % 2 == 0).then_some(e), e), &mut |p| got.extend(p)).unwrap().unwrap();
        assert_eq!(got.len(), 100);
        assert!(f.reopen(Some(&last)).unwrap());
        read_page(&mut f, 1000, &mut |e| ((e % 2 == 0).then_some(e), e), &mut |p| got.extend(p)).unwrap();
        assert_eq!(got, (1..=200).rev().map(|n| n * 2).collect::<Vec<_>>());
    }
}
