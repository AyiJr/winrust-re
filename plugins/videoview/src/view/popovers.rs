//! Step 2.3. The three popovers: speed, subtitles and audio, and "More".
//!
//! `draw` paints the one that is open (`p.pop`) with its bottom right corner at `lay.pop`, as wide as `look::pop` says and as high
//! as its rows; `hit` answers a row with its command.
//!
//! Under the open popover lies a backdrop over the whole stage (`VP:209`): a click anywhere beside the popover, on a control
//! too, only closes it. An item's id says what it is, so `hit` needs no geometry.
use winrust_ui::{
    frame::{Frame, Hot, Id},
    gfx::{Align, Canvas, Font, Rect},
};

use super::top::focus_ring;
use super::{Art, Ev, Layout, ids};
use crate::look::{self, icon, pop as lk};
use crate::model::Player;
use crate::time;
use crate::types::{Aspect, Cmd, Pop, Side, SubSize, rule};

/// The stage under the popover: a click closes it.
const BACKDROP: Id = ids::POPOVERS;
/// The popover's own plate: a click between its rows is nothing (and does not reach the backdrop).
const BODY: Id = ids::POPOVERS + 1;
/// Speed `i` of `rule::SPEEDS`.
const SPEED: Id = ids::POPOVERS + 10;
/// Audio track `i` of `Media::audio`.
const AUDIO: Id = ids::POPOVERS + 100;
/// "Off", and after it subtitle source `i` of `Player::sub_sources` as `SUB_OFF + 1 + i`.
const SUB_OFF: Id = ids::POPOVERS + 200;
const ADD_SUBS: Id = ids::POPOVERS + 300;
/// Subtitle size `i`: small, medium, large.
const SIZE: Id = ids::POPOVERS + 310;
const DELAY_DOWN: Id = ids::POPOVERS + 320;
const DELAY_UP: Id = ids::POPOVERS + 321;
/// Row `i` of `more_rows`.
const MORE: Id = ids::POPOVERS + 400;

const SIZES: [SubSize; 3] = [SubSize::Small, SubSize::Medium, SubSize::Large];

// the tweens: a popover's entry (keyed by `ids::POPOVERS`, one slot a popover) and a row's hover (keyed by its id)
const SLOT_IN: u8 = 2;
const SLOT_HOVER: u8 = 5;
const SLOT_ON: u8 = 6;

// look: the height of a line of text is the mockup's `line-height: normal`, which for Inter is 1.21 of the size (13 px: 16,
// 12 px: 15)
const LINE: f32 = 1.21;
// look: `.btn:hover` is `filter: brightness(1.12)`, which changes nothing on the ink's translucent fill; the delay's two buttons
// answer the pointer with this instead of `ink(.08)`
const DELAY_BUTTON_HOVER: f32 = 0.13;

fn line(f: Font) -> f32 {
    (f.size * LINE).round()
}

/// A group's label with its margins (`.mlb`).
fn label_h() -> f32 {
    lk::LABEL_MARGIN.0 + line(lk::LABEL_FONT) + lk::LABEL_MARGIN.2
}

/// A separator with its margins.
fn sep_h(margin: f32) -> f32 {
    2.0 * margin + 1.0
}

/// The speed popover with `n` speeds: the label and the rows. The mockup's "keep pitch" switch and the separator over it are not
/// here (PLAN 2.2, item 34).
fn speed_h(n: usize) -> f32 {
    2.0 * lk::PAD + label_h() + n as f32 * lk::ROW_H
}

/// The "More" popover.
fn more_h(rows: usize, seps: usize) -> f32 {
    2.0 * lk::PAD + rows as f32 * lk::ROW_H + seps as f32 * sep_h(lk::SEP_MARGIN.1)
}

/// The two columns of the subtitles popover: `audio` two-line rows at the left; at the right "Off", `subs` sources and "Add file".
fn subs_columns_h(audio: usize, subs: usize) -> f32 {
    label_h() + (audio as f32 * lk::ROW_H_TWO).max((subs + 2) as f32 * lk::ROW_H)
}

/// The size row: the segmented control in its padding.
fn size_row_h() -> f32 {
    lk::OPTION_PAD_Y[0].0 + lk::SEG_H + 2.0 * lk::SEG_PAD + lk::OPTION_PAD_Y[0].1
}

/// What stands in the delay row: its label over a hint of `hint_lines` lines, or the buttons if they are higher.
fn delay_inner_h(hint_lines: usize) -> f32 {
    (line(lk::ROW_FONT) + lk::ROW_LINES_GAP + hint_lines as f32 * line(lk::ROW_SUB)).max(lk::DELAY_BUTTON.1)
}

