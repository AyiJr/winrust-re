//! The card over a segment of the bar's load capsule (`.mtip`): 264 wide, the name and a "Normal / High load" pill, the value
//! in large type, the last minute as twenty-four bars, the three heaviest programs and a hint that a click opens the task
//! manager. It comes after the pointer has rested on the segment for .35 s, does not take the focus, and reads its numbers anew
//! for every frame (the bar's tick asks for one each second).

use winrust_common::style::{Side, pal};

use super::anim::SPRING;
use super::bar::MON_HOT;
use super::gfx::{Align, Canvas, Font, Gfx, Rect, Rgba};
use super::panel::{Along, Button, Content, Cx, Entry, Frame, Id, Look, Origin, Place, Pose, Shadow};

const W: f32 = 264.0;
const H: f32 = 268.0;
const PAD: f32 = 14.0;
/// The network's card has no three rows (24 each) and loses their room.
const NO_ROWS: f32 = 72.0;
const T1: Rgba = Rgba::css(236, 238, 244, 1.0);
const T2: Rgba = Rgba::css(163, 169, 184, 1.0);
const T3: Rgba = Rgba::css(138, 144, 162, 1.0);
const T4: Rgba = Rgba::css(111, 116, 134, 1.0);
/// The amber of high load (`.mon.hot{--mc}`).
const HOT: Rgba = Rgba::pair(0xf5b544, 0x9a5a06);

/// One of the three heaviest programs: its name, how long its bar is (0..1) and what it takes, as text.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub share: f32,
    pub value: String,
}

/// What the card shows now.
#[derive(Clone, Debug)]
pub struct Data {
    /// The processor's card, not the memory's.
    pub cpu: bool,
    /// The network's card: its pill says the connection ("Wi-Fi", "Ethernet", "Offline"); it has no rows of programs.
    pub net: Option<String>,
    pub pct: i32,
    /// The value in large type, its unit beside it and the smaller figure at the right edge (`23`, `%`, `2.85 GHz`; `7.7`,
    /// `of 16 GB`, `48%`).
    pub big: String,
    pub unit: String,
    pub sub: String,
    /// The last minute, oldest first, each bar 0..1 of the chart's height.
    pub hist: [f32; 24],
    pub rows: Vec<Row>,
}

pub struct LoadCard {
    data: Data,
    read: fn(bool) -> Data,
    side: Side,
    /// How far from the bar the card stands.
    gap: f32,
    open: fn(),
}

impl LoadCard {
    #[must_use]
    pub fn new(cpu: bool, read: fn(bool) -> Data, side: Side, gap: f32, open: fn()) -> Self {
        Self { data: read(cpu), read, side, gap, open }
    }
}

impl Content for LoadCard {
    fn id(&self) -> Id {
        Id::Preview
    }

    fn look(&self) -> Look {
        // `rgba(16,17,24,.9)`, `blur(30px) saturate(1.5)`, `0 0 0 1px rgba(0,0,0,.45)`, `0 18px 44px rgba(0,0,0,.45)`
        Look { blur: 30.0, saturate: 1.5, ring_out: Rgba::css(0, 0, 0, 0.45), ..Look::glass(16.0, 0.9, Shadow { dy: 18.0, blur: 44.0, color: Rgba::css(0, 0, 0, 0.45) }) }
    }

    fn entry(&self) -> Entry {
        // 6 px from the bar's side, `.2s cubic-bezier(.22,1,.36,1)`
        let (dx, dy) = match self.side {
            Side::Bottom => (0.0, 6.0),
            Side::Left => (-6.0, 0.0),
            Side::Right => (6.0, 0.0),
        };
        Entry { from: Pose { opacity: 0.0, dx, dy, k: 1.0, clip: None }, dur: 200, ease: SPRING, origin: Origin::Frac(0.5, 1.0) }
    }

    fn place(&self) -> Place {
        // over the middle of its segment; beside a side bar its bottom is 6 px under the segment's (`bottom: -6px`)
        Place { along: if self.side == Side::Bottom { Along::Center } else { Along::End(6.0) }, gap: self.gap }
    }

    fn size(&mut self, _g: &mut Gfx) -> (f32, f32) {
        (W, if self.data.net.is_some() { H - NO_ROWS } else { H })
    }

