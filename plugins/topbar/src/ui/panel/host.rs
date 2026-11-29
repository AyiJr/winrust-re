//! The windows of the panels: the panel's own, its shadow's and the scrim's, the one panel open at a time with its opening,
//! closing and timers, and the window procedure that hands the pointer and the keys to the [`Popup`].
use super::*;

struct Host {
    gfx: Gfx,
    popup: Option<Popup>,
    grab: Surface,
    panel: HWND,
    shadow: HWND,
    scrim: HWND,
    bar: HWND,
    notify: fn(),
    scale: f32,
    /// A panel closed by losing the focus, and when: its own button must not open it again at once.
    deact: Option<(Id, u64)>,
    timer: bool,
    /// The period of the live-value timer (the content's `pulse`), 0 = none.
    pulsing: u32,
    shown: (i32, i32, i32, i32, u8, u32),
    scrim_shown: u8,
    /// The window under the panel that shows the live thumbnails of its holes.
    thumbs: Thumbs,
}

/// The self-test opens real panels on a stage and must not take the user's focus.
pub(crate) static NO_FOCUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The panel window, for the threads that ask for a repaint (a search that finished, an icon that arrived).
static PANEL: AtomicIsize = AtomicIsize::new(0);

/// The open panel's window, null when there is none (a menu that must belong to it).
#[must_use]
pub fn hwnd() -> HWND {
    PANEL.load(Relaxed) as HWND
}

/// Asks for a frame of the open panel; may be called from any thread.
pub fn refresh() {
    let h = hwnd();
    if !h.is_null() {
        // SAFETY: posting to a window of ours; a window that is gone just drops the message.
        unsafe { PostMessageW(h, WM_USER, 0, 0) };
    }
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Host) -> R) -> Option<R> {
    HOST.with(|h| h.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn now() -> u64 {
    anim::now_ms()
}

pub(crate) fn whwnd(h: HWND) -> windows::Win32::Foundation::HWND {
    windows::Win32::Foundation::HWND(h.cast())
}

/// Creates the two windows. `bar` is the bar's window (kept above the panels); `notify` is called when a panel opens or
/// closes, so the bar redraws its lit button.
pub fn init(hi: HINSTANCE, scale: f32, bar: HWND, notify: fn()) -> bool {
    let Ok(mut gfx) = Gfx::new(scale) else { return false };
    gfx.set_layout_budget(super::PANEL_LAYOUTS);
    let name: Vec<u16> = "topbar_panel\0".encode_utf16().collect();
    let shade: Vec<u16> = "topbar_panel_shadow\0".encode_utf16().collect();
    let sheet: Vec<u16> = "topbar_panel_scrim\0".encode_utf16().collect();
    let thumbs: Vec<u16> = "topbar_panel_thumbs\0".encode_utf16().collect();
    // SAFETY: class and window creation with live, NUL-terminated names.
    let (panel, shadow, scrim, live) = unsafe {
        register_class(hi, &name, Some(proc), true);
        register_class(hi, &shade, Some(DefWindowProcW), false);
        register_class(hi, &sheet, Some(DefWindowProcW), false);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | gfx::window_ex();
        let through = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | gfx::window_ex_through();
        register_class(hi, &thumbs, Some(DefWindowProcW), false);
        let panel = CreateWindowExW(ex, name.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 1, 1, std::ptr::null_mut(), std::ptr::null_mut(), hi, std::ptr::null());
        let live = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            thumbs.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hi,
            std::ptr::null(),
        );
        let shadow = CreateWindowExW(
            through,
            shade.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hi,
            std::ptr::null(),
        );
        let scrim = CreateWindowExW(
            through,
            sheet.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hi,
            std::ptr::null(),
        );
        gfx::through(whwnd(shadow));
        gfx::through(whwnd(scrim));
        // files dragged from a normal-rights window onto an elevated panel (the Start menu pins what is dropped on it)
        DragAcceptFiles(panel, 1);
        for m in [WM_DROPFILES, 0x49 /* WM_COPYGLOBALDATA */, 0x4A /* WM_COPYDATA */] {
            ChangeWindowMessageFilterEx(panel, m, MSGFLT_ALLOW, std::ptr::null_mut());
        }
        (panel, shadow, scrim, live)
    };
    if panel.is_null() || shadow.is_null() || scrim.is_null() || live.is_null() {
        return false;
    }
    PANEL.store(panel as isize, Relaxed);
    HOST.set(Some(Host {
        gfx,
        popup: None,
        grab: Surface::new(),
        panel,
        shadow,
        scrim,
        bar,
        notify,
        scale,
        deact: None,
        timer: false,
        pulsing: 0,
        shown: (0, 0, 0, 0, 0, 0),
        scrim_shown: 0,
        thumbs: Thumbs::new(live),
    }));
    true
}

/// Opens `content` next to its button, replacing a panel that is open.
pub fn open(content: Box<dyn Content>, anchor: Anchor) {
    let replaced = with(|h| h.popup.is_some()).unwrap_or(false);
    if replaced {
        close_now();
        // SAFETY: waits for the compositor to take the old panel off the screen, so the grab below does not see it.
        unsafe { DwmFlush() };
    }
    with(|h| {
        let t = now();
        let Host { gfx, grab, .. } = h;
        let mut grabber = |x, y, w, ht| if grab.grab(x, y, w, ht) { Some(grab.pixels().to_vec()) } else { None };
        let p = Popup::new(gfx, content, anchor, t, &mut grabber);
        grab.free(); // the pixels went to the popup; a Task view's screen is 14 MB that nothing needs until the next opening
        let dims = p.has_scrim();
        let act = p.activates();
        h.popup = Some(p);
        h.shown = (0, 0, 0, 0, 0, 0);
        h.scrim_shown = 0;
        h.frame_with(t, false);
        let shadowed = h.popup.as_ref().is_some_and(|p| p.last().shadow.2 > 0);
        // SAFETY: show our own windows without activating them; the panel takes the focus only when it wants the keyboard.
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            if dims {
                SetWindowPos(h.scrim, HWND_TOPMOST, 0, 0, 0, 0, flags | SWP_SHOWWINDOW);
            }
            if shadowed {
                SetWindowPos(h.shadow, HWND_TOPMOST, 0, 0, 0, 0, flags | SWP_SHOWWINDOW);
            } else {
                ShowWindow(h.shadow, SW_HIDE);
            }
            SetWindowPos(h.panel, HWND_TOPMOST, 0, 0, 0, 0, flags | SWP_SHOWWINDOW);
        }
        h.stack();
        if act && !NO_FOCUS.load(Relaxed) {
            winrust_common::fg::force(h.panel); // WM_ACTIVATE tells us when the user clicks elsewhere, and Esc needs the focus
        }
        h.live();
        (h.notify)();
    });
}

