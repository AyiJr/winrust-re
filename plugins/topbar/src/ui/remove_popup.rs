//! The question before a Store app is removed (the Start launcher's "Uninstall"), in the style of the power dialog: the screen goes
//! dark and blurred, a card in its middle names the app and asks, Esc, Cancel and a click beside the card refuse. "Uninstall" runs
//! the removal on a thread of its own and the card shows that it is going on; when it is over the card closes, or says what went
//! wrong.

use std::{cell::Cell, sync::mpsc::Receiver};

use super::anim::{EASE, SPRING};
use super::gfx::{Canvas, Font, Gfx, Rect, Rgba};
use super::panel::{Along, Button, Content, Cx, Dir, Entry, Frame, Id, Look, Origin, Place, Pose, Shadow};
use super::power_popup::{CARD_BG, DIM, INK, ON_ACCENT, button};
use winrust_common::style::pal;

const CARD_W: f32 = 400.0;
const CARD_H: f32 = 280.0;
const PAD_X: f32 = 24.0;
/// `--dangerT`'s fill for a button: the same red the menus' danger rows have under their plate.
const RED: Rgba = Rgba::css(229, 72, 77, 1.0);
const TRASH: &str = "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6";
const WARN: &str = "M12 3l10 18H2zM12 10v5M12 18h.01";

const CANCEL: i32 = 0;
const ACTION: i32 = 1;
const BACKDROP: i32 = 2;
const VK_RETURN: u32 = 0x0D;

/// What the card is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Ask,
    /// The package manager is at work.
    Working,
    /// It said no: its own words.
    Failed(String),
}

pub struct RemovePanel {
    name: String,
    /// Starts the removal and gives the channel its end is reported on.
    start: Box<dyn Fn() -> Receiver<Result<(), String>>>,
    done: Option<Receiver<Result<(), String>>>,
    phase: Phase,
    /// The button the keys are on: Cancel to start with, as in the other dialogs that ask about something that cannot be undone.
    /// Enter does what it says; the arrows move it.
    focus: Cell<i32>,
    screen: (f32, f32),
}

impl RemovePanel {
    #[must_use]
    pub fn new(name: &str, start: impl Fn() -> Receiver<Result<(), String>> + 'static) -> Self {
        Self { name: name.to_string(), start: Box::new(start), done: None, phase: Phase::Ask, focus: Cell::new(CANCEL), screen: (1440.0, 900.0) }
    }

    /// The card as it is while the removal runs, or after it failed with `why` (the previews).
    #[must_use]
    pub fn in_phase(mut self, phase: &str, why: &str) -> Self {
        self.phase = match phase {
            "working" => Phase::Working,
            "failed" => Phase::Failed(why.to_string()),
            _ => Phase::Ask,
        };
        self
    }

    fn confirm(&mut self) {
        if self.phase == Phase::Ask {
            self.phase = Phase::Working;
            self.done = Some((self.start)());
        }
    }

    fn card(&self) -> Rect {
        let (w, h) = self.screen;
        Rect::new(((w - CARD_W) / 2.0).round(), ((h - CARD_H) / 2.0).round(), CARD_W, CARD_H)
    }

    /// The two buttons ("OK" alone fills the row), `flex: 1` each, 10 apart, 46 high, 20 above the card's foot.
    fn buttons(&self) -> (Rect, Rect) {
        let k = self.card();
        let w = (CARD_W - 2.0 * PAD_X - 10.0) / 2.0;
        let y = k.y + CARD_H - 20.0 - 46.0;
        (Rect::new(k.x + PAD_X, y, w, 46.0), Rect::new(k.x + PAD_X + w + 10.0, y, w, 46.0))
    }

