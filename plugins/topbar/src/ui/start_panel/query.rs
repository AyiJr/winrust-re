//! What a typed query finds, as the "Search" design ranks and arranges it: every app, file, setting and action is scored against
//! the query, the best of them all is the top hit, the rest stand in sections by kind (apps in tiles, files and settings in
//! cards, actions in chips), and the filter keeps to one kind. Nothing here draws or reads the machine: the launcher hands in
//! what it has (`results.rs`) and lays out what comes back.
use std::ops::Range;

/// The kinds of things a query finds, in the order of the filter chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    App,
    File,
    Setting,
    Action,
}

impl Kind {
    pub(super) const ALL: [Kind; 4] = [Kind::App, Kind::File, Kind::Setting, Kind::Action];

    /// How many of a kind the unfiltered list shows; the rest wait behind "Show all".
    pub(super) fn limit(self) -> usize {
        if self == Kind::App { 8 } else { 3 }
    }

    /// The columns its section has.
    pub(super) fn cols(self) -> usize {
        if self == Kind::App { 8 } else { 3 }
    }

    /// An app wins over a setting, a setting over an action, an action over a file that matches as well.
    fn boost(self) -> i32 {
        match self {
            Kind::App => 40,
            Kind::Setting => 20,
            Kind::Action => 10,
            Kind::File => 0,
        }
    }
}

/// How many of one kind the filtered list shows.
pub(super) const FILTERED: usize = 24;

/// Something the query is tried on.
pub(super) struct Cand<T> {
    pub(super) kind: Kind,
    pub(super) name: String,
    /// Other words it is found by (a setting's name in another language, "capture" for the screenshot tool).
    pub(super) kw: String,
    /// The score it has even when its name does not match (a file the search service found by its own rules); 0: none.
    pub(super) floor: i32,
    pub(super) what: T,
}

/// Something the query found.
#[derive(Clone, Debug)]
pub(super) struct Hit<T> {
    pub(super) kind: Kind,
    pub(super) name: String,
    /// The characters of the name that matched (their indices), for the highlight.
    pub(super) hits: Vec<usize>,
    pub(super) score: i32,
    pub(super) what: T,
}

/// A section of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Sec {
    /// `None`: the chips of the actions, which also hold what can be done with the query itself.
    pub(super) kind: Option<Kind>,
    /// How many of the kind matched.
    pub(super) n: usize,
    /// There are more than the section shows: "Show all".
    pub(super) more: bool,
    /// Its items in `Found::flat`.
    pub(super) items: Range<usize>,
}

/// The list as it is shown.
pub(super) struct Found<T> {
    /// How many of each kind matched, in the order of `Kind::ALL`.
    pub(super) counts: [usize; 4],
    /// Everything shown, in the order the keys walk it: the top hit, the sections, the chips.
    pub(super) flat: Vec<Hit<T>>,
    /// `flat[0]` is the top hit.
    pub(super) top: bool,
    pub(super) secs: Vec<Sec>,
    /// Where each item stands for the arrow keys: its column on a scale of 0..4 across the list, and its line.
    pub(super) pos: Vec<(f32, f32)>,
}

impl<T> Default for Found<T> {
    fn default() -> Self {
        Self { counts: [0; 4], flat: Vec::new(), top: false, secs: Vec::new(), pos: Vec::new() }
    }
}

impl<T> Found<T> {
    /// How many things matched in all (what the "All" chip says).
    pub(super) fn total(&self) -> usize {
        self.counts.iter().sum()
    }

    /// The filters there are chips for: all, then every kind that has something (and the one that is on, even with nothing).
    pub(super) fn scopes(&self, scope: Option<Kind>) -> Vec<Option<Kind>> {
        std::iter::once(None).chain(Kind::ALL.into_iter().zip(self.counts).filter(|&(k, n)| n > 0 || scope == Some(k)).map(|(k, _)| Some(k))).collect()
    }

    /// The filter Tab goes to (Shift+Tab: `back`), round and round.
    pub(super) fn next_scope(&self, scope: Option<Kind>, back: bool) -> Option<Kind> {
        let all = self.scopes(scope);
        let i = all.iter().position(|&s| s == scope).unwrap_or(0);
        all[(i + if back { all.len() - 1 } else { 1 }) % all.len()]
    }
}