/// A click on the panel's own bar button: closes the panel if it is open, opens it otherwise. `build` makes the content
/// and says where it goes (`None` = cannot open now).
pub fn toggle(id: Id, build: impl FnOnce() -> Option<(Box<dyn Content>, Anchor)>) {
    let state = with(|h| {
        let guard = h.deact.take().is_some_and(|(d, t)| d == id && now().saturating_sub(t) < 400);
        (h.popup.as_ref().is_some_and(|p| p.id() == id && !p.is_closing()), guard)
    });
    match state {
        Some((true, _)) => close(),
        // the click that closed it by taking the focus is the same click: it must not open it again (#140)
        Some((false, true)) => {}
        _ => {
            if let Some((c, a)) = build() {
                open(c, a);
            }
        }
    }
}

/// Forgets that a panel was just closed by losing the focus (a key, not a click on the button, asks to open it).
pub fn forget_deact() {
    with(|h| h.deact = None);
}

/// Closes the open panel with its exit animation.
pub fn close() {
    with(|h| {
        let t = now();
        if h.popup.as_mut().is_some_and(|p| p.close(t)) {
            h.frame(t);
            (h.notify)();
        }
    });
}

/// Closes the open panel without any animation (another panel replaces it, a full-screen app needs the screen).
pub fn close_now() {
    with(Host::hide);
}

/// The bar moved: the open panel of `id` follows it.
pub fn reanchor(id: Id, a: Anchor) {
    with(|h| {
        if let Some(p) = h.popup.as_mut().filter(|p| p.id() == id) {
            p.set_anchor(a);
            h.frame(now());
        }
    });
}

/// The panel is open (and not on its way out).
#[must_use]
pub fn is_open(id: Id) -> bool {
    with(|h| h.popup.as_ref().is_some_and(|p| p.id() == id && !p.is_closing())).unwrap_or(false)
}

#[must_use]
pub fn any_open() -> bool {
    with(|h| h.popup.as_ref().is_some_and(|p| !p.is_closing())).unwrap_or(false)
}

