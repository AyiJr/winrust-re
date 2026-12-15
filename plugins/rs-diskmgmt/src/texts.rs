//! Every text of the window in the five languages (`t!` and `tf!` take all five, so a missing one does not compile). Sizes come in
//! already written (`size::text`).
use crate::layout::{Health, Kind};
use crate::ops::Fail;
use crate::rules::Why;

pub fn app() -> &'static str {
    t!("Управление дисками", "Disk Management", ja: "ディスクの管理", pt: "Gerenciamento de Disco", zh: "磁盘管理")
}
pub fn admin() -> &'static str {
    t!("Запустить от имени администратора", "Run as administrator", ja: "管理者として実行", pt: "Executar como administrador", zh: "以管理员身份运行")
}
pub fn admin_tip() -> &'static str {
    t!("Без прав администратора тома можно только смотреть", "Without administrator rights volumes are view-only", ja: "管理者権限がないとボリュームは表示のみです", pt: "Sem direitos de administrador, os volumes são somente leitura", zh: "没有管理员权限时只能查看卷")
}
pub fn refresh() -> &'static str {
    t!("Обновить", "Refresh", ja: "更新", pt: "Atualizar", zh: "刷新")
}
pub fn minimize() -> &'static str {
    t!("Свернуть", "Minimize", ja: "最小化", pt: "Minimizar", zh: "最小化")
}
pub fn maximize(max: bool) -> &'static str {
    if max { t!("Восстановить", "Restore", ja: "元に戻す", pt: "Restaurar", zh: "还原") } else { t!("Развернуть", "Maximize", ja: "最大化", pt: "Maximizar", zh: "最大化") }
}
pub fn close() -> &'static str {
    t!("Закрыть", "Close", ja: "閉じる", pt: "Fechar", zh: "关闭")
}
pub fn cancel() -> &'static str {
    t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消")
}

pub fn health(h: Health) -> &'static str {
    match h {
        Health::Healthy => t!("Исправен", "Healthy", ja: "正常", pt: "Íntegro", zh: "正常"),
        Health::Warning => t!("Есть замечания", "Needs attention", ja: "注意が必要", pt: "Requer atenção", zh: "需要注意"),
        Health::Unhealthy => t!("Неисправен", "Unhealthy", ja: "異常", pt: "Com problemas", zh: "运行不正常"),
        Health::Unknown => t!("Состояние неизвестно", "Status unknown", ja: "状態不明", pt: "Estado desconhecido", zh: "状态未知"),
    }
}

pub fn disk(n: u32) -> String {
    tf!("Диск {}", "Disk {}", ja: "ディスク {}", pt: "Disco {}", zh: "磁盘 {}", n)
}
pub fn not_initialized() -> &'static str {
    t!("Не инициализирован", "Not initialized", ja: "初期化されていません", pt: "Não inicializado", zh: "未初始化")
}
pub fn offline() -> &'static str {
    t!("Вне сети", "Offline", ja: "オフライン", pt: "Offline", zh: "脱机")
}
pub fn read_only() -> &'static str {
    t!("Только чтение", "Read-only", ja: "読み取り専用", pt: "Somente leitura", zh: "只读")
}
pub fn unallocated() -> &'static str {
    t!("Не занято", "Unallocated", ja: "未割り当て", pt: "Não alocado", zh: "未分配")
}
pub fn volume() -> &'static str {
    t!("Том", "Volume", ja: "ボリューム", pt: "Volume", zh: "卷")
}

/// The full name of a partition of `kind` (a volume's is its label and letter).
pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Efi => t!("Системный раздел EFI", "EFI system partition", ja: "EFI システム パーティション", pt: "Partição do sistema EFI", zh: "EFI 系统分区"),
        Kind::Recovery => t!("Раздел восстановления", "Recovery partition", ja: "回復パーティション", pt: "Partição de recuperação", zh: "恢复分区"),
        Kind::Msr => t!("Зарезервированный раздел Microsoft", "Microsoft reserved partition", ja: "Microsoft 予約パーティション", pt: "Partição reservada da Microsoft", zh: "Microsoft 保留分区"),
        Kind::Oem => t!("Раздел производителя", "OEM partition", ja: "OEM パーティション", pt: "Partição OEM", zh: "OEM 分区"),
        Kind::Other => t!("Неизвестный раздел", "Unknown partition", ja: "不明なパーティション", pt: "Partição desconhecida", zh: "未知分区"),
        Kind::Free => unallocated(),
        Kind::Volume => volume(),
    }
}