/// The subtitles popover, whole.
fn subs_h(audio: usize, subs: usize, hint_lines: usize) -> f32 {
    let delay = lk::OPTION_PAD_Y[1].0 + delay_inner_h(hint_lines) + lk::OPTION_PAD_Y[1].1;
    2.0 * lk::SUBS_PAD + subs_columns_h(audio, subs) + sep_h(lk::SUBS_SEP_MARGIN.1) + size_row_h() + delay
}

/// The popover `w` x `h` whose bottom right corner is `corner`.
fn plate_rect(corner: (f32, f32), w: f32, h: f32) -> Rect {
    Rect::new(corner.0 - w, corner.1 - h, w, h)
}

/// The speeds the menu lists: those of `rule::SPEEDS` the engine takes, each with its place in that list.
fn speeds(p: &Player) -> impl Iterator<Item = (usize, f32)> + '_ {
    rule::SPEEDS.iter().copied().enumerate().filter(|(_, s)| (p.rate.0..=p.rate.1).contains(s))
}

/// A row of "More" (`VP:501-514`).
struct More {
    icon: &'static str,
    label: &'static str,
    /// The key that does the same, when there is one.
    key: &'static str,
    /// The row's switch is on: its icon is in the accent and "On" stands in the key's place.
    on: bool,
    cmd: Cmd,
    /// A separator stands over it.
    sep: bool,
}

fn more_rows(p: &Player) -> [More; 8] {
    let row = |icon, label, key, on, cmd| More { icon, label, key, on, cmd, sep: false };
    let ab = match p.ab {
        None => t!("Повтор отрезка: начало", "A–B loop: set start", ja: "A–B ループ: 開始を設定", pt: "Repetição A–B: definir início", zh: "A–B 循环：设置起点"),
        Some(ab) if ab.b.is_none() => t!("Повтор отрезка: конец", "A–B loop: set end", ja: "A–B ループ: 終了を設定", pt: "Repetição A–B: definir fim", zh: "A–B 循环：设置终点"),
        Some(_) => t!("Убрать повтор отрезка", "Clear A–B loop", ja: "A–B ループを解除", pt: "Remover repetição A–B", zh: "取消 A–B 循环"),
    };
    let aspect = if p.aspect == Aspect::Fill {
        t!("Вписать в окно", "Fit to window", ja: "ウィンドウに合わせる", pt: "Ajustar à janela", zh: "适应窗口")
    } else {
        t!("Заполнить окно", "Fill the window", ja: "ウィンドウいっぱいに表示", pt: "Preencher a janela", zh: "填满窗口")
    };
    [
        row(icon::SAVE_FRAME, t!("Сохранить кадр", "Save frame", ja: "フレームを保存", pt: "Salvar quadro", zh: "保存帧"), "S", false, Cmd::SaveFrame),
        row(icon::LOOP, t!("Повторять видео", "Loop video", ja: "動画をリピート", pt: "Repetir vídeo", zh: "循环播放视频"), "L", p.looping, Cmd::ToggleLoop),
        row(icon::AB_LOOP, ab, "", p.ab.is_some_and(|ab| ab.b.is_some()), Cmd::AbStep),
        More { sep: true, ..row(icon::ASPECT, aspect, "", false, Cmd::ToggleAspect) },
        row(icon::AMBIENT, t!("Фоновая подсветка", "Ambient glow", ja: "アンビエントライト", pt: "Luz ambiente", zh: "氛围光"), "", p.ambient, Cmd::ToggleAmbient),
        row(icon::ON_TOP, t!("Поверх всех окон", "Always on top", ja: "常に手前に表示", pt: "Sempre visível", zh: "置顶显示"), "", p.on_top, Cmd::ToggleOnTop),
        More { sep: true, ..row(icon::FOLDER, t!("Показать в папке", "Show in folder", ja: "フォルダーに表示", pt: "Mostrar na pasta", zh: "在文件夹中显示"), "", false, Cmd::ShowInFolder) },
        row(icon::INFO, t!("Сведения о файле", "File details", ja: "ファイルの詳細", pt: "Detalhes do arquivo", zh: "文件详情"), "I", false, Cmd::SetSide(Some(Side::Details))),
    ]
}

/// `.pop`: the plate of a popover, with its two hairlines and its shadow (`VP:47`).
fn plate(c: &mut Canvas<'_>, r: Rect, radius: f32) {
    c.shadow(r, radius, lk::SHADOW.dy, lk::SHADOW.blur, lk::SHADOW.c);
    c.ring(r.inset(-1.0), radius + 1.0, 1.0, lk::RING_OUT);
    c.fill(r, radius, look::MENU);
    c.ring(r, radius, 1.0, lk::RING_IN);
}

