//! What the window looks like: the mockup's numbers, from the top down. Everything named here answers in `mod`.
use winrust_ui::anim::EASE;
use winrust_ui::frame::{Cx, Frame, Hot, Id};
use winrust_ui::gfx::{Align, Canvas, Font, Rect, Rgba};
use winrust_ui::widgets::caption::window_buttons;
use winrust_ui::widgets::field::{self, FieldStyle};
use winrust_ui::widgets::look::{self, BODY, RED, T1, T2, T3, accent};

use super::{ALL, CASE, CHEVRON, EDIT, ENC, EOL, FILE, FIND, FIND_BTN, FIND_X, GO, LINE, NEW_TAB, NEXT, ONE, POS, PREV, TAB, TEXT, VIEW, View, WITH, WORD, ZOOM};
use crate::editor::Paint;

pub const TITLE: f32 = 44.0;
const MENU: f32 = 36.0;
const STATUS: f32 = 28.0;

const WIN: Rgba = Rgba::pair(0x1b1c22, 0xfbfbfc);
const BAR: Rgba = Rgba::pair(0x141519, 0xeef0f3);
const WELL: Rgba = Rgba::pair(0x16171c, 0xf1f2f5);
const AMBER: Rgba = Rgba::hex(0xe9a23b);

const X: &str = "M6 6l12 12M18 6L6 18";
const MAGNIFIER: &str = "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4";

/// The width of the line numbers' column, the space after them included; 0 without them.
pub fn gutter(on: bool, zoom: u32, lines: usize) -> f32 {
    let z = zoom as f32 / 100.0;
    let digits = lines.to_string().len() as f32;
    if on { (52.0 * z).max(digits * 8.0 * z + 24.0) } else { 0.0 }
}

fn ring(c: &mut Canvas<'_>, r: Rect, radius: f32, hot: Hot) {
    if hot.focus {
        c.ring(r.inset(-2.0), radius + 2.0, 2.0, look::focus_ring().fade(0.9));
    }
}

/// A button that is a drawing; `on` keeps its ground lit.
#[allow(clippy::too_many_arguments)]
fn icon_button(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect, d: &'static str, (size, stroke): (f32, f32), on: bool, enabled: bool, tip: &'static str) {
    let hot = f.focusable(id, r);
    f.tip(tip);
    if enabled {
        f.hand();
        c.fill(r, 8.0, Rgba::white((0.08 * hot.hover).max(if on { 0.1 } else { 0.0 })));
    }
    let ink = T2.mix(T1, if on { 1.0 } else { hot.hover });
    c.icon(d, (r.cx(), r.cy()), size, stroke, if enabled { ink } else { T2.fade(0.4) }, 0.0);
    ring(c, r, 8.0, hot);
}

/// `.btn`: 32 high, 14 of space beside the words. Its right edge.
fn button(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, x: f32, y: f32, label: &str, enabled: bool) -> f32 {
    let font = Font::new(13.0, 500);
    let r = Rect::new(x, y, c.measure(label, font).ceil() + 28.0, 32.0);
    let hot = f.focusable(id, r);
    if enabled {
        f.hand();
    }
    c.fill(r, 8.0, Rgba::white(0.08 + if enabled { 0.05 * hot.hover } else { 0.0 }));
    c.text(label, r, font, if enabled { T1 } else { T1.fade(0.4) }, Align::Center);
    ring(c, r, 8.0, hot);
    x + r.w
}

/// "Aa", "ab": pressed in or not. Its right edge.
#[allow(clippy::too_many_arguments)]
fn toggle(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, x: f32, y: f32, label: &str, on: bool, tip: &'static str) -> f32 {
    let font = Font::new(12.0, 500);
    let w = c.measure(label, font).ceil();
    let r = Rect::new(x, y, (w + 16.0).max(32.0), 32.0);
    let hot = f.focusable(id, r);
    f.hand();
    f.tip(tip);
    let ink = if on { accent().accent_text() } else { T2.mix(T1, hot.hover) };
    c.fill(r, 8.0, if on { accent().alpha(0.16 + 0.06 * hot.hover) } else { Rgba::white(0.08 * hot.hover) });
    c.text(label, r, font, ink, Align::Center);
    if id == WORD {
        c.fill(Rect::new((r.cx() - w / 2.0).round(), r.cy() + 8.0, w, 1.0), 0.0, ink);
    }
    ring(c, r, 8.0, hot);
    x + r.w
}