/// The short name in the map and in the row of service partitions.
pub fn kind_short(kind: Kind) -> &'static str {
    match kind {
        Kind::Efi => "EFI",
        Kind::Msr => "MSR",
        Kind::Recovery => t!("восстановление", "recovery", ja: "回復", pt: "recuperação", zh: "恢复"),
        Kind::Oem => "OEM",
        Kind::Other => t!("другой", "other", ja: "その他", pt: "outra", zh: "其他"),
        Kind::Free => unallocated(),
        Kind::Volume => volume(),
    }
}

pub fn service_row() -> &'static str {
    t!("Служебные разделы Windows: ", "Windows service partitions: ", ja: "Windows のサービス パーティション: ", pt: "Partições de serviço do Windows: ", zh: "Windows 服务分区：")
}
pub fn system_tag() -> &'static str {
    t!("система", "system", ja: "システム", pt: "sistema", zh: "系统")
}
pub fn system_pill() -> &'static str {
    t!("Системный", "System", ja: "システム", pt: "Sistema", zh: "系统")
}
pub fn external_pill() -> &'static str {
    t!("Внешний", "External", ja: "外付け", pt: "Externo", zh: "外部")
}
pub fn free_of(free: &str) -> String {
    tf!("{} свободно", "{} free", ja: "空き {}", pt: "{} livres", zh: "可用 {}", free)
}
pub fn of(size: &str) -> String {
    tf!("из {}", "of {}", ja: "/ {}", pt: "de {}", zh: "/ {}", size)
}
pub fn used_of(used: &str, size: &str) -> String {
    tf!("Занято {} из {}", "Used {} of {}", ja: "使用済み {} / {}", pt: "Usado {} de {}", zh: "已用 {} / {}", used, size)
}
pub fn free_lower(free: &str) -> String {
    tf!("свободно {}", "free {}", ja: "空き {}", pt: "livre {}", zh: "可用 {}", free)
}
pub fn new_volume_btn() -> &'static str {
    t!("Создать том…", "New volume…", ja: "新しいボリューム…", pt: "Novo volume…", zh: "新建卷…")
}
pub fn open_explorer() -> &'static str {
    t!("Открыть в Проводнике", "Open in Explorer", ja: "エクスプローラーで開く", pt: "Abrir no Explorador", zh: "在资源管理器中打开")
}
pub fn act_resize() -> &'static str {
    t!("Изменить размер", "Resize", ja: "サイズ変更", pt: "Redimensionar", zh: "调整大小")
}
pub fn act_letter() -> &'static str {
    t!("Изменить букву", "Change letter", ja: "ドライブ文字の変更", pt: "Alterar letra", zh: "更改驱动器号")
}
pub fn act_label() -> &'static str {
    t!("Изменить метку", "Change label", ja: "ラベルの変更", pt: "Alterar rótulo", zh: "更改卷标")
}
pub fn act_format() -> &'static str {
    t!("Форматировать", "Format", ja: "フォーマット", pt: "Formatar", zh: "格式化")
}
pub fn act_delete() -> &'static str {
    t!("Удалить том", "Delete volume", ja: "ボリュームの削除", pt: "Excluir volume", zh: "删除卷")
}
pub fn none() -> &'static str {
    t!("нет", "none", ja: "なし", pt: "nenhum", zh: "无")
}
pub fn after_volume(size: &str) -> String {
    tf!("Сразу за томом не занято {}.", "{} is unallocated right after this volume.", ja: "このボリュームの直後に {} の未割り当て領域があります。", pt: "Há {} não alocados logo após este volume.", zh: "此卷之后紧接着有 {} 未分配空间。", size)
}
pub fn extend() -> &'static str {
    t!("Расширить", "Extend", ja: "拡張", pt: "Estender", zh: "扩展")
}
pub fn details() -> &'static str {
    t!("Сведения", "Details", ja: "詳細", pt: "Detalhes", zh: "详细信息")
}
pub fn f_size() -> &'static str {
    t!("Размер", "Size", ja: "サイズ", pt: "Tamanho", zh: "大小")
}
pub fn f_status() -> &'static str {
    t!("Состояние", "Status", ja: "状態", pt: "Status", zh: "状态")
}
pub fn not_partitioned() -> &'static str {
    t!("Не размечено", "Not partitioned", ja: "パーティションなし", pt: "Não particionado", zh: "未分区")
}
pub fn f_fs() -> &'static str {
    t!("Файловая система", "File system", ja: "ファイル システム", pt: "Sistema de arquivos", zh: "文件系统")
}
pub fn f_type() -> &'static str {
    t!("Тип", "Type", ja: "種類", pt: "Tipo", zh: "类型")
}
pub fn f_layout() -> &'static str {
    t!("Разметка диска", "Disk layout", ja: "ディスクのレイアウト", pt: "Layout do disco", zh: "磁盘布局")
}
pub fn f_bus() -> &'static str {
    t!("Подключение", "Connection", ja: "接続", pt: "Conexão", zh: "连接")
}
pub fn type_name(kind: Kind, system_boot: bool) -> &'static str {
    match kind {
        Kind::Volume if system_boot => t!("Системный, загрузочный", "System, boot", ja: "システム、ブート", pt: "Sistema, inicialização", zh: "系统，启动"),
        Kind::Volume => t!("Основной", "Primary", ja: "プライマリ", pt: "Primária", zh: "主分区"),
        Kind::Efi => "EFI",
        Kind::Recovery => t!("Восстановление", "Recovery", ja: "回復", pt: "Recuperação", zh: "恢复"),
        Kind::Msr => t!("Резерв Microsoft", "Microsoft reserved", ja: "Microsoft 予約", pt: "Reservada da Microsoft", zh: "Microsoft 保留"),
        Kind::Oem => "OEM",
        Kind::Other | Kind::Free => t!("Неизвестный", "Unknown", ja: "不明", pt: "Desconhecido", zh: "未知"),
    }
}

