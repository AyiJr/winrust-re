//! Painting the picker: the frozen picture, the dimming, the selection, the strip of windows and the chrome.
use super::*;

impl Snip {
    /// One frame of monitor `i`: the frozen picture, the dimming, the selection and the chrome.
    pub fn paint(&self, c: &mut Canvas<'_>, i: usize, frozen: Option<&Picture>, now: u64) {
        let Some(m) = self.mons.get(i).copied() else { return };
        let lay = self.layout(i, &mut |s, f| c.measure(s, f));
        let (w, h) = lay.size;
        let full = Rect::new(0.0, 0.0, w, h);
        if let Some(p) = frozen {
            c.picture(p, 0.0, 0.0);
        }
        let shown = self.showing(now).and_then(|s| s.intersect(m.rect));
        let window_look = self.opts.mode == Mode::Window;
        let rad = if window_look { 14.0 } else { 0.0 };
        match shown {
            Some(s) => {
                let hole = s.dip(m.rect, m.scale);
                c.outside(hole, rad, |c| c.fill(full, 0.0, SCRIM));
            }
            None => c.fill(full, 0.0, SCRIM),
        }
        let k = match self.closing {
            Some(at) => 1.0 - 0.04 * EASE.ease(prog(at, now, 160)),
            None => 1.0,
        };
        c.transformed(w / 2.0, h / 2.0, k, 0.0, 0.0, |c| self.paint_chrome(c, i, &lay, shown, now));
    }

    fn paint_chrome(&self, c: &mut Canvas<'_>, i: usize, lay: &Layout, shown: Option<IRect>, now: u64) {
        let m = self.mons[i];
        let acc = accent();
        let (w, h) = lay.size;
        // the guides of an empty region picker
        if let (Mode::Region, None, Some(p), None) = (self.opts.mode, self.sel, self.cur, &self.drag)
            && m.rect.contains(p)
        {
                let (x, y) = ((p.0 - m.rect.l) as f32 / m.scale, (p.1 - m.rect.t) as f32 / m.scale);
                c.fill(Rect::new(0.0, y, w, 1.0), 0.0, Rgba::pure_white(0.35));
                c.fill(Rect::new(x, 0.0, 1.0, h), 0.0, Rgba::pure_white(0.35));
                let text = format!("{} , {}", p.0 - m.rect.l, p.1 - m.rect.t);
                let tw = c.measure(&text, F_COORD) + 16.0;
                let r = Rect::new((x + 14.0).min(w - 110.0), (y + 14.0).min(h - 30.0), tw, 22.0);
                c.fill(r, 6.0, Rgba::css(12, 13, 18, 0.86));
                c.text(&text, Rect::new(r.x + 8.0, r.y, tw - 16.0, r.h), F_COORD, INK, Align::Start);
        }
        if let Some(s) = shown {
            let r = s.dip(m.rect, m.scale);
            let window_look = self.opts.mode == Mode::Window;
            if window_look {
                // `inset:-3px; border: 3px solid accent; border-radius: 17px`
                c.ring(r.inset(-3.0), 17.0, 3.0, acc);
            } else {
                c.dashed_rect(r.inset(-0.25), 1.5, 3.0, 2.0, Rgba::pure_white(0.9));
            }
            if self.editable() {
                for (_, fx, fy) in HANDLES {
                    let (hx, hy) = (r.x + r.w * fx, r.y + r.h * fy);
                    let hr = Rect::new(hx - 5.0, hy - 5.0, 10.0, 10.0);
                    c.outside(hr, 3.0, |c| c.shadow(hr, 3.0, 2.0, 6.0, Rgba::css(0, 0, 0, 0.4)));
                    c.fill(hr.inset(-1.5), 4.0, acc);
                    c.fill(hr, 3.0, Rgba::pure_white(1.0));
                }
            }
            if let Some(at) = self.flash {
                let t = prog(at, now, 320);
                // `shFlash`: 0 -> .75 -> 0, `ease` for each part
                let a = if t < 0.25 { EASE.ease(t / 0.25) * 0.75 } else { 0.75 * (1.0 - EASE.ease((t - 0.25) / 0.75)) };
                c.fill(r, if window_look { 14.0 } else { 0.0 }, Rgba::pure_white(a)); // `.shflash`: #fff
            }
            if let Some(l) = lay.label {
                c.fill(l, 7.0, PLATE);
                c.text(&self.label_text(), Rect::new(l.x + 9.0, l.y, l.w - 18.0, l.h), F_LABEL, INK, Align::Start);
            }
        }
        if let (Some(bar), Some(at)) = (lay.bar, self.bar_at) {
            let p = SNAP.ease(prog(at, now, 220));
            let k = 0.97 + 0.03 * p;
            c.faded(p, |c| c.transformed(bar.cx(), bar.cy(), k, 0.0, -4.0 * (1.0 - p), |c| self.paint_bar(c, lay, bar, now)));
        } else if let Some(bar) = lay.bar {
            self.paint_bar(c, lay, bar, now);
        }
        if let Some(tool) = lay.tool {
            if shown.is_none() && !self.opts_open && self.drag.is_none() {
                let text = self.hint();
                let hw = c.measure(text, F_HINT) + 24.0;
                let r = Rect::new(((w - hw) / 2.0).round(), 74.0, hw, 28.0);
                c.fill(r, 14.0, Rgba::css(12, 13, 18, 0.7));
                c.text(text, r, F_HINT, SOFT_INK, Align::Center);
            }
            let p = SNAP.ease(prog(self.tool_at, now, 300));
            let k = 0.97 + 0.03 * p;
            c.faded(p, |c| c.transformed(tool.cx(), tool.cy(), k, 0.0, -10.0 * (1.0 - p), |c| self.paint_tool(c, lay, tool, now)));
        }
        if let Some(strip) = lay.strip {
            // `shpickIn`: from `opacity: 0; translate(0, 12px)`, .28 s, the springy ease
            let p = SPRING.ease(prog(self.strip_at, now, 280));
            c.faded(p, |c| c.transformed(strip.cx(), strip.cy(), 1.0, 0.0, 12.0 * (1.0 - p), |c| self.paint_strip(c, lay, strip, now)));
        }
    }

