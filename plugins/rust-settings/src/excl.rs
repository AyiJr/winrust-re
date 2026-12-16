//! The Search page: what the user leaves out of search, `%APPDATA%\WinRust\search-exclude.txt` (the file `winrust_common::search`
//! reads on every search: `D:\Builds` a folder, `W:` a whole drive, `node_modules` a name anywhere, `#` a comment). The lines are
//! classified by that module's own parser, so the page and the search never disagree on what a line means. What is written back
//! keeps every other line, comments and blank lines included, and the file's line ends.
//! Everything the window reads or writes goes through `os()` (os.rs), so the renders and the tests run on text in memory.
use std::sync::atomic::{AtomicBool, Ordering};

use winrust_common::{
    Lang,
    search::{Exclude, parse_excludes},
};

use crate::{
    Cmd, Group, Line, Op, Row, Tile, Tone,
    os::{Ping, os},
};

/// What a rule is, as the search reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// `D:\Builds`: that folder and everything in it.
    Folder,
    /// `W:`: the whole drive.
    Drive,
    /// `node_modules`: files and folders with that name wherever they are.
    Name,
}

/// A rule of the file as the page lists it: `text` is the line (a drive as `W:`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub kind: Kind,
    pub text: String,
}

/// Why a rule was not added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddErr {
    /// Nothing, or nothing the search would read as a rule.
    Empty,
    /// The rule (as listed) is there already.
    Dup(String),
}

/// A line without its line end, as the search parses it.
fn one(line: &str) -> Option<Exclude> {
    parse_excludes(line).into_iter().next()
}

fn kind_of(e: &Exclude) -> Kind {
    match (e.drive, e.parts.is_empty()) {
        (Some(_), true) => Kind::Drive,
        (Some(_), false) => Kind::Folder,
        (None, _) => Kind::Name,
    }
}

/// How a rule is written and listed: a drive as `W:`, anything else as typed (slashes the way Windows writes them).
fn listed(line: &str, e: &Exclude) -> String {
    match (e.drive, kind_of(e)) {
        (Some(d), Kind::Drive) => format!("{d}:"),
        _ => line.trim().trim_start_matches('\u{feff}').replace('/', "\\"),
    }
}

/// The rules of the file's text, in file order, each once (the same rule twice is listed once).
#[must_use]
pub fn rules(text: &str) -> Vec<Rule> {
    let mut seen: Vec<Exclude> = Vec::new();
    let mut out = Vec::new();
    for l in text.lines() {
        if let Some(e) = one(l)
            && !seen.contains(&e)
        {
            out.push(Rule { kind: kind_of(&e), text: listed(l, &e) });
            seen.push(e);
        }
    }
    out
}

/// The text with `value` added as a rule (and the rule as it is listed), or why not. A trailing `\` is dropped (`D:\Builds\` is `D:\Builds`).
pub fn add(text: &str, value: &str) -> Result<(String, String), AddErr> {
    let v = value.lines().next().unwrap_or("").trim().trim_end_matches(['\\', '/']).trim_end();
    let e = one(v).ok_or(AddErr::Empty)?;
    let shown = listed(v, &e);
    if text.lines().any(|l| one(l).as_ref() == Some(&e)) {
        return Err(AddErr::Dup(shown));
    }
    let eol = if text.is_empty() || text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = text.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    out.push_str(&shown);
    out.push_str(eol);
    Ok((out, shown))
}

/// The text without the rule `rule` (as listed): every line that means it goes, every other line stays as it was.
#[must_use]
pub fn remove(text: &str, rule: &str) -> String {
    let Some(e) = one(rule) else { return text.to_string() };
    text.split_inclusive('\n').filter(|l| one(l.trim_end_matches(['\r', '\n'])).as_ref() != Some(&e)).collect()
}

/// The drives of `all` that no rule leaves out as a whole.
#[must_use]
pub fn free_drives(text: &str, all: &[char]) -> Vec<char> {
    let taken: Vec<char> = rules(text).iter().filter(|r| r.kind == Kind::Drive).filter_map(|r| r.text.chars().next()).map(|c| c.to_ascii_uppercase()).collect();
    all.iter().copied().filter(|d| !taken.contains(&d.to_ascii_uppercase())).collect()
}

/// The drives of this PC that are not left out as a whole yet.
#[must_use]
pub fn free() -> Vec<char> {
    let o = os();
    free_drives(&o.excl_text(), &o.excl_drives())
}