/// `.mib`: names row `id` and paints its hover.
fn row(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect) -> Hot {
    let hot = f.focusable(id, r);
    f.hand();
    let hover = f.tween(id, SLOT_HOVER, f32::from(f.hover == Some(id)), lk::ROW_HOVER_MS, look::EASE_CSS);
    c.fill(r, lk::ROW_RADIUS, lk::ROW_HOVER.fade(hover));
    focus_ring(c, r, lk::ROW_RADIUS, hot);
    hot
}

/// The check mark at the right end of a chosen row; its room is kept in every row. Returns where the row's text must end.
fn check(c: &mut Canvas<'_>, r: Rect, on: bool) -> f32 {
    let x = r.x + r.w - lk::ROW_PAD - lk::CHECK.0;
    if on {
        c.icon(icon::CHECK, (x + lk::CHECK.0 / 2.0, r.cy()), lk::CHECK.0, lk::CHECK.1, look::accent_text(), 0.0);
    }
    x - lk::ROW_GAP
}

/// A group's label at `y` in a column from `x`, `w` wide; returns where the rows begin.
fn label(c: &mut Canvas<'_>, text: &str, x: f32, y: f32, w: f32) -> f32 {
    let at = Rect::new(x + lk::LABEL_MARGIN.1, y + lk::LABEL_MARGIN.0, (w - 2.0 * lk::LABEL_MARGIN.1).max(0.0), line(lk::LABEL_FONT));
    c.text_fit(text, at, lk::LABEL_FONT, look::T3, Align::Start);
    y + label_h()
}

fn row_font(on: bool) -> Font {
    if on { lk::ROW_FONT_ON } else { lk::ROW_FONT }
}

fn draw_speed(c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect, p: &Player) {
    let inner = r.inset(lk::PAD);
    let mut y = label(c, t!("Скорость", "Speed", ja: "速度", pt: "Velocidade", zh: "速度"), inner.x, inner.y, inner.w);
    let normal = t!("Обычная", "Normal", ja: "標準", pt: "Normal", zh: "正常");
    for (i, v) in speeds(p) {
        let at = Rect::new(inner.x, y, inner.w, lk::ROW_H);
        row(c, f, SPEED + i as Id, at);
        let on = (p.speed - v).abs() < 1e-3;
        let mut end = check(c, at, on);
        if v == 1.0 {
            let w = c.measure(normal, lk::ROW_SUB).ceil();
            c.text(normal, Rect::new(end - w, at.y, w, at.h), lk::ROW_SUB, look::T3, Align::End);
            end -= w + lk::ROW_GAP;
        }
        let x = at.x + lk::ROW_PAD;
        c.text_fit(&time::speed(v, lang!()), Rect::new(x, at.y, (end - x).max(0.0), at.h), row_font(on).tabular(), look::T1, Align::Start);
        y += lk::ROW_H;
    }
}

/// The lines the delay's hint takes in `w` (one or two).
fn hint_lines(c: &mut Canvas<'_>, hint: &str, w: f32) -> usize {
    if c.measure(hint, lk::ROW_SUB) <= w { 1 } else { 2 }
}

/// The room of the label of an option row of the subtitles popover: what the control and the paddings leave of the popover.
fn option_label_w() -> f32 {
    lk::SUBS_W - 2.0 * lk::SUBS_PAD - 2.0 * lk::OPTION_PAD_SIDE - lk::OPTION_CONTROL_W - lk::OPTION_GAP
}

fn delay_hint() -> &'static str {
    t!("Если текст спешит или отстаёт", "If the text runs early or late", ja: "字幕が早い、または遅いとき", pt: "Se o texto adianta ou atrasa", zh: "字幕过早或过晚时")
}

/// One of the delay's two buttons (`VP:227`).
fn delay_button(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect, sign: &str) {
    let hot = f.focusable(id, r);
    f.hand();
    let hover = f.tween(id, SLOT_HOVER, f32::from(f.hover == Some(id)), look::btn::HOVER_MS, look::EASE_CSS);
    let bg = lk::DELAY_BUTTON_BG.mix(look::ink(DELAY_BUTTON_HOVER), hover);
    c.transformed(r.cx(), r.cy(), 1.0 - (1.0 - look::btn::PRESS_SCALE) * hot.press, 0.0, 0.0, |c| {
        c.fill(r, lk::DELAY_BUTTON_RADIUS, bg);
        c.text(sign, r, look::BODY_600, look::T1, Align::Center);
    });
    focus_ring(c, r, lk::DELAY_BUTTON_RADIUS, hot);
}

