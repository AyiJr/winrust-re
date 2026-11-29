//! topbar: virtual desktops of the bar's own, for when Explorer is not running (Windows keeps its desktops inside Explorer, so
//! without it there are none). This file is the model alone, without Windows, so that every rule can be tested: the desktops in
//! order (an id, a name, a wallpaper), the current one, and the desktop of every window the bar manages, in z-order.
//!
//! A window is known by its handle and by what tells a handle that Windows hands out again apart from the old window: its
//! process, the thread that made it and the moment that process started ([`WinId`]). Switching, moving a window and deleting a
//! desktop return a [`Plan`] (which windows to hide, which to show, which one gets the focus); `desks_win` carries it out with
//! Windows and tells the model what it saw. The desktops and their names are kept in `topbar-desktops.txt`; which window is on
//! which desktop lasts as long as the windows do, a session.

/// The windows of each desktop for its tile: per desktop, back to front, the window and its rectangle in fractions of the monitor
/// (left, top, width, height).
pub(crate) type Tiles = Vec<Vec<(isize, (f32, f32, f32, f32))>>;

/// As many desktops as Start's Ctrl+1..9 reach (the rows of tiles scroll sideways on a screen too narrow for them).
pub(crate) const MAX: usize = 9;

/// How long a window the bar hid may still be seen on the screen before it counts as shown again by its app, and how long one it
/// showed may still be missing before it counts as hidden by its app: hiding and showing are asynchronous (a busy window's thread
/// carries them out when it gets to it).
pub(crate) const HIDE_GRACE_MS: u64 = 5000;

/// How the bar took a window off the screen, as the record keeps it: hidden (`ShowWindow(SW_HIDE)`), or, for a Store app's frame,
/// which does not come back reliably from that, minimized ("parked"): restored when the user comes back, or left minimized when it
/// was minimized already.
pub(crate) const HIDDEN: u8 = 0;
pub(crate) const PARKED: u8 = 1;
pub(crate) const PARKED_MIN: u8 = 2;

/// Who a window is: its handle, and what tells a handle given out again to a new window apart from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct WinId {
    pub hwnd: isize,
    pub pid: u32,
    /// The thread that made the window (and runs its messages).
    pub tid: u32,
    /// When its process started (a FILETIME), 0 where Windows would not say: a process id is used again once its process ends.
    pub born: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Desk {
    pub id: u32,
    /// The name the user gave it, "" for the default one ("Desktop 2").
    pub name: String,
    /// Its own wallpaper file, "" for the system's.
    pub wallpaper: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Win {
    pub id: WinId,
    /// The id of its desktop.
    pub desk: u32,
    /// Where it was last seen on the screen, device pixels (left, top, right, bottom): its miniature while it is hidden.
    pub frame: (i32, i32, i32, i32),
    /// It was minimized when last seen.
    pub iconic: bool,
    /// The bar hid it, and when (ms): it is the bar's to show again.
    pub hidden: Option<u64>,
    /// The windows it owned that were on the screen when the bar hid it (dialogs, palettes): they come back with it.
    pub owned: Vec<WinId>,
    /// Its own app hid it (a window gone to the tray): the bar neither hides nor shows it, and no desktop's picture has it.
    pub away: bool,
    /// When the bar last showed it again (ms).
    pub back: Option<u64>,
    /// While it is off the screen: the bar minimized it instead of hiding it (a Store app's frame). It is still in Windows' lists
    /// then, so the bar's buttons, Alt+Tab and Task view leave it out themselves.
    pub parked: bool,
}

/// What Windows shows of a window now, for [`Model::seen`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Seen {
    pub id: WinId,
    pub frame: (i32, i32, i32, i32),
    pub iconic: bool,
}

/// What a change asks of the windows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// To hide, front to back.
    pub hide: Vec<WinId>,
    /// To show again, back to front (each lands over the one shown before it).
    pub show: Vec<WinId>,
    /// To give the focus to afterwards; None: nothing of the desktop's (the desktop itself takes it).
    pub focus: Option<WinId>,
}

