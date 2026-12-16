//! What a click on an item of the window is: the head's buttons, the tables, and the items of each page.
use super::*;

impl Tm {
    // ---------------------------------------------------------------------------------------------------------------
    // what a click on an item is

    pub(super) fn on_click(&mut self, id: Id, b: Button, x: f32, y: f32, cx: &mut Cx) {
        if (ID_NAV..ID_NAV + NAV_PAGES.len() as Id).contains(&id) {
            return self.go_page(NAV_PAGES[(id - ID_NAV) as usize]);
        }
        match id {
            ID_DEMO => {
                match self.demo.as_ref().map(|d| d.hook) {
                    Some(crate::demo::Hook::ProcessMenu) => {
                        // where the design puts it: (520, 300) of its stage, the window standing 40 in from its edge
                        let items = self.row_menu();
                        cx.menu(TAG_ROW_MENU, items, Rect::new(480.0, 260.0, 1.0, 0.0));
                    }
                    Some(crate::demo::Hook::Menu) => {
                        // where the design puts them: a process's at (520, 200) of its stage, a rule's under the head's right end
                        let items = self.row_menu();
                        let at = if self.page == Page::Rules { Rect::new(488.0, 66.0, 1.0, 0.0) } else { Rect::new(480.0, 160.0, 1.0, 0.0) };
                        cx.menu(TAG_ROW_MENU, items, at);
                    }
                    Some(crate::demo::Hook::EndTree) => self.do_act(Act::EndTree, cx),
                    Some(crate::demo::Hook::CloseAsk) => {
                        self.close(cx);
                    }
                    _ => {}
                }
                return;
            }
            ID_SEARCH => return,
            ID_ALERT_SHOW => {
                let pid = self.alert_key();
                self.sorts.insert(Page::Processes, (7, true));
                self.rebuild();
                if let Some(i) = pid.and_then(|p| self.rows.iter().position(|r| r.pids.contains(&p))) {
                    self.select_at(i);
                }
                return;
            }
            ID_ALERT_END => {
                if let Some(pid) = self.alert_key() {
                    if let Some(i) = self.rows.iter().position(|r| r.pids.contains(&pid)) {
                        self.select_at(i);
                    }
                    self.do_act(Act::EndTask, cx);
                }
                return;
            }
            ID_ALERT_HIDE => {
                if let Some(pid) = self.alert_key() {
                    let name = self.alert_name(pid);
                    self.alert_off.insert(name);
                }
                return;
            }
            _ => {}
        }
        if (ID_ACT..ID_ACT + 8).contains(&id) {
            return self.head_button((id - ID_ACT) as usize, cx);
        }
        match self.page {
            Page::Processes => self.click_processes(id, b, x, y, cx),
            Page::Performance => {
                if (ID_PERF..ID_PERF + 32).contains(&id) {
                    let kinds: Vec<PerfKind> = self.perf_list().iter().map(|i| i.kind).collect();
                    if let Some(&k) = kinds.get((id - ID_PERF) as usize) {
                        self.perf_sel = k;
                        self.d.want_gpu_temp = matches!(k, PerfKind::Gpu(_)); // the temperature at once, not at the next tick
                    }
                }
            }
            Page::Users => self.click_users(id, cx),
            Page::Boost => self.click_speed(id, cx),
            Page::Settings => self.click_settings(id, cx),
            Page::Insights => self.click_slow(id, cx),
            _ => self.click_table(id, b, x, y, cx),
        }
    }

    fn click_table(&mut self, id: Id, b: Button, x: f32, y: f32, cx: &mut Cx) {
        if let Some(ColItem::Title(k)) = col_of(ID_COLS, id) {
            let model = table_spec(self.page).get(k).map_or(0, |s| s.0);
            if model == SWITCH_COL {
                return;
            }
            let cur = self.sort_of(self.page);
            let numeric = columns(self.page).get(model).is_some_and(|c| c.align == Align::Right);
            let ns = if cur.0 == model { (model, !cur.1) } else { (model, numeric) };
            self.sorts.insert(self.page, ns);
            self.cols_page = None;
            self.rebuild();
            return;
        }
        if (ID_SWITCH..ID_SWITCH + 10_000).contains(&id) {
            let i = (id - ID_SWITCH) as usize;
            self.select_at(i);
            let on = self.rows.get(i).is_some_and(|r| self.d.startup.iter().find(|s| s.key() == r.key).is_some_and(|s| s.enabled));
            return self.do_act(if on { Act::StartDisable } else { Act::StartEnable }, cx);
        }
        if let Some(i) = row_of(ID_TABLE, id).filter(|&i| i < self.rows.len()) {
            self.select_at(i);
            if b == Button::Right {
                let items = self.row_menu();
                cx.menu(TAG_ROW_MENU, items, Rect::new(x, y, 1.0, 0.0));
            }
        }
    }

