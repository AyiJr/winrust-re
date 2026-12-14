//! Step 2.4. The side panel: the queue and the details (`VP:263-286`).
//!
//! `draw` paints into `lay.side` (`None`: closed) the page `p.side` names; `look::side` has the numbers and `art.thumbs` the rows'
//! pictures. `hit` answers a tab, a row, the Autoplay switch and "Show in folder" with their commands.
//!
//! How far a page is scrolled is the panel's own business and is kept here, not in the model: the wheel moves it in `hit`, and the
//! queue brings the row that plays into view when another file starts. The small pieces the stage's cards share with the panel (a
//! text button, a thumbnail, the duration in its corner) are here too.
use std::cell::Cell;
use std::path::Path;

use winrust_common::Lang;
use winrust_ui::{
    frame::{Frame, Hot, Id},
    gfx::{Align, Canvas, Font, Picture, Rect, Rgba, Sample, Xf},
};
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};

use super::{Art, Ev, Layout, ids};
use crate::look::{self, card, pop, side as lk};
use crate::model::Player;
use crate::time;
use crate::types::{Cmd, Hdr, Secs, Side};

/// The two tabs: `TAB` is the queue's, `TAB + 1` the details'.
const TAB: Id = ids::SIDE + 1;
const AUTOPLAY: Id = ids::SIDE + 3;
const SHOW: Id = ids::SIDE + 4;
/// The queue's "Videos · 5 videos": only its hint (the folder's whole path).
const HEAD: Id = ids::SIDE + 5;
/// A value of the details that does not fit its column: only its hint.
const FACT: Id = ids::SIDE + 20;
/// Row `i` of the queue is `ROW + i`.
// ponytail: a part has a thousand ids, so only the first `ROWS` rows take a click; give the queue an id range of its own if folders
// of more videos than that turn up
const ROW: Id = ids::SIDE + 100;
const ROWS: usize = 900;

/// The tweens of the panel's own item: how far each page is scrolled.
const SLOT_SCROLL: u8 = 2;
/// The tweens of a tab and of the switch (slot 1 is the host's press).
const SLOT_ON: u8 = 2;
const SLOT_KNOB: u8 = 3;

/// A queue row: the thumbnail and the padding round it.
const ROW_H: f32 = lk::THUMB.1 + 2.0 * lk::ROW_PAD;
// look: a notch of the wheel moves the list by one row; the glide to the new place
const WHEEL: f32 = ROW_H + lk::LIST_GAP;
const SCROLL_MS: u32 = 160;
// look: `scrollbar-width: thin` has no size in the mockup; a 4 px thumb 2 px from the edge, never shorter than 24
const SCROLL_W: f32 = 4.0;
const SCROLL_INSET: f32 = 2.0;
const SCROLL_MIN: f32 = 24.0;
// look: the bars of the playing row move at this pace (a frame every 33 ms is enough for an 800 ms swing)
const EQ_FRAME_MS: u64 = 33;
// look: the height of a line box of Inter at CSS `line-height: normal`, in ems (its ascent and descent)
const LINE: f32 = 1.21;

/// The height of a line of `f` where the mockup sets no `line-height`.
pub(super) fn line(f: Font) -> f32 {
    (f.size * LINE).round()
}

// look: demo.rs keeps a file's length and frame size to itself (they reach the model only for the file that plays), and the queue's
// rows of the mockup show both for every file: name, seconds, the frame's short side. Step 3.4 (the shelf) brings the real ones
// (`Player::shelf`); this table now serves only the renders, whose files are not on disk.
const DEMO_ROWS: [(&str, Secs, u32); 7] = [
    ("Iceland — aurora night.mp4", 768.0, 2160),
    ("Mountains timelapse.mkv", 207.0, 1080),
    ("Bloom macro.mov", 75.0, 1080),
    ("Waves loop.webm", 42.0, 1440),
    ("Screen recording 2026-12-11.mp4", 485.0, 1800),
    ("MVI_0412.mp4", 134.0, 1080),
    ("MVI_0413.mp4", 96.0, 1080),
];

// ---------------------------------------------------------------------------------------------------------------------
// scrolling

/// How far each page is scrolled (0 the queue, 1 the details), how far it can be, and the queue row last brought into view.
#[derive(Clone, Copy)]
struct Scroll {
    at: [f32; 2],
    max: [f32; 2],
    shown: Option<usize>,
}

thread_local! {
    static SCROLL: Cell<Scroll> = const { Cell::new(Scroll { at: [0.0; 2], max: [0.0; 2], shown: None }) };
}

fn page_of(side: Side) -> usize {
    usize::from(side == Side::Details)
}

/// The top of queue row `i` in the list, before scrolling.
fn row_top(i: usize) -> f32 {
    i as f32 * (ROW_H + lk::LIST_GAP)
}

/// The height of a list of `n` rows with the padding under it.
fn rows_height(n: usize) -> f32 {
    if n == 0 { 0.0 } else { row_top(n) - lk::LIST_GAP + lk::LIST_PAD }
}

/// Where a list scrolled to `at` in a view `view` high must stand to show all of row `i`: where it is, when the row is in view.
fn reveal(at: f32, view: f32, i: usize) -> f32 {
    let (top, bottom) = (row_top(i), row_top(i) + ROW_H + lk::LIST_PAD);
    if top < at {
        top
    } else if bottom > at + view {
        bottom - view
    } else {
        at
    }
}

/// Takes the size of a page this frame, brings row `show` into view if it is not the one shown last, and gives the scroll, gliding.
fn scrolled(f: &mut Frame<'_>, page: usize, view: f32, content: f32, show: Option<usize>) -> f32 {
    let mut s = SCROLL.get();
    s.max[page] = (content - view).max(0.0);
    if let Some(i) = show.filter(|i| s.shown != Some(*i)) {
        s.at[page] = reveal(s.at[page], view, i);
        s.shown = Some(i);
    }
    s.at[page] = s.at[page].clamp(0.0, s.max[page]);
    SCROLL.set(s);
    f.tween(ids::SIDE, SLOT_SCROLL + page as u8, s.at[page], SCROLL_MS, look::EASE)
}