fn draw_subs(c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect, p: &Player) {
    let inner = r.inset(lk::SUBS_PAD);
    let col_w = (inner.w - lk::SUBS_COLUMN_GAP) / 2.0;
    let audio = p.media.as_ref().map_or(&[][..], |m| &m.audio[..]);
    let sources = p.sub_sources();
    let columns_h = subs_columns_h(audio.len(), sources.len());

    // the audio tracks: a name over the format's line
    let mut y = label(c, t!("Звук", "Audio", ja: "音声", pt: "Áudio", zh: "音频"), inner.x, inner.y, col_w);
    let two = line(lk::ROW_FONT) + lk::ROW_LINES_GAP + line(lk::ROW_SUB);
    for (i, track) in audio.iter().enumerate() {
        let at = Rect::new(inner.x, y, col_w, lk::ROW_H_TWO);
        row(c, f, AUDIO + i as Id, at);
        let on = p.audio == i;
        let (x, end) = (at.x + lk::ROW_PAD, check(c, at, on));
        let (w, top) = ((end - x).max(0.0), at.y + (at.h - two) / 2.0);
        c.text_fit(&track.label, Rect::new(x, top, w, line(lk::ROW_FONT)), row_font(on), look::T1, Align::Start);
        c.text_fit(&track.detail, Rect::new(x, top + line(lk::ROW_FONT) + lk::ROW_LINES_GAP, w, line(lk::ROW_SUB)), lk::ROW_SUB, look::T3, Align::Start);
        y += lk::ROW_H_TWO;
    }

    // the subtitles: off, the file's tracks and the files beside it, and the way to add one; behind a hairline at the column's left
    let right = Rect::new(inner.x + col_w + lk::SUBS_COLUMN_GAP, inner.y, col_w, columns_h);
    c.fill(Rect::new(right.x - 1.0, right.y, 1.0, right.h), 0.0, lk::SEP);
    let (x0, w0) = (right.x + lk::SUBS_COLUMN_PAD, right.w - lk::SUBS_COLUMN_PAD);
    let mut y = label(c, t!("Субтитры", "Subtitles", ja: "字幕", pt: "Legendas", zh: "字幕"), x0, right.y, w0);
    let off = t!("Выключены", "Off", ja: "オフ", pt: "Desativadas", zh: "关闭");
    let list = std::iter::once((None, off)).chain(sources.iter().map(|(src, name)| (Some(src), name.as_str())));
    for (i, (src, name)) in list.enumerate() {
        let at = Rect::new(x0, y, w0, lk::ROW_H);
        row(c, f, SUB_OFF + i as Id, at);
        let on = p.sub.as_ref() == src;
        let (x, end) = (at.x + lk::ROW_PAD, check(c, at, on));
        c.text_fit(name, Rect::new(x, at.y, (end - x).max(0.0), at.h), row_font(on), look::T1, Align::Start);
        y += lk::ROW_H;
    }
    let at = Rect::new(x0, y, w0, lk::ROW_H);
    row(c, f, ADD_SUBS, at);
    c.icon(icon::PLUS, (at.x + lk::ROW_PAD + lk::ADD_ICON.0 / 2.0, at.cy()), lk::ADD_ICON.0, lk::ADD_ICON.1, look::T2, 0.0);
    let x = at.x + lk::ROW_PAD + lk::ADD_ICON.0 + lk::ROW_GAP;
    let add = t!("Добавить файл…", "Add file…", ja: "ファイルを追加…", pt: "Adicionar arquivo…", zh: "添加文件…");
    c.text_fit(add, Rect::new(x, at.y, (at.x + at.w - lk::ROW_PAD - x).max(0.0), at.h), lk::ROW_FONT, look::T2, Align::Start);

    let mut y = inner.y + columns_h + lk::SUBS_SEP_MARGIN.1;
    c.fill(Rect::new(inner.x + lk::SUBS_SEP_MARGIN.0, y, inner.w - 2.0 * lk::SUBS_SEP_MARGIN.0, 1.0), 0.0, lk::SEP);
    y += 1.0 + lk::SUBS_SEP_MARGIN.1;

    // size and delay: dimmed while no subtitles show, and still there to be set
    let (x, control_x) = (inner.x + lk::OPTION_PAD_SIDE, inner.x + inner.w - lk::OPTION_PAD_SIDE - lk::OPTION_CONTROL_W);
    let label_w = option_label_w();
    let hint = delay_hint();
    let lines = hint_lines(c, hint, label_w);
    c.faded(if p.sub.is_some() { 1.0 } else { lk::OPTION_OFF }, |c| {
        // the size: a segmented control
        let trough = Rect::new(control_x, y + lk::OPTION_PAD_Y[0].0, lk::OPTION_CONTROL_W, lk::SEG_H + 2.0 * lk::SEG_PAD);
        c.text_fit(t!("Размер", "Size", ja: "サイズ", pt: "Tamanho", zh: "大小"), Rect::new(x, trough.y, label_w, trough.h), lk::ROW_FONT, look::T1, Align::Start);
        c.fill(trough, lk::SEG_RADIUS, look::SEG);
        let names = [
            t!("Мелкие", "Small", ja: "小", pt: "Pequenas", zh: "小"),
            t!("Средние", "Medium", ja: "中", pt: "Médias", zh: "中"),
            t!("Крупные", "Large", ja: "大", pt: "Grandes", zh: "大"),
        ];
        let w = (trough.w - 2.0 * lk::SEG_PAD - 2.0 * lk::SEG_GAP) / 3.0;
        for (i, name) in names.into_iter().enumerate() {
            let id = SIZE + i as Id;
            let at = Rect::new(trough.x + lk::SEG_PAD + i as f32 * (w + lk::SEG_GAP), trough.y + lk::SEG_PAD, w, lk::SEG_H);
            let hot = f.focusable(id, at);
            f.hand();
            let on = f.tween(id, SLOT_ON, f32::from(p.sub_size == SIZES[i]), lk::SEG_MS, look::EASE_CSS);
            let hover = f.tween(id, SLOT_HOVER, f32::from(f.hover == Some(id)), lk::SEG_MS, look::EASE_CSS);
            c.faded(on, |c| {
                c.shadow(at, lk::SEG_OPTION_RADIUS, lk::SEG_ON_SHADOW.dy, lk::SEG_ON_SHADOW.blur, lk::SEG_ON_SHADOW.c);
                c.fill(at, lk::SEG_OPTION_RADIUS, look::seg_on());
            });
            c.text(name, at, lk::SEG_FONT, look::T2.mix(look::T1, on.max(hover)), Align::Center);
            focus_ring(c, at, lk::SEG_OPTION_RADIUS, hot);
        }
        let y = y + size_row_h() + lk::OPTION_PAD_Y[1].0;

        // the delay: a button at each end of the value
        let h = delay_inner_h(lines);
        let top = y + (h - (line(lk::ROW_FONT) + lk::ROW_LINES_GAP + lines as f32 * line(lk::ROW_SUB))) / 2.0;
        c.text_fit(t!("Задержка", "Delay", ja: "遅延", pt: "Atraso", zh: "延迟"), Rect::new(x, top, label_w, line(lk::ROW_FONT)), lk::ROW_FONT, look::T1, Align::Start);
        let under = Rect::new(x, top + line(lk::ROW_FONT) + lk::ROW_LINES_GAP, label_w, lines as f32 * line(lk::ROW_SUB));
        c.text_wrapped(hint, under, lk::ROW_SUB, look::T3, line(lk::ROW_SUB), lines);
        let control = Rect::new(control_x, y + (h - lk::DELAY_BUTTON.1) / 2.0, lk::OPTION_CONTROL_W, lk::DELAY_BUTTON.1);
        let (bw, bh) = lk::DELAY_BUTTON;
        delay_button(c, f, DELAY_DOWN, Rect::new(control.x, control.y, bw, bh), "−");
        delay_button(c, f, DELAY_UP, Rect::new(control.x + control.w - bw, control.y, bw, bh), "+");
        c.text(&time::delay(p.sub_delay), control, lk::DELAY_FONT, look::T1, Align::Center);
    });
}