    fn click_processes(&mut self, id: Id, b: Button, x: f32, y: f32, cx: &mut Cx) {
        if (ID_PHEAD..ID_PHEAD + 8).contains(&id) {
            let col = (id - ID_PHEAD) as usize;
            if col == 1 || col == 5 {
                return; // the status is not a measure, and the network one needs rights the page cannot give itself
            }
            let cur = self.sort_of(Page::Processes);
            let ns = if cur.0 == col { (col, !cur.1) } else { (col, col != 0) };
            self.sorts.insert(Page::Processes, ns);
            self.rebuild();
            return self.save_settings();
        }
        if (ID_CHEV..ID_CHEV + 100_000).contains(&id) {
            if let Some(k) = self.rows.get((id - ID_CHEV) as usize).map(|r| r.key.clone()) {
                self.toggle_expand(&k);
            }
            return;
        }
        // a row, or the pill of what is wrong with it (named on top of the row so that its hint shows)
        let row = if (ID_PROW..ID_PROW + 20_000).contains(&id) {
            Some((id - ID_PROW) as usize)
        } else {
            (ID_PROW + 20_000..ID_PROW + 40_000).contains(&id).then(|| (id - ID_PROW - 20_000) as usize)
        };
        if let Some(i) = row {
            if i >= self.rows.len() {
                return;
            }
            self.select_at(i);
            if b == Button::Right {
                let items = self.row_menu();
                cx.menu(TAG_ROW_MENU, items, Rect::new(x, y, 1.0, 0.0));
            } else if let Some(r) = self.selected_row().filter(|r| r.sev > 0) {
                // the mockup says what is wrong with a process the moment it is picked
                let text = format!("{}: {}", r.cells.first().cloned().unwrap_or_default(), crate::draw::tip_line(&r.tip));
                let dot = if r.sev >= 3 { crate::look::DOT_BAD } else { crate::look::DOT_WARN };
                self.say(&text, dot);
            }
        }
    }

    fn click_users(&mut self, id: Id, cx: &mut Cx) {
        if (ID_UMET..ID_UMET + 3).contains(&id) {
            self.u_metric = [UMetric::Mem, UMetric::Cpu, UMetric::Disk][(id - ID_UMET) as usize];
            return;
        }
        let users = self.users();
        if (ID_USER..ID_USER + 20).contains(&id) {
            if let Some(u) = users.get((id - ID_USER) as usize)
                && !self.u_open.remove(&u.key)
            {
                self.u_open.insert(u.key.clone());
            }
            return;
        }
        if (ID_UBTN..ID_UBTN + 40).contains(&id) {
            // signing someone out or messaging them is not something this program does (yet)
            return self.say(t!("Это пока недоступно", "This is not available yet", ja: "この機能はまだ利用できません", pt: "Isso ainda não está disponível", zh: "此功能暂不可用"), crate::look::DOT_WARN);
        }
        if (ID_UEND..ID_UEND + 10_000).contains(&id) {
            let k = (id - ID_UEND) as usize;
            // the order of the drawn rows: the apps of each open user sorted by the chosen metric
            let metric = self.u_metric;
            let pids: Vec<u32> = users.iter().filter(|u| self.u_open.contains(&u.key)).flat_map(|u| crate::draw::sorted_apps(u, metric)).nth(k).map(|a| a.pids.clone()).unwrap_or_default();
            if pids.is_empty() {
                return;
            }
            let name = self.d.procs.iter().find(|p| pids.contains(&p.pid)).map(|p| p.name.clone()).unwrap_or_default();
            let row = Row { pids, cells: vec![name], ..Row::default() };
            self.act_process(&row, Act::EndTask, cx);
        }
    }

