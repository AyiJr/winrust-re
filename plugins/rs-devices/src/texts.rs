//! Every text of the window, in the five languages. They all go through `l` (or `tf!` with a value), which takes exactly five, so a
//! missing one does not compile. Device and class names are Windows' own, in the system's language.
use crate::guard::Act;
use crate::model::{Happened, Kind, St, Stamp};

fn l(ru: &'static str, en: &'static str, ja: &'static str, pt: &'static str, zh: &'static str) -> &'static str {
    t!(ru, en, ja: ja, pt: pt, zh: zh)
}

pub fn app() -> &'static str {
    l("Диспетчер устройств", "Device Manager", "デバイス マネージャー", "Gerenciador de Dispositivos", "设备管理器")
}
pub fn find() -> &'static str {
    l("Поиск по всем устройствам", "Search all devices", "すべてのデバイスを検索", "Pesquisar todos os dispositivos", "搜索所有设备")
}
pub fn view() -> &'static str {
    l("Вид", "View", "表示", "Exibir", "查看")
}
pub fn more() -> &'static str {
    l("Другие действия", "More actions", "その他の操作", "Mais ações", "更多操作")
}
pub fn attention() -> &'static str {
    l("Требуют внимания", "Needs attention", "注意が必要", "Precisam de atenção", "需要注意")
}
pub fn all() -> &'static str {
    l("Все устройства", "All devices", "すべてのデバイス", "Todos os dispositivos", "所有设备")
}
pub fn categories() -> &'static str {
    l("Категории", "Categories", "カテゴリ", "Categorias", "类别")
}
pub fn driver() -> &'static str {
    l("Драйвер", "Driver", "ドライバー", "Driver", "驱动程序")
}
pub fn recent() -> &'static str {
    l("Недавние события", "Recent events", "最近のイベント", "Eventos recentes", "最近的事件")
}
pub fn copy() -> &'static str {
    l("Копировать", "Copy", "コピー", "Copiar", "复制")
}
pub fn scan() -> &'static str {
    l("Найти изменения оборудования", "Scan for hardware changes", "ハードウェア変更のスキャン", "Verificar alterações de hardware", "扫描检测硬件改动")
}
pub fn minimize() -> &'static str {
    l("Свернуть", "Minimize", "最小化", "Minimizar", "最小化")
}
pub fn maximize() -> &'static str {
    l("Развернуть", "Maximize", "最大化", "Maximizar", "最大化")
}
pub fn restore() -> &'static str {
    l("Восстановить", "Restore", "元に戻す", "Restaurar", "还原")
}
pub fn close() -> &'static str {
    l("Закрыть", "Close", "閉じる", "Fechar", "关闭")
}
pub fn cancel() -> &'static str {
    l("Отмена", "Cancel", "キャンセル", "Cancelar", "取消")
}
pub fn pick() -> &'static str {
    l(
        "Выберите устройство, чтобы увидеть его состояние и драйвер",
        "Pick a device to see its status and driver",
        "デバイスを選ぶと、その状態とドライバーが表示されます",
        "Escolha um dispositivo para ver o estado e o driver",
        "选择一个设备以查看其状态和驱动程序",
    )
}
pub fn open_events() -> &'static str {
    l("Открыть в Просмотре событий", "Open in Event Viewer", "イベント ビューアーで開く", "Abrir no Visualizador de Eventos", "在事件查看器中打开")
}
pub fn run_as_admin() -> &'static str {
    l("Запустить от имени администратора", "Run as administrator", "管理者として実行", "Executar como administrador", "以管理员身份运行")
}
pub fn admin_tip() -> &'static str {
    l(
        "Без прав администратора устройства можно только смотреть",
        "Without administrator rights devices are view-only",
        "管理者権限がないと、デバイスは表示のみです",
        "Sem direitos de administrador, os dispositivos são só para consulta",
        "没有管理员权限时只能查看设备",
    )
}
pub fn needs_admin() -> &'static str {
    l("Нужны права администратора", "This needs administrator rights", "管理者権限が必要です", "Isso requer direitos de administrador", "需要管理员权限")
}
pub fn note_admin() -> &'static str {
    l(
        "Чтобы менять устройства, перезапустите программу от имени администратора.",
        "To change devices, restart the program as administrator.",
        "デバイスを変更するには、管理者としてプログラムを再起動してください。",
        "Para alterar dispositivos, reinicie o programa como administrador.",
        "要更改设备，请以管理员身份重新启动程序。",
    )
}
pub fn note_protected() -> &'static str {
    l(
        "Это устройство нужно Windows: отключить или удалить его здесь нельзя.",
        "Windows needs this device: it can’t be disabled or removed here.",
        "このデバイスは Windows に必要です。ここでは無効にも削除もできません。",
        "O Windows precisa deste dispositivo: não dá para desativá-lo nem removê-lo aqui.",
        "Windows 需要此设备：无法在此禁用或删除。",
    )
}