fn draw_more(c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect, p: &Player) {
    let inner = r.inset(lk::PAD);
    let on_text = t!("Вкл.", "On", ja: "オン", pt: "Ativado", zh: "开");
    let mut y = inner.y;
    for (i, m) in more_rows(p).iter().enumerate() {
        if m.sep {
            c.fill(Rect::new(inner.x + lk::SEP_MARGIN.0, y + lk::SEP_MARGIN.1, inner.w - 2.0 * lk::SEP_MARGIN.0, 1.0), 0.0, lk::SEP);
            y += sep_h(lk::SEP_MARGIN.1);
        }
        let at = Rect::new(inner.x, y, inner.w, lk::ROW_H);
        row(c, f, MORE + i as Id, at);
        let tint = if m.on { look::accent_text() } else { look::T2 };
        c.icon(m.icon, (at.x + lk::ROW_PAD + lk::MORE_ICON.0 / 2.0, at.cy()), lk::MORE_ICON.0, lk::MORE_ICON.1, tint, 0.0);
        // at the right: "On" for a switch that is on, else the key
        let (hint, font, colour) = if m.on { (on_text, lk::MORE_ON_FONT, look::accent_text()) } else { (m.key, lk::ROW_SUB, look::T3) };
        let mut end = at.x + at.w - lk::ROW_PAD;
        if !hint.is_empty() {
            let w = c.measure(hint, font).ceil();
            c.text(hint, Rect::new(end - w, at.y, w, at.h), font, colour, Align::End);
            end -= w + lk::ROW_GAP;
        }
        let x = at.x + lk::ROW_PAD + lk::MORE_ICON.0 + lk::ROW_GAP;
        c.text_fit(m.label, Rect::new(x, at.y, (end - x).max(0.0), at.h), lk::ROW_FONT, look::T1, Align::Start);
        y += lk::ROW_H;
    }
}

