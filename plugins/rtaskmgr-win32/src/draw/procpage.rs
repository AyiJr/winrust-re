//! The Processes page: the table of apps and background processes with their children, the alert of a high-risk process.
use super::*;

impl Tm {
    // -----------------------------------------------------------------------------------------------------------------
    // Processes

    /// The pill of a process the checks flag: its colours, icon and word.
    fn sus_look(sev: u8) -> (Rgba, Rgba, &'static str) {
        match sev {
            3.. => (look::red_soft(0.16), look::RED, I_ALERT_HIGH),
            2 => (look::amber_soft(0.13), look::AMBER, I_ALERT_MED),
            _ => (ink(0.07), T2, I_ALERT_MED),
        }
    }

    pub(super) fn page_processes(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, body: Rect) {
        let mut y = body.y;
        // the alert of a process rated High
        if let Some(pid) = self.alert_key() {
            let name = self.d.procs.iter().find(|p| p.pid == pid).map(|p| (p.name.clone(), p.reasons.iter().map(|r| r.text.clone()).collect::<Vec<_>>().join(" · "))).unwrap_or_default();
            let r = Rect::new(body.x + 20.0, y, body.w - 40.0, 48.0);
            c.fill(r, 12.0, look::red_soft(0.09));
            c.ring(r, 12.0, 1.0, look::red_soft(0.22));
            c.icon(I_ALERT_HIGH, (r.x + 14.0 + 9.0, r.cy()), 18.0, 2.0, look::RED, 0.0);
            // 8 px of room on the right, then dismiss (32), End task, Show
            let (end_l, show_l) = (t!("Снять задачу", "End task", ja: "タスクの終了", pt: "Finalizar tarefa", zh: "结束任务"), t!("Показать", "Show", ja: "表示", pt: "Mostrar", zh: "显示"));
            let (ew, sw) = (c.measure(end_l, F13M).ceil() + 24.0, c.measure(show_l, F13M).ceil() + 24.0);
            let dis = Rect::new(r.x + r.w - 8.0 - 32.0, r.cy() - 16.0, 32.0, 32.0);
            let end = Rect::new(dis.x - 12.0 - ew, r.cy() - 16.0, ew, 32.0);
            let show = Rect::new(end.x - 12.0 - sw, r.cy() - 16.0, sw, 32.0);
            let ft = Font::new(13.0, 500);
            let _ = ft;
            ghost(c, f, ID_ALERT_SHOW, show, show_l, ink(0.07), T1, ink(0.11));
            ghost(c, f, ID_ALERT_END, end, end_l, look::red_soft(0.16), look::RED, look::red_soft(0.24));
            let hot = f.item(ID_ALERT_HIDE, dis);
            f.hand();
            f.tip(t!("Скрыть", "Dismiss", ja: "閉じる", pt: "Dispensar", zh: "关闭"));
            c.fill(dis, 9.0, ink(0.08 * hot.hover));
            c.icon(I_DISMISS, (dis.cx(), dis.cy()), 12.0, 2.4, T2.mix(T1, hot.hover), 0.0);
            let room = (show.x - 12.0) - (r.x + 14.0 + 18.0 + 12.0);
            let nm = name.0.clone();
            let nw = c.measure(&nm, Font::new(13.0, 600)).ceil();
            let tx = r.x + 14.0 + 18.0 + 12.0;
            c.text(&nm, Rect::new(tx, r.y, nw.min(room), r.h), Font::new(13.0, 600), T1, Align::Start);
            let why = format!(" · {}", lower_first(&name.1));
            c.text_fit(&why, Rect::new(tx + nw, r.y, (room - nw).max(0.0), r.h), F13, T2, Align::Start);
            y += 48.0 + 8.0;
        }
        let area = Rect::new(body.x, y, body.w, body.y + body.h - y);
        // the grid of the table: name takes what the rest leave; the widths are the design's or what the user dragged them to
        let gx = area.x + 16.0;
        let gw = area.w - 32.0;
        self.table_cols(Page::Processes);
        self.cols.room = gw;
        let mut xs = vec![gx];
        for (_, w) in self.cols.layout(gw) {
            let last = *xs.last().unwrap_or(&gx);
            xs.push(last + w);
        }
        // the header: the totals above the names of the measures
        let head = Rect::new(area.x, area.y, area.w, 60.0);
        c.fill(Rect::new(head.x + 16.0, head.y + head.h - 1.0, head.w - 32.0, 1.0), 0.0, ink(0.06));
        let (sort_col, sort_desc) = self.sort_of(Page::Processes);
        let net_known = self.d.etw.is_some();
        let sus_n = self.d.procs.iter().filter(|p| !p.reasons.is_empty()).count();
        let totals = [
            (2usize, t!("ЦП", "CPU", ja: "CPU", pt: "CPU", zh: "CPU"), format!("{:.0}%", self.d.cpu_total)),
            (3, t!("Память", "Memory", ja: "メモリ", pt: "Memória", zh: "内存"), format!("{:.0}%", self.d.mem_pct)),
            (4, t!("Диск", "Disk", ja: "ディスク", pt: "Disco", zh: "磁盘"), format!("{:.0}%", self.d.sample.disk_active)),
            (5, t!("Сеть", "Network", ja: "ネットワーク", pt: "Rede", zh: "网络"), if net_known { format!("{:.0}%", self.d.sample.net_util) } else { "—".into() }),
            (6, "GPU", format!("{:.0}%", self.d.sample.gpu_total)),
            (7, t!("Подозрительное", "Suspicious", ja: "不審", pt: "Suspeito", zh: "可疑"), sus_n.to_string()),
        ];
        // "Name" and "Status": plain labels at the foot
        let nm_r = Rect::new(xs[0], head.y, xs[1] - xs[0], head.h);
        let hot = f.focusable(ID_PHEAD, nm_r);
        f.hand();
        let on = sort_col == 0;
        c.clipped(nm_r, |c| c.fill(Rect::new(nm_r.x, nm_r.y, nm_r.w, nm_r.h + 8.0), 8.0, ink(0.04 * hot.hover)));
        let col = T3.mix(acc_text(), f32::from(on));
        let nlabel = nav_name_col();
        c.text(nlabel, Rect::new(nm_r.x + 12.0, head.y + 35.0, 120.0, 15.0), F12M, col, Align::Start);
        if on {
            let lw = c.measure(nlabel, F12M).ceil();
            arrow(c, nm_r.x + 12.0 + lw + 6.0 + 5.0, head.y + 42.5, col, sort_desc);
        }
        c.text(t!("Состояние", "Status", ja: "状態", pt: "Status", zh: "状态"), Rect::new(xs[1] + 12.0, head.y + 35.0, 90.0, 15.0), F12M, T3, Align::Start);
        for (k, (colno, label, total)) in totals.iter().enumerate() {
            let r = Rect::new(xs[k + 2], head.y, xs[k + 3] - xs[k + 2], head.h);
            let is_net = columns(Page::Processes).get(*colno).and_then(|c| c.metric) == Some(Metric::Net);
            let sortable = !is_net;
            let hot = if sortable { f.focusable(ID_PHEAD + *colno as Id, r) } else { f.item(ID_PHEAD + *colno as Id, r) };
            if sortable {
                f.hand();
            }
            if is_net && !net_known {
                f.tip(t!("Сеть по процессам требует прав администратора (Параметры)", "Per-process network needs administrator rights (Settings)", ja: "プロセスごとのネットワークには管理者権限が必要です (設定)", pt: "A rede por processo exige direitos de administrador (Configurações)", zh: "按进程统计网络需要管理员权限（设置）"));
            }
            let on = sort_col == *colno;
            let t = f.tween(ID_PHEAD + *colno as Id, 3, f32::from(on), 160, EASE);
            c.clipped(r, |c| c.fill(Rect::new(r.x, r.y, r.w, r.h + 8.0), 8.0, accent().alpha(0.08 * t).mix(ink(0.04), 0.0)));
            if sortable && hot.hover > 0.0 && !on {
                c.clipped(r, |c| c.fill(Rect::new(r.x, r.y, r.w, r.h + 8.0), 8.0, ink(0.04 * hot.hover)));
            }
            let col = T3.mix(acc_text(), t);
            let lw = c.measure(label, F12M).ceil();
            let right = r.x + r.w - 12.0;
            c.text(total, Rect::new(r.x, head.y + 13.0, r.w - 12.0, 20.0), Font::new(18.0, 600).tracking(-0.01).tabular(), T1, Align::End);
            let extra = if on { 4.0 + 10.0 } else { 0.0 };
            c.text(label, Rect::new(right - lw - extra, head.y + 35.0, lw + 2.0, 15.0), F12M, col, Align::Start);
            if on {
                arrow(c, right - 5.0, head.y + 42.5, col, sort_desc);
            }
        }
        // the borders between the columns drag, on the line of the labels
        grips(c, f, ID_COLS, Rect::new(head.x, head.y + 26.0, head.w, 34.0), &self.cols, 16.0);
        // the rows
        let list = Rect::new(area.x, area.y + head.h + 1.0, area.w, area.h - head.h - 1.0);
        let n = self.rows.len();
        let mut offs = Vec::with_capacity(n + 1);
        let mut yy = 6.0f32;
        for r in &self.rows {
            offs.push(yy);
            yy += if r.depth > 0 { KID_H } else { ROW_H } + 2.0;
        }
        let content = yy + 4.0;
        if let Some(i) = self.reveal.take()
            && let Some(&top) = offs.get(i)
        {
            let h = if self.rows[i].depth > 0 { KID_H } else { ROW_H };
            self.proc_sc.set_extent(content, list.h);
            self.proc_sc.ensure_visible(top - 6.0, h + 12.0, f.now);
        }
        let mut sc = std::mem::take(&mut self.proc_sc);
        let sel = self.sel.clone();
        let (xs2, offs2) = (xs.clone(), offs);
        scroll(c, f, ID_PROC, list, &mut sc, content, |c, f, v| {
            let first = offs2.partition_point(|&o| o + ROW_H < v.y).min(n);
            for i in first..n {
                let row = &self.rows[i];
                let hgt = if row.depth > 0 { KID_H } else { ROW_H };
                let top = v.at(offs2[i]);
                if top > list.y + list.h {
                    break;
                }
                let rr = Rect::new(list.x + 10.0, top, list.w - 20.0, hgt);
                self.draw_proc_row(c, f, i, row, rr, &xs2, sel.as_deref() == Some(row.key.as_str()));
            }
            if n == 0 {
                let msg = if self.search.text.trim().is_empty() { String::new() } else { tf!("Нет процессов по запросу «{}»", "No processes match “{}”", ja: "「{}」に一致するプロセスはありません", pt: "Nenhum processo corresponde a “{}”", zh: "没有与“{}”匹配的进程", self.search.text) };
                c.text(&msg, Rect::new(list.x, list.y + 6.0, list.w, 120.0), F13, T3, Align::Center);
            }
        });
        self.proc_sc = sc;
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_proc_row(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, i: usize, row: &Row, rr: Rect, xs: &[f32], sel: bool) {
        let kid = row.depth > 0;
        let id = ID_PROW + i as Id;
        let hot = f.item(id, rr);
        f.hand();
        let t = f.tween(id, 6, f32::from(sel), 140, EASE);
        c.fill(rr, 10.0, ink(0.04 * hot.hover * (1.0 - t)));
        if t > 0.0 {
            c.fill(rr, 10.0, accent().alpha(0.12 * t));
            c.ring(rr, 10.0, 1.0, accent().alpha(0.45 * t));
        }
        let cy = rr.cy();
        // the name: [chevron] [icon] name
        let cell_x = xs[0];
        let ind = if kid { 34.0 } else { 6.0 };
        let chev = Rect::new(cell_x + ind - 4.0, cy - 11.0, 22.0, 22.0);
        if row.expandable && !kid {
            let ch = f.item(ID_CHEV + i as Id, chev);
            f.hand();
            c.fill(chev, 6.0, ink(0.1 * ch.hover));
            let turn = f.tween(ID_CHEV + i as Id, 2, f32::from(row.expanded), 250, SPRING);
            c.icon(I_CHEV, (chev.cx(), chev.cy()), 12.0, 2.6, T2, 90.0 * turn);
        }
        let isz = if kid { 16.0 } else { 20.0 };
        let ix = chev.x + 26.0;
        self.app_icon(c, row.icon_path.as_deref(), Rect::new(ix, cy - isz / 2.0, isz, isz));
        let nx = ix + isz + 10.0;
        let nw = (xs[1] - nx - 8.0).max(0.0);
        c.text_fit(&row.cells[0], Rect::new(nx, rr.y, nw, rr.h), if kid { F13 } else { F13M }, if kid { T2 } else { T1 }, Align::Start);
        // the status
        let mut px = xs[1] + 12.0;
        if row.pids.iter().all(|p| self.d.suspended.contains(p)) && !row.pids.is_empty() {
            px += pill(c, px, cy, t!("Приостановлен", "Suspended", ja: "中断中", pt: "Suspenso", zh: "已挂起"), ink(0.07), T2, Some((I_PAUSE, 10.0)), false) + 4.0;
        }
        if !kid && !row.pids.is_empty() && row.pids.iter().all(|p| self.d.efficiency.contains(p)) {
            pill(c, px, cy, t!("Эффективность", "Efficiency", ja: "効率", pt: "Eficiência", zh: "能效"), look::green_soft(), look::GREEN, Some((I_LEAF, 11.0)), false);
        }
        // the measures: cells of 32 with the heat of the value behind them
        let caps = [(15.0, 36.0), (0.0, 30.0), (0.0, 20.0), (0.0, 0.0), (0.0, 24.0)];
        let _ = caps;
        for (k, col) in (2..=6).enumerate() {
            let cell = Rect::new(xs[k + 2] + 2.0, cy - 16.0, xs[k + 3] - xs[k + 2] - 4.0, 32.0);
            let (text, dim) = (&row.cells[col], row.cells[col] == "—");
            let tint = match (col, row.heat.get(col).copied().flatten()) {
                (2, Some((v, _))) => heat(v, 15.0, 36.0),
                (3, Some((v, s))) => heat(v, s, 30.0),
                (4, Some((v, s))) => heat(v, s, 20.0),
                (6, Some((v, _))) => heat(v, 10.0, 24.0),
                _ => None,
            };
            if let Some(tc) = tint {
                c.fill(cell, 7.0, tc);
            }
            let zero = row.heat.get(col).copied().flatten().is_some_and(|(v, _)| v <= 0.0);
            let col_c = if dim { T4 } else if zero && col != 3 { T3 } else { T1 };
            c.text(text, Rect::new(cell.x, cell.y, cell.w - 10.0, cell.h), num(), col_c, Align::End);
        }
        // the suspicious column
        let sr = Rect::new(xs[7], rr.y, xs[8] - xs[7], rr.h);
        if row.sev > 0 && !kid {
            let (bg, fg, icon) = Self::sus_look(row.sev);
            let label = suspect_label(row.sev);
            let w = pill_w(c, label, Some(11.0), false);
            let hit = Rect::new(sr.x + sr.w - 8.0 - w, cy - 11.0, w, 22.0);
            f.item(ID_PROW + 20_000 + i as Id, hit);
            f.tip(tip_line(&row.tip));
            pill(c, hit.x, cy, label, bg, fg, Some((icon, 11.0)), false);
        } else {
            c.text("—", Rect::new(sr.x, sr.y, sr.w - 8.0, sr.h), F13, T4, Align::End);
        }
        if hot.focus {
            c.ring(rr, 10.0, 1.5, accent().alpha(0.7));
        }
    }
}