    fn activates(&self) -> bool {
        false
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        self.data = (self.read)(self.data.cpu);
        let d = &self.data;
        let hot = d.pct >= MON_HOT;
        let ink = if hot { HOT } else { Rgba::colorref(pal().accent).accent_text() };
        let inner = W - 2.0 * PAD;

        // the name, and how it is doing
        let title = if d.net.is_some() {
            t!("Сеть", "Network", ja: "ネットワーク", pt: "Rede", zh: "网络")
        } else if d.cpu {
            t!("Процессор", "Processor", ja: "プロセッサ", pt: "Processador", zh: "处理器")
        } else {
            t!("Память", "Memory", ja: "メモリ", pt: "Memória", zh: "内存")
        };
        c.text(&title.to_uppercase(), Rect::new(PAD, PAD, inner, 20.0), Font::new(11.0, 600).tracking(0.07), T3, Align::Start);
        let status = if let Some(s) = &d.net {
            s.as_str()
        } else if hot {
            t!("Высокая нагрузка", "High load", ja: "高負荷", pt: "Carga alta", zh: "负载高")
        } else {
            t!("Норма", "Normal", ja: "正常", pt: "Normal", zh: "正常")
        };
        let pill_font = Font::new(11.0, 600);
        let pw = c.measure(status, pill_font).ceil() + 16.0;
        let pill = Rect::new(W - PAD - pw, PAD, pw, 20.0);
        c.fill(pill, 10.0, if hot { ink.fade(0.18) } else { Rgba::white(0.08) });
        c.text(status, pill, pill_font, if hot { ink } else { T2 }, Align::Center);

        // the value: 24 px, its unit and the smaller figure on its baseline
        let big = Font::new(24.0, 600).tracking(-0.02).tabular();
        let bw = c.measure(&d.big, big);
        c.text(&d.big, Rect::new(PAD, 42.0, inner, 24.0), big, T1, Align::Start);
        c.text(&d.unit, Rect::new(PAD + bw + 5.0, 50.0, inner, 16.0), Font::new(13.0, 400), T2, Align::Start);
        c.text(&d.sub, Rect::new(PAD, 50.3, inner, 16.0), Font::new(12.0, 400).tabular(), T3, Align::End);

        // the minute: 24 bars 2 px apart in 38 px, each fading in towards now (`.5s` to a new height)
        let (x0, y0, ch) = (PAD + 1.0, 78.0, 38.0);
        let bar_w = (inner - 2.0 - 23.0 * 2.0) / 24.0;
        for (i, v) in d.hist.iter().enumerate() {
            let h = (f.tween(100 + i as i32, 1, *v, 500, SPRING) * ch).max(2.0);
            let o = 0.3 + 0.7 * (i as f32 / 23.0).powf(1.4);
            c.fill(Rect::new(x0 + i as f32 * (bar_w + 2.0), y0 + ch - h, bar_w, h), 1.5, ink.fade(o));
        }
        let axis = Font::new(10.5, 400);
        c.text(t!("минуту назад", "1 min ago", ja: "1 分前", pt: "há 1 min", zh: "1 分钟前"), Rect::new(PAD, 121.0, inner, 13.0), axis, T4, Align::Start);
        c.text(t!("сейчас", "now", ja: "現在", pt: "agora", zh: "现在"), Rect::new(PAD, 121.0, inner, 13.0), axis, T4, Align::End);
        c.fill(Rect::new(PAD, 144.0, inner, 1.0), 0.0, Rgba::white(0.08));

        // the three heaviest: the name, a 44 px bar, the figure in a 52 px column
        let row_font = Font::new(12.0, 400);
        for (i, r) in d.rows.iter().take(3).enumerate() {
            let y = 153.0 + 24.0 * i as f32;
            c.text_fit(&r.name, Rect::new(PAD, y, inner - 126.0, 24.0), row_font, T2, Align::Start);
            let track = Rect::new(W - PAD - 52.0 - 10.0 - 44.0, y + 10.5, 44.0, 3.0);
            c.fill(track, 2.0, Rgba::white(0.1));
            c.clipped(Rect::new(track.x, track.y, 44.0 * r.share.clamp(0.0, 1.0), 3.0), |c| c.fill(track, 2.0, ink.fade(0.8)));
            c.text(&r.value, Rect::new(W - PAD - 52.0, y, 52.0, 24.0), row_font.tabular(), T1, Align::End);
        }

        let dy = if d.net.is_some() { NO_ROWS } else { 0.0 };
        if d.net.is_none() {
            c.fill(Rect::new(PAD, 233.0, inner, 1.0), 0.0, Rgba::white(0.08));
        }
        let foot = if d.net.is_some() {
            t!("Нажмите — параметры сети", "Click for network settings", ja: "クリックでネットワーク設定", pt: "Clique para configurações de rede", zh: "单击打开网络设置")
        } else {
            t!("Нажмите — Диспетчер задач", "Click to open Task Manager", ja: "クリックでタスク マネージャー", pt: "Clique para abrir o Gerenciador", zh: "单击打开任务管理器")
        };
        c.text(foot, Rect::new(PAD, 243.0 - dy, inner, 14.0), Font::new(11.5, 400), T3, Align::Start);
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        (x >= 0.0 && y >= 0.0 && x < W && y < H).then_some(0)
    }

    fn click(&mut self, _id: i32, b: Button, cx: &mut Cx) {
        // the card is part of its segment: a click on it is a click on the segment
        if b == Button::Left {
            let open = self.open;
            cx.close_then(open);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(cpu: bool) -> Data {
        Data { cpu, net: None, pct: if cpu { 92 } else { 48 }, big: "92".into(), unit: "%".into(), sub: String::new(), hist: [0.5; 24], rows: Vec::new() }
    }

    #[test]
    fn the_card_stands_by_its_segment_never_takes_the_focus_and_a_click_on_it_is_the_segments() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: COM for WIC on the test thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok() };
        let mut g = Gfx::new(1.0).expect("direct2d");
        let mut card = LoadCard::new(true, data, Side::Bottom, 3.0, || {});
        assert_eq!(card.size(&mut g), (264.0, H));
        assert!(!card.activates() && card.id() == Id::Preview, "a hover card, like the previews over an app button");
        assert_eq!((card.place().along, card.place().gap), (Along::Center, 3.0));
        assert_eq!(LoadCard::new(false, data, Side::Left, 8.0, || {}).place().along, Along::End(6.0));
        assert_eq!((card.hit(10.0, 10.0), card.hit(-1.0, 10.0), card.hit(10.0, H)), (Some(0), None, None));
        let mut cx = Cx::default();
        card.click(0, Button::Right, &mut cx);
        assert!(!cx.close, "only the left button opens the task manager");
        card.click(0, Button::Left, &mut cx);
        assert!(cx.close && cx.then.is_some());
    }
}