/// The box of the open panel `id` on the screen (left, top, width, height), device pixels.
#[must_use]
pub fn rect_of(id: Id) -> Option<(i32, i32, i32, i32)> {
    with(|h| h.popup.as_ref().filter(|p| p.id() == id && !p.is_closing()).map(Popup::rect)).flatten()
}

/// Closes the panel `id` if it is the one that is open.
pub fn close_id(id: Id, animated: bool) {
    if is_open(id) {
        if animated { close() } else { close_now() }
    }
}

impl Host {
    /// Paints a frame and puts it on screen.
    fn frame(&mut self, t: u64) {
        self.frame_with(t, true);
    }

    /// The z-order of our windows, top to bottom: the panel, the thumbnails' window, the shadow, then the bar. A panel that dims
    /// the screen puts the scrim over the bar (the bar is dimmed with the rest), under its own shadow.
    fn stack(&self) {
        let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let live = self.thumbs.visible().then_some(self.thumbs.host());
        let dims = self.popup.as_ref().is_some_and(Popup::has_scrim);
        // a dialog keeps the bar under it, a dimming panel under its scrim
        let bar_low = dims || self.popup.as_ref().is_some_and(Popup::is_modal);
        // SAFETY: z-order of our own windows.
        unsafe {
            if bar_low {
                SetWindowPos(self.bar, HWND_TOPMOST, 0, 0, 0, 0, f);
            }
            if dims {
                SetWindowPos(self.scrim, HWND_TOPMOST, 0, 0, 0, 0, f);
            }
            SetWindowPos(self.shadow, HWND_TOPMOST, 0, 0, 0, 0, f);
            if let Some(l) = live {
                SetWindowPos(l, HWND_TOPMOST, 0, 0, 0, 0, f);
            }
            SetWindowPos(self.panel, HWND_TOPMOST, 0, 0, 0, 0, f);
            if let Some(l) = live {
                SetWindowPos(l, self.panel, 0, 0, 0, 0, f);
            }
            SetWindowPos(self.shadow, live.unwrap_or(self.panel), 0, 0, 0, 0, f);
            if !bar_low {
                SetWindowPos(self.bar, HWND_TOPMOST, 0, 0, 0, 0, f);
            }
        }
    }

    /// Moves the live thumbnails to where the content's holes are now.
    fn live(&mut self) {
        let Some(p) = self.popup.as_ref() else { return };
        if self.thumbs.update(&p.holes()) {
            self.stack();
        }
    }

    fn frame_with(&mut self, t: u64, live: bool) {
        let Some(p) = self.popup.as_mut() else { return };
        let shown = p.frame(&mut self.gfx, t);
        let (win, sh) = (shown.win, shown.shadow);
        let s = whwnd(self.shadow);
        let key = (sh.0, sh.1, sh.2, sh.3, shown.shadow_alpha, shown.shadow_gen);
        // (a composed surface skips what it already told its window, so it is presented every frame: nothing to save, and a
        // surface made anew after a lost device finds its way to the window)
        if (key != self.shown || gfx::composing()) && sh.2 > 0 {
            self.shown = key;
            let _ = p.surfaces().1.present(s, sh.0, sh.1, shown.shadow_alpha);
        }
        if let Some((r, a)) = shown.scrim
            && (a != self.scrim_shown || gfx::composing())
        {
            self.scrim_shown = a;
            let _ = p.scrim_surface().present(whwnd(self.scrim), r.0, r.1, a);
        }
        // the window is cut to its box before the frame that shows it (and uncut before the one that moves it)
        gfx::shape(whwnd(self.panel), shown.shape.as_ref().map(std::slice::from_ref));
        let _ = p.surfaces().0.present(whwnd(self.panel), win.0, win.1, shown.alpha);
        gfx::commit();
        let done = shown.done;
        if live && !done {
            self.live();
        }
        if done {
            self.hide();
        } else {
            self.timer(shown.busy);
            self.pulse(shown.pulse);
        }
    }

    fn pulse(&mut self, ms: u32) {
        if ms != self.pulsing {
            self.pulsing = ms;
            // SAFETY: a timer on our own window.
            unsafe {
                if ms > 0 {
                    SetTimer(self.panel, 2, ms, None);
                } else {
                    KillTimer(self.panel, 2);
                }
            }
        }
    }

