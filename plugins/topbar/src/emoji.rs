//! Win+. and Win+; without Explorer (#581, after upstream v0.8.4): the bar's own emoji and symbol picker. This part is what is
//! not drawn: where the window opens (at the caret of the window that has the focus, else at the pointer, kept inside the work
//! area), how a pick reaches that window (typed in as Unicode keys; a window that runs as administrator, which an unelevated bar
//! cannot type into, gets it on the clipboard and a toast says so), and the recently used emojis and skin tones, kept in
//! %APPDATA%\topbar-emoji.txt. The window itself is `ui::emoji_panel`.

use std::mem::{size_of, zeroed};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_KEYBOARD, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VK_CONTROL};
use windows_sys::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, IsWindow};

use crate::{BAR, SCALE, appdata_file, ui};

/// The box of the window in DIPs (the mockup's 360 × 468).
pub(crate) const SIZE: (f32, f32) = (360.0, 468.0);

/// What is remembered between runs: the recently used emojis (newest first) and the skin tone picked for an emoji.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Kept {
    pub recent: Vec<String>,
    pub tones: Vec<(String, String)>,
}

/// How many recent emojis are kept: one row of the grid.
pub(crate) const RECENT: usize = 8;

impl Kept {
    /// The first line holds the recent emojis apart by spaces; each next line an emoji and its tone, a tab between.
    pub(crate) fn parse(s: &str) -> Self {
        let mut lines = s.lines();
        let recent = lines.next().map(|l| l.split(' ').filter(|e| !e.is_empty()).take(RECENT).map(String::from).collect()).unwrap_or_default();
        let tones = lines.filter_map(|l| l.split_once('\t')).map(|(e, t)| (e.to_string(), t.to_string())).collect();
        Self { recent, tones }
    }

    pub(crate) fn text(&self) -> String {
        let mut s = self.recent.join(" ");
        for (e, t) in &self.tones {
            s.push_str(&format!("\n{e}\t{t}"));
        }
        s
    }

    pub(crate) fn used(&mut self, base: &str) {
        self.recent.retain(|e| e != base);
        self.recent.insert(0, base.to_string());
        self.recent.truncate(RECENT);
    }

    pub(crate) fn tone(&self, base: &str) -> &str {
        self.tones.iter().find(|(e, _)| e == base).map_or("", |(_, t)| t.as_str())
    }

    pub(crate) fn set_tone(&mut self, base: &str, tone: &str) {
        self.tones.retain(|(e, _)| e != base);
        if !tone.is_empty() {
            self.tones.push((base.to_string(), tone.to_string()));
        }
    }
}

/// The emojis a first run shows as recent (upstream's, and the mockup's sparkles to fill the row).
const FIRST_RECENT: [&str; 8] = ["🔥", "👍", "😂", "🎉", "❤\u{FE0F}", "🦀", "🚀", "✨"];

pub(crate) fn load() -> Kept {
    match std::fs::read_to_string(appdata_file("topbar-emoji.txt")) {
        Ok(s) => Kept::parse(&s),
        Err(_) => Kept { recent: FIRST_RECENT.iter().map(|e| e.to_string()).collect(), tones: Vec::new() },
    }
}

pub(crate) fn save(k: &Kept) {
    let _ = std::fs::write(appdata_file("topbar-emoji.txt"), k.text());
}

/// The top left corner of a `w` × `h` px window at `pt`, kept 8 px inside the work area `work`.
pub(crate) fn clamp_to_work((x, y): (i32, i32), (w, h): (i32, i32), work: RECT, edge: i32) -> (i32, i32) {
    let (min_x, min_y) = (work.left + edge, work.top + edge);
    (x.clamp(min_x, (work.right - w - edge).max(min_x)), y.clamp(min_y, (work.bottom - h - edge).max(min_y)))
}

/// Where the window opens for `target`: under its caret (6 px below), else under the pointer (14 px), inside the work area.
unsafe fn anchor_pos(target: HWND, size: (i32, i32), s: f32) -> (i32, i32) {
    let px = |v: f32| (v * s).round() as i32;
    let mut pt = POINT { x: 0, y: 0 };
    let mut found = false;
    if !target.is_null() {
        let tid = GetWindowThreadProcessId(target, std::ptr::null_mut());
        let mut gui: GUITHREADINFO = zeroed();
        gui.cbSize = size_of::<GUITHREADINFO>() as u32;
        // Chromium, Electron and UWP apps keep no system caret: their windows get the pointer's place
        if tid != 0 && GetGUIThreadInfo(tid, &mut gui) != 0 && !gui.hwndCaret.is_null() {
            let rc = gui.rcCaret;
            if rc.right > rc.left || rc.bottom > rc.top {
                pt = POINT { x: rc.left, y: rc.bottom + px(6.0) };
                found = ClientToScreen(gui.hwndCaret, &mut pt) != 0;
            }
        }
    }
    if !found {
        GetCursorPos(&mut pt);
        pt.y += px(14.0);
    }
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return (pt.x, pt.y);
    }
    clamp_to_work((pt.x, pt.y), size, mi.rcWork, px(8.0))
}

