//! The Task Manager's window: what is on the screen and what a click or a key does. It is an [`App`] of `winrust-ui`: it never sees
//! a window, so `--render`, `--bench`, `--selftest` and the tests run it with none, on a [`Machine`] that touches nothing. How it is
//! drawn is `draw.rs`; the numbers it shows, `data.rs`, `model.rs`, `perfview.rs`; what changes the system, `backend.rs`.
use crate::{
    backend::{MSG_RUN, MSG_START, MSG_TRAY_CMD, MSG_TRAY_SHOW, Machine, TrayItem},
    boost,
    data::*,
    demo::Demo,
    model::*,
    perfview::*,
    store, sys,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use winrust_common::style;
use winrust_ui::{
    anim::now_ms,
    core::App,
    frame::{Button, Cx, Frame, Id, Mods},
    gfx::{Canvas, Rect, Rgba},
    widgets::{
        field,
        field_model::{Ev, TextField},
        list::{ColItem, col_of, row_of},
        list_model::{Col as LCol, Columns, ListState},
        overlay::{Dialog, MenuItem},
        scroll,
        scroll_model::Scroll,
    },
};

mod act;
mod click;
mod events;
mod rundlg;
pub use rundlg::*;

// ---- ids of the window's items (0 and up; the window's own buttons and the overlays are negative)
pub const ID_NAV: Id = 10;
pub const ID_SEARCH: Id = 30;
pub const ID_ACT: Id = 40;
pub const ID_ALERT_SHOW: Id = 50;
pub const ID_ALERT_END: Id = 51;
pub const ID_ALERT_HIDE: Id = 52;
pub const ID_PHEAD: Id = 60;
pub const ID_PERF: Id = 70;
pub const ID_PROC: Id = 100;
pub const ID_SCROLL_USERS: Id = 110;
pub const ID_SCROLL_SPEED: Id = 120;
pub const ID_SCROLL_SET: Id = 130;
pub const ID_SCROLL_INS: Id = 140;
pub const ID_COLS: Id = 150;
pub const ID_CHART: Id = 160;
pub const ID_UMET: Id = 200;
pub const ID_USER: Id = 210;
pub const ID_UEND: Id = 20_000; // "End task" of the Users page's apps: one id each (+ 10 000 for the row's hover), however many apps there are
pub const ID_UBTN: Id = 290;
pub const ID_PROF: Id = 300;
pub const ID_MEM_CLEAR: Id = 310;
pub const ID_MEM_AUTO: Id = 311;
pub const ID_TWEAK: Id = 320;
pub const ID_SETSEG: Id = 400;
pub const ID_SETSW: Id = 410;
pub const ID_SETBTN: Id = 420;
pub const ID_PROW: Id = 10_000;
pub const ID_CHEV: Id = 50_000;
pub const ID_TABLE: Id = 100_000;
/// The switch in row `i` of the startup table is `ID_SWITCH + i`.
pub const ID_SWITCH: Id = 300_000;
/// The column of a table that holds no model cell: the startup table's switches.
pub const SWITCH_COL: usize = 99;
/// A 1 x 1 item in the corner that `--render` clicks to open the menu or the dialog of a state of the design (see `demo`).
pub const ID_DEMO: Id = 9999;

pub const TAG_ROW_MENU: u32 = 1;
pub const TAG_MORE_MENU: u32 = 2;
pub const TAG_END: u32 = 3;
pub const TAG_TRAY: u32 = 4;
pub const TAG_BOOST: u32 = 5;

/// What the pages of the sidebar are, in its order.
pub const NAV_PAGES: [Page; 11] = [Page::Processes, Page::Performance, Page::History, Page::Startup, Page::Users, Page::Details, Page::Services, Page::Boost, Page::Insights, Page::Rules, Page::Settings];

pub const ROW_H: f32 = 40.0;
pub const KID_H: f32 = 36.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UMetric {
    Mem,
    Cpu,
    Disk,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    RunTask,
    EndTask,
    EndTree,
    Efficiency,
    Suspend(bool),
    Prio(u32),
    Affinity(bool),
    OpenDir,
    CopyCmd,
    RuleLower,
    RuleNotify,
    /// "Always use priority": this class for the program of the picked row (the process menu), or for the rule's own program (the rule's menu).
    RulePrio(u32),
    /// "Don't set": the program's priority rule goes.
    RuleNone,
    /// The picked rule on or off.
    RuleToggle,
    RuleDelete,
    /// A row of a menu that is greyed: it is numbered like the others, and it does nothing.
    Nothing,
    SvcStart,
    SvcStop,
    StartEnable,
    StartDisable,
    Export,
    CheckSlow,
    ClearHistory,
    SetTheme(u8),
    ToggleTray,
    ToggleAutostart,
    ToggleEtw,
    ToggleGpuTemp,
    ShowWindow,
    RelaunchAdmin,
    Exit,
    Toggle,
    Go(Page),
}

/// What a button of the head does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HeadAct {
    Do(Act),
    More,
}

