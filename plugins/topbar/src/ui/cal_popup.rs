//! The calendar panel (the clock on the bar): the big clock and the date, a month card (title, "Today", arrows, a week from
//! Monday, six rows of days with today in the accent circle, the picked day in a ring and a dot on days with reminders) and the
//! card of the picked day's reminders (`reminders`): the list, and a line where one is typed («15:30 call mom»). Dense glass, radius 22, `qsIn` from the bottom right corner, 380 px wide, against the right edge of the screen.
//! Above it, 10 px apart on a glass of its own, stands the notification centre ([`super::notice::Centre`]); the two are one
//! window (the column of the mockup) whose box is both cards.
//!
//! The month changes at once, like in the mockup (it animates nothing but the hover and the fill of the day circles). The
//! names of days and months and the clock come from Windows' own locale; the panel's own words from the interface language.

use super::anim::EASE;
use super::gfx::{Align, Canvas, Font, Gfx, Rect, Rgba};
use super::notice::Centre;
use super::panel::{Along, Button, Content, Cx, Dir, Entry, Frame, Id, Look, Mods, Origin, Place, Shadow};
use crate::alarms::days_from_civil;
use crate::reminders::{self, MAX_TEXT, Reminder, State};
use winrust_common::style::{Side, pal};
use winrust_ui::widgets::field::{self, FieldStyle};
use winrust_ui::widgets::field_model::{Clip, Ev, TextField};

const W: f32 = 380.0;
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
const COL: f32 = 48.0;
const CELL: f32 = 34.0;
const CLOCK_H: f32 = 34.0;
const HEAD_H: f32 = 8.0 + CLOCK_H + 2.0 + 17.0 + 6.0;
const CARD_Y: f32 = PAD + HEAD_H + GAP;
const CARD_H: f32 = 10.0 + 32.0 + 6.0 + 26.0 + 2.0 + 6.0 * CELL + 5.0 * 2.0 + 12.0;
/// The selected day's subscribed iCal agenda, above the original reminders card.
const EV_Y: f32 = CARD_Y + CARD_H + GAP;
const EV_H: f32 = 58.0;
/// The original reminders card follows the iCal agenda.
const REM_Y: f32 = EV_Y + EV_H + GAP;
const REM_HEAD: f32 = 12.0 + 16.0 + 8.0;
const ROW_H: f32 = 36.0;
const LIST_MAX: f32 = 4.0 * ROW_H;
const LINE_H: f32 = 40.0;
const ERR_H: f32 = 8.0 + 15.0;
const KEYS_H: f32 = 8.0 + 20.0;
/// The calendar's height without a list and without anything under the line.
const H: f32 = REM_Y + REM_HEAD + LINE_H + 12.0 + PAD;

/// Ids from here on belong to the notification centre.
const CENTRE: i32 = 1000;
/// The gap between the two cards of the column.
const COLUMN_GAP: f32 = 10.0;
const TODAY: i32 = 50;
const PREV: i32 = 51;
const NEXT: i32 = 52;
const MANAGE: i32 = 53;
fn manage_rect() -> Rect { Rect::new(W - PAD - 74.0, EV_Y + 3.0, 64.0, 19.0) }
const CHIP: i32 = 60;
const FIELD: i32 = 61;
const ADD: i32 = 63; // 62 is the field's own
/// From here on two for each reminder, by its id: the row and its cross (above every key of the notification centre).
const ROW: i32 = 1 << 30;
/// The shortest the notification centre gets: its header.
const CENTRE_MIN: f32 = 52.0;

const INK: Rgba = Rgba::css(236, 238, 244, 1.0);
const DIM: Rgba = Rgba::css(163, 169, 184, 1.0);
const WEEKEND: Rgba = Rgba::css(138, 144, 162, 1.0);
const OTHER_MONTH: Rgba = Rgba::css(111, 116, 134, 1.0);
const DANGER: Rgba = Rgba::pair(0xff8a8f, 0xc8333a);
/// Text on an accent fill (the design's `onA`): ink on the dark style, white on the light one.
const ON_ACCENT: Rgba = Rgba::pair(0x0b1220, 0xffffff);

const CHEVRON_LEFT: &str = "M15 6l-6 6 6 6";
const CHEVRON_RIGHT: &str = "M9 6l6 6-6 6";
const CROSS: &str = "M6 6l12 12M18 6L6 18";
const PLUS: &str = "M12 5v14M5 12h14";
const TICK: &str = "M5 12.5l4.5 4.5L19 7.5";
const WARN: &str = "M12 8v5M12 16.5h.01M10.3 3.9L2.5 17.5a2 2 0 0 0 1.7 3h15.6a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z";

/// A calendar day.
pub type Date = (i32, i32, i32);

/// One occurrence, already normalized to the user's local date and time.
struct AgendaEvent {
    date: Date,
    time: String,
    title: String,
}

fn parse_agenda(text: &str) -> Vec<AgendaEvent> {
    let mut events = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines().take(10000) {
        let mut fields = line.splitn(3, '\t');
        let (Some(date), Some(time), Some(title)) = (fields.next(), fields.next(), fields.next()) else { continue };
        let mut parts = date.split('-').map(str::parse::<i32>);
        let (Some(Ok(y)), Some(Ok(m)), Some(Ok(d)), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { continue };
        if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=days_in(y, m)).contains(&d) { continue; }
        let title: String = title.chars().filter(|c| !c.is_control()).take(180).collect();
        if title.trim().is_empty() { continue; }
        let time: String = time.chars().filter(|c| !c.is_control()).take(20).collect();
        events.push(AgendaEvent { date: (y, m, d), time, title });
    }
    events.sort_by(|a, b| a.date.cmp(&b.date).then(a.time.cmp(&b.time)));
    events
}

fn read_agenda() -> Result<Vec<AgendaEvent>, ()> {
    use std::io::Read;
    let path = std::path::PathBuf::from(std::env::var_os("APPDATA").ok_or(())?).join("WinRust").join("calendar-events.tsv");
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(()),
    };
    let mut text = String::new();
    file.take(1_048_577).read_to_string(&mut text).map_err(|_| ())?;
    if text.len() > 1_048_576 { return Err(()); }
    Ok(parse_agenda(&text))
}

/// What the clock says now: today's date and the time as Windows writes it.
pub struct Now {
    pub date: Date,
    pub time: String,
    /// The minute of the day.
    pub min: i32,
    /// The clock of the notifications (`GetTickCount64`), ms.
    pub tick: u64,
}

/// Days in month `m` (1..=12) of year `y`.
fn days_in(y: i32, m: i32) -> i32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Day of the week, Monday = 0.
fn weekday((y, m, d): Date) -> i32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    ((y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + d) % 7 + 6) % 7
}

/// The month `n` months from `(y, m)`.
fn shift(y: i32, m: i32, n: i32) -> (i32, i32) {
    let i = y * 12 + (m - 1) + n;
    (i.div_euclid(12), i.rem_euclid(12) + 1)
}

