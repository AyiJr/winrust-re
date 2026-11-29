//! The Settings page.
use super::*;

impl Tm {
    // -----------------------------------------------------------------------------------------------------------------
    // Settings

    pub(super) fn page_settings(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, body: Rect) {
        let area = Rect::new(body.x, body.y, body.w, body.h);
        let mut sc = std::mem::take(&mut self.set_sc);
        let d = &self.d;
        let admin = d.is_admin;
        // the design's own pick (its theme is the one on show): a demo that follows the system says which one it is showing
        let theme = if self.is_demo() && d.cfg.theme == 2 { u8::from(!winrust_common::style::light()) } else { d.cfg.theme };
        let cards: [(&'static str, &'static str, &'static str, u8); 5] = [
            (I_THEME, t!("Тема оформления", "Theme", ja: "テーマ", pt: "Tema", zh: "主题"), t!("Светлая, тёмная или как в системе", "Light, dark or follow the system", ja: "ライト、ダーク、またはシステムに従う", pt: "Claro, escuro ou seguir o sistema", zh: "浅色、深色或跟随系统"), 0),
            (I_TRAY, t!("Закрытие окна сворачивает в трей", "Closing the window minimizes to tray", ja: "ウィンドウを閉じるとトレイに最小化", pt: "Fechar a janela minimiza para a bandeja", zh: "关闭窗口时最小化到托盘"), t!("Продолжает собирать историю и применять правила; окно возвращает щелчок по значку в трее", "Keeps collecting history and applying rules; a click on its tray icon brings the window back", ja: "履歴の収集とルールの適用を続けます。トレイ アイコンをクリックするとウィンドウが戻ります", pt: "Continua coletando o histórico e aplicando as regras; um clique no ícone da bandeja traz a janela de volta", zh: "继续收集历史记录并应用规则；单击托盘图标可调回窗口"), 1),
            (I_POWER, t!("Запускать при входе в Windows", "Start with Windows", ja: "Windows と同時に起動", pt: "Iniciar com o Windows", zh: "随 Windows 启动"), t!("Сразу в трей, без окна", "Straight to the tray, no window", ja: "ウィンドウを表示せず、直接トレイへ", pt: "Direto na bandeja, sem janela", zh: "直接进托盘，不显示窗口"), 2),
            (I_NET, t!("Сеть по процессам", "Per-process network", ja: "プロセスごとのネットワーク", pt: "Rede por processo", zh: "按进程统计网络"), t!("Колонка «Сеть» в процессах (ETW)", "‘Network’ column in Processes (ETW)", ja: "「プロセス」の「ネットワーク」列 (ETW)", pt: "Coluna ‘Rede’ em Processos (ETW)", zh: "进程中的「网络」列（ETW）"), 3),
            (I_THERMO, t!("Всегда читать температуру GPU", "Always read GPU temperature", ja: "GPU 温度を常に読み取る", pt: "Sempre ler a temperatura da GPU", zh: "始终读取 GPU 温度"), t!("Иначе она читается только на странице GPU. Постоянный опрос может будить дискретную видеокарту ноутбука", "Otherwise it is read only on the GPU page. Constant polling can wake a laptop’s discrete GPU", ja: "オフの場合、GPU ページでのみ読み取ります。常時ポーリングするとノート PC の外部 GPU が起動することがあります", pt: "Caso contrário, é lida só na página da GPU. A leitura constante pode acordar a GPU dedicada de um notebook", zh: "否则仅在 GPU 页面读取。持续轮询可能唤醒笔记本的独立显卡"), 4),
        ];
        let on_of = |k: u8| match k {
            1 => d.cfg.to_tray,
            2 => self.m.self_autostart(),
            3 => d.etw.is_some(),
            4 => d.cfg.gpu_temp_always,
            _ => false,
        };
        let version = if self.is_demo() { "0.5.9" } else { env!("CARGO_PKG_VERSION") };
        let content = 8.0 + 5.0 * 76.0 + 40.0;
        let theme_l = [t!("Светлая", "Light", ja: "ライト", pt: "Claro", zh: "浅色"), t!("Тёмная", "Dark", ja: "ダーク", pt: "Escuro", zh: "深色"), t!("Системная", "System", ja: "システム", pt: "Sistema", zh: "系统")];
        scroll(c, f, ID_SCROLL_SET, area, &mut sc, content, |c, f, v| {
            let w = (area.w - 48.0).min(760.0);
            let x = area.x + 24.0;
            let mut y = v.at(0.0);
            for (icon, title, sub, k) in cards {
                let (ctrl_w, badge) = match k {
                    0 => (c.measure(theme_l[0], F12M).ceil() + c.measure(theme_l[1], F12M).ceil() + c.measure(theme_l[2], F12M).ceil() + 72.0 + 4.0, ""),
                    3 if !admin => (c.measure(t!("Перезапустить от имени администратора", "Restart as administrator", ja: "管理者として再起動", pt: "Reiniciar como administrador", zh: "以管理员身份重启"), F12M).ceil() + 24.0, t!("Нужен администратор", "Administrator needed", ja: "管理者が必要", pt: "Requer administrador", zh: "需要管理员")),
                    _ => (36.0, ""),
                };
                let text_w = w - 32.0 - 34.0 - 14.0 - ctrl_w - 14.0;
                let lines = c.lines(sub, F12, text_w.max(80.0)) as f32;
                let h = (24.0 + 20.0 + 3.0 + lines * 17.4).max(68.0);
                let r = Rect::new(x, y, w, h);
                c.fill(r, 14.0, CARD);
                c.ring(r, 14.0, 1.0, ink(0.05));
                let ic = Rect::new(r.x + 16.0, r.cy() - 17.0, 34.0, 34.0);
                c.fill(ic, 10.0, ink(0.06));
                c.icon(icon, (ic.cx(), ic.cy()), 17.0, 1.8, T2, 0.0);
                let tx = ic.x + 34.0 + 14.0;
                let ty = r.cy() - (20.0 + 3.0 + lines * 17.4) / 2.0;
                let tw = c.measure(title, F13M).ceil();
                c.text(title, Rect::new(tx, ty, tw + 2.0, 20.0), F13M, T1, Align::Start);
                if !badge.is_empty() {
                    let bw = c.measure(badge, Font::new(11.0, 500)).ceil() + 14.0;
                    let br = Rect::new(tx + tw + 8.0, ty + 0.0, bw, 20.0);
                    c.fill(br, 6.0, look::amber_soft(0.12));
                    c.text(badge, br, Font::new(11.0, 500), look::AMBER, Align::Center);
                }
                c.text_wrapped(sub, Rect::new(tx, ty + 23.0, text_w.max(80.0), lines * 17.4), F12, T3, 17.4, 0);
                let right = r.x + r.w - 16.0;
                match k {
                    0 => seg(c, f, ID_SETSEG, right, r.cy(), &theme_l, theme.min(2) as usize),
                    3 if !admin => {
                        let b = Rect::new(right - ctrl_w, r.cy() - 15.0, ctrl_w, 30.0);
                        ghost(c, f, ID_SETBTN, b, t!("Перезапустить от имени администратора", "Restart as administrator", ja: "管理者として再起動", pt: "Reiniciar como administrador", zh: "以管理员身份重启"), ink(0.07), T1, ink(0.11));
                    }
                    _ => {
                        switch(c, f, ID_SETSW + k as Id, right - 36.0, r.cy(), on_of(k));
                    }
                }
                y += h + 8.0;
            }
            c.text(&format!("{} · WinRust v{version} · {}", t!("Диспетчер задач (Rust)", "Task Manager (Rust)", ja: "タスク マネージャー (Rust)", pt: "Gerenciador de Tarefas (Rust)", zh: "任务管理器（Rust）"), t!("Ctrl+Shift+Esc открывает его", "Ctrl+Shift+Esc opens it", ja: "Ctrl+Shift+Esc で開きます", pt: "Ctrl+Shift+Esc o abre", zh: "按 Ctrl+Shift+Esc 打开")), Rect::new(x, y, w, 24.0), F12.tabular(), T3, Align::Start);
        });
        self.set_sc = sc;
    }
}