/// What waits for a "yes" in a dialog.
#[derive(Clone, Debug)]
pub enum Ask {
    /// End these processes (a group, or a tree).
    End(Act, Vec<u32>),
    /// Switch a thing of the Speed page on.
    Boost(boost::Id),
}

/// "Check again" of the What's slow page, running: the page waits a moment, as the design's does.
#[derive(Clone, Copy, Debug)]
pub struct SlowCheck {
    pub serial: u32,
    /// The frame clock when it was first drawn.
    pub born: Option<u64>,
}

pub struct Toast {
    pub text: String,
    pub dot: Rgba,
    /// The frame clock when it was first drawn.
    pub born: Option<u64>,
    pub serial: u32,
}

/// How long a toast stays (`tm_toast` of the mockup).
pub const TOAST_MS: u64 = 2200;

/// What the Speed page shows of a thing it can switch.
#[derive(Clone, Debug)]
pub struct SpeedItem {
    pub id: boost::Id,
    pub state: boost::State,
}

pub struct Tm {
    pub m: Arc<dyn Machine>,
    pub d: Data,
    /// The made-up extras of a render, a benchmark or a test (memory numbers, the users): `None` for the real thing.
    pub demo: Option<Demo>,
    pub hwnd: isize,
    /// Started with `--tray`: the window waits in the tray.
    pub hidden_start: bool,
    pub page: Page,
    pub rows: Vec<Row>,
    pub sel: Option<String>,
    pub expanded: HashSet<String>,
    pub sorts: HashMap<Page, (usize, bool)>,
    pub search: TextField,
    pub proc_sc: Scroll,
    pub list: ListState,
    pub cols: Columns,
    pub cols_page: Option<Page>,
    pub perf_sel: PerfKind,
    pub u_open: HashSet<String>,
    pub u_metric: UMetric,
    pub u_sc: Scroll,
    pub speed_sc: Scroll,
    pub tw_open: HashSet<usize>,
    pub set_sc: Scroll,
    pub ins_sc: Scroll,
    /// What the What's slow page says, made again with every tick.
    pub slow: crate::slow::Slow,
    /// The cards of that page the user folded or unfolded (0 startup, 1 apps, 2 drivers); the others are open when they are wrong.
    pub slow_open: HashMap<u8, bool>,
    pub slow_chk: Option<SlowCheck>,
    slow_serial: u32,
    /// "Check again" has finished: the banner says "just now" instead of the time.
    pub slow_just: bool,
    /// When the page was looked at (HH:MM).
    pub slow_at: String,
    pub alert_off: HashSet<String>,
    pub toast: Option<Toast>,
    toast_serial: u32,
    /// "Run new task", while it is open (and for the moment it fades).
    pub run: Option<RunDlg>,
    run_serial: u32,
    pub ask: Option<Ask>,
    pub menu_acts: Vec<Act>,
    pub quitting: bool,
    pub speed: Vec<SpeedItem>,
    /// The window's size from the last frame (what a page-sized key step needs).
    pub size: (f32, f32),
    /// Where the buttons of the head stood in the last frame (a menu hangs from one).
    pub head_rects: Vec<Rect>,
    /// The window waits in the tray or is minimized: only the numbers are kept, nothing is drawn.
    pub away: bool,
    /// The row the keys moved to last, that the next frame brings into view.
    pub reveal: Option<usize>,
}

/// The clock as the page says when it looked: `17:02`.
fn clock() -> String {
    let (_, _, _, h, m, _) = sys::local_time();
    format!("{h:02}:{m:02}")
}