    fn timer(&mut self, on: bool) {
        self.timer = on;
        crate::pacing::set(self.panel as isize, on);
    }

    fn hide(&mut self) {
        let tipped = self.popup.as_ref().is_some_and(|p| p.hovered().is_some()); // its tooltip must not outlive it (Esc while one shows)
        let had = self.popup.take().is_some(); // its surfaces go off the windows' visuals with it
        if tipped {
            super::tip::hide();
        }
        self.timer(false);
        self.pulse(0);
        self.thumbs.clear();
        // SAFETY: hiding our own windows.
        unsafe {
            ShowWindow(self.panel, SW_HIDE);
            ShowWindow(self.shadow, SW_HIDE);
            ShowWindow(self.scrim, SW_HIDE);
        }
        if had {
            gfx::commit();
            gfx::trim(); // a closed panel gives its GPU memory back
            self.gfx.shed_layouts(); // and the text it showed before its last frames
        }
        if had {
            (self.notify)();
        }
    }
}

/// The focus went elsewhere: the panel closes, and its own button's click must not open it again.
fn lost_focus() {
    with(|h| {
        if let Some(id) = h.popup.as_ref().filter(|p| !p.is_closing()).map(Popup::id) {
            h.deact = Some((id, now()));
        }
    });
    close();
}

fn kill_timer(hwnd: HWND, id: usize) {
    // SAFETY: a timer of our own window.
    unsafe { KillTimer(hwnd, id) };
}

fn apply(cx: Cx) {
    if cx.close {
        close();
    }
    if let Some(f) = cx.then {
        f();
    }
}

