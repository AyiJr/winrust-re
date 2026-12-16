//! topbar: what an app button carries besides its icon (after upstream v0.8.4, #541): the overlay an app sets through
//! ITaskbarList3 (a mail count, a status), Discord's unread count read from its window title (under Explorer its own overlay
//! goes to Explorer's hidden taskbar), and the running-app mark's own colour, chosen per app in its jump list.
use super::*;

/// ITaskbarList3::SetOverlayIcon reaches the task band (our Shell_TrayWnd, named in TaskbandHWND) as this message: wParam the
/// window, lParam the icon (null clears it).
pub(crate) const SET_OVERLAY: u32 = WM_USER + 79;

thread_local! {
    static OVERLAYS: RefCell<Vec<(HWND, HICON)>> = const { RefCell::new(Vec::new()) }; // our copies of the apps' overlays
    static DISCORD: RefCell<Vec<(HWND, u32)>> = const { RefCell::new(Vec::new()) }; // Discord windows with unread messages
    static KEYS: RefCell<Vec<(HWND, String)>> = const { RefCell::new(Vec::new()) }; // the app (`appid` group) of each window
    static COLORS: RefCell<Option<HashMap<String, u32>>> = const { RefCell::new(None) }; // app -> its mark's colour
}

/// An app set or cleared the overlay of window `w`. A copy is kept: the app owns `icon`.
pub(crate) unsafe fn set_overlay(w: HWND, icon: HICON) {
    if IsWindow(w) == 0 {
        return;
    }
    let copy = if icon.is_null() { null_mut() } else { CopyIcon(icon) };
    if !icon.is_null() && copy.is_null() {
        return;
    }
    OVERLAYS.with_borrow_mut(|o| {
        if let Some(i) = o.iter().position(|&(h, _)| h == w) {
            DestroyIcon(o.remove(i).1);
        }
        if !copy.is_null() {
            if o.len() >= 512 {
                DestroyIcon(o.remove(0).1);
            }
            o.push((w, copy));
        }
    });
    bars::invalidate_all();
}

/// The overlay of the newest of `wins` that has one.
pub(crate) fn overlay(wins: &[HWND]) -> HICON {
    OVERLAYS.with_borrow(|o| o.iter().rev().find(|(w, _)| wins.contains(w)).map_or(null_mut(), |&(_, i)| i))
}

/// The unread count of Discord among `wins` (0: none, 100: "99+").
pub(crate) fn discord(wins: &[HWND]) -> u32 {
    DISCORD.with_borrow(|d| d.iter().filter(|(w, _)| wins.contains(w)).map(|&(_, n)| n).max().unwrap_or(0))
}

/// The app window `w` belongs to, as its mark's colour is kept under.
pub(crate) unsafe fn key_of(w: HWND) -> String {
    if let Some(k) = KEYS.with_borrow(|k| k.iter().find(|(h, _)| *h == w).map(|(_, k)| k.clone())) {
        return k;
    }
    appid::of(w, &win_meta(w).0).group()
}

fn colors<T>(f: impl FnOnce(&mut HashMap<String, u32>) -> T) -> T {
    COLORS.with_borrow_mut(|m| f(m.get_or_insert_with(|| parse_colors(&winrust_common::data_file("app-colors.txt").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default()))))
}

/// `app<TAB>RRGGBB` lines; anything else is skipped.
fn parse_colors(s: &str) -> HashMap<String, u32> {
    s.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('\t')?;
            let c = u32::from_str_radix(v.trim(), 16).ok().filter(|&c| c <= 0xff_ff_ff)?;
            (!k.is_empty()).then(|| (k.to_string(), c))
        })
        .collect()
}

/// The colour chosen for the app of `wins` (None: the icon's own).
pub(crate) fn color(wins: &[HWND]) -> Option<u32> {
    let w = *wins.first()?;
    let key = KEYS.with_borrow(|k| k.iter().find(|(h, _)| *h == w).map(|(_, k)| k.clone()))?;
    colors(|m| m.get(&key).copied())
}