pub fn draw(c: &mut Canvas<'_>, f: &mut Frame<'_>, lay: &Layout, p: &Player, _art: &Art) {
    // each popover comes in by itself (`vp_pop`) and goes at once
    let mut entry = [0.0; 3];
    for (slot, pop) in [Pop::Speed, Pop::Subs, Pop::More].into_iter().enumerate() {
        let open = p.pop == Some(pop) && lay.pop.is_some();
        entry[slot] = f.tween(ids::POPOVERS, SLOT_IN + slot as u8, f32::from(open), if open { lk::IN_MS } else { 0 }, look::EASE);
    }
    let (Some(pop), Some(corner)) = (p.pop, lay.pop) else { return };
    f.item(BACKDROP, lay.stage);
    let (r, radius, k) = match pop {
        Pop::Speed => (plate_rect(corner, lk::SPEED_W, speed_h(speeds(p).count())), lk::RADIUS, entry[0]),
        Pop::Subs => {
            let lines = hint_lines(c, delay_hint(), option_label_w());
            let audio = p.media.as_ref().map_or(0, |m| m.audio.len());
            (plate_rect(corner, lk::SUBS_W, subs_h(audio, p.sub_sources().len(), lines)), lk::SUBS_RADIUS, entry[1])
        }
        Pop::More => {
            let rows = more_rows(p);
            (plate_rect(corner, lk::MORE_W, more_h(rows.len(), rows.iter().filter(|m| m.sep).count())), lk::RADIUS, entry[2])
        }
    };
    f.item(BODY, r);
    c.faded(k, |c| {
        c.transformed(r.x + r.w, r.y + r.h, lk::IN_SCALE + (1.0 - lk::IN_SCALE) * k, 0.0, (1.0 - k) * lk::IN_RISE, |c| {
            plate(c, r, radius);
            match pop {
                Pop::Speed => draw_speed(c, f, r, p),
                Pop::Subs => draw_subs(c, f, r, p),
                Pop::More => draw_more(c, f, r, p),
            }
        });
    });
}

