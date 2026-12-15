//! The window: the logs at the left, the events of one in the middle, the one selected at the right (`EventViewer.dc.html`). This
//! file holds what the window knows and does; `input` answers the toolkit, `draw` paints, `demo` makes the states of the design.
use std::path::PathBuf;

use winrust_ui::frame::{Cx, Id};
use winrust_ui::widgets::field_model::TextField;
use winrust_ui::widgets::list_model::ListState;
use winrust_ui::widgets::overlay::{Dialog, MenuItem};
use winrust_ui::widgets::scroll_model::Scroll;
use winrust_ui::gfx::Rect;

use crate::evt::LogId;
use crate::export::Fail;
use crate::jobs::{Detail, Jobs, Msg};
use crate::logs::{self, Log};
use crate::model::{Model, Phase};
use crate::query::Level;
use crate::store::Saved;
use crate::time::Local;
use crate::{evt, system, xml};

pub mod demo;
mod draw;
mod input;
pub mod look;
#[cfg(test)]
mod tests;

// the items of the window
pub const ID_LQ: Id = 10;
pub const ID_Q: Id = 20;
pub const ID_ADM: Id = 30;
pub const ID_CHIP: Id = 40;
pub const ID_REFRESH: Id = 50;
pub const ID_MORE: Id = 51;
pub const ID_EXPAND: Id = 60;
pub const ID_XML: Id = 61;
pub const ID_COPY: Id = 62;
pub const ID_OLDER: Id = 70;
pub const ID_EMPTY_BTN: Id = 71;
pub const ID_DENIED_BTN: Id = 72;
/// A render's way to the clear dialog (a menu names its rows only a frame after it opens).
pub const ID_DEMO_DIALOG: Id = 90;
pub const ID_NAV: Id = 100;
pub const ID_DET: Id = 150;
pub const ID_LOG: Id = 200;
pub const ID_LIST: Id = 1000;

pub const TAG_MORE: u32 = 1;
pub const TAG_CLEAR: u32 = 2;

/// The menu's rows (their `value`).
pub const M_REFRESH: usize = 0;
pub const M_ORDER: usize = 1;
pub const M_EXPORT: usize = 2;
pub const M_CLEAR: usize = 3;
pub const M_ADMIN: usize = 4;

/// The bottom of the toast over the status bar (`.toast{bottom:44px}`).
pub const TOAST_BOTTOM: f32 = 44.0;

pub struct Viewer {
    pub m: Model,
    pub log: LogId,
    pub filter: Option<String>,
    /// System, Application, Security, Setup as the PC reports them.
    pub windows: Vec<Log>,
    pub others: Vec<Log>,
    /// Errors of the last day in System and Application.
    pub errors24: [Option<u64>; 2],
    pub admin: bool,
    pub computer: String,
    pub lq: TextField,
    pub q: TextField,
    pub list: ListState,
    pub nav: Scroll,
    pub det: Scroll,
    pub xml: bool,
    pub big: bool,
    pub detail: Option<Detail>,
    /// What the shown events belong to; a new log or level makes a new one.
    pub epoch: u64,
    /// A page is being read.
    pub reading: bool,
    /// The log was cleared by us: its empty state says a copy was saved.
    pub cleared: bool,
    /// The threads; none in a render or a test.
    pub jobs: Option<Jobs>,
    /// Where the settings are kept; none in a render or a test.
    pub store: Option<PathBuf>,
    pub today: Local,
    /// What a render clicks before it takes the picture.
    pub clicks: Vec<Id>,
    /// What the more button's menu was opened at (for a render, which opens it by a click).
    pub more_at: Rect,
}

impl Viewer {
    pub fn new(saved: &Saved) -> Self {
        Self {
            m: Model { level: saved.level, oldest_first: saved.oldest_first, ..Model::default() },
            log: saved.log.clone(),
            filter: None,
            windows: logs::WINDOWS.iter().map(|p| Log { path: (*p).into(), count: None, denied: false }).collect(),
            others: Vec::new(),
            errors24: [None, None],
            admin: false,
            computer: String::new(),
            lq: TextField::new(),
            q: TextField::new(),
            list: ListState::default(),
            nav: Scroll::default(),
            det: Scroll::default(),
            xml: saved.xml,
            big: saved.big,
            detail: None,
            epoch: 0,
            reading: false,
            cleared: false,
            jobs: None,
            store: None,
            today: Local::now(),
            clicks: Vec::new(),
            more_at: Rect::new(0.0, 0.0, 0.0, 0.0),
        }
    }