/// Lower case, one character for one (the indices stay those of the name), `ё` as `е`.
fn norm(s: &str) -> Vec<char> {
    s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).map(|c| if c == 'ё' { 'е' } else { c }).collect()
}

/// Where the words of a name start: after a space or a sign, at a camelCase hump, where letters meet digits.
fn starts(name: &[char]) -> Vec<usize> {
    let mut at = vec![0];
    for i in 1..name.len() {
        let (p, c) = (name[i - 1], name[i]);
        if (!p.is_alphanumeric() && c.is_alphanumeric()) || (p.is_lowercase() && c.is_uppercase()) || (p.is_alphabetic() && c.is_ascii_digit()) {
            at.push(i);
        }
    }
    at
}

/// How well a name answers the query (lower case, see `norm`), and which of its characters matched: the whole name, its
/// beginning, the beginning of a word, the initials ("tm" is Task Manager), a place inside it (from two letters), a keyword,
/// and from three letters the letters in order with gaps between them (a typo).
fn score(name: &str, kw: &str, q: &[char]) -> Option<(i32, Vec<usize>)> {
    let orig: Vec<char> = name.chars().collect();
    let n = norm(name);
    let len = q.len();
    if len == 0 || n.is_empty() {
        return None;
    }
    let at = |i: usize| n.len() >= i + len && n[i..i + len] == *q;
    let run = |i: usize| (i..i + len).collect::<Vec<_>>();
    if n == q {
        return Some((1000, run(0)));
    }
    if at(0) {
        return Some((900 - (n.len() - len).min(60) as i32, run(0)));
    }
    let words = starts(&orig);
    if let Some(&i) = words.iter().find(|&&i| i > 0 && at(i)) {
        return Some((800 - i.min(40) as i32, run(i)));
    }
    if len >= 2 {
        if !q.contains(&' ') && words.len() >= len && words.iter().zip(q).all(|(&i, &c)| n[i] == c) {
            return Some((740, words[..len].to_vec()));
        }
        if let Some(i) = (0..n.len()).find(|&i| at(i)) {
            return Some((600 - i.min(40) as i32, run(i)));
        }
        let typed: String = q.iter().collect();
        let kw: String = norm(kw).into_iter().collect();
        if kw.split_whitespace().any(|w| w.starts_with(&typed)) {
            return Some((460, Vec::new()));
        }
        if len >= 3 && kw.split_whitespace().any(|w| w.contains(&typed)) {
            return Some((360, Vec::new()));
        }
    }
    if len >= 3 {
        let (mut hits, mut gaps) = (Vec::new(), 0);
        for (i, &c) in n.iter().enumerate() {
            if hits.len() < len && c == q[hits.len()] {
                gaps += hits.last().map_or(0, |&l| i - l - 1);
                hits.push(i);
            }
        }
        if hits.len() == len && gaps <= len + 2 {
            return Some((260 - gaps as i32 * 12, hits));
        }
    }
    None
}

/// Everything of `cands` that answers `q`, the best first (things that score the same stay in the order given). Loose matches
/// (a keyword, a typo) are dropped when something matched by its name.
pub(super) fn search<T>(cands: Vec<Cand<T>>, q: &str) -> Vec<Hit<T>> {
    let q = norm(q.trim());
    let mut out: Vec<Hit<T>> = cands
        .into_iter()
        .filter_map(|c| {
            let (s, hits) = score(&c.name, &c.kw, &q).map(|(s, hits)| (s + c.kind.boost(), hits)).or_else(|| (c.floor > 0 && !q.is_empty()).then(|| (c.floor, Vec::new())))?;
            Some(Hit { kind: c.kind, name: c.name, hits, score: s.max(c.floor), what: c.what })
        })
        .collect();
    out.sort_by_key(|h| std::cmp::Reverse(h.score));
    if out.first().is_some_and(|h| h.score >= 600) {
        out.retain(|h| h.score >= 300);
    }
    out
}

