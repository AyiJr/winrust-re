//! The question before a Store app is removed (the Start launcher's "Uninstall"), in the style of the power dialog: the screen goes
//! dark and blurred, a card in its middle names the app and asks, Esc, Cancel and a click beside the card refuse. "Uninstall" runs
//! the removal on a thread of its own and the card shows that it is going on; when it is over the card closes, or says what went
//! wrong.
//!
//! The same card has a second form for an app that has nothing to uninstall (a portable one: no entry, no package, no uninstaller):
//! it says so, shows where the app lives, and offers "Open folder" and, when the Start menu lists it by a shortcut of a file that
//! can be moved, "Remove from Start", which moves that shortcut to the Recycle Bin and nothing else: the app's files stay.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    sync::{Arc, mpsc::Receiver},
};

use super::anim::{EASE, SPRING};
use super::gfx::{Align, Canvas, Font, Gfx, Rect, Rgba};
use super::panel::{Along, Button, Content, Cx, Dir, Entry, Frame, Id, Look, Origin, Place, Pose, Shadow};
use super::power_popup::{CARD_BG, DIM, INK, ON_ACCENT, brighter, button};
use winrust_common::style::pal;

const CARD_W: f32 = 400.0;
const CARD_H: f32 = 280.0;
/// The card of an app without an uninstaller: more words, and the place.
const CARD_H_PORTABLE: f32 = 340.0;
const PAD_X: f32 = 24.0;
/// `--dangerT`'s fill for a button: the same red the menus' danger rows have under their plate.
const RED: Rgba = Rgba::css(229, 72, 77, 1.0);
const TRASH: &str = "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6";
const WARN: &str = "M12 3l10 18H2zM12 10v5M12 18h.01";
const FOLDER: &str = "M3.5 7.5A1.5 1.5 0 0 1 5 6h4l2 2h8a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z";

const CANCEL: i32 = 0;
const ACTION: i32 = 1;
const BACKDROP: i32 = 2;
const OPEN: i32 = 3;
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

/// What the card of an app without an uninstaller adds.
struct Portable {
    /// The folder the app lives in, as it is written under the words.
    place: String,
    /// "Remove from Start" is offered (the Start menu lists the app by a shortcut that can be moved).
    shortcut: bool,
    /// "Open folder".
    open: Box<dyn Fn()>,
}