    /// The window on this PC: the settings of last time, or what the command line asked for.
    pub fn live(log: Option<LogId>, filter: Option<String>) -> Self {
        let store = crate::store::path();
        let mut v = Self::new(&Saved::load(&store));
        if let Some(l) = log {
            v.log = l;
        }
        v.filter = filter;
        v.store = Some(store);
        v.admin = system::is_admin();
        v.computer = system::computer();
        v
    }

    fn save(&self) {
        if let Some(p) = &self.store {
            Saved { log: self.log.clone(), level: self.m.level, oldest_first: self.m.oldest_first, xml: self.xml, big: self.big }.save(p);
        }
    }

    pub fn file(&self) -> Option<PathBuf> {
        match &self.log {
            LogId::File(p) => Some(p.clone()),
            LogId::Channel(_) => None,
        }
    }

    /// Reads the open log again from its newest event.
    pub fn reload(&mut self) {
        self.m.reset();
        self.list = ListState::default();
        self.detail = None;
        self.epoch += 1;
        if let Some(j) = self.jobs.as_mut() {
            j.set_epoch(self.epoch);
            self.reading = true;
            j.load(self.epoch, self.log.clone(), self.filter.clone(), self.m.level, None);
        }
    }

    pub fn open_log(&mut self, log: LogId) {
        if log != self.log {
            self.cleared = false;
            self.filter = None; // `/f:` was asked of the log it came with
        }
        self.log = log;
        self.m.search.clear();
        self.q.set_text("");
        self.reload();
        self.save();
    }

    pub fn set_level(&mut self, l: Level) {
        if self.m.level != l {
            self.m.level = l;
            self.reload();
            self.save();
        }
    }

    pub fn older(&mut self) {
        let (Some(more), Some(j)) = (self.m.more.take(), self.jobs.as_mut()) else { return };
        self.reading = true;
        j.load(self.epoch, self.log.clone(), self.filter.clone(), self.m.level, Some(more));
    }

    pub fn set_order(&mut self, oldest_first: bool) {
        self.m.oldest_first = oldest_first;
        self.m.refresh();
        self.sync_list();
        self.save();
    }

    pub fn set_search(&mut self, s: &str) {
        self.m.search = s.to_owned();
        self.m.refresh();
        self.sync_list();
        if self.m.sel.is_none() {
            self.detail = None;
        }
    }

    /// The list's selection follows the model's.
    pub fn sync_list(&mut self) {
        self.list.sel.clear();
        self.list.cursor = self.m.sel_at();
        if let Some(i) = self.list.cursor {
            self.list.sel.insert(i);
            self.list.anchor = Some(i);
        }
    }

    /// Row `at` of those shown is selected: its details are read.
    pub fn select(&mut self, at: usize) {
        let before = self.m.sel;
        self.m.select_at(at);
        self.sync_list();
        if self.m.sel != before {
            self.detail = None;
            self.det = Scroll::default();
            if let (Some(j), Some(r)) = (self.jobs.as_ref(), self.m.selected()) {
                j.detail(self.epoch, self.file(), r.clone());
            }
        }
    }

    pub fn toggle_xml(&mut self) {
        self.xml = !self.xml;
        self.det = Scroll::default();
        self.save();
    }

    pub fn toggle_big(&mut self) {
        if self.m.selected().is_some() || self.big {
            self.big = !self.big;
            self.save();
        }
    }

    /// The selected event for the clipboard: as text, or its XML when the XML is shown.
    pub fn copy_text(&self) -> Option<String> {
        let r = self.m.selected()?;
        let d = self.detail.as_ref().filter(|d| d.record == r.record);
        if self.xml {
            return d.map(|d| xml::for_clipboard(&d.xml));
        }
        let when = r.at.full();
        let fallback = r.text.as_deref().unwrap_or_default();
        Some(xml::as_text(&xml::Copy {
            log: &logs::title(&self.log),
            src: &r.src,
            when: &when,
            id: r.id,
            task: d.map_or("", |d| &d.task),
            level: look::level_name(r.kind),
            user: d.map_or("", |d| &d.user),
            computer: d.map_or("", |d| &d.computer),
            text: d.map_or(fallback, |d| &d.text),
        }))
    }

    pub fn copy(&self, cx: &mut Cx) {
        if let Some(s) = self.copy_text() {
            cx.set_clipboard_text(s);
            cx.toast_at(t!("Событие скопировано", "Event copied", ja: "イベントをコピーしました", pt: "Evento copiado", zh: "已复制事件"), None, TOAST_BOTTOM);
        }
    }

