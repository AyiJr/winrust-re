//! The emoji and symbol picker (Win+. and Win+;), as the owner's mockup draws it: a 360 × 468 card at the caret with a grip, three
//! tabs (emoji, symbols and the bar's own clipboard history), a search field that finds names in Russian and English, a grid of
//! eight 40 px cells, under it the name of the cell under the pointer or the selected one, and the strip of ten categories at the
//! bottom. A right click on an emoji that takes a skin tone picks its tone. Arrows move, Enter puts the pick into the window that
//! had the focus (see `crate::emoji`), Esc closes the tone menu, then clears the field, then closes.

use std::cell::Cell;
use std::sync::OnceLock;

use winrust_common::style::pal;

use super::anim::EASE;
use super::gfx::{Align, Canvas, Font, Gfx, Rect, Rgba};
use super::panel::{Along, Button, Content, Cx, Dir, Entry as Rise, Exit, Frame, Id, Look, Mods, Origin, Place, Pose, Shadow};
use crate::emoji::{Kept, SIZE};

#[path = "emoji_data.rs"]
mod data;

/// An emoji of the table (upstream's, from Unicode's emoji-test.txt): `cat` 1..9 is its group in the strip.
#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub ch: &'static str,
    pub name: &'static str,
    pub kw: &'static str,
    pub cat: u8,
}

const W: f32 = SIZE.0;
const H: f32 = SIZE.1;
const COLS: usize = 8;
const CELL: f32 = 40.0;
/// The grid's row pitch: a cell and the 2 px between rows.
const PITCH: f32 = 42.0;
/// Where the list starts: under the grip, the tabs and the field.
const LIST_TOP: f32 = 94.0;
const FOOT: f32 = 48.0;
const STRIP: f32 = 44.0;
/// A section's caption (`.sh`: 12 above, a 15 px line, 6 below).
const CAPTION: f32 = 33.0;
const CLIP_ROW: f32 = 48.0;

// what `hit` answers
const TAB: i32 = 1; // + tab
const CLOSE: i32 = 10;
const CLEAR: i32 = 11;
const CAT: i32 = 20; // + category
const TONE_OUT: i32 = 499;
const TONE: i32 = 500; // + tone
const ITEM: i32 = 1000; // + cell or clipboard row

const T1: Rgba = Rgba::css(236, 238, 244, 1.0);
const T2: Rgba = Rgba::css(163, 169, 184, 1.0);
const T3: Rgba = Rgba::css(138, 144, 162, 1.0);
const T4: Rgba = Rgba::pair(0x5f6474, 0x9298a6);
/// `--menu`: the card's own paint, nearly opaque.
const CARD: Rgba = Rgba::pair(0x1e1f26, 0xfcfcfd);

const TONES: [&str; 6] = ["", "\u{1F3FB}", "\u{1F3FC}", "\u{1F3FD}", "\u{1F3FE}", "\u{1F3FF}"];

/// The first code points of the emojis that take a skin tone (Unicode's `Emoji_Modifier_Base`).
const MODIFIER_BASE: [(u32, u32); 40] = [
    (0x261D, 0x261D), (0x26F9, 0x26F9), (0x270A, 0x270D), (0x1F385, 0x1F385), (0x1F3C2, 0x1F3C4), (0x1F3C7, 0x1F3C7), (0x1F3CA, 0x1F3CC),
    (0x1F442, 0x1F443), (0x1F446, 0x1F450), (0x1F466, 0x1F478), (0x1F47C, 0x1F47C), (0x1F481, 0x1F483), (0x1F485, 0x1F487), (0x1F48F, 0x1F48F),
    (0x1F491, 0x1F491), (0x1F4AA, 0x1F4AA), (0x1F574, 0x1F575), (0x1F57A, 0x1F57A), (0x1F590, 0x1F590), (0x1F595, 0x1F596), (0x1F645, 0x1F647),
    (0x1F64B, 0x1F64F), (0x1F6A3, 0x1F6A3), (0x1F6B4, 0x1F6B6), (0x1F6C0, 0x1F6C0), (0x1F6CC, 0x1F6CC), (0x1F90C, 0x1F90C), (0x1F90F, 0x1F90F),
    (0x1F918, 0x1F91F), (0x1F926, 0x1F926), (0x1F930, 0x1F939), (0x1F93C, 0x1F93E), (0x1F977, 0x1F977), (0x1F9B5, 0x1F9B6), (0x1F9B8, 0x1F9B9),
    (0x1F9BB, 0x1F9BB), (0x1F9CD, 0x1F9CF), (0x1F9D1, 0x1F9DD), (0x1FAC3, 0x1FAC5), (0x1FAF0, 0x1FAF8),
];

/// Whether `ch` takes a skin tone: its first code point does, and it is one person (a ZWJ sequence of two people does not).
fn takes_tone(ch: &str) -> bool {
    let Some(first) = ch.chars().next() else { return false };
    ch.matches('\u{200D}').count() <= 1 && MODIFIER_BASE.iter().any(|&(a, b)| (a..=b).contains(&(first as u32)))
}

/// `ch` with skin tone `tone` (a modifier, or "" for none): the modifier follows the first code point, in place of its
/// variation selector.
fn with_tone(ch: &str, tone: &str) -> String {
    if tone.is_empty() {
        return ch.to_string();
    }
    let mut it = ch.chars();
    let Some(first) = it.next() else { return String::new() };
    let rest = it.as_str();
    format!("{first}{tone}{}", rest.strip_prefix('\u{FE0F}').unwrap_or(rest))
}