/// The day in cell `i` (0..42) of the month `(y, m)`'s grid: a week from Monday, the neighbours' days around the month.
fn cell((y, m): (i32, i32), i: i32) -> Date {
    let off = i - weekday((y, m, 1));
    let dim = days_in(y, m);
    if off < 0 {
        let (py, pm) = shift(y, m, -1);
        (py, pm, days_in(py, pm) + off + 1)
    } else if off >= dim {
        let (ny, nm) = shift(y, m, 1);
        (ny, nm, off - dim + 1)
    } else {
        (y, m, off + 1)
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Windows' locale

mod locale {
    use super::Date;
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::Globalization::{GetDateFormatEx, GetLocaleInfoEx, GetTimeFormatEx};
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    const DATE_YEARMONTH: u32 = 8;
    const TIME_NOSECONDS: u32 = 2;
    const LOCALE_SMONTHDAY: u32 = 0x78;

    fn text(f: impl FnOnce(*mut u16, i32) -> i32) -> String {
        let mut b = [0u16; 96];
        let n = f(b.as_mut_ptr(), b.len() as i32);
        String::from_utf16_lossy(&b[..(n.max(1) as usize - 1).min(b.len())])
    }

    use winrust_common::wide;

    fn st((y, m, d): Date) -> SYSTEMTIME {
        SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDayOfWeek: 0, wDay: d as u16, wHour: 0, wMinute: 0, wSecond: 0, wMilliseconds: 0 }
    }

    /// The date written by `pattern` in the user's locale (`None`: the format `flags` asks for).
    fn date(d: Date, flags: u32, pattern: Option<&str>) -> String {
        let (t, p) = (st(d), pattern.map(wide));
        // SAFETY: a null locale name is the user's default; `t` and `p` outlive the call and the buffer is the one given.
        text(|b, n| unsafe { GetDateFormatEx(std::ptr::null(), flags, &t, p.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()), b, n, std::ptr::null()) })
    }

    fn capital(s: String) -> String {
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
    }

    /// "November 2026".
    pub fn month_title((y, m): (i32, i32)) -> String {
        capital(date((y, m, 1), DATE_YEARMONTH, None))
    }

    /// "Thursday, November 26": the weekday and the locale's month and day ("26 ноября", "11月26日 木曜日").
    pub fn day_title(d: Date) -> String {
        // SAFETY: a null locale name is the user's default; the buffer is the one given.
        let md = text(|b, n| unsafe { GetLocaleInfoEx(std::ptr::null(), LOCALE_SMONTHDAY, b, n) });
        let md = if md.is_empty() { "MMMM d".to_string() } else { md };
        let pattern = if md.contains('月') { format!("{md} dddd") } else { format!("dddd, {md}") };
        capital(date(d, 0, Some(&pattern)))
    }

    /// "November 26", "26 ноября", "11月26日".
    pub fn month_day(d: Date) -> String {
        // SAFETY: a null locale name is the user's default; the buffer is the one given.
        let md = text(|b, n| unsafe { GetLocaleInfoEx(std::ptr::null(), LOCALE_SMONTHDAY, b, n) });
        date(d, 0, Some(if md.is_empty() { "MMMM d" } else { &md }))
    }

    /// Two letters of a weekday's short name, Monday first: "Mo", "Пн", "月".
    pub fn weekdays() -> [String; 7] {
        // 2024-01-01 was a Monday
        std::array::from_fn(|i| capital(date((2024, 1, 1 + i as i32), 0, Some("ddd"))).chars().take(2).collect())
    }

    /// The time as the bar writes it (the user's format, no seconds).
    pub fn clock(h: u16, m: u16) -> String {
        let t = SYSTEMTIME { wYear: 2000, wMonth: 1, wDayOfWeek: 0, wDay: 1, wHour: h, wMinute: m, wSecond: 0, wMilliseconds: 0 };
        // SAFETY: a null locale name is the user's default; the buffer is the one given.
        text(|b, n| unsafe { GetTimeFormatEx(std::ptr::null(), TIME_NOSECONDS, &t, std::ptr::null(), b, n) })
    }

    /// Today's date and the time now.
    pub fn now() -> super::Now {
        let mut t = SYSTEMTIME { wYear: 0, wMonth: 0, wDayOfWeek: 0, wDay: 0, wHour: 0, wMinute: 0, wSecond: 0, wMilliseconds: 0 };
        // SAFETY: fills a local.
        unsafe { GetLocalTime(&mut t) };
        // SAFETY: a plain clock read.
        let tick = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
        super::Now { date: (i32::from(t.wYear), i32::from(t.wMonth), i32::from(t.wDay)), time: clock(t.wHour, t.wMinute), min: i32::from(t.wHour) * 60 + i32::from(t.wMinute), tick }
    }
}

/// A day without its weekday, as the user's locale writes it (the card of a reminder missed on another day).
pub(crate) fn month_day((y, m, d): (i64, i64, i64)) -> String {
    locale::month_day((y as i32, m as i32, d as i32))
}

/// The clock and the date from the machine.
#[must_use]
pub fn system_now() -> Now {
    locale::now()
}

// ---------------------------------------------------------------------------------------------------------------------

/// A date as the reminders count days.
fn day_no((y, m, d): Date) -> i64 {
    days_from_civil(i64::from(y), i64::from(m), i64::from(d))
}

/// The clipboard of the field: the panels' host does not carry out `Cx`'s clipboard requests, so it is used directly.
struct PanelClip;

impl Clip for PanelClip {
    fn get(&mut self) -> Option<String> {
        winrust_ui::window::clipboard_text(super::panel::hwnd() as _)
    }
    fn set(&mut self, text: &str) {
        winrust_ui::window::set_clipboard_text(super::panel::hwnd() as _, text);
    }
}

/// Alt is down: with Ctrl that is AltGr, and the key is a letter (ą, €), not a shortcut.
fn alt_down() -> bool {
    // SAFETY: reading the keyboard state.
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x12) < 0 }
}

pub struct CalPanel {
    now: fn() -> Now,
    side: Side,
    /// The month on show.
    view: (i32, i32),
    /// The picked day.
    sel: Date,
    weekdays: [String; 7],
    /// Titles are asked from Windows once per month and day, not once per frame.
    title: Option<((i32, i32), String)>,
    day: Option<(Date, String)>,
    /// How wide the "Today" button is in the current language.
    today_w: f32,
    centre: Centre,
    /// Height of the centre's card, and where the calendar's card begins.
    centre_h: f32,
    /// Height of the calendar's card, and of the part of the list that shows.
    h: f32,
    list_h: f32,
    /// The room the whole column has.
    room: f32,
    /// The picked day's reminders, and the days that have any; read before every frame.
    rows: Vec<Reminder>,
    marked: std::collections::HashSet<i64>,
    /// How far the list is scrolled (the arrow keys move it too, and `nav` only looks).
    scroll: std::cell::Cell<f32>,
    /// The line that is typed, and whether the keys go to it.
    tf: TextField,
    focus: bool,
    /// Where the pointer went down in the field: a drag selects once it has moved from there.
    press_x: Option<f32>,
    /// The time set with the chip (minutes); `None`: the usual one for the day. A typed time wins over it.
    set_min: Option<i32>,
    /// The reminder being changed.
    edit: Option<u32>,
    err: Option<&'static str>,
    /// How wide the chip with the time is.
    chip_w: f32,
    /// The time of the last frame, for what a click needs to know.
    t: u64,
    agenda: Vec<AgendaEvent>,
    agenda_checked: Option<u64>,
    agenda_error: bool,
    agenda_offset: usize,
}

