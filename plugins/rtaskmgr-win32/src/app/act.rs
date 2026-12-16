//! The menus of a row and of "More", and the actions behind them (end, suspend, services, startup entries, boost,
//! export) with their toasts and their questions.
use super::*;
use crate::store::RuleAct;

/// What the toast of a priority rule says: the program and the priority it keeps (`chrome.exe → Below normal`).
fn priority_toast(name: &str, class: u32) -> String {
    format!("{name} \u{2192} {}", sys::PRIORITIES.iter().find(|p| p.1 == class).map_or("\u{2014}", |p| p.0))
}

impl Tm {
    // ---------------------------------------------------------------------------------------------------------------
    // menus

    pub fn row_menu(&mut self) -> Vec<MenuItem> {
        let acts = std::cell::RefCell::new(Vec::new());
        let it = |label: &str, icon: &'static str, a: Act, kbd: &str, danger: bool| -> MenuItem {
            acts.borrow_mut().push(a);
            let mut m = MenuItem::new(label).icon(icon).kbd(kbd);
            if danger {
                m = m.danger();
            }
            m
        };
        let items = match self.page {
            Page::Processes | Page::Users | Page::Details => {
                let (expandable, expanded, pids) = self.selected_row().map(|r| (r.expandable, r.expanded, r.pids.clone())).unwrap_or_default();
                let mut v = Vec::new();
                if expandable {
                    v.push(it(if expanded { t!("Свернуть", "Collapse", ja: "折りたたむ", pt: "Recolher", zh: "折叠") } else { t!("Развернуть", "Expand", ja: "展開", pt: "Expandir", zh: "展开") }, crate::look::I_EXPAND, Act::Toggle, "", false));
                    v.push(MenuItem::sep());
                }
                let eco = !pids.is_empty() && pids.iter().all(|p| self.d.efficiency.contains(p));
                let susp = !pids.is_empty() && pids.iter().all(|p| self.d.suspended.contains(p));
                v.push(it(t!("Снять задачу", "End task", ja: "タスクの終了", pt: "Finalizar tarefa", zh: "结束任务"), crate::look::I_END, Act::EndTask, "Del", true));
                v.push(it(t!("Завершить дерево процессов", "End process tree", ja: "プロセス ツリーの終了", pt: "Finalizar árvore de processos", zh: "结束进程树"), crate::look::I_TREE, Act::EndTree, "", true));
                v.push(it(if eco { t!("Выключить режим эффективности", "Turn off efficiency mode", ja: "効率モードをオフにする", pt: "Desligar o modo de eficiência", zh: "关闭能效模式") } else { t!("Режим эффективности", "Efficiency mode", ja: "効率モード", pt: "Modo de eficiência", zh: "能效模式") }, crate::look::I_LEAF, Act::Efficiency, "", false));
                v.push(if susp { it(t!("Возобновить", "Resume", ja: "再開", pt: "Retomar", zh: "继续"), crate::look::I_START, Act::Suspend(false), "", false) } else { it(t!("Приостановить", "Suspend", ja: "中断", pt: "Suspender", zh: "挂起"), crate::look::I_PAUSE, Act::Suspend(true), "", false) });
                v.push(MenuItem::sep());
                let prio = pids.first().map(|&p| self.m.priority_name(p)).unwrap_or_default();
                let mut sub = Vec::new();
                for p in sys::PRIORITIES.iter().rev() {
                    acts.borrow_mut().push(Act::Prio(p.1));
                    sub.push(MenuItem::new(p.0).radio(p.0 == prio));
                }
                v.push(MenuItem::new(t!("Приоритет", "Priority", ja: "優先度", pt: "Prioridade", zh: "优先级")).icon(crate::look::I_PRIO).submenu(sub));
                v.push(self.always_priority_item(&pids, &acts));
                acts.borrow_mut().push(Act::Affinity(false));
                acts.borrow_mut().push(Act::Affinity(true));
                let sub = vec![MenuItem::new(t!("Все ядра", "All cores", ja: "すべてのコア", pt: "Todos os núcleos", zh: "所有核心")).radio(true), MenuItem::new(t!("Только половина ядер", "Half of the cores only", ja: "コアの半分のみ", pt: "Apenas metade dos núcleos", zh: "仅一半核心")).radio(false)];
                v.push(MenuItem::new(t!("Ядра процессора", "CPU cores", ja: "CPU コア", pt: "Núcleos da CPU", zh: "CPU 核心")).icon(crate::look::I_CORE).submenu(sub));
                v.push(MenuItem::sep());
                v.push(it(t!("Открыть расположение файла", "Open file location", ja: "ファイルの場所を開く", pt: "Abrir local do arquivo", zh: "打开文件所在位置"), crate::look::I_FOLDER, Act::OpenDir, "", false));
                v.push(it(t!("Копировать командную строку", "Copy command line", ja: "コマンド ラインをコピー", pt: "Copiar linha de comando", zh: "复制命令行"), crate::look::I_COPY, Act::CopyCmd, "", false));
                v.push(MenuItem::sep());
                acts.borrow_mut().push(Act::RuleLower);
                acts.borrow_mut().push(Act::RuleNotify);
                let sub = vec![
                    MenuItem::new(t!("Понижать приоритет при ЦП > 25% дольше 60 с", "Lower priority if CPU > 25% for 60 s", ja: "CPU > 25% が 60 秒続いたら優先度を下げる", pt: "Reduzir a prioridade se CPU > 25% por 60 s", zh: "CPU > 25% 持续 60 秒则降低优先级")),
                    MenuItem::new(t!("Уведомлять при ЦП > 25% дольше 60 с", "Notify if CPU > 25% for 60 s", ja: "CPU > 25% が 60 秒続いたら通知", pt: "Avisar se CPU > 25% por 60 s", zh: "CPU > 25% 持续 60 秒则通知")),
                ];
                v.push(MenuItem::new(t!("Добавить правило", "Add rule", ja: "ルールを追加", pt: "Adicionar regra", zh: "添加规则")).icon(crate::look::I_RULE).submenu(sub));
                v
            }
            Page::Services => vec![it(t!("Запустить службу", "Start service", ja: "サービスを開始", pt: "Iniciar serviço", zh: "启动服务"), crate::look::I_START, Act::SvcStart, "", false), it(t!("Остановить службу", "Stop service", ja: "サービスを停止", pt: "Parar serviço", zh: "停止服务"), crate::look::I_STOP, Act::SvcStop, "", true)],
            Page::Startup => vec![
                it(t!("Включить", "Enable", ja: "有効にする", pt: "Ativar", zh: "启用"), crate::look::I_CHECK, Act::StartEnable, "", false),
                it(t!("Отключить", "Disable", ja: "無効にする", pt: "Desativar", zh: "禁用"), crate::look::I_END, Act::StartDisable, "", false),
                MenuItem::sep(),
                it(t!("Открыть расположение файла", "Open file location", ja: "ファイルの場所を開く", pt: "Abrir local do arquivo", zh: "打开文件所在位置"), crate::look::I_FOLDER, Act::OpenDir, "", false),
            ],
            Page::Rules => {
                let rule = self.selected_rule();
                let mut v = Vec::new();
                if let Some(RuleAct::Priority(cur)) = rule.map(|r| r.act) {
                    v.push(Self::priority_submenu(&acts, Some(cur), t!("Приоритет", "Priority", ja: "優先度", pt: "Prioridade", zh: "优先级")).icon(crate::look::I_PRIO));
                }
                let on = rule.is_none_or(|r| r.enabled);
                v.push(it(if on { t!("Выключить правило", "Turn rule off", ja: "ルールをオフにする", pt: "Desligar regra", zh: "关闭规则") } else { t!("Включить правило", "Turn rule on", ja: "ルールをオンにする", pt: "Ligar regra", zh: "开启规则") }, crate::look::I_POWER, Act::RuleToggle, "", false));
                v.push(MenuItem::sep());
                v.push(it(t!("Удалить правило", "Delete rule", ja: "ルールを削除", pt: "Excluir regra", zh: "删除规则"), crate::look::I_TRASH, Act::RuleDelete, "", true));
                v
            }
            _ => vec![],
        };
        self.menu_acts = acts.into_inner();
        items
    }

    /// "Priority" of the rule's menu and "Always use priority" of the process menu: the five classes, the highest first (as the
    /// "Priority" of the process menu has them), the one in `cur` ticked.
    fn priority_submenu(acts: &std::cell::RefCell<Vec<Act>>, cur: Option<u32>, label: &str) -> MenuItem {
        let mut sub = Vec::new();
        for p in sys::PRIORITIES.iter().rev() {
            acts.borrow_mut().push(Act::RulePrio(p.1));
            sub.push(MenuItem::new(p.0).radio(cur == Some(p.1)));
        }
        MenuItem::new(label).submenu(sub)
    }

    /// "Always use priority" for the picked process: the classes (the one the program's rule keeps is ticked, and "Don't set" ends the
    /// rule), or the row greyed with the reason when no rule can be made for the pick (Windows keeps the program's priority, or the
    /// pick is several programs).
    fn always_priority_item(&self, pids: &[u32], acts: &std::cell::RefCell<Vec<Act>>) -> MenuItem {
        let label = t!("Всегда использовать приоритет", "Always use priority", ja: "常に使用する優先度", pt: "Sempre usar prioridade", zh: "始终使用优先级");
        let why = match rule_target(&self.d.procs, pids) {
            RuleTarget::Program(name) => {
                let rule = self.d.rules.iter().find(|r| r.proc == name && matches!(r.act, RuleAct::Priority(_)));
                let cur = rule.filter(|r| r.enabled).and_then(|r| if let RuleAct::Priority(c) = r.act { Some(c) } else { None });
                let mut item = Self::priority_submenu(acts, cur, label);
                if rule.is_some() {
                    acts.borrow_mut().push(Act::RuleNone);
                    item.sub.push(MenuItem::new(t!("Не задавать", "Don\u{2019}t set", ja: "設定しない", pt: "Não definir", zh: "不设置")));
                }
                return item.icon(crate::look::I_CLOCK);
            }
            RuleTarget::System(_) => t!("Системный процесс", "System process", ja: "システム プロセス", pt: "Processo do sistema", zh: "系统进程"),
            RuleTarget::Several => t!("Несколько программ", "Several programs", ja: "複数のプログラム", pt: "Vários programas", zh: "多个程序"),
        };
        acts.borrow_mut().push(Act::Nothing);
        MenuItem::new(label).icon(crate::look::I_CLOCK).kbd(why).disabled(true)
    }

    pub fn more_menu(&mut self) -> Vec<MenuItem> {
        let mut acts = Vec::new();
        let mut it = |label: &str, icon: &'static str, a: Act| -> MenuItem {
            acts.push(a);
            MenuItem::new(label).icon(icon)
        };
        let theme = self.d.cfg.theme;
        let mut v = vec![
            it(t!("Запустить новую задачу", "Run new task", ja: "新しいタスクの実行", pt: "Executar nova tarefa", zh: "运行新任务"), crate::look::I_PLUS, Act::RunTask),
            it(t!("Экспорт в CSV", "Export to CSV", ja: "CSV にエクスポート", pt: "Exportar para CSV", zh: "导出为 CSV"), crate::look::I_CSV, Act::Export),
            it(t!("Что тормозит", "What's slow", ja: "遅い原因", pt: "O que está lento", zh: "什么在变慢"), crate::look::NAV_SLOW, Act::Go(Page::Insights)),
            MenuItem::sep(),
        ];
        acts.extend([Act::SetTheme(0), Act::SetTheme(1), Act::SetTheme(2)]);
        let sub = vec![
            MenuItem::new(t!("Светлая", "Light", ja: "ライト", pt: "Claro", zh: "浅色")).radio(theme == 0),
            MenuItem::new(t!("Тёмная", "Dark", ja: "ダーク", pt: "Escuro", zh: "深色")).radio(theme == 1),
            MenuItem::new(t!("Системная", "System", ja: "システム", pt: "Sistema", zh: "系统")).radio(theme == 2),
        ];
        v.push(MenuItem::new(t!("Тема", "Theme", ja: "テーマ", pt: "Tema", zh: "主题")).icon(crate::look::I_THEME).submenu(sub));
        acts.push(Act::Go(Page::Settings));
        v.push(MenuItem::new(t!("Параметры", "Settings", ja: "設定", pt: "Configurações", zh: "设置")).icon(crate::look::NAV_SET));
        if !self.d.is_admin {
            acts.push(Act::RelaunchAdmin);
            v.push(MenuItem::sep());
            v.push(MenuItem::new(t!("Перезапустить от имени администратора", "Restart as administrator", ja: "管理者として再起動", pt: "Reiniciar como administrador", zh: "以管理员身份重启")).icon(crate::look::I_SHIELD));
        }
        self.menu_acts = acts;
        v
    }

    // ---------------------------------------------------------------------------------------------------------------
    // actions (what the old window did, with its toasts and its questions)

    /// A menu, a button or the tray asked for `act`.
    pub fn do_act(&mut self, act: Act, cx: &mut Cx) {
        match act {
            Act::ShowWindow => return self.show_window(cx),
            Act::Exit => {
                self.quitting = true;
                return cx.close_window();
            }
            Act::RelaunchAdmin => {
                self.save_settings(); // the new instance reads them at start: same page, same columns
                if self.m.relaunch_admin() {
                    self.quitting = true;
                    return cx.close_window();
                }
                return self.say(t!("Запуск от имени администратора отменён", "Running as administrator was cancelled", ja: "管理者としての実行がキャンセルされました", pt: "A execução como administrador foi cancelada", zh: "已取消以管理员身份运行"), crate::look::DOT_WARN);
            }
            Act::Go(p) => return self.go_page(p),
            Act::RunTask => return self.open_run(cx),
            Act::SetTheme(th) => {
                self.d.cfg.theme = th;
                if th == 2 {
                    style::set_light(!self.m.system_dark());
                }
                self.apply_theme();
                return self.save_settings();
            }
            Act::ToggleTray => {
                let on = {
                    let d = &mut self.d;
                    d.cfg.to_tray = !d.cfg.to_tray;
                    d.cfg.tray_asked = true;
                    d.cfg.to_tray
                };
                self.say(if on { t!("Закрытие окна будет сворачивать в трей", "Closing the window will minimize to tray", ja: "ウィンドウを閉じるとトレイに最小化されます", pt: "Fechar a janela vai minimizar para a bandeja", zh: "关闭窗口将最小化到托盘") } else { t!("Закрытие окна завершит программу", "Closing the window will quit the program", ja: "ウィンドウを閉じるとプログラムが終了します", pt: "Fechar a janela vai encerrar o programa", zh: "关闭窗口将退出程序") }, crate::look::DOT_OK);
                self.refresh_tray_menu();
                return self.save_settings();
            }
            Act::ToggleAutostart => {
                let want = !self.m.self_autostart();
                let ok = self.m.set_self_autostart(want);
                let (text, dot) = match (ok, self.m.self_autostart()) {
                    (true, true) => (t!("Программа будет запускаться при входе в Windows (сразу в трей)", "The program will start with Windows (straight to the tray)", ja: "プログラムは Windows と同時に起動します (トレイに直接)", pt: "O programa vai iniciar com o Windows (direto na bandeja)", zh: "程序将随 Windows 启动（直接进托盘）"), crate::look::DOT_OK),
                    (true, false) => (t!("Автозапуск программы отключён", "Autostart is disabled", ja: "自動起動は無効です", pt: "A inicialização automática está desativada", zh: "已禁用自动启动"), crate::look::DOT_OK),
                    _ => (t!("Не удалось изменить автозапуск", "Could not change autostart", ja: "自動起動を変更できませんでした", pt: "Não foi possível alterar a inicialização automática", zh: "无法更改自动启动"), crate::look::DOT_WARN),
                };
                self.say(text, dot);
                self.refresh_tray_menu();
                return;
            }
            Act::ToggleEtw => {
                let (msg, dot) = {
                    if !self.d.is_admin {
                        (t!("Сеть по процессам требует прав администратора — запустите программу от имени администратора", "Per-process network needs administrator rights - run the program as administrator", ja: "プロセスごとのネットワークには管理者権限が必要です。管理者として実行してください", pt: "A rede por processo exige direitos de administrador - execute o programa como administrador", zh: "按进程统计网络需要管理员权限——请以管理员身份运行程序").to_string(), crate::look::DOT_WARN)
                    } else if let Some(s) = self.d.etw.take() {
                        self.m.etw_stop(s);
                        self.d.net.clear();
                        self.d.cfg.etw = false;
                        (t!("Сеть по процессам выключена", "Per-process network is off", ja: "プロセスごとのネットワークはオフです", pt: "A rede por processo está desligada", zh: "按进程统计网络已关闭").to_string(), crate::look::DOT_OK)
                    } else {
                        self.d.etw = self.m.etw_start();
                        self.d.cfg.etw = self.d.etw.is_some();
                        if self.d.etw.is_some() { (t!("Сеть по процессам включена (колонка «Сеть»)", "Per-process network is on ('Network' column)", ja: "プロセスごとのネットワークはオンです (「ネットワーク」列)", pt: "A rede por processo está ligada (coluna 'Rede')", zh: "按进程统计网络已开启（「网络」列）").to_string(), crate::look::DOT_OK) } else { (t!("Не удалось запустить ETW", "Could not start ETW", ja: "ETW を開始できませんでした", pt: "Não foi possível iniciar o ETW", zh: "无法启动 ETW").to_string(), crate::look::DOT_WARN) }
                    }
                };
                self.say(&msg, dot);
                self.refresh_tray_menu();
                return self.save_settings();
            }
            Act::ToggleGpuTemp => {
                self.d.cfg.gpu_temp_always = !self.d.cfg.gpu_temp_always;
                let on = self.d.cfg.gpu_temp_always;
                self.say(if on { t!("Температура GPU читается постоянно", "GPU temperature is read continuously", ja: "GPU 温度を常時読み取ります", pt: "A temperatura da GPU é lida continuamente", zh: "正在持续读取 GPU 温度") } else { t!("Температура GPU читается только на странице GPU", "GPU temperature is read only on the GPU page", ja: "GPU 温度は GPU ページでのみ読み取ります", pt: "A temperatura da GPU é lida só na página da GPU", zh: "仅在 GPU 页面读取 GPU 温度") }, crate::look::DOT_OK);
                return self.save_settings();
            }
            Act::Export => return self.export(),
            Act::CheckSlow => return self.slow_check(),
            Act::ClearHistory => {
                self.m.clear_history();
                self.d.hist.clear();
                self.rebuild();
                return self.say(t!("История использования очищена", "Usage history cleared", ja: "使用履歴を消去しました", pt: "Histórico de uso apagado", zh: "已清除使用历史记录"), crate::look::DOT_OK);
            }
            _ => {}
        }
        let Some(row) = self.selected_row().cloned() else {
            return self.say(t!("Сначала выберите строку в списке", "Select a row in the list first", ja: "先にリストで行を選択してください", pt: "Selecione primeiro uma linha na lista", zh: "请先在列表中选择一行"), crate::look::DOT_WARN);
        };
        if act == Act::Toggle {
            return self.toggle_expand(&row.key);
        }
        match self.page {
            Page::Services => return self.act_service(&row, act),
            Page::Startup => return self.act_startup(&row, act),
            Page::Rules => return self.act_rule(&row, act),
            _ => {}
        }
        self.act_process(&row, act, cx);
    }

    pub(super) fn act_process(&mut self, row: &Row, act: Act, cx: &mut Cx) {
        let mut pids: Vec<u32> = row.pids.iter().copied().filter(|&p| p != 0).collect();
        if pids.is_empty() {
            return;
        }
        if matches!(act, Act::EndTask | Act::EndTree | Act::Suspend(true)) {
            let total = pids.len();
            pids.retain(|&p| self.d.procs.iter().find(|x| x.pid == p).is_none_or(|x| !CRITICAL.contains(&x.name.to_lowercase().as_str())));
            if pids.len() < total {
                self.say(t!("Критичные системные процессы (csrss, lsass, smss и т.п.) защищены и пропущены", "Critical system processes (csrss, lsass, smss, etc.) are protected and skipped", ja: "重要なシステム プロセス (csrss、lsass、smss など) は保護されているためスキップされます", pt: "Processos críticos do sistema (csrss, lsass, smss etc.) são protegidos e ignorados", zh: "关键系统进程（csrss、lsass、smss 等）受保护，将被跳过"), crate::look::DOT_WARN);
                if pids.is_empty() {
                    return;
                }
            }
        }
        if act == Act::EndTree || (act == Act::EndTask && pids.len() > 1) {
            // what cannot be undone is asked first: nothing is ended until the dialog's red button is pressed
            let first = row.cells.first().cloned().unwrap_or_default();
            let name = first.rsplit_once(" (").map_or(first.clone(), |(n, _)| n.to_string());
            let n = pids.len();
            let (title, text, ok) = if act == Act::EndTree {
                (tf!("Завершить «{name}» и всё, что оно запустило?", "End {name} and everything it started?", ja: "{name} と、それが起動したものすべてを終了しますか?", pt: "Finalizar {name} e tudo o que ele iniciou?", zh: "结束 {name} 及其启动的所有进程？"), tf!("Дочерние процессы закроются вместе с «{name}». Несохранённая работа в них будет потеряна.", "Child processes close together with {name}. Unsaved work in them will be lost.", ja: "子プロセスも {name} と一緒に閉じられます。保存していない作業は失われます。", pt: "Os processos filhos fecham junto com {name}. O trabalho não salvo neles será perdido.", zh: "子进程将与 {name} 一起关闭。其中未保存的工作将丢失。"), t!("Завершить дерево", "End process tree", ja: "プロセス ツリーを終了", pt: "Finalizar árvore", zh: "结束进程树").to_string())
            } else {
                (tf!("Завершить все процессы «{name}» ({n})?", "End all {n} {name} processes?", ja: "{name} の {n} 個のプロセスをすべて終了しますか?", pt: "Finalizar todos os {n} processos de {name}?", zh: "结束 {name} 的全部 {n} 个进程？"), tf!("Вся группа закроется сразу. Несохранённая работа в «{name}» будет потеряна.", "The whole group closes at once. Unsaved work in {name} will be lost.", ja: "グループ全体が一度に閉じられます。{name} の保存していない作業は失われます。", pt: "O grupo inteiro fecha de uma vez. O trabalho não salvo em {name} será perdido.", zh: "整个分组将一次性关闭。{name} 中未保存的工作将丢失。"), tf!("Завершить ({n})", "End {n} processes", ja: "{n} 個を終了", pt: "Finalizar {n}", zh: "结束 {n} 个"))
            };
            self.ask = Some(Ask::End(act, pids));
            cx.dialog(TAG_END, Dialog::new(title, text, &[t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"), &ok]).icon(crate::look::I_TREE, true));
            return;
        }
        self.run_process_act(act, &pids, cx);
    }

    /// Does `act` to `pids` (the questions are asked already) and says how it went.
    pub fn run_process_act(&mut self, act: Act, pids: &[u32], cx: &mut Cx) {
        let n = pids.len();
        let report = |me: &mut Self, what: &str, ok: usize| {
            let text = if ok == n { tf!("{what}: готово ({ok})", "{what}: done ({ok})", ja: "{what}: 完了 ({ok})", pt: "{what}: concluído ({ok})", zh: "{what}：完成（{ok}）") } else { tf!("{what}: удалось {ok} из {} — для остальных нужны права администратора{}", "{what}: {ok} of {} succeeded - the rest need administrator rights{}", ja: "{what}: {} 件中 {ok} 件が成功しました。残りは管理者権限が必要です{}", pt: "{what}: {ok} de {} concluídos - o restante exige direitos de administrador{}", zh: "{what}：{ok} 个成功，共 {} 个——其余需要管理员权限{}", n, if me.d.is_admin { "" } else { t!(" (меню «…» → «Перезапустить от имени администратора»)", " (menu '…' → 'Restart as administrator')", ja: " (メニュー「…」→「管理者として再起動」)", pt: " (menu '…' → 'Reiniciar como administrador')", zh: " （菜单「…」→「以管理员身份重启」）") }) };
            me.say(&text, if ok == n { crate::look::DOT_OK } else { crate::look::DOT_WARN });
        };
        match act {
            Act::EndTask => {
                let ok = pids.iter().filter(|&&p| self.m.kill(&self.d, p)).count();
                self.sel = None;
                report(self, t!("Завершение", "Ending", ja: "終了中", pt: "Finalizando", zh: "正在结束"), ok);
            }
            Act::EndTree => {
                let parents: HashMap<u32, u32> = self.d.procs.iter().map(|p| (p.pid, p.ppid)).collect();
                let all = descendants(&parents, pids);
                let ok = all.iter().filter(|&&p| self.m.kill(&self.d, p)).count();
                self.sel = None;
                let text = tf!("Завершено {ok} из {} (с потомками)", "Ended {ok} of {} (with children)", ja: "{} 件中 {ok} 件を終了しました (子プロセス含む)", pt: "Finalizados {ok} de {} (com os filhos)", zh: "已结束 {ok} 个，共 {} 个（含子进程）", all.len());
                self.say(&text, crate::look::DOT_BAD);
            }
            Act::Prio(c) => {
                let ok = pids.iter().filter(|&&p| self.m.set_priority(p, c)).count();
                report(self, t!("Приоритет", "Priority", ja: "優先度", pt: "Prioridade", zh: "优先级"), ok);
            }
            Act::Suspend(on) => {
                let ok: Vec<u32> = pids.iter().copied().filter(|&p| self.m.suspend(p, on)).collect();
                for p in &ok {
                    if on { self.d.suspended.insert(*p) } else { self.d.suspended.remove(p) };
                }
                report(self, if on { t!("Приостановка", "Suspending", ja: "中断中", pt: "Suspendendo", zh: "正在挂起") } else { t!("Возобновление", "Resuming", ja: "再開中", pt: "Retomando", zh: "正在继续") }, ok.len());
            }
            Act::Efficiency => {
                let on = !pids.iter().all(|p| self.d.efficiency.contains(p));
                let ok: Vec<u32> = pids.iter().copied().filter(|&p| self.m.set_efficiency(p, on)).collect();
                for p in &ok {
                    if on { self.d.efficiency.insert(*p) } else { self.d.efficiency.remove(p) };
                }
                report(self, if on { t!("Режим эффективности включён", "Efficiency mode on", ja: "効率モードをオンにしました", pt: "Modo de eficiência ligado", zh: "能效模式已开启") } else { t!("Режим эффективности выключен", "Efficiency mode off", ja: "効率モードをオフにしました", pt: "Modo de eficiência desligado", zh: "能效模式已关闭") }, ok.len());
            }
            Act::Affinity(half) => {
                let ok = pids.iter().filter(|&&p| self.m.set_affinity(p, half)).count();
                report(self, t!("Привязка к ядрам", "Core affinity", ja: "コア アフィニティ", pt: "Afinidade de núcleos", zh: "CPU 相关性"), ok);
            }
            Act::OpenDir => {
                let path = pids.iter().find_map(|&p| self.d.procs.iter().find(|x| x.pid == p).and_then(|x| x.exe.clone()));
                match path {
                    Some(p) => self.m.reveal(&p.replace("\\..\\", "\\")),
                    None => self.say(t!("Путь к файлу недоступен (системный или защищённый процесс)", "File path unavailable (system or protected process)", ja: "ファイルのパスを取得できません (システムまたは保護されたプロセス)", pt: "Caminho do arquivo indisponível (processo do sistema ou protegido)", zh: "无法获取文件路径（系统进程或受保护进程）"), crate::look::DOT_WARN),
                }
            }
            Act::CopyCmd => {
                let cmd = process_cmd(&self.d, pids[0]);
                if cmd.is_empty() {
                    self.say(t!("Командная строка недоступна для этого процесса", "Command line unavailable for this process", ja: "このプロセスのコマンド ラインを取得できません", pt: "Linha de comando indisponível para este processo", zh: "此进程无法获取命令行"), crate::look::DOT_WARN);
                } else {
                    cx.set_clipboard_text(cmd);
                    self.say(t!("Командная строка скопирована", "Command line copied", ja: "コマンド ラインをコピーしました", pt: "Linha de comando copiada", zh: "已复制命令行"), crate::look::DOT_OK);
                }
            }
            Act::RulePrio(class) => match rule_target(&self.d.procs, pids) {
                RuleTarget::Program(name) => {
                    store::set_priority_rule(&mut self.d.rules, &name, class);
                    self.d.reset_rule_timers();
                    self.save_settings();
                    self.say(&priority_toast(&name, class), crate::look::DOT_OK);
                }
                _ => self.say(t!("Для этого выбора правило не создать", "No rule can be made for this pick", ja: "この選択ではルールを作成できません", pt: "Não é possível criar uma regra para esta seleção", zh: "无法为此选择创建规则"), crate::look::DOT_WARN),
            },
            Act::RuleNone => {
                if let RuleTarget::Program(name) = rule_target(&self.d.procs, pids) {
                    self.d.rules.retain(|r| !(r.proc == name && matches!(r.act, RuleAct::Priority(_))));
                    self.d.reset_rule_timers();
                    self.save_settings();
                    self.say(&tf!("Правило удалено · {name} снова запускается как решит Windows", "Rule removed · {name} starts as Windows decides again", ja: "ルールを削除しました · {name} は再び Windows の判断で起動します", pt: "Regra removida · {name} volta a iniciar como o Windows decidir", zh: "已移除规则 · {name} 将再次按 Windows 的决定启动"), crate::look::DOT_OK);
                }
            }
            Act::RuleLower | Act::RuleNotify => {
                let name = self.d.procs.iter().find(|p| p.pid == pids[0]).map(|p| p.name.to_lowercase());
                let Some(name) = name else { return };
                let act = if act == Act::RuleLower { store::RuleAct::Lower } else { store::RuleAct::Notify };
                let (msg, dot) = if self.d.rules.iter().any(|r| r.proc == name && r.act == act) {
                    (t!("Такое правило уже есть (страница «Правила»)", "This rule already exists ('Rules' page)", ja: "このルールはすでに存在します (「ルール」ページ)", pt: "Esta regra já existe (página 'Regras')", zh: "该规则已存在（「规则」页面）").to_string(), crate::look::DOT_WARN)
                } else {
                    self.d.rules.push(store::Rule { proc: name.clone(), cpu: 25.0, secs: 60, act, hits: 0, enabled: true });
                    (tf!("Правило добавлено: «{name}» — ЦП > 25% дольше 60 с", "Rule added: '{name}' - CPU > 25% for over 60 s", ja: "ルールを追加しました: '{name}' - CPU が 60 秒を超えて 25% 超", pt: "Regra adicionada: '{name}' - CPU > 25% por mais de 60 s", zh: "已添加规则：「{name}」——CPU 超过 25% 持续 60 秒以上"), crate::look::DOT_OK)
                };
                self.save_settings();
                self.say(&msg, dot);
            }
            _ => {}
        }
    }

    /// What the Rules page's menu and buttons do to the picked rule.
    fn act_rule(&mut self, row: &Row, act: Act) {
        let Some(i) = row.key.parse::<usize>().ok().filter(|&i| i < self.d.rules.len()) else { return };
        let name = self.d.rules[i].proc.clone();
        let (text, dot) = match act {
            Act::RuleDelete => {
                self.d.rules.remove(i);
                self.sel = None; // the rows move up: the same key would be another rule
                (t!("Правило удалено", "Rule deleted", ja: "ルールを削除しました", pt: "Regra excluída", zh: "已删除规则").to_string(), crate::look::DOT_BAD)
            }
            Act::RuleToggle => {
                let on = !self.d.rules[i].enabled;
                self.d.rules[i].enabled = on;
                if on {
                    (tf!("Правило для {name} включено", "Rule for {name} turned on", ja: "{name} のルールをオンにしました", pt: "Regra de {name} ligada", zh: "已开启 {name} 的规则"), crate::look::DOT_OK)
                } else {
                    (tf!("Правило для {name} выключено", "Rule for {name} turned off", ja: "{name} のルールをオフにしました", pt: "Regra de {name} desligada", zh: "已关闭 {name} 的规则"), crate::look::DOT_WARN)
                }
            }
            Act::RulePrio(class) if matches!(self.d.rules[i].act, RuleAct::Priority(_)) => {
                // another priority for the rule: it stays on or off as it was
                (self.d.rules[i].act, self.d.rules[i].hits) = (RuleAct::Priority(class), 0);
                (priority_toast(&name, class), crate::look::DOT_OK)
            }
            _ => return,
        };
        self.d.reset_rule_timers();
        self.save_settings();
        self.say(&text, dot);
        self.rebuild();
    }

    fn act_service(&mut self, row: &Row, act: Act) {
        let start = match act {
            Act::SvcStart => true,
            Act::SvcStop => false,
            _ => return,
        };
        let n = row.aux.clone();
        let (text, dot) = match self.m.service_ctl(&n, start) {
            Ok(()) => (tf!("Служба {n}: команда отправлена", "Service {n}: command sent", ja: "サービス {n}: コマンドを送信しました", pt: "Serviço {n}: comando enviado", zh: "服务 {n}：命令已发送"), if start { crate::look::DOT_OK } else { crate::look::DOT_BAD }),
            Err(5) => (tf!("Служба {n}: отказано в доступе — запустите от администратора", "Service {n}: access denied - run as administrator", ja: "サービス {n}: アクセスが拒否されました。管理者として実行してください", pt: "Serviço {n}: acesso negado - execute como administrador", zh: "服务 {n}：拒绝访问——请以管理员身份运行"), crate::look::DOT_WARN),
            Err(e) => (tf!("Служба {n}: ошибка Win32 {e}", "Service {n}: Win32 error {e}", ja: "サービス {n}: Win32 エラー {e}", pt: "Serviço {n}: erro Win32 {e}", zh: "服务 {n}：Win32 错误 {e}"), crate::look::DOT_WARN),
        };
        self.say(&text, dot);
    }

    pub(super) fn act_startup(&mut self, row: &Row, act: Act) {
        let on = match act {
            Act::StartEnable => true,
            Act::StartDisable => false,
            Act::OpenDir => {
                if let Some(p) = &row.icon_path {
                    self.m.reveal(p);
                }
                return;
            }
            _ => return,
        };
        let (msg, dot) = match self.d.startup.iter().find(|s| s.key() == row.key) {
            Some(it) => match self.m.startup_set(it, on) {
                Ok(()) => (format!("«{}»: {}", it.name, if on { t!("включено", "enabled", ja: "有効", pt: "ativado", zh: "已启用") } else { t!("отключено — не будет запускаться при входе в Windows", "disabled - will not start with Windows", ja: "無効 - Windows と同時に起動しません", pt: "desativado - não vai iniciar com o Windows", zh: "已禁用——不会随 Windows 启动") }), crate::look::DOT_OK),
                Err(5) => (tf!("«{}»: нужны права администратора", "'{}': administrator rights needed", ja: "'{}': 管理者権限が必要です", pt: "'{}': direitos de administrador necessários", zh: "「{}」：需要管理员权限", it.name), crate::look::DOT_WARN),
                Err(e) => (tf!("«{}»: ошибка Win32 {e}", "'{}': Win32 error {e}", ja: "'{}': Win32 エラー {e}", pt: "'{}': erro Win32 {e}", zh: "「{}」：Win32 错误 {e}", it.name), crate::look::DOT_WARN),
            },
            None => return,
        };
        self.m.load_startup(&mut self.d);
        self.rebuild();
        self.say(&msg, dot);
    }

    /// Switches a thing of the Speed page (a profile, the cache, a tweak); the Defender one and the VBS one ask first.
    pub fn boost_set(&mut self, id: boost::Id, on: bool, cx: &mut Cx) {
        if on && (id == boost::Id::Defender || id == boost::Id::Vbs) {
            self.ask = Some(Ask::Boost(id));
            let (title, text) = if id == boost::Id::Vbs {
                (
                    t!("Виртуализация и целостность памяти", "Virtualization and memory integrity", ja: "仮想化とメモリ整合性", pt: "Virtualização e integridade de memória", zh: "虚拟化和内存完整性"),
                    t!("Безопасность на основе виртуализации и целостность памяти выключатся после перезагрузки: вредоносному драйверу будет проще попасть в ядро. Включить?", "Virtualization-based security and memory integrity turn off after a reboot: a malicious driver gets into the kernel more easily. Turn on?", ja: "再起動後に仮想化ベースのセキュリティとメモリ整合性がオフになり、悪意のあるドライバーがカーネルに入り込みやすくなります。有効にしますか?", pt: "A segurança baseada em virtualização e a integridade de memória serão desligadas após reiniciar: um driver malicioso entra no kernel com mais facilidade. Ativar?", zh: "重启后将关闭基于虚拟化的安全性和内存完整性：恶意驱动更容易进入内核。要开启吗？"),
                )
            } else {
                (
                    t!("Исключения Defender", "Defender exclusions", ja: "Defender の除外", pt: "Exclusões do Defender", zh: "Defender 排除项"),
                    t!("Defender перестанет проверять кэши сборки и библиотеки игр (cargo, npm, pip, Steam, Epic…). Вредоносный файл в этих папках не будет найден при открытии. Включить?", "Defender will stop scanning build caches and game libraries (cargo, npm, pip, Steam, Epic…). A malicious file in those folders will not be caught when opened. Enable?", ja: "Defender はビルド キャッシュとゲーム ライブラリ (cargo、npm、pip、Steam、Epic…) のスキャンを停止します。これらのフォルダー内の悪意のあるファイルは、開いても検出されません。有効にしますか?", pt: "O Defender vai deixar de verificar caches de compilação e bibliotecas de jogos (cargo, npm, pip, Steam, Epic…). Um arquivo malicioso nessas pastas não será detectado ao ser aberto. Ativar?", zh: "Defender 将不再扫描编译缓存和游戏库（cargo、npm、pip、Steam、Epic…）。这些文件夹中的恶意文件在被打开时不会被拦截。要启用吗？"),
                )
            };
            cx.dialog(
                TAG_BOOST,
                Dialog::new(
                    title,
                    text,
                    &[t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"), t!("Включить", "Enable", ja: "有効にする", pt: "Ativar", zh: "启用")],
                )
                .icon(crate::look::I_SHIELD, true),
            );
            return;
        }
        self.run_boost(id, on);
    }

    pub(super) fn run_boost(&mut self, id: boost::Id, on: bool) {
        // the donor of the token for programs the profile starts back: sihost.exe runs in every session, not elevated
        let donors: Vec<u32> = self.d.procs.iter().filter(|p| p.name.eq_ignore_ascii_case("sihost.exe")).map(|p| p.pid).collect();
        match self.m.boost_start(id, on, donors) {
            Ok(()) => self.say(&tf!("{}: выполняется…", "{}: running…", ja: "{}: 実行中…", pt: "{}: executando…", zh: "{}：正在运行…", id.title()), crate::look::DOT_OK),
            Err(e) => self.say(&format!("{}: {e}", id.title()), crate::look::DOT_WARN),
        }
        self.rebuild();
    }

    pub fn boost_on(&self, id: boost::Id) -> bool {
        self.speed.iter().find(|s| s.id == id).is_some_and(|s| s.state == boost::State::On)
    }

    fn export(&mut self) {
        if !self.page_has_search() {
            return self.say(t!("На этой странице нечего экспортировать", "Nothing to export on this page", ja: "このページにはエクスポートするものがありません", pt: "Nada para exportar nesta página", zh: "此页面没有可导出的内容"), crate::look::DOT_WARN);
        }
        let esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut out = String::from("\u{feff}");
        out += &columns(self.page).iter().map(|c| esc(c.title)).collect::<Vec<_>>().join(";");
        for r in &self.rows {
            out += "\r\n";
            out += &r.cells.iter().map(|c| esc(c)).collect::<Vec<_>>().join(";");
        }
        let (y, mo, d, h, mi, s) = sys::local_time();
        let file = format!("rtaskmgr-{}-{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}.csv", page_file(self.page));
        match self.m.export(&file, &out) {
            Ok(path) => self.say(&tf!("Сохранено: {}", "Saved: {}", ja: "保存しました: {}", pt: "Salvo: {}", zh: "已保存：{}", path), crate::look::DOT_OK),
            Err(e) => self.say(&tf!("Не удалось сохранить CSV: {e}", "Could not save CSV: {e}", ja: "CSV を保存できませんでした: {e}", pt: "Não foi possível salvar o CSV: {e}", zh: "无法保存 CSV：{e}"), crate::look::DOT_WARN),
        }
    }
}
