//! The Wi-Fi page: its rectangles (the back button, the switch, the networks, the password field, the menu) and its drawing.
use super::*;

impl QuickPanel {
    // ---- the second page ----

    pub(super) fn draw_wifi(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let accent = Rgba::colorref(pal().accent);
        let (card, label_y, rows) = self.layout();
        let wf = &self.wifi;

        // the back button, the title with its switch
        let word = t!("Назад", "Back", ja: "戻る", pt: "Voltar", zh: "返回");
        self.back_w = 6.0 + 16.0 + 8.0 + c.measure(word, Font::new(13.0, 400)).ceil() + 10.0;
        let back = self.back_rect();
        c.fill(back, 10.0, Rgba::white(0.09 * f.hover(BACK, 140, SPRING)));
        c.icon(CHEVRON_LEFT, (back.x + 6.0 + 8.0, back.cy()), 16.0, 2.2, DIM, 0.0);
        c.text(word, Rect::new(back.x + 6.0 + 16.0 + 8.0, back.y, back.w, back.h), Font::new(13.0, 400), DIM, Align::Start);
        let title_y = back.y + back.h + 4.0;
        c.text("Wi\u{2011}Fi", Rect::new(PAD + 10.0, title_y, 200.0, 18.0), Font::new(15.0, 600), INK, Align::Start);
        if let Some((s, tone)) = &wf.status {
            // the line ends before the refresh button, which is only there while the radio is on
            let w = INNER - 20.0 - 60.0 - if wf.on { 38.0 } else { 0.0 };
            let s = fit(c, s, Font::new(12.0, 400), w);
            c.text(&s, Rect::new(PAD + 10.0, title_y + 20.0, w, 15.0), Font::new(12.0, 400), if *tone == Tone::Warn { AMBER } else { DIM2 }, Align::Start);
        }
        // the refresh button: its arrows while it waits for a press, a spinner in the accent while Windows looks around
        if wf.on {
            let r = Self::rescan_rect();
            c.fill(r, 8.0, Rgba::white(0.08 * f.hover(RESCAN, 300, EASE)));
            if let Some(t0) = self.scan {
                c.ring(Rect::new(r.cx() - 7.0, r.cy() - 7.0, 14.0, 14.0), 7.0, 2.0, Rgba::white(0.15));
                c.arc((r.cx(), r.cy()), 7.0, -90.0 + (f.now.saturating_sub(t0) % 800) as f32 / 800.0 * 360.0, 90.0, 2.0, accent);
            } else {
                c.icon(REFRESH, (r.cx(), r.cy()), 17.0, 2.0, DIM, 0.0);
            }
        }
        let sw = Self::switch_rect();
        let on = f.tween(SWITCH, 1, f32::from(wf.on), 160, EASE);
        let knob = f.tween(SWITCH, 2, f32::from(wf.on), 180, SPRING);
        c.fill(sw, 10.0, Rgba::white(0.16).mix(accent, on));
        c.circle(sw.x + 2.0 + 8.0 + 16.0 * knob, sw.cy(), 8.0, Rgba::pure_white(1.0));

        if let Some((ssid, text)) = &self.pass {
            // the password of a new network
            c.text(&tf!("Пароль для «{ssid}»", "Password for “{ssid}”", ja: "「{ssid}」のパスワード", pt: "Senha de “{ssid}”", zh: "“{ssid}”的密码"), Rect::new(PAD + 10.0, Self::pass_rect().y - 30.0, INNER - 20.0, 22.0), Font::new(13.0, 400), INK, Align::Start);
            let r = Self::pass_rect();
            c.fill(r, 10.0, Rgba::white(0.09));
            c.ring(r, 10.0, 1.5, accent);
            let dots = "•".repeat(text.chars().count());
            c.text(&dots, Rect::new(r.x + 14.0, r.y, r.w - 28.0, r.h), Font::new(14.0, 400), INK, Align::Start);
            let caret = c.measure(&dots, Font::new(14.0, 400)) + r.x + 14.0 + 1.0;
            if (f.now / 530).is_multiple_of(2) {
                c.fill(Rect::new(caret, r.cy() - 9.0, 2.0, 18.0), 1.0, accent);
            }
            c.text(t!("Enter — подключиться · Esc — отмена", "Enter — connect · Esc — cancel", ja: "Enter — 接続 · Esc — キャンセル", pt: "Enter — conectar · Esc — cancelar", zh: "Enter — 连接 · Esc — 取消"), Rect::new(PAD + 10.0, r.y + r.h + 8.0, INNER - 20.0, 16.0), Font::new(12.0, 400), DIM2, Align::Start);
        } else {
            if wf.nets.is_empty() {
                let s = if wf.on { t!("Рядом нет сетей", "No networks nearby", ja: "近くにネットワークがありません", pt: "Nenhuma rede por perto", zh: "附近没有网络") } else { t!("Включите Wi‑Fi, чтобы увидеть сети", "Turn Wi‑Fi on to see networks", ja: "ネットワークを表示するには Wi‑Fi をオンにしてください", pt: "Ative o Wi‑Fi para ver as redes", zh: "开启 Wi‑Fi 以查看网络") };
                c.text(s, Rect::new(PAD + 10.0, PAD + 36.0 + 48.0 + 8.0, INNER - 20.0, 22.0), Font::new(13.0, 400), DIM2, Align::Start);
            }
            // the connected network on its own card
            if let (Some(r), Some(i)) = (card, wf.nets.iter().position(|n| n.connected)) {
                let n = &wf.nets[i];
                let hot = f.hover(NET + i as i32, 250, EASE).max(f.hover(DISCONNECT, 250, EASE));
                c.fill(r, 16.0, Rgba::white(0.07 + 0.02 * hot));
                signal(c, (r.x + 16.0 + 10.0, r.cy()), n.quality, accent, wf.offline, f.now, wf.joining.as_deref() == Some(n.ssid.as_str()));
                let lines = match (&wf.link, wf.offline) {
                    (_, true) => (t!("Подключено, без интернета", "Connected, no internet", ja: "接続済み、インターネットなし", pt: "Conectado, sem internet", zh: "已连接，无 Internet").to_string(), AMBER),
                    (Some(l), _) if hot > 0.5 => (format!("↓{} ↑{} {} · {}", l.down, l.up, t!("Мбит/с", "Mbps", ja: "Mbps", pt: "Mbps", zh: "Mbps"), l.auth), DIM2),
                    (Some(l), _) => (format!("{} · {} · {}%", t!("Подключено", "Connected", ja: "接続済み", pt: "Conectado", zh: "已连接"), l.phy, n.quality), DIM2),
                    (None, _) => (format!("{} · {}%", t!("Подключено", "Connected", ja: "接続済み", pt: "Conectado", zh: "已连接"), n.quality), DIM2),
                };
                let tw = r.w - 16.0 - 20.0 - 14.0 - 110.0;
                let name = fit(c, &n.ssid, Font::new(14.0, 600), tw);
                c.text(&name, Rect::new(r.x + 52.0, r.cy() - 19.0, tw, 19.0), Font::new(14.0, 600), INK, Align::Start);
                let sub = fit(c, &lines.0, Font::new(12.0, 400), tw);
                c.text(&sub, Rect::new(r.x + 52.0, r.cy() + 1.0, tw, 16.0), Font::new(12.0, 400), lines.1, Align::Start);
                let pill = Rect::new(r.x + r.w - 12.0 - 100.0, r.cy() - 14.0, 100.0, 28.0);
                let ph = f.hover(DISCONNECT, 160, EASE);
                c.faded(hot, |c| {
                    c.fill(pill, 14.0, Rgba::white(0.09).mix(RED.alpha(0.18), ph));
                    c.text(t!("Отключиться", "Disconnect", ja: "切断", pt: "Desconectar", zh: "断开连接"), pill, Font::new(12.0, 600), DIM.mix(RED, ph), Align::Center);
                });
                c.faded(1.0 - hot, |c| c.icon(CHECK, (r.x + r.w - 16.0 - 8.0, r.cy()), 16.0, 2.6, accent, 0.0));
            }
            // the other networks
            if !rows.is_empty() {
                c.text(t!("Другие сети", "Other networks", ja: "その他のネットワーク", pt: "Outras redes", zh: "其他网络"), Rect::new(PAD + 10.0, label_y, INNER - 20.0, 15.0), Font::new(12.0, 500), DIM2, Align::Start);
            }
            for (k, (i, r)) in rows.iter().enumerate() {
                let n = &wf.nets[*i];
                let id = NET + *i as i32;
                // the rows rise in one after another when the page opens
                let rise = f.rise(60 + 30 * k as u32, 260, SNAP, 8.0, 1.0);
                let hot = f.hover(id, 140, SPRING);
                let busy = wf.joining.as_deref() == Some(n.ssid.as_str());
                rise.draw(c, (r.cx(), r.cy()), |c| {
                    c.fill(*r, 10.0, Rgba::white(0.09 * hot));
                    signal(c, (r.x + 10.0 + 10.0, r.cy()), n.quality, DIM, false, f.now, busy);
                    let tw = r.w - 10.0 - 20.0 - 12.0 - 100.0;
                    let sub = if busy {
                        Some((format!("{}{}", t!("Подключение", "Connecting", ja: "接続中", pt: "Conectando", zh: "正在连接"), &"...."[..(f.now / 400 % 4) as usize]), accent))
                    } else if !n.secure {
                        Some((t!("Открытая сеть", "Open network", ja: "オープン ネットワーク", pt: "Rede aberta", zh: "开放网络").to_string(), AMBER))
                    } else if n.saved {
                        Some((t!("Сохранена", "Saved", ja: "保存済み", pt: "Salva", zh: "已保存").to_string(), DIM2))
                    } else {
                        None
                    };
                    let name = fit(c, &n.ssid, Font::new(13.0, 500), tw);
                    match sub {
                        Some((s, col)) => {
                            c.text(&name, Rect::new(r.x + 42.0, r.cy() - 17.0, tw, 17.0), Font::new(13.0, 500), INK, Align::Start);
                            c.text(&s, Rect::new(r.x + 42.0, r.cy() + 1.0, tw, 15.0), Font::new(12.0, 400), col, Align::Start);
                        }
                        None => c.text(&name, Rect::new(r.x + 42.0, r.y, tw, r.h), Font::new(13.0, 500), INK, Align::Start),
                    }
                    if busy {
                        let (l, rr) = (r.x + 42.0, r.x + r.w - 14.0);
                        let p = (f.now % 1300) as f32 / 1300.0;
                        let a = l + (rr - l) * (EASE.ease(p) * 1.3 - 0.3);
                        c.fill(Rect::new(l, r.y + r.h - 5.0, rr - l, 2.0), 1.0, accent.alpha(0.18));
                        let (a0, a1) = (a.max(l), (a + (rr - l) * 0.3).min(rr));
                        c.fill(Rect::new(a0, r.y + r.h - 5.0, (a1 - a0).max(0.0), 2.0), 1.0, accent);
                    } else {
                        let action = if n.saved || !n.secure { t!("Подключить", "Connect", ja: "接続", pt: "Conectar", zh: "连接") } else { t!("Ввести пароль", "Enter password", ja: "パスワードを入力", pt: "Digite a senha", zh: "输入密码") };
                        let right = Rect::new(r.x + r.w - 12.0 - 100.0, r.y, 100.0, r.h);
                        c.faded(hot, |c| c.text(action, right, Font::new(12.0, 600), accent, Align::End));
                        if n.secure {
                            c.faded(1.0 - hot, |c| c.icon(LOCK, (r.x + r.w - 12.0 - 7.0, r.cy()), 14.0, 2.0, DIM2, 0.0));
                        }
                    }
                });
            }
        }

        // the way into Windows' settings
        let r = self.footer();
        c.fill(r, 10.0, Rgba::white(0.09 * f.hover(NETWORKS, 140, SPRING)));
        c.icon(GLOBE, (r.x + 10.0 + 9.0, r.cy()), 18.0, 1.8, DIM, 0.0);
        c.text(t!("Параметры сети", "Network settings", ja: "ネットワーク設定", pt: "Configurações de rede", zh: "网络设置"), Rect::new(r.x + 10.0 + 18.0 + 12.0, r.y, r.w - 80.0, r.h), Font::new(13.0, 400), INK, Align::Start);
        c.icon(CHEVRON_RIGHT, (r.x + r.w - 10.0 - 7.0, r.cy()), 14.0, 2.4, DIM2, 0.0);

        // the context menu, over everything
        if let (Some((mb, items)), Some(ssid)) = (self.menu_rects(), self.ctx.clone()) {
            let what = self.menu_items(&ssid);
            c.shadow(mb, 12.0, 8.0, 24.0, Rgba::css(0, 0, 0, 0.5));
            c.fill(mb, 12.0, Rgba::css(44, 45, 54, 0.98));
            c.ring(mb, 12.0, 1.0, Rgba::white(0.1));
            for (j, (r, (text, act))) in items.iter().zip(&what).enumerate() {
                let hot = f.hover(MENU + j as i32, 140, SPRING);
                let danger = *act == 2;
                c.fill(*r, 8.0, if danger { RED.alpha(0.14 * hot) } else { Rgba::white(0.09 * hot) });
                c.text(text, Rect::new(r.x + 12.0, r.y, r.w - 24.0, r.h), Font::new(13.0, 400), if danger { Rgba::pair(0xff8a8f, 0xc8333a) } else { INK }, Align::Start);
            }
        }
    }