impl Plan {
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.hide.is_empty() && self.show.is_empty() && self.focus.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Model {
    pub desks: Vec<Desk>,
    pub cur: usize,
    /// The managed windows, back to front as last seen (the order the miniatures are drawn in).
    pub wins: Vec<Win>,
    /// The window that had the focus last on each desktop (desktop id, window).
    focus: Vec<(u32, WinId)>,
    next: u32,
}

impl Default for Model {
    fn default() -> Self {
        Self { desks: vec![Desk { id: 1, name: String::new(), wallpaper: String::new() }], cur: 0, wins: Vec::new(), focus: Vec::new(), next: 2 }
    }
}

/// How a window the bar took off the screen is off it: parked (minimized by the bar, or minimized already) or hidden.
fn how(w: &Win) -> u8 {
    match (w.parked, w.iconic) {
        (false, _) => HIDDEN,
        (true, false) => PARKED,
        (true, true) => PARKED_MIN,
    }
}

/// A name as it can be kept on one line of the file: no tabs or line breaks, no blanks at the ends.
fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

impl Model {
    /// The desktops as `save` wrote them; a missing or broken file is one desktop.
    pub(crate) fn load(text: &str) -> Self {
        let mut m = Self { desks: Vec::new(), ..Self::default() };
        let mut cur = None;
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f.as_slice() {
                ["desk", id, rest @ ..] => {
                    let Ok(id) = id.trim().parse::<u32>() else { continue };
                    if id == 0 || m.desks.iter().any(|d| d.id == id) || m.desks.len() >= MAX {
                        continue;
                    }
                    let name = rest.first().map_or(String::new(), |s| clean(s));
                    let wallpaper = rest.get(1).map_or(String::new(), |s| clean(s));
                    m.desks.push(Desk { id, name, wallpaper });
                }
                ["current", id] => cur = id.trim().parse::<u32>().ok(),
                _ => {}
            }
        }
        if m.desks.is_empty() {
            return Self::default();
        }
        m.cur = cur.and_then(|c| m.desks.iter().position(|d| d.id == c)).unwrap_or(0);
        m.next = m.desks.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        m
    }

    pub(crate) fn save(&self) -> String {
        let mut s = String::from("# WinRust's own desktops (used while Explorer is not running): id, name, wallpaper; empty = the default\r\n");
        s.push_str(&format!("current\t{}\r\n", self.desks[self.cur].id));
        for d in &self.desks {
            s.push_str(&format!("desk\t{}\t{}\t{}\r\n", d.id, clean(&d.name), clean(&d.wallpaper)));
        }
        s
    }

    pub(crate) fn cur_id(&self) -> u32 {
        self.desks[self.cur].id
    }

    fn index_of(&self, id: u32) -> Option<usize> {
        self.desks.iter().position(|d| d.id == id)
    }

    fn win(&self, h: isize) -> Option<&Win> {
        self.wins.iter().find(|w| w.id.hwnd == h)
    }

    /// The desktop window `h` is on.
    pub(crate) fn desk_of(&self, h: isize) -> Option<usize> {
        self.win(h).and_then(|w| self.index_of(w.desk))
    }

    /// The windows of desktop `i` that belong on it: the ones on the screen for the current desktop, the ones the bar hid for the
    /// others (a window its own app hid, in the tray, is on no desktop's picture). Back to front.
    pub(crate) fn on(&self, i: usize) -> Vec<&Win> {
        let Some(d) = self.desks.get(i) else { return Vec::new() };
        let current = i == self.cur;
        self.wins.iter().filter(|w| w.desk == d.id && !w.away && (w.hidden.is_some() != current)).collect()
    }

    /// The windows of each desktop as rectangles in fractions of the monitor at `origin` of size `screen`, back to front, for the
    /// tiles of Task view and Start: where each window is now, or was when the bar hid it. Minimized and tiny windows have no
    /// rectangle, nor windows whose middle is on another monitor.
    pub(crate) fn tiles(&self, origin: (i32, i32), screen: (i32, i32)) -> Tiles {
        let (sw, sh) = (screen.0.max(1) as f32, screen.1.max(1) as f32);
        (0..self.desks.len())
            .map(|i| {
                self.on(i)
                    .iter()
                    .filter(|w| !w.iconic && w.frame.2 - w.frame.0 >= 40 && w.frame.3 - w.frame.1 >= 40)
                    .filter_map(|w| {
                        let (l, t, r, b) = w.frame;
                        crate::vdesk::on_screen((l - origin.0, t - origin.1, r - origin.0, b - origin.1), sw, sh).map(|f| (w.id.hwnd, f))
                    })
                    .collect()
            })
            .collect()
    }

    /// The windows the bar has hidden now as the record keeps them: each with its desktop and no owner, followed by the windows
    /// it owns (its desktop, and it as their owner).
    pub(crate) fn record(&self) -> Vec<(WinId, u32, isize, u8)> {
        self.wins
            .iter()
            .filter(|w| w.hidden.is_some())
            .flat_map(|w| std::iter::once((w.id, w.desk, 0, how(w))).chain(w.owned.iter().map(move |o| (*o, w.desk, w.id.hwnd, HIDDEN))))
            .collect()
    }

    /// How window `id` is off the screen now, as the record says it (`HIDDEN` for one the bar did not park).
    pub(crate) fn record_of(&self, id: WinId) -> u8 {
        self.wins.iter().find(|w| w.id == id).map_or(HIDDEN, how)
    }

    /// The bar minimized window `id` to take it off the screen (a Store app's frame).
    pub(crate) fn park(&mut self, id: WinId) {
        if let Some(w) = self.wins.iter_mut().find(|w| w.id == id) {
            w.parked = true;
        }
    }

    /// Window `id` comes back: whether the bar had parked it, and if so whether it was minimized before (then it stays so).
    pub(crate) fn unpark(&mut self, id: WinId) -> Option<bool> {
        let w = self.wins.iter_mut().find(|w| w.id == id && w.parked)?;
        w.parked = false;
        Some(w.iconic)
    }