impl View {
    pub(super) fn paint(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let (w, h) = f.size;
        self.size = (w, h);
        c.fill(Rect::new(0.0, 0.0, w, h), 0.0, WIN);
        self.title_row(c, f, w);
        self.menu_row(c, f, w);
        let mut y = TITLE + MENU;
        if self.find.open {
            y += self.find_panel(c, f, Rect::new(0.0, y, w, 0.0));
        }
        let body = Rect::new(0.0, y, w, (h - STATUS - y).max(1.0));
        self.find.text = body;
        self.body(c, f, body);
        self.status(c, f, Rect::new(0.0, h - STATUS, w, STATUS));
    }

    fn title_row(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, w: f32) {
        let row = Rect::new(0.0, 0.0, w, TITLE);
        c.fill(row, 0.0, BAR);
        c.fill(Rect::new(12.0, 12.0, 20.0, 20.0), 6.0, AMBER);
        c.icon("M7 8h10M7 12h10M7 16h6", (22.0, 22.0), 12.0, 2.4, Rgba::hex(0x3a2500), 0.0);
        let right = window_buttons(c, f, row);

        // the tabs share what is there, and then they scroll
        let n = self.docs.len();
        let x0 = 40.0;
        let room = (right - 12.0 - 32.0 - x0).max(96.0);
        let tw = ((room + 2.0) / n as f32 - 2.0).clamp(96.0, 200.0);
        let all = n as f32 * (tw + 2.0) - 2.0;
        if std::mem::take(&mut self.tabs_show) {
            let x = self.cur as f32 * (tw + 2.0);
            self.tabs_x = self.tabs_x.clamp(x + tw - room, x);
        }
        self.tabs_x = self.tabs_x.clamp(0.0, (all - room).max(0.0));
        let dx = x0 - self.tabs_x;
        f.clipped(c, Rect::new(x0, 0.0, room, TITLE), |c, f| {
            for i in 0..n {
                let d = &self.docs[i];
                let r = Rect::new((dx + i as f32 * (tw + 2.0)).round(), TITLE - 34.0, tw.floor(), 34.0);
                let id = TAB + 2 * i as Id;
                let on = i == self.cur;
                let hot = f.focusable(id, r);
                f.hand();
                f.tip(d.path.as_ref().map_or_else(|| d.name(), |p| p.to_string_lossy().into_owned()));
                let over = f.hover == Some(id) || f.hover == Some(id + 1);
                let lit = f.tween(id, 2, f32::from(over), 160, EASE);
                let bg = if on { WIN } else { Rgba::white(0.05 * lit) };
                // round above, square below
                c.clipped(r, |c| c.fill(Rect::new(r.x, r.y, r.w, r.h + 8.0), 8.0, bg));
                let mut x = r.x + 12.0;
                if d.dirty() {
                    c.circle(x + 3.0, r.cy(), 3.0, T1);
                    x += 14.0;
                }
                let close = Rect::new(r.x + r.w - 26.0, r.cy() - 10.0, 20.0, 20.0);
                c.text_fit(&d.name(), Rect::new(x, r.y, close.x - 8.0 - x, r.h), BODY, if on { T1 } else { T2.mix(T1, lit) }, Align::Start);
                if on || over || hot.focus {
                    let hx = f.item(id + 1, close);
                    f.hand();
                    f.tip(t!("Закрыть вкладку (Ctrl+W)", "Close tab (Ctrl+W)", ja: "タブを閉じる (Ctrl+W)", pt: "Fechar guia (Ctrl+W)", zh: "关闭标签页 (Ctrl+W)"));
                    c.fill(close, 5.0, Rgba::white(0.12 * hx.hover));
                    c.icon(X, (close.cx(), close.cy()), 11.0, 2.4, T3.mix(T1, hx.hover), 0.0);
                }
                if hot.focus {
                    c.ring(r.inset(2.0), 6.0, 2.0, look::focus_ring().fade(0.9));
                }
            }
        });
        let plus = Rect::new(x0 + all.min(room) + 4.0, TITLE - 31.0, 28.0, 28.0);
        icon_button(c, f, NEW_TAB, plus, "M12 5v14M5 12h14", (14.0, 2.2), false, true, t!("Новая вкладка (Ctrl+N)", "New tab (Ctrl+N)", ja: "新しいタブ (Ctrl+N)", pt: "Nova guia (Ctrl+N)", zh: "新建标签页 (Ctrl+N)"));
    }