    // ---- the Wi-Fi page's rectangles ----

    pub(super) fn footer(&self) -> Rect {
        Rect::new(PAD, self.geo().height - PAD - 40.0, INNER, 40.0)
    }

    pub(super) fn back_rect(&self) -> Rect {
        Rect::new(PAD, PAD, self.back_w, 36.0)
    }

    pub(super) fn switch_rect() -> Rect {
        Rect::new(PAD + INNER - 10.0 - 36.0, 59.0, 36.0, 20.0)
    }

    /// The refresh button, left of the switch (and of the room around the switch that is the switch's to hit).
    pub(super) fn rescan_rect() -> Rect {
        let sw = Self::switch_rect();
        Rect::new(sw.x - 10.0 - 4.0 - 32.0, sw.cy() - 16.0, 32.0, 32.0)
    }

    /// The connected card, the label of the others and their rows.
    pub(super) fn layout(&self) -> (Option<Rect>, f32, Vec<(usize, Rect)>) {
        let mut y = PAD + 36.0 + 48.0;
        let nets = &self.wifi.nets;
        let card = nets.iter().position(|n| n.connected).map(|_| {
            let r = Rect::new(PAD, y, INNER, 60.0);
            y += 60.0 + GAP;
            r
        });
        let others: Vec<usize> = (0..nets.len()).filter(|&i| !nets[i].connected).collect();
        let label_y = y + 14.0;
        if !others.is_empty() {
            y = label_y + 15.0 + 6.0;
        }
        let room = ((self.footer().y - GAP - y + 1.0) / 45.0).max(0.0) as usize;
        // more networks than rows: the wheel moves the window over them (the rest could not be joined otherwise)
        self.max_scroll.set(others.len().saturating_sub(room));
        let skip = self.scroll.get().min(self.max_scroll.get());
        let rows = others.iter().skip(skip).take(room).enumerate().map(|(k, &i)| (i, Rect::new(PAD, y + k as f32 * 45.0, INNER, 44.0))).collect();
        (card, label_y, rows)
    }