/// The name of an action on a button and in the menus.
pub fn act(a: Act) -> &'static str {
    match a {
        Act::Enable => l("Включить", "Enable", "有効にする", "Ativar", "启用"),
        Act::Disable => l("Отключить…", "Disable…", "無効にする…", "Desativar…", "禁用…"),
        Act::Update => l("Обновить драйвер…", "Update driver…", "ドライバーの更新…", "Atualizar driver…", "更新驱动程序…"),
        Act::Rollback => l("Откатить драйвер…", "Roll back driver…", "ドライバーを元に戻す…", "Reverter driver…", "回退驱动程序…"),
        Act::Uninstall => l("Удалить устройство…", "Uninstall device…", "デバイスのアンインストール…", "Desinstalar dispositivo…", "卸载设备…"),
    }
}
pub fn install_driver() -> &'static str {
    l("Установить драйвер…", "Install driver…", "ドライバーのインストール…", "Instalar driver…", "安装驱动程序…")
}
pub fn copy_hw() -> &'static str {
    l("Копировать ИД оборудования", "Copy hardware ID", "ハードウェア ID をコピー", "Copiar ID de hardware", "复制硬件 ID")
}
pub fn show_gone() -> &'static str {
    l("Показывать отсутствующие", "Show disconnected devices", "接続されていないデバイスを表示", "Mostrar dispositivos desconectados", "显示未连接的设备")
}

// ---------------------------------------------------------------------------------------------------------------------
// states

fn code_word() -> &'static str {
    l("код", "code", "コード", "código", "代码")
}

/// The state's name, for the row and the card (`ST[..][0]`).
pub fn state(st: St, code: u32) -> &'static str {
    match st {
        St::Ok => l("Работает нормально", "Working properly", "正常に動作しています", "Funcionando corretamente", "运行正常"),
        St::Off => l("Отключено", "Disabled", "無効", "Desativado", "已禁用"),
        St::NoDriver => l("Нет драйвера", "No driver installed", "ドライバーがありません", "Nenhum driver instalado", "未安装驱动程序"),
        St::Gone => l("Не подключено", "Not connected", "接続されていません", "Não conectado", "未连接"),
        St::Problem => problem(code),
    }
}

/// The name of a problem code.
pub fn problem(code: u32) -> &'static str {
    match code {
        10 => l("Не запускается", "Can’t start", "開始できません", "Não pode iniciar", "无法启动"),
        43 => l("Остановлено Windows", "Stopped by Windows", "Windows によって停止されました", "Parado pelo Windows", "已被 Windows 停止"),
        31 | 32 | 37 | 39 | 41 => l("Драйвер не загрузился", "Driver didn’t load", "ドライバーを読み込めませんでした", "O driver não carregou", "驱动程序未加载"),
        52 => l("Драйвер без подписи", "Driver isn’t signed", "ドライバーが署名されていません", "Driver sem assinatura", "驱动程序未签名"),
        12 => l("Не хватает ресурсов", "Not enough resources", "リソースが足りません", "Recursos insuficientes", "资源不足"),
        14 => l("Нужна перезагрузка", "Restart needed", "再起動が必要です", "Reinício necessário", "需要重启"),
        29 => l("Отключено в прошивке", "Turned off in firmware", "ファームウェアで無効です", "Desligado no firmware", "已在固件中关闭"),
        _ => l("Не работает", "Not working", "動作していません", "Não está funcionando", "未正常工作"),
    }
}

