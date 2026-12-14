//! Steps 2.0 and 2.5. The stage: the picture, and everything that lies on it and is not a control: subtitles, the buffering
//! spinner, the cards, the HUD pill, the flash, and in `draw_over` the drop overlay and the toast.
//!
//! The picture (`VP:107-112`, `VP:395-398`): on black, whole ("fit") or covering the stage ("fill", and always in the mini player),
//! gliding between the two. Fitted with the glow on, the bars at its sides are lit by a blurred copy of it. The window's corners are
//! the host's to round, so nothing here is.
//!
//! What lies on it (`VP:114-158`, `VP:253-259`) is drawn from the model's queries alone; what moves by the clock (the spinner, the
//! HUD, the flash, the toast) is placed from the model's own time stamps, and a card comes up when its query first says so.
use winrust_ui::{
    frame::{Frame, Id},
    gfx::{Align, Canvas, Font, Picture, Rect, Rgba, Sample},
};

use super::side::{self, Btn};
use super::{Art, Ev, Layout, ids};
use crate::look::{self, card, glass, hud, stage as lk, tile, toast};
use crate::model::{EndCard, Player, fit_size};
use crate::queue::up_next_label;
use crate::time;
use crate::types::{Aspect, Cmd, ErrorKind, Pixels, Stand, SubSize, rule, store_product};

const REPLAY: Id = ids::STAGE + 1;
const START_OVER: Id = ids::STAGE + 2;
const UP_CANCEL: Id = ids::STAGE + 3;
const UP_GO: Id = ids::STAGE + 4;
const ERR_SHOW: Id = ids::STAGE + 5;
const ERR_NEXT: Id = ids::STAGE + 6;
const BROWSE: Id = ids::STAGE + 7;
const TOAST_ACT: Id = ids::STAGE + 8;
const ERR_STORE: Id = ids::STAGE + 9;

/// The tween of the fit-to-fill glide, among the stage item's own.
const SLOT_COVER: u8 = 0;
/// How far up the subtitles stand, and how far each card has come in.
const SLOT_SUB: u8 = 10;
const SLOT_REPLAY: u8 = 11;
const SLOT_UP: u8 = 12;
const SLOT_RESUMED: u8 = 13;
const SLOT_CARD: u8 = 14;
const SLOT_DROP: u8 = 15;

// look: the pace of what turns or fades by the clock
const TICK_MS: u64 = 16;
// look: Blink draws `border: 2px dashed` with dashes three widths long (two for the gap is its rounding to fit the side)
const DROP_DASH: (f32, f32) = (3.0, 2.0);
// look: the drop overlay's texts keep this far from its frame
const DROP_PAD: f32 = 24.0;

/// The glow's picture from a small copy of the frame: blurred as the mockup blurs the full-size layer (`blur(70px)` of a layer about
/// 1400 wide), which for a copy this small is a few of its pixels.
pub fn glow(c: &mut Canvas<'_>, px: &Pixels) -> Option<Picture> {
    let dips = px.w as f32 / c.scale();
    c.blurred(&px.bgra, px.w as i32, px.h as i32, lk::GLOW_BLUR * dips / 1400.0, lk::GLOW_SATURATE)
}

/// `size` centred in `r`.
fn centred(r: Rect, size: (f32, f32)) -> Rect {
    Rect::new(r.cx() - size.0 / 2.0, r.cy() - size.1 / 2.0, size.0, size.1)
}

// ---------------------------------------------------------------------------------------------------------------------
// geometry and timing of what lies on the picture