pub struct RemovePanel {
    name: String,
    portable: Option<Portable>,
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
        Self { name: name.to_string(), portable: None, start: Box::new(start), done: None, phase: Phase::Ask, focus: Cell::new(CANCEL), screen: (1440.0, 900.0) }
    }

    /// The card of an app that has no uninstaller: `exe` is the app's file (its folder is shown), `shortcut` the file of the Start menu
    /// that lists it when that can be taken off, `open` shows the app in the file manager and `recycle` moves the shortcut to the
    /// Recycle Bin (on a thread of its own, with the file's path and nothing else).
    #[must_use]
    pub fn portable(name: &str, exe: &Path, shortcut: Option<PathBuf>, open: impl Fn() + 'static, recycle: impl Fn(&Path) -> Result<(), String> + Send + Sync + 'static) -> Self {
        let place = exe.parent().unwrap_or(exe).display().to_string();
        let (recycle, lnk) = (Arc::new(recycle), shortcut.clone());
        let start = move || {
            let (tx, rx) = std::sync::mpsc::channel();
            if let Some(p) = lnk.clone() {
                let recycle = recycle.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(recycle(&p));
                });
            }
            rx
        };
        let mut p = Self::new(name, start);
        p.portable = Some(Portable { place, shortcut: shortcut.is_some(), open: Box::new(open) });
        p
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
        // without a shortcut to move there is nothing to confirm
        if self.phase == Phase::Ask && self.portable.as_ref().is_none_or(|p| p.shortcut) {
            self.phase = Phase::Working;
            self.done = Some((self.start)());
        }
    }

    fn card_h(&self) -> f32 {
        if self.portable.is_some() { CARD_H_PORTABLE } else { CARD_H }
    }

    fn card(&self) -> Rect {
        let (w, h) = self.screen;
        let ch = self.card_h();
        Rect::new(((w - CARD_W) / 2.0).round(), ((h - ch) / 2.0).round(), CARD_W, ch)
    }

    /// The buttons with their ids, in the order the keys walk them: in a row, 10 apart, 46 high, 20 above the card's foot. Two take
    /// half each ("OK" alone fills the row); Cancel, Open folder and Remove from Start share it by what they say.
    fn buttons(&self) -> Vec<(i32, Rect)> {
        let k = self.card();
        let y = k.y + self.card_h() - 20.0 - 46.0;
        let row = |parts: &[(i32, f32)]| -> Vec<(i32, Rect)> {
            let total: f32 = parts.iter().map(|p| p.1).sum();
            let room = CARD_W - 2.0 * PAD_X - 10.0 * (parts.len() - 1) as f32;
            let mut x = k.x + PAD_X;
            parts
                .iter()
                .map(|&(id, share)| {
                    let r = Rect::new(x, y, room * share / total, 46.0);
                    x += r.w + 10.0;
                    (id, r)
                })
                .collect()
        };
        match (&self.phase, &self.portable) {
            (Phase::Working, _) => Vec::new(),
            (Phase::Failed(_), _) => row(&[(CANCEL, 1.0)]),
            (Phase::Ask, Some(p)) if p.shortcut => row(&[(CANCEL, 0.24), (OPEN, 0.35), (ACTION, 0.41)]),
            (Phase::Ask, Some(_)) => row(&[(CANCEL, 1.0), (OPEN, 1.0)]),
            (Phase::Ask, None) => row(&[(CANCEL, 1.0), (ACTION, 1.0)]),
        }
    }

    fn open_folder(&self) {
        if let Some(p) = &self.portable {
            (p.open)();
        }
    }

    fn title(&self) -> String {
        let name: String = if self.name.chars().count() > 30 { self.name.chars().take(29).chain(['…']).collect() } else { self.name.clone() };
        if self.portable.is_some() {
            return match self.phase {
                Phase::Ask => tf!("У «{}» нет деинсталлятора", "“{}” has no uninstaller", ja: "「{}」にはアンインストーラーがありません", pt: "“{}” não tem desinstalador", zh: "“{}”没有卸载程序", name),
                Phase::Working => tf!("Убираем «{}» из Пуска…", "Removing “{}” from Start…", ja: "「{}」をスタートから削除しています…", pt: "Removendo “{}” do Iniciar…", zh: "正在从开始菜单移除“{}”…", name),
                Phase::Failed(_) => tf!("Не удалось убрать «{}» из Пуска", "Could not remove “{}” from Start", ja: "「{}」をスタートから削除できませんでした", pt: "Não foi possível remover “{}” do Iniciar", zh: "无法从开始菜单移除“{}”", name),
            };
        }
        match self.phase {
            Phase::Ask => tf!("Удалить «{}»?", "Uninstall “{}”?", ja: "「{}」をアンインストールしますか？", pt: "Desinstalar “{}”?", zh: "要卸载“{}”吗？", name),
            Phase::Working => tf!("Удаление «{}»…", "Uninstalling “{}”…", ja: "「{}」をアンインストールしています…", pt: "Desinstalando “{}”…", zh: "正在卸载“{}”…", name),
            Phase::Failed(_) => tf!("Не удалось удалить «{}»", "Could not uninstall “{}”", ja: "「{}」をアンインストールできませんでした", pt: "Não foi possível desinstalar “{}”", zh: "无法卸载“{}”", name),
        }
    }

    fn body(&self) -> String {
        if let (Some(p), Phase::Ask) = (&self.portable, &self.phase) {
            let base = t!(
                "Приложение не устанавливалось средствами Windows, поэтому запускать нечего. Его файлы остаются на месте: «Открыть папку» покажет их.",
                "This app was not installed through Windows, so there is nothing to run. Its files stay where they are: Open folder shows them.",
                ja: "このアプリは Windows のインストール機能で入れられていないため、実行するものがありません。ファイルはそのまま残り、「フォルダーを開く」で確認できます。",
                pt: "Este app não foi instalado pelo Windows, então não há nada para executar. Os arquivos dele continuam no lugar: “Abrir pasta” os mostra.",
                zh: "此应用不是通过 Windows 安装的，没有可运行的卸载程序。它的文件保持原样，“打开文件夹”可查看。"
            );
            let more = t!(
                " «Убрать из Пуска» уберёт только ярлык из списка.",
                " Remove from Start takes only its shortcut off the list.",
                ja: "「スタートから削除」はショートカットだけを一覧から外します。",
                pt: " “Remover do Iniciar” tira apenas o atalho da lista.",
                zh: "“从开始菜单移除”只会移除它的快捷方式。"
            );
            return if p.shortcut { format!("{base}{more}") } else { base.to_string() };
        }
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
            Phase::Ask if self.portable.is_some() => (accent, FOLDER),
            Phase::Ask => (RED, TRASH),
            Phase::Working if self.portable.is_some() => (accent, FOLDER),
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
            _ => c.icon(glyph, ic, 22.0, 1.8, tone, 0.0),
        }

        let w = CARD_W - 2.0 * PAD_X;
        c.text_wrapped(&self.title(), Rect::new(k.x + PAD_X, k.y + 92.0, w, 28.0), Font::new(20.0, 600).tracking(-0.02), INK, 26.0, 1);
        match &self.portable {
            Some(p) => {
                c.text_wrapped(&self.body(), Rect::new(k.x + PAD_X, k.y + 128.0, w, 98.0), Font::new(13.0, 400), DIM, 19.0, 5);
                if self.phase == Phase::Ask {
                    c.text(&elide_middle(&p.place, PLACE_MAX), Rect::new(k.x + PAD_X, k.y + 234.0, w, 18.0), Font::new(12.0, 500), INK, Align::Start);
                }
            }
            None => c.text_wrapped(&self.body(), Rect::new(k.x + PAD_X, k.y + 128.0, w, 62.0), Font::new(14.0, 400), DIM, 20.0, 3),
        }

        // the key focus: a ring of the accent round the button Enter would press
        let focus = if matches!(self.phase, Phase::Failed(_)) { CANCEL } else { self.focus.get() };
        for (id, r) in self.buttons() {
            if id == focus {
                c.ring(r.inset(-3.0), 17.0, 2.0, accent.alpha(0.9));
            }
            let (label, bg, ink) = match (&self.phase, id) {
                (Phase::Failed(_), _) => ("OK", accent.accent_fill(), ON_ACCENT),
                (_, CANCEL) => (t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"), Rgba::white(0.09), INK),
                (_, OPEN) => (t!("Открыть папку", "Open folder", ja: "フォルダーを開く", pt: "Abrir pasta", zh: "打开文件夹"), Rgba::white(0.09), INK),
                _ if self.portable.is_some() => (t!("Убрать из Пуска", "Remove from Start", ja: "スタートから削除", pt: "Remover do Iniciar", zh: "从开始菜单移除"), RED, Rgba::pure_white(1.0)),
                _ => (t!("Удалить", "Uninstall", ja: "アンインストール", pt: "Desinstalar", zh: "卸载"), RED, Rgba::pure_white(1.0)),
            };
            if self.portable.is_some() { fit_button(c, f, id, r, label, bg, ink) } else { button(c, f, id, r, label, bg, ink) }
        }
    }
}

