//! The "Run new task" dialog: its state, and what a key, a click or an answer of a worker thread does to it. Drawn by
//! `draw/runpage.rs`; what a line means and how it is started is `run.rs`. While it is open it takes every click and key.
use super::*;
use crate::run::{Look, Outcome, RunEv};

/// The scrim (and, as the key of its tween, the dialog's coming and going).
pub const ID_RUN: Id = 700;
/// The plate of the dialog: a click on it does nothing.
pub const ID_RUN_PLATE: Id = 701;
pub const ID_RUN_CLOSE: Id = 702;
pub const ID_RUN_FIELD: Id = 704;
pub const ID_RUN_HIST: Id = 706;
pub const ID_RUN_ADMIN: Id = 707;
pub const ID_RUN_BROWSE: Id = 708;
pub const ID_RUN_CANCEL: Id = 709;
pub const ID_RUN_OK: Id = 710;
/// The plate of the history, and its row `i` (`ID_RUN_ROW + i`).
pub const ID_RUN_LIST: Id = 711;
pub const ID_RUN_ROW: Id = 712;

/// How many rows the history shows.
const ROWS: usize = 5;

#[derive(Default)]
pub struct RunDlg {
    pub field: TextField,
    pub admin: bool,
    /// The history is open, and the row the arrow keys are on.
    pub hist: bool,
    pub cur: Option<usize>,
    /// Why the line did not start ("" when nothing is wrong).
    pub err: String,
    /// The start that is waited for (0: the file dialog).
    pub busy: Option<u32>,
    /// It is closing: what is drawn fades, and nothing in it answers.
    pub out: bool,
    /// What the lines typed or listed so far open.
    pub looks: HashMap<String, Look>,
}

impl RunDlg {
    pub fn line(&self) -> &str {
        self.field.text.trim()
    }

    pub fn look(&self) -> Option<&Look> {
        self.looks.get(self.line())
    }
}

impl Tm {
    pub fn open_run(&mut self, cx: &mut Cx) {
        self.run = Some(RunDlg::default());
        self.m.run_look(self.hwnd, self.d.cfg.run.clone());
        cx.focus(ID_RUN_FIELD);
        cx.invalidate();
    }

    fn close_run(&mut self) {
        if let Some(r) = self.run.as_mut() {
            (r.out, r.busy) = (true, None);
        }
    }

    /// The rows of the history: those that begin like what is typed.
    pub fn run_rows(&self, r: &RunDlg) -> Vec<String> {
        let low = r.line().to_lowercase();
        self.d.cfg.run.iter().filter(|l| l.to_lowercase().starts_with(&low)).take(ROWS).cloned().collect()
    }

    /// The dialog, when it answers: open, and not waiting for a start or for the file dialog.
    fn run_idle(&mut self) -> Option<&mut RunDlg> {
        self.run.as_mut().filter(|r| !r.out && r.busy.is_none())
    }

    /// The text changed: an error is of the old one, and the history goes when nothing is left to look for.
    fn run_edited(&mut self) {
        let Some(r) = self.run_idle() else { return };
        r.err.clear();
        r.cur = None;
        r.hist &= !r.field.text.is_empty();
        let line = r.line().to_string();
        if !line.is_empty() && !r.looks.contains_key(&line) {
            self.m.run_look(self.hwnd, vec![line]);
        }
    }

    fn run_pick(&mut self, i: usize, cx: &mut Cx) {
        let Some(line) = self.run.as_ref().and_then(|r| self.run_rows(r).into_iter().nth(i)) else { return };
        let Some(r) = self.run_idle() else { return };
        r.field.set_text(&line);
        r.hist = false;
        self.run_edited();
        cx.focus(ID_RUN_FIELD);
    }

    fn run_go(&mut self) {
        let serial = self.run_serial + 1;
        let Some(r) = self.run_idle().filter(|r| !r.line().is_empty()) else { return };
        (r.busy, r.hist) = (Some(serial), false);
        r.err.clear();
        let (line, admin) = (r.line().to_string(), r.admin);
        self.run_serial = serial;
        self.m.run_start(self.hwnd, serial, line, admin);
    }

    pub(super) fn run_click(&mut self, id: Id, b: Button, cx: &mut Cx) {
        if b != Button::Left || self.run.as_ref().is_none_or(|r| r.out) {
            return;
        }
        match id {
            ID_RUN | ID_RUN_CLOSE | ID_RUN_CANCEL => return self.close_run(),
            ID_RUN_OK => return self.run_go(),
            _ => {}
        }
        let Some(r) = self.run_idle() else { return };
        match id {
            ID_RUN_HIST => (r.hist, r.cur) = (!r.hist, None),
            ID_RUN_ADMIN => r.admin = !r.admin,
            ID_RUN_BROWSE => {
                (r.busy, r.hist) = (Some(0), false);
                self.m.run_browse(self.hwnd);
            }
            _ if (ID_RUN_ROW..ID_RUN_ROW + ROWS as Id).contains(&id) => self.run_pick((id - ID_RUN_ROW) as usize, cx),
            _ => {}
        }
    }