    /// Window `h` belongs to a desktop the user is not on, and is still in Windows' lists (parked): the bar's buttons, Alt+Tab and
    /// Task view leave it out.
    pub(crate) fn elsewhere(&self, h: isize) -> bool {
        self.wins.iter().any(|w| w.id.hwnd == h && w.hidden.is_some() && w.parked)
    }

    /// The window each desktop other than the current one had in use (desktop id, window): what a restarted bar gives the focus
    /// to when the user goes there.
    pub(crate) fn focus_away(&self) -> Vec<(u32, isize)> {
        let cur = self.cur_id();
        self.focus.iter().filter(|f| f.0 != cur).map(|f| (f.0, f.1.hwnd)).collect()
    }

    /// A window a bar before this one hid on desktop `desk` is taken back, still hidden, with the windows it owned. `now` (ms): it
    /// counts as hidden long ago, so it is the current desktop's as soon as its app shows it.
    pub(crate) fn adopt(&mut self, id: WinId, desk: u32, frame: (i32, i32, i32, i32), how: u8, owned: Vec<WinId>, now: u64) {
        if self.wins.iter().any(|w| w.id.hwnd == id.hwnd) || self.index_of(desk).is_none() {
            return;
        }
        let hidden = Some(now.saturating_sub(HIDE_GRACE_MS));
        self.wins.insert(0, Win { id, desk, frame, iconic: how == PARKED_MIN, hidden, owned, away: false, back: None, parked: how != HIDDEN });
    }

    /// Desktop `desk` had window `id` in use (a restarted bar reads it from the record).
    pub(crate) fn remember_focus(&mut self, desk: u32, id: WinId) {
        self.focus.retain(|f| f.0 != desk);
        self.focus.push((desk, id));
    }

    /// Every window the bar has hidden now, with the ones that went with it.
    #[cfg(test)]
    pub(crate) fn hidden(&self) -> Vec<WinId> {
        self.wins.iter().filter(|w| w.hidden.is_some()).flat_map(|w| std::iter::once(w.id).chain(w.owned.iter().copied())).collect()
    }

    /// A new desktop at the end; None when there are [`MAX`] already.
    pub(crate) fn create(&mut self) -> Option<usize> {
        if self.desks.len() >= MAX {
            return None;
        }
        self.desks.push(Desk { id: self.next, name: String::new(), wallpaper: String::new() });
        self.next += 1;
        Some(self.desks.len() - 1)
    }

    pub(crate) fn rename(&mut self, i: usize, name: &str) -> bool {
        let Some(d) = self.desks.get_mut(i) else { return false };
        d.name = clean(name);
        true
    }

    /// Gives desktop `id` its own picture (a file; "" for the main background).
    pub(crate) fn set_wallpaper(&mut self, id: u32, path: &str) -> bool {
        let Some(d) = self.desks.iter_mut().find(|d| d.id == id) else { return false };
        d.wallpaper = clean(path);
        true
    }

    /// Moves desktop `from` to the place of `to`; the others shift by one and the current one stays current.
    pub(crate) fn reorder(&mut self, from: usize, to: usize) -> bool {
        let n = self.desks.len();
        if from >= n || to >= n || from == to {
            return false;
        }
        let cur = self.cur_id();
        let d = self.desks.remove(from);
        self.desks.insert(to, d);
        self.cur = self.index_of(cur).unwrap_or(0);
        true
    }

    /// The windows of desktop `id` the bar hid, back to front, for showing them again.
    fn hidden_on(&self, id: u32) -> Vec<WinId> {
        self.wins.iter().filter(|w| w.desk == id && w.hidden.is_some()).map(|w| w.id).collect()
    }

    /// The window desktop `id` should give the focus to: the one that had it last, else the frontmost that is not minimized.
    fn focus_of(&self, id: u32) -> Option<WinId> {
        let last = self.focus.iter().find(|f| f.0 == id).map(|f| f.1).filter(|f| self.wins.iter().any(|w| w.id == *f && w.desk == id && !w.away));
        last.or_else(|| self.wins.iter().rev().find(|w| w.desk == id && !w.iconic && !w.away).map(|w| w.id))
    }

    /// Goes to desktop `to`: the current one's windows are hidden (front to back), the ones the bar hid on `to` come back, and
    /// the window that had the focus there gets it again. `now` (ms) is when the hide is asked for. None when there is nothing
    /// to do.
    pub(crate) fn switch(&mut self, to: usize, now: u64) -> Option<Plan> {
        if to >= self.desks.len() || to == self.cur {
            return None;
        }
        let (from_id, to_id) = (self.cur_id(), self.desks[to].id);
        let hide: Vec<WinId> = self.wins.iter().rev().filter(|w| w.desk == from_id && w.hidden.is_none() && !w.away).map(|w| w.id).collect();
        let show = self.hidden_on(to_id);
        for w in self.wins.iter_mut() {
            if w.desk == from_id && w.hidden.is_none() && !w.away {
                w.hidden = Some(now);
            } else if w.desk == to_id && w.hidden.is_some() {
                w.hidden = None;
                w.back = Some(now);
            }
        }
        self.cur = to;
        let focus = self.focus_of(to_id);
        Some(Plan { hide, show, focus })
    }