pub fn nav_label(p: Page) -> &'static str {
    match p {
        Page::Processes => t!("Процессы", "Processes", ja: "プロセス", pt: "Processos", zh: "进程"),
        Page::Performance => t!("Производительность", "Performance", ja: "パフォーマンス", pt: "Desempenho", zh: "性能"),
        Page::History => t!("Журнал приложений", "App history", ja: "アプリの履歴", pt: "Histórico de apps", zh: "应用历史记录"),
        Page::Startup => t!("Автозагрузка", "Startup apps", ja: "スタートアップ アプリ", pt: "Apps de inicialização", zh: "启动应用"),
        Page::Users => t!("Пользователи", "Users", ja: "ユーザー", pt: "Usuários", zh: "用户"),
        Page::Details => t!("Подробности", "Details", ja: "詳細", pt: "Detalhes", zh: "详细信息"),
        Page::Services => t!("Службы", "Services", ja: "サービス", pt: "Serviços", zh: "服务"),
        Page::Boost => t!("Ускорение", "Speed", ja: "速度", pt: "Velocidade", zh: "速度"),
        Page::Rules => t!("Правила", "Rules", ja: "ルール", pt: "Regras", zh: "规则"),
        Page::Settings => t!("Параметры", "Settings", ja: "設定", pt: "Configurações", zh: "设置"),
        Page::Insights => t!("Что тормозит", "What's slow", ja: "遅い原因", pt: "O que está lento", zh: "什么在变慢"),
    }
}

/// The CSV's file name for the page.
fn page_file(p: Page) -> String {
    nav_label(p).chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect()
}

/// The most a dragged column gets, in logical px.
pub const COL_MAX: f32 = 900.0;

/// The number the settings know a page by.
pub fn page_no(p: Page) -> usize {
    NAV.iter().position(|n| n.0 == p).unwrap_or(0)
}

/// The generic tables of the design: which column of the model each shows, its width (0: what the others leave) and its least.
pub fn table_spec(p: Page) -> &'static [(usize, f32, f32)] {
    match p {
        Page::History => &[(0, 96.0, 70.0), (1, 220.0, 90.0), (2, 220.0, 90.0), (3, 110.0, 80.0), (4, 120.0, 80.0), (5, 0.0, 140.0)],
        Page::Startup => &[(0, 301.0, 160.0), (1, 180.0, 100.0), (3, 120.0, 90.0), (4, 0.0, 140.0), (SWITCH_COL, 52.0, 52.0)],
        Page::Details => &[(0, 200.0, 120.0), (1, 72.0, 50.0), (2, 110.0, 80.0), (3, 64.0, 44.0), (4, 96.0, 70.0), (5, 96.0, 70.0), (6, 84.0, 60.0), (7, 0.0, 140.0)],
        Page::Rules => &[(0, 290.0, 120.0), (1, 0.0, 140.0), (2, 200.0, 120.0), (3, 140.0, 90.0)],
        // the page draws its own header and rows (procpage.rs): only the widths and the grips come from here
        Page::Processes => &[(0, 0.0, 120.0), (1, 104.0, 64.0), (2, 88.0, 64.0), (3, 104.0, 64.0), (4, 96.0, 64.0), (5, 88.0, 64.0), (6, 64.0, 64.0), (7, 124.0, 64.0)],
        _ => &[(0, 160.0, 100.0), (2, 0.0, 140.0), (1, 80.0, 50.0), (3, 120.0, 90.0)],
    }
}

impl Tm {
    #[must_use]
    pub fn new(m: Arc<dyn Machine>, d: Data, demo: Option<Demo>, hidden_start: bool, page: Page) -> Self {
        let mut sorts = HashMap::new();
        sorts.insert(Page::Processes, (d.cfg.sort.min(7), d.cfg.desc));
        let slow = crate::slow::build(&d);
        let mut me = Self {
            m,
            d,
            demo,
            hwnd: 0,
            hidden_start,
            page,
            rows: Vec::new(),
            sel: None,
            expanded: HashSet::new(),
            sorts,
            search: TextField::new(),
            proc_sc: Scroll::default(),
            list: ListState::default(),
            cols: Columns::default(),
            cols_page: None,
            perf_sel: PerfKind::Cpu,
            u_open: HashSet::new(),
            u_metric: UMetric::Mem,
            u_sc: Scroll::default(),
            speed_sc: Scroll::default(),
            tw_open: HashSet::new(),
            set_sc: Scroll::default(),
            ins_sc: Scroll::default(),
            slow,
            slow_open: HashMap::new(),
            slow_chk: None,
            slow_serial: 0,
            slow_just: false,
            slow_at: String::new(),
            alert_off: HashSet::new(),
            toast: None,
            toast_serial: 0,
            run: None,
            run_serial: 0,
            ask: None,
            menu_acts: Vec::new(),
            quitting: false,
            speed: Vec::new(),
            size: (1280.0, 780.0),
            head_rects: Vec::new(),
            away: hidden_start,
            reveal: None,
        };
        me.enter_page();
        me
    }