/// The state with its code where Windows gives one: "Can’t start · code 10".
pub fn state_coded(st: St, code: u32) -> String {
    match st {
        St::Problem | St::NoDriver | St::Off => format!("{} · {} {code}", state(st, code), code_word()),
        _ => state(st, code).to_string(),
    }
}

/// What to do about it (`ST[..][3]`); empty when there is nothing to say.
pub fn hint(st: St, code: u32) -> &'static str {
    match st {
        St::Ok => "",
        St::Off => l(
            "Устройство отключено. Включите его, чтобы оно снова заработало.",
            "This device is turned off. Enable it to use it again.",
            "このデバイスは無効になっています。使うには有効にしてください。",
            "Este dispositivo está desativado. Ative-o para usá-lo de novo.",
            "此设备已禁用。启用后即可再次使用。",
        ),
        St::NoDriver => l(
            "Для устройства не установлен драйвер. Обновите драйвер — откроется мастер Windows.",
            "No driver is installed for this device. Update the driver to open the Windows wizard.",
            "このデバイスにはドライバーがありません。ドライバーを更新すると Windows のウィザードが開きます。",
            "Nenhum driver está instalado para este dispositivo. Atualize o driver para abrir o assistente do Windows.",
            "此设备未安装驱动程序。更新驱动程序将打开 Windows 向导。",
        ),
        St::Gone => l(
            "Устройство сейчас отсутствует. Его драйвер остался в системе.",
            "This device isn’t present right now. Its driver is still installed.",
            "このデバイスは現在接続されていません。ドライバーはインストールされたままです。",
            "Este dispositivo não está presente agora. O driver continua instalado.",
            "此设备当前不存在。其驱动程序仍已安装。",
        ),
        St::Problem if code == 14 => l(
            "Перезагрузите компьютер, чтобы закончить настройку устройства.",
            "Restart the PC to finish setting up this device.",
            "PC を再起動すると、このデバイスの設定が完了します。",
            "Reinicie o PC para terminar de configurar este dispositivo.",
            "重启电脑以完成此设备的设置。",
        ),
        St::Problem if code == 29 => l(
            "Включите устройство в настройках прошивки (UEFI).",
            "Turn the device on in the firmware (UEFI) settings.",
            "ファームウェア (UEFI) の設定でデバイスを有効にしてください。",
            "Ligue o dispositivo nas configurações do firmware (UEFI).",
            "请在固件 (UEFI) 设置中启用此设备。",
        ),
        St::Problem if code == 10 => l(
            "Устройство не запускается. Попробуйте обновить или откатить драйвер.",
            "This device can’t start. Try updating or rolling back its driver.",
            "このデバイスは開始できません。ドライバーを更新するか、元に戻してみてください。",
            "Este dispositivo não pode iniciar. Tente atualizar ou reverter o driver.",
            "此设备无法启动。请尝试更新或回退其驱动程序。",
        ),
        St::Problem => l(
            "Устройство сообщает о неполадке. Попробуйте обновить или откатить драйвер.",
            "This device reports a problem. Try updating or rolling back its driver.",
            "このデバイスは問題を報告しています。ドライバーを更新するか、元に戻してみてください。",
            "Este dispositivo informa um problema. Tente atualizar ou reverter o driver.",
            "此设备报告了问题。请尝试更新或回退其驱动程序。",
        ),
    }
}