/// Why a partition is locked, or a change was refused, as the panel says it.
pub fn why(w: Why, this_program_too: bool) -> String {
    let s = match w {
        Why::Efi => t!("С этого раздела запускается Windows. Его нельзя менять, форматировать и удалять.", "Windows starts from this partition. It can’t be changed, formatted or deleted.", ja: "Windows はこのパーティションから起動します。変更、フォーマット、削除はできません。", pt: "O Windows inicia a partir desta partição. Ela não pode ser alterada, formatada nem excluída.", zh: "Windows 从此分区启动。不能更改、格式化或删除它。"),
        Why::SystemPart => t!("Здесь лежат файлы, с которых запускается Windows. Можно открыть и переименовать; размер, буква, форматирование и удаление закрыты.", "Windows starts from the files on this volume. You can open and rename it; size, letter, format and delete are locked.", ja: "Windows はこのボリュームのファイルから起動します。開くことと名前の変更はできますが、サイズ、ドライブ文字、フォーマット、削除はロックされています。", pt: "O Windows inicia a partir dos arquivos deste volume. Você pode abri-lo e renomeá-lo; tamanho, letra, formatação e exclusão estão bloqueados.", zh: "Windows 从此卷上的文件启动。可以打开和重命名；大小、驱动器号、格式化和删除已锁定。"),
        Why::Recovery => t!("Здесь лежит среда восстановления Windows. Раздел нельзя менять, форматировать и удалять.", "This holds the Windows recovery environment. It can’t be changed, formatted or deleted.", ja: "Windows 回復環境が入っています。変更、フォーマット、削除はできません。", pt: "Aqui fica o ambiente de recuperação do Windows. Não pode ser alterada, formatada nem excluída.", zh: "此处是 Windows 恢复环境。不能更改、格式化或删除。"),
        Why::Msr => t!("Это место Windows держит за собой для своих нужд. Раздел нельзя менять, форматировать и удалять.", "Windows keeps this space for itself. It can’t be changed, formatted or deleted.", ja: "Windows が自身のために確保している領域です。変更、フォーマット、削除はできません。", pt: "O Windows reserva este espaço para si. Não pode ser alterado, formatado nem excluído.", zh: "Windows 为自身保留此空间。不能更改、格式化或删除。"),
        Why::Oem => t!("Это скрытый раздел производителя компьютера. Его нельзя менять, форматировать и удалять.", "This is the computer maker’s hidden partition. It can’t be changed, formatted or deleted.", ja: "コンピューター メーカーの非表示パーティションです。変更、フォーマット、削除はできません。", pt: "Esta é a partição oculta do fabricante do computador. Não pode ser alterada, formatada nem excluída.", zh: "这是计算机制造商的隐藏分区。不能更改、格式化或删除。"),
        Why::Unknown => t!("Windows не знает этот тип раздела: он может принадлежать другой системе. Здесь его нельзя менять, форматировать и удалять.", "Windows doesn’t know this kind of partition; it may belong to another system. It can’t be changed, formatted or deleted here.", ja: "Windows はこの種類のパーティションを認識しません。別のシステムのものかもしれません。ここでは変更、フォーマット、削除はできません。", pt: "O Windows não conhece este tipo de partição; ela pode pertencer a outro sistema. Não pode ser alterada, formatada nem excluída aqui.", zh: "Windows 不认识这种分区，它可能属于其他系统。此处不能更改、格式化或删除。"),
        Why::Windows if this_program_too => t!("Это системный диск: с него работает Windows и эта программа. Можно открыть и переименовать; размер, буква, форматирование и удаление закрыты.", "This is the system drive: Windows and this program run from it. You can open and rename it; size, letter, format and delete are locked.", ja: "これはシステム ドライブです。Windows とこのプログラムはここから実行されています。開くことと名前の変更はできますが、サイズ、ドライブ文字、フォーマット、削除はロックされています。", pt: "Esta é a unidade do sistema: o Windows e este programa são executados a partir dela. Você pode abri-la e renomeá-la; tamanho, letra, formatação e exclusão estão bloqueados.", zh: "这是系统驱动器：Windows 和本程序都从它运行。可以打开和重命名；大小、驱动器号、格式化和删除已锁定。"),
        Why::Windows => t!("Это системный диск: с него работает Windows. Можно открыть и переименовать; размер, буква, форматирование и удаление закрыты.", "This is the system drive: Windows runs from it. You can open and rename it; size, letter, format and delete are locked.", ja: "これはシステム ドライブです。Windows はここから実行されています。開くことと名前の変更はできますが、サイズ、ドライブ文字、フォーマット、削除はロックされています。", pt: "Esta é a unidade do sistema: o Windows é executado a partir dela. Você pode abri-la e renomeá-la; tamanho, letra, formatação e exclusão estão bloqueados.", zh: "这是系统驱动器：Windows 从它运行。可以打开和重命名；大小、驱动器号、格式化和删除已锁定。"),
        Why::ThisProgram => t!("С этого тома работает эта программа. Можно открыть и переименовать; размер, буква, форматирование и удаление закрыты.", "This program runs from this volume. You can open and rename it; size, letter, format and delete are locked.", ja: "このプログラムはこのボリュームから実行されています。開くことと名前の変更はできますが、サイズ、ドライブ文字、フォーマット、削除はロックされています。", pt: "Este programa é executado a partir deste volume. Você pode abri-lo e renomeá-lo; tamanho, letra, formatação e exclusão estão bloqueados.", zh: "本程序从此卷运行。可以打开和重命名；大小、驱动器号、格式化和删除已锁定。"),
        Why::PageFile => t!("Здесь Windows держит файл подкачки. Можно открыть и переименовать; размер, буква, форматирование и удаление закрыты.", "Windows keeps its page file here. You can open and rename it; size, letter, format and delete are locked.", ja: "Windows はここにページ ファイルを置いています。開くことと名前の変更はできますが、サイズ、ドライブ文字、フォーマット、削除はロックされています。", pt: "O Windows mantém o arquivo de paginação aqui. Você pode abri-lo e renomeá-lo; tamanho, letra, formatação e exclusão estão bloqueados.", zh: "Windows 的页面文件位于此处。可以打开和重命名；大小、驱动器号、格式化和删除已锁定。"),
        Why::Hibernation => t!("Здесь Windows хранит файл гибернации. Можно открыть и переименовать; размер, буква, форматирование и удаление закрыты.", "Windows keeps its hibernation file here. You can open and rename it; size, letter, format and delete are locked.", ja: "Windows はここに休止状態ファイルを置いています。開くことと名前の変更はできますが、サイズ、ドライブ文字、フォーマット、削除はロックされています。", pt: "O Windows mantém o arquivo de hibernação aqui. Você pode abri-lo e renomeá-lo; tamanho, letra, formatação e exclusão estão bloqueados.", zh: "Windows 的休眠文件位于此处。可以打开和重命名；大小、驱动器号、格式化和删除已锁定。"),
        Why::NotAdmin => t!("Без прав администратора тома можно только смотреть и открывать.", "Without administrator rights volumes can only be viewed and opened.", ja: "管理者権限がないと、ボリュームは表示と開くことしかできません。", pt: "Sem direitos de administrador, os volumes só podem ser vistos e abertos.", zh: "没有管理员权限时，只能查看和打开卷。"),
        Why::DiskReadOnly => t!("Диск защищён от записи: изменить на нём ничего нельзя.", "The disk is read-only: nothing on it can be changed.", ja: "ディスクは読み取り専用です。何も変更できません。", pt: "O disco é somente leitura: nada nele pode ser alterado.", zh: "磁盘为只读：无法更改其中的任何内容。"),
        Why::DiskOffline => t!("Диск отключён в Windows: изменить на нём ничего нельзя.", "The disk is offline in Windows: nothing on it can be changed.", ja: "ディスクは Windows でオフラインです。何も変更できません。", pt: "O disco está offline no Windows: nada nele pode ser alterado.", zh: "该磁盘在 Windows 中处于脱机状态：无法更改其中的任何内容。"),
        Why::NoLetter => t!("У тома нет буквы. Дайте ему букву, чтобы открыть, отформатировать, изменить размер или удалить.", "This volume has no letter. Give it one to open, format, resize or delete it.", ja: "このボリュームにはドライブ文字がありません。開く、フォーマット、サイズ変更、削除を行うには文字を割り当ててください。", pt: "Este volume não tem letra. Atribua uma para abri-lo, formatá-lo, redimensioná-lo ou excluí-lo.", zh: "此卷没有驱动器号。请为其分配一个，以便打开、格式化、调整大小或删除。"),
        Why::NotAVolume | Why::NotFree => t!("Здесь этого сделать нельзя.", "That can’t be done here.", ja: "ここではそれを行えません。", pt: "Isso não pode ser feito aqui.", zh: "此处无法执行该操作。"),
        Why::WrongLetter => t!("Введена не та буква. Ничего не сделано.", "That isn’t this volume’s letter. Nothing was done.", ja: "このボリュームのドライブ文字ではありません。何も行われませんでした。", pt: "Essa não é a letra deste volume. Nada foi feito.", zh: "这不是此卷的驱动器号。未执行任何操作。"),
        Why::OutOfRange | Why::SameSize => t!("Windows не допускает такой размер. Ничего не сделано.", "Windows doesn’t allow that size. Nothing was done.", ja: "Windows はそのサイズを許可しません。何も行われませんでした。", pt: "O Windows não permite esse tamanho. Nada foi feito.", zh: "Windows 不允许该大小。未执行任何操作。"),
        Why::SameLetter | Why::LetterTaken => t!("Эта буква занята. Ничего не сделано.", "That letter is in use. Nothing was done.", ja: "そのドライブ文字は使用中です。何も行われませんでした。", pt: "Essa letra está em uso. Nada foi feito.", zh: "该驱动器号已被使用。未执行任何操作。"),
        Why::LabelTooLong => t!("Метка длиннее 32 знаков. Ничего не сделано.", "The label is longer than 32 characters. Nothing was done.", ja: "ラベルが 32 文字を超えています。何も行われませんでした。", pt: "O rótulo tem mais de 32 caracteres. Nada foi feito.", zh: "卷标超过 32 个字符。未执行任何操作。"),
        Why::Changed => t!("Пока был открыт диалог, разметка диска изменилась. Ничего не сделано: посмотрите ещё раз и повторите.", "The disk changed while the dialog was open. Nothing was done: look again and retry.", ja: "ダイアログを開いている間にディスクが変更されました。何も行われませんでした。もう一度確認してやり直してください。", pt: "O disco mudou enquanto a caixa de diálogo estava aberta. Nada foi feito: confira de novo e tente outra vez.", zh: "对话框打开期间磁盘发生了变化。未执行任何操作：请重新查看后再试。"),
        Why::Gone => t!("Этого тома больше нет. Ничего не сделано.", "The volume is no longer there. Nothing was done.", ja: "そのボリュームはもうありません。何も行われませんでした。", pt: "O volume não existe mais. Nada foi feito.", zh: "该卷已不存在。未执行任何操作。"),
    };
    s.to_owned()
}