    fn menu_row(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, w: f32) {
        let mut x = 8.0;
        let names = [
            (FILE, t!("Файл", "File", ja: "ファイル", pt: "Arquivo", zh: "文件")),
            (EDIT, t!("Правка", "Edit", ja: "編集", pt: "Editar", zh: "编辑")),
            (VIEW, t!("Вид", "View", ja: "表示", pt: "Exibir", zh: "查看")),
        ];
        for (i, (id, name)) in names.into_iter().enumerate() {
            let r = Rect::new(x, TITLE + 4.0, c.measure(name, BODY).ceil() + 20.0, 28.0);
            let hot = f.focusable(id, r);
            f.hand();
            let lit = if f.menu_open() && self.menu == Some(id) { 1.0 } else { hot.hover };
            c.fill(r, 6.0, Rgba::white(0.08 * lit));
            c.text(name, r, BODY, T2.mix(T1, lit), Align::Center);
            ring(c, r, 6.0, hot);
            self.anchors[i] = r;
            x += r.w + 2.0;
        }
        let r = Rect::new(w - 36.0, TITLE + 4.0, 28.0, 28.0);
        icon_button(c, f, FIND_BTN, r, MAGNIFIER, (15.0, 2.0), self.find.open && !self.find.goto, true, t!("Найти (Ctrl+F)", "Find (Ctrl+F)", ja: "検索 (Ctrl+F)", pt: "Localizar (Ctrl+F)", zh: "查找 (Ctrl+F)"));
        c.fill(Rect::new(0.0, TITLE + MENU - 1.0, w, 1.0), 0.0, Rgba::white(0.07));
    }

    /// Where the menu of `id` opens from.
    pub(super) fn menu_anchor(&mut self, id: Id, cx: &Cx) -> Rect {
        self.menu = Some(id);
        // the toolkit's menus keep 4 from what they open from and are 232 wide
        let (w, h) = self.size;
        match id {
            FILE | EDIT | VIEW => {
                let r = self.anchors[(id - FILE) as usize];
                Rect::new(r.x, r.y, r.w, 26.0)
            }
            ENC => Rect::new(w - 120.0 - 232.0, h - STATUS, 232.0, STATUS),
            EOL => Rect::new(w - 52.0 - 232.0, h - STATUS, 232.0, STATUS),
            _ => match cx.pointer.filter(|p| self.find.text.contains(p.0, p.1) && cx.focus == Some(TEXT)) {
                Some((x, y)) => Rect::new(x, y, 0.0, 0.0),
                None => Rect::new(self.find.text.x + 60.0, self.find.text.y + 8.0, 0.0, 0.0),
            },
        }
    }