    fn click_slow(&mut self, id: Id, cx: &mut Cx) {
        use crate::draw::slowpage::{ID_SLOW, ID_SLOW_ADMIN, ID_SLOW_ALL, ID_SLOW_DEL, ID_SLOW_END};
        if (ID_SLOW..ID_SLOW + 3).contains(&id) {
            let k = (id - ID_SLOW) as usize;
            let bad = [self.slow.boot.bad, self.slow.apps.bad, self.slow.drivers.bad][k];
            let now = self.slow_open.get(&(k as u8)).copied().unwrap_or(bad);
            self.slow_open.insert(k as u8, !now);
        } else if (ID_SLOW_DEL..ID_SLOW_DEL + 8).contains(&id) {
            // the startup entry behind a row: off, or on again (the Startup page's own action)
            if let Some(d) = self.slow.boot.delays.get((id - ID_SLOW_DEL) as usize).filter(|d| d.can) {
                let row = Row { key: d.key.clone(), ..Row::default() };
                self.act_startup(&row, if d.on { Act::StartDisable } else { Act::StartEnable });
            }
        } else if id == ID_SLOW_ALL {
            self.go_page(Page::Startup);
        } else if id == ID_SLOW_ADMIN {
            self.do_act(Act::RelaunchAdmin, cx);
        } else if (ID_SLOW_END..ID_SLOW_END + 8).contains(&id)
            && let Some(r) = self.slow.apps.rows.get((id - ID_SLOW_END) as usize)
        {
            let row = Row { pids: r.pids.clone(), cells: vec![r.name.clone()], ..Row::default() };
            self.act_process(&row, Act::EndTask, cx);
        }
    }

    fn click_speed(&mut self, id: Id, cx: &mut Cx) {
        use boost::Id as B;
        if (ID_PROF..ID_PROF + 3).contains(&id) {
            let pick = (id - ID_PROF) as usize;
            let (game, work) = (self.boost_on(B::Game), self.boost_on(B::Work));
            let cur = if game { 1 } else if work { 2 } else { 0 };
            if pick == cur {
                return;
            }
            match pick {
                0 => {
                    if game {
                        self.run_boost(B::Game, false);
                    }
                    if work {
                        self.run_boost(B::Work, false);
                    }
                    self.say(t!("Профиль выключен · всё запущено снова", "Profile off · everything was started again", ja: "プロファイルをオフにしました · すべて再開しました", pt: "Perfil desligado · tudo foi iniciado de novo", zh: "配置已关闭 · 一切已重新启动"), crate::look::DOT_OK);
                }
                1 => self.boost_set(B::Game, true, cx),
                _ => self.boost_set(B::Work, true, cx),
            }
            return;
        }
        match id {
            ID_MEM_CLEAR => self.boost_set(B::MemNow, true, cx),
            ID_MEM_AUTO => {
                let on = !self.boost_on(B::MemAuto);
                self.boost_set(B::MemAuto, on, cx);
            }
            _ if (ID_TWEAK..ID_TWEAK + 20).contains(&id) => {
                let k = (id - ID_TWEAK) as usize;
                if k.is_multiple_of(2) {
                    let i = k / 2;
                    if !self.tw_open.remove(&i) {
                        self.tw_open.insert(i);
                    }
                } else if let Some(t) = crate::draw::TWEAKS.get(k / 2) {
                    let (id, on) = (t.id, !self.boost_on(t.id));
                    self.boost_set(id, on, cx);
                }
            }
            _ => {}
        }
    }

    fn click_settings(&mut self, id: Id, cx: &mut Cx) {
        if (ID_SETSEG..ID_SETSEG + 3).contains(&id) {
            return self.do_act(Act::SetTheme([0, 1, 2][(id - ID_SETSEG) as usize]), cx);
        }
        match id {
            i if i == ID_SETSW + 1 => self.do_act(Act::ToggleTray, cx),
            i if i == ID_SETSW + 2 => self.do_act(Act::ToggleAutostart, cx),
            i if i == ID_SETSW + 3 => self.do_act(Act::ToggleEtw, cx),
            i if i == ID_SETSW + 4 => self.do_act(Act::ToggleGpuTemp, cx),
            ID_SETBTN => self.do_act(Act::RelaunchAdmin, cx),
            _ => {}
        }
    }
}