impl CalPanel {
    /// `room` is the height the whole column may take: the notification centre gives way to the calendar.
    #[must_use]
    pub fn new(now: fn() -> Now, side: Side, room: f32) -> Self {
        let today = now().date;
        let mut me = Self {
            now,
            side,
            view: (today.0, today.1),
            sel: today,
            weekdays: locale::weekdays(),
            title: None,
            day: None,
            today_w: 56.0,
            centre: Centre::new(room - COLUMN_GAP - H),
            centre_h: 0.0,
            h: H,
            list_h: 0.0,
            room,
            rows: Vec::new(),
            marked: std::collections::HashSet::new(),
            scroll: std::cell::Cell::new(0.0),
            tf: TextField::new(),
            focus: false,
            press_x: None,
            set_min: None,
            edit: None,
            err: None,
            chip_w: 52.0,
            t: 0,
            agenda: Vec::new(),
            agenda_checked: None,
            agenda_error: false,
            agenda_offset: 0,
        };
        me.t = (me.now)().tick;
        me
    }

    /// The month on show and the picked day (for tests and the renderer).
    #[must_use]
    pub fn pick(mut self, view: (i32, i32), sel: Date) -> Self {
        self.view = view;
        self.sel = sel;
        self
    }

    /// One of the mockup's states of the reminders' card, for the renderer: `done`, `typing`, `past`, `edit`.
    #[must_use]
    pub fn in_state(mut self, state: &str) -> Self {
        self.read();
        match state {
            "typing" => {
                field::text(&mut self.tf, "18:15 Book the dentist", self.t);
                self.focus = true;
            }
            "past" => {
                self.tf.set_text("02:30 Take out the trash");
                self.focus = true;
                self.save();
            }
            "edit" => {
                if let Some(id) = self.rows.get(1).map(|r| r.id) {
                    self.start_edit(id);
                }
            }
            "done" => {
                if let Some(id) = self.rows.first().map(|r| r.id) {
                    reminders::with(|b| b.answer(id, None));
                }
            }
            _ => {}
        }
        self
    }

    fn day_rect(i: i32) -> Rect {
        let (col, row) = ((i % 7) as f32, (i / 7) as f32);
        Rect::new(PAD + 10.0 + col * COL + (COL - CELL) / 2.0, CARD_Y + 10.0 + 32.0 + 6.0 + 26.0 + 2.0 + row * (CELL + 2.0), CELL, CELL)
    }

    /// The buttons of the month card's header, from the right: next, previous (32 each, 2 apart), "Today".
    fn button(&self, id: i32) -> Rect {
        let right = PAD + 10.0 + 336.0 - 2.0;
        let y = CARD_Y + 10.0;
        match id {
            NEXT => Rect::new(right - 32.0, y, 32.0, 32.0),
            PREV => Rect::new(right - 66.0, y, 32.0, 32.0),
            _ => Rect::new(right - 68.0 - self.today_w, y, self.today_w, 32.0),
        }
    }
}

impl Content for CalPanel {
    fn id(&self) -> Id {
        Id::Cal
    }

    fn look(&self) -> Look {
        Look::dense(22.0, Shadow { dy: 30.0, blur: 80.0, color: Rgba::css(4, 6, 20, 0.65) })
    }

    fn entry(&self) -> Entry {
        Entry { origin: if self.side == Side::Bottom { Origin::Frac(1.0, 1.0) } else { Origin::Button }, ..Entry::pop() }
    }

    fn place(&self) -> Place {
        Place { along: Along::ScreenEnd, ..Place::default() }
    }

    fn size(&mut self, g: &mut Gfx) -> (f32, f32) {
        let now = (self.now)().tick;
        self.lay_out(g, now)
    }

    fn max_size(&mut self, _g: &mut Gfx) -> Option<(f32, f32)> {
        Some((W, self.room))
    }

    /// The column's height follows the notification centre's and the picked day's list.
    fn resized(&mut self, g: &mut Gfx, now: u64) -> Option<(f32, f32)> {
        self.t = now;
        let before = (self.centre_h, self.h);
        let size = self.lay_out(g, now);
        ((self.centre_h - before.0).abs() > 0.01 || (self.h - before.1).abs() > 0.01).then_some(size)
    }

    fn cards(&self) -> Vec<Rect> {
        vec![Rect::new(0.0, 0.0, W, self.centre_h), Rect::new(0.0, self.centre_h + COLUMN_GAP, W, self.h)]
    }

    fn pulse(&self) -> u32 {
        if self.typing() { 500 } else { 1000 }
    }

    fn animating(&self, now: u64) -> bool {
        self.centre.animating(now)
    }

    fn typing(&self) -> bool {
        self.focus || self.centre.typing()
    }

    fn text(&mut self, ch: char, _cx: &mut Cx) {
        if !self.focus {
            self.centre.text(ch);
        } else if !ch.is_control() {
            field::text(&mut self.tf, ch.encode_utf8(&mut [0; 4]), self.t);
            self.edited();
        }
    }

    /// The field's keys. Up, Down and Tab leave the field for the list and the days.
    fn key(&mut self, vk: u32, cx: &mut Cx) -> bool {
        if !self.focus {
            return false;
        }
        match self.tf.key(vk, cx.mods, alt_down(), self.t, &mut PanelClip) {
            Ev::Enter => self.save(),
            Ev::Esc => return false,
            Ev::Edited => self.edited(),
            Ev::Used | Ev::Moved => {}
            Ev::Ignored => {
                self.focus = !matches!(vk, 0x09 | 0x26 | 0x28);
                return self.focus;
            }
        }
        true
    }

    /// The first Esc clears the line (and leaves the edit), the next one closes the panel.
    fn escape(&mut self) -> bool {
        if self.centre.escape() {
            return true;
        }
        let busy = !self.tf.text.is_empty() || self.edit.is_some();
        if busy {
            self.clear_line();
        }
        busy
    }

    fn enter(&mut self, hover: Option<i32>, _mods: Mods, cx: &mut Cx) {
        if self.centre.typing() {
            self.centre.enter(self.t, cx);
        } else if let Some(id) = hover {
            self.click(id, Button::Left, cx);
        }
    }

    fn wheel(&mut self, x: f32, y: f32, up: bool) {
        if y < self.centre_h {
            self.centre.wheel(up);
            return;
        }
        let y = y - self.centre_h - COLUMN_GAP;
        if Rect::new(PAD, EV_Y, W - 2.0 * PAD, EV_H).contains(x, y) {
            let max = self.agenda.iter().filter(|e| e.date == self.sel).count().saturating_sub(2);
            self.agenda_offset = if up { self.agenda_offset.saturating_sub(1) } else { self.agenda_offset.saturating_add(1).min(max) };
        } else if self.chip().contains(x, y) {
            self.bump(if up { 15 } else { -15 });
        } else if self.list().contains(x, y) {
            self.scroll_to(self.scroll.get() + if up { -ROW_H } else { ROW_H });
        }
    }

    fn tip(&self, id: i32) -> Option<(String, Rect)> {
        if !Self::of_centre(id) {
            return self.tip_calendar(id).map(|(s, r)| (s.to_string(), r.shift(0.0, self.centre_h + COLUMN_GAP)));
        }
        self.centre.tip(id - CENTRE)
    }