    /// Windows could not be hidden (a window of higher integrity than the bar, a hung one): they stay on the screen, so they are
    /// on the current desktop now.
    pub(crate) fn not_hidden(&mut self, ids: &[WinId]) {
        let cur = self.cur_id();
        for w in self.wins.iter_mut().filter(|w| ids.contains(&w.id)) {
            w.desk = cur;
            w.hidden = None;
            w.parked = false;
            w.owned.clear();
        }
    }

    /// The bar hid window `id` together with these windows it owns: they come back with it.
    pub(crate) fn hid_owned(&mut self, id: WinId, owned: Vec<WinId>) {
        if let Some(w) = self.wins.iter_mut().find(|w| w.id == id) {
            w.owned = owned;
        }
    }

    /// The windows that went with `id` when the bar hid it.
    pub(crate) fn owned_of(&self, id: WinId) -> Vec<WinId> {
        self.wins.iter().find(|w| w.id == id).map(|w| w.owned.clone()).unwrap_or_default()
    }

    /// The windows that go with `id` when it is shown again (taken: they are shown now).
    pub(crate) fn take_owned(&mut self, id: WinId) -> Vec<WinId> {
        self.wins.iter_mut().find(|w| w.id == id).map(|w| std::mem::take(&mut w.owned)).unwrap_or_default()
    }

    /// Puts window `h` on desktop `to`: hidden when it leaves the current desktop, shown when it comes to it. None when the window
    /// is not managed or is there already.
    pub(crate) fn move_to(&mut self, h: isize, to: usize, now: u64) -> Option<Plan> {
        let to_id = self.desks.get(to)?.id;
        let cur = self.cur_id();
        let w = self.wins.iter_mut().find(|w| w.id.hwnd == h)?;
        if w.desk == to_id {
            return None;
        }
        let mut plan = Plan::default();
        if w.away {
            // its app hid it: it only changes desktop, and shows up wherever the user is when its app shows it again
        } else if w.desk == cur && w.hidden.is_none() {
            plan.hide.push(w.id);
            w.hidden = Some(now);
        } else if to_id == cur && w.hidden.is_some() {
            plan.show.push(w.id);
            plan.focus = Some(w.id);
            w.hidden = None;
            w.back = Some(now);
        }
        w.desk = to_id;
        if plan.hide.len() == 1 {
            // the window that had the focus here has gone: the next one in front gets it
            let id = plan.hide[0];
            self.focus.retain(|f| f.1 != id);
            plan.focus = self.focus_of(cur);
        }
        Some(plan)
    }

    /// Window `h` of the current desktop goes to desktop `to` without leaving the screen: the user goes there with it next. Its id,
    /// None when it is not a window of the current desktop on the screen.
    pub(crate) fn carry_along(&mut self, h: isize, to: usize) -> Option<WinId> {
        let (cur, to_id) = (self.cur_id(), self.desks.get(to)?.id);
        let w = self.wins.iter_mut().find(|w| w.id.hwnd == h && w.desk == cur && w.hidden.is_none() && !w.away)?;
        w.desk = to_id;
        Some(w.id)
    }

    /// Deletes desktop `i`; its windows go to the desktop before it (the next one for the first). When it was the current one,
    /// the neighbour becomes current: its windows come back, and the deleted desktop's, which are on the screen, stay there.
    /// None for the last desktop.
    pub(crate) fn delete(&mut self, i: usize, now: u64) -> Option<Plan> {
        if self.desks.len() < 2 || i >= self.desks.len() {
            return None;
        }
        let gone = self.desks[i].id;
        let near = if i > 0 { i - 1 } else { 1 };
        let near_id = self.desks[near].id;
        let cur_id = self.cur_id();
        let mut plan = Plan::default();
        if gone == cur_id {
            plan.show = self.hidden_on(near_id);
            plan.focus = self.focus_of(gone).or_else(|| self.focus_of(near_id));
            for w in self.wins.iter_mut().filter(|w| w.desk == near_id && w.hidden.is_some()) {
                w.hidden = None;
                w.back = Some(now);
            }
        } else if near_id == cur_id {
            // the deleted desktop's windows join the one on the screen
            plan.show = self.hidden_on(gone);
            for w in self.wins.iter_mut().filter(|w| w.desk == gone && w.hidden.is_some()) {
                w.hidden = None;
                w.back = Some(now);
            }
        }
        for w in self.wins.iter_mut().filter(|w| w.desk == gone) {
            w.desk = near_id;
        }
        self.focus.retain(|f| f.0 != gone);
        self.desks.remove(i);
        let keep = if gone == cur_id { near_id } else { cur_id };
        self.cur = self.index_of(keep).unwrap_or(0);
        Some(plan)
    }