pub fn hit(id: Id, ev: Ev, _lay: &Layout, p: &Player) -> Option<Cmd> {
    let Ev::Click { .. } = ev else { return None };
    let n = (id - ids::POPOVERS) as usize;
    let at = |base: Id| n - (base - ids::POPOVERS) as usize;
    match id {
        BACKDROP => Some(Cmd::ClosePop),
        ADD_SUBS => Some(Cmd::AddSubs),
        DELAY_DOWN => Some(Cmd::SubDelayStep(-1)),
        DELAY_UP => Some(Cmd::SubDelayStep(1)),
        SUB_OFF => Some(Cmd::SetSub(None)),
        _ if (SPEED..AUDIO).contains(&id) => rule::SPEEDS.get(at(SPEED)).map(|s| Cmd::SetSpeed(*s)),
        _ if (AUDIO..SUB_OFF).contains(&id) => p.media.as_ref().filter(|m| at(AUDIO) < m.audio.len()).map(|_| Cmd::SetAudio(at(AUDIO))),
        _ if (SUB_OFF..ADD_SUBS).contains(&id) => p.sub_sources().into_iter().nth(at(SUB_OFF) - 1).map(|(src, _)| Cmd::SetSub(Some(src))),
        _ if (SIZE..DELAY_DOWN).contains(&id) => SIZES.get(at(SIZE)).map(|s| Cmd::SetSubSize(*s)),
        _ if id >= MORE => more_rows(p).into_iter().nth(at(MORE)).map(|m| m.cmd),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{demo, layout, top::items};
    use super::*;

    const SOLO: (f32, f32) = look::window::SOLO;
    const CLICK: Ev = Ev::Click { x: 0.0, y: 0.0 };

    fn at(state: &str) -> (Player, Layout) {
        (demo::player(state), layout(SOLO, &demo::player(state), 1_000_000))
    }

    /// The items of the open popover, without the picture, the controls and the window buttons.
    fn own(state: &str) -> Vec<(Id, Rect)> {
        items(state, SOLO).into_iter().filter(|(id, _)| (ids::POPOVERS..ids::POPOVERS + 1000).contains(id)).collect()
    }

    #[test]
    fn the_heights_are_the_sums_of_the_mockups_rows() {
        // a label is 6 + 15 + 4; six speeds of 34 in 6 of padding
        assert_eq!((label_h(), speed_h(6)), (25.0, 241.0));
        // eight rows and two separators of 5 + 1 + 5
        assert_eq!(more_h(8, 2), 306.0);
        // two audio tracks of 44 against off, two tracks and "add" of 34: the right column is the higher one
        assert_eq!((subs_columns_h(2, 2), subs_columns_h(4, 0)), (161.0, 201.0));
        // 2 + 34 + 4, and 4 + 32 + 4 with a hint of one line (16 + 1 + 15 over the buttons' 30), 15 more with two
        assert_eq!((size_row_h(), delay_inner_h(1), delay_inner_h(2), delay_inner_h(0)), (40.0, 32.0, 47.0, 30.0));
        assert_eq!((subs_h(2, 2, 1), subs_h(2, 2, 2)), (274.0, 289.0));
        // the label of an option has what the 216 of its control leave
        assert_eq!(option_label_w(), 162.0);
        assert_eq!(plate_rect((1010.0, 566.0), 200.0, 241.0), Rect::new(810.0, 325.0, 200.0, 241.0));
    }

    #[test]
    fn the_speed_popover_lists_the_speeds_over_the_buttons() {
        let all = own("speed");
        // the backdrop is the stage, the plate hangs from the layout's corner, and a row a speed follows
        assert_eq!(all[0], (BACKDROP, Rect::new(0.0, 0.0, 1160.0, 652.0)));
        assert_eq!(all[1], (BODY, Rect::new(810.0, 325.0, 200.0, 241.0)));
        let rows: Vec<(Id, Rect)> = (0..6).map(|i| (SPEED + i, Rect::new(816.0, 356.0 + 34.0 * i as f32, 188.0, 34.0))).collect();
        assert_eq!(all[2..], rows[..]);
        // an engine that does not go under 0.75 has no row for 0.5, and the rows keep their speeds
        let (mut p, lay) = at("speed");
        p.rate = (0.75, 2.0);
        assert_eq!(speeds(&p).map(|(i, _)| i).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
        assert_eq!(hit(SPEED + 4, CLICK, &lay, &p), Some(Cmd::SetSpeed(1.5)));
        assert_eq!((hit(SPEED, CLICK, &lay, &p), hit(SPEED + 6, CLICK, &lay, &p)), (Some(Cmd::SetSpeed(0.5)), None));
    }

    #[test]
    fn the_subtitles_popover_has_two_columns_and_two_options() {
        let all = own("subs-audio");
        let rect = |id: Id| all.iter().find(|(i, _)| *i == id).map(|(_, r)| *r);
        // 420 wide, 60 from the stage's edge; in Russian the delay's hint takes two lines
        let body = rect(BODY).unwrap();
        assert_eq!((body.x, body.w, body.y + body.h), (680.0, 420.0, 566.0));
        assert!([274.0, 289.0].contains(&body.h), "{}", body.h);
        // the audio rows at the left, 199 wide; the subtitle rows in the right column's 193
        assert_eq!((rect(AUDIO), rect(AUDIO + 1)), (Some(Rect::new(688.0, body.y + 33.0, 199.0, 44.0)), Some(Rect::new(688.0, body.y + 77.0, 199.0, 44.0))));
        assert_eq!(rect(AUDIO + 2), None);
        for i in 0..3 {
            assert_eq!(rect(SUB_OFF + i), Some(Rect::new(899.0, body.y + 33.0 + 34.0 * i as f32, 193.0, 34.0)), "{i}");
        }
        assert_eq!(rect(ADD_SUBS), Some(Rect::new(899.0, body.y + 135.0, 193.0, 34.0)));
        // the three sizes share the 216 of the control: 3 + 68.67 + 2 + 68.67 + 2 + 68.67 + 3
        let (first, last) = (rect(SIZE).unwrap(), rect(SIZE + 2).unwrap());
        assert_eq!((first.x, first.y, first.h), (871.0, body.y + 191.0, 28.0));
        assert!((first.w - 68.67).abs() < 0.01 && (last.x + last.w - 1081.0).abs() < 0.01);
        // the delay's buttons at the two ends of the same 216, under the sizes
        let (down, up) = (rect(DELAY_DOWN).unwrap(), rect(DELAY_UP).unwrap());
        assert_eq!((down.x, down.w, down.h, up.x + up.w, down.y), (868.0, 32.0, 30.0, 1084.0, up.y));
        assert!(down.y > first.y + first.h && down.y + down.h < body.y + body.h);
    }

    #[test]
    fn a_row_of_the_subtitles_popover_is_its_command() {
        let (p, lay) = at("subs-audio");
        assert_eq!((hit(AUDIO, CLICK, &lay, &p), hit(AUDIO + 1, CLICK, &lay, &p), hit(AUDIO + 2, CLICK, &lay, &p)), (Some(Cmd::SetAudio(0)), Some(Cmd::SetAudio(1)), None));
        let sources = p.sub_sources();
        assert_eq!(sources.len(), 2);
        assert_eq!(hit(SUB_OFF, CLICK, &lay, &p), Some(Cmd::SetSub(None)));
        assert_eq!(hit(SUB_OFF + 1, CLICK, &lay, &p), Some(Cmd::SetSub(Some(sources[0].0.clone()))));
        assert_eq!(hit(SUB_OFF + 2, CLICK, &lay, &p), Some(Cmd::SetSub(Some(sources[1].0.clone()))));
        assert_eq!(hit(SUB_OFF + 3, CLICK, &lay, &p), None);
        assert_eq!(hit(ADD_SUBS, CLICK, &lay, &p), Some(Cmd::AddSubs));
        assert_eq!([0, 1, 2].map(|i| hit(SIZE + i, CLICK, &lay, &p)), [SubSize::Small, SubSize::Medium, SubSize::Large].map(|s| Some(Cmd::SetSubSize(s))));
        assert_eq!((hit(DELAY_DOWN, CLICK, &lay, &p), hit(DELAY_UP, CLICK, &lay, &p)), (Some(Cmd::SubDelayStep(-1)), Some(Cmd::SubDelayStep(1))));
        // a file with no subtitles of its own still has "Off" and "Add file"
        let none = own("no-subtitles");
        assert!(none.is_empty(), "no popover is open in that state");
        let (mut q, lay) = at("no-subtitles");
        q.pop = Some(Pop::Subs);
        assert_eq!((hit(SUB_OFF, CLICK, &lay, &q), hit(SUB_OFF + 1, CLICK, &lay, &q)), (Some(Cmd::SetSub(None)), None));
    }

    #[test]
    fn more_has_eight_rows_in_three_groups() {
        let all = own("more");
        assert_eq!(all[1], (BODY, Rect::new(872.0, 260.0, 268.0, 306.0)));
        // 34 a row, and 11 more before the fourth and the seventh
        let ys = [266.0, 300.0, 334.0, 379.0, 413.0, 447.0, 492.0, 526.0];
        let rows: Vec<(Id, Rect)> = ys.iter().enumerate().map(|(i, y)| (MORE + i as Id, Rect::new(878.0, *y, 256.0, 34.0))).collect();
        assert_eq!(all[2..], rows[..]);

        let (p, lay) = at("more");
        let cmds: Vec<Option<Cmd>> = (0..9).map(|i| hit(MORE + i, CLICK, &lay, &p)).collect();
        assert_eq!(
            cmds,
            [
                Some(Cmd::SaveFrame),
                Some(Cmd::ToggleLoop),
                Some(Cmd::AbStep),
                Some(Cmd::ToggleAspect),
                Some(Cmd::ToggleAmbient),
                Some(Cmd::ToggleOnTop),
                Some(Cmd::ShowInFolder),
                Some(Cmd::SetSide(Some(Side::Details))),
                None
            ]
        );
        // the keys of the rows that have one, and what is on in the first state: the glow alone
        let rows = more_rows(&p);
        assert_eq!(rows.iter().map(|m| m.key).collect::<Vec<_>>(), ["S", "L", "", "", "", "", "", "I"]);
        assert_eq!(rows.iter().map(|m| m.on).collect::<Vec<_>>(), [false, false, false, false, true, false, false, false]);
        assert_eq!(rows.iter().map(|m| m.sep).collect::<Vec<_>>(), [false, false, false, true, false, false, true, false]);
    }

    #[test]
    fn the_rows_of_more_follow_the_state() {
        // under `cargo test` the texts are Russian
        let (mut p, _) = at("more");
        assert_eq!((more_rows(&p)[2].label, more_rows(&p)[3].label), ("Повтор отрезка: начало", "Заполнить окно"));
        p.looping = true;
        p.on_top = true;
        p.aspect = Aspect::Fill;
        p.ab = Some(crate::types::AbLoop { a: 10.0, b: None });
        let rows = more_rows(&p);
        assert_eq!((rows[2].label, rows[2].on, rows[3].label), ("Повтор отрезка: конец", false, "Вписать в окно"));
        assert_eq!((rows[1].on, rows[5].on), (true, true));
        // a closed loop is "on", and its row clears it
        let (ab, _) = at("ab-loop");
        assert_eq!((more_rows(&ab)[2].label, more_rows(&ab)[2].on), ("Убрать повтор отрезка", true));
    }

    #[test]
    fn a_click_beside_the_popover_only_closes_it() {
        let (p, lay) = at("more");
        assert_eq!(hit(BACKDROP, CLICK, &lay, &p), Some(Cmd::ClosePop));
        assert_eq!(hit(BODY, CLICK, &lay, &p), None);
        // nothing but a click does anything
        for ev in [Ev::Down { x: 0.0, y: 0.0 }, Ev::Up, Ev::Double, Ev::Wheel { dy: 1.0 }] {
            assert_eq!((hit(BACKDROP, ev, &lay, &p), hit(MORE, ev, &lay, &p)), (None, None), "{ev:?}");
        }
        // with no popover open nothing of this part is in the window
        assert!(own("paused").is_empty());
    }
}