    /// The strip over the text; its height.
    fn find_panel(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, at: Rect) -> f32 {
        let two = self.find.replace && !self.find.goto;
        let h = if two { 84.0 } else { 48.0 };
        let r = Rect::new(at.x, at.y, at.w, h);
        c.fill(r, 0.0, WELL);
        c.fill(Rect::new(r.x, r.y + h, r.w, 1.0), 0.0, Rgba::white(0.07));
        let y = r.y + 8.0;
        let close = Rect::new(r.w - 40.0, y, 32.0, 32.0);
        let shut = t!("Закрыть", "Close", ja: "閉じる", pt: "Fechar", zh: "关闭");

        if self.find.goto {
            let label = t!("Перейти к строке", "Go to line", ja: "行へ移動", pt: "Ir para a linha", zh: "转到行");
            let lw = c.measure(label, BODY).ceil();
            c.text(label, Rect::new(12.0, y, lw + 2.0, 32.0), BODY, T2, Align::Start);
            let bad = self.line_error();
            let mut x = 12.0 + lw + 8.0;
            let n = self.docs[self.cur].buf.lines();
            self.field_box(c, f, LINE, Rect::new(x, y, 140.0, 32.0), &format!("1–{n}"), bad.is_some(), 0.0);
            x += 148.0;
            x = button(c, f, GO, x, y, t!("Перейти", "Go", ja: "移動", pt: "Ir", zh: "转到"), self.find.line_no(n).is_some()) + 8.0;
            if let Some(e) = bad {
                c.text_fit(&e, Rect::new(x, y, close.x - 8.0 - x, 32.0), Font::new(12.0, 400), RED, Align::Start);
            }
            icon_button(c, f, FIND_X, close, X, (13.0, 2.2), false, true, shut);
            return h + 1.0;
        }

        // row 1: chevron, field, arrows, toggles
        let chev = Rect::new(8.0, y, 24.0, 32.0);
        let hot = f.focusable(CHEVRON, chev);
        f.hand();
        f.tip(t!("Заменить (Ctrl+H)", "Replace (Ctrl+H)", ja: "置換 (Ctrl+H)", pt: "Substituir (Ctrl+H)", zh: "替换 (Ctrl+H)"));
        let turn = f.tween(CHEVRON, 2, f32::from(two) * 90.0, 160, EASE);
        c.fill(chev, 8.0, Rgba::white(0.08 * hot.hover));
        c.icon("M9 6l6 6-6 6", (chev.cx(), chev.cy()), 13.0, 2.2, T2.mix(T1, hot.hover), turn);
        ring(c, chev, 8.0, hot);

        let (case, word) = (t!("Учитывать регистр", "Match case", ja: "大文字と小文字を区別", pt: "Diferenciar maiúsculas", zh: "区分大小写"), t!("Слово целиком", "Whole word", ja: "単語単位", pt: "Palavra inteira", zh: "全字匹配"));
        // everything right of the field: 2 arrows, a line, 2 toggles and the close button, 8 apart
        let rest = 8.0 + 72.0 + 8.0 + 9.0 + 8.0 + 72.0 + 8.0 + 40.0;
        let fw = (r.w - 40.0 - rest).clamp(96.0, 340.0);
        let count = self.count();
        let bad = count.as_ref().is_some_and(|c| c.1);
        let cf = Font::new(12.0, 400).tabular();
        let cw = count.as_ref().map_or(0.0, |t| c.measure(&t.0, cf).ceil() + 8.0);
        let fr = Rect::new(40.0, y, fw, 32.0);
        self.field_box(c, f, FIND, fr, t!("Найти", "Find", ja: "検索", pt: "Localizar", zh: "查找"), bad, cw);
        if let Some((s, bad)) = count {
            c.text(&s, Rect::new(fr.x, fr.y, fr.w - 8.0, fr.h), cf, if bad { RED } else { T3 }, Align::End);
        }
        let some = !self.find.hits.is_empty();
        let mut x = fr.x + fr.w + 8.0;
        icon_button(c, f, PREV, Rect::new(x, y, 32.0, 32.0), "M12 19V5M6 11l6-6 6 6", (15.0, 2.0), false, some, t!("Предыдущее (Shift+F3)", "Previous (Shift+F3)", ja: "前へ (Shift+F3)", pt: "Anterior (Shift+F3)", zh: "上一个 (Shift+F3)"));
        x += 40.0;
        icon_button(c, f, NEXT, Rect::new(x, y, 32.0, 32.0), "M12 5v14M6 13l6 6 6-6", (15.0, 2.0), false, some, t!("Следующее (F3)", "Next (F3)", ja: "次へ (F3)", pt: "Próxima (F3)", zh: "下一个 (F3)"));
        x += 40.0;
        c.fill(Rect::new(x + 4.0, y + 8.0, 1.0, 16.0), 0.0, Rgba::white(0.1));
        x += 17.0;
        x = toggle(c, f, CASE, x, y, "Aa", self.find.case, case) + 8.0;
        toggle(c, f, WORD, x, y, "ab", self.find.word, word);
        icon_button(c, f, FIND_X, close, X, (13.0, 2.2), false, true, shut);

        if two {
            let y = y + 36.0;
            self.field_box(c, f, WITH, Rect::new(40.0, y, fw, 32.0), t!("Заменить на", "Replace with", ja: "置換後の文字列", pt: "Substituir por", zh: "替换为"), false, 0.0);
            let x = button(c, f, ONE, 40.0 + fw + 8.0, y, t!("Заменить", "Replace", ja: "置換", pt: "Substituir", zh: "替换"), some) + 8.0;
            button(c, f, ALL, x, y, t!("Заменить все", "Replace all", ja: "すべて置換", pt: "Substituir tudo", zh: "全部替换"), some);
        }
        h + 1.0
    }

