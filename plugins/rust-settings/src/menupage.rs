//! The Right-click menu page: a card with a small picture of the menu of a file, a folder, a folder's background or a drive (the
//! system's own items dim, under them what the extensions add), and the list of the extensions, each with the switch that hides it.
//! What the system says and takes is `os().menu_exts()` and `os().menu_set()` (menu.rs); how the card looks is draw/menu.rs.
use std::cell::Cell;

use crate::{
    Extra, GAct, Group, Line, Row, Tile,
    menu::{Entry, Lock, Target},
    os::os,
};

thread_local! { static TAB: Cell<Target> = const { Cell::new(Target::File) } } // what the picture of the menu is of

#[must_use]
pub fn tab() -> Target {
    TAB.get()
}

pub fn set_tab(t: Target) {
    TAB.set(t);
}

/// An extension's line in the picture of the menu.
#[derive(Clone, Debug)]
pub struct Shown {
    pub clsid: String,
    pub label: String,
    pub glyph: &'static str,
    pub color: u32,
    pub on: bool,
}

/// The card at the top of the page.
#[derive(Clone, Debug)]
pub struct MenuCard {
    /// The extensions are still being read: a spinner, and bars where the menu will be.
    pub loading: bool,
    pub title: String,
    pub sub: String,
    /// The File / Folder / Background / Drive switch is there (not while loading, not when there is nothing to show).
    pub tabs: bool,
    pub tab: Target,
    /// The system's own items of the menu: words and glyph.
    pub core: Vec<(&'static str, &'static str)>,
    /// What the extensions add to this menu, the hidden ones too (they fold away).
    pub items: Vec<Shown>,
    /// What stands under the system's items when no extension shows; empty when one does.
    pub none: String,
}

impl Target {
    /// The word of the switch.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Target::File => t!("Файл", "File", ja: "ファイル", pt: "Arquivo", zh: "文件"),
            Target::Folder => t!("Папка", "Folder", ja: "フォルダー", pt: "Pasta", zh: "文件夹"),
            Target::Bg => t!("Фон", "Background", ja: "背景", pt: "Fundo", zh: "背景"),
            Target::Drive => t!("Диск", "Drive", ja: "ドライブ", pt: "Unidade", zh: "驱动器"),
        }
    }

    /// What a line of the list says an extension is for.
    fn plural(self) -> &'static str {
        match self {
            Target::File => t!("Файлы", "Files", ja: "ファイル", pt: "Arquivos", zh: "文件"),
            Target::Folder => t!("Папки", "Folders", ja: "フォルダー", pt: "Pastas", zh: "文件夹"),
            Target::Bg => t!("Фон папки", "Folder background", ja: "フォルダーの背景", pt: "Fundo da pasta", zh: "文件夹背景"),
            Target::Drive => t!("Диски", "Drives", ja: "ドライブ", pt: "Unidades", zh: "驱动器"),
        }
    }

    /// The glyph and the name of what the picture of the menu belongs to.
    #[must_use]
    pub fn sample(self) -> (&'static str, &'static str) {
        match self {
            Target::File => ("M7 3h7l4 4v14H7zM14 3v4h4", t!("Квартальный отчёт.pdf", "Quarterly report.pdf", ja: "四半期レポート.pdf", pt: "Relatório trimestral.pdf", zh: "季度报告.pdf")),
            Target::Folder => ("M3.5 7.5V18h17V9h-9l-2-2h-6z", t!("Проекты", "Projects", ja: "プロジェクト", pt: "Projetos", zh: "项目")),
            Target::Bg => ("M4 5h16v14H4zM4 9h16", t!("Пустое место в папке", "Empty space in a folder", ja: "フォルダー内の空白部分", pt: "Espaço vazio em uma pasta", zh: "文件夹中的空白处")),
            Target::Drive => (crate::look::DRIVE, t!("Локальный диск (C:)", "Local Disk (C:)", ja: "ローカル ディスク (C:)", pt: "Disco Local (C:)", zh: "本地磁盘 (C:)")),
        }
    }

    /// The system's own items at the top of the picture.
    fn core(self) -> Vec<(&'static str, &'static str)> {
        const OPEN: &str = "M5 12h13M13 7l5 5-5 5";
        const COPY: &str = "M9 9h10v11H9zM5 15V4h10";
        let (open, copy) = ((t!("Открыть", "Open", ja: "開く", pt: "Abrir", zh: "打开"), OPEN), (t!("Копировать", "Copy", ja: "コピー", pt: "Copiar", zh: "复制"), COPY));
        match self {
            Target::File => vec![open, copy, (t!("Переименовать", "Rename", ja: "名前の変更", pt: "Renomear", zh: "重命名"), "M4 20h4L19 9l-4-4L4 16z")],
            Target::Folder => vec![open, (t!("Открыть в новой вкладке", "Open in new tab", ja: "新しいタブで開く", pt: "Abrir em nova guia", zh: "在新标签页中打开"), "M4 6h16v13H4zM4 10h16M12 13v4M10 15h4"), copy],
            Target::Bg => vec![
                (t!("Вид", "View", ja: "表示", pt: "Exibir", zh: "查看"), crate::look::APP_GRID),
                (t!("Сортировка", "Sort by", ja: "並べ替え", pt: "Classificar por", zh: "排序方式"), "M7 5v14M4 8l3-3 3 3M17 19V5M14 16l3 3 3-3"),
                (t!("Создать", "New", ja: "新規作成", pt: "Novo", zh: "新建"), crate::look::PLUS),
            ],
            Target::Drive => vec![
                open,
                (t!("Форматировать…", "Format…", ja: "フォーマット…", pt: "Formatar…", zh: "格式化…"), "M3 14h18v5H3zM3 14l2.5-8h13L21 14"),
                (t!("Свойства", "Properties", ja: "プロパティ", pt: "Propriedades", zh: "属性"), "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v5M12 8h.01"),
            ],
        }
    }
}