fn scroll_by(page: usize, d: f32) {
    let mut s = SCROLL.get();
    s.at[page] = (s.at[page] + d).clamp(0.0, s.max[page]);
    SCROLL.set(s);
}

/// The thin bar at the right of a page that does not fit its view.
fn scrollbar(c: &mut Canvas<'_>, view: Rect, at: f32, content: f32) {
    if content <= view.h || view.h <= 0.0 {
        return;
    }
    let h = (view.h * view.h / content).max(SCROLL_MIN).min(view.h);
    let y = view.y + (view.h - h) * (at / (content - view.h)).clamp(0.0, 1.0);
    c.fill(Rect::new(view.x + view.w - SCROLL_INSET - SCROLL_W, y, SCROLL_W, h), SCROLL_W / 2.0, lk::SCROLL_THUMB);
}

// ---------------------------------------------------------------------------------------------------------------------
// pieces the stage's cards use as well

/// The look of a text button (`.btn`, `VP:59-61`).
#[derive(Clone, Copy)]
pub(super) struct Btn {
    pub bg: Rgba,
    pub text: Rgba,
    pub font: Font,
    pub radius: f32,
}

/// `2px` of the accent's ring, `1px` off the item (`VP:17`).
pub(super) fn focus_ring(c: &mut Canvas<'_>, hot: Hot, r: Rect, radius: f32) {
    if hot.focus {
        let out = look::FOCUS_OFFSET + look::FOCUS_W;
        c.ring(r.inset(-out), radius + out, look::FOCUS_W, look::focus_ring());
    }
}

/// A text button in `r`: its label in the middle, after an icon (path, size and stroke, gap) when it has one. It brightens under the
/// pointer and shrinks a little while held.
pub(super) fn button(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect, label: &str, b: Btn, icon: Option<(&'static str, (f32, f32), f32)>) {
    let hot = f.focusable(id, r);
    f.hand();
    let k = 1.0 - (1.0 - look::btn::PRESS_SCALE) * hot.press;
    c.transformed(r.cx(), r.cy(), k, 0.0, 0.0, |c| {
        c.fill(r, b.radius, b.bg);
        // `filter: brightness(1.12)`: a little white over the fill, as far as there is a fill to brighten
        c.fill(r, b.radius, look::on((look::btn::HOVER_BRIGHTNESS - 1.0) * hot.hover * b.bg.a));
        match icon {
            Some((d, (size, stroke), gap)) => {
                let x = r.cx() - (size + gap + c.measure(label, b.font)) / 2.0;
                c.icon(d, (x + size / 2.0, r.cy()), size, stroke, b.text, 0.0);
                c.text(label, Rect::new(x + size + gap, r.y, r.x + r.w - (x + size + gap), r.h), b.font, b.text, Align::Start);
            }
            None => c.text(label, r, b.font, b.text, Align::Center),
        }
    });
    focus_ring(c, hot, r, b.radius);
}

/// A file's small picture covering `r` under rounded corners (`object-fit: cover`), on `bg` until it comes; `over` draws what lies
/// on it, cut to the same corners.
pub(super) fn thumb(c: &mut Canvas<'_>, pic: Option<&Picture>, r: Rect, radius: f32, bg: Rgba, over: impl FnOnce(&mut Canvas<'_>)) {
    c.masked(r, radius, Xf::NONE, |c| {
        c.fill(r, 0.0, bg);
        if let Some(p) = pic.filter(|p| p.w > 0.0 && p.h > 0.0) {
            let k = (r.w / p.w).max(r.h / p.h);
            c.picture_in(p, Rect::new(r.cx() - p.w * k / 2.0, r.cy() - p.h * k / 2.0, p.w * k, p.h * k), 0.0, 1.0, Sample::Smooth);
        }
        over(c);
    });
}

/// The duration in a thumbnail's corner (`card::BADGE_*`): its right and bottom edges are at `(right, bottom)`.
pub(super) fn badge(c: &mut Canvas<'_>, text: &str, right: f32, bottom: f32) {
    let (px, py) = card::BADGE_PAD;
    let (w, h) = (c.measure(text, card::BADGE_FONT) + 2.0 * px, line(card::BADGE_FONT) + 2.0 * py);
    let r = Rect::new(right - w, bottom - h, w, h);
    c.fill(r, card::BADGE_RADIUS, card::BADGE_BG);
    c.text(text, r, card::BADGE_FONT, lk::BADGE_TEXT, Align::Center);
}

/// What is known of the queue's row `i` beyond its name and its size: its length in seconds, and the short side of its frame. The
/// file that plays has both from the engine and the probe, a file that was left somewhere has its length in the resume lines.
pub(super) fn row_facts(p: &Player, i: usize) -> (Option<Secs>, Option<u32>) {
    let Some(e) = p.queue.entries().get(i) else { return (None, None) };
    if i == p.queue.index() && p.error.is_none() {
        let v = p.media.as_ref().and_then(|m| m.video.as_ref()).filter(|v| v.width > 0 && v.height > 0);
        return ((p.duration > 0.0).then_some(p.duration), v.map(|v| v.width.min(v.height)));
    }
    // the shelf's own facts first (a real file), then what the resume lines kept, then the demo table (a render's files are not there)
    let shelf = p.shelf.get(&e.path);
    let left = p.resume().iter().find(|r| r.path == e.path).map(|r| r.duration).filter(|d| *d > 0.0);
    let demo = DEMO_ROWS.iter().find(|d| d.0 == e.name);
    let length = shelf.map(|s| s.duration).filter(|d| *d > 0.0).or(left).or(demo.map(|d| d.1));
    let short = shelf.map(|s| s.frame.0.min(s.frame.1)).filter(|m| *m > 0).or(demo.map(|d| d.2));
    (length, short)
}