    pub fn sort_of(&self, p: Page) -> (usize, bool) {
        self.sorts.get(&p).copied().unwrap_or_else(|| default_sort(p))
    }

    /// The pages whose body is a table of `rows`, with a search box.
    pub fn page_has_search(&self) -> bool {
        matches!(self.page, Page::Processes | Page::Details | Page::Services | Page::Startup | Page::History | Page::Rules)
    }

    pub fn is_demo(&self) -> bool {
        self.demo.is_some()
    }

    // ---------------------------------------------------------------------------------------------------------------
    // pages and rows

    /// What a page needs when it is entered: its data read, its rows built, its scrolling and selection fresh.
    fn enter_page(&mut self) {
        match self.page {
            Page::Startup => self.m.load_startup(&mut self.d),
            Page::History => self.m.load_history(&mut self.d),
            Page::Insights => {
                self.m.load_startup(&mut self.d);
                (self.slow_just, self.slow_at) = (false, clock());
            }
            _ => {}
        }
        self.sel = None;
        self.proc_sc = Scroll::default();
        self.list = ListState::default();
        self.cols_page = None;
        self.rebuild();
    }

    pub fn go_page(&mut self, p: Page) {
        if self.page == p {
            return;
        }
        self.page = p;
        self.search.set_text("");
        self.enter_page();
        self.save_settings();
    }

    pub fn rebuild(&mut self) {
        self.slow = crate::slow::build(&self.d);
        if self.page == Page::Boost {
            let admin = self.d.is_admin;
            self.speed = boost::ALL.iter().map(|&id| SpeedItem { id, state: self.m.boost_state(id, admin) }).collect();
        }
        if !self.page_has_search() {
            return;
        }
        self.rows = {
            let ctx = BuildCtx { page: self.page, search: &self.search.text, expanded: &self.expanded, sort: self.sort_of(self.page) };
            build_rows(&self.d, &ctx)
        };
        if let Some(dm) = &self.demo {
            dm.post_rows(self.page, &mut self.rows);
        }
        if let Some(k) = self.sel.clone()
            && !self.rows.iter().any(|r| r.key == k)
        {
            self.sel = None;
        }
    }

    pub fn row_index(&self, key: &str) -> Option<usize> {
        self.rows.iter().position(|r| r.key == key)
    }

    pub fn selected_row(&self) -> Option<&Row> {
        self.sel.as_ref().and_then(|k| self.rows.iter().find(|r| &r.key == k))
    }

    /// The rule the picked row of the Rules page is.
    pub fn selected_rule(&self) -> Option<&store::Rule> {
        if self.page != Page::Rules {
            return None;
        }
        self.selected_row().and_then(|r| r.key.parse::<usize>().ok()).and_then(|i| self.d.rules.get(i))
    }

    fn toggle_expand(&mut self, key: &str) {
        if !self.expanded.remove(key) {
            self.expanded.insert(key.to_string());
        }
        self.rebuild();
    }

    /// The columns of a generic table: the design's widths with the model's titles; one column takes what the rest leave.
    pub fn table_cols(&mut self, p: Page) -> &Columns {
        if self.cols_page != Some(p) {
            let mc = columns(p);
            let spec = table_spec(p);
            let cols: Vec<LCol> = spec.iter().map(|&(mi, w, min)| LCol { title: mc.get(mi).map_or(String::new(), |c| c.title.to_string()), w, min: min.min(mc.get(mi).map_or(min, |c| c.w as f32)), align_right: mc.get(mi).is_some_and(|c| c.align == Align::Right) }).collect();
            let flex = cols.iter().position(|c| c.w == 0.0).unwrap_or(0);
            let mut c = Columns::new(cols);
            (c.flex, c.max_w) = (flex, COL_MAX);
            // the widths the user dragged; a list of another length is of other columns: the design's stay
            if let Some(ws) = self.d.cfg.colw.get(&page_no(p)).filter(|ws| ws.len() == c.cols.len()) {
                for (k, (col, w)) in c.cols.iter_mut().zip(ws).enumerate() {
                    if k != flex {
                        col.w = w.clamp(col.min, COL_MAX);
                    }
                }
            }
            let (ci, desc) = self.sort_of(p);
            c.sort = spec.iter().position(|s| s.0 == ci && ci != SWITCH_COL).map(|k| (k, !desc));
            self.cols = c;
            self.cols_page = Some(p);
        }
        &self.cols
    }