    fn title(&self) -> String {
        let name: String = if self.name.chars().count() > 30 { self.name.chars().take(29).chain(['…']).collect() } else { self.name.clone() };
        match self.phase {
            Phase::Ask => tf!("Удалить «{}»?", "Uninstall “{}”?", ja: "「{}」をアンインストールしますか？", pt: "Desinstalar “{}”?", zh: "要卸载“{}”吗？", name),
            Phase::Working => tf!("Удаление «{}»…", "Uninstalling “{}”…", ja: "「{}」をアンインストールしています…", pt: "Desinstalando “{}”…", zh: "正在卸载“{}”…", name),
            Phase::Failed(_) => tf!("Не удалось удалить «{}»", "Could not uninstall “{}”", ja: "「{}」をアンインストールできませんでした", pt: "Não foi possível desinstalar “{}”", zh: "无法卸载“{}”", name),
        }
    }

    fn body(&self) -> String {
        match &self.phase {
            Phase::Ask => t!(
                "Приложение и связанные с ним данные будут удалены с этого компьютера для вашей учётной записи.",
                "This app and its related info will be removed from this PC for your account.",
                ja: "このアプリと関連する情報が、お使いのアカウントでこの PC から削除されます。",
                pt: "Este app e as informações relacionadas serão removidos deste PC para a sua conta.",
                zh: "此应用及其相关信息将从这台电脑上为你的账户删除。"
            )
            .to_string(),
            Phase::Working => t!("Это займёт несколько секунд.", "This takes a few seconds.", ja: "数秒かかります。", pt: "Isso leva alguns segundos.", zh: "这需要几秒钟。").to_string(),
            Phase::Failed(why) => why.clone(),
        }
    }

    fn draw_card(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let k = self.card();
        let accent = Rgba::colorref(pal().accent);
        c.shadow(k, 28.0, 40.0, 120.0, Rgba::css(0, 0, 0, 0.7));
        c.ring(k.inset(-1.0), 29.0, 1.0, Rgba::css(0, 0, 0, 0.6));
        c.fill(k, 28.0, CARD_BG);
        c.ring(k, 28.0, 1.0, Rgba::white(0.1));

        // the icon: a soft disc of the danger colour (the accent while it works) with its glyph
        let ic = (k.x + PAD_X + 24.0, k.y + 28.0 + 24.0);
        let (tone, glyph) = match self.phase {
            Phase::Ask => (RED, TRASH),
            Phase::Working => (accent, TRASH),
            Phase::Failed(_) => (Rgba::css(243, 201, 139, 1.0), WARN),
        };
        c.circle(ic.0, ic.1, 24.0, tone.alpha(0.2));
        match self.phase {
            Phase::Working => {
                c.ring(Rect::new(ic.0 - 22.0, ic.1 - 22.0, 44.0, 44.0), 22.0, 3.0, Rgba::white(0.1));
                c.arc(ic, 20.5, -90.0 + (f.now % 900) as f32 / 900.0 * 360.0, 90.0, 3.0, accent); // `spin .9s linear infinite`
                c.icon(glyph, ic, 20.0, 1.8, accent.accent_text(), 0.0);
            }
            _ => c.icon(glyph, ic, 22.0, 1.8, if self.phase == Phase::Ask { RED } else { tone }, 0.0),
        }

        let w = CARD_W - 2.0 * PAD_X;
        c.text_wrapped(&self.title(), Rect::new(k.x + PAD_X, k.y + 92.0, w, 28.0), Font::new(20.0, 600).tracking(-0.02), INK, 26.0, 1);
        c.text_wrapped(&self.body(), Rect::new(k.x + PAD_X, k.y + 128.0, w, 62.0), Font::new(14.0, 400), DIM, 20.0, 3);

        let (cancel, action) = self.buttons();
        // the key focus: a ring of the accent round the button Enter would press
        let ring = |c: &mut Canvas<'_>, r: Rect| c.ring(r.inset(-3.0), 17.0, 2.0, accent.alpha(0.9));
        match self.phase {
            Phase::Ask => {
                ring(c, if self.focus.get() == ACTION { action } else { cancel });
                button(c, f, CANCEL, cancel, t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"), Rgba::white(0.09), INK);
                button(c, f, ACTION, action, t!("Удалить", "Uninstall", ja: "アンインストール", pt: "Desinstalar", zh: "卸载"), RED, Rgba::pure_white(1.0));
            }
            Phase::Working => {}
            Phase::Failed(_) => {
                let both = Rect::new(cancel.x, cancel.y, cancel.w * 2.0 + 10.0, cancel.h);
                ring(c, both);
                button(c, f, CANCEL, both, "OK", accent.accent_fill(), ON_ACCENT);
            }
        }
    }
}

impl Content for RemovePanel {
    fn id(&self) -> Id {
        Id::Remove
    }