// ---------------------------------------------------------------------------------------------------------------------
// texts

/// A number written with the language's decimal separator.
fn decimal(s: String) -> String {
    if dot!() { s } else { s.replace('.', ",") }
}

/// A file's size to three figures, as the mockup writes it: "4.09 GB", "59.8 MB", "212 MB".
fn size_text(bytes: u64) -> String {
    let units = [
        t!("Б", "B", ja: "B", pt: "B", zh: "B"),
        t!("КБ", "KB", ja: "KB", pt: "KB", zh: "KB"),
        t!("МБ", "MB", ja: "MB", pt: "MB", zh: "MB"),
        t!("ГБ", "GB", ja: "GB", pt: "GB", zh: "GB"),
        t!("ТБ", "TB", ja: "TB", pt: "TB", zh: "TB"),
    ];
    let (mut v, mut i) = (bytes as f64, 0);
    while v >= 1024.0 && i < 4 {
        v /= 1024.0;
        i += 1;
    }
    let n = if i == 0 || v >= 99.95 {
        format!("{v:.0}")
    } else if v >= 9.995 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    };
    format!("{} {}", decimal(n), units[i])
}

fn count_text(n: usize) -> String {
    if n == 1 {
        tf!("{} видео", "{} video", ja: "{} 本の動画", pt: "{} vídeo", zh: "{} 个视频", n)
    } else {
        tf!("{} видео", "{} videos", ja: "{} 本の動画", pt: "{} vídeos", zh: "{} 个视频", n)
    }
}

/// "42.6 Mbps" from bits a second.
fn bitrate_text(bits: u32) -> String {
    if bits >= 1_000_000 {
        let n = decimal(format!("{:.1}", f64::from(bits) / 1e6));
        tf!("{} Мбит/с", "{} Mbps", ja: "{} Mbps", pt: "{} Mbps", zh: "{} Mbps", n)
    } else {
        tf!("{} кбит/с", "{} kbps", ja: "{} kbps", pt: "{} kbps", zh: "{} kbps", (f64::from(bits) / 1e3).round())
    }
}

/// "60 fps", "23.98 fps".
fn fps_text(fps: f32) -> String {
    let n = if (fps - fps.round()).abs() < 0.005 { format!("{fps:.0}") } else { decimal(format!("{fps:.2}")) };
    format!("{n} fps")
}