    /// What is on the screen now: the managed windows Windows shows, back to front. A window never seen before is on the current
    /// desktop; one the bar hid that is on the screen again (its app showed it, past the grace of the hide) has come to the current
    /// desktop; a window of the current desktop that is not on the screen any more, and not by the bar's doing, is away (its app
    /// hid it); a window that is no longer `alive` is forgotten. The windows seen take the order they are seen in; the others keep
    /// theirs, behind them.
    pub(crate) fn seen(&mut self, now: u64, shown: &[Seen], alive: impl Fn(&WinId) -> bool) {
        let cur = self.cur_id();
        self.wins.retain(|w| alive(&w.id));
        let mut front: Vec<Win> = Vec::with_capacity(shown.len());
        for s in shown {
            match self.wins.iter().position(|w| w.id == s.id) {
                Some(k) => {
                    let w = &self.wins[k];
                    if w.hidden.is_some_and(|t| now.saturating_sub(t) < HIDE_GRACE_MS) {
                        continue; // still on its way out
                    }
                    let mut w = self.wins.remove(k);
                    if w.hidden.take().is_some() || w.desk != cur {
                        w.desk = cur;
                        w.owned.clear();
                        w.parked = false;
                    }
                    w.frame = s.frame;
                    w.iconic = s.iconic;
                    w.away = false;
                    front.push(w);
                }
                None => front.push(Win { id: s.id, desk: cur, frame: s.frame, iconic: s.iconic, hidden: None, owned: Vec::new(), away: false, back: None, parked: false }),
            }
        }
        // a window of this desktop that is not on the screen and was not hidden by the bar was hidden by its app (one the bar has
        // just shown may not be on the screen yet)
        for w in self.wins.iter_mut().filter(|w| w.desk == cur && w.hidden.is_none() && w.back.is_none_or(|t| now.saturating_sub(t) >= HIDE_GRACE_MS)) {
            w.away = true;
        }
        self.wins.extend(front);
        let ids: Vec<u32> = self.desks.iter().map(|d| d.id).collect();
        self.focus.retain(|f| ids.contains(&f.0));
    }

    /// Window `h` has the focus: the current desktop remembers it, if it is one of its windows.
    pub(crate) fn focused(&mut self, h: isize) {
        let cur = self.cur_id();
        let Some(w) = self.wins.iter().find(|w| w.id.hwnd == h && w.desk == cur && w.hidden.is_none()) else { return };
        let id = w.id;
        self.focus.retain(|f| f.0 != cur);
        self.focus.push((cur, id));
    }