    /// A drag of a column's border ended: the page's widths go into the settings (0 for the column that takes what is left).
    pub(super) fn keep_widths(&mut self) {
        let Some(p) = self.cols_page else { return };
        let flex = self.cols.flex;
        let ws: Vec<f32> = self.cols.cols.iter().enumerate().map(|(k, c)| if k == flex { 0.0 } else { c.w }).collect();
        self.d.cfg.colw.insert(page_no(p), ws);
        self.save_settings();
    }

    // ---------------------------------------------------------------------------------------------------------------
    // the clock

    pub fn hidden(&self) -> bool {
        self.m.window_hidden(self.hwnd)
    }

    /// One tick of the numbers (the window's, and the tray's every 5 s).
    pub fn tick(&mut self) {
        self.d.want_gpu_temp = self.page == Page::Performance && matches!(self.perf_sel, PerfKind::Gpu(_));
        let mut notes = self.m.refresh(&mut self.d);
        notes.extend(self.m.boost_done());
        if !notes.is_empty() {
            let msg = notes.join("; ");
            self.say(&msg, crate::look::DOT_OK);
            if self.away {
                self.m.tray_balloon(&msg);
            }
        }
        if self.away {
            return; // the table and the page lists wait until the window is shown
        }
        let ticks = self.d.ticks;
        if matches!(self.page, Page::Startup | Page::Insights) && ticks.is_multiple_of(10) {
            self.m.load_startup(&mut self.d);
        }
        if self.page == Page::History && ticks.is_multiple_of(30) {
            self.m.load_history(&mut self.d);
        }
        self.rebuild();
    }

    /// "Check again": the startup entries are read again and the page waits a moment.
    pub fn slow_check(&mut self) {
        if self.slow_chk.is_some() {
            return;
        }
        self.slow_serial += 1;
        self.slow_chk = Some(SlowCheck { serial: self.slow_serial, born: None });
        self.slow_just = false;
        self.slow_at = clock();
        self.m.load_startup(&mut self.d);
        self.rebuild();
    }

    pub fn say(&mut self, text: &str, dot: Rgba) {
        self.toast_serial += 1;
        self.toast = Some(Toast { text: text.to_string(), dot, born: None, serial: self.toast_serial });
    }

    // ---------------------------------------------------------------------------------------------------------------
    // settings, theme, the tray

    pub fn save_settings(&mut self) {
        let d = &mut self.d;
        d.cfg.view = page_no(self.page);
        let (sc, sd) = self.sorts.get(&Page::Processes).copied().unwrap_or((2, true));
        d.cfg.sort = sc;
        d.cfg.desc = sd;
        d.cfg.rules = d.rules.clone();
        d.cfg.etw = d.etw.is_some();
        self.m.save_settings(&d.cfg);
    }

    /// The colours the user chose: Light and Dark are theirs, "System" is Windows' (the host follows it).
    pub fn apply_theme(&self) {
        match self.d.cfg.theme {
            0 => {
                style::set_light(true);
            }
            1 => {
                style::set_light(false);
            }
            _ => {}
        }
    }

    pub fn tray_items(&self) -> Vec<TrayItem> {
        let d = &self.d;
        let mut v = vec![
            TrayItem::new(t!("Показать окно", "Show window", ja: "ウィンドウを表示", pt: "Mostrar janela", zh: "显示窗口"), 1, false),
            TrayItem::sep(),
            TrayItem::new(t!("Закрытие окна сворачивает в трей", "Closing the window minimizes to tray", ja: "ウィンドウを閉じるとトレイに最小化", pt: "Fechar a janela minimiza para a bandeja", zh: "关闭窗口时最小化到托盘"), 2, d.cfg.to_tray),
            TrayItem::new(t!("Запускать при входе в Windows", "Start with Windows", ja: "Windows と同時に起動", pt: "Iniciar com o Windows", zh: "随 Windows 启动"), 3, self.m.self_autostart()),
            TrayItem::new(t!("Сеть по процессам (ETW, администратор)", "Per-process network (ETW, administrator)", ja: "プロセスごとのネットワーク (ETW、管理者)", pt: "Rede por processo (ETW, administrador)", zh: "按进程统计网络（ETW，管理员）"), 4, d.etw.is_some()),
            TrayItem::sep(),
        ];
        if !d.is_admin {
            v.push(TrayItem::new(t!("Перезапустить от имени администратора", "Restart as administrator", ja: "管理者として再起動", pt: "Reiniciar como administrador", zh: "以管理员身份重启"), 5, false));
        }
        v.push(TrayItem::new(t!("Выход", "Exit", ja: "終了", pt: "Sair", zh: "退出"), 6, false));
        v
    }