/// `text` in lines no wider than `w`: broken at its own line ends and between words, and inside a word only when the word alone is
/// wider (a language written without spaces).
fn wrap(text: &str, w: f32, mut measure: impl FnMut(&str) -> f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let joined = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if measure(&joined) <= w {
                line = joined;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            for ch in word.chars() {
                line.push(ch);
                if line.chars().count() > 1 && measure(&line) > w {
                    line.pop();
                    out.push(std::mem::replace(&mut line, ch.to_string()));
                }
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    out
}

/// Buttons `widths` wide and `h` high in a row `gap` apart, the row centred on `cx` with its top at `y`.
fn row(cx: f32, y: f32, h: f32, widths: &[f32], gap: f32) -> Vec<Rect> {
    let total = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    let mut x = cx - total / 2.0;
    widths
        .iter()
        .map(|w| {
            let r = Rect::new(x, y, *w, h);
            x += w + gap;
            r
        })
        .collect()
}

/// The "Up next" card in stage `s`: at its bottom right, and no wider than the stage leaves it.
fn up_card(s: Rect) -> Rect {
    let w = card::UP_W.min(s.w - 2.0 * card::UP_RIGHT).max(0.0);
    let h = card::UP_THUMB.1 + 2.0 * card::UP_PAD;
    Rect::new(s.x + s.w - card::UP_RIGHT - w, s.y + s.h - card::UP_BOTTOM - h, w, h)
}

/// The HUD pill `t` (0..1) of its time in: its opacity and its scale (`vp_hud`).
fn hud_key(t: f32) -> (f32, f32) {
    if t < hud::IN_UNTIL {
        let k = look::EASE_CSS.ease(t / hud::IN_UNTIL);
        return (k, hud::IN_SCALE + (1.0 - hud::IN_SCALE) * k);
    }
    // the keyframe at 70 % names only the opacity, so the scale grows from the end of the way in to the end
    let grow = 1.0 + (hud::OUT_SCALE - 1.0) * look::EASE_CSS.ease((t - hud::IN_UNTIL) / (1.0 - hud::IN_UNTIL));
    let out = if t < hud::HOLD_UNTIL { 0.0 } else { look::EASE_CSS.ease(((t - hud::HOLD_UNTIL) / (1.0 - hud::HOLD_UNTIL)).min(1.0)) };
    (1.0 - out, grow)
}

/// The toast `t` (0..1) of its time in: its opacity, and how far under its place it is (`vp_toast`).
fn toast_key(t: f32) -> (f32, f32) {
    if t < toast::IN_UNTIL {
        let k = look::EASE_CSS.ease(t / toast::IN_UNTIL);
        (k, toast::IN_RISE * (1.0 - k))
    } else if t < toast::HOLD_UNTIL {
        (1.0, 0.0)
    } else {
        (1.0 - look::EASE_CSS.ease(((t - toast::HOLD_UNTIL) / (1.0 - toast::HOLD_UNTIL)).min(1.0)), 0.0)
    }
}

/// Why the file does not play, for the card: the codec by the name the probe gave it. The words about the Store go with the button
/// (`PlayError::store_page`, the codecs the Store has a decoder extension for).
fn reason(kind: ErrorKind, codec: &str) -> String {
    match kind {
        ErrorKind::NoDecoder if store_product(codec).is_some() => tf!(
            "Видео сжато кодеком {}, а декодера для него в Windows нет. Файл не повреждён: декодер можно поставить расширением из Microsoft Store или открыть файл в другой программе.",
            "This video uses the {} codec, and Windows has no decoder for it. The file isn’t damaged: an extension from Microsoft Store can add the decoder, or open the file in another program.",
            ja: "このビデオは {} コーデックを使っていますが、Windows にデコーダーがありません。ファイルは壊れていません。Microsoft Store の拡張機能でデコーダーを追加するか、別のアプリで開いてください。",
            pt: "Este vídeo usa o codec {}, e o Windows não tem decodificador para ele. O arquivo não está danificado: uma extensão da Microsoft Store pode adicionar o decodificador, ou abra o arquivo em outro programa.",
            zh: "此视频使用 {} 编解码器,而 Windows 没有它的解码器。文件没有损坏:可以从 Microsoft Store 安装扩展来添加解码器,或用其他程序打开文件。",
            codec
        ),
        ErrorKind::NoDecoder | ErrorKind::Unsupported if !codec.is_empty() => tf!(
            "Видео сжато кодеком {}, который плеер не поддерживает. Файл не повреждён: его можно открыть в другой программе или перекодировать.",
            "This video uses the {} codec, which the player can’t decode. The file isn’t damaged: open it in another program or convert it.",
            ja: "このビデオは {} コーデックを使っており、このプレーヤーでは再生できません。ファイルは壊れていません。別のアプリで開くか、変換してください。",
            pt: "Este vídeo usa o codec {}, que o player não consegue decodificar. O arquivo não está danificado: abra-o em outro programa ou converta-o.",
            zh: "此视频使用 {} 编解码器,播放器无法解码。文件没有损坏:可以用其他程序打开或转换格式。",
            codec
        ),
        ErrorKind::NoDecoder | ErrorKind::Unsupported => t!(
            "Плеер не поддерживает формат этого файла. Файл не повреждён: его можно открыть в другой программе или перекодировать.",
            "The player can’t decode this file’s format. The file isn’t damaged: open it in another program or convert it.",
            ja: "このプレーヤーはこのファイルの形式に対応していません。ファイルは壊れていません。別のアプリで開くか、変換してください。",
            pt: "O player não consegue decodificar o formato deste arquivo. O arquivo não está danificado: abra-o em outro programa ou converta-o.",
            zh: "播放器不支持此文件的格式。文件没有损坏:可以用其他程序打开或转换格式。"
        )
        .to_owned(),
        ErrorKind::NotFound => t!(
            "Файла больше нет на прежнем месте: его переместили, переименовали или удалили.",
            "The file is no longer where it was: it was moved, renamed or deleted.",
            ja: "ファイルが元の場所にありません。移動、名前の変更、または削除されました。",
            pt: "O arquivo não está mais onde estava: foi movido, renomeado ou excluído.",
            zh: "文件已不在原来的位置:它被移动、重命名或删除了。"
        )
        .to_owned(),
        ErrorKind::Damaged => t!(
            "Файл повреждён или записан не до конца.",
            "The file is damaged or incomplete.",
            ja: "ファイルが壊れているか、不完全です。",
            pt: "O arquivo está danificado ou incompleto.",
            zh: "文件已损坏或不完整。"
        )
        .to_owned(),
        ErrorKind::Network => t!(
            "Не удалось прочитать файл по сети. Проверьте подключение и попробуйте ещё раз.",
            "The file couldn’t be read over the network. Check the connection and try again.",
            ja: "ネットワーク経由でファイルを読み込めませんでした。接続を確認して、もう一度お試しください。",
            pt: "Não foi possível ler o arquivo pela rede. Verifique a conexão e tente de novo.",
            zh: "无法通过网络读取文件。请检查连接后重试。"
        )
        .to_owned(),
        ErrorKind::Other => t!(
            "Не удалось открыть этот файл.",
            "This file couldn’t be opened.",
            ja: "このファイルを開けませんでした。",
            pt: "Não foi possível abrir este arquivo.",
            zh: "无法打开此文件。"
        )
        .to_owned(),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// drawing

/// A glass plate (`.gl`): its shadow, the hairline round it, the tint.
fn plate(c: &mut Canvas<'_>, r: Rect, radius: f32) {
    let sh = glass::SHADOW;
    c.outside(r, radius, |c| c.shadow(r, radius, sh.dy, sh.blur, sh.c));
    c.ring(r.inset(-1.0), radius + 1.0, 1.0, glass::RING);
    c.fill(r, radius, glass::BG);
}

/// `lines` one under another from `y`, each centred on `cx`; gives the height they took.
fn centred_lines(c: &mut Canvas<'_>, lines: &[String], (cx, y): (f32, f32), w: f32, f: Font, colour: Rgba, line: f32) -> f32 {
    for (i, l) in lines.iter().enumerate() {
        c.text(l, Rect::new(cx - w / 2.0, y + i as f32 * line, w, line), f, colour, Align::Center);
    }
    lines.len() as f32 * line
}

/// How far a card has come in (`.card`, `VP:71-72`): 0 while `on` is false, then up to 1 over `card::IN_MS`.
fn come_in(f: &mut Frame<'_>, slot: u8, on: bool) -> f32 {
    f.tween(ids::STAGE, slot, f32::from(on), if on { card::IN_MS } else { 1 }, look::EASE)
}

/// Draws a card that is `k` of its way in: `body` gets how far under its place the card still is.
fn risen(c: &mut Canvas<'_>, k: f32, body: impl FnOnce(&mut Canvas<'_>, f32)) {
    if k >= 1.0 {
        body(c, 0.0);
    } else if k > 0.0 {
        c.faded(k, |c| body(c, card::IN_RISE * (1.0 - k)));
    }
}

/// A main button of the themed cards (the accent) or a plain one.
fn card_button(main: bool) -> Btn {
    if main {
        Btn { bg: look::accent(), text: look::ON_ACCENT, font: look::BODY_600, radius: card::BUTTON_RADIUS }
    } else {
        Btn { bg: card::BUTTON_PLAIN, text: look::T1, font: look::BODY_500, radius: card::BUTTON_RADIUS }
    }
}

pub fn draw(c: &mut Canvas<'_>, f: &mut Frame<'_>, lay: &Layout, p: &Player, art: &Art) {
    let s = lay.stage;
    if !p.has_video() {
        c.fill(s, 0.0, look::STAGE);
        let k = come_in(f, SLOT_CARD, true);
        risen(c, k, |c, dy| if p.error.is_some() { error_card(c, f, s, p, dy) } else { empty_card(c, f, s, dy) });
        return;
    }
    come_in(f, SLOT_CARD, false);
    c.fill(s, 0.0, lk::BG);
    // a click on the picture plays and pauses; the strip under the top overlay is left to the host, which drags the window by it,
    // and the mini player is dragged by all of it
    if lay.stand != Stand::Mini {
        let under = lay.top.map_or(0.0, |t| t.h).min(s.h);
        f.item(ids::STAGE, Rect::new(s.x, s.y + under, s.w, s.h - under));
    }
    if let (Some(pic), Some(v)) = (&art.frame, p.media.as_ref().and_then(|m| m.video.as_ref())) {
        let cover = lay.stand == Stand::Mini || p.aspect == Aspect::Fill;
        let k = f.tween(ids::STAGE, SLOT_COVER, f32::from(cover), lk::ASPECT_MS, look::EASE);
        let (fit, fill) = (fit_size((s.w, s.h), (v.width, v.height), false), fit_size((s.w, s.h), (v.width, v.height), true));
        let at = centred(s, (fit.0 + (fill.0 - fit.0) * k, fit.1 + (fill.1 - fit.1) * k));
        let dim = if p.ended {
            1.0 - lk::DIM_ENDED
        } else if p.buffering {
            1.0 - lk::DIM_BUFFERING
        } else {
            0.0
        };
        c.clipped(s, |c| {
            if let Some(g) = art.glow.as_ref().filter(|_| p.ambient && k < 1.0) {
                let around = s.scale(lk::GLOW_GROW);
                let size = fit_size((around.w, around.h), (v.width, v.height), true);
                c.picture_in(g, centred(around, size), 0.0, lk::GLOW_OPACITY * (1.0 - k), Sample::Linear);
            }
            c.picture_in(pic, at, 0.0, 1.0, Sample::Smooth);
            if dim > 0.0 {
                c.fill(at, 0.0, look::black(dim));
            }
        });
    }
    c.clipped(s, |c| over_picture(c, f, lay, p, art));
}

/// What lies on the picture, from the bottom up as the mockup stacks it.
fn over_picture(c: &mut Canvas<'_>, f: &mut Frame<'_>, lay: &Layout, p: &Player, art: &Art) {
    let s = lay.stage;
    let now = f.now;
    if let Some(at) = p.flash.filter(|_| p.flashing(now)) {
        let t = now.saturating_sub(at) as f32 / lk::FLASH_MS as f32;
        c.fill(s, 0.0, lk::FLASH.fade(lk::FLASH_FROM * (1.0 - look::EASE_OUT.ease(t.min(1.0)))));
        f.due(now + TICK_MS);
    }
    subtitles(c, f, lay, p);
    if p.buffering && !p.ended {
        buffering(c, f, s);
    }
    let end = p.end_card(now);
    let k = come_in(f, SLOT_REPLAY, end == EndCard::Replay);
    risen(c, k, |c, dy| replay_card(c, f, s, p, dy));
    if let Some((h, at)) = p.hud.as_ref().filter(|_| p.hud(now).is_some()) {
        let (opacity, scale) = hud_key(now.saturating_sub(*at) as f32 / hud::MS as f32);
        let (d, filled) = look::icon::hud(h.icon);
        let tw = if h.text.is_empty() { 0.0 } else { hud::GAP + c.measure(&h.text, hud::FONT) };
        let w = hud::PAD.0 + hud::ICON.0 + tw + hud::PAD.1;
        let share = if lay.stand == Stand::Mini { hud::AT_MINI } else { hud::AT };
        let r = Rect::new(s.cx() - w / 2.0, s.y + s.h * share - hud::H / 2.0, w, hud::H);
        c.faded(opacity, |c| {
            c.transformed(r.cx(), r.cy(), scale, 0.0, 0.0, |c| {
                plate(c, r, hud::RADIUS);
                let at = (r.x + hud::PAD.0 + hud::ICON.0 / 2.0, r.cy());
                if filled {
                    c.glyph(d, at, hud::ICON.0, glass::TEXT);
                }
                c.icon(d, at, hud::ICON.0, hud::ICON.1, glass::TEXT, 0.0);
                let x = r.x + hud::PAD.0 + hud::ICON.0 + hud::GAP;
                c.text(&h.text, Rect::new(x, r.y, (r.x + r.w - x).max(0.0), r.h), hud::FONT, glass::TEXT, Align::Start);
            });
        });
        f.due(now + TICK_MS);
    }
    let resumed = p.resumed_chip(now);
    let k = come_in(f, SLOT_RESUMED, resumed.is_some());
    if let Some(from) = resumed {
        risen(c, k, |c, dy| resumed_chip(c, f, s, from, dy));
    }
    let up = match end {
        EndCard::UpNext { left } => Some(left),
        _ => None,
    };
    let k = come_in(f, SLOT_UP, up.is_some());
    if let Some(left) = up {
        risen(c, k, |c, dy| up_next(c, f, s, p, art, left, dy));
    }
}

fn subtitles(c: &mut Canvas<'_>, f: &mut Frame<'_>, lay: &Layout, p: &Player) {
    let s = lay.stage;
    // they stand clear of the controls while those show, and come down when they go (also while there is no line, so that the next
    // one is already in its place)
    let up = if lay.ui && lay.controls.is_some() { lk::SUB_BOTTOM_UI } else { lk::SUB_BOTTOM };
    let bottom = f.tween(ids::STAGE, SLOT_SUB, up, lk::SUB_MOVE_MS, look::EASE);
    let Some(text) = p.subtitle() else { return };
    let size = lk::SUB_SIZES[match p.sub_size {
        SubSize::Small => 0,
        SubSize::Medium => 1,
        SubSize::Large => 2,
    }];
    let font = Font::new(size, lk::SUB_WEIGHT);
    let line = size * lk::SUB_LINE;
    let room = (s.w * (1.0 - 2.0 * lk::SUB_SIDE) - 2.0 * lk::SUB_PAD.0).max(0.0);
    let lines = wrap(&text, room, |t| c.measure(t, font));
    if lines.is_empty() {
        return;
    }
    // ponytail: one box round all the lines; the mockup's inline span has a box a line. Draw a box a line if two-line cues look wrong
    let w = lines.iter().map(|l| c.measure(l, font)).fold(0.0, f32::max).min(room) + 2.0 * lk::SUB_PAD.0;
    let h = lines.len() as f32 * line + 2.0 * lk::SUB_PAD.1;
    let r = Rect::new(s.cx() - w / 2.0, s.y + s.h - bottom - h, w, h);
    c.fill(r, lk::SUB_RADIUS, lk::SUB_BG);
    // `text-shadow: 0 1px 2px`: the ui crate has no blurred text, so a dark copy a pixel lower
    let sh = lk::SUB_TEXT_SHADOW;
    centred_lines(c, &lines, (r.cx(), r.y + lk::SUB_PAD.1 + sh.dy), r.w, font, sh.c, line);
    centred_lines(c, &lines, (r.cx(), r.y + lk::SUB_PAD.1), r.w, font, lk::SUB_TEXT, line);
}

/// The spinner over "Buffering…" in the middle of the stage. The mockup adds a download speed; the engine reports none.
fn buffering(c: &mut Canvas<'_>, f: &mut Frame<'_>, s: Rect) {
    let label = t!("Загрузка…", "Buffering…", ja: "バッファ中…", pt: "Carregando…", zh: "正在缓冲…");
    let chip_h = side::line(lk::BUF_FONT) + 2.0 * lk::BUF_PAD.1;
    let y = s.cy() - (lk::SPIN_SIZE + lk::SPIN_GAP + chip_h) / 2.0;
    let centre = (s.cx(), y + lk::SPIN_SIZE / 2.0);
    let out = lk::SPIN_RADIUS + lk::SPIN_STROKE / 2.0;
    c.ring(Rect::new(centre.0 - out, centre.1 - out, 2.0 * out, 2.0 * out), out, lk::SPIN_STROKE, lk::SPIN_TRACK);
    let turn = (f.now % u64::from(lk::SPIN_MS)) as f32 / lk::SPIN_MS as f32 * 360.0;
    c.arc(centre, lk::SPIN_RADIUS, turn - 90.0, lk::SPIN_SWEEP, lk::SPIN_STROKE, lk::SPIN_ARC);
    f.due(f.now + TICK_MS);
    let w = c.measure(label, lk::BUF_FONT) + 2.0 * lk::BUF_PAD.0;
    let chip = Rect::new(s.cx() - w / 2.0, y + lk::SPIN_SIZE + lk::SPIN_GAP, w, chip_h);
    plate(c, chip, lk::BUF_RADIUS);
    c.text(label, chip, lk::BUF_FONT, glass::TEXT, Align::Center);
}

/// The end of the last file: a scrim, the round Replay button and its words. A click beside the button is the picture's own, which
/// plays again as well.
fn replay_card(c: &mut Canvas<'_>, f: &mut Frame<'_>, s: Rect, p: &Player, dy: f32) {
    c.fill(s, 0.0, card::REPLAY_SCRIM);
    let title = t!("Смотреть снова", "Replay", ja: "もう一度見る", pt: "Assistir de novo", zh: "重新播放");
    // the mockup says so under every Replay; it is true only of the last file (the card also stands where Autoplay is off)
    let last = t!(
        "Это было последнее видео в папке",
        "That was the last video in this folder",
        ja: "このフォルダーの最後のビデオでした",
        pt: "Esse foi o último vídeo desta pasta",
        zh: "这是此文件夹中的最后一个视频"
    );
    let sub = (!p.queue.has_next()).then_some(last);
    let (title_h, sub_h) = (side::line(card::REPLAY_TITLE), side::line(look::BODY));
    let total = card::REPLAY_BUTTON + card::REPLAY_GAP + title_h + sub.map_or(0.0, |_| card::REPLAY_GAP + sub_h);
    let mut y = s.cy() - total / 2.0 + dy;
    let b = Rect::new(s.cx() - card::REPLAY_BUTTON / 2.0, y, card::REPLAY_BUTTON, card::REPLAY_BUTTON);
    let hot = f.focusable(REPLAY, b);
    f.hand();
    f.tip(title);
    let k = 1.0 + (look::controls::PLAY_HOVER_SCALE - 1.0) * hot.hover - (look::controls::PLAY_HOVER_SCALE - look::controls::PLAY_PRESS_SCALE) * hot.press;
    c.transformed(b.cx(), b.cy(), k, 0.0, 0.0, |c| {
        c.circle(b.cx(), b.cy(), b.w / 2.0, look::controls::PLAY_BG);
        c.icon(look::icon::REPLAY_ARROW, (b.cx(), b.cy()), card::REPLAY_ICON.0, card::REPLAY_ICON.1, look::ON_WHITE, 0.0);
    });
    side::focus_ring(c, hot, b, b.w / 2.0);
    y += card::REPLAY_BUTTON + card::REPLAY_GAP;
    c.text(title, Rect::new(s.x, y, s.w, title_h), card::REPLAY_TITLE, glass::TEXT, Align::Center);
    if let Some(sub) = sub {
        c.text(sub, Rect::new(s.x, y + title_h + card::REPLAY_GAP, s.w, sub_h), look::BODY, card::REPLAY_SUB, Align::Center);
    }
}

fn resumed_chip(c: &mut Canvas<'_>, f: &mut Frame<'_>, s: Rect, from: f64, dy: f32) {
    let text = tf!("Продолжено с {}", "Resumed from {}", ja: "{} から再開しました", pt: "Retomado de {}", zh: "已从 {} 继续播放", time::time(from));
    let again = t!("С начала", "Start over", ja: "最初から", pt: "Do início", zh: "从头播放");
    let tw = c.measure(&text, look::BODY);
    let bw = c.measure(again, look::BODY_600) + 2.0 * card::PILL_BUTTON_PAD;
    let (left, right) = card::RESUMED_PAD;
    let w = left + card::RESUMED_ICON.0 + card::RESUMED_GAP + tw + card::RESUMED_GAP + bw + right;
    let r = Rect::new(s.x + card::RESUMED_AT.0, s.y + card::RESUMED_AT.1 + dy, w, card::RESUMED_H);
    plate(c, r, card::RESUMED_RADIUS);
    let mut x = r.x + left;
    c.icon(look::icon::CLOCK, (x + card::RESUMED_ICON.0 / 2.0, r.cy()), card::RESUMED_ICON.0, card::RESUMED_ICON.1, glass::TEXT, 0.0);
    x += card::RESUMED_ICON.0 + card::RESUMED_GAP;
    c.text(&text, Rect::new(x, r.y, tw, r.h), look::BODY, glass::TEXT, Align::Start);
    x += tw + card::RESUMED_GAP;
    let b = Rect::new(x, r.cy() - card::PILL_BUTTON_H / 2.0, bw, card::PILL_BUTTON_H);
    let pill = Btn { bg: card::PILL_BUTTON_BG, text: glass::TEXT, font: look::BODY_600, radius: card::PILL_BUTTON_RADIUS };
    side::button(c, f, START_OVER, b, again, pill, None);
}

fn up_next(c: &mut Canvas<'_>, f: &mut Frame<'_>, s: Rect, p: &Player, art: &Art, left: f32, dy: f32) {
    let Some(next) = p.queue.next_entry() else { return };
    let r = up_card(s).shift(0.0, dy);
    plate(c, r, card::UP_RADIUS);
    let th = Rect::new(r.x + card::UP_PAD, r.y + card::UP_PAD, card::UP_THUMB.0, card::UP_THUMB.1);
    let length = side::row_facts(p, p.queue.index() + 1).0;
    side::thumb(c, art.thumbs.get(&next.path), th, card::UP_THUMB_RADIUS, card::UP_THUMB_BG, |c| {
        if let Some(d) = length {
            side::badge(c, &time::time(d), th.x + th.w - card::BADGE_INSET, th.y + th.h - card::BADGE_INSET);
        }
    });
    let x = th.x + th.w + card::UP_GAP;
    let w = (r.x + r.w - card::UP_PAD - x).max(0.0);
    let label = tf!("Далее через {} с", "Up next in {} s", ja: "{} 秒後に次のビデオ", pt: "A seguir em {} s", zh: "{} 秒后播放下一个", up_next_label(left));
    let label_h = side::line(card::UP_LABEL);
    c.text_fit(&label, Rect::new(x, th.y, w, label_h), card::UP_LABEL, card::UP_LABEL_COLOR, Align::Start);
    c.text_fit(&next.name, Rect::new(x, th.y + label_h + card::UP_TEXT_GAP, w, side::line(look::BODY_600)), look::BODY_600, glass::TEXT, Align::Start);
    let bw = (w - card::UP_BUTTON_GAP) / 2.0;
    let by = th.y + th.h - card::UP_BUTTON_H;
    let cancel = Btn { bg: card::UP_CANCEL_BG, text: glass::TEXT, font: look::BODY_500, radius: card::UP_BUTTON_RADIUS };
    let go = Btn { bg: card::UP_GO_BG, text: look::ON_WHITE, font: look::BODY_600, radius: card::UP_BUTTON_RADIUS };
    side::button(c, f, UP_CANCEL, Rect::new(x, by, bw, card::UP_BUTTON_H), t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"), cancel, None);
    let now = t!("Включить", "Play now", ja: "今すぐ再生", pt: "Reproduzir", zh: "立即播放");
    side::button(c, f, UP_GO, Rect::new(x + bw + card::UP_BUTTON_GAP, by, bw, card::UP_BUTTON_H), now, go, None);
}

/// "Can't play <name>", why, and what can be done about it.
fn error_card(c: &mut Canvas<'_>, f: &mut Frame<'_>, s: Rect, p: &Player, dy: f32) {
    let (Some(e), Some(err)) = (p.queue.current(), &p.error) else { return };
    let w = (s.w - 2.0 * card::ERR_SIDE_PAD).clamp(0.0, card::ERR_TEXT_W);
    let title = tf!("Не удаётся воспроизвести {}", "Can’t play {}", ja: "{} を再生できません", pt: "Não é possível reproduzir {}", zh: "无法播放 {}", e.name);
    let (title_line, text_line) = (side::line(card::ERR_TITLE), look::BODY.size * card::ERR_LINE);
    let title = wrap(&title, w, |t| c.measure(t, card::ERR_TITLE));
    let text = wrap(&reason(err.kind, &err.codec), w, |t| c.measure(t, look::BODY));
    // a file that is gone cannot be shown in its folder: that card offers to pick another one instead
    let (first, show) = if err.kind == ErrorKind::NotFound {
        (BROWSE, t!("Выбрать видео", "Browse Videos", ja: "ビデオを選択", pt: "Procurar vídeos", zh: "浏览视频"))
    } else {
        (ERR_SHOW, t!("Показать в папке", "Show in folder", ja: "フォルダーに表示", pt: "Mostrar na pasta", zh: "在文件夹中显示"))
    };
    let next = t!("Следующее видео", "Next video", ja: "次のビデオ", pt: "Próximo vídeo", zh: "下一个视频");
    // a codec the Store has a decoder for gets a button to its page, and that is then the card's main button
    let store = t!("Установить декодер", "Get the decoder", ja: "デコーダーを入手", pt: "Obter o decodificador", zh: "获取解码器");
    let has_store = err.store_page().is_some();
    let mut widths = vec![c.measure(show, look::BODY_500) + 2.0 * card::ERR_BUTTON_PAD];
    if has_store {
        widths.push(c.measure(store, look::BODY_600) + 2.0 * card::ERR_BUTTON_PAD);
    }
    if p.queue.has_next() {
        widths.push(c.measure(next, look::BODY_600) + 2.0 * card::ERR_BUTTON_PAD);
    }
    let texts = title.len() as f32 * title_line + card::ERR_TEXT_GAP + text.len() as f32 * text_line;
    let total = card::ERR_TILE + card::ERR_GAP + texts + card::ERR_GAP + card::ERR_BUTTONS_TOP + card::ERR_BUTTON_H;
    let mut y = s.cy() - total / 2.0 + dy;
    let tile = Rect::new(s.cx() - card::ERR_TILE / 2.0, y, card::ERR_TILE, card::ERR_TILE);
    c.fill(tile, card::ERR_TILE_RADIUS, card::ERR_TILE_BG);
    c.ring(tile, card::ERR_TILE_RADIUS, 1.0, card::ERR_TILE_RING);
    c.icon(look::icon::NO_VIDEO, (tile.cx(), tile.cy()), card::ERR_ICON.0, card::ERR_ICON.1, look::T3, 0.0);
    y += card::ERR_TILE + card::ERR_GAP;
    y += centred_lines(c, &title, (s.cx(), y), w, card::ERR_TITLE, look::T1, title_line) + card::ERR_TEXT_GAP;
    y += centred_lines(c, &text, (s.cx(), y), w, look::BODY, look::T2, text_line) + card::ERR_GAP + card::ERR_BUTTONS_TOP;
    let at = row(s.cx(), y, card::ERR_BUTTON_H, &widths, card::ERR_BUTTON_GAP);
    side::button(c, f, first, at[0], show, card_button(false), None);
    let mut rest = at[1..].iter();
    if has_store && let Some(r) = rest.next() {
        side::button(c, f, ERR_STORE, *r, store, card_button(true), None);
    }
    if let Some(r) = rest.next() {
        side::button(c, f, ERR_NEXT, *r, next, card_button(!has_store), None);
    }
}

/// "No video open": the app's tile, two lines and "Browse Videos". The mockup's "Open link…" waits for the engine that plays links
/// (PLAN 2.4, item 44).
fn empty_card(c: &mut Canvas<'_>, f: &mut Frame<'_>, s: Rect, dy: f32) {
    let title = t!("Видео не открыто", "No video open", ja: "ビデオが開かれていません", pt: "Nenhum vídeo aberto", zh: "未打开视频");
    let sub = t!(
        "Откройте видео этой программой или перетащите файл сюда",
        "Open a video with this program, or drop one here",
        ja: "このアプリでビデオを開くか、ここにドロップしてください",
        pt: "Abra um vídeo com este programa ou solte um aqui",
        zh: "用此程序打开视频,或把文件拖到这里"
    );
    let browse = t!("Выбрать видео", "Browse Videos", ja: "ビデオを選択", pt: "Procurar vídeos", zh: "浏览视频");
    let w = (s.w - 2.0 * card::ERR_SIDE_PAD).max(0.0);
    let sub = wrap(sub, w, |t| c.measure(t, look::BODY));
    let (title_h, sub_line, formats_h) = (side::line(card::EMPTY_TITLE), side::line(look::BODY), side::line(look::SMALL));
    let texts = title_h + card::EMPTY_TEXT_GAP + sub.len() as f32 * sub_line;
    let total = card::EMPTY_TILE + card::EMPTY_GAP + texts + card::EMPTY_GAP + card::EMPTY_BUTTON_H + card::EMPTY_GAP + formats_h;
    let mut y = s.cy() - total / 2.0 + dy;
    let t = Rect::new(s.cx() - card::EMPTY_TILE / 2.0, y, card::EMPTY_TILE, card::EMPTY_TILE);
    let sh = card::EMPTY_TILE_SHADOW;
    c.shadow(t, card::EMPTY_TILE_RADIUS, sh.dy, sh.blur, sh.c);
    c.gradient_angle(t, card::EMPTY_TILE_RADIUS, tile::ANGLE, &[(0.0, tile::FROM), (1.0, tile::TO)]);
    c.ring(t, card::EMPTY_TILE_RADIUS, 1.0, tile::RING);
    for (d, opacity, stroke) in tile::MARK {
        // each triangle is filled and outlined as one shape of its opacity
        c.faded(opacity, |c| {
            c.glyph(d, (t.cx(), t.cy()), card::EMPTY_MARK, look::on(1.0));
            c.icon(d, (t.cx(), t.cy()), card::EMPTY_MARK, stroke, look::on(1.0), 0.0);
        });
    }
    y += card::EMPTY_TILE + card::EMPTY_GAP;
    c.text(title, Rect::new(s.x, y, s.w, title_h), card::EMPTY_TITLE, look::T1, Align::Center);
    y += title_h + card::EMPTY_TEXT_GAP;
    y += centred_lines(c, &sub, (s.cx(), y), w, look::BODY, look::T2, sub_line) + card::EMPTY_GAP;
    let bw = c.measure(browse, look::BODY_600) + 2.0 * card::EMPTY_BUTTON_PAD;
    side::button(c, f, BROWSE, row(s.cx(), y, card::EMPTY_BUTTON_H, &[bw], card::EMPTY_BUTTON_GAP)[0], browse, card_button(true), None);
    y += card::EMPTY_BUTTON_H + card::EMPTY_GAP;
    c.text(card::EMPTY_FORMATS, Rect::new(s.x, y, s.w, formats_h), look::SMALL, look::T3, Align::Center);
}

/// What lies over the controls and the popovers: the drop overlay and the toast.
pub fn draw_over(c: &mut Canvas<'_>, f: &mut Frame<'_>, lay: &Layout, p: &Player, _art: &Art) {
    let s = lay.stage;
    let now = f.now;
    let k = f.tween(ids::STAGE, SLOT_DROP, f32::from(p.drop_on), if p.drop_on { card::DROP_IN_MS } else { 1 }, look::EASE);
    if p.drop_on && k > 0.0 {
        let r = s.inset(card::DROP_INSET);
        let scale = card::DROP_IN_SCALE + (1.0 - card::DROP_IN_SCALE) * k;
        let body = |c: &mut Canvas<'_>| drop_overlay(c, r);
        if k >= 1.0 { body(c) } else { c.faded(k, |c| c.transformed(r.cx(), r.cy(), scale, 0.0, 0.0, body)) }
    }
    if let Some((t, at)) = p.toast.as_ref().filter(|_| p.toast(now).is_some()) {
        let (opacity, dy) = toast_key(now.saturating_sub(*at) as f32 / toast::MS as f32);
        let tw = c.measure(&t.text, look::BODY);
        let bw = t.action.as_ref().map(|a| c.measure(&a.label, look::BODY_600) + 2.0 * toast::BUTTON_PAD);
        let w = toast::PAD.0 + tw + toast::GAP + bw.unwrap_or(toast::NO_ACTION) + toast::PAD.1;
        let bottom = if lay.controls.is_some() && lay.ui { toast::BOTTOM_UI } else { toast::BOTTOM };
        let r = Rect::new(s.cx() - w / 2.0, s.y + s.h - bottom - toast::H + dy, w, toast::H);
        let mut body = |c: &mut Canvas<'_>| {
            let sh = toast::SHADOW;
            c.outside(r, toast::RADIUS, |c| c.shadow(r, toast::RADIUS, sh.dy, sh.blur, sh.c));
            c.ring(r.inset(-1.0), toast::RADIUS + 1.0, 1.0, toast::RING_OUT);
            c.fill(r, toast::RADIUS, look::toast_bg());
            c.ring(r, toast::RADIUS, 1.0, toast::RING_IN);
            c.text(&t.text, Rect::new(r.x + toast::PAD.0, r.y, tw, r.h), look::BODY, look::T1, Align::Start);
            if let (Some(a), Some(bw)) = (&t.action, bw) {
                let b = Rect::new(r.x + r.w - toast::PAD.1 - bw, r.cy() - toast::BUTTON_H / 2.0, bw, toast::BUTTON_H);
                let look = Btn { bg: toast::BUTTON_BG, text: look::accent_text(), font: look::BODY_600, radius: toast::BUTTON_RADIUS };
                side::button(c, f, TOAST_ACT, b, &a.label, look, None);
            }
        };
        if opacity >= 1.0 { body(c) } else { c.faded(opacity, body) }
        f.due(now + TICK_MS);
    }
}

fn drop_overlay(c: &mut Canvas<'_>, r: Rect) {
    let title = t!("Отпустите, чтобы открыть", "Drop to open", ja: "ドロップして開く", pt: "Solte para abrir", zh: "松开即可打开");
    let sub = t!(
        "Видео начнётся сразу, субтитры добавятся к текущему",
        "A video starts right away, subtitles are added to the current one",
        ja: "ビデオはすぐに再生され、字幕は再生中のビデオに追加されます",
        pt: "Um vídeo começa na hora, legendas são adicionadas ao atual",
        zh: "视频会立即播放,字幕会添加到当前视频"
    );
    // `color-mix(in oklab, ..)` taken as a plain mix: at 12 % of the accent the two differ by less than a step of a channel
    c.fill(r, card::DROP_RADIUS, card::DROP_BG.mix(look::accent(), card::DROP_BG_ACCENT));
    c.dashed_round(r, card::DROP_RADIUS, card::DROP_BORDER_W, DROP_DASH.0, DROP_DASH.1, look::accent_at(card::DROP_BORDER_ACCENT));
    let w = (r.w - 2.0 * DROP_PAD).max(0.0);
    let sub = wrap(sub, w, |t| c.measure(t, look::BODY));
    let (title_h, sub_line) = (side::line(card::DROP_TITLE), side::line(look::BODY));
    let total = card::DROP_ICON.0 + card::DROP_GAP + title_h + card::DROP_GAP + sub.len() as f32 * sub_line;
    let mut y = r.cy() - total / 2.0;
    c.icon(look::icon::DROP, (r.cx(), y + card::DROP_ICON.0 / 2.0), card::DROP_ICON.0, card::DROP_ICON.1, look::accent(), 0.0);
    y += card::DROP_ICON.0 + card::DROP_GAP;
    c.text(title, Rect::new(r.x, y, r.w, title_h), card::DROP_TITLE, card::DROP_TITLE_COLOR, Align::Center);
    centred_lines(c, &sub, (r.cx(), y + title_h + card::DROP_GAP), w, look::BODY, card::DROP_SUB, sub_line);
}

pub fn hit(id: Id, ev: Ev, _lay: &Layout, p: &Player) -> Option<Cmd> {
    if id != ids::STAGE {
        if !matches!(ev, Ev::Click { .. }) {
            return None;
        }
        return match id {
            REPLAY => Some(Cmd::Replay),
            START_OVER => Some(Cmd::StartOver),
            UP_CANCEL => Some(Cmd::CancelUpNext),
            UP_GO | ERR_NEXT => Some(Cmd::Next),
            ERR_SHOW => Some(Cmd::ShowInFolder),
            ERR_STORE => Some(Cmd::OpenStore),
            BROWSE => Some(Cmd::Browse),
            TOAST_ACT => p.toast.as_ref().and_then(|(t, _)| t.action.as_ref()).map(|a| (*a.then).clone()),
            _ => None,
        };
    }
    let step = i32::from(rule::VOLUME_STEP);
    match ev {
        Ev::Click { .. } => Some(if p.pop.is_some() { Cmd::ClosePop } else { Cmd::PlayPause }),
        Ev::Double => Some(Cmd::ToggleFull),
        Ev::Wheel { dy } if dy != 0.0 => Some(Cmd::VolumeStep(if dy > 0.0 { step } else { -step })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Toast, ToastAction};
    use crate::view::{demo, layout};

    const CLICK: Ev = Ev::Click { x: 0.0, y: 0.0 };

    #[test]
    fn every_button_of_the_cards_answers_with_its_command() {
        let mut p = demo::player("up-next");
        let l = layout(look::window::SOLO, &p, 1_000_000);
        let said = [
            (REPLAY, Cmd::Replay),
            (START_OVER, Cmd::StartOver),
            (UP_CANCEL, Cmd::CancelUpNext),
            (UP_GO, Cmd::Next),
            (ERR_NEXT, Cmd::Next),
            (ERR_SHOW, Cmd::ShowInFolder),
            (ERR_STORE, Cmd::OpenStore),
            (BROWSE, Cmd::Browse),
        ];
        for (id, cmd) in said {
            assert_eq!(hit(id, CLICK, &l, &p), Some(cmd), "{id}");
            // only a click is a command: the wheel over a card does not change the volume, a double click does not go full screen
            for ev in [Ev::Double, Ev::Wheel { dy: 1.0 }, Ev::Down { x: 0.0, y: 0.0 }, Ev::Up] {
                assert_eq!(hit(id, ev, &l, &p), None, "{id} {ev:?}");
            }
        }
        // the toast's button sends what the toast carries, and nothing when there is none
        assert_eq!(hit(TOAST_ACT, CLICK, &l, &p), None);
        p.toast = Some((Toast { text: "Saved".into(), action: None }, 0));
        assert_eq!(hit(TOAST_ACT, CLICK, &l, &p), None);
        p.toast = Some((Toast { text: "Saved".into(), action: Some(ToastAction { label: "Show".into(), then: Box::new(Cmd::ShowInFolder) }) }, 0));
        assert_eq!(hit(TOAST_ACT, CLICK, &l, &p), Some(Cmd::ShowInFolder));
        assert_eq!(hit(ids::STAGE + 99, CLICK, &l, &p), None);
        // the picture itself is as it was
        assert_eq!(hit(ids::STAGE, Ev::Double, &l, &p), Some(Cmd::ToggleFull));
    }

    #[test]
    fn text_wraps_at_words_at_its_own_line_ends_and_inside_a_word_too_long() {
        // every letter is one wide
        let m = |s: &str| s.chars().count() as f32;
        assert_eq!(wrap("one two three", 7.0, m), ["one two", "three"]);
        assert_eq!(wrap("one two three", 100.0, m), ["one two three"]);
        assert_eq!(wrap("- Hi.\n- Hello there.", 100.0, m), ["- Hi.", "- Hello there."]);
        assert_eq!(wrap("ab cdefghij k", 4.0, m), ["ab", "cdef", "ghij", "k"]);
        assert_eq!(wrap("このビデオは", 2.0, m), ["この", "ビデ", "オは"]);
        assert!(wrap("", 10.0, m).is_empty());
        // no room at all still ends, a letter a line
        assert_eq!(wrap("abc", 0.0, m), ["a", "b", "c"]);
    }

    #[test]
    fn the_cards_stand_where_the_mockup_puts_them() {
        // two buttons 8 apart, centred as a pair
        let r = row(500.0, 10.0, 34.0, &[100.0, 60.0], 8.0);
        assert_eq!((r[0].x, r[0].w, r[1].x, r[1].w, r[1].y, r[1].h), (416.0, 100.0, 524.0, 60.0, 10.0, 34.0));
        assert_eq!(row(500.0, 0.0, 36.0, &[120.0], 8.0)[0].x, 440.0);
        // 340 wide, 12 + 63 + 12 high, 20 from the right and 128 from the bottom
        let s = Rect::new(0.0, 0.0, 1160.0, 652.0);
        let u = up_card(s);
        assert_eq!((u.x, u.y, u.w, u.h), (800.0, 437.0, 340.0, 87.0));
        // a stage narrower than the card keeps its margins
        let u = up_card(Rect::new(100.0, 0.0, 300.0, 400.0));
        assert_eq!((u.x, u.w), (120.0, 260.0));
    }

    #[test]
    fn the_hud_and_the_toast_come_and_go_by_their_keyframes() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        let (o, k) = hud_key(0.0);
        assert!(near(o, 0.0) && near(k, hud::IN_SCALE));
        let (o, k) = hud_key(hud::IN_UNTIL);
        assert!(near(o, 1.0) && near(k, 1.0));
        let (o, k) = hud_key(0.5);
        assert!(near(o, 1.0) && k > 1.0 && k < hud::OUT_SCALE);
        let (o, k) = hud_key(1.0);
        assert!(near(o, 0.0) && near(k, hud::OUT_SCALE));
        let (o, dy) = toast_key(0.0);
        assert!(near(o, 0.0) && near(dy, toast::IN_RISE));
        assert_eq!((toast_key(toast::IN_UNTIL), toast_key(0.5)), ((1.0, 0.0), (1.0, 0.0)));
        let (o, dy) = toast_key(0.95);
        assert!(o > 0.0 && o < 1.0 && dy == 0.0);
        assert!(near(toast_key(1.0).0, 0.0));
    }

    #[test]
    fn the_error_card_names_the_real_codec() {
        // under `cargo test` the texts are Russian
        let p = demo::player("unsupported");
        let e = p.error.as_ref().unwrap();
        let why = reason(e.kind, &e.codec);
        assert!(why.contains("Indeo 5") && why.contains("не повреждён"), "{why}");
        // a codec Windows could have a decoder for sends to the Store, in words
        assert!(reason(ErrorKind::NoDecoder, "HEVC (H.265)").contains("HEVC (H.265)"));
        assert!(reason(ErrorKind::NoDecoder, "HEVC (H.265)").contains("Microsoft Store"));
        assert!(!why.contains("Microsoft Store") && !reason(ErrorKind::Unsupported, "HEVC (H.265)").contains("Microsoft Store"));
        assert!(reason(ErrorKind::NoDecoder, "Indeo 5").contains("Indeo 5"));
        // with no codec to name there is no hole in the sentence
        for kind in [ErrorKind::NoDecoder, ErrorKind::Unsupported, ErrorKind::NotFound, ErrorKind::Damaged, ErrorKind::Network, ErrorKind::Other] {
            let why = reason(kind, "");
            assert!(!why.is_empty() && !why.contains("{}") && !why.contains("  "), "{kind:?}: {why}");
        }
    }
}