pub fn has_problems() -> &'static str {
    l("есть неполадки", "has problems", "問題あり", "com problemas", "有问题")
}
pub fn all_working() -> &'static str {
    l("всё работает", "all working", "すべて正常", "tudo funcionando", "全部正常")
}
pub fn search_results() -> &'static str {
    l("Результаты поиска", "Search results", "検索結果", "Resultados da pesquisa", "搜索结果")
}
pub fn nothing() -> &'static str {
    l("Ничего не найдено", "Nothing matches", "一致するものはありません", "Nada corresponde", "没有匹配项")
}
pub fn nothing_hint() -> &'static str {
    l("Попробуйте имя, изготовителя или ИД оборудования.", "Try a name, a manufacturer or a hardware ID.", "名前、製造元、ハードウェア ID で試してください。", "Tente um nome, um fabricante ou um ID de hardware.", "请尝试名称、制造商或硬件 ID。")
}
pub fn other_devices() -> &'static str {
    l("Другие устройства", "Other devices", "ほかのデバイス", "Outros dispositivos", "其他设备")
}

/// The design's names of its classes (the demo's; a live list shows Windows' own).
pub fn class(k: Kind) -> &'static str {
    match k {
        Kind::Audio => l("Аудиовходы и аудиовыходы", "Audio inputs and outputs", "オーディオの入力および出力", "Entradas e saídas de áudio", "音频输入和输出"),
        Kind::Bluetooth => "Bluetooth",
        Kind::Camera => l("Камеры", "Cameras", "カメラ", "Câmeras", "照相机"),
        Kind::Display => l("Видеоадаптеры", "Display adapters", "ディスプレイ アダプター", "Adaptadores de vídeo", "显示适配器"),
        Kind::Disk => l("Дисковые устройства", "Disk drives", "ディスク ドライブ", "Unidades de disco", "磁盘驱动器"),
        Kind::Keyboard => l("Клавиатуры", "Keyboards", "キーボード", "Teclados", "键盘"),
        Kind::Mouse => l("Мыши и указывающие устройства", "Mice and pointing devices", "マウスとそのほかのポインティング デバイス", "Mouse e outros dispositivos apontadores", "鼠标和其他指针设备"),
        Kind::Net => l("Сетевые адаптеры", "Network adapters", "ネットワーク アダプター", "Adaptadores de rede", "网络适配器"),
        Kind::Cpu => l("Процессоры", "Processors", "プロセッサ", "Processadores", "处理器"),
        Kind::Usb => l("Контроллеры USB", "Universal Serial Bus controllers", "USB コントローラー", "Controladores USB", "通用串行总线控制器"),
        _ => other_devices(),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// counts

/// "15 devices", with the plural each language wants.
pub fn devices(n: usize) -> String {
    let ru = match (n % 10, n % 100) {
        (1, x) if x != 11 => "устройство",
        (2..=4, x) if !(12..=14).contains(&x) => "устройства",
        _ => "устройств",
    };
    match lang!() {
        winrust_common::Lang::Ru => format!("{n} {ru}"),
        winrust_common::Lang::En => format!("{n} {}", if n == 1 { "device" } else { "devices" }),
        winrust_common::Lang::Ja => format!("{n} 台のデバイス"),
        winrust_common::Lang::Pt => format!("{n} {}", if n == 1 { "dispositivo" } else { "dispositivos" }),
        winrust_common::Lang::Zh => format!("{n} 个设备"),
    }
}

/// "2 problems", beside the computer's name.
pub fn problems(n: usize) -> String {
    match lang!() {
        winrust_common::Lang::Ru => format!("{n} с неполадками"),
        winrust_common::Lang::En => format!("{n} {}", if n == 1 { "problem" } else { "problems" }),
        winrust_common::Lang::Ja => format!("問題 {n} 件"),
        winrust_common::Lang::Pt => format!("{n} {}", if n == 1 { "problema" } else { "problemas" }),
        winrust_common::Lang::Zh => format!("{n} 个问题"),
    }
}

/// "2 with problems", in the status bar.
pub fn with_problems(n: usize) -> String {
    match lang!() {
        winrust_common::Lang::Ru => format!("{n} с неполадками"),
        winrust_common::Lang::En => format!("{n} {}", if n == 1 { "with a problem" } else { "with problems" }),
        winrust_common::Lang::Ja => format!("{n} 台に問題あり"),
        winrust_common::Lang::Pt => format!("{n} com {}", if n == 1 { "problema" } else { "problemas" }),
        winrust_common::Lang::Zh => format!("{n} 个有问题"),
    }
}

pub fn scanning() -> &'static str {
    l("Поиск изменений оборудования…", "Scanning for hardware changes…", "ハードウェア変更をスキャンしています…", "Verificando alterações de hardware…", "正在扫描硬件改动…")
}
pub fn reading() -> &'static str {
    l("Чтение списка устройств…", "Reading devices…", "デバイスを読み込んでいます…", "Lendo os dispositivos…", "正在读取设备…")
}