    fn paint_strip(&self, c: &mut Canvas<'_>, lay: &Layout, r: Rect, now: u64) {
        c.outside(r, 20.0, |c| {
            c.shadow(r, 20.0, 24.0, 60.0, Rgba::css(0, 0, 0, 0.5));
            c.ring(r.inset(-1.0), 21.0, 1.0, Rgba::css(0, 0, 0, 0.45));
        });
        c.fill(r, 20.0, Rgba::css(16, 17, 24, 0.84));
        c.ring(r, 20.0, 1.0, Rgba::white(0.1));
        let Some(view) = lay.view else {
            // the empty state: the sentence and the button
            let tw = c.measure(empty_text(), F_BODY);
            c.text(empty_text(), Rect::new(r.x + 16.0, r.y + 12.0, tw, 30.0), F_BODY, DIM_INK, Align::Start);
            if let Some(b) = lay.rect_of(Ctl::ToFull) {
                c.fill(b, 9.0, Rgba::white(0.1));
                self.hover_fill(c, Ctl::ToFull, b, 9.0, now);
                c.text(full_label(), b, F_BTN, INK, Align::Center);
            }
            return;
        };
        let head = t!("Или выберите окно", "Or pick a window", ja: "ウィンドウを選択", pt: "Ou escolha uma janela", zh: "或选择窗口");
        let note = if self.opts.kind == Kind::Rec {
            t!("окна с других экранов отсюда записать нельзя", "windows from other screens can’t be recorded from here", ja: "他の画面のウィンドウはここから録画できません", pt: "janelas de outras telas não podem ser gravadas daqui", zh: "无法在此录制其他屏幕上的窗口")
        } else {
            t!("свёрнутые, перекрытые и на других экранах тоже", "minimized, covered and on other screens too", ja: "最小化・隠れている・他の画面のウィンドウも", pt: "minimizadas, cobertas e em outras telas também", zh: "最小化、被遮挡及其他屏幕上的窗口也可选")
        };
        let hw = c.measure(head, F_HEAD);
        let (hx, hy) = (r.x + 12.0 + 4.0, r.y + 10.0);
        c.text(head, Rect::new(hx, hy, hw, 24.0), F_HEAD, INK, Align::Start);
        c.text(&format!("· {note}"), Rect::new(hx + hw + 8.0, hy, r.w, 24.0), F_FOOT, DIM_INK, Align::Start);
        c.clipped(Rect::new(view.x, view.y, view.w, view.h), |c| {
            for &(idx, card) in &lay.cards {
                if card.x < view.x + view.w && card.x + card.w > view.x {
                    self.paint_card(c, idx, card, now);
                }
            }
        });
        if lay.scroll_max > 0.0 {
            // the thin scrollbar under the cards
            let content = view.w + lay.scroll_max;
            let tw = (view.w * view.w / content).max(24.0);
            let at = self.scroll.clamp(0.0, lay.scroll_max) / lay.scroll_max;
            c.fill(Rect::new(view.x + (view.w - tw) * at, view.y + CARD_H + 3.0, tw, 4.0), 2.0, Rgba::white(0.28));
        }
    }