/// Arranges what was found. Unfiltered: the best is the top hit, the kinds follow in sections (the kind of the best match
/// first) with `Kind::limit` items each, and the chips at the end hold the actions and `tail` (what can be done with the
/// query itself: search the web for it). Filtered: only that kind, up to `FILTERED` of it, and neither a top hit nor the tail.
pub(super) fn arrange<T>(hits: Vec<Hit<T>>, scope: Option<Kind>, tail: Vec<Hit<T>>) -> Found<T> {
    let mut found = Found { counts: Kind::ALL.map(|k| hits.iter().filter(|h| h.kind == k).count()), ..Found::default() };
    let mut line = 0.0;
    let mut by_kind: Vec<(Kind, Vec<Hit<T>>)> = Kind::ALL.into_iter().map(|k| (k, Vec::new())).collect();
    let mut hits = hits.into_iter();
    if scope.is_none()
        && let Some(top) = hits.next()
    {
        found.flat.push(top);
        found.pos.push((2.0, line));
        found.top = true;
        line += 1.0;
    }
    for h in hits {
        by_kind[Kind::ALL.iter().position(|&k| k == h.kind).unwrap_or(0)].1.push(h);
    }
    by_kind.retain(|(k, list)| !list.is_empty() && scope.is_none_or(|s| s == *k));
    by_kind.sort_by_key(|(_, list)| std::cmp::Reverse(list[0].score));
    let mut chips = Vec::new();
    for (kind, list) in by_kind {
        let (n, shown) = (list.len(), if scope.is_some() { FILTERED } else { kind.limit() });
        if kind == Kind::Action {
            chips = list;
            chips.truncate(shown);
            continue;
        }
        let from = found.flat.len();
        let cols = kind.cols();
        for (i, h) in list.into_iter().take(shown).enumerate() {
            found.flat.push(h);
            found.pos.push((((i % cols) as f32 + 0.5) / cols as f32 * 4.0, line + (i / cols) as f32));
        }
        let shown = found.flat.len() - from;
        line += shown.div_ceil(cols) as f32;
        found.secs.push(Sec { kind: Some(kind), n, more: scope.is_none() && n > shown, items: from..from + shown });
    }
    if scope.is_none() {
        chips.extend(tail);
    }
    if !chips.is_empty() {
        let (from, n) = (found.flat.len(), chips.len());
        found.pos.extend((0..n).map(|i| ((i as f32 + 0.5) / n as f32 * 4.0, line)));
        found.flat.extend(chips);
        found.secs.push(Sec { kind: None, n: found.counts[3], more: false, items: from..from + n });
    }
    found
}

/// The item an arrow key goes to from item `sel` (`dx`, `dy`: -1, 0 or 1): the nearest one that way, an item straight ahead
/// before one aside; a line's end goes on to the next item of the list. Nothing that way: it stays.
pub(super) fn step(pos: &[(f32, f32)], sel: usize, dx: i32, dy: i32) -> usize {
    let Some(&p) = pos.get(sel) else { return 0 };
    let mut best: Option<(usize, f32)> = None;
    for (i, &o) in pos.iter().enumerate() {
        let (ddx, ddy) = (o.0 - p.0, o.1 - p.1);
        let along = if dx != 0 { ddx * dx as f32 } else { ddy * dy as f32 };
        if i == sel || along <= 0.01 || (dx != 0 && ddy.abs() > 0.6) {
            continue;
        }
        let far = along + if dx != 0 { ddy.abs() } else { ddx.abs() } * 2.2;
        if best.is_none_or(|b| far < b.1) {
            best = Some((i, far));
        }
    }
    match best {
        Some((i, _)) => i,
        None if dx != 0 => (sel as i32 + dx).clamp(0, pos.len() as i32 - 1) as usize,
        None => sel,
    }
}

