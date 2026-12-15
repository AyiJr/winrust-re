//! Command line: list / install / update / uninstall / rollback (see README).
use crate::*;

mod preview;

const PREVIEW_USAGE: &str = "usage: plugin-launcher install <plugin>...|all --dry-run --json";

/// The table index of a plugin by its name or an old alias of it (`canonical_name`).
fn plugin_index(name: &str) -> Option<usize> {
    let name = canonical_name(name);
    PLUGINS.iter().position(|p| p.name == name)
}

/// What `install` does with its names: table order, `all` = the defaults. `Err` is the first unknown name.
fn install_indices<'a>(names: &[&'a str]) -> Result<Vec<usize>, &'a str> {
    install_order(names, || ready().filter(|&i| selected_by_default(PLUGINS[i].name, false)), plugin_index)
}

fn unknown_plugin(n: &str) -> String {
    tf!("неизвестный плагин: {n}", "unknown plugin: {n}", ja: "不明なプラグイン: {n}", pt: "plugin desconhecido: {n}", zh: "未知插件：{n}")
}

/// The JSON of what `install` would do, in install order. Reads the table only: nothing is installed, written or started.
fn install_preview(args: Result<Vec<&str>, ()>, say: &mut dyn FnMut(&str)) -> i32 {
    let Ok(names) = args else {
        say(PREVIEW_USAGE);
        return 2;
    };
    match install_indices(&names) {
        Ok(indices) => {
            say(&preview::json(indices.into_iter().map(|i| (PLUGINS[i].name, PLUGINS[i].warn.get()))));
            0
        }
        Err(name) => {
            say(&unknown_plugin(name));
            2
        }
    }
}

//   plugin-launcher list
//   plugin-launcher install <plugin>... --yes   (several names, or `all` for the defaults; without --yes it only prints warnings)
//   plugin-launcher install <plugin>...|all --dry-run --json   (the JSON of what install would do, in order; both flags, nothing else; changes nothing)
//   plugin-launcher update <plugin>|all         (from payload\ next to this exe, else the embedded copies)
//   plugin-launcher uninstall <plugin>
//   plugin-launcher rollback --yes
//   plugin-launcher autoupdate               (what the WinRust-update task runs as SYSTEM: src/update; does nothing while switched off)
//   plugin-launcher autoupdate on|off        (the switch: HKLM\...\Uninstall\WinRust\AutoUpdate, and the task enabled or disabled to match)
// Exit code 0 = done, 1 = failed, 2 = bad arguments or --yes missing. Run it from an elevated terminal: the manifest
// demands admin, and from a normal one Windows opens a separate elevated console whose output is lost.