    fn pass_rect() -> Rect {
        Rect::new(PAD, PAD + 36.0 + 48.0 + 30.0, INNER, 38.0)
    }

    /// The context menu: its box and the rectangle of each item.
    pub(super) fn menu_rects(&self) -> Option<(Rect, Vec<Rect>)> {
        let ssid = self.ctx.as_ref()?;
        let n = self.menu_items(ssid).len() as f32;
        let (card, _, rows) = self.layout();
        let at = if self.wifi.nets.iter().any(|x| x.connected && &x.ssid == ssid) {
            card?
        } else {
            let (i, _) = self.wifi.nets.iter().enumerate().find(|(_, x)| &x.ssid == ssid)?;
            rows.iter().find(|(k, _)| *k == i)?.1
        };
        let h = 12.0 + MENU_ROW * n;
        let (x, below) = (at.x + at.w - MENU_W - 8.0, at.y + at.h - 6.0);
        let y = if below + h > self.geo().height - PAD { (at.y + 6.0 - h).max(PAD) } else { below };
        let r = Rect::new(x, y, MENU_W, h);
        Some((r, (0..n as usize).map(|j| Rect::new(x + 6.0, y + 6.0 + MENU_ROW * j as f32, MENU_W - 12.0, MENU_ROW)).collect()))
    }

    /// The context menu's items: (what it says, what it does: 0 connect, 1 disconnect, 2 forget, 3 known networks).
    pub(super) fn menu_items(&self, ssid: &str) -> Vec<(&'static str, u8)> {
        let Some(n) = self.wifi.nets.iter().find(|n| n.ssid == ssid) else { return Vec::new() };
        let mut v = vec![if n.connected { (t!("Отключиться", "Disconnect", ja: "切断", pt: "Desconectar", zh: "断开连接"), 1) } else { (t!("Подключиться", "Connect", ja: "接続", pt: "Conectar", zh: "连接"), 0) }];
        if n.saved {
            v.push((t!("Забыть сеть", "Forget network", ja: "ネットワークを削除", pt: "Esquecer rede", zh: "忘记网络"), 2));
        }
        v.push((t!("Известные сети…", "Known networks…", ja: "既知のネットワーク…", pt: "Redes conhecidas…", zh: "已知网络…"), 3));
        v
    }

    pub(super) fn pick(&mut self, ssid: &str, cx: &mut Cx) {
        match self.host.wifi_pick(ssid) {
            Join::Started => {}
            Join::NeedPassword => self.pass = Some((ssid.to_string(), String::new())),
            Join::Settings => cx.close(),
        }
    }
}