// ---------------------------------------------------------------------------------------------------------------------
// the card

pub fn version() -> &'static str {
    l("Версия", "Version", "バージョン", "Versão", "版本")
}
pub fn date() -> &'static str {
    l("Дата", "Date", "日付", "Data", "日期")
}
pub fn provider() -> &'static str {
    l("Поставщик", "Provider", "プロバイダー", "Fornecedor", "提供商")
}
pub fn manufacturer() -> &'static str {
    l("Изготовитель", "Manufacturer", "製造元", "Fabricante", "制造商")
}
pub fn hardware_id() -> &'static str {
    l("ИД оборудования", "Hardware ID", "ハードウェア ID", "ID de hardware", "硬件 ID")
}
pub fn not_installed() -> &'static str {
    l("Не установлен", "Not installed", "未インストール", "Não instalado", "未安装")
}
pub fn unknown() -> &'static str {
    l("Неизвестен", "Unknown", "不明", "Desconhecido", "未知")
}

fn month(m: u8) -> &'static str {
    let i = usize::from(m.clamp(1, 12)) - 1;
    match lang!() {
        winrust_common::Lang::Ru => ["янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"][i],
        winrust_common::Lang::Pt => ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"][i],
        _ => ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][i],
    }
}

/// "12 Mar 2026", or without the year.
pub fn day(s: Stamp, year: bool) -> String {
    match lang!() {
        winrust_common::Lang::Ja | winrust_common::Lang::Zh if year => format!("{}年{}月{}日", s.y, s.m, s.d),
        winrust_common::Lang::Ja | winrust_common::Lang::Zh => format!("{}月{}日", s.m, s.d),
        _ if year => format!("{} {} {}", s.d, month(s.m), s.y),
        _ => format!("{} {}", s.d, month(s.m)),
    }
}

/// When an event was: "Today 09:13", "2 Dec", "2 Dec 2025".
pub fn when(s: Stamp, today: Stamp) -> String {
    if s.same_day(today) {
        let word = l("Сегодня", "Today", "今日", "Hoje", "今天");
        format!("{word} {:02}:{:02}", s.hh, s.mm)
    } else {
        day(s, s.y != today.y)
    }
}

