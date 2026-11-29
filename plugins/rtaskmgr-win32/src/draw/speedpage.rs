//! The Speed page: the profiles (Normal, Game, Work), memory and its standby cache, the tweaks of `boost.rs` and what each needs.
use super::*;

/// What kind of care a tweak of the Speed page needs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TwKind {
    Plain,
    Admin,
    Reboot,
}

pub struct Tweak {
    pub id: boost::Id,
    pub icon: &'static str,
    pub title: &'static str,
    pub sub: &'static str,
    pub desc: &'static str,
    pub kind: TwKind,
}

pub static TWEAKS: LazyLock<[Tweak; 7]> = LazyLock::new(|| {
    [
        Tweak {
            id: boost::Id::Shell,
            icon: I_TW_SHELL,
            title: t!("Блокировать лишние процессы оболочки", "Block unneeded shell processes", ja: "不要なシェル プロセスをブロック", pt: "Bloquear processos de shell desnecessários", zh: "阻止不需要的外壳进程"),
            sub: t!("Меню «Пуск», виджеты и Phone Link остаются выключенными", "Start menu, widgets and Phone Link stay off", ja: "スタート メニュー、ウィジェット、Phone Link はオフのまま", pt: "Menu Iniciar, widgets e Phone Link ficam desligados", zh: "开始菜单、小组件和 Phone Link 保持关闭"),
            desc: t!("Меню «Пуск» Windows, виджеты и Phone Link не запускаются; их заменяет панель. Уведомления и ввод текста не затрагиваются.", "The Windows Start menu, widgets and Phone Link do not start; the bar replaces them. Notifications and text input are not touched.", ja: "Windows のスタート メニュー、ウィジェット、Phone Link は起動しません。バーが代わりになります。通知とテキスト入力には影響しません。", pt: "O menu Iniciar do Windows, os widgets e o Phone Link não iniciam; a barra os substitui. Notificações e entrada de texto não são afetadas.", zh: "Windows 开始菜单、小组件和 Phone Link 不会启动，由工具栏代替。通知和文本输入不受影响。"),
            kind: TwKind::Plain,
        },
        Tweak {
            id: boost::Id::Updaters,
            icon: I_TW_UPD,
            title: t!("Один обновлятор через winget", "One updater through winget", ja: "winget による単一のアップデーター", pt: "Um único atualizador via winget", zh: "通过 winget 统一更新"),
            sub: t!("Глушит обновляторы программ; winget обновляет всё раз в неделю", "Silences app updaters; winget updates all apps weekly", ja: "アプリのアップデーターを停止し、winget が週 1 回すべて更新します", pt: "Silencia atualizadores de apps; o winget atualiza tudo toda semana", zh: "关闭各应用的更新程序，winget 每周更新全部应用"),
            desc: t!("Отключает службы и задачи обновления Adobe, Mozilla, Dropbox, CCleaner, Opera, Apple, Zoom и OneDrive; winget обновляет все программы раз в неделю. Браузеры продолжают обновляться сами.", "Disables updater services and tasks of Adobe, Mozilla, Dropbox, CCleaner, Opera, Apple, Zoom and OneDrive; winget updates every app once a week. Browsers keep updating themselves.", ja: "Adobe、Mozilla、Dropbox、CCleaner、Opera、Apple、Zoom、OneDrive の更新サービスとタスクを無効にし、winget がすべてのアプリを週 1 回更新します。ブラウザーは自分で更新を続けます。", pt: "Desativa serviços e tarefas de atualização de Adobe, Mozilla, Dropbox, CCleaner, Opera, Apple, Zoom e OneDrive; o winget atualiza todos os apps uma vez por semana. Os navegadores continuam se atualizando sozinhos.", zh: "停用 Adobe、Mozilla、Dropbox、CCleaner、Opera、Apple、Zoom 和 OneDrive 的更新服务与任务，由 winget 每周更新所有应用。浏览器仍会自行更新。"),
            kind: TwKind::Plain,
        },
        Tweak {
            id: boost::Id::Defender,
            icon: I_TW_DEF,
            title: t!("Исключения Defender для сборок и игр", "Defender exclusions for builds and games", ja: "ビルドとゲーム用の Defender 除外", pt: "Exclusões do Defender para builds e jogos", zh: "为编译和游戏设置 Defender 排除项"),
            sub: t!("Не проверяет cargo, npm, pip и библиотеки игр", "Skips scanning cargo, npm, pip and game libraries", ja: "cargo、npm、pip、ゲーム ライブラリをスキャンしません", pt: "Não verifica cargo, npm, pip nem bibliotecas de jogos", zh: "不扫描 cargo、npm、pip 和游戏库"),
            desc: t!("Defender перестаёт проверять кэши cargo, rustup, npm, pip, NuGet, Gradle и библиотеки Steam/Epic, а также cargo.exe и rustc.exe. Сборки и загрузка игр ускоряются, но эти папки не проверяются.", "Defender stops scanning the caches of cargo, rustup, npm, pip, NuGet, Gradle and the Steam/Epic libraries, and cargo.exe and rustc.exe. Builds and game loading get faster, but those folders are not scanned.", ja: "Defender は cargo、rustup、npm、pip、NuGet、Gradle のキャッシュ、Steam/Epic のライブラリ、cargo.exe と rustc.exe をスキャンしなくなります。ビルドとゲームの読み込みは速くなりますが、これらのフォルダーはスキャンされません。", pt: "O Defender deixa de verificar os caches de cargo, rustup, npm, pip, NuGet, Gradle e as bibliotecas Steam/Epic, além de cargo.exe e rustc.exe. Builds e carregamento de jogos ficam mais rápidos, mas essas pastas não são verificadas.", zh: "Defender 不再扫描 cargo、rustup、npm、pip、NuGet、Gradle 的缓存、Steam/Epic 游戏库以及 cargo.exe 和 rustc.exe。编译和游戏加载会更快，但这些文件夹不会被扫描。"),
            kind: TwKind::Admin,
        },
        Tweak {
            id: boost::Id::Ntfs,
            icon: I_TW_NTFS,
            title: t!("Быстрее NTFS", "Faster NTFS", ja: "高速な NTFS", pt: "NTFS mais rápido", zh: "更快的 NTFS"),
            sub: t!("Без записи времени доступа и коротких имён 8.3", "No last-access writes and no 8.3 short names", ja: "最終アクセス時刻の書き込みと 8.3 短い名前を停止", pt: "Sem gravação de último acesso e sem nomes curtos 8.3", zh: "不写入最后访问时间，不生成 8.3 短文件名"),
            desc: t!("NTFS перестаёт записывать время последнего доступа при каждом чтении и создавать короткие имена 8.3. Вступает в силу после перезагрузки.", "NTFS stops writing the last-access time on every read and creating 8.3 short names. Takes effect after a reboot.", ja: "NTFS は読み取りのたびに最終アクセス時刻を書き込むことと、8.3 短い名前の作成をやめます。再起動後に有効になります。", pt: "O NTFS deixa de gravar a hora do último acesso a cada leitura e de criar nomes curtos 8.3. Entra em vigor após reiniciar.", zh: "NTFS 不再在每次读取时写入最后访问时间，也不再创建 8.3 短文件名。重启后生效。"),
            kind: TwKind::Reboot,
        },
        Tweak {
            id: boost::Id::Dns,
            icon: I_TW_ADS,
            title: t!("Блокировка рекламы", "Block ads", ja: "広告をブロック", pt: "Bloquear anúncios", zh: "屏蔽广告"),
            sub: t!("Около 170 рекламных и трекерных доменов через файл hosts", "About 170 ad and tracker domains, via the hosts file", ja: "hosts ファイル経由で約 170 の広告・トラッカー ドメイン", pt: "Cerca de 170 domínios de anúncios e rastreadores, via arquivo hosts", zh: "通过 hosts 文件屏蔽约 170 个广告和跟踪域名"),
            desc: t!("Около 170 рекламных и трекерных доменов никуда не ведут через файл hosts. Домены Microsoft не трогаются.", "About 170 ad and tracker domains lead nowhere through the hosts file. Microsoft domains are left alone.", ja: "約 170 の広告・トラッカー ドメインは hosts ファイルによりどこにも接続されません。Microsoft のドメインはそのままです。", pt: "Cerca de 170 domínios de anúncios e rastreadores não levam a lugar nenhum pelo arquivo hosts. Os domínios da Microsoft não são alterados.", zh: "约 170 个广告和跟踪域名通过 hosts 文件无法访问。Microsoft 域名不受影响。"),
            kind: TwKind::Plain,
        },
        Tweak {
            id: boost::Id::Background,
            icon: I_TW_BG,
            title: t!("Меньше фоновой работы", "Less background work", ja: "バックグラウンド処理を減らす", pt: "Menos trabalho em segundo plano", zh: "减少后台活动"),
            sub: t!("Приложения Store не работают в фоне, без раздачи обновлений и задержки автозагрузки", "Store apps stay out of the background, no update sharing, no startup delay", ja: "ストア アプリのバックグラウンド実行、更新の共有、スタートアップの遅延をなくします", pt: "Apps da Store fora do segundo plano, sem compartilhar atualizações e sem atraso na inicialização", zh: "商店应用不在后台运行，不分享更新，启动无延迟"),
            desc: t!("Приложения Store не работают в фоне (закрытые не присылают уведомлений), Windows не раздаёт обновления другим компьютерам через ваш интернет, программы автозагрузки стартуют без задержки ~10 с.", "Store apps stay out of the background (closed ones send no notifications), Windows does not share updates with other PCs over your connection, startup apps start without the ~10 s delay.", ja: "ストア アプリをバックグラウンドで実行せず (閉じたアプリは通知を送りません)、Windows は回線経由で他の PC と更新を共有せず、スタートアップ アプリは約 10 秒の遅延なしで起動します。", pt: "Apps da Store ficam fora do segundo plano (os fechados não enviam notificações), o Windows não compartilha atualizações com outros PCs pela sua conexão e os apps de inicialização abrem sem o atraso de ~10 s.", zh: "商店应用不在后台运行（已关闭的应用不发送通知），Windows 不通过你的网络向其他电脑分享更新，启动应用不再延迟约 10 秒。"),
            kind: TwKind::Admin,
        },
        Tweak {
            id: boost::Id::Vbs,
            icon: I_TW_VBS,
            title: t!("Выключить VBS и целостность памяти", "Turn off VBS and memory integrity", ja: "VBS とメモリ整合性をオフ", pt: "Desligar VBS e integridade de memória", zh: "关闭 VBS 和内存完整性"),
            sub: t!("Игры быстрее на 5–10%, защита ядра слабее; спрашивает перед включением", "Games 5-10% faster, weaker kernel protection; asks first", ja: "ゲームが 5～10% 速くなりますが、カーネルの保護は弱くなります。事前に確認します", pt: "Jogos 5-10% mais rápidos, kernel menos protegido; pergunta antes", zh: "游戏快 5-10%，内核防护变弱；开启前会询问"),
            desc: t!("Игры обычно на 5–10% быстрее, но защита ядра от вредоносных драйверов слабее (и Credential Guard, если он был). После перезагрузки. Не действует, если VBS закреплён в UEFI.", "Games are usually 5-10% faster, but the kernel is less protected from malicious drivers (and Credential Guard is off, if it was on). After a reboot. Has no effect when VBS is locked in UEFI.", ja: "ゲームは通常 5～10% 速くなりますが、悪意のあるドライバーからのカーネル保護は弱くなります (Credential Guard も無効)。再起動後に有効。UEFI で VBS がロックされている場合は効果がありません。", pt: "Jogos costumam ficar 5-10% mais rápidos, mas o kernel fica menos protegido contra drivers maliciosos (e o Credential Guard é desligado, se estava ativo). Após reiniciar. Sem efeito se o VBS estiver travado na UEFI.", zh: "游戏通常快 5-10%，但内核对恶意驱动的防护变弱（若启用了 Credential Guard 也会关闭）。重启后生效。若 VBS 在 UEFI 中锁定则无效。"),
            kind: TwKind::Reboot,
        },
    ]
});