/// A moment (year, month, day, hour, minute) as the language writes a date: "Nov 12, 2026, 23:41".
fn date_text([y, mo, d, h, mi]: [u32; 5], lang: Lang) -> String {
    const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    const RU: [&str; 12] = ["янв.", "февр.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сент.", "окт.", "нояб.", "дек."];
    const PT: [&str; 12] = ["jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez."];
    let m = (mo as usize).clamp(1, 12) - 1;
    match lang {
        Lang::En => format!("{} {d}, {y}, {h:02}:{mi:02}", EN[m]),
        Lang::Ru => format!("{d} {} {y} г., {h:02}:{mi:02}", RU[m]),
        Lang::Pt => format!("{d} de {} de {y}, {h:02}:{mi:02}", PT[m]),
        Lang::Ja | Lang::Zh => format!("{y}/{mo:02}/{d:02} {h:02}:{mi:02}"),
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn FileTimeToSystemTime(file_time: *const FILETIME, system_time: *mut SYSTEMTIME) -> i32;
    fn SystemTimeToTzSpecificLocalTime(zone: *const core::ffi::c_void, universal: *const SYSTEMTIME, local: *mut SYSTEMTIME) -> i32;
}

/// Seconds since 1970 (UTC) as year, month, day, hour and minute on this machine's clock.
fn local(secs: i64) -> Option<[u32; 5]> {
    // a file time counts 100 ns from 1601
    let ticks = u64::try_from(secs.checked_add(11_644_473_600)?).ok()?.checked_mul(10_000_000)?;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    // SAFETY: both structures are plain data of ours, valid for the calls; a null zone is the machine's own.
    let st = unsafe {
        let (mut utc, mut here): (SYSTEMTIME, SYSTEMTIME) = (core::mem::zeroed(), core::mem::zeroed());
        if FileTimeToSystemTime(&ft, &mut utc) == 0 || SystemTimeToTzSpecificLocalTime(core::ptr::null(), &utc, &mut here) == 0 {
            return None;
        }
        here
    };
    Some([st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute].map(u32::from))
}

/// The line under the name in the details: "MP4 video · 4K".
fn kind(p: &Player) -> String {
    let Some(e) = p.queue.current() else { return String::new() };
    let ext = Path::new(&e.name).extension().map(|x| x.to_string_lossy().to_uppercase()).unwrap_or_default();
    let what = tf!("Видео {}", "{} video", ja: "{} ビデオ", pt: "Vídeo {}", zh: "{} 视频", ext);
    match p.chips().first().filter(|_| p.has_video()) {
        Some(res) => format!("{what} · {res}"),
        None => what,
    }
}

/// The groups of the details and their rows (`VP:519-524`), as far as each value is known: a row with nothing to say is left out.
/// The mockup's "Decoder" and "Dropped" are: the engine cannot tell the first (PLAN, the spike's notes) and the model holds no
/// count for the second.
fn facts(p: &Player) -> Vec<(&'static str, Vec<(&'static str, String)>)> {
    let Some(e) = p.queue.current() else { return Vec::new() };
    let codec = t!("Кодек", "Codec", ja: "コーデック", pt: "Codec", zh: "编解码器");
    let mut file = vec![
        (t!("Папка", "Folder", ja: "フォルダー", pt: "Pasta", zh: "文件夹"), e.path.parent().map(|d| d.display().to_string()).unwrap_or_default()),
        (t!("Размер", "Size", ja: "サイズ", pt: "Tamanho", zh: "大小"), size_text(e.size)),
    ];
    let title = t!("Файл", "File", ja: "ファイル", pt: "Arquivo", zh: "文件");
    if let Some(err) = &p.error {
        if !err.codec.is_empty() {
            file.push((codec, err.codec.clone()));
        }
        return vec![(title, file)];
    }
    if let Some(when) = Some(e.modified).filter(|m| *m > 0).and_then(local) {
        file.push((t!("Изменён", "Modified", ja: "更新日時", pt: "Modificado", zh: "修改时间"), date_text(when, lang!())));
    }
    if p.duration > 0.0 {
        file.push((t!("Длительность", "Duration", ja: "長さ", pt: "Duração", zh: "时长"), time::time(p.duration)));
    }
    let mut out = vec![(title, file)];
    let m = p.media.as_ref();
    if let Some(v) = m.and_then(|m| m.video.as_ref()).filter(|v| v.width > 0 && v.height > 0) {
        let mut rows = Vec::new();
        if !v.codec.is_empty() {
            let deep = tf!("{} бит", "{}-bit", ja: "{} ビット", pt: "{} bits", zh: "{} 位", v.bit_depth);
            rows.push((codec, if v.bit_depth > 8 { format!("{} · {deep}", v.codec) } else { v.codec.clone() }));
        }
        rows.push((t!("Разрешение", "Resolution", ja: "解像度", pt: "Resolução", zh: "分辨率"), format!("{} × {}", v.width, v.height)));
        if v.fps > 0.0 {
            rows.push((t!("Кадров/с", "Frame rate", ja: "フレームレート", pt: "Taxa de quadros", zh: "帧率"), fps_text(v.fps)));
        }
        if v.bitrate > 0 {
            rows.push((t!("Битрейт", "Bitrate", ja: "ビットレート", pt: "Taxa de bits", zh: "比特率"), bitrate_text(v.bitrate)));
        }
        if let Some(hdr) = v.hdr {
            let name = match hdr {
                Hdr::Hdr10 => "HDR10",
                Hdr::Hlg => "HLG",
                Hdr::DolbyVision => "Dolby Vision",
            };
            rows.push(("HDR", name.to_owned()));
        }
        out.push((t!("Видео", "Video", ja: "ビデオ", pt: "Vídeo", zh: "视频"), rows));
    }
    if let Some(a) = m.and_then(|m| m.audio.get(p.audio).or(m.audio.last())) {
        let mut rows = vec![(t!("Дорожка", "Track", ja: "トラック", pt: "Faixa", zh: "音轨"), a.label.clone())];
        if !a.detail.is_empty() {
            rows.push((t!("Формат", "Format", ja: "形式", pt: "Formato", zh: "格式"), a.detail.clone()));
        }
        out.push((t!("Звук", "Audio", ja: "オーディオ", pt: "Áudio", zh: "音频"), rows));
    }
    // what draws the picture is the same for every file: the ui crate's Direct2D on its Direct3D 11 device (PLAN 2.4, item 49)
    let renderer = (t!("Рендер", "Renderer", ja: "レンダラー", pt: "Renderizador", zh: "渲染器"), "Direct2D · Direct3D 11".to_owned());
    out.push((t!("Воспроизведение", "Playback", ja: "再生", pt: "Reprodução", zh: "播放"), vec![renderer]));
    out
}

/// What a queue row says besides its name.
#[derive(Debug, PartialEq)]
struct RowText {
    /// The row of the file that is open.
    on: bool,
    /// It was tried and does not play.
    bad: bool,
    /// The duration in the thumbnail's corner.
    badge: Option<String>,
    /// The line under the name.
    meta: String,
    /// How far the file was watched, 0.0..=1.0.
    watched: f32,
}

