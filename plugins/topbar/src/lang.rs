//! topbar: lang (split out of main.rs; shares its items through `super::*`).
use super::*;

/// Next keyboard layout for the app window. Posted to its focused control (that is where Chrome, Office... look for it);
/// timer 7 checks it took and otherwise presses Win+Space, the system switcher (games, terminals ignore the message).
/// The installed keyboard layouts and the one the app in front uses.
pub(crate) unsafe fn layouts() -> (Vec<HKL>, HKL) {
    let mut l: [HKL; 32] = [null_mut(); 32];
    let n = GetKeyboardLayoutList(32, l.as_mut_ptr()).clamp(0, 32) as usize;
    (l[..n].to_vec(), GetKeyboardLayout(GetWindowThreadProcessId(app_window(), null_mut())))
}

/// A layout's language as Windows names it in the user's language ("Русский (Россия)"), and its short code ("RUS").
pub(crate) unsafe fn layout_names(k: HKL) -> (String, String) {
    let id = k as usize as u32 & 0xffff;
    let get = |what: u32| {
        let mut b = [0u16; 96];
        let n = GetLocaleInfoW(id, what, b.as_mut_ptr(), 96).max(1) as usize - 1;
        String::from_utf16_lossy(&b[..n])
    };
    let short = get(3).to_uppercase(); // LOCALE_SABBREVLANGNAME
    (get(2), if short == "ENU" { "ENG".into() } else { short }) // LOCALE_SLOCALIZEDDISPLAYNAME
}

/// The registry key of a layout under `HKLM\SYSTEM\CurrentControlSet\Control\Keyboard Layouts` (its KLID), from the layout
/// handle: the low word is the language, the high word the layout (equal to the language for the default one). A high word
/// with `F` as its top digit (a second layout of the same language) is looked up by its "Layout Id" value instead: `None`.
fn klid(hkl: u32) -> Option<String> {
    let (lo, hi) = (hkl & 0xffff, hkl >> 16);
    match hi {
        0xf000..=0xffff => None,
        0 => Some(format!("0000{lo:04X}")),
        h if h == lo => Some(format!("0000{lo:04X}")),
        h => Some(format!("{h:04X}{lo:04X}")),
    }
}

/// A string value under `HKLM\...\Keyboard Layouts\<klid>`.
unsafe fn layout_value(klid: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW};
    let path = wide(&format!("SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts\\{klid}"));
    let mut key: HKEY = null_mut();
    if RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut key) != 0 {
        return None;
    }
    let mut buf = [0u16; 256];
    let mut len = size_of_val(&buf) as u32;
    let r = RegQueryValueExW(key, wide(name).as_ptr(), null(), null_mut(), buf.as_mut_ptr().cast(), &mut len);
    RegCloseKey(key);
    let n = (len as usize / 2).min(buf.len());
    (r == 0).then(|| String::from_utf16_lossy(&buf[..n]).trim_end_matches('\0').to_string()).filter(|s| !s.is_empty())
}