/// A cell: an emoji or a symbol, with its English and (when known) Russian name.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Item {
    ch: &'static str,
    en: &'static str,
    ru: &'static str,
    kw: &'static str,
    cat: u8,
    sym: bool,
}

impl Item {
    fn tone(&self) -> bool {
        !self.sym && takes_tone(self.ch)
    }

    fn finds(&self, q: &str) -> bool {
        self.ch == q || self.en.contains(q) || self.kw.contains(q) || self.ru.to_lowercase().contains(q)
    }
}

/// Every emoji this Windows can draw (the table is newer than its emoji face), with its Russian name looked up once.
fn emojis() -> &'static [Item] {
    static ALL: OnceLock<Vec<Item>> = OnceLock::new();
    ALL.get_or_init(|| {
        let firsts: Vec<u32> = data::EMOJIS.iter().map(|e| e.ch.chars().next().map_or(0, |c| c as u32)).collect();
        let drawn = super::gfx::font_coverage("Segoe UI Emoji", &firsts);
        data::EMOJIS
            .iter()
            .zip(drawn)
            .filter_map(|(e, ok)| ok.then_some(e))
            .map(|e| {
                let bare = e.ch.replace('\u{FE0F}', "");
                let ru = data::RU.iter().find(|r| r.0 == bare).map_or("", |r| r.1);
                Item { ch: e.ch, en: e.name, ru, kw: e.kw, cat: e.cat, sym: false }
            })
            .collect()
    })
}