    /// The whole screen under the same blurred veil as the power dialog; the card draws its own rings and shadow.
    fn look(&self) -> Look {
        Look {
            radius: 0.0,
            tint: Rgba::css(5, 7, 18, 0.62),
            blur: 16.0,
            saturate: 0.8,
            ring_out: Rgba::TRANSPARENT,
            ring_in: Rgba::TRANSPARENT,
            top_light: Rgba::TRANSPARENT,
            shadow: Shadow { dy: 0.0, blur: 0.0, color: Rgba::TRANSPARENT },
            scrim: None,
        }
    }

    fn entry(&self) -> Entry {
        Entry { from: Pose { opacity: 0.0, dx: 0.0, dy: 0.0, k: 1.0, clip: None }, dur: 350, ease: EASE, origin: Origin::Frac(0.5, 0.5) }
    }

    fn place(&self) -> Place {
        Place { along: Along::Fill, gap: 0.0 }
    }

    fn fit(&mut self, screen: (f32, f32)) {
        self.screen = screen;
    }

    fn modal(&self) -> bool {
        true
    }

    fn size(&mut self, _g: &mut Gfx) -> (f32, f32) {
        self.screen
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let k = self.card();
        // `dlgIn .5s`, as the power dialog's card comes in
        f.rise(0, 500, SPRING, 24.0, 0.9).draw(c, (k.cx(), k.cy()), |c| self.draw_card(c, f));
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        let (cancel, action) = self.buttons();
        match self.phase {
            Phase::Working => None,
            Phase::Failed(_) if Rect::new(cancel.x, cancel.y, cancel.w * 2.0 + 10.0, cancel.h).contains(x, y) => Some(CANCEL),
            Phase::Ask if cancel.contains(x, y) => Some(CANCEL),
            Phase::Ask if action.contains(x, y) => Some(ACTION),
            _ if self.card().contains(x, y) => None,
            _ => Some(BACKDROP),
        }
    }

    fn click(&mut self, id: i32, b: Button, cx: &mut Cx) {
        if b != Button::Left || self.phase == Phase::Working {
            return;
        }
        if id == ACTION {
            self.confirm();
        } else {
            cx.close();
        }
    }

    /// Enter presses the button the keys are on (Cancel until an arrow moves them), and after a failure closes; while it works
    /// nothing asks anything.
    fn key(&mut self, vk: u32, cx: &mut Cx) -> bool {
        if vk == VK_RETURN {
            match self.phase {
                Phase::Ask if self.focus.get() == ACTION => self.confirm(),
                Phase::Ask | Phase::Failed(_) => cx.close(),
                Phase::Working => {}
            }
        }
        vk == VK_RETURN || self.phase == Phase::Working
    }

    fn nav(&self, from: Option<i32>, dir: Dir) -> Option<i32> {
        let _ = from;
        if self.phase != Phase::Ask {
            return Some(CANCEL);
        }
        // the keys' own focus, not the pointer's hover: Enter acts on what the arrows chose
        let to = match dir {
            Dir::First | Dir::Up | Dir::Left => CANCEL,
            Dir::Last | Dir::Down | Dir::Right => ACTION,
        };
        self.focus.set(to);
        Some(to)
    }

    /// The removal's end: the card goes, or says why not.
    fn tick(&mut self, _age: u64, cx: &mut Cx) {
        let Some(rx) = &self.done else { return };
        match rx.try_recv() {
            Ok(Ok(())) => cx.close(),
            Ok(Err(why)) => (self.phase, self.done) = (Phase::Failed(why), None),
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => (self.phase, self.done) = (Phase::Failed(String::new()), None),
        }
    }