    fn refresh_tray_menu(&self) {
        self.m.tray_menu(self.tray_items());
    }

    /// The window comes back from the tray (a click on the icon, or Show in its menu).
    fn show_window(&mut self, cx: &mut Cx) {
        self.m.show_window(self.hwnd);
        self.away = false;
        self.tick();
        cx.invalidate();
        cx.wake_in(1000);
    }

    /// Hides the window and keeps running: history and rules go on.
    fn hide_to_tray(&mut self) {
        self.save_settings();
        self.away = true;
        self.m.hide_window(self.hwnd);
    }

    // ---------------------------------------------------------------------------------------------------------------
    // selection and keys of the tables

    /// Selects row `i` and asks for it to be brought into view.
    pub fn select_at(&mut self, i: usize) {
        if let Some(r) = self.rows.get(i) {
            self.sel = Some(r.key.clone());
            self.list.cursor = Some(i);
            self.reveal = Some(i);
        }
    }

    fn move_sel(&mut self, vk: u32) -> bool {
        let n = self.rows.len();
        if n == 0 || !self.page_has_search() {
            return false;
        }
        let cur = self.sel.as_deref().and_then(|k| self.row_index(k));
        let step = (((self.size.1 - 200.0) / ROW_H) as usize).max(1);
        let to = match vk {
            0x28 => cur.map_or(0, |c| (c + 1).min(n - 1)),
            0x26 => cur.map_or(0, |c| c.saturating_sub(1)),
            0x22 => cur.map_or(0, |c| (c + step).min(n - 1)),
            0x21 => cur.map_or(0, |c| c.saturating_sub(step)),
            0x24 => 0,
            0x23 => n - 1,
            _ => return false,
        };
        self.select_at(to);
        true
    }

    fn on_search_edited(&mut self) {
        self.proc_sc = Scroll::default();
        self.list.scroll = Scroll::default();
        self.rebuild();
    }

    /// What `Delete` means on this page.
    fn delete_key(&mut self, cx: &mut Cx) -> bool {
        match self.page {
            Page::Processes | Page::Details => self.do_act(Act::EndTask, cx),
            Page::Rules => self.do_act(Act::RuleDelete, cx),
            _ => return false,
        }
        true
    }