/// The layout's name in the user's language ("US", "Russian"), from the registry: its resource-string display name when that
/// loads, else the plain "Layout Text".
unsafe fn layout_text(k: HKL) -> String {
    let hkl = k as usize as u32;
    let id = klid(hkl).unwrap_or_else(|| {
        // a second layout of a language: the key whose "Layout Id" is the high word's low 12 bits
        let lid = format!("{:04X}", (hkl >> 16) & 0x0fff);
        let lang = format!("{:04X}", hkl & 0xffff);
        (0xa000u32..=0xa0ffu32)
            .map(|n| format!("{n:04X}{lang}"))
            .find(|c| layout_value(c, "Layout Id").is_some_and(|v| v.eq_ignore_ascii_case(&lid)))
            .unwrap_or_default()
    });
    if id.is_empty() {
        return String::new();
    }
    if let Some(res) = layout_value(&id, "Layout Display Name") {
        let mut b = [0u16; 128];
        if SHLoadIndirectString(wide(&res).as_ptr(), b.as_mut_ptr(), 128, null_mut()) >= 0 {
            let n = b.iter().position(|&c| c == 0).unwrap_or(0);
            if n > 0 {
                return String::from_utf16_lossy(&b[..n]);
            }
        }
    }
    layout_value(&id, "Layout Text").unwrap_or_default()
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// "Language · layout": just the layout when its name already says the language ("Turkish Q").
fn sub_line(lang: &str, layout: &str) -> String {
    let (l, k) = (lang.to_lowercase(), layout.to_lowercase());
    match (layout.is_empty(), k.contains(&l) || l.contains(&k)) {
        (true, _) => lang.to_string(),
        (false, true) => layout.to_string(),
        (false, false) => format!("{lang} \u{b7} {layout}"),
    }
}

/// What the keyboard layout panel lists: every installed layout, the current one marked.
pub(crate) unsafe fn layout_rows() -> Vec<ui::lang_popup::Layout> {
    let (list, cur) = layouts();
    list.iter()
        .map(|&k| {
            let id = k as usize as u32 & 0xffff;
            let get = |what: u32| {
                let mut b = [0u16; 96];
                let n = GetLocaleInfoW(id, what, b.as_mut_ptr(), 96).max(1) as usize - 1;
                String::from_utf16_lossy(&b[..n])
            };
            // LOCALE_SNATIVELANGUAGENAME: the language in its own tongue; LOCALE_SLOCALIZEDLANGUAGENAME: in the user's
            let (name, local) = (capital(&get(0x04)), capital(&get(0x6f)));
            ui::lang_popup::Layout { id: k as isize, code: layout_names(k).1, name, sub: sub_line(&local, &layout_text(k)), on: k == cur }
        })
        .collect()
}

fn pick_layout(id: isize) {
    // SAFETY: asks the app in front to switch to one of the installed layouts.
    unsafe { set_lang(BAR.load(Relaxed) as HWND, id as HKL) }
}

fn language_settings() {
    if winrust_common::settings::explorer_shell() {
        // SAFETY: opens a settings URI.
        unsafe { open(&wide("ms-settings:regionlanguage")) }
    } else {
        // without Explorer the page needs the shell borrowed and could open a file window instead (after upstream #328): the
        // classic input languages dialog needs no shell
        _ = std::process::Command::new("rundll32.exe").args(["shell32.dll,Control_RunDLL", "input.dll,,{C07337D3-DB2C-4D0B-9A93-B722A6C106E2}"]).spawn();
    }
}

/// The language button was clicked: open the keyboard layout panel above it, or close it.
pub(crate) unsafe fn lang_toggle() {
    ui::panel::toggle(ui::panel::Id::Lang, || {
        let a = anchor(LANG)?;
        Some((Box::new(ui::lang_popup::LangPanel::new(layout_rows(), pick_layout, language_settings)), a))
    });
}

/// The window in front is one of the bar's own (Start, a flyout).
pub(crate) unsafe fn own_foreground() -> bool {
    let mut pid = 0u32;
    GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
    pid == std::process::id()
}

/// The next layout (or the previous one with `back`, Win+Shift+Space) for the app in front.
pub(crate) unsafe fn next_lang(bar: HWND, back: bool) {
    let own = own_foreground(); // our Start in front: switch this thread (app_window() is the app behind it)
    let (l, cur) = if own { (layouts().0, GetKeyboardLayout(0)) } else { layouts() };
    if l.len() < 2 {
        return; // one layout: nothing to switch to
    }
    let i = l.iter().position(|&k| k == cur);
    let n = l.len();
    let next = l[match (i, back) { (Some(i), false) => (i + 1) % n, (Some(i), true) => (i + n - 1) % n, (None, _) => 0 }];
    if own {
        ActivateKeyboardLayout(next, 0);
        InvalidateRect(bar, null(), 0);
    } else {
        set_lang(bar, next);
    }
}

/// Asks the app in front to switch to layout `next` (the bar's own thread cannot change another app's language).
pub(crate) unsafe fn set_lang(bar: HWND, next: HKL) {
    let w = app_window();
    let tid = GetWindowThreadProcessId(w, null_mut());
    let cur = GetKeyboardLayout(tid);
    let mut gi: GUITHREADINFO = zeroed();
    gi.cbSize = size_of::<GUITHREADINFO>() as u32;
    let target = if GetGUIThreadInfo(tid, &mut gi) != 0 && !gi.hwndFocus.is_null() { gi.hwndFocus } else { w };
    PostMessageW(target, WM_INPUTLANGCHANGEREQUEST, 0, next as isize);
    LANG_TRY.set((tid, cur as usize, next as usize));
    SetTimer(bar, 7, 250, None);
}

pub(crate) unsafe fn lang_name() -> String {
    let w = app_window();
    let hkl = GetKeyboardLayout(GetWindowThreadProcessId(w, null_mut())) as usize;
    if chinese(hkl) {
        ime_watch(w);
    }
    lang_label(hkl, IME_MODE.load(Relaxed), || {
        let mut b = [0u16; 16];
        let n = GetLocaleInfoW(hkl as u32 & 0xffff, 3, b.as_mut_ptr(), 16).max(1) as usize - 1; // LOCALE_SABBREVLANGNAME
        let s = String::from_utf16_lossy(&b[..n]).to_uppercase();
        if s == "ENU" { "ENG".into() } else { s }
    })
}

// ---- the mode of a Chinese input method (after upstream #366) ----

#[link(name = "imm32")]
unsafe extern "system" {
    fn ImmGetDefaultIMEWnd(h: HWND) -> HWND;
}

const IMC_GETCONVERSIONMODE: usize = 1;
const IMC_GETOPENSTATUS: usize = 5;

/// What the worker learned last: 0 nothing, 1 native conversion, 2 closed or alphanumeric.
static IME_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// The app window whose input method is asked.
static IME_TARGET: AtomicIsize = AtomicIsize::new(0);
/// The worker lives.
static IME_POLL: AtomicBool = AtomicBool::new(false);

/// The layout's language is Chinese (PRIMARYLANGID is LANG_CHINESE): its input method types hanzi or plain letters, and Shift
/// goes from one to the other with the layout unchanged.
fn chinese(hkl: usize) -> bool {
    hkl & 0x3ff == 0x04
}

/// The mode an input method answers with (1 native, 2 closed or alphanumeric); `query` asks it one `IMC_` question and has
/// `None` when no answer came in time.
fn ime_mode(query: impl Fn(usize) -> Option<usize>) -> Option<u8> {
    if query(IMC_GETOPENSTATUS)? == 0 {
        return Some(2);
    }
    Some(if query(IMC_GETCONVERSIONMODE)? & 1 != 0 { 1 } else { 2 }) // IME_CMODE_NATIVE
}

/// What the language button says: for a Chinese layout whose input method has told its mode, the mode; else the language's
/// short code (`short`), as before.
pub(crate) fn lang_label(hkl: usize, mode: u8, short: impl FnOnce() -> String) -> String {
    match (chinese(hkl), mode) {
        (true, 1) => "中".into(),
        (true, 2) => "英".into(),
        _ => short(),
    }
}

/// Starts the worker that asks the input method of `w`'s thread for its mode every 80 ms and tells the bar when it changed. The questions are messages to another process, which may hang: they are never sent from the bar's thread. The
/// worker ends by itself as soon as the layout it watches is not Chinese, so no other layout is ever polled.
unsafe fn ime_watch(w: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT, SendMessageTimeoutW, WM_IME_CONTROL};
    IME_TARGET.store(w as isize, Relaxed);
    if IME_POLL.swap(true, Relaxed) {
        return;
    }
    let bar = BAR.load(Relaxed);
    thread::spawn(move || unsafe {
        let mut asked = 0;
        loop {
            let w = IME_TARGET.load(Relaxed);
            let tid = GetWindowThreadProcessId(w as HWND, null_mut());
            let on = tid != 0 && chinese(GetKeyboardLayout(tid) as usize);
            let told = if on {
                let ime = ImmGetDefaultIMEWnd(w as HWND);
                (!ime.is_null()).then_some(ime).and_then(|ime| {
                    ime_mode(|q| {
                        let mut r = 0usize;
                        (SendMessageTimeoutW(ime, WM_IME_CONTROL, q, 0, SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT, 50, &mut r) != 0).then_some(r)
                    })
                })
            } else {
                Some(0)
            };
            // an input method that did not answer this time keeps what it said last; the silence of another window says nothing
            let mode = told.unwrap_or(if w == asked { IME_MODE.load(Relaxed) } else { 0 });
            asked = w;
            if IME_MODE.swap(mode, Relaxed) != mode {
                PostMessageW(bar as HWND, IME_MODE_CHANGED, 0, 0);
            }
            if !on {
                // the bar starts another worker the next time it meets a Chinese layout (at its 1 s look at the latest)
                IME_POLL.store(false, Relaxed);
                return;
            }
            thread::sleep(std::time::Duration::from_millis(80));
        }
    });
}