/// Mouse position of a message, client device pixels.
fn xy(lp: LPARAM) -> (i32, i32) {
    ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        // a panel that only shows something (previews, the switcher) must not take the focus from the app under it
        WM_MOUSEACTIVATE if with(|h| h.popup.as_ref().is_some_and(|p| !p.activates())).unwrap_or(false) => return 3, // MA_NOACTIVATE
        WM_MOUSEMOVE => {
            let (x, y) = xy(lp);
            // SAFETY: asks for WM_MOUSELEAVE.
            unsafe {
                let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut tme);
            }
            hovered(|p| p.pointer(x, y));
        }
        // SAFETY: a plain query.
        WM_MOUSELEAVE => hovered(|p| p.leave(unsafe { GetCapture() } == hwnd)),
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            let (x, y) = xy(lp);
            let b = match msg {
                WM_LBUTTONDOWN => Button::Left,
                WM_RBUTTONDOWN => Button::Right,
                _ => Button::Middle,
            };
            let cx = with(|h| h.popup.as_mut().map(|p| p.button(x, y, b))).flatten();
            if let Some(cx) = cx {
                with(|h| h.frame(now()));
                // a held item (a slider) follows the pointer beyond the window
                if with(|h| h.popup.as_ref().is_some_and(Popup::pressed)).unwrap_or(false) {
                    // SAFETY: capturing the mouse for our own window.
                    unsafe { SetCapture(hwnd) };
                }
                apply(cx);
            }
        }
        0x0202 | 0x0205 | 0x0208 => {
            // WM_xBUTTONUP
            // SAFETY: releases the capture taken above (a no-op without one).
            unsafe { ReleaseCapture() };
            let cx = with(|h| {
                let cx = h.popup.as_mut().map(Popup::release);
                h.frame(now());
                cx
            })
            .flatten();
            // an item that acts on the way up (a quick settings tile) may ask what a click asks
            if let Some(cx) = cx {
                apply(cx);
            }
        }
        // Alt makes an arrow a system key: Alt and an arrow move the focused item (a quick settings tile). Every other system
        // key (Alt+F4, Alt+Space) stays Windows' own.
        WM_SYSKEYDOWN if matches!(wp as u32, VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN) => {
            let cx = with(|h| h.popup.as_mut().map(|p| p.alt_arrow(wp as u32))).flatten();
            if let Some(cx) = cx {
                with(|h| h.frame(now()));
                apply(cx);
            }
        }
        WM_KEYDOWN => {
            // SAFETY: reading the keyboard state.
            let mods = unsafe { Mods { ctrl: GetKeyState(VK_CONTROL as i32) < 0, shift: GetKeyState(VK_SHIFT as i32) < 0 } };
            let cx = with(|h| h.popup.as_mut().map(|p| p.key(wp as u32, mods))).flatten();
            if let Some(cx) = cx {
                with(|h| {
                    h.sync_tip();
                    h.frame(now());
                });
                apply(cx);
            }
        }
        WM_CHAR => {
            let cx = wm_char(wp).and_then(|ch| with(|h| h.popup.as_mut().map(|p| p.text(ch))).flatten());
            if let Some(cx) = cx {
                with(|h| h.frame(now()));
                apply(cx);
            }
        }
        WM_MOUSEWHEEL => {
            let mut pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            // SAFETY: the point is a local; the window is ours.
            unsafe { ScreenToClient(hwnd, &mut pt) };
            let up = (wp >> 16) as i16 > 0;
            with(|h| {
                if let Some(p) = h.popup.as_mut() {
                    p.wheel(pt.x, pt.y, up);
                }
                h.frame(now());
            });
        }
        WM_DROPFILES => {
            let hd = wp as HDROP;
            // SAFETY: `hd` is the drop handle this message carries; it is released once.
            let paths: Vec<String> = unsafe {
                let n = DragQueryFileW(hd, u32::MAX, std::ptr::null_mut(), 0);
                let list = (0..n)
                    .map(|i| {
                        let len = DragQueryFileW(hd, i, std::ptr::null_mut(), 0) as usize;
                        let mut b = vec![0u16; len + 1];
                        DragQueryFileW(hd, i, b.as_mut_ptr(), b.len() as u32);
                        String::from_utf16_lossy(&b[..len])
                    })
                    .collect();
                DragFinish(hd);
                list
            };
            kill_timer(hwnd, 6);
            let cx = with(|h| h.popup.as_mut().map(|p| p.files(paths))).flatten();
            if let Some(cx) = cx {
                with(|h| h.frame(now()));
                apply(cx);
            }
            winrust_common::fg::force(hwnd); // active again, so a later click elsewhere closes it as usual
        }
        // the focus went elsewhere: the panel goes (a click on its own button then must not bring it back). A file drag that
        // began in another window deactivates the panel with the button still down: the Start menu waits for the drop.
        WM_ACTIVATE if wp & 0xffff == 0 => {
            let wait = with(|h| h.popup.as_ref().is_some_and(|p| !p.is_closing() && p.keeps_open_on_drag())).unwrap_or(false);
            // a dialog stays: its countdown goes on and Esc works as soon as it is clicked again
            if with(|h| h.popup.as_ref().is_some_and(Popup::is_modal)).unwrap_or(false) {
                return 0;
            }
            // SAFETY: reading the button state; a timer on our own window.
            if wait && unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } < 0 {
                unsafe { SetTimer(hwnd, 6, 150, None) };
            } else {
                lost_focus();
            }
        }
        WM_TIMER if wp == 6 => {
            // SAFETY: reading the button state and the foreground window.
            if unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } >= 0 {
                kill_timer(hwnd, 6);
                if unsafe { GetForegroundWindow() } != hwnd {
                    lost_focus();
                }
            }
        }
        crate::pacing::FRAME => {
            if crate::pacing::received(hwnd as isize) {
                with(|h| h.frame(now()));
                if let Some(cx) = with(|h| h.popup.as_mut().map(|p| p.tick(now()))).flatten() { apply(cx); }
            }
        }
        WM_USER => _ = with(|h| h.frame(now())),
        WM_TIMER => {
            with(|h| h.frame(now()));
            if let Some(cx) = with(|h| h.popup.as_mut().map(|p| p.tick(now()))).flatten() {
                apply(cx);
            }
        }
        _ => {
            // SAFETY: the default procedure of our own window.
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
    }
    0
}

/// Runs a pointer change on the open panel and, if it changed what is hovered, repaints and moves the tooltip.
fn hovered(f: impl FnOnce(&mut Popup) -> bool) {
    with(|h| {
        if h.popup.as_mut().is_some_and(f) {
            h.sync_tip();
            h.frame(now());
        }
    });
}

impl Host {
    /// The tooltip of the hovered item (a panel can have one per item), shown above the panel after the usual delay.
    fn sync_tip(&mut self) {
        let Some(p) = self.popup.as_ref() else { return };
        let Some((text, along, top)) = p.tip() else { return super::tip::hide() };
        let place = super::tip::Place { side: Side::Bottom, along, edge: top - (8.0 * self.scale).round() as i32, mon: (0, 0, 0, 0) }.on(p.monitor());
        super::tip::show(&text, place, 500, None);
    }
}