/// A long path for a line: its start and its end, the middle cut (the mockup's 58 characters).
#[must_use]
pub fn short(v: &str) -> String {
    let c: Vec<char> = v.chars().collect();
    if c.len() <= 58 {
        return v.to_string();
    }
    let from = c[..c.len() - 1].iter().rposition(|&x| x == '\\').unwrap_or(c.len() - 1);
    format!("{}\u{2026}{}", c[..30].iter().collect::<String>(), c[from..].iter().collect::<String>())
}

// ---------------------------------------------------------------------------------------------------------------------
// words

#[must_use]
pub fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Folder => t!("Папка", "Folder", ja: "フォルダー", pt: "Pasta", zh: "文件夹"),
        Kind::Drive => t!("Диск целиком", "Whole drive", ja: "ドライブ全体", pt: "Unidade inteira", zh: "整个驱动器"),
        Kind::Name => t!("Имя где угодно", "Name anywhere", ja: "どこでも名前で除外", pt: "Nome em qualquer lugar", zh: "任意位置的名称"),
    }
}

/// "3 rules".
fn count_text(n: usize) -> String {
    match lang!() {
        Lang::Ru => {
            let w = if n % 10 == 1 && n % 100 != 11 {
                "правило"
            } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
                "правила"
            } else {
                "правил"
            };
            format!("{n} {w}")
        }
        Lang::En => format!("{n} rule{}", if n == 1 { "" } else { "s" }),
        Lang::Ja => format!("{n} 件のルール"),
        Lang::Pt => format!("{n} regra{}", if n == 1 { "" } else { "s" }),
        Lang::Zh => format!("{n} 条规则"),
    }
}

/// What the page says when a rule was not added.
#[must_use]
pub fn error_text(e: &AddErr) -> String {
    match e {
        AddErr::Empty => t!("Введите папку или имя файла", "Type a folder or file name", ja: "フォルダー名またはファイル名を入力してください", pt: "Digite uma pasta ou um nome de arquivo", zh: "请输入文件夹或文件名").to_string(),
        AddErr::Dup(v) => tf!("«{}» уже в списке", "{} is already in the list", ja: "「{}」はすでにリストにあります", pt: "\"{}\" já está na lista", zh: "“{}”已在列表中", v),
    }
}

#[must_use]
pub fn added_text(v: &str) -> String {
    tf!("«{}» исключено из поиска", "{} left out of search", ja: "{} を検索から除外しました", pt: "{} fora da pesquisa", zh: "已将 {} 从搜索中排除", v)
}

#[must_use]
pub fn removed_text(v: &str) -> String {
    tf!("«{}» снова в поиске", "{} is back in search", ja: "{} を検索に戻しました", pt: "{} voltou à pesquisa", zh: "{} 已恢复到搜索", v)
}

#[must_use]
pub fn save_failed() -> &'static str {
    t!("Не удалось записать search-exclude.txt", "Could not write search-exclude.txt", ja: "search-exclude.txt に書き込めませんでした", pt: "Não foi possível gravar search-exclude.txt", zh: "无法写入 search-exclude.txt")
}

/// The line of a drive in the list the "Add a whole drive" row opens: `D: · Data`.
#[must_use]
pub fn drive_item(d: char, label: &str) -> String {
    format!("{d}: \u{b7} {label}")
}

