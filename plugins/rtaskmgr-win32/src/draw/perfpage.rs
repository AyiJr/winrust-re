//! The Performance page: the list of devices and the chart, numbers and facts of the chosen one.
use super::*;

impl Tm {
    // -----------------------------------------------------------------------------------------------------------------
    // Performance

    fn perf_color(kind: PerfKind) -> Rgba {
        match kind {
            PerfKind::Cpu => accent(),
            PerfKind::Mem => MEM_C,
            PerfKind::Disk(_) => DISK_C,
            PerfKind::Nic(_) => NET_C,
            PerfKind::Gpu(_) => GPU_C,
        }
    }

    /// Points of a chart in `r`: the newest at the right edge, 60 s across; `ymax` is the top.
    fn chart_points(q: &std::collections::VecDeque<f32>, r: Rect, ymax: f32, pad: f32) -> Vec<(f32, f32)> {
        let n = q.len();
        let step = r.w / (CAP as f32 - 1.0);
        q.iter()
            .enumerate()
            .map(|(i, &v)| {
                let y = r.y + r.h - (v / ymax.max(0.001) * r.h).clamp(pad, r.h - pad);
                (r.x + r.w - (n - 1 - i) as f32 * step, y)
            })
            .collect()
    }

    pub(super) fn page_perf(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, body: Rect) {
        let items = self.perf_list();
        if items.is_empty() {
            return;
        }
        let cur = items.iter().position(|i| i.kind == self.perf_sel).unwrap_or(0);
        let inner = Rect::new(body.x + 20.0, body.y + 4.0, body.w - 40.0, body.h - 4.0 - 20.0);
        // the list: 240 wide, a tab of 68 for each
        let n = items.len() as f32;
        let tab_h = 68.0f32.min((inner.h - 6.0 * (n - 1.0)) / n);
        for (k, it) in items.iter().enumerate() {
            let col = Self::perf_color(it.kind);
            let r = Rect::new(inner.x, inner.y + k as f32 * (tab_h + 6.0), 240.0, tab_h);
            let on = k == cur;
            let hot = f.focusable(ID_PERF + k as Id, r);
            f.hand();
            let t = f.tween(ID_PERF + k as Id, 2, f32::from(on), 160, EASE);
            c.fill(r, 12.0, ink(0.03 + 0.03 * hot.hover * (1.0 - t)).mix(col.alpha(0.12), t));
            if t > 0.0 {
                c.ring(r, 12.0, 1.0, col.alpha(0.5 * t));
            }
            let sp = Rect::new(r.x + 12.0, r.y + (r.h - 36.0) / 2.0, 64.0, 36.0);
            c.fill(sp, 6.0, ink(0.04));
            if let Some(g) = it.graphs.first()
                && let Some((q, _)) = g.series.first()
            {
                let pts = Self::chart_points(q, sp, g.ymax, 2.0);
                c.clipped(sp, |c| c.polyline(&pts, 1.6, col));
            }
            let tx = sp.x + sp.w + 12.0;
            c.text(&it.title, Rect::new(tx, r.cy() - 17.0, r.x + r.w - tx - 8.0, 18.0), F13M, T1, Align::Start);
            let sub = if it.line2.is_empty() { it.line1.replace("  ", " · ") } else { format!("{} · {}", it.line1.replace("  ", " · "), it.line2) };
            c.text_fit(&sub, Rect::new(tx, r.cy() + 1.0, r.x + r.w - tx - 8.0, 17.0), F12.tabular(), T3, Align::Start);
        }
        // the card
        let card = Rect::new(inner.x + 252.0, inner.y, inner.w - 252.0, inner.h);
        let it = &items[cur];
        let col = Self::perf_color(it.kind);
        c.fill(card, 16.0, CARD);
        c.ring(card, 16.0, 1.0, ink(0.05));
        let (px, py) = (card.x + 22.0, card.y + 20.0);
        c.text(&it.big_title, Rect::new(px, py + 5.0, card.w - 200.0, 24.0), Font::new(20.0, 600).tracking(-0.01), T1, Align::Start);
        c.text_fit(&it.device, Rect::new(px, py + 33.0, card.w - 240.0, 16.0), F13, T3, Align::Start);
        let big = match it.graphs.first().and_then(|g| g.series.first()).and_then(|s| s.0.back().copied()) {
            Some(v) if matches!(it.kind, PerfKind::Nic(_)) => format!("{:.1}", v / 1000.0),
            Some(v) => format!("{v:.0}%"),
            None => String::new(),
        };
        c.text(&big, Rect::new(px, py, card.w - 44.0, 49.0), Font::new(40.0, 600).tracking(-0.03).tabular(), col, Align::End);
        // the tiles under the chart: 4 to a line, 62 high
        let tiles: Vec<(String, String)> = it.stats.iter().chain(it.facts.iter()).take(12).map(|(k, v)| (k.trim_end_matches(':').to_string(), v.clone())).collect();
        let lines = tiles.len().div_ceil(4).max(1) as f32;
        let tiles_h = lines * 62.0 + (lines - 1.0) * 8.0;
        let chart_y = py + 49.0 + 16.0;
        let chart_h = (card.y + card.h - 20.0 - tiles_h - 16.0 - chart_y).max(120.0);
        let chart = Rect::new(px, chart_y, card.w - 44.0, chart_h);
        c.fill(chart, 12.0, WELL);
        f.item(ID_CHART, chart);
        if let Some(g) = it.graphs.first() {
            f.tip(g.label.clone());
        }
        c.clipped(chart, |c| {
            for k in 0..4 {
                c.fill(Rect::new(chart.x, chart.y + chart.h - 1.0 - k as f32 * chart.h / 4.0, chart.w, 1.0), 0.0, ink(0.04));
            }
            for k in 0..10 {
                c.fill(Rect::new(chart.x + k as f32 * chart.w / 10.0, chart.y, 1.0, chart.h), 0.0, ink(0.04));
            }
            if let Some(g) = it.graphs.first() {
                for (si, (q, _)) in g.series.iter().enumerate().take(2) {
                    let pts = Self::chart_points(q, chart, g.ymax, 2.0);
                    if pts.len() >= 2 {
                        if si == 0 {
                            c.area(&pts, chart.y + chart.h, col.alpha(0.18), col.alpha(0.18));
                        }
                        c.polyline(&pts, 2.0, if si == 0 { col } else { col.alpha(0.55) });
                    }
                }
            }
        });
        c.text(&it.graphs.first().map_or(String::new(), |g| if g.right.is_empty() { "100%".into() } else { g.right.clone() }), Rect::new(chart.x + 10.0, chart.y + 8.0, 140.0, 16.0), F12.tabular(), T3, Align::Start);
        c.text(t!("60 с назад", "60 s ago", ja: "60 秒前", pt: "há 60 s", zh: "60 秒前"), Rect::new(chart.x + 10.0, chart.y + chart.h - 24.0, 140.0, 16.0), F12.tabular(), T3, Align::Start);
        c.text(t!("сейчас", "now", ja: "現在", pt: "agora", zh: "现在"), Rect::new(chart.x, chart.y + chart.h - 24.0, chart.w - 10.0, 16.0), F12.tabular(), T3, Align::End);
        let tw = (chart.w - 3.0 * 8.0) / 4.0;
        for (k, (label, v)) in tiles.iter().enumerate() {
            let (col_i, row_i) = ((k % 4) as f32, (k / 4) as f32);
            let r = Rect::new(chart.x + col_i * (tw + 8.0), chart.y + chart.h + 16.0 + row_i * 70.0, tw, 62.0);
            c.fill(r, 12.0, ink(0.04));
            c.text_fit(label, Rect::new(r.x + 14.0, r.y + 12.0, r.w - 28.0, 15.0), F12, T3, Align::Start);
            c.text_fit(v, Rect::new(r.x + 14.0, r.y + 31.0, r.w - 28.0, 19.0), Font::new(15.0, 600).tabular(), T1, Align::Start);
        }
    }
}
