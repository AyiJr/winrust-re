//! The pages that are one table (Details, Services, Startup, Rules, History): the note above it, its rows and their cells.
use super::*;

impl Tm {
    // -----------------------------------------------------------------------------------------------------------------
    // the generic tables

    pub(super) fn page_table(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, body: Rect) {
        let note = match self.page {
            Page::History => t!("Сегодня · одна строка в минуту, в том числе когда диспетчер в трее", "Today · one row a minute, also while Task Manager sits in the tray", ja: "今日 · 1 分に 1 行。タスク マネージャーがトレイにある間も記録されます", pt: "Hoje · uma linha por minuto, também com o Gerenciador na bandeja", zh: "今天 · 每分钟一行，任务管理器在托盘中时也会记录"),
            Page::Startup => t!("Пожалуйста, отключите то, что не нужно сразу после входа", "Turn off what you don’t need right after sign-in", ja: "サインイン直後に不要なものはオフにしましょう", pt: "Desative o que você não precisa logo após entrar", zh: "关闭登录后不需要的项目"),
            Page::Rules => t!("Правила работают, пока диспетчер в трее. Добавьте правило из контекстного меню процесса.", "Rules keep working while Task Manager is in the tray. Add one from a process’s right-click menu.", ja: "ルールはタスク マネージャーがトレイにある間も動作します。プロセスの右クリック メニューから追加できます。", pt: "As regras continuam funcionando com o Gerenciador na bandeja. Adicione uma pelo menu de contexto de um processo.", zh: "任务管理器在托盘中时规则仍会生效。请从进程的右键菜单添加。"),
            _ => "",
        };
        let mut y = body.y;
        if !note.is_empty() {
            c.text_fit(note, Rect::new(body.x + 24.0, y, body.w - 48.0, 18.0), F13, T3, Align::Start);
            y += 18.0 + 8.0;
        }
        let area = Rect::new(body.x, y, body.w, body.y + body.h - y);
        let page = self.page;
        self.table_cols(page);
        self.cols.room = area.w - 44.0;
        let head = Rect::new(area.x, area.y, area.w, 36.0);
        header(c, f, ID_COLS, head, &self.cols, 22.0);
        let list = Rect::new(area.x, area.y + 37.0, area.w, area.h - 37.0);
        let lay = self.cols.layout(area.w - 44.0);
        let n = self.rows.len();
        let look = ListLook { gap: 2.0, radius: 10.0, inset: 10.0, top: 6.0, bottom: 6.0 };
        let mut st = std::mem::take(&mut self.list);
        let sel = self.sel.clone();
        list_with(c, f, ID_TABLE, list, &mut st, n, 40.0, &look, |c, f, i, rr, _rs| {
            let row = &self.rows[i];
            let selected = sel.as_deref() == Some(row.key.as_str());
            let t = f.tween(ID_TABLE + 2 + i as Id, 7, f32::from(selected), 140, EASE);
            if t > 0.0 {
                c.fill(rr, 10.0, accent().alpha(0.12 * t));
                c.ring(rr, 10.0, 1.0, accent().alpha(0.45 * t));
            }
            self.draw_table_row(c, f, i, row, rr, &lay);
        });
        self.list = st;
        if n == 0 {
            let msg = match page {
                Page::History if self.d.hist.is_empty() && self.search.text.is_empty() => t!("История использования пуста", "Usage history is empty", ja: "使用履歴は空です", pt: "O histórico de uso está vazio", zh: "使用历史记录为空").to_string(),
                Page::Rules if self.d.rules.is_empty() && self.search.text.is_empty() => t!("Правил пока нет. Добавьте правило из контекстного меню процесса.", "No rules yet. Add one from a process’s right-click menu.", ja: "ルールはまだありません。プロセスの右クリック メニューから追加できます。", pt: "Nenhuma regra ainda. Adicione uma pelo menu de contexto de um processo.", zh: "还没有规则。请从进程的右键菜单添加。").to_string(),
                _ => tf!("Ничего не найдено по запросу «{}»", "Nothing matches “{}”", ja: "「{}」に一致するものはありません", pt: "Nada corresponde a “{}”", zh: "没有与“{}”匹配的内容", self.search.text),
            };
            c.text(&msg, Rect::new(list.x, list.y + 6.0, list.w, 120.0), F13, T3, Align::Center);
        }
    }