pub fn happened(h: Happened) -> String {
    match h {
        Happened::Problem(c) => tf!("Устройство не запущено (код {}).", "Device not started (code {}).", ja: "デバイスは開始されていません (コード {})。", pt: "O dispositivo não foi iniciado (código {}).", zh: "设备未启动 (代码 {})。", c),
        Happened::Started => l("Устройство запущено.", "Device started.", "デバイスが開始されました。", "Dispositivo iniciado.", "设备已启动。").into(),
        Happened::Configured => l("Устройство настроено.", "Device configured.", "デバイスが構成されました。", "Dispositivo configurado.", "设备已配置。").into(),
        Happened::DriverInstalled => l("Драйвер установлен.", "Driver installed.", "ドライバーがインストールされました。", "Driver instalado.", "驱动程序已安装。").into(),
        Happened::Removed => l("Устройство отсоединено.", "Device removed.", "デバイスが取り外されました。", "Dispositivo removido.", "设备已移除。").into(),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// questions and answers

pub fn protected_title() -> &'static str {
    l("Это устройство нужно Windows", "Windows needs this device", "このデバイスは Windows に必要です", "O Windows precisa deste dispositivo", "Windows 需要此设备")
}
pub fn protected_text(name: &str) -> String {
    tf!(
        "«{}» нельзя отключить или удалить здесь: без него система может не загрузиться или остаться без экрана, клавиатуры или диска.",
        "“{}” can’t be disabled or removed here: without it Windows may not start, or you could lose the screen, keyboard or disk.",
        ja: "「{}」はここでは無効にも削除もできません。これがないと Windows が起動しなかったり、画面、キーボード、ディスクが使えなくなったりします。",
        pt: "“{}” não pode ser desativado nem removido aqui: sem ele o Windows pode não iniciar, ou você pode perder a tela, o teclado ou o disco.",
        zh: "无法在此禁用或删除“{}”：没有它，Windows 可能无法启动，或者你可能失去屏幕、键盘或磁盘。",
        name
    )
}
pub fn got_it() -> &'static str {
    l("Понятно", "Got it", "OK", "Entendi", "知道了")
}
pub fn disable_title(name: &str) -> String {
    tf!("Отключить «{}»?", "Disable “{}”?", ja: "「{}」を無効にしますか?", pt: "Desativar “{}”?", zh: "禁用“{}”?", name)
}
pub fn disable_text(net: bool) -> &'static str {
    if net {
        l(
            "Сеть через это устройство пропадёт, пока вы не включите его снова.",
            "The connection through this device drops until you enable it again.",
            "このデバイスを通した接続は、もう一度有効にするまで切れます。",
            "A conexão por este dispositivo cai até você ativá-lo de novo.",
            "通过此设备的连接将中断，直到你再次启用它。",
        )
    } else {
        l(
            "Устройство перестанет работать, пока вы не включите его снова.",
            "The device stops working until you enable it again.",
            "このデバイスは、もう一度有効にするまで動作しなくなります。",
            "O dispositivo para de funcionar até você ativá-lo de novo.",
            "在你再次启用之前，此设备将停止工作。",
        )
    }
}
pub fn disable_ok() -> &'static str {
    l("Отключить", "Disable", "無効にする", "Desativar", "禁用")
}
pub fn rollback_title() -> &'static str {
    l("Откатить драйвер?", "Roll back the driver?", "ドライバーを元に戻しますか?", "Reverter o driver?", "回退驱动程序?")
}
pub fn rollback_text(name: &str, version: &str) -> String {
    tf!(
        "Вернётся предыдущая версия драйвера для «{}». Сейчас установлена {}.",
        "The previous driver for “{}” comes back. Version {} is installed now.",
        ja: "「{}」の以前のドライバーに戻ります。現在のバージョンは {} です。",
        pt: "O driver anterior de “{}” volta. A versão {} está instalada agora.",
        zh: "“{}”将恢复为以前的驱动程序。当前安装的版本为 {}。",
        name,
        version
    )
}
pub fn rollback_ok() -> &'static str {
    l("Откатить", "Roll back", "元に戻す", "Reverter", "回退")
}
pub fn uninstall_title(name: &str) -> String {
    tf!("Удалить «{}»?", "Uninstall “{}”?", ja: "「{}」をアンインストールしますか?", pt: "Desinstalar “{}”?", zh: "卸载“{}”?", name)
}
pub fn uninstall_text() -> &'static str {
    l(
        "Устройство исчезнет из списка. Windows найдёт его заново при следующем обновлении конфигурации или после перезагрузки.",
        "The device leaves the list. Windows finds it again on the next hardware scan or after a restart.",
        "デバイスは一覧から消えます。次のハードウェア スキャンか再起動のあとで、Windows がもう一度見つけます。",
        "O dispositivo sai da lista. O Windows o encontra de novo na próxima verificação de hardware ou após reiniciar.",
        "该设备将从列表中消失。Windows 会在下次扫描硬件或重启后重新找到它。",
    )
}
pub fn uninstall_ok() -> &'static str {
    l("Удалить", "Uninstall", "アンインストール", "Desinstalar", "卸载")
}