pub(crate) fn cli(args: &[String]) -> i32 {
    // A windows-subsystem exe has no console of its own: use stdout if the caller redirected it (pipe, file),
    // else attach to the parent's console and write to it directly.
    let redirected = unsafe { !GetStdHandle(STD_OUTPUT_HANDLE).is_null() && GetStdHandle(STD_OUTPUT_HANDLE) != INVALID_HANDLE_VALUE };
    let mut out: Box<dyn Write> = if redirected {
        Box::new(std::io::stdout())
    } else {
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
        winrust_common::utf8_console();
        fs::OpenOptions::new().write(true).open("CONOUT$").map_or_else(|_| Box::new(std::io::sink()) as Box<dyn Write>, |f| Box::new(f))
    };
    let mut say = |s: &str| {
        let _ = writeln!(out, "{s}");
    };
    if let Some(preview_args) = preview::install_args(args) {
        return install_preview(preview_args, &mut say);
    }
    let yes = args.iter().any(|a| a == "--yes");
    // `--lang zh` (or `--lang=zh`) also switches the interface language, so one elevated command installs and enables
    // it: the components restarted below read lang.txt and start in it.
    let lang_arg = args.iter().enumerate().find_map(|(i, a)| match a.strip_prefix("--lang=") {
        Some(v) => Some(v.to_string()),
        None if a == "--lang" => args.get(i + 1).cloned(),
        None => None,
    });
    let mut words: Vec<&str> = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
        } else if a == "--yes" || a.starts_with("--lang=") {
            continue;
        } else if a == "--lang" {
            skip = true;
        } else {
            words.push(a);
        }
    }
    if let Some(code) = &lang_arg {
        let l = i18n::Lang::parse(code);
        i18n::set_lang(l);
        say(&tf!("Язык: {}", "Language: {}", ja: "言語: {}", pt: "Idioma: {}", zh: "语言：{}", l.name()));
    }
    let usage = t!("использование: plugin-launcher list | install <плагин>...|all --yes | update <плагин>|all | uninstall <плагин> | rollback --yes [--lang en|ru|ja|pt|zh]", "usage: plugin-launcher list | install <plugin>...|all --yes | update <plugin>|all | uninstall <plugin> | rollback --yes [--lang en|ru|ja|pt|zh]", ja: "使い方: plugin-launcher list | install <プラグイン>...|all --yes | update <プラグイン>|all | uninstall <プラグイン> | rollback --yes [--lang en|ru|ja|pt|zh]", pt: "uso: plugin-launcher list | install <plugin>...|all --yes | update <plugin>|all | uninstall <plugin> | rollback --yes [--lang en|ru|ja|pt|zh]", zh: "用法：plugin-launcher list | install <插件>...|all --yes | update <插件>|all | uninstall <插件> | rollback --yes [--lang en|ru|ja|pt|zh]");
    let result = match words.as_slice() {
        ["list"] => {
            for p in PLUGINS {
                say(&format!("{:<16}{}", p.name, if (p.installed)() { t!("установлен", "installed", ja: "インストール済み", pt: "instalado", zh: "已安装") } else { t!("не установлен", "not installed", ja: "未インストール", pt: "não instalado", zh: "未安装") }));
            }
            return 0;
        }
        ["install", names @ ..] if !names.is_empty() => {
            // Order of the table, so topbar comes before rust-explorer if both are requested.
            let idx = match install_indices(names) {
                Ok(indices) => indices,
                Err(name) => return { say(&unknown_plugin(name)); 2 },
            };
            if !yes {
                for &i in &idx {
                    say(&format!("{}: {}", PLUGINS[i].name, PLUGINS[i].warn.get()));
                }
                return { say(t!("Ничего не изменено. Повторите с --yes, чтобы установить.", "Nothing changed. Repeat with --yes to install.", ja: "何も変更していません。--yes を付けてやり直してください。", pt: "Nada foi alterado. Repita com --yes para instalar.", zh: "没有任何更改。请加上 --yes 重新执行以安装。")); 2 };
            }
            // one that fails or is already there does not stop the rest
            let mut failed = false;
            for i in idx {
                if (PLUGINS[i].installed)() {
                    say(&tf!("{} уже установлен", "{} is already installed", ja: "{} はインストール済みです", pt: "{} já está instalado", zh: "{} 已经安装", PLUGINS[i].name));
                    continue;
                }
                match install_plugin(i) {
                    Ok(m) => say(&m),
                    Err(e) => {
                        failed = true;
                        say(&tf!("ошибка: {0}: {1}", "error: {0}: {1}", ja: "エラー: {0}: {1}", pt: "erro: {0}: {1}", zh: "错误：{0}：{1}", PLUGINS[i].name, e));
                    }
                }
            }
            return if failed { 1 } else { 0 };
        }
        // every installed plugin in table order (one UAC prompt for all); one that fails does not stop the rest
        ["update", "all"] => {
            USE_DISK_PAYLOAD.store(true, std::sync::atomic::Ordering::Relaxed);
            let mut failed = false;
            for i in (0..PLUGINS.len()).filter(|&i| (PLUGINS[i].installed)()) {
                match install_plugin(i) {
                    Ok(m) => say(&m),
                    Err(e) => {
                        failed = true;
                        say(&tf!("ошибка: {0}: {1}", "error: {0}: {1}", ja: "エラー: {0}: {1}", pt: "erro: {0}: {1}", zh: "错误：{0}：{1}", PLUGINS[i].name, e));
                    }
                }
            }
            return if failed { 1 } else { 0 };
        }
        ["update", n] => match plugin_index(n) {
            None => return { say(&unknown_plugin(n)); 2 },
            Some(i) if !(PLUGINS[i].installed)() => return { say(&tf!("{n} не установлен (используйте install)", "{n} is not installed (use install)", ja: "{n} はインストールされていません (install を使用してください)", pt: "{n} não está instalado (use install)", zh: "{n} 未安装（请使用 install）")); 2 },
            Some(i) => {
                USE_DISK_PAYLOAD.store(true, std::sync::atomic::Ordering::Relaxed);
                install_plugin(i)
            }
        },
        ["uninstall", n] => match plugin_index(n) {
            None => return { say(&unknown_plugin(n)); 2 },
            Some(i) if !(PLUGINS[i].installed)() => return { say(&tf!("{n} не установлен", "{n} is not installed", ja: "{n} はインストールされていません", pt: "{n} não está instalado", zh: "{n} 未安装")); 0 },
            Some(i) => uninstall_plugin(i),
        },
        ["autoupdate"] => autoupdate(),
        ["autoupdate", "on"] => set_autoupdate(true),
        ["autoupdate", "off"] => set_autoupdate(false),
        ["rollback"] if yes => rollback(),
        ["rollback"] => return { say(t!("Удаляет все установленные плагины. Повторите с --yes.", "Removes every installed plugin. Repeat with --yes.", ja: "インストール済みのプラグインをすべて削除します。--yes を付けてやり直してください。", pt: "Remove todos os plugins instalados. Repita com --yes.", zh: "会移除所有已安装的插件。请加上 --yes 重新执行。")); 2 },
        _ => return { say(usage); say(PREVIEW_USAGE); 2 },
    };
    match result {
        Ok(m) => { say(&m); 0 }
        Err(e) => { say(&tf!("ошибка: {e}", "error: {e}", ja: "エラー: {e}", pt: "erro: {e}", zh: "错误：{e}")); 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_names_resolve_in_table_order_through_aliases() {
        let at = |n: &str| PLUGINS.iter().position(|p| p.name == n).unwrap();
        assert_eq!(install_indices(&["rust-explorer", "topbar"]), Ok(vec![at("topbar"), at("rust-explorer")]));
        assert_eq!(install_indices(&["wiztree", "topbar", "topbar"]), Ok(vec![at("topbar"), at("winrust-disk")]));
        let all = install_indices(&["all"]).unwrap();
        assert!(all.contains(&at("topbar")) && !all.contains(&at("rust-explorer")) && !all.contains(&at("purge")));
        assert_eq!(install_indices(&["topbar", "nope"]), Err("nope"));
    }

    #[test]
    fn the_preview_prints_the_install_json_and_rejects_bad_commands() {
        let mut lines = Vec::new();
        let mut say = |s: &str| lines.push(s.to_string());
        assert_eq!(install_preview(Ok(vec!["rust-explorer", "topbar"]), &mut say), 0);
        assert_eq!(install_preview(Ok(vec!["nope"]), &mut say), 2);
        assert_eq!(install_preview(Err(()), &mut say), 2);
        assert!(lines[0].starts_with(r#"{"components":[{"order":1,"name":"topbar","warning":""#), "{}", lines[0]);
        assert!(lines[0].contains(r#"{"order":2,"name":"rust-explorer","warning":""#) && lines[0].ends_with("}]}"));
        assert!(lines[1].contains("nope"));
        assert_eq!(lines[2], PREVIEW_USAGE);
    }
}