    fn settle(&self) -> u32 {
        500
    }

    fn animating(&self, _now: u64) -> bool {
        self.phase == Phase::Working
    }

    /// The ring turns and the end of the removal is looked for: 30 frames a second.
    fn pulse(&self) -> u32 {
        if self.phase == Phase::Working { 33 } else { 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, sync::mpsc};

    // a test's own count: the tests run side by side, each on a thread of its own, and the removal starts on that thread
    thread_local! { static RUNS: Cell<usize> = const { Cell::new(0) } }

    fn panel(result: Result<(), String>) -> RemovePanel {
        RemovePanel::new("Photo Lab", move || {
            RUNS.set(RUNS.get() + 1);
            let (tx, rx) = mpsc::channel();
            tx.send(result.clone()).unwrap();
            rx
        })
    }

    #[test]
    fn enter_presses_the_focused_button_and_the_focus_starts_on_cancel() {
        let before = RUNS.get();
        let mut p = panel(Ok(()));
        let mut cx = Cx::default();
        assert!(p.key(VK_RETURN, &mut cx));
        assert!(cx.close_asked() && p.phase == Phase::Ask, "Enter at once refuses");
        assert_eq!(RUNS.get(), before);
        // an arrow moves the focus to Uninstall; Enter then removes
        let mut p = panel(Ok(()));
        let mut cx = Cx::default();
        assert_eq!(p.nav(None, Dir::Right), Some(ACTION));
        assert_eq!(p.nav(Some(ACTION), Dir::Left), Some(CANCEL));
        assert_eq!(p.nav(None, Dir::Down), Some(ACTION));
        p.key(VK_RETURN, &mut cx);
        assert!(!cx.close_asked() && p.phase == Phase::Working);
        assert_eq!(RUNS.get(), before + 1);
    }

    #[test]
    fn nothing_is_removed_until_uninstall_is_pressed() {
        let before = RUNS.get();
        let mut p = panel(Ok(()));
        let mut cx = Cx::default();
        p.click(CANCEL, Button::Left, &mut cx);
        assert!(cx.close_asked());
        assert_eq!(RUNS.get(), before, "Cancel removes nothing");
        assert_eq!(p.hit(10.0, 10.0), Some(BACKDROP), "a click beside the card refuses");
        let mut p = panel(Ok(()));
        let mut cx = Cx::default();
        p.click(ACTION, Button::Right, &mut cx);
        assert_eq!(p.phase, Phase::Ask, "only a left click");
        p.click(ACTION, Button::Left, &mut cx);
        p.click(ACTION, Button::Left, &mut cx);
        assert_eq!(RUNS.get(), before + 1, "once, however often it is pressed");
        assert_eq!(p.phase, Phase::Working);
        assert_eq!(p.hit(p.card().cx(), p.card().cy() + 100.0), None, "nothing answers while it works");
    }

    #[test]
    fn the_card_closes_when_the_removal_succeeded_and_stays_with_the_reason_when_it_did_not() {
        let mut p = panel(Ok(()));
        let mut cx = Cx::default();
        p.confirm();
        p.tick(0, &mut cx);
        assert!(cx.close_asked());

        let mut p = panel(Err("0x80073CFA".into()));
        let mut cx = Cx::default();
        p.confirm();
        p.tick(0, &mut cx);
        assert!(!cx.close_asked());
        assert_eq!(p.phase, Phase::Failed("0x80073CFA".into()));
        assert_eq!(p.hit(p.buttons().0.cx(), p.buttons().0.cy()), Some(CANCEL), "OK is one wide button");
        assert_eq!(p.hit(p.buttons().1.cx(), p.buttons().1.cy()), Some(CANCEL));
        p.key(VK_RETURN, &mut cx);
        assert!(cx.close_asked(), "Enter closes it");
    }

    #[test]
    fn a_long_name_is_cut_in_the_title() {
        let p = RemovePanel::new(&"W".repeat(60), || mpsc::channel().1);
        assert!(p.title().chars().count() < 50 && p.title().contains('…'));
    }
}