    fn draw_table_row(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, i: usize, row: &Row, rr: Rect, lay: &[(f32, f32)]) {
        let spec = table_spec(self.page);
        let cy = rr.cy();
        // a rule that is off is dimmed whole; its Action pill says "Off"
        let rule = if self.page == Page::Rules { row.key.parse::<usize>().ok().and_then(|i| self.d.rules.get(i)) } else { None };
        let off = rule.is_some_and(|r| !r.enabled);
        for (k, ((x, w), &(mi, _, _))) in lay.iter().zip(spec.iter()).enumerate() {
            let cell = Rect::new(rr.x + 12.0 + x, rr.y, *w, rr.h);
            let inner = Rect::new(cell.x + 8.0, cell.y, (cell.w - 16.0).max(0.0), cell.h);
            if mi == SWITCH_COL {
                let on = self.d.startup.iter().find(|s| s.key() == row.key).is_some_and(|s| s.enabled);
                switch(c, f, ID_SWITCH + i as Id, cell.x + cell.w - 8.0 - 36.0, cy, on);
                continue;
            }
            let text = row.cells.get(mi).map_or("", String::as_str);
            let right = self.cols.cols.get(k).is_some_and(|c| c.align_right);
            match (self.page, mi) {
                (Page::Details, 0) | (Page::Startup, 0) => {
                    let ic = self.app_icon_rect(inner, cy);
                    self.app_icon(c, row.icon_path.as_deref(), ic);
                    c.text_fit(text, Rect::new(inner.x + 30.0, inner.y, (inner.w - 30.0).max(0.0), inner.h), F13M, T1, Align::Start);
                }
                (Page::History, 5) => {
                    let ic = self.app_icon_rect(inner, cy);
                    let path = self.icon_named(text);
                    self.app_icon(c, path.as_deref(), ic);
                    c.text_fit(text, Rect::new(inner.x + 30.0, inner.y, (inner.w - 30.0).max(0.0), inner.h), F13M, T1, Align::Start);
                }
                (Page::History, 1) | (Page::History, 2) => {
                    // a bar and the figure: 4 px, the share filled
                    let v: f32 = text.trim().parse().unwrap_or(0.0);
                    let bar_c = if mi == 1 { if v > 40.0 { look::NET_C } else { accent() } } else { look::MEM_C };
                    let tw = 56.0;
                    let bar = Rect::new(inner.x, cy - 2.0, (inner.w - tw - 8.0).max(0.0), 4.0);
                    c.fill(bar, 2.0, ink(0.08));
                    c.fill(Rect::new(bar.x, bar.y, bar.w * (v / 100.0).clamp(0.0, 1.0), 4.0), 2.0, bar_c);
                    c.text(&format!("{text}%"), Rect::new(inner.x + inner.w - tw, rr.y, tw, rr.h), num(), T1, Align::End);
                }
                (Page::History, 0) => {
                    c.text_fit(&hist_time(text), Rect::new(inner.x, inner.y, inner.w, inner.h), F12.tabular(), T1, Align::Start);
                }
                (Page::History, 3) | (Page::History, 4) => {
                    c.text_fit(text, inner, num(), T1, Align::End);
                }
                (Page::Startup, 4) | (Page::Details, 7) => {
                    c.text_fit(text, inner, F12.tabular(), T3, Align::Start);
                }
                (Page::Startup, 3) => {
                    // the cost of the entry: amber from 1.5 s on; "Off" for a disabled one
                    let on = self.d.startup.iter().find(|s| s.key() == row.key).is_some_and(|s| s.enabled);
                    let secs: f32 = text.trim_start_matches('+').split_whitespace().next().unwrap_or("").replace(',', ".").parse().unwrap_or(0.0);
                    let (txt, colr) = if !on { (t!("Выкл.", "Off", ja: "オフ", pt: "Desl.", zh: "关"), T3) } else if secs >= 1.5 { (text, look::AMBER) } else { (text, if secs < 1.0 { T3 } else { T1 }) };
                    c.text_fit(txt, inner, if colr == look::AMBER { F13M.tabular() } else { num() }, colr, Align::End);
                }
                (Page::Details, 1) | (Page::Services, 1) => {
                    c.text_fit(text, inner, F12.tabular(), T2, Align::End);
                }
                (Page::Details, 2) | (Page::Services, 3) => {
                    let on = text == t!("Выполняется", "Running", ja: "実行中", pt: "Em execução", zh: "正在运行");
                    let (bg, fg) = if on { (look::green_soft(), look::GREEN) } else { (ink(0.06), T3) };
                    if !text.is_empty() {
                        pill(c, inner.x, cy, text, bg, fg, None, true);
                    }
                }
                (Page::Rules, 2) => {
                    // green: a rule that is on and changes a priority; grey: one that only tells, and any that is off
                    let green = rule.is_some_and(|r| r.enabled && r.act != crate::store::RuleAct::Notify);
                    pill(c, inner.x, cy, text, if green { look::green_soft() } else { ink(0.06) }, if green { look::GREEN } else { T3 }, None, true);
                }
                (Page::Rules, 0) | (Page::Services, 0) => {
                    c.text_fit(text, inner, F12.tabular(), if off { T3 } else { T1 }, Align::Start);
                }
                (Page::Rules, 1) => c.text_fit(text, inner, F13, if off { T3 } else { T2 }, Align::Start),
                (Page::Rules, 3) => {
                    c.text_fit(text, inner, num(), if text == "0" || off { T3 } else { T1 }, Align::End);
                }
                (Page::Details, _) => {
                    let dim = text.starts_with("0 ") || text == "0%" || text == "0,0%";
                    c.text_fit(text, inner, num(), if dim { T3 } else { T1 }, Align::End);
                }
                (Page::Startup, 1) => c.text_fit(text, inner, F13, T2, Align::Start),
                _ => c.text_fit(text, inner, F13, if self.page == Page::Services && mi == 2 { T1 } else { T2 }, if right { Align::End } else { Align::Start }),
            }
        }
    }

    fn app_icon_rect(&self, inner: Rect, cy: f32) -> Rect {
        Rect::new(inner.x, cy - 10.0, 20.0, 20.0)
    }
}