pub fn restart_needed() -> &'static str {
    l("Изменение вступит в силу после перезагрузки", "The change takes effect after a restart", "変更は再起動後に有効になります", "A alteração vale depois de reiniciar", "更改将在重启后生效")
}
pub fn restart_now() -> &'static str {
    l("Перезагрузить", "Restart now", "今すぐ再起動", "Reiniciar agora", "立即重启")
}
pub fn copied() -> &'static str {
    l("ИД скопирован", "Hardware ID copied", "ハードウェア ID をコピーしました", "ID de hardware copiado", "已复制硬件 ID")
}
pub fn scanned() -> &'static str {
    l("Конфигурация оборудования обновлена", "Hardware scan finished", "ハードウェアのスキャンが終わりました", "Verificação de hardware concluída", "硬件扫描已完成")
}
pub fn wizard_open() -> &'static str {
    l("Открыт мастер обновления драйверов Windows", "The Windows driver update wizard is open", "Windows のドライバー更新ウィザードが開いています", "O assistente de atualização de driver do Windows está aberto", "Windows 驱动程序更新向导已打开")
}

/// What a finished action says.
pub fn done(a: Act) -> &'static str {
    match a {
        Act::Enable => l("Устройство включено", "Device enabled", "デバイスを有効にしました", "Dispositivo ativado", "已启用设备"),
        Act::Disable => l("Устройство отключено", "Device disabled", "デバイスを無効にしました", "Dispositivo desativado", "已禁用设备"),
        Act::Update => l("Мастер драйверов закрыт", "The driver wizard is closed", "ドライバー ウィザードを閉じました", "O assistente de driver foi fechado", "驱动程序向导已关闭"),
        Act::Rollback => l("Драйвер откачен", "Driver rolled back", "ドライバーを元に戻しました", "Driver revertido", "已回退驱动程序"),
        Act::Uninstall => l("Устройство удалено", "Device uninstalled", "デバイスをアンインストールしました", "Dispositivo desinstalado", "已卸载设备"),
    }
}
pub fn gone_meanwhile() -> &'static str {
    l("Устройство больше не найдено", "The device is no longer there", "デバイスが見つかりません", "O dispositivo não está mais lá", "找不到该设备")
}
pub fn no_change() -> &'static str {
    l("Windows не изменила состояние устройства", "Windows didn’t change the device", "Windows はデバイスを変更しませんでした", "O Windows não alterou o dispositivo", "Windows 未更改该设备")
}
pub fn failed(code: u32) -> String {
    tf!("Не получилось: Windows ответила кодом {}", "That didn’t work: Windows answered with code {}", ja: "うまくいきませんでした: Windows のコード {}", pt: "Não deu certo: o Windows respondeu com o código {}", zh: "操作失败：Windows 返回代码 {}", code)
}

#[cfg(test)]
mod tests {
    use super::*;

    // the tests speak Russian (`lang!` in a test)
    #[test]
    fn problem_codes_have_texts() {
        assert_eq!(state_coded(St::Problem, 10), "Не запускается · код 10");
        assert_eq!(state_coded(St::NoDriver, 28), "Нет драйвера · код 28");
        assert_eq!(state_coded(St::Off, 22), "Отключено · код 22");
        assert_eq!(state_coded(St::Ok, 0), "Работает нормально");
        assert_eq!(state(St::Problem, 43), "Остановлено Windows");
        assert_eq!(state(St::Problem, 99), "Не работает");
        assert!(hint(St::Ok, 0).is_empty());
        for (st, c) in [(St::Off, 22), (St::NoDriver, 28), (St::Gone, 45), (St::Problem, 10), (St::Problem, 14), (St::Problem, 29), (St::Problem, 3)] {
            assert!(!hint(st, c).is_empty(), "{st:?} {c}");
        }
    }

    #[test]
    fn counts_and_dates() {
        assert_eq!([1, 2, 5, 11, 21, 22].map(devices), ["1 устройство", "2 устройства", "5 устройств", "11 устройств", "21 устройство", "22 устройства"]);
        let today = Stamp { y: 2026, m: 12, d: 16, hh: 0, mm: 0 };
        assert_eq!(when(Stamp { hh: 9, mm: 3, ..today }, today), "Сегодня 09:03");
        assert_eq!(when(Stamp::day(2026, 12, 2), today), "2 дек");
        assert_eq!(when(Stamp::day(2025, 3, 12), today), "12 мар 2025");
    }
}