/// What a failed operation says (the system's message when it is one).
pub fn failed(f: &Fail) -> String {
    match f {
        Fail::Refused(w) => why(*w, false),
        Fail::System(m) => tf!("Windows не выполнила это: {}", "Windows didn’t do it: {}", ja: "Windows は実行しませんでした: {}", pt: "O Windows não fez isso: {}", zh: "Windows 未执行：{}", m),
        Fail::Unformatted(m) => tf!("Раздел создан, но не отформатирован: {}", "The partition was made but not formatted: {}", ja: "パーティションは作成されましたが、フォーマットされていません: {}", pt: "A partição foi criada, mas não formatada: {}", zh: "分区已创建，但未格式化：{}", m),
        Fail::LetterLost(m) => tf!("Теперь у тома нет буквы ({}). Дайте её через «Изменить букву».", "The volume has no letter now ({}). Give it one with Change letter.", ja: "ボリュームにドライブ文字がなくなりました ({})。[ドライブ文字の変更] で割り当ててください。", pt: "O volume está sem letra agora ({}). Atribua uma em Alterar letra.", zh: "此卷现在没有驱动器号（{}）。请用“更改驱动器号”分配一个。", m),
        Fail::Cancelled => String::new(),
    }
}

pub fn read_failed(m: &str) -> String {
    tf!("Не удаётся прочитать диски: {}", "Can’t read the disks: {}", ja: "ディスクを読み取れません: {}", pt: "Não é possível ler os discos: {}", zh: "无法读取磁盘：{}", m)
}
pub fn reading() -> &'static str {
    t!("Читаю диски…", "Reading the disks…", ja: "ディスクを読み取っています…", pt: "Lendo os discos…", zh: "正在读取磁盘…")
}
pub fn refreshed() -> &'static str {
    t!("Список дисков обновлён", "Disk list refreshed", ja: "ディスクの一覧を更新しました", pt: "Lista de discos atualizada", zh: "磁盘列表已刷新")
}
pub fn wait_op() -> &'static str {
    t!("Дождитесь конца текущей операции", "Wait for the current operation to finish", ja: "現在の操作が終わるまでお待ちください", pt: "Aguarde o fim da operação atual", zh: "请等待当前操作完成")
}
pub fn op_note() -> &'static str {
    t!("Окно остаётся рабочим. Не выключайте компьютер и не отключайте диск.", "The window stays usable. Don’t turn off the computer or unplug the disk.", ja: "ウィンドウはそのまま使えます。コンピューターの電源を切ったり、ディスクを取り外したりしないでください。", pt: "A janela continua utilizável. Não desligue o computador nem desconecte o disco.", zh: "窗口仍可使用。请勿关闭计算机或拔出磁盘。")
}

