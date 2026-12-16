//! The Dynamic Island on the screen: its windows, its timers and its data (what it looks like is `ui::island`).
//!
//! Two windows, both over everything, never active, not in Alt+Tab: the painted one, which lets every click through, and over
//! the island's shape alone one that shows nothing and catches the mouse. So nothing is resized while the island grows, and
//! what is around it belongs to the window under it.
//!
//! The bar's own second (`tick`) brings the clock, the battery and the volume; the music comes from `now_playing`, which runs
//! only while the island is there. A frame is painted when one of them changed what is shown, on every tick of the screen while
//! the island itself moves, and 20 to 30 times a second while the equalizer or a long title does. Switched off there is nothing
//! of it: no window, no timer, no listener.
use super::*;
use i18n::style::{self, Anim};
use ui::gfx::{self, Gfx};
use ui::island::{Facts, Island, LEAVE_MS, PEEK_MS, Pace, Size, Track, Zone};

/// Posted by `now_playing`: there is a new reading.
const MEDIA: u32 = WM_APP + 30;
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WTS_SESSION_LOCK: usize = 7;
const WTS_SESSION_UNLOCK: usize = 8;
// the timers of the window that catches the mouse
const FRAME: usize = 1;
const LEAVE: usize = 2;
const PEEK: usize = 3;
const DWELL: usize = 4;

/// Where it is: the primary monitor (left, top, width, height), how much of its top a bar takes there, and its scale.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Spot {
    pub mon: (i32, i32, i32, i32),
    pub inset: i32,
    pub scale: f32,
}

impl Spot {
    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    /// The upper left corner of the painted window: the middle of the monitor's top, or of the lower edge of the bar that is there.
    fn corner(&self) -> (i32, i32) {
        (self.mon.0 + (self.mon.2 - self.px(ui::island::WIN.0)) / 2, self.mon.1 + self.inset)
    }
}