/// Win+. / Win+;: opens the picker for the window in front, or closes it when it is open.
pub(crate) unsafe fn toggle() {
    let target = GetForegroundWindow();
    ui::panel::toggle(ui::panel::Id::Emoji, || {
        let a = crate::anchor(crate::NONE)?;
        let s = SCALE.get();
        let at = anchor_pos(target, ((SIZE.0 * s).round() as i32, (SIZE.1 * s).round() as i32), s);
        Some((Box::new(ui::emoji_panel::EmojiPanel::new(at, target as isize, load(), crate::hist::items())), a))
    });
}

/// Whether typing into `w` is refused: it runs as administrator and the bar does not (UIPI drops our keys).
fn blocked(w: HWND) -> bool {
    let mut pid = 0;
    // SAFETY: a plain query of a window's process.
    unsafe { GetWindowThreadProcessId(w, &mut pid) };
    pid != 0 && !winrust_common::proc::elevated() && winrust_common::proc::process_elevated(pid) == Some(true)
}

fn key_inputs(s: &str) -> Vec<INPUT> {
    let mut out = Vec::new();
    for code in s.encode_utf16() {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            // SAFETY: INPUT is plain data; zero is a valid value of it.
            let mut i: INPUT = unsafe { zeroed() };
            i.r#type = INPUT_KEYBOARD;
            i.Anonymous.ki.wScan = code;
            i.Anonymous.ki.dwFlags = flags;
            out.push(i);
        }
    }
    out
}

/// Puts `s` into window `target`: typed in as Unicode keys, or, when that window runs as administrator, on the clipboard with a
/// toast that says to paste it.
pub(crate) unsafe fn put(target: isize, s: &str) {
    let w = target as HWND;
    if w.is_null() || IsWindow(w) == 0 {
        return;
    }
    if blocked(w) {
        if crate::hist::set_text(BAR.load(std::sync::atomic::Ordering::Relaxed) as HWND, s) {
            let text = winrust_common::tf!("Окно запущено от администратора. Символ скопирован — {} · Ctrl+V", "That window runs as administrator. Copied — {} · Ctrl+V", ja: "そのウィンドウは管理者として実行中です。コピーしました — {} · Ctrl+V", pt: "Essa janela roda como administrador. Copiado — {} · Ctrl+V", zh: "该窗口以管理员身份运行。已复制 — {} · Ctrl+V", s);
            crate::alarms_live::say(&text);
        }
        return;
    }
    crate::force_fg(w);
    let v = key_inputs(s);
    SendInput(v.len() as u32, v.as_ptr(), size_of::<INPUT>() as i32);
}

/// A clipboard history entry for `target`: on the clipboard and pasted with Ctrl+V, as Win+V does (see `hist::show`).
pub(crate) unsafe fn paste(target: isize, s: &str) {
    let w = target as HWND;
    if crate::hist::set_text(BAR.load(std::sync::atomic::Ordering::Relaxed) as HWND, s) && !w.is_null() && IsWindow(w) != 0 {
        crate::force_fg(w);
        crate::keys(&[VK_CONTROL, b'V' as u16]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_emojis_and_tones_survive_a_restart() {
        let mut k = Kept::parse("");
        for e in ["🔥", "👍", "🔥", "🎉"] {
            k.used(e);
        }
        k.set_tone("👍", "🏽");
        k.set_tone("👋", "🏿");
        k.set_tone("👋", "");
        let back = Kept::parse(&k.text());
        assert_eq!(back, k);
        assert_eq!(back.recent, ["🎉", "🔥", "👍"]);
        assert_eq!((back.tone("👍"), back.tone("👋")), ("🏽", ""));
        for i in 0..20 {
            k.used(&i.to_string());
        }
        assert_eq!(k.recent.len(), RECENT);
    }

    #[test]
    fn the_window_stays_inside_the_work_area() {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        assert_eq!(clamp_to_work((100, 100), (360, 468), work, 8), (100, 100));
        assert_eq!(clamp_to_work((1800, 900), (360, 468), work, 8), (1552, 556));
        assert_eq!(clamp_to_work((-50, -50), (360, 468), work, 8), (8, 8));
    }

    #[test]
    fn a_pick_is_typed_as_unicode_keys_down_and_up() {
        assert_eq!(key_inputs("é").len(), 2);
        assert_eq!(key_inputs("🦀").len(), 4); // a surrogate pair
    }
}