fn symbol(s: &(&'static str, &'static str, &'static str)) -> Item {
    Item { ch: s.0, en: s.1, ru: s.2, kw: "", cat: 0, sym: true }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Emoji,
    Symbols,
    Clip,
}

/// The ten categories of the strip: the mockup's line icons and names (0 is the recently used).
fn cats() -> [(&'static str, &'static str); 10] {
    [
        ("M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2", t!("Недавние", "Recently used", ja: "最近使用したもの", pt: "Usados recentemente", zh: "最近使用")),
        ("M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM8.5 14.5a4.5 4.5 0 0 0 7 0M9 9.5h.01M15 9.5h.01", t!("Смайлы", "Smileys", ja: "スマイリー", pt: "Carinhas", zh: "笑脸")),
        ("M12 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4.5 21a7.5 7.5 0 0 1 15 0", t!("Люди и жесты", "People", ja: "人とジェスチャー", pt: "Pessoas", zh: "人物和手势")),
        ("M7 9.5a2 2 0 1 0 0-.01zM17 9.5a2 2 0 1 0 0-.01zM10 5.5a2 2 0 1 0 0-.01zM14 5.5a2 2 0 1 0 0-.01zM12 12.5c-3 0-5.5 3.5-5.5 5.5 0 1.5 1.5 2.5 3 2 1-.3 1.7-.5 2.5-.5s1.5.2 2.5.5c1.5.5 3-.5 3-2 0-2-2.5-5.5-5.5-5.5z", t!("Природа", "Animals and nature", ja: "動物と自然", pt: "Animais e natureza", zh: "动物和自然")),
        ("M5 11h14a7 7 0 0 1-14 0zM8 3c0 2 1.5 2 1.5 4M12 3c0 2 1.5 2 1.5 4M16 3c0 2 1.5 2 1.5 4", t!("Еда", "Food and drink", ja: "食べ物と飲み物", pt: "Comida e bebida", zh: "食物和饮料")),
        ("M3 14l18-7-7 18-2.5-8.5z", t!("Путешествия", "Travel and places", ja: "旅行と場所", pt: "Viagens e lugares", zh: "旅行和地点")),
        ("M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3.5 9.5c5 1 12 1 17 0M3.5 14.5c5-1 12-1 17 0M12 3c-3 5-3 13 0 18", t!("Занятия", "Activities", ja: "アクティビティ", pt: "Atividades", zh: "活动")),
        ("M9 18h6M10 21h4M12 3a6 6 0 0 0-3.5 10.9V15.5h7v-1.6A6 6 0 0 0 12 3z", t!("Предметы", "Objects", ja: "物", pt: "Objetos", zh: "物品")),
        ("M12 20.5s-8-4.7-8-10.5a4.5 4.5 0 0 1 8-2.8 4.5 4.5 0 0 1 8 2.8c0 5.8-8 10.5-8 10.5z", t!("Символы", "Symbols", ja: "記号", pt: "Símbolos", zh: "符号")),
        ("M5 21V4M5 4h11l-2 4 2 4H5", t!("Флаги", "Flags", ja: "旗", pt: "Bandeiras", zh: "旗帜")),
    ]
}

fn tab_look(t: Tab) -> (&'static str, &'static str) {
    match t {
        Tab::Emoji => ("M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM8.5 14.5a4.5 4.5 0 0 0 7 0M9 9.5h.01M15 9.5h.01", t!("Эмодзи", "Emoji", ja: "絵文字", pt: "Emoji", zh: "表情")),
        Tab::Symbols => ("M5 20h5v-2.5a6.5 6.5 0 1 1 4 0V20h5", t!("Символы", "Symbols", ja: "記号", pt: "Símbolos", zh: "符号")),
        Tab::Clip => ("M9 4h6v3H9zM7 5.5H5V21h14V5.5h-2", t!("Буфер", "Clipboard", ja: "クリップボード", pt: "Área de transf.", zh: "剪贴板")),
    }
}

const TABS: [Tab; 3] = [Tab::Emoji, Tab::Symbols, Tab::Clip];

fn ru() -> bool {
    winrust_common::lang() == winrust_common::Lang::Ru
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

fn code_points(ch: &str) -> String {
    ch.chars().filter(|&c| c != '\u{FE0F}').map(|c| format!("U+{:04X}", c as u32)).collect::<Vec<_>>().join(" ")
}

/// A group of cells in the list: its caption and its cells in `items`.
struct Sec {
    title: String,
    start: usize,
    len: usize,
}

pub struct EmojiPanel {
    tab: Tab,
    cat: u8,
    query: String,
    /// The cell (or clipboard row) Enter puts in; the arrows move it.
    sel: Cell<usize>,
    scroll: f32,
    /// The cell whose skin tone menu is open.
    tone_menu: Option<usize>,
    kept: Kept,
    clip_all: Vec<String>,
    /// The top left corner of the box, device pixels, and the window that had the focus.
    at: (i32, i32),
    target: isize,
    items: Vec<Item>,
    clip: Vec<String>,
    secs: Vec<Sec>,
    /// The cells (or rows) in the list's own coordinates (0 at the list's top, before scrolling), and the list's height.
    rects: Vec<Rect>,
    content_h: f32,
    /// The arrows moved the selection since the pointer last did: the name below is the selected cell's.
    keyed: Cell<bool>,
    /// The arrows moved the selection: the next frame scrolls it into view.
    moved: Cell<bool>,
    last_hover: Option<i32>,
}

impl EmojiPanel {
    #[must_use]
    pub fn new(at: (i32, i32), target: isize, kept: Kept, clip: Vec<String>) -> Self {
        let mut p = Self {
            tab: Tab::Emoji,
            cat: 0,
            query: String::new(),
            sel: Cell::new(0),
            scroll: 0.0,
            tone_menu: None,
            kept,
            clip_all: clip,
            at,
            target,
            items: Vec::new(),
            clip: Vec::new(),
            secs: Vec::new(),
            rects: Vec::new(),
            content_h: 0.0,
            keyed: Cell::new(true),
            moved: Cell::new(false),
            last_hover: None,
        };
        p.rebuild();
        p
    }

    /// A state for the renderer of previews: `tab`, category `cat`, `q` typed, cell `sel` selected, the tone menu open on it.
    #[must_use]
    pub fn in_state(mut self, tab: Tab, cat: u8, q: &str, sel: usize, tone_menu: bool) -> Self {
        self.tab = tab;
        self.cat = cat;
        self.query = q.to_string();
        self.rebuild();
        self.sel.set(sel.min(self.count().saturating_sub(1)));
        self.reveal();
        self.tone_menu = tone_menu.then_some(self.sel.get()).filter(|&i| self.items.get(i).is_some_and(Item::tone));
        self
    }

    fn count(&self) -> usize {
        if self.tab == Tab::Clip { self.clip.len() } else { self.items.len() }
    }

    fn strip(&self) -> bool {
        self.tab == Tab::Emoji
    }

    fn list_view(&self) -> Rect {
        Rect::new(0.0, LIST_TOP, W, H - FOOT - if self.strip() { STRIP } else { 0.0 } - LIST_TOP)
    }

    /// What the tab, the category and the query list, laid out.
    fn rebuild(&mut self) {
        let q = self.query.trim().to_lowercase();
        self.items.clear();
        self.secs.clear();
        self.clip.clear();
        let mut push = |items: &mut Vec<Item>, title: String, list: Vec<Item>| {
            if !list.is_empty() {
                self.secs.push(Sec { title, start: items.len(), len: list.len() });
                items.extend(list);
            }
        };
        let mut items = Vec::new();
        match self.tab {
            Tab::Emoji if !q.is_empty() => push(&mut items, t!("Результаты", "Results", ja: "結果", pt: "Resultados", zh: "结果").into(), emojis().iter().filter(|e| e.finds(&q)).copied().collect()),
            Tab::Emoji if self.cat == 0 => {
                let recent = self.kept.recent.iter().filter_map(|r| emojis().iter().find(|e| e.ch == r)).copied().collect();
                push(&mut items, cats()[0].1.into(), recent);
                push(&mut items, cats()[1].1.into(), emojis().iter().filter(|e| e.cat == 1).take(32).copied().collect());
            }
            Tab::Emoji => push(&mut items, cats()[self.cat as usize].1.into(), emojis().iter().filter(|e| e.cat == self.cat).copied().collect()),
            Tab::Symbols => {
                for (title_ru, title_en, list) in data::SYMBOLS {
                    let title = if ru() { *title_ru } else { *title_en };
                    push(&mut items, title.into(), list.iter().map(symbol).filter(|s| q.is_empty() || s.finds(&q)).collect());
                }
            }
            Tab::Clip => self.clip = self.clip_all.iter().filter(|c| q.is_empty() || c.to_lowercase().contains(&q)).cloned().collect(),
        }
        self.items = items;
        self.layout();
        self.sel.set(self.sel.get().min(self.count().saturating_sub(1)));
    }

    fn layout(&mut self) {
        self.rects.clear();
        let gap = (W - 24.0 - COLS as f32 * CELL) / (COLS - 1) as f32;
        let mut y = 0.0;
        if self.tab == Tab::Clip {
            if !self.clip.is_empty() {
                y += CAPTION;
                for _ in &self.clip {
                    self.rects.push(Rect::new(12.0, y, W - 24.0, CLIP_ROW));
                    y += CLIP_ROW;
                }
            }
        } else {
            for s in &self.secs {
                y += CAPTION;
                for k in 0..s.len {
                    self.rects.push(Rect::new(12.0 + (k % COLS) as f32 * (CELL + gap), y + (k / COLS) as f32 * PITCH, CELL, CELL));
                }
                y += s.len.div_ceil(COLS) as f32 * PITCH - 2.0;
            }
        }
        self.content_h = y + 8.0;
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    fn max_scroll(&self) -> f32 {
        (self.content_h - self.list_view().h).max(0.0)
    }

    /// Scrolls so that the selected cell is in view.
    fn reveal(&mut self) {
        let Some(r) = self.rects.get(self.sel.get()) else { return };
        let v = self.list_view().h;
        let top = if self.sel.get() < COLS { 0.0 } else { r.y - 4.0 };
        if top < self.scroll {
            self.scroll = top;
        } else if r.y + r.h + 8.0 > self.scroll + v {
            self.scroll = r.y + r.h + 8.0 - v;
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    /// A cell's box on the card now (scrolled).
    fn on_card(&self, i: usize) -> Option<Rect> {
        let r = *self.rects.get(i)?;
        Some(Rect::new(r.x, r.y + LIST_TOP - self.scroll, r.w, r.h))
    }

    /// What a cell puts in: the emoji with the tone picked for it.
    fn text_of(&self, it: &Item) -> String {
        if it.tone() { with_tone(it.ch, self.kept.tone(it.ch)) } else { it.ch.to_string() }
    }

    fn tab_rect(i: usize) -> Rect {
        Rect::new(14.0 + i as f32 * 100.0, 18.0, 98.0, 28.0)
    }

    fn cat_rect(i: usize) -> Rect {
        let gap = (W - 16.0 - 10.0 * 32.0) / 9.0;
        Rect::new(8.0 + i as f32 * (32.0 + gap), H - STRIP + 6.0, 32.0, 32.0)
    }

    const CLOSE_R: Rect = Rect { x: 322.0, y: 18.0, w: 28.0, h: 28.0 };
    const FIELD: Rect = Rect { x: 12.0, y: 58.0, w: 336.0, h: 32.0 };
    const CLEAR_R: Rect = Rect { x: 318.0, y: 63.0, w: 22.0, h: 22.0 };

    /// The tone menu's box and its six buttons, next to cell `i`.
    fn tone_rects(&self, i: usize) -> Option<(Rect, [Rect; 6])> {
        let c = self.on_card(i)?;
        let (w, h) = (6.0 + 6.0 * 40.0 + 5.0 * 2.0 + 6.0, 6.0 + 23.0 + 40.0 + 6.0);
        let x = (c.x - 6.0).clamp(8.0, W - 8.0 - w);
        let below = c.y + c.h + 4.0;
        let y = if below + h <= H - 8.0 { below } else { (c.y - 4.0 - h).max(8.0) };
        let b = Rect::new(x, y, w, h);
        Some((b, std::array::from_fn(|k| Rect::new(b.x + 6.0 + k as f32 * 42.0, b.y + 29.0, 40.0, 40.0))))
    }

    /// Puts item `i` (a cell or a clipboard row) into the window that had the focus, and closes.
    fn pick(&mut self, i: usize, cx: &mut Cx) {
        let target = self.target;
        if self.tab == Tab::Clip {
            let Some(s) = self.clip.get(i).cloned() else { return };
            // SAFETY: the window was the foreground one when the picker opened; `paste` checks it is still there.
            cx.close_then(move || unsafe { crate::emoji::paste(target, &s) });
            return;
        }
        let Some(it) = self.items.get(i).copied() else { return };
        let s = self.text_of(&it);
        if !it.sym {
            self.kept.used(it.ch);
            crate::emoji::save(&self.kept);
        }
        // SAFETY: as above, `put` checks the window.
        cx.close_then(move || unsafe { crate::emoji::put(target, &s) });
    }

    fn set_tab(&mut self, t: Tab) {
        self.tab = t;
        self.query.clear();
        self.tone_menu = None;
        self.sel.set(0);
        self.scroll = 0.0;
        self.rebuild();
    }

    fn draw_list(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let v = self.list_view();
        let dy = LIST_TOP - self.scroll;
        let hover = f.hover.filter(|&h| h >= ITEM).map(|h| (h - ITEM) as usize);
        let sel = self.sel.get();
        if self.count() == 0 {
            let none = t!("Ничего не нашлось", "Nothing found", ja: "見つかりませんでした", pt: "Nada encontrado", zh: "未找到");
            let hint = if self.tab == Tab::Emoji {
                t!("Ищем по названиям на русском и английском. Попробуйте «радость» или «smile».", "Names in English and Russian are searched. Try “smile” or “радость”.", ja: "英語とロシア語の名前で検索します。「smile」などを試してください。", pt: "Busca nomes em inglês e russo. Tente “smile” ou “радость”.", zh: "按英文和俄文名称搜索。试试“smile”或“радость”。")
            } else if self.tab == Tab::Clip && self.clip_all.is_empty() {
                t!("История пуста: скопируйте текст", "The history is empty: copy some text", ja: "履歴は空です。テキストをコピーしてください", pt: "O histórico está vazio: copie um texto", zh: "历史为空：请复制一些文本")
            } else {
                t!("Попробуйте другое слово.", "Try another word.", ja: "別の言葉を試してください。", pt: "Tente outra palavra.", zh: "试试别的词。")
            };
            let y = v.y + 56.0;
            c.text_color("🔍", Rect::new(0.0, y, W, 30.0), Font::new(28.0, 400), T1.alpha(0.6), Align::Center);
            let title = if self.tab == Tab::Clip && self.clip_all.is_empty() { t!("Буфер обмена пуст", "The clipboard is empty", ja: "クリップボードは空です", pt: "A área de transferência está vazia", zh: "剪贴板为空") } else { none };
            c.text(title, Rect::new(24.0, y + 42.0, W - 48.0, 18.0), Font::new(13.0, 500), T2, Align::Center);
            c.text_wrapped(hint, Rect::new(24.0, y + 66.0, W - 48.0, 54.0), Font::new(13.0, 400), T3, 18.0, 3);
            return;
        }
        c.clipped(v, |c| {
            if self.tab == Tab::Clip {
                c.text(t!("История буфера", "Clipboard history", ja: "クリップボードの履歴", pt: "Histórico da área de transferência", zh: "剪贴板历史记录"), Rect::new(16.0, dy + 12.0, W - 32.0, 15.0), Font::new(12.0, 400), T3, Align::Start);
                for (i, s) in self.clip.iter().enumerate() {
                    let r = Rect::new(self.rects[i].x, self.rects[i].y + dy, self.rects[i].w, self.rects[i].h);
                    if r.y > v.y + v.h || r.y + r.h < v.y {
                        continue;
                    }
                    let on = i == sel || hover == Some(i);
                    c.fill(r, 10.0, Rgba::white(if on { 0.07 } else { 0.0 }));
                    let tile = Rect::new(r.x + 10.0, r.cy() - 16.0, 32.0, 32.0);
                    c.fill(tile, 8.0, Rgba::white(0.07));
                    let link = s.starts_with("http://") || s.starts_with("https://");
                    let icon = if link { "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1" } else { "M5 5h14v14H5zM9 9h6M9 13h4" };
                    c.icon(icon, (tile.cx(), tile.cy()), 15.0, 1.9, T2, 0.0);
                    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
                    let tx = tile.x + 32.0 + 12.0;
                    c.text_fit(&one, Rect::new(tx, r.cy() - 16.0, r.x + r.w - 10.0 - tx, 16.0), Font::new(13.0, 400), T1, Align::Start);
                    let meta = if link { t!("Ссылка", "Link", ja: "リンク", pt: "Link", zh: "链接") } else { t!("Текст", "Text", ja: "テキスト", pt: "Texto", zh: "文本") };
                    c.text(meta, Rect::new(tx, r.cy() + 2.0, 200.0, 15.0), Font::new(12.0, 400), T3, Align::Start);
                }
                return;
            }
            for s in &self.secs {
                let first = self.rects[s.start];
                c.text(&s.title, Rect::new(16.0, first.y + dy - CAPTION + 12.0, W - 32.0, 15.0), Font::new(12.0, 400), T3, Align::Start);
            }
            for (i, it) in self.items.iter().enumerate() {
                let r = Rect::new(self.rects[i].x, self.rects[i].y + dy, CELL, CELL);
                if r.y > v.y + v.h || r.y + r.h < v.y {
                    continue;
                }
                if i == sel {
                    c.fill(r, 10.0, accent.alpha(0.22));
                    c.ring(r.inset(0.75), 9.25, 1.5, accent);
                } else {
                    let h = f.hover(ITEM + i as i32, 100, EASE);
                    c.fill(r, 10.0, Rgba::white(0.08 * h));
                }
                if it.sym {
                    c.text(it.ch, r, Font::new(18.0, 400), T1, Align::Center);
                } else {
                    c.text_color(&self.text_of(it), r, Font::new(22.0, 400), T1, Align::Center);
                }
                if it.tone() {
                    c.circle(r.x + r.w - 6.5, r.y + r.h - 6.5, 2.5, Rgba::white(0.35));
                }
            }
        });
        // a thin bar shows where in a long list the view is
        if self.max_scroll() > 0.0 {
            let k = v.h / self.content_h;
            let th = (v.h * k).max(24.0);
            let ty = v.y + (v.h - th) * (self.scroll / self.max_scroll());
            c.fill(Rect::new(W - 6.0, ty, 3.0, th), 1.5, Rgba::white(0.2));
        }
    }

    fn draw_foot(&self, c: &mut Canvas<'_>, f: &Frame<'_>) {
        let y = H - FOOT - if self.strip() { STRIP } else { 0.0 };
        c.fill(Rect::new(0.0, y, W, 1.0), 0.0, Rgba::white(0.07));
        // the key on the right: "Enter to insert"
        let (kf, tf) = (Font::new(11.0, 500), Font::new(12.0, 400));
        let label = t!("вставить", "to insert", ja: "挿入", pt: "inserir", zh: "插入");
        let (lw, kw) = (c.measure(label, tf), c.measure("Enter", kf) + 12.0);
        let rx = W - 14.0;
        c.text(label, Rect::new(rx - lw, y + 16.0, lw + 2.0, 16.0), tf, T3, Align::Start);
        let k = Rect::new(rx - lw - 6.0 - kw, y + 14.0, kw, 20.0);
        c.fill(k, 5.0, Rgba::white(0.08));
        c.ring(k, 5.0, 1.0, Rgba::white(0.08));
        c.text("Enter", k, kf, T2, Align::Center);
        let right = k.x - 10.0;
        if self.count() == 0 {
            return;
        }
        let hover = f.hover.filter(|&h| h >= ITEM).map(|h| (h - ITEM) as usize).filter(|_| !self.keyed.get());
        let i = hover.unwrap_or(self.sel.get());
        let tx = 14.0 + 30.0 + 10.0;
        if self.tab == Tab::Clip {
            let Some(s) = self.clip.get(i) else { return };
            let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
            c.text_fit(&one, Rect::new(14.0, y + 7.0, right - 14.0, 17.0), Font::new(13.0, 500), T1, Align::Start);
            c.text_fit(t!("Вставится в окно с курсором", "Pastes into the window with the cursor", ja: "カーソルのあるウィンドウに貼り付けます", pt: "Cola na janela com o cursor", zh: "粘贴到有光标的窗口"), Rect::new(14.0, y + 25.0, right - 14.0, 15.0), Font::new(12.0, 400), T3, Align::Start);
            return;
        }
        let Some(it) = self.items.get(i) else { return };
        let glyph = Rect::new(14.0, y, 30.0, FOOT);
        if it.sym {
            c.text(it.ch, glyph, Font::new(22.0, 400), T1, Align::Center);
        } else {
            c.text_color(&self.text_of(it), glyph, Font::new(24.0, 400), T1, Align::Center);
        }
        let name = capital(if ru() && !it.ru.is_empty() { it.ru } else { it.en });
        let sub = if it.tone() {
            t!("ПКМ — выбрать тон кожи", "Right-click to pick a skin tone", ja: "右クリックで肌の色を選択", pt: "Clique com o botão direito para escolher o tom de pele", zh: "右键选择肤色").to_string()
        } else if it.sym {
            code_points(it.ch)
        } else if ru() {
            capital(it.en)
        } else if winrust_common::lang() == winrust_common::Lang::En && !it.ru.is_empty() {
            capital(it.ru)
        } else {
            code_points(it.ch)
        };
        c.text_fit(&name, Rect::new(tx, y + 7.0, right - tx, 17.0), Font::new(13.0, 500), T1, Align::Start);
        c.text_fit(&sub, Rect::new(tx, y + 25.0, right - tx, 15.0), Font::new(12.0, 400), T3, Align::Start);
    }
}

impl Content for EmojiPanel {
    fn id(&self) -> Id {
        Id::Emoji
    }

    /// `.pk`: the menu's paint (`--menu`, nearly opaque), radius 16, `0 24px 60px rgba(0,0,0,.45)`.
    fn look(&self) -> Look {
        let mut l = Look::dense(16.0, Shadow { dy: 24.0, blur: 60.0, color: Rgba::css(0, 0, 0, 0.45) });
        l.tint = CARD.alpha(0.98);
        l.ring_out = Rgba::css(0, 0, 0, 0.6);
        l.ring_in = Rgba::white(0.07);
        l
    }

    fn place(&self) -> Place {
        Place { along: Along::Abs(self.at.0, self.at.1), gap: 0.0 }
    }

    /// `em_in`: from 6 px up at .98, transparent, in .2 s.
    fn entry(&self) -> Rise {
        Rise { from: Pose { opacity: 0.0, dx: 0.0, dy: -6.0, k: 0.98, clip: None }, dur: 200, ease: EASE, origin: Origin::Frac(0.5, 0.0) }
    }

    fn exit(&self) -> Exit {
        Exit { to: Pose { opacity: 0.0, ..Pose::REST }, dur: 140, ease: EASE, origin: Origin::Frac(0.5, 0.0) }
    }

    fn size(&mut self, _g: &mut Gfx) -> (f32, f32) {
        (W, H)
    }

    fn typing(&self) -> bool {
        true
    }

    /// The caret of the field blinks.
    fn pulse(&self) -> u32 {
        265
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        if f.hover != self.last_hover {
            // the pointer moved onto another cell: the name below follows it again (the arrows move the hover to the selection)
            self.last_hover = f.hover;
            if f.hover != Some(ITEM + self.sel.get() as i32) {
                self.keyed.set(false);
            }
        }
        if self.moved.replace(false) {
            self.reveal();
        }
        let accent = Rgba::colorref(pal().accent);
        // the grip
        c.fill(Rect::new(W / 2.0 - 18.0, 6.0, 36.0, 4.0), 2.0, Rgba::white(0.18));
        // the tabs: a segmented control (`.sg`)
        c.fill(Rect::new(12.0, 16.0, 302.0, 32.0), 8.0, Rgba::white(0.07));
        for (i, t) in TABS.into_iter().enumerate() {
            let r = Self::tab_rect(i);
            let on = t == self.tab;
            if on {
                let paint = if winrust_common::style::light() { Rgba::pure_white(1.0) } else { Rgba::pure_white(0.14) };
                c.shadow(r, 6.0, 1.0, 2.0, Rgba::css(0, 0, 0, 0.14));
                c.fill(r, 6.0, paint);
            }
            let (icon, label) = tab_look(t);
            let font = Font::new(13.0, 500);
            let w = 14.0 + 6.0 + c.measure(label, font).min(r.w - 30.0);
            let x = r.cx() - w / 2.0;
            let ink = if on || f.hover == Some(TAB + i as i32) { T1 } else { T2 };
            c.icon(icon, (x + 7.0, r.cy()), 14.0, 2.0, ink, 0.0);
            c.text_fit(label, Rect::new(x + 20.0, r.y, w - 20.0 + 1.0, r.h), font, ink, Align::Start);
        }
        let h = f.hover(CLOSE, 150, EASE);
        c.fill(Self::CLOSE_R, 8.0, Rgba::white(0.08 * h));
        c.icon("M6 6l12 12M18 6L6 18", (Self::CLOSE_R.cx(), Self::CLOSE_R.cy()), 13.0, 2.2, T2.mix(T1, h), 0.0);

        // the field: always focused (`.fld:focus-within`: an accent ring)
        let fr = Self::FIELD;
        c.fill(fr, 8.0, Rgba::white(0.06));
        c.ring(fr.inset(0.75), 7.25, 1.5, accent);
        c.icon("M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4", (fr.x + 15.0, fr.cy()), 14.0, 2.0, T3, 0.0);
        let tx = fr.x + 30.0;
        let tw = if self.query.is_empty() { fr.x + fr.w - 8.0 - tx } else { Self::CLEAR_R.x - 6.0 - tx };
        let font = Font::new(13.0, 400);
        if self.query.is_empty() {
            let ph = match self.tab {
                Tab::Clip => t!("Поиск в буфере", "Search clipboard", ja: "クリップボードを検索", pt: "Pesquisar na área de transferência", zh: "搜索剪贴板"),
                Tab::Symbols => t!("Поиск символов", "Search symbols", ja: "記号を検索", pt: "Pesquisar símbolos", zh: "搜索符号"),
                Tab::Emoji => t!("Поиск: «кот», «heart»…", "Search: “cat”, “сердце”…", ja: "検索: 「cat」「heart」…", pt: "Pesquisar: “cat”, “heart”…", zh: "搜索：“cat”、“heart”…"),
            };
            c.text_fit(ph, Rect::new(tx, fr.y, tw, fr.h), font, T4, Align::Start);
        } else {
            c.text_fit(&self.query, Rect::new(tx, fr.y, tw, fr.h), font, T1, Align::Start);
            let hc = f.hover(CLEAR, 150, EASE);
            c.fill(Self::CLEAR_R, 6.0, Rgba::white(0.08 * hc));
            c.icon("M6 6l12 12M18 6L6 18", (Self::CLEAR_R.cx(), Self::CLEAR_R.cy()), 11.0, 2.6, T2, 0.0);
        }
        if (f.now / 530).is_multiple_of(2) {
            let w = c.measure(&self.query, font).min(tw);
            c.fill(Rect::new(tx + w + 1.0, fr.cy() - 8.0, 1.0, 16.0), 0.0, T1);
        }

        self.draw_list(c, f, accent);
        self.draw_foot(c, f);

        // the categories (`.ct`): the one shown in the accent
        if self.strip() {
            let y = H - STRIP;
            c.fill(Rect::new(0.0, y, W, STRIP), 0.0, Rgba::white(0.035));
            c.fill(Rect::new(0.0, y, W, 1.0), 0.0, Rgba::white(0.06));
            let searching = !self.query.trim().is_empty();
            for (i, (icon, _)) in cats().into_iter().enumerate() {
                let r = Self::cat_rect(i);
                let on = !searching && self.cat as usize == i;
                let h = f.hover(CAT + i as i32, 120, EASE);
                if on {
                    c.fill(r, 8.0, accent.alpha(0.14));
                } else {
                    c.fill(r, 8.0, Rgba::white(0.06 * h));
                }
                c.icon(icon, (r.cx(), r.cy()), 17.0, 1.8, if on { accent.accent_text() } else { T3.mix(T1, h) }, 0.0);
            }
        }

        // the skin tone menu over everything
        if let Some((b, buttons)) = self.tone_menu.and_then(|i| self.tone_rects(i)) {
            let it = self.items[self.tone_menu.unwrap_or(0)];
            c.shadow(b, 14.0, 12.0, 32.0, Rgba::css(0, 0, 0, 0.4));
            c.fill(b, 14.0, CARD.alpha(0.98));
            c.ring(b, 14.0, 1.0, Rgba::white(0.1));
            c.text(t!("Тон кожи", "Skin tone", ja: "肌の色", pt: "Tom de pele", zh: "肤色"), Rect::new(b.x + 12.0, b.y + 8.0, b.w - 24.0, 15.0), Font::new(12.0, 400), T3, Align::Start);
            let cur = self.kept.tone(it.ch);
            for (k, r) in buttons.into_iter().enumerate() {
                let h = f.hover(TONE + k as i32, 100, EASE);
                c.fill(r, 10.0, Rgba::white(0.1 * h));
                if TONES[k] == cur {
                    c.ring(r.inset(0.75), 9.25, 1.5, accent);
                }
                c.text_color(&with_tone(it.ch, TONES[k]), r, Font::new(22.0, 400), T1, Align::Center);
            }
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        if let Some(i) = self.tone_menu {
            let (_, buttons) = self.tone_rects(i)?;
            return Some(buttons.iter().position(|r| r.contains(x, y)).map_or(TONE_OUT, |k| TONE + k as i32));
        }
        if let Some(i) = (0..3).find(|&i| Self::tab_rect(i).contains(x, y)) {
            return Some(TAB + i as i32);
        }
        if Self::CLOSE_R.contains(x, y) {
            return Some(CLOSE);
        }
        if !self.query.is_empty() && Self::CLEAR_R.contains(x, y) {
            return Some(CLEAR);
        }
        if self.strip() {
            if let Some(i) = (0..10).find(|&i| Self::cat_rect(i).contains(x, y)) {
                return Some(CAT + i as i32);
            }
        }
        if !self.list_view().contains(x, y) {
            return None;
        }
        (0..self.count()).find(|&i| self.on_card(i).is_some_and(|r| r.contains(x, y))).map(|i| ITEM + i as i32)
    }

    fn click(&mut self, id: i32, b: Button, cx: &mut Cx) {
        match id {
            TONE_OUT => self.tone_menu = None,
            id if (TONE..TONE + 6).contains(&id) => {
                if let Some(it) = self.tone_menu.take().and_then(|i| self.items.get(i)) {
                    self.kept.set_tone(it.ch, TONES[(id - TONE) as usize]);
                    crate::emoji::save(&self.kept);
                }
            }
            id if (TAB..TAB + 3).contains(&id) => self.set_tab(TABS[(id - TAB) as usize]),
            CLOSE => cx.close(),
            CLEAR => {
                self.query.clear();
                self.sel.set(0);
                self.rebuild();
            }
            id if (CAT..CAT + 10).contains(&id) => {
                self.cat = (id - CAT) as u8;
                self.query.clear();
                self.sel.set(0);
                self.scroll = 0.0;
                self.rebuild();
            }
            id if id >= ITEM => {
                let i = (id - ITEM) as usize;
                self.sel.set(i);
                if b == Button::Right {
                    if self.items.get(i).is_some_and(Item::tone) && self.tab != Tab::Clip {
                        self.tone_menu = Some(i);
                    }
                } else {
                    self.pick(i, cx);
                }
            }
            _ => {}
        }
    }

    fn enter(&mut self, _hover: Option<i32>, _mods: Mods, cx: &mut Cx) {
        if self.tone_menu.is_some() {
            return self.tone_menu = None;
        }
        if self.count() > 0 {
            self.pick(self.sel.get(), cx);
        }
    }

    fn nav(&self, _from: Option<i32>, dir: Dir) -> Option<i32> {
        let n = self.count();
        if n == 0 || self.tone_menu.is_some() {
            return None;
        }
        let rows = if self.tab == Tab::Clip { 1 } else { COLS };
        let s = self.sel.get();
        let i = match dir {
            Dir::Left => s.saturating_sub(1),
            Dir::Right => (s + 1).min(n - 1),
            Dir::Up => s.saturating_sub(rows),
            Dir::Down => (s + rows).min(n - 1),
            Dir::First => 0,
            Dir::Last => n - 1,
        };
        self.sel.set(i);
        self.keyed.set(true);
        self.moved.set(true);
        Some(ITEM + i as i32)
    }


    fn wheel(&mut self, _x: f32, _y: f32, up: bool) {
        self.tone_menu = None;
        self.scroll = (self.scroll + if up { -3.0 } else { 3.0 } * PITCH).clamp(0.0, self.max_scroll());
    }

    fn text(&mut self, ch: char, _cx: &mut Cx) {
        self.tone_menu = None;
        match ch {
            '\u{8}' => _ = self.query.pop(),
            '\u{7f}' | '\u{1}' => self.query.clear(),
            ch if !ch.is_control() => self.query.push(ch),
            _ => return,
        }
        self.sel.set(0);
        self.scroll = 0.0;
        self.rebuild();
    }

    fn escape(&mut self) -> bool {
        if self.tone_menu.take().is_some() {
            return true;
        }
        if self.query.is_empty() {
            return false;
        }
        self.query.clear();
        self.sel.set(0);
        self.rebuild();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skin_tone_goes_after_the_first_code_point_and_only_on_one_person() {
        assert!(takes_tone("👍") && takes_tone("✌\u{FE0F}") && takes_tone("🧑\u{200D}💻"));
        assert!(!takes_tone("🧑\u{200D}🤝\u{200D}🧑") && !takes_tone("😀") && !takes_tone("❤\u{FE0F}"));
        assert_eq!(with_tone("✌\u{FE0F}", "🏽"), "✌🏽");
        assert_eq!(with_tone("🧑\u{200D}💻", "🏿"), "🧑🏿\u{200D}💻");
        assert_eq!(with_tone("👍", ""), "👍");
    }

    #[test]
    fn search_finds_russian_and_english_names_and_the_table_is_whole() {
        assert!(emojis().len() > 1800, "the whole table, less what the face cannot draw");
        let p = EmojiPanel::new((0, 0), 0, Kept { recent: vec!["🔥".into()], tones: vec![] }, vec![]).in_state(Tab::Emoji, 0, "сердце", 0, false);
        assert!(p.items.iter().any(|i| i.ch == "❤\u{FE0F}"), "a Russian name");
        let p = p.in_state(Tab::Emoji, 0, "cat", 0, false);
        assert!(p.items.iter().any(|i| i.ch == "🐱"), "an English name");
        let p = p.in_state(Tab::Symbols, 0, "рубль", 0, false);
        assert_eq!(p.items.iter().map(|i| i.ch).collect::<Vec<_>>(), ["₽"]);
        let p = p.in_state(Tab::Emoji, 0, "xyzzy", 0, false);
        assert_eq!(p.count(), 0);
    }

    #[test]
    fn recent_comes_first_then_the_smileys_and_the_arrows_walk_rows_of_eight() {
        let p = EmojiPanel::new((0, 0), 0, Kept { recent: vec!["🔥".into(), "🦀".into()], tones: vec![] }, vec![]);
        assert_eq!((p.secs.len(), p.items[0].ch, p.items[1].ch), (2, "🔥", "🦀"));
        assert_eq!(p.secs[1].len, 32);
        assert_eq!(p.nav(None, Dir::Down), Some(ITEM + 8));
        assert_eq!(p.nav(None, Dir::Left), Some(ITEM + 7));
        // every category has emojis
        for cat in 1..10 {
            assert!(!EmojiPanel::new((0, 0), 0, Kept::default(), vec![]).in_state(Tab::Emoji, cat, "", 0, false).items.is_empty(), "category {cat}");
        }
    }

    #[test]
    fn esc_closes_the_tone_menu_then_clears_the_field_then_the_window() {
        let mut p = EmojiPanel::new((0, 0), 0, Kept::default(), vec![]).in_state(Tab::Emoji, 2, "", 0, true);
        p.query = "x".into();
        assert!(p.tone_menu.is_some());
        assert!(p.escape() && p.tone_menu.is_none());
        assert!(p.escape() && p.query.is_empty());
        assert!(!p.escape());
    }
}