/// "Files, folders, drives".
fn targets_text(e: &Entry) -> String {
    let mut s = String::new();
    for (i, t) in e.targets.iter().enumerate() {
        if i == 0 {
            s.push_str(t.plural());
        } else {
            s.push_str(", ");
            s.push_str(&t.plural().to_lowercase());
        }
    }
    s
}

/// What is said when the switch of a line that is not ours to change is clicked.
#[must_use]
pub fn lock_text(l: Lock) -> &'static str {
    match l {
        Lock::Other => t!("Скрыто другой программой", "Hidden by another program", ja: "別のプログラムによって非表示", pt: "Ocultado por outro programa", zh: "已被其他程序隐藏"),
        _ => t!("Задано вашей организацией", "Set by your organization", ja: "組織によって設定されています", pt: "Definido pela sua organização", zh: "由你的组织设置"),
    }
}

fn line(e: &Entry) -> Line {
    let named = !e.name.is_empty();
    let label = if named { e.name.clone() } else { t!("Безымянное расширение", "Unnamed extension", ja: "名前のない拡張機能", pt: "Extensão sem nome", zh: "未命名的扩展").to_string() };
    let mut l = Line::new(Row::Ext(label, e.clsid.clone(), e.lock)).key(format!("cx:{}", e.clsid)).tile(Tile::Solid(e.glyph, e.color));
    let what = targets_text(e);
    l.sub = match (named, e.lock) {
        (false, _) => format!("{} \u{b7} {what}", e.clsid),
        (true, Lock::Free) => what,
        (true, lock) => format!("{} \u{b7} {what}", lock_text(lock)),
    };
    l.badge = if e.lock != Lock::Free {
        Some((t!("Управляется", "Managed", ja: "管理対象", pt: "Gerenciado", zh: "受管理").into(), crate::Tone::Dim))
    } else if !named {
        Some((t!("Нет имени в реестре", "No name in registry", ja: "レジストリに名前なし", pt: "Sem nome no registro", zh: "注册表中没有名称").into(), crate::Tone::Dim))
    } else {
        None
    };
    if named && !e.item.is_empty() && e.item != e.name {
        l.val = format!("\u{201c}{}\u{201d}", e.item);
    }
    (l.on, l.lock, l.dis) = (Some(e.on), e.lock != Lock::Free, e.lock != Lock::Free);
    l
}