    /// The buttons of the head of this page: what each does, its label, its icon, whether it can be pressed.
    pub fn head_actions(&self) -> Vec<(HeadAct, &'static str, &'static str, bool)> {
        let has = self.sel.is_some();
        let run = (HeadAct::Do(Act::RunTask), t!("Запустить новую задачу", "Run new task", ja: "新しいタスクの実行", pt: "Executar nova tarefa", zh: "运行新任务"), crate::look::I_PLUS, true);
        let end = (HeadAct::Do(Act::EndTask), t!("Снять задачу", "End task", ja: "タスクの終了", pt: "Finalizar tarefa", zh: "结束任务"), crate::look::I_END, has);
        let more = (HeadAct::More, "", crate::look::I_MORE, true);
        let running = t!("Выполняется", "Running", ja: "実行中", pt: "Em execução", zh: "正在运行");
        let svc_running = self.selected_row().is_some_and(|r| r.cells.get(3).is_some_and(|c| c == running));
        match self.page {
            Page::Processes => vec![run, end, (HeadAct::Do(Act::Efficiency), t!("Режим эффективности", "Efficiency mode", ja: "効率モード", pt: "Modo de eficiência", zh: "能效模式"), crate::look::I_LEAF, has), more],
            Page::Details => vec![run, end, more],
            Page::Services => vec![
                (HeadAct::Do(Act::SvcStart), t!("Запустить", "Start", ja: "開始", pt: "Iniciar", zh: "启动"), crate::look::I_START, has && !svc_running),
                (HeadAct::Do(Act::SvcStop), t!("Остановить", "Stop", ja: "停止", pt: "Parar", zh: "停止"), crate::look::I_STOP, has && svc_running),
                more,
            ],
            Page::Startup | Page::Users => vec![more],
            Page::Insights => vec![(HeadAct::Do(Act::CheckSlow), if self.slow_chk.is_some() { t!("Проверяем…", "Checking\u{2026}", ja: "確認中…", pt: "Verificando…", zh: "检查中…") } else { t!("Проверить снова", "Check again", ja: "もう一度確認", pt: "Verificar de novo", zh: "重新检查") }, crate::look::I_TW_UPD, self.slow_chk.is_none())],
            Page::History => vec![(HeadAct::Do(Act::ClearHistory), t!("Удалить историю использования", "Delete usage history", ja: "使用履歴を削除", pt: "Excluir histórico de uso", zh: "删除使用历史记录"), crate::look::I_TRASH, !self.d.hist.is_empty()), more],
            Page::Rules => vec![(HeadAct::Do(Act::RuleToggle), if self.selected_rule().is_some_and(|r| !r.enabled) { t!("Включить", "Turn on", ja: "オンにする", pt: "Ligar", zh: "开启") } else { t!("Выключить", "Turn off", ja: "オフにする", pt: "Desligar", zh: "关闭") }, crate::look::I_POWER, has), (HeadAct::Do(Act::RuleDelete), t!("Удалить правило", "Delete rule", ja: "ルールを削除", pt: "Excluir regra", zh: "删除规则"), crate::look::I_TRASH, has), more],
            _ => vec![],
        }
    }

    fn head_button(&mut self, k: usize, cx: &mut Cx) {
        let acts = self.head_actions();
        let Some(&(a, _, _, enabled)) = acts.get(k) else { return };
        match a {
            HeadAct::Do(act) if !enabled => {
                let _ = act;
                self.say(t!("Сначала выберите строку в списке", "Select a row in the list first", ja: "先にリストで行を選択してください", pt: "Selecione primeiro uma linha na lista", zh: "请先在列表中选择一行"), crate::look::DOT_WARN);
            }
            HeadAct::Do(act) => self.do_act(act, cx),
            HeadAct::More => {
                let items = self.more_menu();
                let b = self.head_rects.get(k).copied().unwrap_or(Rect::new(self.size.0 - 200.0, 15.0, 34.0, 34.0));
                // the menu's right edge is the button's (the mockup: `x = right - 268`)
                cx.menu(TAG_MORE_MENU, items, Rect::new(b.x + b.w - 232.0, b.y, 1.0, b.h + 2.0));
            }
        }
    }

    // ---------------------------------------------------------------------------------------------------------------
    // the alert of a high-risk process

    /// The pid of the process the banner is about: the first one rated High that was not dismissed.
    pub fn alert_key(&self) -> Option<u32> {
        if self.page != Page::Processes {
            return None;
        }
        self.d.procs.iter().filter(|p| p.reasons.iter().map(|r| r.sev).max().unwrap_or(0) >= 3).find(|p| !self.alert_off.contains(&p.name.to_lowercase())).map(|p| p.pid)
    }

    pub fn alert_name(&self, pid: u32) -> String {
        self.d.procs.iter().find(|p| p.pid == pid).map(|p| p.name.to_lowercase()).unwrap_or_default()
    }

    pub fn perf_list(&self) -> Vec<PerfItem<'_>> {
        match &self.demo {
            Some(_) => crate::demo::perf_items(&self.d),
            None => perf_items(&self.d),
        }
    }

    pub fn users(&self) -> Vec<crate::draw::UserM> {
        match &self.demo {
            Some(dm) => dm.users.clone(),
            None => crate::draw::users_of(&self.d),
        }
    }
}

/// pid + all of its descendants (by the table pid -> parent).
pub fn descendants(parent_of: &HashMap<u32, u32>, roots: &[u32]) -> Vec<u32> {
    let mut out: Vec<u32> = roots.to_vec();
    let mut i = 0;
    while i < out.len() {
        let cur = out[i];
        for (&pid, &par) in parent_of {
            if par == cur && !out.contains(&pid) {
                out.push(pid);
            }
        }
        i += 1;
    }
    out
}