/// Keeps (or with None forgets) the mark's colour of app `key`.
pub(crate) fn set_color(key: &str, c: Option<u32>) {
    colors(|m| {
        match c {
            Some(c) => _ = m.insert(key.to_string(), c),
            None => _ = m.remove(key),
        }
        if let Some(p) = winrust_common::data_file("app-colors.txt") {
            let mut lines: Vec<String> = m.iter().map(|(k, v)| format!("{k}\t{v:06X}")).collect();
            lines.sort();
            let _ = std::fs::write(p, lines.join("\r\n"));
        }
    });
    unsafe { bars::invalidate_all() };
}

/// Once a second and after the buttons change: forgets the overlays of closed windows, reads Discord's titles, and which app
/// each window is of.
pub(crate) unsafe fn refresh() {
    OVERLAYS.with_borrow_mut(|o| {
        o.retain(|&(w, i)| {
            let alive = IsWindow(w) != 0;
            if !alive {
                DestroyIcon(i);
            }
            alive
        })
    });
    let wins: Vec<HWND> = BTNS.with_borrow(|b| b.iter().flat_map(|b| b.wins.iter().copied()).collect());
    let mut unread = Vec::new();
    if i18n::style::DISCORD_COUNT.get() {
        for &w in &wins {
            let title = window_title(w);
            if title.starts_with('(') && is_discord(&exe_of(w)) && let Some(n) = title_count(&title).filter(|&n| n > 0) {
                unread.push((w, n));
            }
        }
    }
    DISCORD.set(unread);
    let keys = wins.iter().map(|&w| (w, appid::of(w, &win_meta(w).0).group())).collect();
    KEYS.set(keys);
}

/// What of this the bar paints, for its "anything changed" hash.
pub(crate) fn sig(h: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    OVERLAYS.with_borrow(|o| o.iter().for_each(|&(w, i)| (w as usize, i as usize).hash(h)));
    DISCORD.with_borrow(|d| d.hash(h));
    let wins: Vec<HWND> = BTNS.with_borrow(|b| b.iter().filter_map(|b| b.wins.first().copied()).collect());
    wins.iter().for_each(|w| color(std::slice::from_ref(w)).hash(h));
}

/// discord.exe, discordptb.exe, discordcanary.exe, discorddevelopment.exe (`exe` is a lower-case path).
fn is_discord(exe: &str) -> bool {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    matches!(name, "discord.exe" | "discordptb.exe" | "discordcanary.exe" | "discorddevelopment.exe")
}

/// The count at the start of a Discord title ("(3) Discord | Friends"); "99+" is 100. Never a number elsewhere in it.
fn title_count(title: &str) -> Option<u32> {
    let (raw, tail) = title.strip_prefix('(')?.split_once(") ")?;
    let brand = tail.split_once(" | ").map_or(tail, |(b, _)| b);
    if !matches!(brand, "Discord" | "Discord PTB" | "Discord Canary" | "Discord Development") {
        return None;
    }
    if raw == "99+" {
        return Some(100);
    }
    if raw.is_empty() || raw.len() > 9 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u32>().ok().map(|n| n.min(100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_come_from_discords_own_title_only() {
        assert_eq!(title_count("(3) Discord | Friends"), Some(3));
        assert_eq!(title_count("(99+) Discord"), Some(100));
        assert_eq!(title_count("(150) Discord Canary | Friends"), Some(100));
        for s in ["Discord", "Discord | (10) channel", "(3) Discord discussion", "(3) Brave", "(x) Discord", "() Discord", "(3+) Discord"] {
            assert_eq!(title_count(s), None, "{s}");
        }
        assert!(is_discord(r"c:\users\a\appdata\local\discord\app-1.0\discord.exe"));
        assert!(!is_discord(r"c:\x\notdiscord.exe"));
    }

    #[test]
    fn the_colours_file_skips_bad_lines() {
        let m = parse_colors("c:\\a\\x.exe|\tFF0000\r\nbroken\n\t00FF00\nc:\\y.exe|\tGGGGGG\nc:\\z.exe|\t1000000\n");
        assert_eq!(m.len(), 1);
        assert_eq!(m.get("c:\\a\\x.exe|"), Some(&0xff0000));
    }
}