fn row_text(p: &Player, i: usize) -> RowText {
    let e = &p.queue.entries()[i];
    let on = i == p.queue.index();
    let bad = on && p.error.is_some();
    let (length, short) = row_facts(p, i);
    let share = |t: Secs, of: Secs| if of > 0.0 { (t / of).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let watched = if bad {
        0.0
    } else if on {
        share(p.t, p.duration)
    } else {
        p.resume().iter().find(|r| r.path == e.path).map_or(0.0, |r| share(r.seconds, r.duration))
    };
    let meta = if bad {
        t!("Формат не поддерживается", "Unsupported format", ja: "対応していない形式", pt: "Formato não suportado", zh: "不支持的格式").to_owned()
    } else if on && p.playing {
        t!("Сейчас играет", "Now playing", ja: "再生中", pt: "Reproduzindo", zh: "正在播放").to_owned()
    } else if on {
        t!("Пауза", "Paused", ja: "一時停止", pt: "Em pausa", zh: "已暂停").to_owned()
    } else {
        match short {
            Some(m) if m >= 2160 => format!("4K · {}", size_text(e.size)),
            Some(m) => format!("{m}p · {}", size_text(e.size)),
            None => size_text(e.size),
        }
    };
    RowText { on, bad, badge: if bad { Some("—".to_owned()) } else { length.map(time::time) }, meta, watched }
}

// ---------------------------------------------------------------------------------------------------------------------
// drawing

pub fn draw(c: &mut Canvas<'_>, f: &mut Frame<'_>, lay: &Layout, p: &Player, art: &Art) {
    let (Some(r), Some(page)) = (lay.side, p.side) else { return };
    c.fill(r, 0.0, look::BAR);
    // `box-shadow: -1px 0 0`: the line lies just outside the panel, over the stage's last pixel
    c.fill(Rect::new(r.x - 1.0, r.y, 1.0, r.h), 0.0, lk::EDGE);
    let (top, side, under) = lk::TABS_PAD;
    // the panel takes the wheel and keeps clicks from what is under it; the strip above the tabs still drags the window
    f.item(ids::SIDE, Rect::new(r.x, r.y + top, r.w, (r.h - top).max(0.0)));
    let trough = Rect::new(r.x + side, r.y + top, r.w - 2.0 * side, pop::SEG_H + 2.0 * pop::SEG_PAD);
    tabs(c, f, trough, page);
    let y = trough.y + trough.h + under;
    let body = Rect::new(r.x, y, r.w, (r.y + r.h - y).max(0.0));
    match page {
        Side::Queue => queue(c, f, body, p, art),
        Side::Details => details(c, f, body, p),
    }
}

fn tabs(c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect, page: Side) {
    c.fill(r, pop::SEG_RADIUS, look::SEG);
    let w = (r.w - 2.0 * pop::SEG_PAD - pop::SEG_GAP) / 2.0;
    let labels = [
        (Side::Queue, t!("Очередь", "Queue", ja: "キュー", pt: "Fila", zh: "队列")),
        (Side::Details, t!("Сведения", "Details", ja: "詳細", pt: "Detalhes", zh: "详细信息")),
    ];
    for (i, (side, label)) in labels.into_iter().enumerate() {
        let id = TAB + i as Id;
        let o = Rect::new(r.x + pop::SEG_PAD + i as f32 * (w + pop::SEG_GAP), r.y + pop::SEG_PAD, w, pop::SEG_H);
        let hot = f.focusable(id, o);
        f.hand();
        let on = f.tween(id, SLOT_ON, f32::from(side == page), pop::SEG_MS, look::EASE_CSS);
        if on > 0.0 {
            let sh = pop::SEG_ON_SHADOW;
            c.outside(o, pop::SEG_OPTION_RADIUS, |c| c.shadow(o, pop::SEG_OPTION_RADIUS, sh.dy, sh.blur, sh.c.fade(on)));
            c.fill(o, pop::SEG_OPTION_RADIUS, look::seg_on().fade(on));
        }
        c.text(label, o, pop::SEG_FONT, look::T2.mix(look::T1, on.max(hot.hover)), Align::Center);
        focus_ring(c, hot, o, pop::SEG_OPTION_RADIUS);
    }
}

fn queue(c: &mut Canvas<'_>, f: &mut Frame<'_>, body: Rect, p: &Player, art: &Art) {
    let (above, side, under) = lk::HEAD_PAD;
    let head = Rect::new(body.x + side, body.y + above, body.w - 2.0 * side, pop::SWITCH.1);

    // "Autoplay" and its switch, at the right
    let label = t!("Автопереход", "Autoplay", ja: "自動再生", pt: "Reprodução automática", zh: "自动播放");
    let lw = c.measure(label, lk::HEAD_FONT);
    let auto = Rect::new(head.x + head.w - (lw + lk::HEAD_GAP + pop::SWITCH.0), head.y, lw + lk::HEAD_GAP + pop::SWITCH.0, head.h);
    let hot = f.focusable(AUTOPLAY, auto);
    f.hand();
    c.text(label, auto, lk::HEAD_FONT, look::T2, Align::Start);
    let track = Rect::new(auto.x + auto.w - pop::SWITCH.0, auto.y, pop::SWITCH.0, pop::SWITCH.1);
    let on = f.tween(AUTOPLAY, SLOT_ON, f32::from(p.autoplay), pop::SWITCH_MS, look::EASE_CSS);
    let knob = f.tween(AUTOPLAY, SLOT_KNOB, f32::from(p.autoplay), pop::SWITCH_KNOB_MS, look::EASE);
    c.fill(track, track.h / 2.0, pop::SWITCH_OFF.fade(1.0 - on));
    c.fill(track, track.h / 2.0, look::accent().fade(on));
    let half = pop::SWITCH_KNOB / 2.0;
    c.circle(track.x + pop::SWITCH_KNOB_INSET + half + pop::SWITCH_TRAVEL * knob, track.cy(), half, pop::SWITCH_KNOB_COLOR);
    focus_ring(c, hot, auto, track.h / 2.0);

    // the folder and how many videos it has, in what is left
    let dir = p.queue.current().and_then(|e| e.path.parent());
    let count = count_text(p.queue.len());
    let text = match dir.and_then(Path::file_name) {
        Some(name) => format!("{} · {count}", name.to_string_lossy()),
        None => count,
    };
    let tr = Rect::new(head.x, head.y, (auto.x - lk::HEAD_GAP - head.x).max(0.0), head.h);
    f.item(HEAD, tr);
    if let Some(dir) = dir {
        f.tip(dir.display().to_string());
    }
    c.text_fit(&text, tr, lk::HEAD_FONT, look::T3, Align::Start);

    let y = head.y + head.h + under;
    let list = Rect::new(body.x, y, body.w, (body.y + body.h - y).max(0.0));
    let content = rows_height(p.queue.len());
    let at = scrolled(f, 0, list.h, content, (!p.queue.is_empty()).then(|| p.queue.index()));
    f.clipped(c, list, |c, f| {
        for i in 0..p.queue.len() {
            let r = Rect::new(list.x + lk::LIST_PAD, list.y - at + row_top(i), list.w - 2.0 * lk::LIST_PAD, ROW_H);
            if r.y + r.h > list.y && r.y < list.y + list.h {
                row(c, f, r, p, art, i);
            }
        }
    });
    scrollbar(c, list, at, content);
}

fn row(c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect, p: &Player, art: &Art, i: usize) {
    let e = &p.queue.entries()[i];
    let say = row_text(p, i);
    let hot = if i < ROWS {
        let hot = f.item(ROW + i as Id, r);
        f.hand();
        hot
    } else {
        Hot::default()
    };
    // the row that plays keeps its tint under the pointer (`.qi.on` comes after `.qi:hover`)
    c.fill(r, lk::ROW_RADIUS, if say.on { look::accent_at(lk::ROW_ON) } else { lk::ROW_HOVER.fade(hot.hover) });

    let th = Rect::new(r.x + lk::ROW_PAD, r.y + lk::ROW_PAD, lk::THUMB.0, lk::THUMB.1);
    thumb(c, art.thumbs.get(&e.path).filter(|_| !say.bad), th, lk::THUMB_RADIUS, lk::THUMB_BG, |c| {
        if say.bad {
            c.icon(look::icon::NO_VIDEO_SMALL, (th.cx(), th.cy()), lk::BAD_ICON.0, lk::BAD_ICON.1, look::T3, 0.0);
        }
        if let Some(t) = &say.badge {
            badge(c, t, th.x + th.w - lk::BADGE_RIGHT, th.y + th.h - lk::BADGE_BOTTOM);
        }
        if say.watched > lk::PROGRESS_FROM {
            let bar = Rect::new(th.x, th.y + th.h - lk::PROGRESS_H, th.w, lk::PROGRESS_H);
            c.fill(bar, 0.0, lk::PROGRESS_BG);
            c.fill(Rect::new(bar.x, bar.y, bar.w * say.watched, bar.h), 0.0, look::accent());
        }
    });

    let x = th.x + th.w + lk::ROW_GAP;
    let w = (r.x + r.w - lk::ROW_PAD - x).max(0.0);
    let name_line = lk::NAME_FONT.size * lk::NAME_LINE;
    let lines = c.lines(&e.name, lk::NAME_FONT, w).min(lk::NAME_LINES);
    let name = Rect::new(x, th.y + lk::TEXT_TOP, w, name_line * lines as f32);
    c.text_wrapped(&e.name, name, lk::NAME_FONT, if say.on { look::accent_text() } else { look::T1 }, name_line, lk::NAME_LINES);

    let mut meta = Rect::new(x, name.y + name.h + lk::TEXT_GAP, w, line(lk::META_FONT));
    if say.on && !say.bad {
        equaliser(c, f, meta.x, meta.cy() + lk::EQ_H / 2.0, p.playing && !p.buffering);
        let taken = lk::EQ_BARS as f32 * (lk::EQ_BAR_W + lk::EQ_GAP) - lk::EQ_GAP + lk::META_GAP;
        meta = Rect::new(meta.x + taken, meta.y, (meta.w - taken).max(0.0), meta.h);
    }
    c.text_fit(&say.meta, meta, lk::META_FONT, look::T3, Align::Start);
}

/// The three bars of the playing row, their feet on `bottom`; they stand still (as they were at the swing's start) unless `moving`.
fn equaliser(c: &mut Canvas<'_>, f: &mut Frame<'_>, x: f32, bottom: f32, moving: bool) {
    for (i, ahead) in lk::EQ_AHEAD_MS.into_iter().enumerate() {
        let at = (u64::from(ahead) + if moving { f.now } else { 0 }) % u64::from(lk::EQ_MS);
        // low at the start and the end of a swing, full in its middle, eased each way
        let t = at as f32 / lk::EQ_MS as f32 * 2.0;
        let k = lk::EQ_LOW + (1.0 - lk::EQ_LOW) * look::EASE_IN_OUT.ease(if t > 1.0 { 2.0 - t } else { t });
        let h = lk::EQ_H * k;
        c.fill(Rect::new(x + i as f32 * (lk::EQ_BAR_W + lk::EQ_GAP), bottom - h, lk::EQ_BAR_W, h), lk::EQ_RADIUS, look::accent_text());
    }
    if moving {
        f.due(f.now + EQ_FRAME_MS);
    }
}

fn details(c: &mut Canvas<'_>, f: &mut Frame<'_>, body: Rect, p: &Player) {
    let Some(e) = p.queue.current() else { return };
    let (above, side, under) = lk::INFO_PAD;
    let w = (body.w - 2.0 * side).max(0.0);
    let groups = facts(p);
    let name_line = lk::INFO_NAME.size * lk::INFO_NAME_LINE;
    let name_h = c.lines(&e.name, lk::INFO_NAME, w) as f32 * name_line;
    let (title_h, fact_h) = (line(lk::GROUP_TITLE), line(lk::FACT_FONT));
    let group_h = |rows: usize| 1.0 + lk::GROUP_PAD_TOP + title_h + rows as f32 * (lk::GROUP_GAP + fact_h);
    let content = above
        + name_h
        + lk::INFO_HEAD_GAP
        + line(look::BODY)
        + groups.iter().map(|g| lk::INFO_GAP + group_h(g.1.len())).sum::<f32>()
        + lk::INFO_GAP
        + lk::INFO_BUTTON_H
        + under;
    let at = scrolled(f, 1, body.h, content, None);
    f.clipped(c, body, |c, f| {
        let x = body.x + side;
        let mut y = body.y + above - at;
        c.text_wrapped(&e.name, Rect::new(x, y, w, name_h), lk::INFO_NAME, look::T1, name_line, 0);
        y += name_h + lk::INFO_HEAD_GAP;
        c.text_fit(&kind(p), Rect::new(x, y, w, line(look::BODY)), look::BODY, look::T3, Align::Start);
        y += line(look::BODY);
        let mut n = 0;
        for (title, rows) in &groups {
            y += lk::INFO_GAP;
            c.fill(Rect::new(x, y, w, 1.0), 0.0, lk::GROUP_LINE);
            y += 1.0 + lk::GROUP_PAD_TOP;
            c.text(title, Rect::new(x, y, w, title_h), lk::GROUP_TITLE, look::T1, Align::Start);
            y += title_h;
            for (key, value) in rows {
                y += lk::GROUP_GAP;
                c.text_fit(key, Rect::new(x, y, lk::FACT_KEY_W, fact_h), lk::FACT_FONT, look::T3, Align::Start);
                let vr = Rect::new(x + lk::FACT_KEY_W + lk::FACT_GAP, y, (w - lk::FACT_KEY_W - lk::FACT_GAP).max(0.0), fact_h);
                // a value that is cut tells the rest in its hint (the mockup's `title`)
                if c.measure(value, lk::FACT_VALUE_FONT) > vr.w {
                    f.item(FACT + n, vr);
                    f.tip(value.clone());
                }
                c.text_fit(value, vr, lk::FACT_VALUE_FONT, look::T1, Align::End);
                y += fact_h;
                n += 1;
            }
        }
        y += lk::INFO_GAP;
        let plain = Btn { bg: lk::INFO_BUTTON_BG, text: look::T1, font: look::BODY_500, radius: lk::INFO_BUTTON_RADIUS };
        let label = t!("Показать в папке", "Show in folder", ja: "フォルダーに表示", pt: "Mostrar na pasta", zh: "在文件夹中显示");
        button(c, f, SHOW, Rect::new(x, y, w, lk::INFO_BUTTON_H), label, plain, Some((look::icon::FOLDER, lk::INFO_BUTTON_ICON, lk::INFO_BUTTON_GAP)));
    });
    scrollbar(c, body, at, content);
}

pub fn hit(id: Id, ev: Ev, _lay: &Layout, p: &Player) -> Option<Cmd> {
    match ev {
        // the wheel scrolls the open page from anywhere over the panel (wheel away from the user: towards the top)
        Ev::Wheel { dy } => {
            if let Some(side) = p.side {
                scroll_by(page_of(side), -dy * WHEEL);
            }
            None
        }
        Ev::Click { .. } => match id {
            TAB => Some(Cmd::SetSide(Some(Side::Queue))),
            id if id == TAB + 1 => Some(Cmd::SetSide(Some(Side::Details))),
            AUTOPLAY => Some(Cmd::ToggleAutoplay),
            SHOW => Some(Cmd::ShowInFolder),
            id if id >= ROW && ((id - ROW) as usize) < p.queue.len().min(ROWS) => Some(Cmd::PlayIndex((id - ROW) as usize)),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{demo, layout};

    const CLICK: Ev = Ev::Click { x: 0.0, y: 0.0 };

    fn at(state: &str) -> (Player, Layout) {
        let p = demo::player(state);
        let l = layout(look::window::SOLO, &p, 1_000_000);
        (p, l)
    }

    #[test]
    fn every_item_of_the_panel_answers_with_its_command() {
        let (p, l) = at("queue");
        assert_eq!(hit(TAB, CLICK, &l, &p), Some(Cmd::SetSide(Some(Side::Queue))));
        assert_eq!(hit(TAB + 1, CLICK, &l, &p), Some(Cmd::SetSide(Some(Side::Details))));
        assert_eq!(hit(AUTOPLAY, CLICK, &l, &p), Some(Cmd::ToggleAutoplay));
        assert_eq!(hit(SHOW, CLICK, &l, &p), Some(Cmd::ShowInFolder));
        // a row is its index; the model plays or pauses the one that is open
        assert_eq!(hit(ROW, CLICK, &l, &p), Some(Cmd::PlayIndex(0)));
        assert_eq!(hit(ROW + 4, CLICK, &l, &p), Some(Cmd::PlayIndex(4)));
        assert_eq!(hit(ROW + 5, CLICK, &l, &p), None, "the queue has five rows");
        // the panel itself, the header and a cut value only take the pointer
        for id in [ids::SIDE, HEAD, FACT, FACT + 3] {
            assert_eq!(hit(id, CLICK, &l, &p), None, "{id}");
        }
        // nothing but a click is a command
        for ev in [Ev::Down { x: 0.0, y: 0.0 }, Ev::Up, Ev::Double, Ev::Drag { x: 1.0, y: 1.0 }] {
            assert_eq!(hit(ROW + 1, ev, &l, &p), None, "{ev:?}");
        }
        assert!(ROW + ROWS as Id <= ids::SIDE + 1000 && FACT + 16 < ROW, "the ids stay in the panel's thousand");
    }

    #[test]
    fn the_wheel_scrolls_the_open_page_within_what_it_holds() {
        let (queue, l) = at("queue");
        let (info, li) = at("details");
        SCROLL.set(Scroll { at: [0.0; 2], max: [200.0, 90.0], shown: None });
        let wheel = |dy| Ev::Wheel { dy };
        // towards the user: down the list, a row a notch, and no further than its end
        assert_eq!(hit(ROW + 2, wheel(-1.0), &l, &queue), None);
        assert_eq!(SCROLL.get().at, [76.0, 0.0]);
        hit(ids::SIDE, wheel(-5.0), &l, &queue);
        assert_eq!(SCROLL.get().at, [200.0, 0.0]);
        hit(HEAD, wheel(1.0), &l, &queue);
        assert_eq!(SCROLL.get().at, [124.0, 0.0]);
        hit(HEAD, wheel(9.0), &l, &queue);
        assert_eq!(SCROLL.get().at, [0.0, 0.0]);
        // the details scroll on their own
        hit(SHOW, wheel(-3.0), &li, &info);
        assert_eq!(SCROLL.get().at, [0.0, 90.0]);
    }

    #[test]
    fn the_list_is_laid_out_in_rows_and_brings_the_playing_one_into_view() {
        // 8 + 58 + 8 high, 2 apart, 8 under the last
        assert_eq!((ROW_H, row_top(0), row_top(3)), (74.0, 0.0, 228.0));
        assert_eq!((rows_height(0), rows_height(1), rows_height(5)), (0.0, 82.0, 386.0));
        // five rows fit the mockup's window: 652 less the tabs (52 + 34 + 8) and the header (2 + 18 + 8)
        assert!(rows_height(5) < 652.0 - 122.0);
        // in a view of 300: a row in view stays, one above comes to the top, one under comes to the bottom with the padding
        assert_eq!(reveal(0.0, 300.0, 2), 0.0);
        assert_eq!(reveal(200.0, 300.0, 1), 76.0);
        assert_eq!(reveal(0.0, 300.0, 9), 9.0 * 76.0 + 82.0 - 300.0);
        assert_eq!((page_of(Side::Queue), page_of(Side::Details)), (0, 1));
    }

    #[test]
    fn the_rows_say_what_the_mockups_do() {
        // under `cargo test` the texts are Russian
        let (p, _) = at("queue");
        let rows: Vec<RowText> = (0..5).map(|i| row_text(&p, i)).collect();
        let said: Vec<(Option<&str>, &str)> = rows.iter().map(|r| (r.badge.as_deref(), r.meta.as_str())).collect();
        assert_eq!(
            said,
            [
                (Some("12:48"), "Пауза"),
                (Some("03:27"), "1080p · 212 МБ"),
                (Some("01:15"), "1080p · 150 МБ"),
                (Some("00:42"), "1440p · 59,8 МБ"),
                (Some("08:05"), "1800p · 594 МБ"),
            ]
        );
        assert_eq!(rows.iter().map(|r| (r.on, r.bad)).collect::<Vec<_>>(), [(true, false), (false, false), (false, false), (false, false), (false, false)]);
        // 04:37 of 12:48; the three places of `VP:329`, one of them the file's end; a file never opened has no line
        let watched: Vec<f32> = rows.iter().map(|r| (r.watched * 1000.0).round() / 1000.0).collect();
        assert_eq!(watched, [0.361, 0.618, 0.0, 1.0, 0.082]);
        assert_eq!(row_text(&demo::player("playing"), 0).meta, "Сейчас играет");
        // a file that was tried and failed
        let bad = demo::player("unsupported");
        let r = row_text(&bad, 1);
        assert_eq!((r.on, r.bad, r.badge.as_deref(), r.meta.as_str(), r.watched), (true, true, Some("—"), "Формат не поддерживается", 0.0));
        assert_eq!(row_text(&bad, 0).meta, "1080p · 402 МБ");
        // a file nobody knows anything of has its size alone
        assert_eq!(row_facts(&bad, 1), (None, None));
        assert_eq!(row_facts(&p, 0), (Some(768.0), Some(2160)));
    }

    #[test]
    fn the_details_list_what_is_known_and_nothing_else() {
        let (p, _) = at("details");
        let groups = facts(&p);
        assert_eq!(groups.iter().map(|g| g.0).collect::<Vec<_>>(), ["Файл", "Видео", "Звук", "Воспроизведение"]);
        let rows = |i: usize| groups[i].1.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>();
        // the date is the machine's own time zone's, so only its place is checked
        let file = rows(0);
        assert_eq!((file[0], file[1], file[2].0, file[3]), (("Папка", r"C:\Users\Daniiar\Videos"), ("Размер", "4,09 ГБ"), "Изменён", ("Длительность", "12:48")));
        assert_eq!(
            rows(1),
            [("Кодек", "HEVC (H.265) · 10 бит"), ("Разрешение", "3840 × 2160"), ("Кадров/с", "60 fps"), ("Битрейт", "42,6 Мбит/с"), ("HDR", "HDR10")]
        );
        assert_eq!(rows(2), [("Дорожка", "English"), ("Формат", "AAC · 5.1 · 48 kHz")]);
        // no decoder row (the engine cannot tell) and the renderer that really draws
        assert_eq!(rows(3), [("Рендер", "Direct2D · Direct3D 11")]);
        assert_eq!(kind(&p), "Видео MP4 · 4K");
        // a file that does not play: where it is, how big, and the codec the error named
        let bad = demo::player("unsupported");
        let g = facts(&bad);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].1, [("Папка", r"D:\Camera".to_owned()), ("Размер", "86,4 МБ".to_owned()), ("Кодек", "Indeo 5".to_owned())]);
        assert_eq!(kind(&bad), "Видео AVI");
        assert!(facts(&demo::player("nothing-open")).is_empty());
    }

    #[test]
    fn sizes_dates_and_rates_are_written_for_the_language() {
        assert_eq!([size_text(0), size_text(1023), size_text(1024), size_text(1536)], ["0 Б", "1023 Б", "1,00 КБ", "1,50 КБ"]);
        assert_eq!(size_text((39.3 * 1024.0 * 1024.0 * 1024.0) as u64), "39,3 ГБ");
        // three figures also where rounding would make four
        assert_eq!(size_text((99.97 * 1024.0 * 1024.0) as u64), "100 МБ");
        assert_eq!((count_text(1), count_text(5)), ("1 видео".to_owned(), "5 видео".to_owned()));
        assert_eq!((bitrate_text(8_200_000), bitrate_text(640_000)), ("8,2 Мбит/с".to_owned(), "640 кбит/с".to_owned()));
        assert_eq!((fps_text(24.0), fps_text(23.976), fps_text(29.97)), ("24 fps".to_owned(), "23,98 fps".to_owned(), "29,97 fps".to_owned()));
        let when = [2026, 11, 12, 23, 41];
        assert_eq!(date_text(when, Lang::En), "Nov 12, 2026, 23:41");
        assert_eq!(date_text(when, Lang::Ru), "12 нояб. 2026 г., 23:41");
        assert_eq!(date_text(when, Lang::Pt), "12 de nov. de 2026, 23:41");
        assert_eq!(date_text([2026, 9, 2, 7, 5], Lang::Ja), "2026/09/02 07:05");
        // the machine's clock is within a day of UTC, and a time before 1601 is none
        let here = local(1_794_526_860).unwrap();
        assert_eq!((here[0], here[1]), (2026, 11));
        assert!((11..=13).contains(&here[2]));
        assert_eq!(local(i64::MIN), None);
    }
}