fn plural_ru(n: usize, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    let (d, h) = (n % 10, n % 100);
    if d == 1 && h != 11 {
        one
    } else if (2..=4).contains(&d) && !(12..=14).contains(&h) {
        few
    } else {
        many
    }
}

pub fn disks_count(n: usize) -> String {
    let ru = plural_ru(n, "диск", "диска", "дисков");
    let en = if n == 1 { "disk" } else { "disks" };
    let pt = if n == 1 { "disco" } else { "discos" };
    tf!("{} {}", "{} {}", ja: "ディスク {}{}", pt: "{} {}", zh: "{} 个磁盘{}", n, t!(ru, en, ja: "", pt: pt, zh: ""))
}
pub fn volumes_count(n: usize) -> String {
    let ru = plural_ru(n, "том", "тома", "томов");
    let en = if n == 1 { "volume" } else { "volumes" };
    tf!("{} {}", "{} {}", ja: "ボリューム {}{}", pt: "{} {}", zh: "{} 个卷{}", n, t!(ru, en, ja: "", pt: en, zh: ""))
}
pub fn unallocated_total(size: &str) -> String {
    tf!("не занято {}", "unallocated {}", ja: "未割り当て {}", pt: "não alocado {}", zh: "未分配 {}", size)
}

// the dialogs