/// The parts of `name` (as byte ranges) that the matched characters `hits` cover, neighbours joined: what is drawn in the
/// accent colour or underlined.
pub(super) fn ranges(name: &str, hits: &[usize]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, (at, ch)) in name.char_indices().enumerate() {
        if !hits.contains(&i) {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.end == at => last.end = at + ch.len_utf8(),
            _ => out.push(at..at + ch.len_utf8()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(kind: Kind, name: &str, kw: &str) -> Cand<()> {
        Cand { kind, name: name.to_string(), kw: kw.to_string(), floor: 0, what: () }
    }

    /// A machine in small: the apps, files, settings and actions the design's own examples are about.
    fn machine() -> Vec<Cand<()>> {
        let mut v: Vec<Cand<()>> = ["Task Manager", "Terminal", "Telegram", "Settings", "Snipping", "Spotify", "Store", "Photos", "Notepad", "Git Bash", "Git GUI", "Python 3.15", "PhotoCraft", "Paint", "Microsoft Edge"]
            .iter()
            .map(|n| cand(Kind::App, n, if *n == "Snipping" { "screenshot capture" } else { "" }))
            .collect();
        v.extend(["Screenshot 2026-11-26 194.png", "wallpaper.jpg", "config.toml", "Plan 2027.docx"].iter().map(|n| cand(Kind::File, n, "")));
        v.push(cand(Kind::Setting, "Display", "screen scale monitor"));
        v.push(cand(Kind::Setting, "Dark mode", "theme appearance"));
        v.push(cand(Kind::Setting, "Bluetooth", "wireless"));
        v.push(cand(Kind::Action, "Take a screenshot", "snip capture print screen"));
        v.push(cand(Kind::Action, "Sleep", "suspend"));
        v
    }

    fn names<T>(hits: &[Hit<T>]) -> Vec<&str> {
        hits.iter().map(|h| h.name.as_str()).collect()
    }

    #[test]
    fn the_top_hit_is_the_best_match_whatever_its_kind() {
        let top = |q: &str| search(machine(), q).first().map(|h| (h.name.clone(), h.kind));
        assert_eq!(top("terminal"), Some(("Terminal".into(), Kind::App)), "the whole name");
        assert_eq!(top("te"), Some(("Terminal".into(), Kind::App)), "a beginning; what matches alike stays in the order given");
        assert_eq!(top("s"), Some(("Store".into(), Kind::App)), "of the names that begin with it, the shortest");
        assert_eq!(top("tm"), Some(("Task Manager".into(), Kind::App)), "the initials");
        assert_eq!(top("manager"), Some(("Task Manager".into(), Kind::App)), "the beginning of a word");
        assert_eq!(top("blue"), Some(("Bluetooth".into(), Kind::Setting)));
        assert_eq!(top("dark"), Some(("Dark mode".into(), Kind::Setting)));
        assert_eq!(top("screen"), Some(("Screenshot 2026-11-26 194.png".into(), Kind::File)), "a file that begins with it beats a word inside an action");
        assert_eq!(top("wallp"), Some(("wallpaper.jpg".into(), Kind::File)));
        assert_eq!(top("ТЕЛЕ"), None, "nothing of that name here");
        assert_eq!(top("zzqx"), None);
        assert_eq!(top("   "), None, "nothing typed finds nothing");
    }

    #[test]
    fn a_name_beats_a_keyword_and_a_typo_is_forgiven_only_when_nothing_matched_by_name() {
        // "screen": the file and the action have it in the name; Snipping and Display only know it as a keyword and stay,
        // because a keyword is not a loose match of the lowest kind
        let hits = search(machine(), "screen");
        assert_eq!(names(&hits), ["Screenshot 2026-11-26 194.png", "Take a screenshot", "Snipping", "Display"]);
        assert!(hits[0].score > hits[1].score && hits[1].score >= 600 && hits[2].score < 600);
        // a typo: the letters in order with a gap
        let hits = search(machine(), "ntpad");
        assert_eq!(names(&hits), ["Notepad"]);
        assert_eq!(hits[0].hits, [0, 2, 4, 5, 6]);
        // with a real match in the list the typos are dropped: "pho" must not bring "Python" in
        assert_eq!(names(&search(machine(), "pho")), ["Photos", "PhotoCraft"]);
        // one letter only matches beginnings of names and of words
        assert!(search(machine(), "s").iter().all(|h| h.name.to_lowercase().split(' ').any(|w| w.starts_with('s'))));
        // an app before a setting before an action before a file when they match alike
        let mut v = vec![cand(Kind::File, "Paint", ""), cand(Kind::Action, "Paint", ""), cand(Kind::Setting, "Paint", ""), cand(Kind::App, "Paint", "")];
        v.push(Cand { floor: 300, ..cand(Kind::File, "report-final.docx", "") });
        let hits = search(v, "paint");
        assert_eq!(hits.iter().map(|h| h.kind).collect::<Vec<_>>(), [Kind::App, Kind::Setting, Kind::Action, Kind::File, Kind::File]);
        assert_eq!(hits[4].score, 300, "what the file service found by its own rules stays at the end");
    }

    #[test]
    fn the_matched_letters_are_marked_where_they_are_in_the_name() {
        // the ranges as (start, end) pairs
        let marks = |name: &str, hits: &[usize]| ranges(name, hits).into_iter().map(|r| (r.start, r.end)).collect::<Vec<_>>();
        let hit = |name: &str, q: &str| search(vec![cand(Kind::App, name, "")], q).pop().map(|h| marks(&h.name, &h.hits));
        assert_eq!(hit("Terminal", "term"), Some(vec![(0, 4)]));
        assert_eq!(hit("Task Manager", "tm"), Some(vec![(0, 1), (5, 6)]), "the initials, apart");
        assert_eq!(hit("Take a screenshot", "screen"), Some(vec![(7, 13)]));
        assert_eq!(hit("PhotoCraft", "craft"), Some(vec![(5, 10)]), "a camelCase hump starts a word");
        assert_eq!(hit("Python 3.15", "3"), Some(vec![(7, 8)]));
        // two bytes a letter: the ranges are of bytes, and never cut a letter
        assert_eq!(hit("Проводник", "вод"), Some(vec![(6, 12)]));
        assert_eq!(hit("Ёлка", "ел"), Some(vec![(0, 4)]), "ё is found by е");
        assert_eq!(hit("Snipping", "nip"), Some(vec![(1, 4)]));
        assert_eq!(marks("abc", &[]), []);
        assert_eq!(marks("abc", &[0, 1, 2, 9]), [(0, 3)], "an index beyond the name marks nothing");
    }

    #[test]
    fn the_filters_count_every_kind_and_keep_to_one() {
        let found = arrange(search(machine(), "s"), None, Vec::new());
        // Settings, Snipping, Spotify, Store; the screenshot file; nothing of the settings; "Take a screenshot" and Sleep
        assert_eq!(found.counts, [4, 1, 0, 2]);
        assert_eq!(found.total(), 7);
        assert_eq!(found.scopes(None), [None, Some(Kind::App), Some(Kind::File), Some(Kind::Action)], "no chip for a kind with nothing");
        assert!(found.top);
        assert_eq!(names(&found.flat), ["Store", "Spotify", "Settings", "Snipping", "Screenshot 2026-11-26 194.png", "Sleep", "Take a screenshot"]);
        // the sections: the three other apps, the file, and the chips of the actions at the end
        assert_eq!(found.secs, [
            Sec { kind: Some(Kind::App), n: 3, more: false, items: 1..4 },
            Sec { kind: Some(Kind::File), n: 1, more: false, items: 4..5 },
            Sec { kind: None, n: 2, more: false, items: 5..7 },
        ]);
        // filtered: that kind alone, no top hit, the counts as they were
        let apps = arrange(search(machine(), "s"), Some(Kind::App), Vec::new());
        assert_eq!((apps.top, names(&apps.flat)), (false, vec!["Store", "Spotify", "Settings", "Snipping"]));
        assert_eq!((apps.counts, apps.secs.len()), ([4, 1, 0, 2], 1));
        let actions = arrange(search(machine(), "s"), Some(Kind::Action), Vec::new());
        assert_eq!((names(&actions.flat), actions.secs[0].kind), (vec!["Sleep", "Take a screenshot"], None), "the actions stay chips");
        // a filter with nothing in it still has its chip, and shows nothing
        let none = arrange(search(machine(), "s"), Some(Kind::Setting), Vec::new());
        assert!(none.flat.is_empty() && none.secs.is_empty());
        assert_eq!(none.scopes(Some(Kind::Setting)), [None, Some(Kind::App), Some(Kind::File), Some(Kind::Setting), Some(Kind::Action)]);
    }

    #[test]
    fn a_section_shows_its_first_few_and_offers_the_rest() {
        let many: Vec<Cand<()>> = (0..30).map(|i| cand(Kind::App, &format!("Tool {i:02}"), "")).chain((0..5).map(|i| cand(Kind::File, &format!("tool-{i}.txt"), ""))).collect();
        let tail = || vec![Hit { kind: Kind::Action, name: "Search the web".to_string(), hits: Vec::new(), score: 0, what: () }];
        let found = arrange(search(many, "tool"), None, tail());
        assert_eq!(found.counts, [30, 5, 0, 0]);
        assert_eq!(found.flat[0].name, "Tool 00");
        assert_eq!(found.secs[0], Sec { kind: Some(Kind::App), n: 29, more: true, items: 1..9 }, "eight tiles, and Show all");
        assert_eq!(found.secs[1], Sec { kind: Some(Kind::File), n: 5, more: true, items: 9..12 }, "three cards");
        assert_eq!(found.secs[2], Sec { kind: None, n: 0, more: false, items: 12..13 }, "the query's own chip stands last");
        let many: Vec<Cand<()>> = (0..30).map(|i| cand(Kind::App, &format!("Tool {i:02}"), "")).collect();
        let all = arrange(search(many, "tool"), Some(Kind::App), tail());
        assert_eq!((all.flat.len(), all.secs[0].more, all.secs.len()), (FILTERED, false, 1), "filtered: two dozen, no chip of the query");
        // nothing found: the query's own chips are all there is
        let none = arrange(search(machine(), "zzqx"), None, tail());
        assert_eq!((none.total(), none.top, none.flat.len(), none.secs[0].kind), (0, false, 1, None));
    }

    #[test]
    fn tab_goes_round_the_filters_that_have_something() {
        let found = arrange(search(machine(), "s"), None, Vec::new());
        let mut scope = None;
        let mut seen = Vec::new();
        for _ in 0..5 {
            scope = found.next_scope(scope, false);
            seen.push(scope);
        }
        assert_eq!(seen, [Some(Kind::App), Some(Kind::File), Some(Kind::Action), None, Some(Kind::App)]);
        assert_eq!(found.next_scope(None, true), Some(Kind::Action), "Shift+Tab goes the other way");
        assert_eq!(found.next_scope(Some(Kind::App), true), None);
        // nothing found at all: Tab has nowhere to go
        let none = arrange(search(machine(), "zzqx"), None, Vec::new());
        assert_eq!(none.next_scope(None, false), None);
    }

    #[test]
    fn the_arrows_walk_the_sections_as_they_stand() {
        // filtered to the apps: a row of eight and a second row of two
        let cands: Vec<Cand<()>> = (0..10).map(|i| cand(Kind::App, &format!("Tool {i:02}"), "")).collect();
        let mut found = arrange(search(cands, "tool"), Some(Kind::App), Vec::new());
        assert_eq!(found.flat.len(), 10);
        // a grid of eight columns: right along the row, down to the row below, and the row's end goes on to the next item
        assert_eq!(step(&found.pos, 0, 1, 0), 1);
        assert_eq!(step(&found.pos, 0, 0, 1), 8);
        assert_eq!(step(&found.pos, 7, 1, 0), 8, "past the end of a row: the next item");
        assert_eq!(step(&found.pos, 8, -1, 0), 7);
        assert_eq!(step(&found.pos, 5, 0, 1), 9, "down from a column the short row has not: its nearest item");
        assert_eq!(step(&found.pos, 9, 0, 1), 9, "nothing below: it stays");
        assert_eq!(step(&found.pos, 0, -1, 0), 0);
        assert_eq!(step(&found.pos, 0, 0, -1), 0);
        // the whole list: top hit 0, apps 1..=8, cards 9..=11, chips 12..=13
        let cands: Vec<Cand<()>> = (0..9)
            .map(|i| cand(Kind::App, &format!("Tool {i:02}"), ""))
            .chain((0..3).map(|i| cand(Kind::Setting, &format!("Tool page {i}"), "")))
            .chain((0..2).map(|i| cand(Kind::Action, &format!("Tool action {i}"), "")))
            .collect();
        found = arrange(search(cands, "tool"), None, Vec::new());
        assert_eq!(found.secs.iter().map(|s| s.items.clone()).collect::<Vec<_>>(), [1..9, 9..12, 12..14]);
        assert_eq!(step(&found.pos, 0, 0, 1), 4, "down from the top hit: the app under its middle");
        assert_eq!(step(&found.pos, 4, 0, -1), 0, "and back up to it");
        assert_eq!(step(&found.pos, 1, 0, 1), 9, "from the first app down to the first card");
        assert_eq!(step(&found.pos, 8, 0, 1), 11, "from the last app down to the last card");
        assert_eq!(step(&found.pos, 9, 1, 0), 10);
        assert_eq!(step(&found.pos, 11, 1, 0), 12, "past the last card: the first chip");
        assert_eq!(step(&found.pos, 10, 0, 1), 12, "down from the middle card: a chip");
        assert_eq!(step(&found.pos, 13, 0, 1), 13);
        assert_eq!(step(&found.pos, 12, 0, -1), 9, "up from the first chip: the card over it");
        assert_eq!(step(&found.pos, 0, 1, 0), 1, "the top hit has the row to itself: right is the next item");
        assert_eq!(step(&[], 3, 1, 0), 0, "an empty list has nothing to walk");
    }
}