impl Tm {
    // -----------------------------------------------------------------------------------------------------------------
    // Speed

    pub(super) fn page_speed(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, body: Rect) {
        use boost::Id as B;
        let area = Rect::new(body.x, body.y, body.w, body.h);
        let mut sc = std::mem::take(&mut self.speed_sc);
        let mv = self.mem_view();
        let auto_on = self.boost_on(B::MemAuto);
        let (game, work) = (self.boost_on(B::Game), self.boost_on(B::Work));
        let prof = if game { 1 } else if work { 2 } else { 0 };
        let tw_open = self.tw_open.clone();
        let tw_state: Vec<bool> = TWEAKS.iter().map(|t| self.boost_on(t.id)).collect();
        let admin = self.d.is_admin;
        let mut extra = 0.0;
        for &i in &tw_open {
            extra += 16.0 + 18.6 * (TWEAKS[i].desc.chars().count() as f32 * 6.4 / 640.0).ceil().max(1.0);
        }
        let content = 24.0 + 88.0 + 20.0 + 153.0 + 20.0 + 24.0 + 304.0 + extra + 24.0;
        scroll(c, f, ID_SCROLL_SPEED, area, &mut sc, content, |c, f, v| {
            let x = area.x + 24.0;
            let w = area.w - 48.0;
            let mut y = v.at(0.0);
            // Profile
            c.text(t!("Профиль", "Profile", ja: "プロファイル", pt: "Perfil", zh: "配置"), Rect::new(x, y, 200.0, 16.0), Font::new(13.0, 600), T1, Align::Start);
            c.text(t!("Только один сразу · обратное переключение всё возвращает", "Only one at a time · switching back restores everything", ja: "同時に 1 つのみ · 戻すとすべて元に戻ります", pt: "Só um por vez · voltar restaura tudo", zh: "一次只能选一个 · 切换回来会恢复一切"), Rect::new(x, y, w, 16.0), F12, T3, Align::End);
            y += 16.0 + 8.0;
            let pw = (w - 16.0) / 3.0;
            let profs = [
                (t!("Обычный", "Normal", ja: "通常", pt: "Normal", zh: "普通"), I_POWER, t!("Ничего не приостановлено", "Nothing is paused", ja: "何も停止しません", pt: "Nada é pausado", zh: "不暂停任何东西")),
                (t!("Игра", "Game", ja: "ゲーム", pt: "Jogo", zh: "游戏"), I_GAME_P, t!("Приостанавливает обновления, телеметрию, облачную синхронизацию", "Pauses updates, telemetry, cloud sync", ja: "更新、テレメトリ、クラウド同期を一時停止", pt: "Pausa atualizações, telemetria e sincronização na nuvem", zh: "暂停更新、遥测和云同步")),
                (t!("Работа", "Work", ja: "仕事", pt: "Trabalho", zh: "工作"), I_WORK_P, t!("Закрывает лаунчеры игр и Game Bar", "Closes game launchers and Game Bar", ja: "ゲーム ランチャーと Game Bar を閉じます", pt: "Fecha os launchers de jogos e a Game Bar", zh: "关闭游戏启动器和 Game Bar")),
            ];
            for (k, (title, icon, sub)) in profs.iter().enumerate() {
                let r = Rect::new(x + k as f32 * (pw + 8.0), y, pw, 64.0);
                let on = k == prof;
                let hot = f.focusable(ID_PROF + k as Id, r);
                f.hand();
                let t = f.tween(ID_PROF + k as Id, 2, f32::from(on), 200, EASE);
                c.fill(r, 14.0, CARD.mix(accent().alpha(0.10), t));
                c.ring(r, 14.0, 1.0, ink(0.05 * (1.0 - t)));
                if t > 0.0 {
                    c.ring(r, 14.0, 1.5, accent().alpha(0.7 * t));
                }
                if hot.hover > 0.0 {
                    c.fill(r, 14.0, Rgba::pure_white(0.04 * hot.hover));
                }
                let tile_r = Rect::new(r.x + 14.0, r.cy() - 18.0, 36.0, 36.0);
                c.fill(tile_r, 10.0, ink(0.06).mix(accent().alpha(0.2), t));
                c.icon(icon, (tile_r.cx(), tile_r.cy()), 18.0, 1.9, T2.mix(acc_text(), t), 0.0);
                c.text(title, Rect::new(tile_r.x + 48.0, r.cy() - 18.0, r.w - 48.0 - 14.0 - 36.0 - 18.0, 18.0), Font::new(13.0, 600), T1, Align::Start);
                c.text_fit(sub, Rect::new(tile_r.x + 48.0, r.cy() + 1.0, r.w - 14.0 - 36.0 - 48.0 - 18.0 - 14.0, 17.0), F12, T3, Align::Start);
                let rc = (r.x + r.w - 14.0 - 9.0, r.cy());
                c.ring(Rect::new(rc.0 - 8.0, rc.1 - 8.0, 16.0, 16.0), 8.0, 1.5, ink(0.25).mix(accent(), t));
                if t > 0.0 {
                    c.circle(rc.0, rc.1, 4.5 * t, accent());
                }
            }
            y += 64.0 + 20.0;
            // Memory
            c.text(t!("Память", "Memory", ja: "メモリ", pt: "Memória", zh: "内存"), Rect::new(x, y, 200.0, 16.0), Font::new(13.0, 600), T1, Align::Start);
            y += 16.0 + 8.0;
            let card = Rect::new(x, y, w, 129.0);
            c.fill(card, 14.0, CARD);
            c.ring(card, 14.0, 1.0, ink(0.05));
            let btn_l = t!("Очистить кэш", "Clear cache", ja: "キャッシュを消去", pt: "Limpar cache", zh: "清除缓存");
            let bw = c.measure(btn_l, F13M).ceil() + 28.0;
            let bar = Rect::new(card.x + 16.0, card.y + 16.0, card.w - 32.0 - bw - 16.0, 10.0);
            c.fill(bar, 5.0, ink(0.06));
            let tot = mv.total.max(1) as f32;
            let uw = bar.w * mv.used as f32 / tot;
            c.fill(Rect::new(bar.x, bar.y, uw, 10.0), 5.0, accent());
            let cw = bar.w * mv.standby as f32 / tot;
            if cw > 0.0 {
                c.fill(Rect::new(bar.x + uw + 2.0, bar.y, cw, 10.0), 5.0, accent().alpha(0.4));
            }
            let ly = bar.y + 10.0 + 10.0;
            let mut lx = bar.x;
            let in_use = t!("Используется", "In use", ja: "使用中", pt: "Em uso", zh: "使用中");
            let stand = t!("Кэш в режиме ожидания", "Standby cache", ja: "スタンバイ キャッシュ", pt: "Cache em espera", zh: "备用缓存");
            let free_l = t!("Свободно", "Free", ja: "空き", pt: "Livre", zh: "可用");
            for (k, (label, val, dot)) in [(in_use, Self::gb(mv.used), 0), (stand, Self::gb(mv.standby), 1), (free_l, Self::gb(mv.free), 2)].iter().enumerate() {
                let _ = k;
                match dot {
                    0 => c.circle(lx + 4.0, ly + 8.0, 4.0, accent()),
                    1 => c.circle(lx + 4.0, ly + 8.0, 4.0, accent().alpha(0.4)),
                    _ => c.ring(Rect::new(lx + 0.75, ly + 4.75, 6.5, 6.5), 3.25, 1.5, T3),
                }
                let lw = c.measure(label, F12).ceil();
                c.text(label, Rect::new(lx + 14.0, ly, lw + 2.0, 16.0), F12, T2, Align::Start);
                let vw = c.measure(val, Font::new(12.0, 600).tabular()).ceil();
                c.text(val, Rect::new(lx + 14.0 + lw + 6.0, ly, vw + 2.0, 16.0), Font::new(12.0, 600).tabular(), T1, Align::Start);
                lx += 14.0 + lw + 6.0 + vw + 18.0;
            }
            // clear button
            let b = Rect::new(card.x + card.w - 16.0 - bw, card.y + 16.0, bw, 34.0);
            let hot = f.focusable(ID_MEM_CLEAR, b);
            f.hand();
            c.transformed(b.cx(), b.cy(), 1.0 - 0.03 * hot.press, 0.0, 0.0, |c| {
                c.fill(b, 10.0, T1.mix(Rgba::pure_white(1.0), 0.0));
                if hot.hover > 0.0 {
                    c.fill(b, 10.0, Rgba::pure_white(0.08 * hot.hover));
                }
                c.text(btn_l, b, F13M, INV, Align::Center);
            });
            c.fill(Rect::new(card.x + 16.0, card.y + 65.0, card.w - 32.0, 1.0), 0.0, ink(0.06));
            let ry = card.y + 96.5;
            c.text(t!("Очищать автоматически, когда памяти мало", "Clear automatically when memory runs short", ja: "メモリが不足したら自動で消去", pt: "Limpar automaticamente quando a memória estiver baixa", zh: "内存不足时自动清除"), Rect::new(card.x + 16.0, ry - 16.5, card.w - 100.0, 16.0), F13M, T1, Align::Start);
            c.text_fit(t!("Когда свободно меньше 5% и кэш больше 1 ГБ · не чаще раза в минуту · работает, пока работает панель", "When less than 5% is free and the cache holds over 1 GB · at most once a minute · works while the bar runs", ja: "空きが 5% 未満でキャッシュが 1 GB を超えたとき · 1 分に 1 回まで · バーの動作中のみ", pt: "Quando há menos de 5% livre e o cache passa de 1 GB · no máximo uma vez por minuto · funciona enquanto a barra roda", zh: "可用内存低于 5% 且缓存超过 1 GB 时 · 每分钟最多一次 · 工具栏运行时有效"), Rect::new(card.x + 16.0, ry + 1.5, card.w - 100.0, 15.0), F12, T3, Align::Start);
            switch(c, f, ID_MEM_AUTO, card.x + card.w - 16.0 - 36.0, ry, auto_on);
            y += 129.0 + 20.0;
            // Tweaks
            c.text(t!("Твики", "Tweaks", ja: "チューニング", pt: "Ajustes", zh: "调整"), Rect::new(x, y, 200.0, 16.0), Font::new(13.0, 600), T1, Align::Start);
            c.text(t!("Нажмите на строку, чтобы узнать подробности", "Click a row for details", ja: "行をクリックすると詳細を表示します", pt: "Clique em uma linha para ver detalhes", zh: "点击一行查看详情"), Rect::new(x, y, w, 16.0), F12, T3, Align::End);
            y += 16.0 + 8.0;
            let mut total_h = 0.0;
            for (i, tw) in TWEAKS.iter().enumerate() {
                let open = tw_open.contains(&i);
                let lines = if open { (c.measure(tw.desc, F12) / 640.0).ceil().max(1.0) } else { 0.0 };
                total_h += if i == 0 { 60.0 } else { 61.0 } + if open { 16.0 + lines * 18.6 } else { 0.0 };
            }
            let box_r = Rect::new(x, y, w, total_h);
            c.fill(box_r, 14.0, CARD);
            c.ring(box_r, 14.0, 1.0, ink(0.05));
            let mut ty = y;
            for (i, tw) in TWEAKS.iter().enumerate() {
                let open = tw_open.contains(&i);
                let lines = if open { (c.measure(tw.desc, F12) / 640.0).ceil().max(1.0) } else { 0.0 };
                let h = if i == 0 { 60.0 } else { 61.0 } + if open { 16.0 + lines * 18.6 } else { 0.0 };
                let row = Rect::new(x, ty + if i == 0 { 0.0 } else { 1.0 }, w, 60.0);
                if i > 0 {
                    c.fill(Rect::new(x, ty, w, 1.0), 0.0, ink(0.05));
                }
                let hot = f.focusable(ID_TWEAK + 2 * i as Id, row);
                f.hand();
                c.fill(row, if i == 0 { 14.0 } else { 0.0 }, ink(0.03 * hot.hover));
                let on = tw_state[i];
                let t = f.tween(ID_TWEAK + 2 * i as Id, 3, f32::from(on), 200, EASE);
                let tr = Rect::new(x + 16.0, row.cy() - 16.0, 32.0, 32.0);
                c.fill(tr, 9.0, ink(0.06).mix(accent().alpha(0.2), t));
                c.icon(tw.icon, (tr.cx(), tr.cy()), 16.0, 1.9, T2.mix(acc_text(), t), 0.0);
                let tag = match tw.kind {
                    TwKind::Admin if !on && !admin => Some((t!("Нужен администратор", "Needs admin", ja: "管理者が必要", pt: "Requer administrador", zh: "需要管理员"), look::amber_soft(0.12), look::AMBER)),
                    TwKind::Admin if !on => Some((t!("Нужен администратор", "Needs admin", ja: "管理者が必要", pt: "Requer administrador", zh: "需要管理员"), look::amber_soft(0.12), look::AMBER)),
                    TwKind::Reboot if on => Some((t!("После перезагрузки", "After reboot", ja: "再起動後", pt: "Após reiniciar", zh: "重启后生效"), ink(0.07), T2)),
                    _ => None,
                };
                let sw_x = x + w - 16.0 - 36.0;
                let chev_x = sw_x - 12.0 - 14.0;
                let mut right = chev_x - 12.0;
                if let Some((label, bg, fg)) = tag {
                    let pw = c.measure(label, F12M).ceil() + 16.0;
                    pill(c, right - pw, row.cy(), label, bg, fg, None, false);
                    right -= pw + 12.0;
                }
                c.text(tw.title, Rect::new(tr.x + 44.0, row.cy() - 19.0, (right - tr.x - 44.0).max(0.0), 18.0), F13M, T1, Align::Start);
                c.text_fit(tw.sub, Rect::new(tr.x + 44.0, row.cy() + 1.0, (right - tr.x - 44.0).max(0.0), 17.0), F12, T3, Align::Start);
                let turn = f.tween(ID_TWEAK + 2 * i as Id, 4, f32::from(open), 250, SPRING);
                c.icon(I_CHEV_DOWN, (chev_x + 7.0, row.cy()), 14.0, 2.2, T3, 180.0 * turn);
                switch(c, f, ID_TWEAK + 2 * i as Id + 1, sw_x, row.cy(), on);
                if open {
                    c.text_wrapped(tw.desc, Rect::new(x + 60.0, row.y + 60.0, 640.0f32.min(w - 76.0), h - 60.0), F12, T2, 18.6, 0);
                }
                ty += h;
            }
        });
        self.speed_sc = sc;
    }
}