/// The page, with `q` in its search box.
pub(crate) fn menu_rows(q: &str) -> Vec<Group> {
    let Some(all) = os().menu_exts() else {
        let card = MenuCard {
            loading: true,
            title: t!("Читаем расширения…", "Reading extensions…", ja: "拡張機能を読み込んでいます…", pt: "Lendo as extensões…", zh: "正在读取扩展…").into(),
            sub: t!("Смотрим, что приложения добавили в меню.", "Looking through what apps have added to the menu.", ja: "アプリがメニューに追加した項目を調べています。", pt: "Verificando o que os apps adicionaram ao menu.", zh: "正在查看应用向菜单添加了什么。").into(),
            tabs: false,
            tab: tab(),
            core: Vec::new(),
            items: Vec::new(),
            none: String::new(),
        };
        return vec![Group::new("").extra(Extra::Menu(Box::new(card)))];
    };
    let tab = tab();
    let items: Vec<Shown> = all
        .iter()
        .filter(|e| e.targets.contains(&tab))
        .map(|e| Shown {
            clsid: e.clsid.clone(),
            label: [&e.item, &e.name].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_else(|| t!("Расширение оболочки", "Shell extension", ja: "シェル拡張", pt: "Extensão do shell", zh: "外壳扩展").into()),
            glyph: e.glyph,
            color: e.color,
            on: e.on,
        })
        .collect();
    let shown = all.iter().filter(|e| e.on).count();
    let hidden = all.len() - shown;
    let none = if all.is_empty() {
        t!("Дополнительных пунктов нет", "No extra items", ja: "追加の項目はありません", pt: "Nenhum item extra", zh: "没有额外的项目")
    } else if items.iter().any(|i| i.on) {
        ""
    } else {
        t!("Все дополнительные пункты скрыты", "All extra items are hidden", ja: "追加の項目はすべて非表示です", pt: "Todos os itens extras estão ocultos", zh: "所有额外的项目都已隐藏")
    };
    let card = MenuCard {
        loading: false,
        title: if all.is_empty() {
            t!("В меню правой кнопки нет ничего лишнего", "Nothing extra in your right-click menu", ja: "右クリック メニューに余分な項目はありません", pt: "Nada a mais no menu do botão direito", zh: "右键菜单里没有多余的项目").into()
        } else {
            tf!("Показано расширений: {} из {}", "{} of {} extensions shown", ja: "{} / {} 個の拡張機能を表示中", pt: "{} de {} extensões exibidas", zh: "显示 {} / {} 个扩展", shown, all.len())
        },
        sub: if all.is_empty() {
            t!("Ни одно приложение не добавило своих пунктов. Когда добавит, они появятся здесь.", "No app has added its own items. When one does, it will show up here.", ja: "独自の項目を追加したアプリはありません。追加されると、ここに表示されます。", pt: "Nenhum app adicionou itens próprios. Quando algum adicionar, eles aparecerão aqui.", zh: "还没有应用添加自己的项目。有应用添加后，会显示在这里。")
        } else {
            t!(
                "Скройте те, которыми не пользуетесь. Ничего не удаляется: скрытое расширение только заблокировано, и всё вернётся, если удалить WinRust.",
                "Hide the ones you never use. Nothing is uninstalled \u{2014} a hidden extension is only blocked, and everything comes back if you remove WinRust.",
                ja: "使わないものを非表示にできます。アンインストールはされません。非表示の拡張機能はブロックされるだけで、WinRust を削除するとすべて元に戻ります。",
                pt: "Oculte as que você nunca usa. Nada é desinstalado \u{2014} uma extensão oculta fica apenas bloqueada, e tudo volta se você remover a WinRust.",
                zh: "隐藏你从不使用的扩展。不会卸载任何东西：隐藏的扩展只是被阻止，移除 WinRust 后一切都会恢复。"
            )
        }
        .into(),
        tabs: !all.is_empty(),
        tab,
        core: tab.core(),
        items,
        none: none.into(),
    };
    let mut gs = vec![Group::new("").extra(Extra::Menu(Box::new(card)))];
    if all.is_empty() {
        return gs;
    }
    let ql = q.trim().to_lowercase();
    let list: Vec<&Entry> = all.iter().filter(|e| ql.is_empty() || format!("{} {}", e.name, e.item).to_lowercase().contains(&ql)).collect();
    let count = if ql.is_empty() { String::new() } else { tf!("{} из {}", "{} of {}", ja: "{} / {}", pt: "{} de {}", zh: "{} / {}", list.len(), all.len()) };
    let mut g = Group::new(t!("Расширения", "Extensions", ja: "拡張機能", pt: "Extensões", zh: "扩展"))
        .note(if hidden == 0 { t!("показаны все", "all shown", ja: "すべて表示中", pt: "todas exibidas", zh: "全部显示").to_string() } else { tf!("скрыто: {}", "{} hidden", ja: "{} 個を非表示", pt: "{} ocultas", zh: "已隐藏 {} 个", hidden) })
        .extra(Extra::Search(count))
        .rows(list.iter().map(|e| line(e)).collect());
    if all.iter().any(|e| !e.on && e.lock == Lock::Free) {
        g = g.act(t!("Показать все", "Show all", ja: "すべて表示", pt: "Mostrar todas", zh: "全部显示"), false, GAct::MenuShowAll);
    }
    if list.is_empty() {
        g = g.empty(tf!(
            "Нет расширений по запросу «{}». Попробуйте название приложения или текст пункта меню.",
            "No extension matches \u{201c}{}\u{201d}. Try the app name or the menu item.",
            ja: "「{}」に一致する拡張機能はありません。アプリ名またはメニュー項目で試してください。",
            pt: "Nenhuma extensão corresponde a \u{201c}{}\u{201d}. Tente o nome do app ou o item do menu.",
            zh: "没有与“{}”匹配的扩展。请尝试应用名称或菜单项。",
            q.trim()
        ));
    }
    gs.push(g);
    gs.push(Group::new("").foot(t!(
        "Файловый менеджер WinRust показывает в своём меню те же расширения: скрытое здесь пропадает и там. Уже открытые окна сохраняют старое меню, пока их не открыть заново.",
        "WinRust File Manager shows the same extensions in its own menu, so anything hidden here is hidden there too. Windows that are already open keep their old menu until you reopen them.",
        ja: "WinRust ファイル マネージャーのメニューにも同じ拡張機能が表示されるため、ここで非表示にしたものはそちらでも非表示になります。すでに開いているウィンドウは、開き直すまで以前のメニューのままです。",
        pt: "O Gerenciador de Arquivos da WinRust mostra as mesmas extensões no próprio menu: o que for ocultado aqui também some lá. As janelas já abertas mantêm o menu antigo até serem reabertas.",
        zh: "WinRust 文件管理器在自己的菜单中显示相同的扩展，因此在这里隐藏的内容在那里也会隐藏。已打开的窗口在重新打开之前保留旧菜单。"
    )));
    gs
}

/// Shows every extension this page has hidden; how many came back.
pub fn show_all() -> usize {
    let o = os();
    o.menu_exts().unwrap_or_default().iter().filter(|e| !e.on && e.lock == Lock::Free && o.menu_set(&e.clsid, true)).count()
}