    /// A field of the strip; `end` is kept free at its right.
    #[allow(clippy::too_many_arguments)]
    fn field_box(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect, hint: &str, bad: bool, end: f32) {
        let on = f.tween(id, 4, f32::from(f.focused(id)), 160, EASE);
        c.fill(r, 8.0, Rgba::white(0.06));
        c.ring(r, 8.0, 1.0, Rgba::white(0.08));
        if bad {
            c.ring(r, 8.0, 1.5, RED);
        } else {
            c.ring(r, 8.0, 1.5, accent().fade(on));
        }
        let st = FieldStyle { bare: true, radius: 8.0, pad: 8.0, ..FieldStyle::INPUT };
        let t = match id {
            FIND => &mut self.find.what,
            WITH => &mut self.find.with,
            _ => &mut self.find.line,
        };
        field::field_with(c, f, id, Rect::new(r.x, r.y, r.w - end, r.h), t, hint, &st);
    }

    fn body(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect) {
        let g = gutter(self.set.numbers, self.set.zoom, self.docs[self.cur].buf.lines());
        let gone = f.tween(TEXT, 9, self.glide.0, 120, EASE);
        let dy = gone - self.glide.1;
        self.glide.1 = gone;
        let focused = !self.quiet && f.active() && matches!(f.mo.hits.focus, None | Some(TEXT));
        let marks = self.find.open && !self.find.goto;
        let hit = self.hit();
        let d = &mut self.docs[self.cur];
        if dy != 0.0 {
            d.ed.scroll(&d.buf, dy);
        }
        let p = Paint { id: TEXT, gutter: (g > 0.0).then_some(g), pad: 16.0, hits: if marks { &self.find.hits } else { &[] }, hit_len: self.find.len, hit, focused };
        d.ed.paint(c, f, &d.buf, r, &p);
        if d.path.is_none() && d.buf.is_empty() && !self.find.open {
            hint(c, r);
        }
    }