    /// One card: the window's picture (or its icon on a gradient of the app's colour), its tag, its icon and its title.
    fn paint_card(&self, c: &mut Canvas<'_>, idx: usize, r: Rect, now: u64) {
        let Some(w) = self.strip.get(idx) else { return };
        let (lit, hover, press) = (self.val(Ani::Lit(idx), now), self.val(Ani::Hover(Ctl::Pick(idx)), now), self.val(Ani::Press(idx), now));
        c.transformed(r.cx(), r.cy(), 1.0 - 0.03 * press, 0.0, 0.0, |c| {
            // `.pwc:hover` is .08 of the ink; a card lit from the screen has .1 and the accent ring (`inset 0 0 0 2px`)
            let a = 0.08 * hover + 0.10 * lit * (1.0 - hover);
            if a > 0.001 {
                c.fill(r, 14.0, Rgba::white(a));
            }
            if lit > 0.001 {
                c.ring(r, 14.0, 2.0, accent().fade(lit));
            }
            let t = Rect::new(r.x + 5.0, r.y + 5.0, THUMB_W, THUMB_H);
            let shot = {
                let mut pics = self.pics.borrow_mut();
                if let Some(th) = self.thumbs.get(&w.hwnd)
                    && pics.get(&w.hwnd).is_none_or(|p| !c.is_current(p))
                    && let Some(p) = c.pixels(&th.px, th.w, th.h)
                {
                    pics.insert(w.hwnd, p);
                }
                match pics.get(&w.hwnd) {
                    Some(p) => {
                        c.fill(t, 9.0, Rgba::hex(0x0c0d10));
                        c.picture_cover(p, t, 9.0, 1.0);
                        true
                    }
                    None => false,
                }
            };
            let icon = windows::Win32::UI::WindowsAndMessaging::HICON(w.icon as *mut std::ffi::c_void);
            if !shot {
                // `linear-gradient(140deg, ..)` of the app's colour, and its icon big in the middle
                let base = w.tint.unwrap_or_else(accent);
                let ink = Rgba::new(12.0 / 255.0, 13.0 / 255.0, 16.0 / 255.0, 1.0);
                c.gradient_angle(t, 9.0, 140.0, &[(0.0, base.mix(ink, 0.55)), (1.0, base.mix(ink, 0.78))]);
                c.hicon(icon, Rect::new(t.cx() - 18.0, t.cy() - 18.0, 36.0, 36.0), 1.0);
            }
            if let Some(tag) = w.at.tag() {
                let tw = c.measure(&tag, F_TAG) + 14.0;
                let chip = Rect::new(t.x + 6.0, t.y + t.h - 6.0 - 20.0, tw, 20.0);
                c.fill(chip, 10.0, Rgba::new(10.0 / 255.0, 11.0 / 255.0, 15.0 / 255.0, 0.72));
                c.text(&tag, Rect::new(chip.x + 7.0, chip.y, tw - 14.0, 20.0), F_TAG, Rgba::pure_white(1.0), Align::Start);
            }
            let y = t.y + t.h + 7.0;
            let mut x = r.x + 5.0 + 2.0;
            if w.icon != 0 {
                c.hicon(icon, Rect::new(x, y, 16.0, 16.0), 1.0);
                x += 16.0 + 7.0;
            }
            c.text_fit(&w.title, Rect::new(x, y, (t.x + t.w - 2.0 - x).max(0.0), 16.0), F_CARD, INK, Align::Start);
        });
    }

