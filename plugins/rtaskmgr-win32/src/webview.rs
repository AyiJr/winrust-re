//! WebView2 processes (`msedgewebview2.exe`) told by the app that hosts them, as Windows' Task Manager does: an app that shows web
//! pages in WebView2 starts a browser process (`--type=browser`, its parent is the app) and that starts the GPU, renderer and utility
//! processes. Each of them carries `--webview-exe-name=<host>.exe`; the crash reporter (`--type=crashpad-handler`) does not, but its
//! parents lead to the browser process. Nothing here reads the machine: `Data` hands in the processes and their command lines.
use std::collections::HashMap;

pub const EXE: &str = "msedgewebview2.exe";

/// What a WebView2 process does, by its `--type`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Manager,
    Renderer,
    Gpu,
    Utility,
    Crashpad,
    Other,
}

/// Whose a WebView2 process is: `host` is the exe name of the app in lower case (the key of its group on the Processes page), `None`
/// when neither the command line nor the parents tell it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Info {
    pub host: Option<String>,
    pub kind: Kind,
}

/// A process as the attribution needs it: `started` is its creation time (any unit, the same for all), which tells a parent from a
/// process that took a dead parent's pid later.
pub struct Node<'a> {
    pub pid: u32,
    pub ppid: u32,
    pub started: u64,
    pub name: &'a str,
}

pub fn is_webview(name: &str) -> bool {
    name.eq_ignore_ascii_case(EXE)
}

/// The value of `--<name>=<value>` on a command line: bare, in quotes (`--name="a b"`) or quoted as a whole (`"--name=a b"`).
pub fn switch<'a>(cmd: &'a str, name: &str) -> Option<&'a str> {
    let pat = format!("--{name}=");
    let mut from = 0;
    while let Some(i) = cmd[from..].find(&pat).map(|i| i + from) {
        from = i + pat.len();
        // a whole switch, not the tail of a longer one (`--x-type=`)
        if i > 0 && !matches!(cmd.as_bytes()[i - 1], b' ' | b'\t' | b'"') {
            continue;
        }
        let rest = &cmd[from..];
        let quoted_whole = i > 0 && cmd.as_bytes()[i - 1] == b'"';
        let v = if let Some(r) = rest.strip_prefix('"') {
            r.split('"').next().unwrap_or("")
        } else if quoted_whole {
            rest.split('"').next().unwrap_or("")
        } else {
            rest.split([' ', '\t', '"']).next().unwrap_or("")
        };
        return Some(v);
    }
    None
}

pub fn kind(cmd: &str) -> Kind {
    match switch(cmd, "type") {
        None | Some("browser") => Kind::Manager,
        Some("renderer") => Kind::Renderer,
        Some("gpu-process") => Kind::Gpu,
        Some("utility") => Kind::Utility,
        Some("crashpad-handler") => Kind::Crashpad,
        Some(_) => Kind::Other,
    }
}

/// The name of a WebView2 process inside its app's group.
pub fn label(k: Kind) -> &'static str {
    match k {
        Kind::Manager => t!("WebView2: главный", "WebView2: manager", ja: "WebView2: マネージャー", pt: "WebView2: gerenciador", zh: "WebView2：管理器"),
        Kind::Renderer => t!("WebView2: отрисовка", "WebView2: renderer", ja: "WebView2: レンダラー", pt: "WebView2: renderizador", zh: "WebView2：渲染器"),
        Kind::Gpu => t!("WebView2: GPU", "WebView2: GPU", ja: "WebView2: GPU", pt: "WebView2: GPU", zh: "WebView2：GPU"),
        Kind::Utility => t!("WebView2: служебный", "WebView2: utility", ja: "WebView2: ユーティリティ", pt: "WebView2: utilitário", zh: "WebView2：实用工具"),
        Kind::Crashpad => t!("WebView2: отчёты о сбоях", "WebView2: crash reporter", ja: "WebView2: クラッシュ レポーター", pt: "WebView2: relatório de falhas", zh: "WebView2：崩溃报告"),
        Kind::Other => "WebView2",
    }
}