    fn status(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect) {
        c.fill(r, 0.0, BAR);
        let font = Font::new(12.0, 400).tabular();
        let part = |c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, x: f32, w: f32, s: &str, tip: String| {
            let b = Rect::new(x, r.cy() - 10.0, w, 20.0);
            let hot = f.focusable(id, b);
            f.hand();
            f.tip(tip);
            c.fill(b, 5.0, Rgba::white(0.08 * hot.hover));
            c.text(s, b, font, T2.mix(T1, hot.hover), Align::Center);
            ring(c, b, 5.0, hot);
        };
        let d = &self.docs[self.cur];
        let line = d.buf.line_of(d.ed.caret);
        let (n, k) = (line + 1, d.ed.caret - d.buf.line_start(line) + 1);
        let pos = tf!("Стр {n}, стлб {k}", "Ln {n}, Col {k}", ja: "{n} 行、{k} 列", pt: "Ln {n}, Col {k}", zh: "第 {n} 行，第 {k} 列");
        let w = |c: &mut Canvas<'_>, s: &str| c.measure(s, font).ceil() + 12.0;
        let pw = w(c, &pos);
        part(c, f, POS, r.x + 6.0, pw, &pos, t!("Перейти к строке (Ctrl+G)", "Go to line (Ctrl+G)", ja: "行へ移動 (Ctrl+G)", pt: "Ir para a linha (Ctrl+G)", zh: "转到行 (Ctrl+G)").to_owned());

        let zoom = format!("{}%", self.set.zoom);
        let mut x = r.w - 8.0;
        let mixed = if d.mixed() { t!(" (в файле есть и другие)", " (the file has others too)", ja: "（他の種類も混在）", pt: " (o arquivo também tem outras)", zh: "（文件中还有其他类型）") } else { "" };
        let eol = t!("Переводы строк", "Line endings", ja: "改行コード", pt: "Quebras de linha", zh: "换行符");
        for (id, s, tip) in [
            (ZOOM, zoom.as_str(), t!("Сбросить масштаб (Ctrl+0)", "Reset zoom (Ctrl+0)", ja: "ズームをリセット (Ctrl+0)", pt: "Redefinir zoom (Ctrl+0)", zh: "重置缩放 (Ctrl+0)").to_owned()),
            (EOL, d.eol.name(), format!("{eol}{mixed}")),
            (ENC, d.format.enc.name(), t!("Кодировка", "Encoding", ja: "エンコード", pt: "Codificação", zh: "编码").to_owned()),
        ] {
            let pw = w(c, s);
            x -= pw;
            part(c, f, id, x, pw, s, tip);
            x -= 4.0;
        }
        let from = r.x + 6.0 + pw + 4.0 + 6.0;
        c.text_fit(&self.chars(), Rect::new(from, r.y, (x - from).max(0.0), r.h), font, T3, Align::Start);
    }
}

/// What an empty tab says.
fn hint(c: &mut Canvas<'_>, r: Rect) {
    let y = (r.y + r.h * 0.38).round();
    c.text(t!("Начните печатать или перетащите сюда файл", "Start typing, or drop a file here", ja: "入力を始めるか、ここにファイルをドロップしてください", pt: "Comece a digitar ou solte um arquivo aqui", zh: "开始输入，或将文件拖到此处"), Rect::new(r.x, y, r.w, 20.0), BODY, T3, Align::Center);
    let what = t!("открыть файл", "open a file", ja: "ファイルを開く", pt: "abrir um arquivo", zh: "打开文件");
    let key = Font::new(11.0, 500);
    let small = Font::new(12.0, 400);
    let keys = ["Ctrl", "O"].map(|k| (k, (c.measure(k, key).ceil() + 12.0).max(20.0)));
    let w = keys.iter().map(|k| k.1 + 4.0).sum::<f32>() + 4.0 + c.measure(what, small).ceil();
    let mut x = (r.cx() - w / 2.0).round();
    let y = y + 32.0;
    for (k, kw) in keys {
        let b = Rect::new(x, y, kw, 20.0);
        c.fill(b, 5.0, Rgba::white(0.08));
        c.ring(b, 5.0, 1.0, Rgba::white(0.08));
        c.text(k, b, key, T2, Align::Center);
        x += kw + 4.0;
    }
    c.text(what, Rect::new(x + 4.0, y, r.w, 20.0), small, T3, Align::Start);
}