    pub fn denied(&self) -> bool {
        self.m.phase == Phase::Denied
    }

    /// The file a saved copy of the log goes to: Documents, the log's name and today's date.
    pub fn copy_file(&self) -> PathBuf {
        let dir = if self.jobs.is_some() { system::documents() } else { PathBuf::from(r"C:\Users\User\Documents") };
        dir.join(format!("{}-{}.evtx", logs::file_stem(&self.log), self.today.date()))
    }

    pub fn can_clear(&self) -> bool {
        self.admin && self.log.channel().is_some() && !self.denied() && !self.m.rows.is_empty()
    }

    pub fn menu_items(&self) -> Vec<MenuItem> {
        let order = if self.m.oldest_first { t!("Сначала новые", "Newest first", ja: "新しい順", pt: "Mais recentes primeiro", zh: "最新的在前") } else { t!("Сначала старые", "Oldest first", ja: "古い順", pt: "Mais antigos primeiro", zh: "最早的在前") };
        let mut v = vec![
            MenuItem::new(t!("Обновить", "Refresh", ja: "更新", pt: "Atualizar", zh: "刷新")).kbd("F5").value(M_REFRESH),
            MenuItem::new(order).value(M_ORDER),
            MenuItem::new(t!("Экспорт в .evtx…", "Export to .evtx…", ja: ".evtx にエクスポート…", pt: "Exportar para .evtx…", zh: "导出为 .evtx…")).value(M_EXPORT).disabled(self.denied()),
            MenuItem::sep(),
        ];
        let clear = MenuItem::new(t!("Очистить журнал…", "Clear log…", ja: "ログを消去…", pt: "Limpar log…", zh: "清除日志…")).value(M_CLEAR);
        v.push(if self.can_clear() { clear.danger() } else { clear.disabled(true) });
        if !self.admin {
            v.push(MenuItem::sep());
            v.push(MenuItem::new(admin_label()).value(M_ADMIN));
        }
        v
    }