struct Host {
    ui: Island,
    gfx: Gfx,
    paint: HWND,
    catch: HWND,
    spot: Spot,
    /// The pointer is over it (an island that was folded under the pointer opens again only when it comes back).
    inside: bool,
    shown: bool,
    locked: bool,
    /// The first reading of the music has come: the next track is a new one.
    heard: bool,
    /// The pause of the FRAME timer, 0 while it does not run.
    every: u32,
    frames: u32,
    /// Where the pointer was when its rest began (the window's pixels): more than 3 px from it starts the wait again.
    rest: (i32, i32),
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Host) -> R) -> Option<R> {
    HOST.with(|h| h.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn now() -> u64 {
    ui::anim::now_ms()
}

/// The next reminder, as (when, what): "Today, 15:30", "Call mom". Shown by the open clock of a PC without a battery.
fn next_reminder() -> Option<(String, String)> {
    crate::reminders::next_today().map(|(time, text)| (tf!("Сегодня, {}", "Today, {}", ja: "今日 {}", pt: "Hoje, {}", zh: "今天 {}", time), text))
}

unsafe fn facts() -> Facts {
    let mut t: SYSTEMTIME = zeroed();
    GetLocalTime(&mut t);
    let pattern = t!("ddd, d MMM", "ddd, d MMM", ja: "M月d日 (ddd)", pt: "ddd, d MMM", zh: "M月d日 ddd");
    let locale = wide(t!("ru-RU", "en-US", ja: "ja-JP", pt: "pt-BR", zh: "zh-CN"));
    let mut b = [0u16; 60];
    let n = windows_sys::Win32::Globalization::GetDateFormatEx(locale.as_ptr(), 0, &t, wide(pattern).as_ptr(), b.as_mut_ptr(), 60, null()).max(1) as usize - 1;
    Facts {
        time: clock_texts().0,
        date: String::from_utf16_lossy(&b[..n]),
        battery: Some(BAT.get()).filter(|b| b.0 >= 0).map(|(pct, ac)| (pct.min(100) as u8, ac)),
        volume: Some(VOL.get()).filter(|v| v.0 >= 0).map(|(pct, muted)| (pct.min(100) as u8, muted)),
        reminder: next_reminder(),
        notch: style::ISLAND_NOTCH.get(),
        thin: style::ISLAND_THIN.get(),
        hidden: full_screen(),
        motion: if desks_slide::may_animate() { style::anim() } else { Anim::Off },
        opacity: style::bar_opacity(),
        keep: style::ISLAND_KEEP.get(),
        max_line: style::island_max() == style::IslandMax::Line && maximized_on_primary(),
    }
}

/// A window with an app button is maximized (and shown) on the primary monitor.
unsafe fn maximized_on_primary() -> bool {
    let Some(p) = bars::monitors().into_iter().find(|m| m.primary) else { return false };
    BTNS.with_borrow(|b| {
        b.iter().flat_map(|b| &b.wins).any(|&w| IsZoomed(w) != 0 && IsIconic(w) == 0 && IsWindowVisible(w) != 0 && MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) as isize == p.id)
    })
}

/// A full-screen program has the primary monitor (as its bar sees it).
fn full_screen() -> bool {
    bars::main_bar().is_some_and(|b| b.fs.get())
}

unsafe fn spot() -> Option<Spot> {
    let m = bars::monitors().into_iter().find(|m| m.primary)?;
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let inset = if GetMonitorInfoW(m.id as HMONITOR, &mut mi) != 0 { mi.rcWork.top - mi.rcMonitor.top } else { 0 };
    Some(Spot { mon: (m.rect.0, m.rect.1, m.w(), m.h()), inset: inset.max(0), scale: m.scale() })
}

/// Once a second, and when a setting changed: the island comes and goes with its switch and shows what is new.
pub(crate) unsafe fn tick() {
    if !style::ISLAND.get() {
        thread_local!(static WAS: Cell<bool> = const { Cell::new(false) });
        if WAS.replace(false) && style::island_max() == style::IslandMax::Room {
            bars::all().iter().for_each(|b| place(b.hwnd)); // the room it took is given back
        }
        return close();
    }
    let Some(at) = spot() else { return };
    // "Make room" beside maximized windows is the bars' work area: they place themselves again when it comes or goes
    thread_local!(static ROOM: Cell<bool> = const { Cell::new(false) });
    let room = style::island_max() == style::IslandMax::Room;
    if ROOM.replace(room) != room {
        bars::all().iter().for_each(|b| place(b.hwnd));
    }
    let f = facts();
    if with(|_| ()).is_none() {
        if !open(at, f) {
            return;
        }
        with(|h| now_playing::start(h.catch as isize, MEDIA));
        return;
    }
    with(|h| {
        h.place(at);
        h.ui.set_facts(f, now());
        h.frame();
    });
}

/// The bar looked at what is full screen: the island follows at once.
pub(crate) unsafe fn fs_changed() {
    if with(|h| h.ui.hidden() != full_screen()) == Some(true) {
        tick();
    }
}

/// Makes the two windows and shows the island.
pub(crate) unsafe fn open(at: Spot, f: Facts) -> bool {
    let Ok(mut gfx) = Gfx::new(at.scale) else { return false };
    gfx.set_layout_budget(ui::SMALL_LAYOUTS);
    let hi = GetModuleHandleW(null());
    let make = |name: &str, proc: WNDPROC, ex: u32| {
        let name = wide(name);
        ui::panel::register_class(hi, &name, proc, true);
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | ex, name.as_ptr(), null(), WS_POPUP, at.mon.0, at.mon.1, 1, 1, null_mut(), null_mut(), hi, null())
    };
    let paint = make("topbar_island", Some(paint_proc), gfx::window_ex_through());
    let catch = make("topbar_island_hit", Some(catch_proc), gfx::window_ex());
    if paint.is_null() || catch.is_null() {
        DestroyWindow(paint);
        DestroyWindow(catch);
        return false;
    }
    gfx::through(whwnd(paint));
    if !gfx::composing() {
        // a layered window of no visible opacity still catches the mouse; a composed one shows nothing by itself
        SetLayeredWindowAttributes(catch, 0, 1, LWA_ALPHA);
    }
    windows_sys::Win32::System::RemoteDesktop::WTSRegisterSessionNotification(catch, 0);
    let h = Host { ui: Island::new(f, now()), gfx, paint, catch, spot: at, inside: false, shown: false, locked: false, heard: false, every: 0, frames: 0, rest: (0, 0) };
    HOST.set(Some(h));
    with(Host::frame);
    true
}