    pub(super) fn glass(c: &mut Canvas<'_>, r: Rect, radius: f32, bg: Rgba, lift: (f32, f32, f32)) {
        c.outside(r, radius, |c| {
            c.shadow(r, radius, lift.0, lift.1, Rgba::css(0, 0, 0, lift.2));
            c.ring(r.inset(-1.0), radius + 1.0, 1.0, Rgba::css(0, 0, 0, 0.5));
        });
        c.fill(r, radius, bg);
        c.ring(r, radius, 1.0, Rgba::white(0.1));
    }

    fn hover_fill(&self, c: &mut Canvas<'_>, ctl: Ctl, r: Rect, radius: f32, now: u64) {
        let a = self.val(Ani::Hover(ctl), now);
        if a > 0.001 {
            c.fill(r, radius, Rgba::white(0.09 * a));
        }
    }

    fn paint_bar(&self, c: &mut Canvas<'_>, lay: &Layout, bar: Rect, now: u64) {
        Self::glass(c, bar, 12.0, Rgba::css(20, 21, 28, 0.92), (14.0, 36.0, 0.5));
        let acc = accent();
        let r = lay.rect_of(Ctl::Cancel).unwrap_or_default();
        self.hover_fill(c, Ctl::Cancel, r, 9.0, now);
        c.icon(I_X, (r.cx(), r.cy()), 13.0, 2.4, SOFT_INK, 0.0);
        let enter = |c: &mut Canvas<'_>, r: Rect, bg: Rgba, ink: Rgba| {
            let kw = c.measure("Enter", F_KBD) + 10.0;
            let k = Rect::new(r.x + r.w - 12.0 - kw, r.cy() - 6.5, kw, 13.0);
            c.fill(k, 4.0, bg);
            c.text("Enter", k, F_KBD, ink, Align::Center);
        };
        if self.opts.kind == Kind::Shot
            && let Some(r) = lay.rect_of(Ctl::Copy)
        {
                self.hover_fill(c, Ctl::Copy, r, 9.0, now);
                c.icon(I_COPY, (r.x + 11.0 + 7.0, r.cy()), 14.0, 2.0, INK, 0.0);
                c.text(copy_label(), Rect::new(r.x + 11.0 + 14.0 + 7.0, r.y, r.w, r.h), F_MODE, INK, Align::Start);
        }
        if let Some(r) = lay.rect_of(Ctl::Go) {
            let hov = self.val(Ani::Hover(Ctl::Go), now);
            let ink = if self.opts.kind == Kind::Rec { Rgba::pure_white(1.0) } else { Rgba::hex(0x0b1220) };
            let bg = if self.opts.kind == Kind::Rec { RED } else { acc };
            c.fill(r, 9.0, bg);
            if hov > 0.001 {
                c.fill(r, 9.0, Rgba::white(0.10 * hov)); // `filter: brightness(1.1)`
            }
            if self.opts.kind == Kind::Rec {
                c.circle(r.x + 10.0 + 5.0, r.cy(), 5.0, Rgba::pure_white(1.0));
                c.text(rec_label(), Rect::new(r.x + 10.0 + 10.0 + 8.0, r.y, r.w, r.h), F_GO, ink, Align::Start);
                enter(c, r, Rgba::css(0, 0, 0, 0.2), ink);
            } else {
                c.icon(I_CHECK, (r.x + 12.0 + 7.0, r.cy()), 14.0, 2.4, ink, 0.0);
                c.text(done_label(), Rect::new(r.x + 12.0 + 14.0 + 7.0, r.y, r.w, r.h), F_GO, ink, Align::Start);
                enter(c, r, Rgba::css(11, 18, 32, 0.18), ink);
            }
        }
    }

    fn paint_tool(&self, c: &mut Canvas<'_>, lay: &Layout, tool: Rect, now: u64) {
        let acc = accent();
        Self::glass(c, tool, 16.0, Rgba::css(20, 21, 28, 0.9), (18.0, 44.0, 0.55));
        let well = |c: &mut Canvas<'_>, r: Rect| c.fill(r, 12.0, Rgba::css(0, 0, 0, 0.28));
        // the two radio groups, each with its thumb sliding under the chosen button
        let kinds = Rect::new(tool.x + 6.0, tool.y + 4.0, 86.0, 40.0);
        well(c, kinds);
        let kt = Rect::new(kinds.x + 3.0 + self.val(Ani::KindX, now), kinds.y + 3.0, 40.0, 34.0);
        c.fill(kt, 9.0, if self.opts.kind == Kind::Rec { RED } else { Rgba::white(0.12) });
        for k in KINDS {
            let Some(r) = lay.rect_of(Ctl::Kind(k)) else { continue };
            let ink = DIM_INK.mix(if k == Kind::Rec { Rgba::pure_white(1.0) } else { Rgba::strong(1.0) }, self.val(Ani::Tint(Ctl::Kind(k)), now));
            if k == Kind::Shot {
                c.icon(I_SHOT, (r.cx(), r.cy()), 17.0, 1.9, ink, 0.0);
            } else {
                c.icon(I_REC, (r.cx(), r.cy()), 17.0, 1.9, ink, 0.0);
                c.circle(r.cx(), r.cy(), 3.2 * 17.0 / 24.0, ink);
            }
        }
        for x in [tool.x + 100.0, tool.x + 459.0] {
            c.fill(Rect::new(x, tool.y + 13.0, 1.0, 22.0), 0.0, Rgba::white(0.1));
        }
        let modes = Rect::new(tool.x + 109.0, tool.y + 4.0, 342.0, 40.0);
        well(c, modes);
        let mt = Rect::new(modes.x + 3.0 + self.val(Ani::ModeX, now), modes.y + 3.0, 112.0, 34.0);
        c.fill(mt, 9.0, Rgba::white(0.12));
        c.inset_edge(mt, 9.0, 1.0, Rgba::white(0.1));
        for md in MODES {
            let Some(r) = lay.rect_of(Ctl::Mode(md)) else { continue };
            let ink = DIM_INK.mix(Rgba::strong(1.0), self.val(Ani::Tint(Ctl::Mode(md)), now));
            let label = mode_label(md);
            let tw = c.measure(label, F_MODE);
            let x = r.cx() - (15.0 + 7.0 + tw) / 2.0;
            let d = match md {
                Mode::Region => I_REGION,
                Mode::Window => I_WINDOW,
                Mode::Full => I_FULL,
            };
            c.icon(d, (x + 7.5, r.cy()), 15.0, 1.9, ink, 0.0);
            c.text(label, Rect::new(x + 22.0, r.y, tw + 4.0, r.h), F_MODE, ink, Align::Start);
        }
        if let Some(r) = lay.rect_of(Ctl::Gear) {
            if self.opts_open {
                c.fill(r, 10.0, Rgba::white(0.12));
            } else {
                self.hover_fill(c, Ctl::Gear, r, 10.0, now);
            }
            c.icon(super::icons::GEAR, (r.cx(), r.cy()), 16.0, 1.8, SOFT_INK, 0.0);
        }
        if let Some(r) = lay.rect_of(Ctl::Close) {
            self.hover_fill(c, Ctl::Close, r, 10.0, now);
            c.icon(I_X, (r.cx(), r.cy()), 13.0, 2.4, SOFT_INK, 0.0);
        }
        if let Some(pop) = lay.pop {
            let p = SNAP.ease(prog(self.pop_at, now, 200));
            // `shOpts`: from `translateY(-6px) scale(.97)`, origin at the top right
            c.faded(p, |c| c.transformed(pop.x + pop.w, pop.y, 0.97 + 0.03 * p, 0.0, -6.0 * (1.0 - p), |c| self.paint_pop(c, lay, pop, acc, now)));
        }
    }

    fn paint_pop(&self, c: &mut Canvas<'_>, lay: &Layout, pop: Rect, acc: Rgba, now: u64) {
        Self::glass(c, pop, 16.0, Rgba::css(20, 21, 28, 0.96), (20.0, 50.0, 0.55));
        let title = if self.opts.kind == Kind::Rec { t!("Запись", "Recording", ja: "録画", pt: "Gravação", zh: "录制") } else { t!("Скриншот", "Screenshot", ja: "スクリーンショット", pt: "Captura de tela", zh: "截图") };
        c.text(&title.to_uppercase(), Rect::new(pop.x + 18.0, pop.y + 12.0, pop.w - 36.0, 14.0), F_TITLE, TITLE_INK, Align::Start);
        for (n, (label, sub, on)) in self.opts.switches().into_iter().enumerate() {
            let Some(r) = lay.rect_of(Ctl::Switch(n)) else { continue };
            self.hover_fill(c, Ctl::Switch(n), r, 10.0, now);
            c.text(&label, Rect::new(r.x + 10.0, r.cy() - 15.5, r.w - 60.0, 15.0), F_MODE, INK, Align::Start);
            c.text(&sub, Rect::new(r.x + 10.0, r.cy() + 1.5, r.w - 60.0, 14.0), F_SUB, MUTED, Align::Start);
            let k = self.ani.get(&Ani::Switch(n)).map_or(f32::from(on), |t| t.value(now));
            let track = Rect::new(r.x + r.w - 10.0 - 34.0, r.cy() - 10.0, 34.0, 20.0);
            c.fill(track, 10.0, Rgba::white(0.16).mix(acc, k));
            c.circle(track.x + 2.0 + 8.0 + 14.0 * k, track.cy(), 8.0, Rgba::pure_white(1.0));
        }
        let rows = self.opts.switches().len() as f32;
        let dy = pop.y + 32.0 + 44.0 * rows;
        let label = if self.opts.kind == Kind::Rec { t!("Обратный отсчёт", "Countdown", ja: "カウントダウン", pt: "Contagem regressiva", zh: "倒计时") } else { t!("Задержка", "Delay", ja: "遅延", pt: "Atraso", zh: "延迟") };
        c.text(label, Rect::new(pop.x + 18.0, dy, 160.0, 44.0), F_MODE, INK, Align::Start);
        let first = lay.rect_of(Ctl::Wait(0)).unwrap_or_default();
        let last = lay.rect_of(Ctl::Wait(2)).unwrap_or_default();
        c.fill(Rect::new(first.x - 2.0, first.y - 2.0, last.x + last.w - first.x + 4.0, 30.0), 9.0, Rgba::css(0, 0, 0, 0.28));
        for (n, &secs) in DELAYS.iter().enumerate() {
            let Some(r) = lay.rect_of(Ctl::Wait(n)) else { continue };
            let on = secs == self.opts.wait();
            if on {
                c.fill(r, 7.0, Rgba::white(0.14));
            }
            c.text(wait_label(n, self.opts.kind), r, F_SEG, if on { Rgba::strong(1.0) } else { DIM_INK }, Align::Center);
        }
        // the shortcut footer
        let fy = dy + 44.0 + 4.0;
        c.fill(Rect::new(pop.x + 10.0, fy, pop.w - 20.0, 1.0), 0.0, Rgba::white(0.07));
        c.text(t!("Сочетание", "Shortcut", ja: "ショートカット", pt: "Atalho", zh: "快捷键"), Rect::new(pop.x + 18.0, fy + 10.0, 120.0, 16.0), F_FOOT, MUTED, Align::Start);
        let keys = ["Win", "Shift", if self.opts.kind == Kind::Rec { "R" } else { "S" }];
        let mut x = pop.x + pop.w - 8.0 - 2.0 - 8.0 - 3.0;
        for k in keys.into_iter().rev() {
            let kw = c.measure(k, F_ATK) + 12.0;
            x -= kw;
            let r = Rect::new(x, fy + 10.0, kw, 16.0);
            c.fill(r, 4.0, Rgba::white(0.08));
            c.inset_edge(r, 4.0, -1.0, Rgba::white(0.08));
            c.text(k, r, F_ATK, SOFT_INK, Align::Center);
            x -= 7.0;
        }
    }
}