fn drive_value() -> String {
    if free().is_empty() {
        t!("Все добавлены", "All added", ja: "すべて追加済み", pt: "Todas adicionadas", zh: "已全部添加").into()
    } else {
        t!("Выбрать", "Choose", ja: "選択", pt: "Escolher", zh: "选择").into()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the page

const FOLDER: &str = "M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z";
const ADD_FOLDER: &str = "M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2zM12 11v5M9.5 13.5h5";
const DISK: &str = "M4 7h16v10H4zM4 13h16M16.5 15.5h.01";
const NAME: &str = "M4 7h16M4 12h10M4 17h6";
const WARN: &str = "M12 8.5v5M12 16.5h.01M10.3 3.9L2.5 17.5a2 2 0 0 0 1.7 3h15.6a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z";

/// The tile of a rule: the mockup's glyph and colour for each kind.
fn tile(k: Kind) -> Tile {
    match k {
        Kind::Folder => Tile::Tint(FOLDER, 0xe0a63a),
        Kind::Drive => Tile::Tint(DISK, 0x3b82f6),
        Kind::Name => Tile::Tint(NAME, 0x8b5cf6),
    }
}

/// The Search page: a warning when the service is an old one, the three ways to add a rule, then the rules.
pub(crate) fn search_rows() -> Vec<Group> {
    let o = os();
    let list = rules(&o.excl_text());
    let mut gs = Vec::new();
    if o.search_old() {
        gs.push(Group::new("").rows(vec![
            Line::new(Row::Info(t!("Служба поиска", "Search service", ja: "検索サービス", pt: "Serviço de pesquisa", zh: "搜索服务").into(), String::new()))
                .key("ex-old")
                .subtitle(t!(
                    "Старая служба Windows Search · исключения работают после выдачи, поэтому медленнее",
                    "Older Windows Search \u{b7} exclusions apply after the results, so it is slower",
                    ja: "古い Windows Search · 除外は結果の取得後に適用されるため、検索が遅くなります",
                    pt: "Windows Search antigo \u{b7} exclusões aplicadas após os resultados, mais lento",
                    zh: "旧版 Windows Search · 排除在结果出来之后才生效，因此搜索较慢"
                ))
                .tone(Tone::Warn)
                .tile(Tile::Soft(WARN, Tone::Warn)),
        ]));
    }
    let note = if list.is_empty() {
        t!("Пока ничего не исключено · поиск смотрит везде", "Nothing is left out yet \u{b7} search looks everywhere", ja: "まだ何も除外していません · 検索はすべての場所を対象にします", pt: "Nada foi excluído ainda \u{b7} a pesquisa olha em todo lugar", zh: "尚未排除任何内容 · 搜索会查找所有位置").to_string()
    } else {
        format!("{} \u{b7} search-exclude.txt", count_text(list.len()))
    };
    gs.push(Group::new(t!("Исключено из поиска", "Left out of search", ja: "検索から除外", pt: "Fora da pesquisa", zh: "从搜索中排除")).note(note).rows(vec![
        Line::new(Row::Item(t!("Добавить папку…", "Add a folder\u{2026}", ja: "フォルダーを追加…", pt: "Adicionar uma pasta…", zh: "添加文件夹…").into(), String::new(), Cmd::ExFolder)).key("ex-add-dir").tile(Tile::Lit(ADD_FOLDER)),
        Line::new(Row::Cycle(t!("Добавить диск целиком", "Add a whole drive", ja: "ドライブ全体を追加", pt: "Adicionar uma unidade inteira", zh: "添加整个驱动器").into(), drive_value, Op::ExDrive)).key("ex-add-drive").tile(Tile::Lit(DISK)),
        Line::new(Row::Cycle(t!("Добавить имя, где бы оно ни встретилось", "Add a name anywhere", ja: "どこにあっても除外する名前を追加", pt: "Adicionar um nome em qualquer lugar", zh: "添加任意位置的名称").into(), String::new, Op::ExName))
            .key("ex-add-name")
            .subtitle(t!(
                "Пропускает все папки и файлы с таким именем, например node_modules",
                "Skips every folder or file with this name, like node_modules",
                ja: "この名前のフォルダーとファイルをすべてスキップします (例: node_modules)",
                pt: "Ignora toda pasta ou arquivo com esse nome, como node_modules",
                zh: "跳过所有同名的文件夹和文件，例如 node_modules"
            ))
            .tile(Tile::Lit(NAME)),
    ]));
    if !list.is_empty() {
        gs.push(Group::new("").rows(list.iter().map(|r| Line::new(Row::Item(short(&r.text), String::new(), Cmd::ExRemove(r.text.clone()))).key(format!("ex:{}", r.text)).subtitle(kind_name(r.kind)).tile(tile(r.kind))).collect()));
    }
    gs
}

// ---------------------------------------------------------------------------------------------------------------------
// the search service of an older version

/// A search service that does not know exclusions runs (found by `probe`, shown by the page).
static OLD_SERVICE: AtomicBool = AtomicBool::new(false);

#[must_use]
pub fn service_is_old() -> bool {
    OLD_SERVICE.load(Ordering::Relaxed)
}

/// Asks the services whether they know exclusions: one that does not finds nothing for a query that carries a rule (the rule is
/// a path, which matches no file name), while the plain query finds something. Off the window's thread; `done` says it is known.
pub fn probe(done: Ping) {
    std::thread::spawn(move || {
        use winrust_common::search::{ask, drive_letters};
        for d in drive_letters() {
            if ask(d, "a").and_then(Result::ok).is_some_and(|s| !s.is_empty()) {
                let carrying = ask(d, "a\n\\winrust-probe-no-such-folder").and_then(Result::ok);
                OLD_SERVICE.store(carrying.is_some_and(|s| s.is_empty()), Ordering::Relaxed);
                break;
            }
        }
        done();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "# search-exclude\r\nD:\\Builds\r\n\r\nW:\r\nnode_modules\r\n  C:/Users/Alex/AppData/Local/Temp  \r\nAppData\\Local\\Cache\r\n#.git\r\n";

    fn kinds(text: &str) -> Vec<(Kind, String)> {
        rules(text).into_iter().map(|r| (r.kind, r.text)).collect()
    }

    #[test]
    fn lines_are_classified_as_the_search_reads_them() {
        assert_eq!(
            kinds(FILE),
            vec![
                (Kind::Folder, r"D:\Builds".into()),
                (Kind::Drive, "W:".into()),
                (Kind::Name, "node_modules".into()),
                (Kind::Folder, r"C:\Users\Alex\AppData\Local\Temp".into()),
                (Kind::Name, r"AppData\Local\Cache".into()),
            ]
        );
        // a byte-order mark, a lower-case drive, the same rule twice, in another case
        assert_eq!(kinds("\u{feff}w:\nW:\n.GIT\n.git\n\\\n"), vec![(Kind::Drive, "W:".into()), (Kind::Name, ".GIT".into())]);
        assert!(rules("").is_empty() && rules("# only a comment\n\n").is_empty());
    }

    #[test]
    fn adding_keeps_the_file_and_refuses_what_is_there_or_nothing() {
        let (t, shown) = add(FILE, r"E:\Games\").expect("a new folder");
        assert_eq!(shown, r"E:\Games");
        assert_eq!(t, format!("{FILE}E:\\Games\r\n"));
        // the other line end, and a file without a last line end
        assert_eq!(add("a\nb", "c").unwrap().0, "a\nb\nc\n");
        assert_eq!(add("", "d:").unwrap(), ("D:\r\n".to_string(), "D:".to_string()));
        // the same rule in another case or spelling is a duplicate; so is a drive the file has
        assert_eq!(add(FILE, "NODE_MODULES"), Err(AddErr::Dup("NODE_MODULES".into())));
        assert_eq!(add(FILE, "d:/builds/"), Err(AddErr::Dup(r"d:\builds".into())));
        assert_eq!(add(FILE, "w:"), Err(AddErr::Dup("W:".into())));
        assert_eq!(add(FILE, "  "), Err(AddErr::Empty));
        assert_eq!(add(FILE, "\\"), Err(AddErr::Empty));
        assert_eq!(add(FILE, "# a comment"), Err(AddErr::Empty));
        // what is added reads back as one rule of the kind it was typed as
        assert_eq!(rules(&add("", "node_modules").unwrap().0)[0].kind, Kind::Name);
    }

    #[test]
    fn removing_drops_only_the_rule_and_keeps_comments_and_blank_lines() {
        let t = remove(FILE, "node_modules");
        assert_eq!(t, FILE.replace("node_modules\r\n", ""));
        assert!(t.contains("# search-exclude\r\n") && t.contains("\r\n\r\n") && t.contains("#.git"));
        // every spelling of the rule goes, and a drive goes by its letter
        assert_eq!(remove("W:\nw:\r\nx\n", "W:"), "x\n");
        assert_eq!(remove(FILE, "nothing-like-it"), FILE);
    }

    #[test]
    fn drives_that_are_left_out_are_not_offered_again() {
        assert_eq!(free_drives(FILE, &['C', 'D', 'W']), vec!['C', 'D']); // D:\Builds is a folder, W: a drive
        assert_eq!(free_drives("", &['C']), vec!['C']);
        assert!(free_drives("c:\n", &['C']).is_empty());
    }

    #[test]
    fn a_long_path_keeps_its_start_and_its_end() {
        assert_eq!(short(r"D:\Builds"), r"D:\Builds");
        let p = r"C:\Users\Alex\AppData\Local\Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState";
        let s = short(p);
        assert_eq!(s, "C:\\Users\\Alex\\AppData\\Local\\Pa\u{2026}\\LocalState");
        assert!(s.chars().count() < 58);
    }

    #[test]
    fn the_page_lists_the_rules_of_the_demo_file() {
        let gs = search_rows();
        let rows: Vec<&Line> = gs.iter().flat_map(|g| &g.rows).collect();
        assert!(rows.iter().any(|l| l.key == "ex:D:\\Builds") && rows.iter().any(|l| l.key == "ex:W:"));
        assert!(rows.iter().any(|l| matches!(l.row, Row::Cycle(_, _, Op::ExName))));
    }
}