    /// Everything the bar hid is on the screen again (the bar ends, or Explorer has come back): every window is on the current
    /// desktop.
    pub(crate) fn all_shown(&mut self) {
        let cur = self.cur_id();
        for w in &mut self.wins {
            w.desk = cur;
            w.hidden = None;
            w.parked = false;
            w.owned.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(h: isize) -> WinId {
        WinId { hwnd: h, pid: 100 + h as u32, tid: 200 + h as u32, born: 7 }
    }

    fn seen(hs: &[isize]) -> Vec<Seen> {
        hs.iter().map(|&h| Seen { id: id(h), frame: (0, 0, 100, 100), iconic: false }).collect()
    }

    /// Three desktops; windows 1 and 2 on the first (2 in front), 3 on the second, after a switch there and back.
    fn three() -> Model {
        let mut m = Model::default();
        m.create();
        m.create();
        m.seen(0, &seen(&[1, 2]), |_| true);
        m.switch(1, 0).unwrap();
        m.seen(10_000, &seen(&[3]), |_| true);
        m.switch(0, 10_000).unwrap();
        m.seen(20_000, &seen(&[1, 2]), |_| true);
        m
    }

    #[test]
    fn a_new_window_is_on_the_current_desktop() {
        let mut m = Model::default();
        m.create();
        m.switch(1, 0);
        m.seen(10_000, &seen(&[5]), |_| true);
        assert_eq!(m.desk_of(5), Some(1));
        assert_eq!(m.on(1).len(), 1);
        assert!(m.on(0).is_empty());
    }

    #[test]
    fn switching_hides_the_desktop_left_front_to_back_and_shows_the_one_reached_back_to_front() {
        let mut m = three();
        let p = m.switch(1, 30_000).unwrap();
        assert_eq!(p.hide, vec![id(2), id(1)], "front first");
        assert_eq!(p.show, vec![id(3)]);
        assert_eq!(p.focus, Some(id(3)));
        assert_eq!(m.cur, 1);
        assert_eq!(m.hidden(), vec![id(1), id(2)]);
        assert!(m.switch(1, 30_000).is_none(), "already there");
        assert!(m.switch(9, 30_000).is_none(), "no such desktop");
        // and back: the windows return in their order, the one in front last
        let p = m.switch(0, 40_000).unwrap();
        assert_eq!(p.show, vec![id(1), id(2)]);
        assert_eq!(p.hide, vec![id(3)]);
    }

    #[test]
    fn the_window_that_had_the_focus_gets_it_back() {
        let mut m = three();
        m.focused(1); // 1 is behind 2 but was the last one used
        m.switch(1, 30_000);
        let p = m.switch(0, 40_000).unwrap();
        assert_eq!(p.focus, Some(id(1)));
        // an empty desktop has nothing to give the focus to
        let p = m.switch(2, 50_000).unwrap();
        assert_eq!(p.focus, None);
        // a minimized window does not get the focus by default
        let mut m = Model::default();
        m.seen(0, &[Seen { id: id(1), frame: (0, 0, 9, 9), iconic: true }], |_| true);
        m.create();
        m.switch(1, 0);
        assert_eq!(m.switch(0, 0).unwrap().focus, None);
    }

    #[test]
    fn a_hidden_window_its_app_shows_again_comes_to_the_current_desktop_after_the_grace() {
        let mut m = three();
        m.switch(1, 30_000); // 1 and 2 hidden at 30 s
        // 2 is still on the screen a moment later: its hide is on its way
        m.seen(30_100, &seen(&[2, 3]), |_| true);
        assert_eq!(m.desk_of(2), Some(0));
        assert!(m.hidden().contains(&id(2)));
        // well after: its app showed it, it is here now
        m.seen(30_000 + HIDE_GRACE_MS, &seen(&[3, 2]), |_| true);
        assert_eq!(m.desk_of(2), Some(1));
        assert!(!m.hidden().contains(&id(2)));
        assert_eq!(m.on(1).iter().map(|w| w.id.hwnd).collect::<Vec<_>>(), vec![3, 2]);
    }

    #[test]
    fn a_window_its_app_hid_is_neither_hidden_nor_shown_by_the_bar() {
        let mut m = three();
        m.focused(2);
        m.seen(25_000, &seen(&[1]), |_| true); // 2 went to the tray
        assert_eq!(m.on(0).len(), 1, "no picture of it");
        let p = m.switch(1, 30_000).unwrap();
        assert_eq!(p.hide, vec![id(1)], "already hidden by its app");
        let p = m.switch(0, 40_000).unwrap();
        assert_eq!(p.show, vec![id(1)], "and not shown by the bar on the way back");
        assert_eq!(p.focus, Some(id(1)), "nor given the focus");
        assert!(m.move_to(2, 2, 40_000).unwrap().is_empty());
        // its app shows it while the user is on desktop 3: it is there
        m.switch(2, 50_000);
        m.seen(60_000, &seen(&[2]), |_| true);
        assert_eq!(m.desk_of(2), Some(2));
        assert_eq!(m.on(2).len(), 1);
    }

    #[test]
    fn a_window_the_bar_has_just_shown_is_not_taken_for_one_its_app_hid() {
        let mut m = three();
        m.switch(1, 30_000);
        m.switch(0, 40_000); // 1 and 2 are on their way back
        m.seen(40_030, &seen(&[]), |_| true);
        assert_eq!(m.on(0).len(), 2, "not on the screen yet, but not away");
        m.seen(40_000 + HIDE_GRACE_MS, &seen(&[1]), |_| true);
        assert_eq!(m.on(0).len(), 1, "2 never came: its app hid it");
    }

    #[test]
    fn closed_windows_are_forgotten_and_a_handle_given_out_again_is_a_new_window() {
        let mut m = three();
        m.switch(1, 30_000);
        m.seen(40_000, &seen(&[3]), |w| w.hwnd != 1);
        assert_eq!(m.desk_of(1), None);
        assert_eq!(m.hidden(), vec![id(2)]);
        // handle 2 now belongs to another process: the old window is gone (not alive), the new one is on the current desktop
        let other = WinId { hwnd: 2, pid: 999, tid: 998, born: 8 };
        m.seen(50_000, &[Seen { id: other, frame: (0, 0, 9, 9), iconic: false }], |w| w.hwnd != 2 || w.pid == 999);
        assert_eq!(m.desk_of(2), Some(1));
        assert!(m.hidden().is_empty(), "nothing of the old window is left to show");
    }

    #[test]
    fn moving_a_window_hides_or_shows_it() {
        let mut m = three();
        m.focused(2);
        let p = m.move_to(2, 2, 30_000).unwrap();
        assert_eq!(p.hide, vec![id(2)]);
        assert_eq!(p.focus, Some(id(1)), "the next window here takes the focus");
        assert_eq!(m.desk_of(2), Some(2));
        assert!(m.move_to(2, 2, 30_000).is_none(), "already there");
        // from another desktop to this one: it comes back with the focus
        let p = m.move_to(3, 0, 30_000).unwrap();
        assert_eq!((p.show, p.focus), (vec![id(3)], Some(id(3))));
        // between two other desktops: nothing on the screen changes
        let p = m.move_to(2, 1, 30_000).unwrap();
        assert!(p.is_empty());
        assert_eq!(m.desk_of(2), Some(1));
        assert!(m.move_to(77, 1, 0).is_none(), "not a managed window");
    }

    #[test]
    fn the_window_in_front_can_come_along_to_the_next_desktop() {
        let mut m = three();
        assert_eq!(m.carry_along(2, 1), Some(id(2)));
        let p = m.switch(1, 30_000).unwrap();
        assert_eq!(p.hide, vec![id(1)], "it stays on the screen");
        assert_eq!(m.desk_of(2), Some(1));
        assert_eq!(m.on(1).len(), 2);
        assert_eq!(m.carry_along(1, 2), None, "a window of another desktop, hidden, does not come along");
        assert_eq!(m.carry_along(77, 0), None);
    }

    #[test]
    fn deleting_a_desktop_gives_its_windows_to_the_neighbour() {
        // the current one: the one before it becomes current, its windows come back, the deleted one's stay
        let mut m = three();
        m.switch(1, 30_000);
        let p = m.delete(1, 30_000).unwrap();
        assert_eq!(p.show, vec![id(1), id(2)]);
        assert_eq!(p.focus, Some(id(3)), "the window in use stays in use");
        assert_eq!((m.desks.len(), m.cur), (2, 0));
        assert_eq!(m.desk_of(3), Some(0));
        assert!(m.hidden().is_empty());
        // another one next to the current one: its windows come here
        let mut m = three();
        let p = m.delete(1, 30_000).unwrap();
        assert_eq!(p.show, vec![id(3)]);
        assert_eq!(m.cur, 0);
        // the first: its windows go to the next one, which is hidden, and stay hidden
        let mut m = three();
        m.switch(2, 30_000);
        let p = m.delete(0, 30_000).unwrap();
        assert!(p.show.is_empty());
        assert_eq!(m.desk_of(1), Some(0));
        assert_eq!(m.cur, 1, "the current desktop is still the same one");
        assert_eq!(m.on(0).len(), 3);
        // the last one cannot go
        let mut m = Model::default();
        assert!(m.delete(0, 0).is_none());
    }

    #[test]
    fn desktops_are_created_up_to_the_limit_renamed_and_reordered() {
        let mut m = Model::default();
        for _ in 1..MAX {
            assert!(m.create().is_some());
        }
        assert!(m.create().is_none());
        assert!(m.rename(2, "  Work\tstuff\n"));
        assert_eq!(m.desks[2].name, "Work stuff");
        m.switch(2, 0);
        assert!(m.reorder(2, 0));
        assert_eq!((m.desks[0].name.as_str(), m.cur), ("Work stuff", 0), "the current one moved with its place");
        assert!(!m.reorder(0, 0) && !m.reorder(0, 99));
    }

    #[test]
    fn the_desktops_and_their_names_survive_a_restart_and_the_windows_do_not() {
        let mut m = three();
        m.rename(1, "Mail");
        m.desks[2].wallpaper = r"C:\w\a.jpg".into();
        m.switch(1, 30_000);
        let back = Model::load(&m.save());
        assert_eq!(back.desks, m.desks);
        assert_eq!(back.cur, 1);
        assert!(back.wins.is_empty());
        // a new desktop gets an id never used in the file
        let mut back = back;
        let i = back.create().unwrap();
        assert!(back.desks[i].id > 3);
    }

    #[test]
    fn a_desktops_picture_is_kept_with_it_and_can_go_back_to_the_main_background() {
        let mut m = three();
        assert!(m.set_wallpaper(2, r"C:\Pics\sea.jpg"));
        assert!(!m.set_wallpaper(99, r"C:\x.jpg"), "no such desktop");
        let back = Model::load(&m.save());
        assert_eq!(back.desks[1].wallpaper, r"C:\Pics\sea.jpg");
        assert_eq!((back.desks[0].wallpaper.as_str(), back.desks[2].wallpaper.as_str()), ("", ""));
        m.set_wallpaper(2, "");
        assert_eq!(Model::load(&m.save()).desks[1].wallpaper, "");
    }

    #[test]
    fn a_broken_file_is_one_desktop() {
        assert_eq!(Model::load(""), Model::default());
        assert_eq!(Model::load("desk\tx\nnonsense\ncurrent\t5"), Model::default());
        let m = Model::load("current\t9\ndesk\t4\tA\ndesk\t4\tB\ndesk\t6");
        assert_eq!(m.desks.iter().map(|d| d.id).collect::<Vec<_>>(), vec![4, 6], "a repeated id is dropped");
        assert_eq!(m.cur, 0, "an unknown current desktop is the first");
    }

    #[test]
    fn a_window_that_cannot_be_hidden_stays_with_the_user() {
        let mut m = three();
        let p = m.switch(1, 30_000).unwrap();
        m.hid_owned(id(1), vec![id(11)]);
        m.not_hidden(&p.hide[..1]); // window 2 refused
        assert_eq!(m.desk_of(2), Some(1));
        assert_eq!(m.hidden(), vec![id(1), id(11)], "the owned window that went with 1 is to be shown with it");
        assert_eq!(m.take_owned(id(1)), vec![id(11)]);
        assert!(m.take_owned(id(1)).is_empty());
    }

    #[test]
    fn the_tiles_draw_each_desktop_where_its_windows_were() {
        let mut m = three();
        m.wins.iter_mut().for_each(|w| w.frame = (100, 50, 600, 300));
        m.wins[0].frame = (-750, 0, -250, 250); // window 3, on the second desktop, is on the monitor to the left
        let t = m.tiles((0, 0), (1000, 500));
        assert_eq!(t[0], vec![(1, (0.1, 0.1, 0.5, 0.5)), (2, (0.1, 0.1, 0.5, 0.5))]);
        assert!(t[1].is_empty() && t[2].is_empty());
        // seen from the left monitor, it is there
        assert_eq!(m.tiles((-1000, 0), (1000, 500))[1], vec![(3, (0.25, 0.0, 0.5, 0.5))]);
    }

    #[test]
    fn a_restarted_bar_takes_the_windows_back_where_they_were() {
        let mut m = three();
        m.switch(1, 30_000);
        m.hid_owned(id(1), vec![id(11)]);
        m.focused(3);
        m.switch(2, 40_000); // 3 hidden on desktop 2, its focus remembered
        let (record, focus, desks) = (m.record(), m.focus_away(), m.save());
        assert_eq!(record, vec![(id(3), 2, 0, HIDDEN), (id(1), 1, 0, HIDDEN), (id(11), 1, 1, HIDDEN), (id(2), 1, 0, HIDDEN)]);
        assert_eq!(focus, vec![(2, 3)]);
        // the bar starts again: the desktops from their file, the windows from the record
        let mut back = Model::load(&desks);
        for (w, d, owner, how) in record.iter().copied().filter(|r| r.2 == 0) {
            let owned = record.iter().filter(|r| r.2 == w.hwnd).map(|r| r.0).collect();
            back.adopt(w, d, (0, 0, 9, 9), how, owned, 50_000);
            assert_eq!(owner, 0);
        }
        back.remember_focus(2, id(3));
        assert_eq!(back.cur, 2);
        assert_eq!(back.hidden(), vec![id(2), id(1), id(11), id(3)]);
        let p = back.switch(0, 60_000).unwrap();
        assert_eq!(p.show, vec![id(2), id(1)]);
        assert_eq!(back.take_owned(id(1)), vec![id(11)], "the dialog comes back with its owner");
        assert_eq!(back.switch(1, 70_000).unwrap().focus, Some(id(3)));
        // a window already known, or on a desktop that is gone, is not taken twice or nowhere
        back.adopt(id(3), 2, (0, 0, 9, 9), HIDDEN, vec![], 80_000);
        back.adopt(id(7), 99, (0, 0, 9, 9), HIDDEN, vec![], 80_000);
        assert_eq!(back.wins.len(), 3);
    }

    #[test]
    fn a_store_apps_frame_is_parked_by_minimizing_and_comes_back_as_it_was() {
        let mut m = three();
        m.wins.iter_mut().filter(|w| w.id.hwnd == 1).for_each(|w| w.iconic = true); // the user had minimized 1
        m.switch(1, 30_000);
        m.park(id(1));
        m.park(id(2));
        assert!(m.elsewhere(1) && m.elsewhere(2), "still in Windows' lists, but on another desktop");
        assert!(!m.elsewhere(3));
        assert_eq!(m.record().iter().map(|r| (r.0.hwnd, r.3)).collect::<Vec<_>>(), vec![(1, PARKED_MIN), (2, PARKED)]);
        // back: 2 is restored, 1 stays minimized
        m.switch(0, 40_000);
        assert_eq!((m.unpark(id(2)), m.unpark(id(1)), m.unpark(id(3))), (Some(false), Some(true), None));
        assert!(!m.elsewhere(1));
        // a parked frame its app restores is on the current desktop, no longer parked
        m.switch(2, 50_000);
        m.park(id(2));
        m.seen(50_000 + HIDE_GRACE_MS, &seen(&[2]), |_| true);
        assert_eq!(m.desk_of(2), Some(2));
        assert!(!m.elsewhere(2));
        // a restarted bar takes a parked frame back parked
        let mut back = Model::load(&m.save());
        back.adopt(id(1), 1, (0, 0, 9, 9), PARKED_MIN, vec![], 60_000);
        assert!(back.elsewhere(1));
        assert_eq!(back.record()[0].3, PARKED_MIN);
    }

    #[test]
    fn when_everything_is_shown_every_window_is_on_the_current_desktop() {
        let mut m = three();
        m.switch(2, 30_000);
        m.all_shown();
        assert!(m.hidden().is_empty());
        assert_eq!(m.on(2).len(), 3);
    }
}