pub fn resize_title(name: &str) -> String {
    tf!("Изменить размер: {}", "Resize {}", ja: "サイズ変更: {}", pt: "Redimensionar {}", zh: "调整大小：{}", name)
}
pub fn resize_text() -> &'static str {
    t!("Файлы остаются на месте. Уменьшить можно до того, что разрешит Windows, увеличить — на незанятое место сразу за томом.", "Files stay where they are. The volume can shrink as far as Windows allows and grow into the unallocated space right after it.", ja: "ファイルはそのまま残ります。Windows が許す範囲まで縮小でき、直後の未割り当て領域まで拡張できます。", pt: "Os arquivos ficam onde estão. O volume pode encolher até onde o Windows permite e crescer no espaço não alocado logo após ele.", zh: "文件保持原位。卷可以缩小到 Windows 允许的程度，也可以扩展到紧随其后的未分配空间。")
}
pub fn asking_bounds() -> &'static str {
    t!("Спрашиваю у Windows, насколько можно изменить размер…", "Asking Windows how far the volume can go…", ja: "Windows に変更できる範囲を問い合わせています…", pt: "Perguntando ao Windows até onde o volume pode ir…", zh: "正在询问 Windows 卷可以调整的范围…")
}
pub fn bounds_failed(m: &str) -> String {
    tf!("Windows не ответила, какой размер возможен: {}", "Windows didn’t say which sizes are possible: {}", ja: "Windows から可能なサイズの応答がありません: {}", pt: "O Windows não informou quais tamanhos são possíveis: {}", zh: "Windows 未说明可用的大小：{}", m)
}
pub fn shrink_by(s: &str) -> String {
    tf!("Уменьшить на {}", "Shrink by {}", ja: "{} 縮小", pt: "Reduzir {}", zh: "缩小 {}", s)
}
pub fn extend_by(s: &str) -> String {
    tf!("Увеличить на {}", "Extend by {}", ja: "{} 拡張", pt: "Estender {}", zh: "扩展 {}", s)
}
pub fn minimum(s: &str) -> String {
    tf!("Минимум {}", "Minimum {}", ja: "最小 {}", pt: "Mínimo {}", zh: "最小 {}", s)
}
pub fn maximum(s: &str) -> String {
    tf!("Максимум {}", "Maximum {}", ja: "最大 {}", pt: "Máximo {}", zh: "最大 {}", s)
}
pub fn all_of_it(s: &str) -> String {
    tf!("Всё место · {}", "All of it · {}", ja: "すべて · {}", pt: "Tudo · {}", zh: "全部 · {}", s)
}
pub fn legend_free(s: &str) -> String {
    tf!("Не занято {}", "Unallocated {}", ja: "未割り当て {}", pt: "Não alocado {}", zh: "未分配 {}", s)
}
pub fn legend_left(s: &str) -> String {
    tf!("Останется не занято {}", "Left unallocated {}", ja: "残りの未割り当て {}", pt: "Restará não alocado {}", zh: "剩余未分配 {}", s)
}
pub fn legend_new(letter: char, s: &str) -> String {
    tf!("Новый том {}: · {}", "New volume {}: · {}", ja: "新しいボリューム {}: · {}", pt: "Novo volume {}: · {}", zh: "新建卷 {}: · {}", letter, s)
}
pub fn confirm_letter(l: char) -> String {
    tf!("Чтобы подтвердить, введите букву диска: {}", "To confirm, type the drive letter: {}", ja: "確認のためドライブ文字を入力してください: {}", pt: "Para confirmar, digite a letra da unidade: {}", zh: "要确认，请输入驱动器号：{}", l)
}
pub fn delete_title(name: &str) -> String {
    tf!("Удалить том {}?", "Delete the volume {}?", ja: "ボリューム {} を削除しますか?", pt: "Excluir o volume {}?", zh: "删除卷 {}？", name)
}
pub fn delete_text(used: &str) -> String {
    tf!("Все файлы на нём ({}) будут стёрты, место станет незанятым. Отменить это нельзя.", "Every file on it ({}) is erased and the space becomes unallocated. This can’t be undone.", ja: "その中のすべてのファイル ({}) が消去され、領域は未割り当てになります。元に戻すことはできません。", pt: "Todos os arquivos nele ({}) serão apagados e o espaço ficará não alocado. Isso não pode ser desfeito.", zh: "其中的所有文件（{}）都将被清除，空间变为未分配。此操作无法撤消。", used)
}
pub fn letter_title(name: &str) -> String {
    tf!("Изменить букву: {}", "Change the letter of {}", ja: "ドライブ文字の変更: {}", pt: "Alterar a letra de {}", zh: "更改驱动器号：{}", name)
}
pub fn letter_text(l: Option<char>) -> String {
    match l {
        Some(l) => tf!("Программы, использующие {}:\\, перестанут находить свои файлы.", "Programs that use {}:\\ will stop finding their files.", ja: "{}:\\ を使っているプログラムはファイルを見つけられなくなります。", pt: "Programas que usam {}:\\ deixarão de encontrar seus arquivos.", zh: "使用 {}:\\ 的程序将找不到它们的文件。", l),
        None => String::new(),
    }
}
pub fn change_to(l: char) -> String {
    tf!("Сменить на {}:", "Change to {}:", ja: "{}: に変更", pt: "Alterar para {}:", zh: "更改为 {}:", l)
}
pub fn free_letters() -> &'static str {
    t!("Свободные буквы", "Free letters", ja: "使用可能な文字", pt: "Letras livres", zh: "可用驱动器号")
}
pub fn letter() -> &'static str {
    t!("Буква", "Letter", ja: "ドライブ文字", pt: "Letra", zh: "驱动器号")
}
pub fn label_title(l: char) -> String {
    tf!("Метка тома {}:", "Label for {}:", ja: "{}: のラベル", pt: "Rótulo de {}:", zh: "{}: 的卷标", l)
}
pub fn up_to_32() -> &'static str {
    t!("До 32 знаков", "Up to 32 characters", ja: "32 文字まで", pt: "Até 32 caracteres", zh: "最多 32 个字符")
}
pub fn save() -> &'static str {
    t!("Сохранить", "Save", ja: "保存", pt: "Salvar", zh: "保存")
}
pub fn format_title(name: &str) -> String {
    tf!("Форматировать {}?", "Format {}?", ja: "{} をフォーマットしますか?", pt: "Formatar {}?", zh: "格式化 {}？", name)
}
pub fn format_text(used: &str) -> String {
    tf!("Форматирование выполняет сама Windows: откроется её окно, где выбираются файловая система и метка. Все файлы на томе ({}) будут стёрты.", "Formatting is done by Windows itself: its own window opens, where you pick the file system and label. Every file on the volume ({}) will be erased.", ja: "フォーマットは Windows 自身が行います。Windows のウィンドウが開き、そこでファイル システムとラベルを選びます。ボリューム上のすべてのファイル ({}) が消去されます。", pt: "A formatação é feita pelo próprio Windows: abre-se a janela dele, onde você escolhe o sistema de arquivos e o rótulo. Todos os arquivos do volume ({}) serão apagados.", zh: "格式化由 Windows 自己完成：将打开它的窗口，在其中选择文件系统和卷标。卷上的所有文件（{}）都将被清除。", used)
}
pub fn open_windows_dialog() -> &'static str {
    t!("Открыть окно Windows", "Open the Windows dialog", ja: "Windows のダイアログを開く", pt: "Abrir a caixa de diálogo do Windows", zh: "打开 Windows 对话框")
}
pub fn new_title() -> &'static str {
    t!("Новый том", "New volume", ja: "新しいボリューム", pt: "Novo volume", zh: "新建卷")
}
pub fn new_text(disk: u32, size: &str) -> String {
    tf!("На диске {} не занято {}.", "Disk {} has {} unallocated.", ja: "ディスク {} に {} の未割り当て領域があります。", pt: "O disco {} tem {} não alocados.", zh: "磁盘 {} 有 {} 未分配空间。", disk, size)
}
pub fn create_volume(l: char) -> String {
    tf!("Создать том {}:", "Create volume {}:", ja: "ボリューム {}: を作成", pt: "Criar volume {}:", zh: "创建卷 {}:", l)
}
pub fn label() -> &'static str {
    t!("Метка", "Label", ja: "ラベル", pt: "Rótulo", zh: "卷标")
}