/// Takes the island down with everything it holds.
pub(crate) unsafe fn close() {
    let Some(h) = HOST.with(|h| h.try_borrow_mut().ok().and_then(|mut h| h.take())) else { return };
    now_playing::stop();
    ui::tip::hide();
    pacing::set(h.paint as isize, false);
    windows_sys::Win32::System::RemoteDesktop::WTSUnRegisterSessionNotification(h.catch);
    for w in [h.paint, h.catch] {
        gfx::forget_window(whwnd(w));
        DestroyWindow(w); // its timers go with it
    }
    drop(h);
    gfx::trim();
}

/// Another track, for the self-test; live they come from `now_playing`.
pub(crate) fn play(t: Option<Track>) {
    with(|h| h.track(t));
}

/// What the self-test asks of the island on the screen: `f` with it, then a frame; the frames painted so far and the two windows.
pub(crate) fn probe(f: impl FnOnce(&mut Island, u64)) -> (u32, HWND, HWND) {
    with(|h| {
        f(&mut h.ui, now());
        h.frame();
        (h.frames, h.paint, h.catch)
    })
    .unwrap_or((0, null_mut(), null_mut()))
}

impl Host {
    fn place(&mut self, at: Spot) {
        if self.spot == at {
            return;
        }
        if self.spot.scale != at.scale {
            self.gfx.set_scale(at.scale);
        }
        self.spot = at;
        self.shown = false; // put both windows in their new place
        self.ui.wants(now(), |_| ());
    }

    fn track(&mut self, t: Option<Track>) {
        let new = self.ui.set_track(t, now());
        if new && self.heard && !self.ui.hidden() {
            self.ui.wants(now(), |w| w.peek = true);
            // SAFETY: a timer of our own window.
            unsafe { SetTimer(self.catch, PEEK, PEEK_MS, None) };
        }
        self.heard = true;
        self.frame();
    }

