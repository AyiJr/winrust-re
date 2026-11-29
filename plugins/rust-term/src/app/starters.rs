//! The starter chips of a pane with no blocks yet (the design's welcome): what is worth trying in the folder the shell is in. As in the
//! design, `help` and the listing come first, then `git status` in a work tree (or the last jump to a folder from the history), then
//! what builds the folder: `cargo build` only where there is a Cargo.toml, else the log of a work tree, else what the project files
//! name (`npm run`, `dotnet build`, `go build`).
use super::backend::{Entry, Kind};

/// The chips for a folder that holds `entries`, in a work tree or not (`git`), for a shell of `kind`; `history` is what was run, the
/// newest first.
#[must_use]
pub fn starters(kind: Kind, entries: &[Entry], git: bool, history: &[String]) -> Vec<String> {
    let has = |name: &str| entries.iter().any(|e| !e.dir && e.name.eq_ignore_ascii_case(name));
    let ends = |ext: &str| entries.iter().any(|e| !e.dir && e.name.to_ascii_lowercase().ends_with(ext));
    let mut out = vec!["help".to_owned(), if kind == Kind::Cmd { "dir" } else { "ls" }.to_owned()];
    if git {
        out.push("git status".to_owned());
    } else if let Some(jump) = history.iter().find(|h| is_jump(h)) {
        out.push(jump.clone());
    }
    let build = if has("Cargo.toml") {
        Some("cargo build")
    } else if git {
        Some("git log --oneline")
    } else if has("package.json") {
        Some("npm run")
    } else if ends(".sln") || ends(".csproj") {
        Some("dotnet build")
    } else if has("go.mod") {
        Some("go build ./...")
    } else {
        None
    };
    out.extend(build.map(str::to_owned));
    out
}

/// A command that goes to a folder from anywhere, worth offering again: a jump by name (`z atlas`) or a `cd` to a whole path
/// (`cd C:\src`, `cd ~/notes`). A `cd` to a relative path led somewhere only from where it was typed.
fn is_jump(cmd: &str) -> bool {
    let mut words = cmd.split_whitespace();
    let (Some(verb), Some(arg), None) = (words.next(), words.next(), words.next()) else { return false };
    let whole = arg.len() > 1 && (arg.starts_with(['/', '\\', '~']) || arg.as_bytes().get(1) == Some(&b':'));
    match verb.to_ascii_lowercase().as_str() {
        "z" => true,
        "cd" | "sl" | "set-location" | "pushd" => whole,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(names: &[&str]) -> Vec<Entry> {
        names.iter().map(|n| Entry { name: (*n).to_owned(), dir: !n.contains('.') }).collect()
    }

    fn hist(cmds: &[&str]) -> Vec<String> {
        cmds.iter().map(|c| (*c).to_owned()).collect()
    }

    #[test]
    fn a_cargo_work_tree_has_the_designs_four() {
        let s = starters(Kind::Pwsh, &files(&["src", "Cargo.toml", "Cargo.lock"]), true, &[]);
        assert_eq!(s, ["help", "ls", "git status", "cargo build"]);
    }

    #[test]
    fn cargo_only_where_there_is_a_cargo_toml() {
        assert_eq!(starters(Kind::Wsl, &files(&["src", "package.json"]), true, &[]), ["help", "ls", "git status", "git log --oneline"], "the design's atlas");
        assert_eq!(starters(Kind::Pwsh, &files(&["src", "package.json"]), false, &[])[2..], ["npm run"]);
        assert_eq!(starters(Kind::Pwsh, &files(&["App.sln"]), false, &[])[2..], ["dotnet build"]);
        assert_eq!(starters(Kind::Pwsh, &files(&["Desktop", "notes.txt"]), false, &[]), ["help", "ls"]);
    }

    #[test]
    fn outside_a_work_tree_the_last_jump_to_a_folder_is_offered() {
        let h = hist(&["git status", "cd ..", "cd plugins/topbar", "z atlas", r"cd C:\src"]);
        assert_eq!(starters(Kind::Pwsh, &files(&["Desktop"]), false, &h), ["help", "ls", "z atlas"], "the design's home folder");
        assert_eq!(starters(Kind::Pwsh, &[], false, &hist(&["cd", "cd ..", "z", "cd src", r"cd D:\work"]))[2], r"cd D:\work");
        assert_eq!(starters(Kind::Pwsh, &[], false, &hist(&["cd", "cd ..", "cd -", r"cd \", "cd ~"])), ["help", "ls"]);
    }

    #[test]
    fn command_prompt_lists_with_dir() {
        assert_eq!(starters(Kind::Cmd, &[], false, &[])[1], "dir");
    }
}