thread_local! {
    pub(crate) static SIG: Cell<(u64, u32)> = const { Cell::new((0, 0)) }; // (hash of the last painted state, ticks since the last repaint)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn klid_of_a_layout_handle() {
        assert_eq!(klid(0x0419_0419).as_deref(), Some("00000419")); // the default layout of Russian
        assert_eq!(klid(0x0409_0409).as_deref(), Some("00000409"));
        assert_eq!(klid(0x0002_0409).as_deref(), Some("00020409")); // United States-International
        assert_eq!(klid(0xf0a8_0419), None); // looked up by its Layout Id
    }

    #[test]
    fn a_chinese_layout_shows_the_mode_of_its_input_method() {
        let mode = |open: usize, conversion: Option<usize>| {
            ime_mode(|q| match q {
                IMC_GETOPENSTATUS => Some(open),
                IMC_GETCONVERSIONMODE => conversion,
                _ => unreachable!(),
            })
        };
        assert_eq!(mode(1, Some(0x401)), Some(1)); // open, native conversion
        assert_eq!(mode(1, Some(0x400)), Some(2)); // open, alphanumeric (Shift was pressed)
        assert_eq!(mode(0, None), Some(2)); // closed: the conversion mode is not even asked
        assert_eq!(mode(1, None), None); // no answer in time
        let label = |hkl, mode| lang_label(hkl, mode, || "CODE".into());
        assert_eq!(label(0x0804_0804, 1), "中"); // Chinese (Simplified, China)
        assert_eq!(label(0x0404_0404, 2), "英"); // Chinese (Traditional, Taiwan)
        assert_eq!(label(0x0804_0804, 0), "CODE"); // the input method has said nothing yet
        // any other layout is as before, whatever a Chinese one left behind
        assert_eq!(label(0x0419_0419, 1), "CODE");
        assert_eq!(label(0x0411_0411, 2), "CODE"); // Japanese has an IME too: not this feature
    }

    #[test]
    fn the_sub_line_does_not_say_the_language_twice() {
        assert_eq!(sub_line("Turkish", "Turkish Q"), "Turkish Q");
        assert_eq!(sub_line("English", "US"), "English \u{b7} US");
        assert_eq!(sub_line("Russian", "Russian"), "Russian");
        assert_eq!(sub_line("Russian", ""), "Russian");
        assert_eq!(capital("русский"), "Русский");
    }
}