    fn tip_at_item(&self, id: i32) -> bool {
        !Self::of_centre(id)
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let now = f.now;
        let hover = f.hover.filter(|&h| Self::of_centre(h)).map(|h| h - CENTRE);
        // the panels name no items; the field does, and where its caret is
        f.mo.hits.clear();
        f.mo.hits.focus = self.focus.then_some(FIELD);
        f.mo.active = true;
        self.centre.draw(c, f, hover, now);
        let top = self.centre_h + COLUMN_GAP;
        c.transformed(0.0, 0.0, 1.0, 0.0, top, |c| self.draw_calendar(c, f));
        f.mo.hits.caret = f.mo.hits.caret.map(|r| r.shift(0.0, top));
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        if y < self.centre_h {
            return self.centre.hit(x, y).map(|i| i + CENTRE);
        }
        self.hit_calendar(x, y - self.centre_h - COLUMN_GAP)
    }

    fn click(&mut self, id: i32, b: Button, cx: &mut Cx) {
        if Self::of_centre(id) {
            self.focus = false;
            self.centre.click(id - CENTRE, b, self.t, cx);
        } else {
            self.click_calendar(id, b, cx);
        }
    }

    fn drag(&mut self, id: i32, x: f32, _y: f32) {
        if id == FIELD && self.press_x.is_some_and(|p| (p - x).abs() > 3.0) {
            self.press_x = Some(f32::MIN); // from now on every move counts
            self.tf.mouse_drag(x, self.t);
        }
    }

    fn release(&mut self, id: i32) {
        if id == FIELD {
            self.press_x = None;
            self.tf.mouse_up();
        }
    }

    fn nav(&self, from: Option<i32>, dir: Dir) -> Option<i32> {
        self.nav_calendar(from, dir)
    }
}

impl CalPanel {
    /// Lays both cards out and returns the column's box: the calendar is as tall as the day's reminders need, the centre has what is
    /// left. On a screen too short for both the list shows fewer rows.
    fn lay_out(&mut self, g: &mut Gfx, now: u64) -> (f32, f32) {
        self.read();
        let fixed = H + if self.err.is_some() { ERR_H } else if self.edit.is_some() { KEYS_H } else { 0.0 };
        let spare = (self.room - COLUMN_GAP - CENTRE_MIN - fixed - 8.0).max(ROW_H);
        self.list_h = (self.rows.len() as f32 * ROW_H).min(LIST_MAX).min(spare);
        self.h = fixed + if self.rows.is_empty() { 0.0 } else { self.list_h + 8.0 };
        self.scroll_to(self.scroll.get());
        self.centre.set_room(self.room - COLUMN_GAP - self.h);
        self.centre_h = self.centre.relayout(g, now);
        (W, self.centre_h + COLUMN_GAP + self.h)
    }

    /// The reminders as the store has them now (one may have rung since the last frame).
    fn read(&mut self) {
        let day = day_no(self.sel);
        (self.rows, self.marked) = reminders::with(|b| (b.on(day), b.items.iter().map(|r| r.day).collect()));
    }

    const fn of_centre(id: i32) -> bool {
        id >= CENTRE && id < ROW
    }

    // -- the picked day's reminders

    fn list(&self) -> Rect {
        Rect::new(PAD + 8.0, REM_Y + REM_HEAD, W - 2.0 * PAD - 16.0, self.list_h)
    }

    fn scroll_to(&self, y: f32) {
        self.scroll.set(y.min(self.rows.len() as f32 * ROW_H - self.list_h).max(0.0));
    }

    /// Row `i` of the list and its cross; a list that scrolls leaves its bar 8 px.
    fn row(&self, i: usize) -> (Rect, Rect) {
        let l = self.list();
        let w = if self.rows.len() as f32 * ROW_H > self.list_h + 0.5 { l.w - 8.0 } else { l.w };
        let r = Rect::new(l.x, l.y + i as f32 * ROW_H - self.scroll.get(), w, ROW_H);
        (r, Rect::new(r.x + r.w - 4.0 - 28.0, r.y + 4.0, 28.0, 28.0))
    }

    fn line(&self) -> Rect {
        let y = REM_Y + REM_HEAD + if self.rows.is_empty() { 0.0 } else { self.list_h + 8.0 };
        Rect::new(PAD + 12.0, y, W - 2.0 * PAD - 24.0, LINE_H)
    }

    fn chip(&self) -> Rect {
        let l = self.line();
        Rect::new(l.x + 4.0, l.y + 4.0, self.chip_w, 32.0)
    }

    fn add_button(&self) -> Rect {
        let l = self.line();
        Rect::new(l.x + l.w - 4.0 - 32.0, l.y + 4.0, 32.0, 32.0)
    }

    fn field_rect(&self) -> Rect {
        let (l, c, a) = (self.line(), self.chip(), self.add_button());
        Rect::new(c.x + c.w + 8.0, l.y, a.x - 8.0 - (c.x + c.w + 8.0), l.h)
    }

    /// The time the line stands for (typed, else set with the chip, else the day's usual one) and whether it has passed.
    fn time(&self) -> (i32, bool) {
        let now = (self.now)();
        let min = reminders::parse(&self.tf.text).0.or(self.set_min).unwrap_or_else(|| reminders::default_min(self.sel == now.date, now.min));
        (min, (self.sel, min) <= (now.date, now.min))
    }

    /// The chip: a click adds a quarter of an hour, the wheel goes both ways. A typed time moves to the chip.
    fn bump(&mut self, by: i32) {
        self.set_min = Some((self.time().0 + by).rem_euclid(1440));
        if let (Some(_), text) = reminders::parse(&self.tf.text) {
            let text = text.to_string();
            self.tf.set_text(&text);
        }
        self.err = None;
    }

    /// The line was changed: no more than fits in a reminder (what is over goes from where the caret is), and the error goes.
    fn edited(&mut self) {
        while reminders::parse(&self.tf.text).1.chars().count() > MAX_TEXT && self.tf.caret > 0 {
            self.tf.backspace();
        }
        self.err = None;
    }

    fn clear_line(&mut self) {
        self.tf.set_text("");
        (self.err, self.edit, self.set_min) = (None, None, None);
    }

    fn start_edit(&mut self, id: u32) {
        let Some(r) = self.rows.iter().find(|r| r.id == id) else { return };
        self.tf.set_text(&format!("{} {}", reminders::hhmm(r.min), r.text));
        field::text(&mut self.tf, "", self.t); // the caret starts visible
        (self.err, self.edit, self.set_min, self.focus) = (None, Some(id), None, true);
    }

    /// Enter, the plus, the tick: the line becomes a reminder, or says why it does not.
    fn save(&mut self) {
        let (min, past) = self.time();
        let text = reminders::parse(&self.tf.text).1.to_string();
        if text.is_empty() {
            self.err = Some(t!("Напишите, о чём напомнить", "Type what to remind you about", ja: "内容を入力してください", pt: "Escreva o lembrete", zh: "请输入提醒内容"));
        } else if past {
            self.err = Some(t!("Это время уже прошло: выберите позже", "That time has already passed: pick a later one", ja: "その時刻は過ぎています。後の時刻を選んでください", pt: "Esse horário já passou: escolha um mais tarde", zh: "该时间已过，请选择更晚的时间"));
        } else {
            reminders::set(self.edit, day_no(self.sel), min, &text);
            self.clear_line();
            // a list that scrolls shows the new one
            self.read();
            if let Some(i) = self.rows.iter().position(|r| r.min == min && r.text == text) {
                self.show_row(i);
            }
        }
    }