    pub fn clear_dialog(&self) -> Dialog {
        let name = logs::title(&self.log);
        let text = format!(
            "{}\n\n{}",
            t!("Сначала сохранится копия. Если сохранить не получится, журнал не очистится.", "A copy is saved first. If saving fails, nothing is cleared.", ja: "最初にコピーを保存します。保存できなかった場合は何も消去されません。", pt: "Uma cópia é salva primeiro. Se não for possível salvá-la, nada é apagado.", zh: "会先保存一份副本。如果保存失败，则不会清除任何内容。"),
            self.copy_file().display()
        );
        let mut d = Dialog::new(tf!("Очистить журнал «{name}»?", "Clear the {name} log?", ja: "「{name}」ログを消去しますか?", pt: "Limpar o log {name}?", zh: "清除“{name}”日志？"), text, &[t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"), t!("Сохранить и очистить", "Save and clear", ja: "保存して消去", pt: "Salvar e limpar", zh: "保存并清除")]).icon(look::TRASH, true);
        d.width = 440.0;
        d
    }

    pub fn menu(&mut self, choice: usize, cx: &mut Cx) {
        match choice {
            M_REFRESH => self.reload(),
            M_ORDER => self.set_order(!self.m.oldest_first),
            M_EXPORT => {
                if let Some(j) = self.jobs.as_ref() {
                    j.export(self.log.clone(), self.copy_file());
                }
            }
            M_CLEAR if self.can_clear() => cx.dialog(TAG_CLEAR, self.clear_dialog()),
            M_ADMIN => self.elevate(cx),
            _ => {}
        }
    }

    /// "Save and clear" of the dialog: the only way to clear.
    pub fn clear_confirmed(&mut self) {
        if let (Some(j), Some(c), true) = (self.jobs.as_ref(), self.log.channel(), self.can_clear()) {
            j.clear(c.to_owned(), self.copy_file());
        }
    }

    pub fn elevate(&mut self, cx: &mut Cx) {
        if self.jobs.is_some() && system::relaunch_as_admin(&self.log) {
            cx.close_window();
        }
    }

    /// What the threads found.
    pub fn take(&mut self, msgs: Vec<Msg>, cx: &mut Cx) {
        for m in msgs {
            self.apply(m, cx);
        }
        self.ask_texts();
    }

    pub fn apply(&mut self, m: Msg, cx: &mut Cx) {
        match m {
            Msg::Logs { windows, others, errors24 } => {
                self.windows = windows;
                self.others = others;
                self.errors24 = errors24;
            }
            Msg::Rows { epoch, rows } if epoch == self.epoch => {
                self.m.phase = Phase::Ready;
                self.m.add(rows);
                if self.m.sel.is_none() && !self.m.shown.is_empty() && self.m.search.is_empty() {
                    self.select(0);
                } else {
                    self.sync_list();
                }
            }
            Msg::Page { epoch, more, err } if epoch == self.epoch => {
                self.reading = false;
                self.m.more = more;
                match err {
                    Some(5) => self.m.phase = Phase::Denied,
                    Some(e) if self.m.rows.is_empty() => self.m.phase = Phase::Failed(e),
                    _ => self.m.phase = Phase::Ready,
                }
            }
            Msg::Counts { epoch, counts } if epoch == self.epoch => self.m.counts = Some(counts),
            Msg::Texts { epoch, texts } if epoch == self.epoch => self.m.set_texts(texts),
            Msg::Detail { epoch, d } if epoch == self.epoch && Some(d.record) == self.m.sel => self.detail = Some(d),
            Msg::Saved(r) => {
                let s = match r {
                    Ok(p) => tf!("Сохранено: {}", "Saved {}", ja: "保存しました: {}", pt: "Salvo: {}", zh: "已保存：{}", name_of(&p)),
                    Err(e) => tf!("Не удалось сохранить: {}", "Could not save: {}", ja: "保存できませんでした: {}", pt: "Não foi possível salvar: {}", zh: "无法保存：{}", evt::reason(e)),
                };
                cx.toast_at(s, None, TOAST_BOTTOM);
            }
            Msg::Cleared(r) => {
                let s = match r {
                    Ok(_) => {
                        self.cleared = true;
                        self.reload();
                        t!("Копия сохранена, журнал очищен", "Copy saved, log cleared", ja: "コピーを保存し、ログを消去しました", pt: "Cópia salva, log limpo", zh: "已保存副本并清除日志").to_owned()
                    }
                    Err(Fail::Save(e)) => tf!("Ничего не очищено: копию не удалось сохранить ({})", "Nothing was cleared: the copy could not be saved ({})", ja: "何も消去していません: コピーを保存できませんでした ({})", pt: "Nada foi apagado: não foi possível salvar a cópia ({})", zh: "未清除任何内容：无法保存副本（{}）", evt::reason(e)),
                    Err(Fail::Check) => t!("Ничего не очищено: сохранённую копию не удалось прочитать", "Nothing was cleared: the saved copy could not be read back", ja: "何も消去していません: 保存したコピーを読み取れませんでした", pt: "Nada foi apagado: não foi possível ler a cópia salva", zh: "未清除任何内容：无法读回已保存的副本").to_owned(),
                    Err(Fail::Clear(e)) => tf!("Копия сохранена, но журнал не очищен: {}", "The copy is saved, but the log was not cleared: {}", ja: "コピーは保存しましたが、ログは消去されませんでした: {}", pt: "A cópia foi salva, mas o log não foi limpo: {}", zh: "副本已保存，但日志未清除：{}", evt::reason(e)),
                };
                cx.toast_at(s, None, TOAST_BOTTOM);
            }
            _ => {} // of an epoch that has passed
        }
    }

    /// Asks for the texts the list needs: the rows about the screen, or every loaded one while a search is typed.
    pub fn ask_texts(&mut self) {
        let Some(j) = self.jobs.as_ref() else { return };
        let (from, n) = if self.m.search.trim().is_empty() {
            // the rows from the top of the view: a row is 56 high, a day's heading 32 more at most
            let top = self.list.scroll.target();
            let view = self.list.scroll.view().max(600.0);
            let (from, last) = ((top / 88.0) as usize, ((top + view) / 56.0) as usize + 2);
            (from, last.saturating_sub(from))
        } else {
            (0, 256)
        };
        let want = self.m.without_text(from, n);
        let items = want.iter().filter_map(|&i| self.m.rows[i].ev.clone().map(|ev| (self.m.rows[i].record, ev, self.m.rows[i].src.clone(), self.m.rows[i].id))).collect();
        j.texts(self.epoch, self.file(), items);
    }

    pub fn handover(&mut self, log: Option<LogId>, filter: Option<String>) {
        if log.is_some() || filter.is_some() {
            self.open_log(log.unwrap_or_else(|| self.log.clone()));
            if filter.is_some() {
                self.filter = filter;
                self.reload();
            }
        }
    }
}

pub fn admin_label() -> &'static str {
    t!("Запустить от имени администратора", "Run as administrator", ja: "管理者として実行", pt: "Executar como administrador", zh: "以管理员身份运行")
}

fn name_of(p: &std::path::Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}