    /// A key while the dialog is open; false leaves it to the window: Enter and Space press the focused button, nothing reaches the page.
    pub(super) fn run_key(&mut self, vk: u32, m: Mods, cx: &mut Cx) -> bool {
        const TAB: u32 = 0x09;
        const ENTER: u32 = 0x0D;
        const ESC: u32 = 0x1B;
        const SPACE: u32 = 0x20;
        const UP: u32 = 0x26;
        const DOWN: u32 = 0x28;
        let rows = self.run.as_ref().map_or(0, |r| if r.hist { self.run_rows(r).len() } else { 0 });
        let Some(r) = self.run.as_mut().filter(|r| !r.out) else { return matches!(vk, TAB | ENTER | ESC | SPACE) };
        cx.invalidate();
        // the focus goes round the dialog, and only there
        let order: Vec<Id> = [ID_RUN_CLOSE, ID_RUN_FIELD, ID_RUN_HIST].into_iter().chain((0..rows as Id).map(|i| ID_RUN_ROW + i)).chain([ID_RUN_ADMIN, ID_RUN_BROWSE, ID_RUN_CANCEL, ID_RUN_OK]).collect();
        let at = cx.focus.and_then(|f| order.iter().position(|&i| i == f));
        match vk {
            ESC if r.hist => (r.hist, r.cur) = (false, None),
            ESC => self.close_run(),
            TAB => {
                let n = order.len();
                cx.focus(at.map_or(ID_RUN_FIELD, |i| order[(i + if m.shift { n - 1 } else { 1 }) % n]));
            }
            // a button has the focus: the window presses it, once for each press of the key
            ENTER | SPACE if at.is_some_and(|i| order[i] != ID_RUN_FIELD) => return cx.repeat,
            ENTER if cx.repeat => {}
            ENTER => match r.cur.filter(|&i| r.hist && i < rows) {
                Some(i) => self.run_pick(i, cx),
                None => self.run_go(),
            },
            DOWN | UP if r.busy.is_none() => {
                if r.hist && rows > 0 {
                    r.cur = Some(match (r.cur, vk) {
                        (None, DOWN) => 0,
                        (None, _) => rows - 1,
                        (Some(i), DOWN) => (i + 1) % rows,
                        (Some(i), _) => (i + rows - 1) % rows,
                    });
                } else if vk == DOWN {
                    r.hist = true;
                }
            }
            _ if cx.focus == Some(ID_RUN_FIELD) && r.busy.is_none() => {
                let ev = field::key(&mut r.field, cx, vk, m, now_ms());
                if ev == Ev::Edited {
                    self.run_edited();
                }
                return ev.used();
            }
            SPACE => {}
            _ => return false,
        }
        true
    }

    pub(super) fn run_text(&mut self, s: &str, cx: &mut Cx) {
        if cx.focus == Some(ID_RUN_FIELD)
            && let Some(r) = self.run_idle()
        {
            field::text(&mut r.field, s, now_ms());
            self.run_edited();
            cx.invalidate();
        }
    }

    /// What the worker threads have to say: what a line opens, how a start ended, the file that was picked.
    pub fn run_answers(&mut self, cx: &mut Cx) {
        for ev in self.m.run_events() {
            match ev {
                RunEv::Look(line, look) => {
                    if let Some((r, look)) = self.run.as_mut().zip(look) {
                        r.looks.insert(line, look);
                    }
                }
                RunEv::Browsed(path) => {
                    let Some(r) = self.run.as_mut().filter(|r| r.busy == Some(0)) else { continue };
                    r.busy = None;
                    if let Some(p) = path {
                        r.field.set_text(&p);
                        self.run_edited();
                    }
                    cx.focus(ID_RUN_FIELD);
                }
                RunEv::Done(serial, line, how) => {
                    let waits = self.run.as_ref().is_some_and(|r| r.busy == Some(serial));
                    match how {
                        Outcome::Started { admin } => {
                            store::remember(&mut self.d.cfg.run, &line);
                            self.save_settings();
                            if waits {
                                self.close_run();
                            }
                            let text = if admin { tf!("Запущено от имени администратора: {line}", "Started {line} as administrator", ja: "{line} を管理者として起動しました", pt: "{line} iniciado como administrador", zh: "已以管理员身份启动 {line}") } else { tf!("Запущено: {line}", "Started {line}", ja: "{line} を起動しました", pt: "{line} iniciado", zh: "已启动 {line}") };
                            self.say(&text, crate::look::accent());
                        }
                        Outcome::Declined => {
                            if let Some(r) = self.run.as_mut().filter(|_| waits) {
                                r.busy = None;
                            }
                        }
                        Outcome::Failed => {
                            let text = tf!("Не удалось запустить «{line}». Проверьте имя и попробуйте ещё раз.", "Couldn\u{2019}t start \u{201C}{line}\u{201D}. Check the name and try again.", ja: "「{line}」を起動できませんでした。名前を確認して、もう一度お試しください。", pt: "Não foi possível iniciar \u{201C}{line}\u{201D}. Verifique o nome e tente de novo.", zh: "无法启动“{line}”。请检查名称后重试。");
                            match self.run.as_mut().filter(|_| waits) {
                                Some(r) => {
                                    (r.busy, r.err) = (None, text);
                                    cx.focus(ID_RUN_FIELD);
                                }
                                // the dialog was closed while a slow path was being tried
                                None => self.say(&text, crate::look::DOT_WARN),
                            }
                        }
                    }
                }
            }
        }
        cx.invalidate();
    }
}