    /// Paints what is due, puts the windows where they belong and asks for the next frame.
    fn frame(&mut self) {
        let t = now();
        let painted = !self.locked && self.ui.frame(&mut self.gfx, t);
        let (alpha, dy) = self.ui.fade(t);
        let s = self.spot;
        let (px, (left, top)) = (|v: f32| s.px(v), s.corner());
        let gone = self.ui.hidden() && alpha <= 0.0;
        if painted && !gone {
            self.frames += 1;
            self.ui.surface().present(whwnd(self.paint), left, top + px(dy), (alpha * 255.0).round() as u8);
            gfx::commit();
        }
        // SAFETY: plain calls on our own windows; none of them activates one.
        unsafe {
            const KEEP: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let show = !gone;
            if self.shown != show {
                self.shown = show;
                if show { SetWindowPos(self.paint, HWND_TOPMOST, 0, 0, 0, 0, KEEP | SWP_SHOWWINDOW) } else { ShowWindow(self.paint, SW_HIDE) };
            }
            // what catches the mouse has the size the island is on its way to
            if self.ui.hidden() {
                ShowWindow(self.catch, SW_HIDE);
                self.inside = false;
            } else {
                let b = self.ui.hit_box();
                let (w, h) = (px(b.w), px(b.h));
                let (notch, r) = (self.ui.facts().notch, px(self.ui.hit_radius()));
                let r = if self.ui.size() == Size::Line { 0 } else { r };
                // the notch's square upper corners: the rounded box reaches over the window's upper edge
                let up = if notch { r } else { 0 };
                let at = (left + px(b.x), top + px(b.y), w, h);
                let mut was: RECT = zeroed();
                GetWindowRect(self.catch, &mut was);
                if (was.left, was.top, was.right - was.left, was.bottom - was.top) != at || IsWindowVisible(self.catch) == 0 {
                    SetWindowPos(self.catch, HWND_TOPMOST, at.0, at.1, at.2, at.3, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
                gfx::shape(whwnd(self.catch), Some(&[gfx::Rgn { x: 0, y: -up, w, h: h + up, r }]));
            }
            // the next frame
            let pace = if self.locked { Pace::Rest } else { self.ui.pace(&mut self.gfx, t) };
            pacing::set(self.paint as isize, pace == Pace::Screen);
            let every = if let Pace::Every(ms) = pace { ms } else { 0 };
            if self.every != every {
                self.every = every;
                if every > 0 { SetTimer(self.catch, FRAME, every, None) } else { KillTimer(self.catch, FRAME) as usize };
            }
        }
    }

    /// The pointer is at `(x, y)` of the window that catches it.
    fn over(&mut self, x: i32, y: i32) {
        let t = now();
        if !self.inside {
            self.inside = true;
            // SAFETY: plain calls on our own window.
            unsafe {
                let mut e = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.catch, dwHoverTime: 0 };
                TrackMouseEvent(&mut e);
                KillTimer(self.catch, LEAVE);
            }
            self.rest_from(x, y);
        } else if (x - self.rest.0).abs() + (y - self.rest.1).abs() > 3 {
            self.rest_from(x, y);
        }
        let b = self.ui.hit_box();
        let z = self.ui.zone(b.x + x as f32 / self.spot.scale, b.y + y as f32 / self.spot.scale);
        if self.ui.point(z, t) {
            self.hint(z);
        }
        self.frame();
    }

    /// The pointer came or moved: it opens the island once it has rested there for a moment (a click opens it at once).
    fn rest_from(&mut self, x: i32, y: i32) {
        self.rest = (x, y);
        if self.ui.size() == Size::Open {
            return;
        }
        let ms = if self.ui.facts().max_line { ui::island::DWELL_LINE_MS } else { ui::island::DWELL_MS };
        // SAFETY: a timer of our own window.
        unsafe { SetTimer(self.catch, DWELL, ms, None) };
    }

}

/// The right click's menu under the island: its settings, "Stay open while playing", and "Fold to a line".
unsafe fn menu(s: Spot) {
        use ui::menu::Item;
        let (mx, top) = (s.mon.0 + s.mon.2 / 2, s.mon.1 + s.inset + s.px(48.0));
        // a menu stands above its "bar": that edge is put where the menu's lower edge and its gap of 8 come
        let bottom = top + s.px(8.0 + 132.0);
        let a = ui::panel::Anchor { side: Side::Bottom, button: (mx - 1, top, mx + 1, top + 1), bar: (s.mon.0, bottom, s.mon.0 + s.mon.2, bottom + 1), screen: (s.mon.2, s.mon.3), origin: (s.mon.0, s.mon.1) };
        let items = vec![
            Item::new("M4 7h10M18 7h2M4 17h4M12 17h8M16 5v4M10 15v4", t!("Настройки острова", "Island settings", ja: "アイランドの設定", pt: "Configurações da ilha", zh: "灵动岛设置")),
            Item::new("M9 18V6l10-2v12M9 18a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0zM19 16a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z", t!("Не сворачивать при музыке", "Stay open while playing", ja: "再生中は開いたまま", pt: "Manter aberta ao tocar", zh: "播放时保持展开")).check(style::ISLAND_KEEP.get()),
            Item::new("M6 12h12", t!("Свернуть в линию", "Fold to a line", ja: "線に折りたたむ", pt: "Recolher em linha", zh: "收起为线")),
        ];
        menus::menu_at(items, 288.0, a, |i| unsafe {
            match i {
                0 => settings::island_settings(),
                1 => {
                    style::ISLAND_KEEP.set(!style::ISLAND_KEEP.get());
                    tick();
                }
                _ => {
                    with(|h| {
                        KillTimer(h.catch, LEAVE);
                        KillTimer(h.catch, PEEK);
                        h.ui.wants(now(), |w| *w = ui::island::Want { folded: true, ..Default::default() });
                        h.frame();
                    });
                }
            }
        });
}

impl Host {
    /// The name of what the pointer is over, under the island.
    fn hint(&self, z: Option<Zone>) {
        let text = match z {
            // not open yet: how it opens
            None if self.ui.size() != Size::Open && self.ui.facts().max_line => t!("Окно развёрнуто, остров свёрнут в линию · задержите курсор или щёлкните, чтобы раскрыть", "A window is maximized, so the island is a line · rest the pointer or click to open it", ja: "ウィンドウが最大化されているため、アイランドは線になっています · カーソルを止めるかクリックで開く", pt: "Uma janela está maximizada, então a ilha virou uma linha · pare o cursor ou clique para abrir", zh: "有窗口已最大化，灵动岛收起为线 · 停住指针或单击以展开"),
            None if self.ui.size() != Size::Open => t!("Задержите курсор или щёлкните, чтобы раскрыть", "Rest the pointer or click to open", ja: "カーソルを止めるかクリックで開く", pt: "Pare o cursor ou clique para abrir", zh: "停住指针或单击以展开"),
            None => return ui::tip::hide(),
            Some(Zone::Prev) => t!("Предыдущий трек", "Previous track", ja: "前の曲", pt: "Faixa anterior", zh: "上一首"),
            Some(Zone::Next) => t!("Следующий трек", "Next track", ja: "次の曲", pt: "Próxima faixa", zh: "下一首"),
            Some(Zone::Play) if self.ui.playing() => t!("Пауза", "Pause", ja: "一時停止", pt: "Pausar", zh: "暂停"),
            Some(Zone::Play) => t!("Играть", "Play", ja: "再生", pt: "Reproduzir", zh: "播放"),
            Some(Zone::Pin) => t!("Закреплён: щёлкните, чтобы отпустить", "Pinned: click to release", ja: "固定中：クリックで解除", pt: "Fixado: clique para soltar", zh: "已固定：单击以取消"),
            Some(Zone::Volume) => t!("Громкость", "Volume", ja: "音量", pt: "Volume", zh: "音量"),
        };
        let (s, b) = (self.spot, self.ui.hit_box());
        // the label keeps its lower edge to the line it is given: 25 px of it and a gap of 8 under the island
        let edge = s.corner().1 + s.px(b.y + b.h + 8.0 + 25.0);
        ui::tip::show(text, ui::tip::Place { side: Side::Bottom, along: s.mon.0 + s.mon.2 / 2, edge, mon: s.mon }, 450, None);
    }
}

unsafe extern "system" fn paint_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == pacing::FRAME {
        if pacing::received(hwnd as isize) {
            with(Host::frame);
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

unsafe extern "system" fn catch_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let at = ((lp & 0xffff) as i16 as i32, (lp >> 16) as i16 as i32);
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_PAINT => _ = ValidateRect(hwnd, null()), // it shows nothing
        WM_TIMER => {
            if wp != FRAME {
                KillTimer(hwnd, wp);
            }
            with(|h| {
                match wp {
                    LEAVE => h.ui.wants(now(), |w| w.hover = false),
                    DWELL => {
                        ui::tip::hide();
                        h.ui.wants(now(), |w| w.hover = true);
                    }
                    PEEK => h.ui.wants(now(), |w| w.peek = false),
                    _ => {}
                }
                h.frame();
            });
        }
        MEDIA => _ = with(|h| h.track(now_playing::now())),
        WM_MOUSEMOVE => _ = with(|h| h.over(at.0, at.1)),
        WM_MOUSELEAVE => {
            with(|h| {
                h.inside = false;
                KillTimer(hwnd, DWELL);
                h.ui.point(None, now());
                h.ui.release(now());
                h.frame();
                SetTimer(hwnd, LEAVE, LEAVE_MS, None);
            });
            ui::tip::hide();
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            with(|h| {
                h.over(at.0, at.1);
                h.ui.press(now());
                h.frame();
            });
        }
        WM_LBUTTONUP => {
            ui::tip::hide();
            with(|h| {
                match h.ui.release(now()) {
                    Some(Some(b)) => {
                        if b == 1 {
                            h.ui.flip(now());
                        }
                        quick::media(b);
                    }
                    Some(None) => h.ui.wants(now(), |w| (w.pin, w.folded) = (!w.pin, false)),
                    None => {}
                }
                h.frame();
            });
        }
        WM_RBUTTONUP => {
            ui::tip::hide();
            with(|h| {
                KillTimer(hwnd, DWELL);
                h.ui.release(now());
                h.frame();
            });
            // after the borrow: the menu's own window comes and goes on this thread
            if let Some(s) = with(|h| h.spot) {
                menu(s);
            }
        }
        WM_WTSSESSION_CHANGE if wp == WTS_SESSION_LOCK || wp == WTS_SESSION_UNLOCK => {
            with(|h| {
                h.locked = wp == WTS_SESSION_LOCK;
                h.frame();
            });
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stands_in_the_middle_of_the_primary_monitor_under_what_is_at_its_top() {
        let at = |mon, inset, scale| Spot { mon, inset, scale }.corner();
        assert_eq!(at((0, 0, 1440, 900), 0, 1.0), (720 - 234, 0)); // the bar is at the bottom or at a side
        assert_eq!(at((0, 0, 1440, 900), 56, 1.0), (720 - 234, 56)); // a bar at the top: the island keeps its distance to that
        assert_eq!(at((0, 0, 2560, 1440), 0, 1.5), (1280 - 351, 0));
        assert_eq!(at((-1920, 200, 1920, 1080), 0, 1.0), (-960 - 234, 200));
    }
}