// operations as they run and end

pub fn doing_shrink(name: &str) -> String {
    tf!("Уменьшаю {}", "Shrinking {}", ja: "{} を縮小しています", pt: "Reduzindo {}", zh: "正在缩小 {}", name)
}
pub fn doing_extend(name: &str) -> String {
    tf!("Увеличиваю {}", "Extending {}", ja: "{} を拡張しています", pt: "Estendendo {}", zh: "正在扩展 {}", name)
}
pub fn doing_delete(name: &str) -> String {
    tf!("Удаляю {}", "Deleting {}", ja: "{} を削除しています", pt: "Excluindo {}", zh: "正在删除 {}", name)
}
pub fn doing_create(l: char) -> String {
    tf!("Создаю том {}:", "Creating volume {}:", ja: "ボリューム {}: を作成しています", pt: "Criando o volume {}:", zh: "正在创建卷 {}:", l)
}
pub fn doing_letter(name: &str) -> String {
    tf!("Меняю букву {}", "Changing the letter of {}", ja: "{} のドライブ文字を変更しています", pt: "Alterando a letra de {}", zh: "正在更改 {} 的驱动器号", name)
}
pub fn doing_label(name: &str) -> String {
    tf!("Меняю метку {}", "Renaming {}", ja: "{} の名前を変更しています", pt: "Renomeando {}", zh: "正在重命名 {}", name)
}
pub fn doing_format(name: &str) -> String {
    tf!("Форматирование {} в окне Windows", "Formatting {} in the Windows dialog", ja: "Windows のダイアログで {} をフォーマットしています", pt: "Formatando {} na caixa de diálogo do Windows", zh: "正在 Windows 对话框中格式化 {}", name)
}
pub fn done_resize() -> &'static str {
    t!("Размер изменён", "Volume resized", ja: "サイズを変更しました", pt: "Volume redimensionado", zh: "已调整卷大小")
}
pub fn done_delete() -> &'static str {
    t!("Том удалён", "Volume deleted", ja: "ボリュームを削除しました", pt: "Volume excluído", zh: "已删除卷")
}
pub fn done_create() -> &'static str {
    t!("Том создан", "Volume created", ja: "ボリュームを作成しました", pt: "Volume criado", zh: "已创建卷")
}
pub fn done_letter(l: char) -> String {
    tf!("Теперь это диск {}:", "This is now drive {}:", ja: "これでドライブ {}: になりました", pt: "Agora esta é a unidade {}:", zh: "现在这是驱动器 {}:", l)
}
pub fn done_label() -> &'static str {
    t!("Метка изменена", "Label changed", ja: "ラベルを変更しました", pt: "Rótulo alterado", zh: "已更改卷标")
}
pub fn done_format() -> &'static str {
    t!("Том отформатирован", "Volume formatted", ja: "ボリュームをフォーマットしました", pt: "Volume formatado", zh: "已格式化卷")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_agree_with_their_number() {
        assert_eq!((disks_count(1), disks_count(2), disks_count(5), disks_count(11), disks_count(22)), ("1 диск".into(), "2 диска".into(), "5 дисков".into(), "11 дисков".into(), "22 диска".into()));
        assert_eq!((volumes_count(4), volumes_count(21)), ("4 тома".into(), "21 том".into()), "the tests run in Russian");
    }
}