    fn show_row(&self, i: usize) {
        let (y, s) = (i as f32 * ROW_H, self.scroll.get());
        self.scroll_to(s.clamp((y + ROW_H - self.list_h).min(y), y));
    }

    fn draw_reminders(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, today: bool) {
        let card = Rect::new(PAD, REM_Y, W - 2.0 * PAD, self.h - PAD - REM_Y);
        c.fill(card, 16.0, Rgba::white(0.07));
        let name = if today { t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天").to_string() } else { locale::day_title(self.sel) };
        let count = count_text(self.rows.len());
        let small = Font::new(12.0, 400);
        let cw = c.measure(&count, small).ceil();
        let head = Rect::new(card.x + 16.0, card.y + 12.0, card.w - 32.0, 16.0);
        c.text_fit(&name, Rect::new(head.x, head.y, head.w - cw - 12.0, head.h), Font::new(13.0, 500), INK, Align::Start);
        c.text(&count, head, small, DIM, Align::End);
        self.draw_list(c, f);

        // the line: the chip with the time, the field, the button
        let accent = Rgba::colorref(pal().accent);
        let (min, past) = self.time();
        let num = Font::new(13.0, 500).tabular();
        let label = reminders::hhmm(min);
        self.chip_w = c.measure(&label, num).ceil() + 16.0;
        let (line, chip, add) = (self.line(), self.chip(), self.add_button());
        c.fill(line, 10.0, Rgba::white(0.06));
        c.ring(line, 10.0, 1.0, Rgba::white(0.07));
        let lit = f.tween(FIELD, 4, f32::from(self.focus || self.err.is_some()), 160, EASE);
        c.ring(line, 10.0, 1.5, if self.err.is_some() { DANGER } else { accent }.fade(lit));
        let hot = f.hover(CHIP, 140, EASE);
        c.fill(chip, 6.0, Rgba::white(0.08 + 0.06 * hot));
        c.text(&label, chip, num, if past { DANGER } else { INK }, Align::Center);
        let fr = self.field_rect();
        if self.tf.text.is_empty() {
            let hint = t!("15:30 позвонить маме", "15:30 call mom", ja: "15:30 母に電話", pt: "15:30 ligar para a mãe", zh: "15:30 给妈妈打电话");
            c.text_fit(hint, fr, Font::new(13.0, 400), OTHER_MONTH, Align::Start);
        }
        field::field_with(c, f, FIELD, fr, &mut self.tf, "", &FieldStyle { bare: true, pad: 0.0, ..FieldStyle::INPUT });
        // `filter: brightness(1.12)` under the pointer, `scale(.92)` while it is held
        let (hot, down) = (f.hover(ADD, 140, EASE), f.tween(ADD, 1, f32::from(f.press == Some(ADD)), 120, EASE));
        let ready = f.tween(ADD, 2, if reminders::parse(&self.tf.text).1.is_empty() { 0.45 } else { 1.0 }, 160, EASE);
        c.faded(ready, |c| {
            c.transformed(add.cx(), add.cy(), 1.0 - 0.08 * down, 0.0, 0.0, |c| {
                c.fill(add, 6.0, accent.accent_fill().mix(Rgba::pure_white(1.0), 0.12 * hot));
                c.icon(if self.edit.is_some() { TICK } else { PLUS }, (add.cx(), add.cy()), 15.0, 2.4, ON_ACCENT, 0.0);
            });
        });

        // what stands under it
        let (mut x, y) = (card.x + 16.0, line.y + line.h + 8.0);
        if let Some(e) = self.err {
            c.icon(WARN, (x + 6.5, y + 7.5), 13.0, 2.2, DANGER, 0.0);
            c.text_fit(e, Rect::new(x + 21.0, y, card.w - 32.0 - 21.0, 15.0), small, DANGER, Align::Start);
        } else if self.edit.is_some() {
            let words = [
                ("Enter", t!("сохранить", "save", ja: "保存", pt: "salvar", zh: "保存")),
                ("Esc", t!("отменить правку", "cancel the edit", ja: "キャンセル", pt: "cancelar", zh: "取消")),
            ];
            for (key, what) in words {
                let kf = Font::new(11.0, 500);
                let k = Rect::new(x, y, c.measure(key, kf).ceil() + 12.0, 20.0);
                c.fill(k, 5.0, Rgba::white(0.08));
                c.ring(k, 5.0, 1.0, Rgba::white(0.08));
                c.text(key, k, kf, DIM, Align::Center);
                let w = c.measure(what, small).ceil();
                c.text(what, Rect::new(k.x + k.w + 6.0, y, w, 20.0), small, WEEKEND, Align::Start);
                x = k.x + k.w + 6.0 + w + 18.0;
            }
        }
    }

    fn draw_list(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        if self.rows.is_empty() {
            return;
        }
        let list = self.list();
        c.clipped(list, |c| {
            for (i, r) in self.rows.iter().enumerate() {
                let (row, cross) = self.row(i);
                if row.y + row.h <= list.y || row.y >= list.y + list.h {
                    continue;
                }
                let id = ROW + 2 * r.id as i32;
                let (over, edited) = (f.hover == Some(id) || f.hover == Some(id + 1), self.edit == Some(r.id));
                let hot = f.tween(id, 0, f32::from(over || edited), 140, EASE);
                let show = f.tween(id, 1, f32::from(over), 140, EASE);
                let red = f.hover(id + 1, 140, EASE);
                c.fill(row, 8.0, Rgba::white(0.07 * hot));
                if edited {
                    c.ring(row, 8.0, 1.0, Rgba::colorref(pal().accent).alpha(0.5));
                }
                let done = r.state == State::Done;
                c.text(&reminders::hhmm(r.min), Rect::new(row.x + 8.0, row.y, 40.0, row.h), Font::new(13.0, 500).tabular(), if done { WEEKEND } else { DIM }, Align::Start);
                let (tr, tf, ink) = (Rect::new(row.x + 60.0, row.y, cross.x - row.x - 60.0, row.h), Font::new(13.0, 400), if done { WEEKEND } else { INK });
                c.text_fit(&r.text, tr, tf, ink, Align::Start);
                if done {
                    let w = c.measure(&r.text, tf).min(tr.w);
                    c.fill(Rect::new(tr.x, tr.cy() + 0.5, w, 1.0), 0.0, ink);
                }
                c.fill(cross, 8.0, Rgba::css(229, 72, 77, 0.16 * red));
                c.icon(CROSS, (cross.cx(), cross.cy()), 14.0, 2.0, WEEKEND.mix(DANGER, red).fade(show), 0.0);
            }
        });
        super::file_menu::scrollbar(c, list, self.scroll.get(), self.rows.len() as f32 * ROW_H);
    }

    /// The row a control belongs to, and whether it is its cross.
    fn of_row(&self, id: i32) -> Option<(usize, bool)> {
        let n = id.checked_sub(ROW).filter(|&n| n >= 0)?;
        Some((self.rows.iter().position(|r| r.id as i32 == n / 2)?, n % 2 == 1))
    }

    fn tip_calendar(&self, id: i32) -> Option<(&'static str, Rect)> {
        Some(match id {
            CHIP => (t!("Время: щёлкните (+15 мин) или прокрутите колесом", "Time: click (+15 min) or scroll the wheel", ja: "時刻: クリック (+15分) またはホイール", pt: "Horário: clique (+15 min) ou use a roda", zh: "时间：单击 (+15 分钟) 或滚动滚轮"), self.chip()),
            ADD if self.edit.is_some() => (t!("Сохранить", "Save", ja: "保存", pt: "Salvar", zh: "保存"), self.add_button()),
            ADD => (t!("Добавить", "Add", ja: "追加", pt: "Adicionar", zh: "添加"), self.add_button()),
            _ => match self.of_row(id)? {
                (i, true) => (t!("Удалить", "Delete", ja: "削除", pt: "Excluir", zh: "删除"), self.row(i).1),
                (i, false) => (t!("Изменить", "Edit", ja: "編集", pt: "Editar", zh: "编辑"), self.row(i).0),
            },
        })
    }

    fn draw_calendar(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let accent = Rgba::colorref(pal().accent);
        let now = (self.now)();
        let today = now.date;
        if self.agenda_checked.is_none_or(|last| now.tick.saturating_sub(last) >= 5000) {
            self.agenda_checked = Some(now.tick);
            match read_agenda() {
                Ok(events) => { self.agenda = events; self.agenda_error = false; }
                Err(()) => self.agenda_error = true,
            }
        }

        // the clock and the date
        let head = Rect::new(PAD + 8.0, PAD + 8.0, W - 2.0 * PAD - 16.0, CLOCK_H);
        c.text(&now.time, head, Font::new(34.0, 600).tracking(-0.03).tabular(), INK, Align::Start);
        let dt = match &self.day {
            Some((d, s)) if *d == today => s.clone(),
            _ => {
                let s = locale::day_title(today);
                self.day = Some((today, s.clone()));
                s
            }
        };
        c.text(&dt, Rect::new(PAD + 8.0, PAD + 8.0 + CLOCK_H + 2.0, W - 2.0 * PAD - 16.0, 17.0), Font::new(14.0, 400), DIM, Align::Start);

        // the month card
        let card = Rect::new(PAD, CARD_Y, W - 2.0 * PAD, CARD_H);
        c.fill(card, 16.0, Rgba::white(0.07));
        let title = match &self.title {
            Some((v, s)) if *v == self.view => s.clone(),
            _ => {
                let s = locale::month_title(self.view);
                self.title = Some((self.view, s.clone()));
                s
            }
        };
        c.text(&title, Rect::new(PAD + 10.0 + 8.0, CARD_Y + 10.0, 200.0, 32.0), Font::new(14.0, 600), INK, Align::Start);
        let label = t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天");
        self.today_w = c.measure(label, Font::new(12.0, 500)).ceil() + 20.0;
        for id in [TODAY, PREV, NEXT] {
            let r = self.button(id);
            let hot = f.hover(id, 250, EASE);
            c.fill(r, 8.0, Rgba::white(0.1 * hot));
            match id {
                TODAY => c.text(label, r, Font::new(12.0, 500), DIM, Align::Center),
                PREV => c.icon(CHEVRON_LEFT, (r.cx(), r.cy()), 14.0, 2.4, INK, 0.0),
                _ => c.icon(CHEVRON_RIGHT, (r.cx(), r.cy()), 14.0, 2.4, INK, 0.0),
            }
        }

        // the week and the days
        for (i, name) in self.weekdays.iter().enumerate() {
            let col = if i > 4 { WEEKEND } else { DIM };
            let r = Rect::new(PAD + 10.0 + i as f32 * COL, CARD_Y + 10.0 + 32.0 + 6.0, COL, 26.0);
            c.text(name, r, Font::new(12.0, 600), col, Align::Center);
        }
        for i in 0..42 {
            let d = cell(self.view, i);
            let r = Self::day_rect(i);
            let (is_today, in_month) = (d == today, (d.0, d.1) == self.view);
            // `.day{transition: background .2s}`: the hover and a circle that appears or goes
            let hot = f.hover(i, 200, EASE);
            let lit = f.tween(i, 1, f32::from(is_today), 200, EASE);
            let ink = if is_today {
                ON_ACCENT
            } else if in_month {
                if i % 7 > 4 { DIM } else { INK }
            } else {
                OTHER_MONTH
            };
            c.circle(r.cx(), r.cy(), CELL / 2.0, accent.accent_fill().fade(lit));
            // a hovered today stays itself (the mockup paints it grey under dark ink), brighter by a tenth
            c.circle(r.cx(), r.cy(), CELL / 2.0, Rgba::white(if is_today { 0.1 } else { 0.12 } * hot));
            if d == self.sel && !is_today {
                c.ring(r, CELL / 2.0, 2.0, accent);
            }
            c.text(&d.2.to_string(), r, Font::new(13.0, if is_today { 600 } else { 500 }).tabular(), ink, Align::Center);
            if self.marked.contains(&day_no(d)) || self.agenda.iter().any(|event| event.date == d) {
                c.circle(r.cx(), r.y + r.h - 5.0, 2.0, if is_today { ON_ACCENT } else { accent });
            }
        }
        let ev = Rect::new(PAD, EV_Y, W - 2.0 * PAD, EV_H);
        c.fill(ev, 16.0, Rgba::white(0.07));
        let name = if self.sel == today { t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天").to_string() } else { locale::day_title(self.sel) };
        let count = self.agenda.iter().filter(|event| event.date == self.sel).count();
        self.agenda_offset = self.agenda_offset.min(count.saturating_sub(2));
        let heading = if count > 2 {
            format!("{name} · {}–{}/{}", self.agenda_offset + 1, (self.agenda_offset + 2).min(count), count)
        } else if count > 0 { format!("{name} · {count}") } else { name };
        let x = ev.x + 16.0;
        let w = ev.w - 32.0;
        c.text_fit(&heading, Rect::new(x, ev.y + 5.0, w - 68.0, 15.0), Font::new(13.0, 600), INK, Align::Start);
        let manage = manage_rect();
        c.fill(manage, 6.0, Rgba::white(0.12 * f.hover(MANAGE, 200, EASE)));
        c.text(t!("Управление", "Manage", ja: "管理", pt: "Gerir", zh: "管理"), manage, Font::new(11.0, 500), accent, Align::Center);
        if self.agenda_error || count == 0 {
            let label = if self.agenda_error { t!("Кэш календаря недоступен", "Calendar cache unavailable", ja: "カレンダーのキャッシュを利用できません", pt: "Cache do calendário indisponível", zh: "日历缓存不可用") } else {
                t!("Нет событий", "No events", ja: "予定はありません", pt: "Sem eventos", zh: "没有日程")
            };
            c.text_fit(label, Rect::new(x, ev.y + 23.0, w, 15.0), Font::new(12.0, 400), DIM, Align::Start);
        } else {
            for (i, event) in self.agenda.iter().filter(|event| event.date == self.sel).skip(self.agenda_offset).take(2).enumerate() {
                let y = ev.y + 22.0 + i as f32 * 15.0;
                c.circle(x + 2.0, y + 7.5, 2.0, accent);
                let label = format!("{}  {}", event.time, event.title);
                c.text_fit(&label, Rect::new(x + 9.0, y, w - 9.0, 15.0), Font::new(12.0, 400), DIM, Align::Start);
            }
        }
        self.draw_reminders(c, f, self.sel == today);
    }

    fn hit_calendar(&self, x: f32, y: f32) -> Option<i32> {
        if manage_rect().contains(x, y) { return Some(MANAGE); }
        if let Some(id) = [TODAY, PREV, NEXT].into_iter().find(|&id| self.button(id).contains(x, y)) {
            return Some(id);
        }
        if self.list().contains(x, y) {
            let i = (0..self.rows.len()).find(|&i| self.row(i).0.contains(x, y))?;
            return Some(ROW + 2 * self.rows[i].id as i32 + i32::from(self.row(i).1.contains(x, y)));
        }
        if self.line().contains(x, y) {
            return Some(if self.chip().contains(x, y) { CHIP } else if self.add_button().contains(x, y) { ADD } else { FIELD });
        }
        (0..42).find(|&i| Self::day_rect(i).contains(x, y)).filter(|&i| {
            let r = Self::day_rect(i);
            (x - r.cx()).hypot(y - r.cy()) <= CELL / 2.0
        })
    }

    fn click_calendar(&mut self, id: i32, b: Button, cx: &mut Cx) {
        if b != Button::Left {
            return;
        }
        match id {
            MANAGE => cx.run(|| unsafe { crate::settings::calendar_settings_open() }),
            TODAY => {
                let t = (self.now)().date;
                self.view = (t.0, t.1);
                self.pick_day(t);
            }
            PREV | NEXT => self.view = shift(self.view.0, self.view.1, if id == NEXT { 1 } else { -1 }),
            CHIP => self.bump(15),
            ADD => self.save(),
            FIELD => {
                self.focus = true;
                if let Some((x, _)) = cx.pointer {
                    self.press_x = Some(x);
                    self.tf.mouse_down(x, false, self.t);
                }
            }
            i if i < 42 => self.pick_day(cell(self.view, i)),
            _ => match self.of_row(id) {
                Some((i, false)) => self.start_edit(self.rows[i].id),
                Some((i, true)) => {
                    let gone = self.rows[i].id;
                    reminders::delete(gone);
                    if self.edit == Some(gone) {
                        self.edit = None; // the line keeps its words: Enter makes it anew
                    }
                    cx.run(|| crate::alarms_live::say(t!("Напоминание удалено", "Reminder deleted", ja: "リマインダーを削除しました", pt: "Lembrete excluído", zh: "提醒已删除")));
                }
                None => {}
            },
        }
    }

    fn pick_day(&mut self, d: Date) {
        if d != self.sel {
            self.sel = d;
            self.agenda_offset = 0;
            self.scroll.set(0.0);
            self.clear_line();
        }
    }

    fn nav_calendar(&self, from: Option<i32>, dir: Dir) -> Option<i32> {
        let start = (0..42).find(|&i| cell(self.view, i) == self.sel).unwrap_or(0);
        // under the days: the rows of the list, then the line with the field
        let row = |i: usize| {
            self.show_row(i);
            ROW + 2 * self.rows[i].id as i32
        };
        let n = self.rows.len();
        match (from, dir) {
            (_, Dir::First | Dir::Last) => {}
            (Some(41), Dir::Right) => return Some(MANAGE),
            (Some(MANAGE), Dir::Left) => return Some(41),
            (Some(MANAGE), Dir::Up) => return Some(start),
            (Some(MANAGE), Dir::Down) => return Some(if n > 0 { row(0) } else { FIELD }),
            (Some(MANAGE), _) => return Some(MANAGE),
            (Some(f @ (CHIP | FIELD | ADD)), _) => {
                return Some(match (f, dir) {
                    (_, Dir::Up) if n > 0 => row(n - 1),
                    (_, Dir::Up) => start,
                    (FIELD, Dir::Left) => CHIP,
                    (CHIP, Dir::Right) | (ADD, Dir::Left) => FIELD,
                    (FIELD, Dir::Right) => ADD,
                    _ => f,
                });
            }
            (Some(f), _) if f >= ROW => {
                let Some((i, _)) = self.of_row(f) else { return Some(FIELD) };
                return Some(match dir {
                    Dir::Up if i > 0 => row(i - 1),
                    Dir::Up => start,
                    Dir::Down if i + 1 < n => row(i + 1),
                    Dir::Down => FIELD,
                    Dir::Right => row(i) + 1,
                    _ => row(i),
                });
            }
            (Some(f), Dir::Down) if (35..42).contains(&f) => return Some(if n > 0 { row(0) } else { FIELD }),
            _ => {}
        }
        let i = match (from.filter(|&f| f < 42), dir) {
            (_, Dir::First) => 0,
            (_, Dir::Last) => 41,
            (None, _) => start,
            (Some(i), Dir::Left) => i - 1,
            (Some(i), Dir::Right) => i + 1,
            (Some(i), Dir::Up) => i - 7,
            (Some(i), Dir::Down) => i + 7,
        };
        Some(i.clamp(0, 41))
    }
}

/// «No reminders», «2 reminders».
fn count_text(n: usize) -> String {
    use winrust_common::Lang;
    if n == 0 {
        return t!("Нет напоминаний", "No reminders", ja: "リマインダーなし", pt: "Sem lembretes", zh: "没有提醒").to_string();
    }
    match winrust_common::lang!() {
        Lang::Ru => {
            let w = match (n % 10, n % 100) {
                (1, x) if x != 11 => "напоминание",
                (2..=4, x) if !(12..=14).contains(&x) => "напоминания",
                _ => "напоминаний",
            };
            format!("{n} {w}")
        }
        Lang::En => format!("{n} {}", if n == 1 { "reminder" } else { "reminders" }),
        Lang::Pt => format!("{n} {}", if n == 1 { "lembrete" } else { "lembretes" }),
        Lang::Ja => format!("{n}件のリマインダー"),
        Lang::Zh => format!("{n} 条提醒"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(sel: Date) -> CalPanel {
        fn now() -> Now {
            Now { date: (2026, 11, 26), time: "03:57".into(), min: 237, tick: 1_000_000 }
        }
        crate::alarms_live::demo(|_| ());
        reminders::demo();
        let mut p = CalPanel::new(now, Side::Bottom, 822.0).pick((2026, 11), sel);
        p.read();
        p
    }

    #[test]
    fn a_line_becomes_a_reminder_or_says_why_not() {
        let mut p = panel((2026, 11, 26));
        assert_eq!(p.time(), (300, false)); // 03:57: an hour on, the full hour after it
        p.save();
        assert!(p.err.is_some() && p.rows.len() == 2, "nothing typed");
        p.tf.set_text("02:30 Take out the trash");
        assert_eq!(p.time(), (150, true));
        p.save();
        assert!(p.err.is_some() && p.rows.len() == 2, "that time has passed");
        // the chip takes the typed time over, and goes round midnight
        p.bump(15);
        assert_eq!((p.time().0, p.tf.text.as_str(), p.err), (165, "Take out the trash", None));
        p.bump(-180);
        assert_eq!(p.time(), (1425, false));
        p.save();
        assert_eq!((p.rows.len(), p.rows[2].min, p.tf.text.as_str()), (3, 1425, ""));
        // a change keeps the reminder, Esc leaves it
        let id = p.rows[0].id;
        p.start_edit(id);
        assert_eq!(p.tf.text, "15:30 Call mom");
        assert!(p.escape() && p.edit.is_none() && !p.escape());
        p.start_edit(id);
        p.tf.set_text("20:00 Call dad");
        p.save();
        assert!(p.rows.len() == 3 && p.rows.iter().any(|r| r.id == id && r.min == 1200 && r.text == "Call dad"));
        // a day that is over takes none; another day starts at nine
        p.pick_day((2026, 11, 25));
        p.tf.set_text("23:00 late");
        assert!(p.time().1);
        p.pick_day((2026, 11, 27));
        assert_eq!((p.time(), p.tf.text.as_str()), ((540, false), ""));
        // eighty letters at most, the typed time not counted
        p.tf.set_text(&format!("10:00 {}", "я".repeat(90)));
        p.edited();
        assert_eq!(reminders::parse(&p.tf.text), (Some(600), "я".repeat(80).as_str()));
    }

    #[test]
    fn the_arrows_go_from_the_days_through_the_list_to_the_line() {
        let p = panel((2026, 11, 26));
        let (a, b) = (ROW + 2 * p.rows[0].id as i32, ROW + 2 * p.rows[1].id as i32);
        let mut at = Some(38);
        for want in [a, b, FIELD, FIELD] {
            at = p.nav(at, Dir::Down);
            assert_eq!(at, Some(want));
        }
        assert_eq!((p.nav(at, Dir::Right), p.nav(at, Dir::Left), p.nav(at, Dir::Up)), (Some(ADD), Some(CHIP), Some(b)));
        assert_eq!((p.nav(Some(b), Dir::Right), p.nav(Some(b + 1), Dir::Left), p.nav(Some(a), Dir::Up)), (Some(b + 1), Some(b), Some(31)));
    }

    #[test]
    fn agenda_and_reminder_controls_are_separate() {
        let mut p = panel((2026, 11, 26));
        // Reserve the same row height as layout, without needing a live window.
        p.list_h = p.rows.len() as f32 * ROW_H;
        let manage = manage_rect();
        let chip = p.chip();
        let add = p.add_button();
        assert!(manage.y + manage.h <= REM_Y);
        assert_eq!(p.hit_calendar(manage.cx(), manage.cy()), Some(MANAGE));
        assert_eq!(p.hit_calendar(chip.cx(), chip.cy()), Some(CHIP));
        assert_eq!(p.hit_calendar(add.cx(), add.cy()), Some(ADD));
        assert_eq!(p.nav(Some(41), Dir::Right), Some(MANAGE));
        assert_eq!(p.nav(Some(MANAGE), Dir::Left), Some(41));
        assert_eq!(p.nav(None, Dir::Last), Some(41));
    }

    #[test]
    fn agenda_cache_parsing() {
        let events = parse_agenda("\u{feff}2026-12-15\t10:00\tMeeting\n2026-02-30\t09:00\tInvalid\n2026-12-15\t08:00\tEarlier\n");
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].title, "Earlier");
        assert_eq!(events[1].date, (2026, 12, 15));
    }

    #[test]
    fn the_mockups_november() {
        assert_eq!(weekday((2026, 11, 26)), 3); // a Thursday
        assert_eq!(weekday((2026, 11, 1)), 6); // the month starts on a Sunday: six days of October first
        assert_eq!(cell((2026, 11), 0), (2026, 10, 26));
        assert_eq!(cell((2026, 11), 6), (2026, 11, 1));
        assert_eq!(cell((2026, 11), 35), (2026, 11, 30));
        assert_eq!(cell((2026, 11), 36), (2026, 12, 1));
        assert_eq!(cell((2026, 11), 41), (2026, 12, 6));
    }

    #[test]
    fn the_column_is_the_centre_over_the_calendar_and_each_has_its_own_card() {
        use super::super::panel::{Anchor, Popup};
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: COM for WIC on the test thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok() };
        fn now() -> Now {
            Now { date: (2026, 11, 26), time: "03:57".into(), min: 237, tick: 1_000_000 }
        }
        crate::notify::with(|s| *s = crate::notify::Store::new());
        let mut g = Gfx::new(1.0).unwrap();
        let anchor = Anchor { side: Side::Bottom, button: (1330, 850, 1430, 894), bar: (0, 846, 1440, 900), screen: (1440, 900), origin: (0, 0) };
        let mut grab = |_x, _y, w: i32, h: i32| Some(vec![0xff10_1010u32; (w * h) as usize]);
        crate::reminders::with(|b| b.items.clear());
        let mut p = Popup::new(&mut g, Box::new(CalPanel::new(now, Side::Bottom, 822.0)), anchor, 0, &mut grab);
        let (x, y, w, h) = p.rect();
        // The centre can shrink to accommodate the agenda; the column's right edge is 12 from the screen's, its
        // bottom 12 above the bar
        assert_eq!(w, 380);
        assert!(h <= 822.0 as i32 && h >= H as i32 + 52 + 10);
        assert_eq!((x + w, y + h), (1440 - 12, 846 - 12));
        let shown = p.frame(&mut g, 2000);
        assert!(shown.alpha > 0 && !p.surfaces().1.pixels().is_empty());
        // the gap between the two cards lets the screen through: no pixel of the glass window is lit there
        let (wx, wy, ww, _) = shown.win;
        let at = |gx: i32, gy: i32| p.surfaces().0.pixels()[((gy - wy) * ww + (gx - wx)) as usize];
        assert_eq!(at(x + 190, y + h - H as i32 - 5) >> 24, 0, "the gap is clear");
        assert!(at(x + 190, y + h - H as i32 + 30) >> 24 > 200, "the calendar's card is there");
        assert!(at(x + 190, y + 20) >> 24 > 200, "the centre's card is there");
    }

    #[test]
    fn the_caret_blinks_in_the_line_and_the_ime_knows_where() {
        use super::super::panel::{Anchor, Popup};
        // SAFETY: COM for WIC on the test thread.
        unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED).ok().ok() };
        crate::notify::with(|s| *s = crate::notify::Store::new());
        let mut g = Gfx::new(1.0).unwrap();
        let anchor = Anchor { side: Side::Bottom, button: (1330, 850, 1430, 894), bar: (0, 846, 1440, 900), screen: (1440, 900), origin: (0, 0) };
        let mut grab = |_x, _y, w: i32, h: i32| Some(vec![0xff10_1010u32; (w * h) as usize]);
        let mut p = Popup::new(&mut g, Box::new(panel((2026, 11, 26)).in_state("edit")), anchor, 0, &mut grab);
        let mut at = |t| {
            p.frame(&mut g, t);
            (p.surfaces().0.pixels().to_vec(), p.ime_caret())
        };
        at(10_000);
        let (on, caret) = at(12_200); // the ring and the fills have settled; 2200 and 2700 ms after the focus: on, off
        let (off, _) = at(12_700);
        assert!(on != off);
        let (r, _) = caret.expect("the field has the focus");
        assert!(r.x > 190.0 && r.y > 500.0 && r.h > 10.0, "{r:?}");
    }

    #[test]
    fn months_and_leap_years() {
        assert_eq!(shift(2026, 12, 1), (2027, 1));
        assert_eq!(shift(2026, 1, -1), (2025, 12));
        assert_eq!(shift(2026, 3, -15), (2024, 12));
        assert_eq!((days_in(2024, 2), days_in(2026, 2), days_in(1900, 2), days_in(2000, 2)), (29, 28, 28, 29));
        assert_eq!(cell((2024, 3), 0), (2024, 2, 26)); // March 2024 starts on a Friday
    }
}