/// The exe name a host flag names, in lower case; a flag that names WebView2 itself names no host.
fn host_flag(cmd: &str) -> Option<String> {
    switch(cmd, "webview-exe-name").map(|h| h.trim().to_lowercase()).filter(|h| !h.is_empty() && !is_webview(h))
}

/// Whose `n` is: its own host flag, else the first WebView2 parent with one, else the first parent that is not WebView2. A parent
/// younger than its child holds a reused pid (the real parent is gone): the walk stops there, as it does on a loop.
fn host_of(n: &Node, by_pid: &HashMap<u32, &Node>, cmd_of: &impl Fn(u32) -> String) -> Option<String> {
    let mut cur = n;
    for _ in 0..16 {
        if let Some(h) = host_flag(&cmd_of(cur.pid)) {
            return Some(h);
        }
        let p = by_pid.get(&cur.ppid)?;
        if p.pid == cur.pid || p.started > cur.started {
            return None;
        }
        if !is_webview(p.name) {
            return Some(p.name.to_lowercase());
        }
        cur = p;
    }
    None
}

/// Tells every WebView2 process of `nodes` its host. `cache` holds what was told, by pid with the creation time: a process keeps its
/// answer while it lives (the 1 s refresh reads no command line twice), a pid taken by a new process is told again, and the dead go.
/// A process whose command line could not be read yet is left untold (its app unknown) and tried again on the next refresh.
pub fn attribute(nodes: &[Node], cmd_of: impl Fn(u32) -> String, cache: &mut HashMap<u32, (u64, Info)>) {
    let by_pid: HashMap<u32, &Node> = nodes.iter().map(|n| (n.pid, n)).collect();
    cache.retain(|pid, (started, _)| by_pid.get(pid).is_some_and(|n| n.started == *started && is_webview(n.name)));
    let new: Vec<&Node> = nodes.iter().filter(|n| is_webview(n.name) && !cache.contains_key(&n.pid)).collect();
    for n in new {
        let cmd = cmd_of(n.pid);
        let info = Info { host: host_of(n, &by_pid, &cmd_of), kind: kind(&cmd) };
        if !cmd.is_empty() {
            cache.insert(n.pid, (n.started, info));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WV: &str = r#""C:\Program Files (x86)\Microsoft\EdgeWebView\Application\131.0.2903.70\msedgewebview2.exe""#;

    fn node(pid: u32, ppid: u32, started: u64, name: &'static str) -> Node<'static> {
        Node { pid, ppid, started, name }
    }

    fn run(nodes: &[Node], cmds: &[(u32, String)]) -> HashMap<u32, (u64, Info)> {
        let cmds: HashMap<u32, String> = cmds.iter().cloned().collect();
        let mut cache = HashMap::new();
        attribute(nodes, |pid| cmds.get(&pid).cloned().unwrap_or_default(), &mut cache);
        cache
    }

    fn host(c: &HashMap<u32, (u64, Info)>, pid: u32) -> Option<&str> {
        c.get(&pid).and_then(|e| e.1.host.as_deref())
    }

    #[test]
    fn switches_bare_quoted_and_not_a_tail() {
        assert_eq!(switch(&format!("{WV} --type=renderer --webview-exe-name=Notes.exe --x=1"), "webview-exe-name"), Some("Notes.exe"));
        assert_eq!(switch(r#"a.exe "--webview-exe-name=My Notes.exe" --type=gpu-process"#, "webview-exe-name"), Some("My Notes.exe"));
        assert_eq!(switch(r#"a.exe --webview-exe-name="My Notes.exe" --type=gpu-process"#, "webview-exe-name"), Some("My Notes.exe"));
        assert_eq!(switch("a.exe --utility-type=x --type=utility", "type"), Some("utility"), "the tail of a longer switch is not it");
        assert_eq!(switch("a.exe --embedded-browser-webview=1", "type"), None);
        assert_eq!(kind(&format!("{WV} --type=gpu-process")), Kind::Gpu);
        assert_eq!(kind(&format!("{WV} --type=crashpad-handler --database=x")), Kind::Crashpad);
        assert_eq!(kind(&format!("{WV} --embedded-browser-webview=1 --webview-exe-name=chat.exe")), Kind::Manager);
        assert_eq!(kind(&format!("{WV} --type=ppapi")), Kind::Other);
    }

    #[test]
    fn the_exe_name_flag_tells_the_host_even_with_no_parent() {
        let nodes = [node(10, 999, 5, EXE)];
        let c = run(&nodes, &[(10, format!("{WV} --type=renderer --webview-exe-name=Notes.exe"))]);
        assert_eq!(host(&c, 10), Some("notes.exe"));
        assert_eq!(c[&10].1.kind, Kind::Renderer);
    }

    #[test]
    fn with_no_flag_the_parents_lead_to_the_app() {
        // notes.exe -> browser (no flag) -> renderer (no flag)
        let nodes = [node(1, 0, 1, "Notes.exe"), node(2, 1, 2, EXE), node(3, 2, 3, EXE)];
        let c = run(&nodes, &[(2, format!("{WV} --type=browser")), (3, format!("{WV} --type=renderer"))]);
        assert_eq!(host(&c, 2), Some("notes.exe"));
        assert_eq!(host(&c, 3), Some("notes.exe"));
        assert!(!c.contains_key(&1), "only WebView2 processes are told");
    }

    #[test]
    fn the_crash_reporter_takes_its_browsers_flag() {
        // the browser's parent is some launcher, but its flag names the app
        let nodes = [node(1, 0, 1, "launcher.exe"), node(2, 1, 2, EXE), node(3, 2, 3, EXE)];
        let c = run(&nodes, &[(2, format!("{WV} --type=browser --webview-exe-name=chat.exe")), (3, format!("{WV} --type=crashpad-handler --database=x"))]);
        assert_eq!(host(&c, 3), Some("chat.exe"));
        assert_eq!(c[&3].1.kind, Kind::Crashpad);
    }

    #[test]
    fn a_missing_parent_leaves_the_host_unknown() {
        let nodes = [node(3, 2, 3, EXE)];
        let c = run(&nodes, &[(3, format!("{WV} --type=crashpad-handler"))]);
        assert_eq!(c[&3].1, Info { host: None, kind: Kind::Crashpad });
    }

    #[test]
    fn a_reused_parent_pid_is_not_the_parent() {
        // the browser (pid 2) is gone and a newer chat.exe took its pid: the crash reporter is not chat's
        let nodes = [node(2, 0, 50, "chat.exe"), node(3, 2, 10, EXE)];
        let c = run(&nodes, &[(3, format!("{WV} --type=crashpad-handler"))]);
        assert_eq!(host(&c, 3), None);
    }

    #[test]
    fn a_loop_of_parents_ends() {
        let nodes = [node(2, 3, 5, EXE), node(3, 2, 5, EXE)];
        let c = run(&nodes, &[(2, format!("{WV} --type=utility")), (3, format!("{WV} --type=utility"))]);
        assert_eq!(host(&c, 2), None);
        assert_eq!(host(&c, 3), None);
    }

    #[test]
    fn the_cache_keeps_the_living_tells_a_reused_pid_again_and_retries_the_unread() {
        let mut cache = HashMap::new();
        let reads = std::cell::Cell::new(0);
        let nodes = [node(1, 0, 1, "notes.exe"), node(2, 1, 2, EXE), node(4, 1, 2, EXE)];
        let cmd = |pid: u32| {
            reads.set(reads.get() + 1);
            if pid == 2 { format!("{WV} --type=browser --webview-exe-name=notes.exe") } else { String::new() }
        };
        attribute(&nodes, cmd, &mut cache);
        assert!(cache.contains_key(&2) && !cache.contains_key(&4), "an unread command line is not kept");
        let before = reads.get();
        attribute(&nodes, cmd, &mut cache);
        assert_eq!(host(&cache, 2), Some("notes.exe"));
        assert!(reads.get() - before <= 2, "the kept process reads nothing again");
        // pid 2 now belongs to a new WebView2 process of another app
        let nodes = [node(5, 0, 9, "chat.exe"), node(2, 5, 10, EXE)];
        attribute(&nodes, |_| format!("{WV} --type=renderer --webview-exe-name=chat.exe"), &mut cache);
        assert_eq!(host(&cache, 2), Some("chat.exe"));
        assert!(!cache.contains_key(&4), "the dead go");
    }
}