/// The longest folder path written under the words (characters); a longer one loses its middle.
const PLACE_MAX: usize = 54;

/// `path` cut in the middle with an ellipsis to at most `max` characters (the start, where it is, and the end, which app, both stay).
fn elide_middle(path: &str, max: usize) -> String {
    let n = path.chars().count();
    if n <= max {
        return path.to_string();
    }
    let keep = max.saturating_sub(1);
    let head = keep * 2 / 5;
    path.chars().take(head).chain(['…']).chain(path.chars().skip(n - (keep - head))).collect()
}

/// The power dialog's button, for a label that has to fit a third of the card: 13 px, shrunk to the button.
fn fit_button(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: i32, r: Rect, label: &str, bg: Rgba, ink: Rgba) {
    let hot = f.hover(id, 200, EASE);
    let k = f.tween(id, 3, if f.press == Some(id) { 0.96 } else { 1.0 }, 200, SPRING);
    c.transformed(r.cx(), r.cy(), k, 0.0, 0.0, |c| {
        c.fill(r, 14.0, bg.mix(brighter(bg), hot));
        c.text_fit(label, r.inset(6.0), Font::new(13.0, 600), ink.mix(brighter(ink), hot), Align::Center);
    });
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
        if self.phase == Phase::Working {
            return None;
        }
        match self.buttons().into_iter().find(|b| b.1.contains(x, y)) {
            Some((id, _)) => Some(id),
            None if self.card().contains(x, y) => None,
            None => Some(BACKDROP),
        }
    }

    fn click(&mut self, id: i32, b: Button, cx: &mut Cx) {
        if b != Button::Left || self.phase == Phase::Working {
            return;
        }
        match id {
            ACTION => self.confirm(),
            OPEN => {
                self.open_folder();
                cx.close();
            }
            _ => cx.close(),
        }
    }

    /// Enter presses the button the keys are on (Cancel until an arrow moves them), and after a failure closes; while it works
    /// nothing asks anything.
    fn key(&mut self, vk: u32, cx: &mut Cx) -> bool {
        if vk == VK_RETURN {
            match self.phase {
                Phase::Ask => match self.focus.get() {
                    ACTION => self.confirm(),
                    OPEN => {
                        self.open_folder();
                        cx.close();
                    }
                    _ => cx.close(),
                },
                Phase::Failed(_) => cx.close(),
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
        let ids: Vec<i32> = self.buttons().into_iter().map(|b| b.0).collect();
        let at = ids.iter().position(|&i| i == self.focus.get()).unwrap_or(0);
        let to = match dir {
            Dir::First => ids[0],
            Dir::Last => ids[ids.len() - 1],
            Dir::Up | Dir::Left => ids[at.saturating_sub(1)],
            Dir::Down | Dir::Right => ids[(at + 1).min(ids.len() - 1)],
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
        let ok = p.buttons()[0].1;
        assert_eq!(p.buttons().len(), 1);
        assert_eq!(p.hit(ok.x + 3.0, ok.cy()), Some(CANCEL), "OK is one wide button");
        assert_eq!(p.hit(ok.x + ok.w - 3.0, ok.cy()), Some(CANCEL));
        p.key(VK_RETURN, &mut cx);
        assert!(cx.close_asked(), "Enter closes it");
    }

    #[test]
    fn a_long_name_is_cut_in_the_title() {
        let p = RemovePanel::new(&"W".repeat(60), || mpsc::channel().1);
        assert!(p.title().chars().count() < 50 && p.title().contains('…'));
    }

    // ---- the card of an app without an uninstaller ----

    use std::sync::Mutex;

    const LNK: &str = r"C:\Users\Alex\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Herdr.lnk";

    /// The panel with fake backends: what "Open folder" was asked and which files were sent to the Recycle Bin.
    type Fakes = (RemovePanel, Rc<Cell<usize>>, Arc<Mutex<Vec<PathBuf>>>);
    fn portable(lnk: Option<&str>) -> Fakes {
        let opened = Rc::new(Cell::new(0));
        let recycled = Arc::new(Mutex::new(Vec::new()));
        let (o, r) = (opened.clone(), recycled.clone());
        let p = RemovePanel::portable(
            "Herdr",
            Path::new(r"C:\Users\Alex\AppData\Local\Programs\herdr-app\herdr-app.exe"),
            lnk.map(PathBuf::from),
            move || o.set(o.get() + 1),
            move |p| {
                r.lock().unwrap().push(p.to_path_buf());
                Ok(())
            },
        );
        (p, opened, recycled)
    }

    use std::rc::Rc;

    #[test]
    fn the_card_of_an_app_without_an_uninstaller_has_the_buttons_its_shortcut_allows() {
        let (p, ..) = portable(Some(LNK));
        assert_eq!(p.buttons().iter().map(|b| b.0).collect::<Vec<_>>(), [CANCEL, OPEN, ACTION], "Cancel, Open folder, Remove from Start");
        assert!(p.title().contains("Herdr"));
        assert!(p.body().contains('\n') || p.body().len() > 80);
        // no shortcut to take off (an exe pinned directly, or the file is gone): that button is not there, nor its words
        let (q, ..) = portable(None);
        assert_eq!(q.buttons().iter().map(|b| b.0).collect::<Vec<_>>(), [CANCEL, OPEN]);
        assert!(q.body().len() < p.body().len(), "the words about Remove from Start are left out");
        let rects = q.buttons();
        assert_eq!(q.hit(rects[1].1.cx(), rects[1].1.cy()), Some(OPEN));
        assert_eq!(q.nav(None, Dir::Last), Some(OPEN), "the keys never reach a button that is not there");
        // the buttons stand side by side inside the card and do not overlap
        let (cancel, open, remove) = (p.buttons()[0].1, p.buttons()[1].1, p.buttons()[2].1);
        assert!(cancel.x + cancel.w < open.x && open.x + open.w < remove.x && remove.x + remove.w <= p.card().x + CARD_W - PAD_X + 0.5);
    }

    #[test]
    fn enter_on_the_default_button_of_that_card_changes_nothing() {
        let (mut p, opened, recycled) = portable(Some(LNK));
        let mut cx = Cx::default();
        assert!(p.key(VK_RETURN, &mut cx));
        assert!(cx.close_asked(), "Cancel closes the card");
        assert_eq!((opened.get(), recycled.lock().unwrap().len()), (0, 0));
        assert_eq!(p.phase, Phase::Ask);
    }

    #[test]
    fn open_folder_shows_the_app_and_closes_the_card_without_removing_anything() {
        let (mut p, opened, recycled) = portable(Some(LNK));
        let mut cx = Cx::default();
        p.click(OPEN, Button::Left, &mut cx);
        assert_eq!(opened.get(), 1);
        assert!(cx.close_asked() && recycled.lock().unwrap().is_empty());
        // from the keyboard: an arrow to Open folder, Enter
        let (mut p, opened, _) = portable(Some(LNK));
        let mut cx = Cx::default();
        assert_eq!(p.nav(None, Dir::Right), Some(OPEN));
        p.key(VK_RETURN, &mut cx);
        assert_eq!(opened.get(), 1);
        assert!(cx.close_asked());
    }

    #[test]
    fn remove_from_start_sends_exactly_that_shortcut_to_the_recycle_bin_and_then_the_card_goes() {
        let (mut p, opened, recycled) = portable(Some(LNK));
        let mut cx = Cx::default();
        p.click(ACTION, Button::Left, &mut cx);
        assert_eq!(p.phase, Phase::Working);
        for _ in 0..200 {
            p.tick(0, &mut cx);
            if cx.close_asked() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(cx.close_asked(), "the card closes when the shortcut is gone");
        assert_eq!(*recycled.lock().unwrap(), [PathBuf::from(LNK)], "that file, and nothing of the app's folder");
        assert_eq!(opened.get(), 0);
    }

    #[test]
    fn with_no_shortcut_nothing_is_ever_recycled() {
        let (mut p, _, recycled) = portable(None);
        let mut cx = Cx::default();
        p.click(ACTION, Button::Left, &mut cx);
        p.confirm();
        assert_eq!(p.phase, Phase::Ask);
        assert!(recycled.lock().unwrap().is_empty());
    }

    #[test]
    fn a_refusal_of_the_bin_is_shown_on_the_card() {
        let mut p = RemovePanel::portable("Herdr", Path::new(r"C:\a\b.exe"), Some(PathBuf::from(LNK)), || {}, |_| Err("Access denied".into()));
        let mut cx = Cx::default();
        p.click(ACTION, Button::Left, &mut cx);
        for _ in 0..200 {
            p.tick(0, &mut cx);
            if p.phase != Phase::Working {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(p.phase, Phase::Failed("Access denied".into()));
        assert!(!cx.close_asked());
    }

    #[test]
    fn a_long_folder_loses_its_middle_and_keeps_both_ends() {
        let short = r"C:\Users\ennan\AppData\Local\Programs\herdr-app";
        assert_eq!(elide_middle(short, PLACE_MAX), short);
        let long = r"C:\Users\ennan\AppData\Local\Programs\Some Vendor Name\A Very Long Product Folder\bin\x64";
        let e = elide_middle(long, PLACE_MAX);
        assert!(e.chars().count() <= PLACE_MAX && e.contains('…') && e.starts_with(r"C:\Users") && e.ends_with(r"\bin\x64"), "{e}");
        assert_eq!(elide_middle("ÜÜÜÜÜÜÜÜÜÜ", 5).chars().count(), 5, "by characters, never inside one");
    }
}
