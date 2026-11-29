//! The real machine: shells found on the PATH, in the registry and in the system folder, sessions on a pseudo console, the system
//! clipboard, links opened by the shell.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};

use super::backend::{BUILTINS, Backend, Entry, Kind, Profile, Shell, Spawn, Wake, git_branch};
use super::model::MSG_PROFILES;
use super::shells::{self, Probe};
use crate::pty::{self, Session};
use crate::vt::term::Term;

/// The probe of this machine.
pub struct Machine;

impl Machine {
    fn dirs() -> Vec<PathBuf> {
        std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default()
    }
}

impl Probe for Machine {
    fn on_path(&self, exe: &str) -> Option<PathBuf> {
        Self::dirs().into_iter().map(|d| d.join(exe)).find(|p| p.is_file())
    }

    fn app_path(&self, exe: &str) -> Option<PathBuf> {
        let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
        for hive in ["HKLM", "HKCU"] {
            if let Some(p) = winrust_common::reg::get_text(&format!(r"{hive}\{key}"), "") {
                let p = PathBuf::from(p.trim_matches('"'));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        // the installer's own place, for a PowerShell 7 that registered nothing
        let pf = std::env::var_os("ProgramFiles")?;
        Some(Path::new(&pf).join("PowerShell").join("7").join(exe)).filter(|p| p.is_file())
    }

    fn system_dir(&self) -> PathBuf {
        let root = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("windir")).unwrap_or_else(|| r"C:\Windows".into());
        Path::new(&root).join("System32")
    }

    fn exists(&self, p: &Path) -> bool {
        p.is_file()
    }
}

/// The command line and the environment a profile is started with. PowerShell takes the shell integration as a command, Command Prompt
/// as its prompt string (the marks and the folder travel in it); WSL starts the distribution's own shell.
#[must_use]
pub fn command_line(p: &Profile) -> (String, Vec<(String, String)>) {
    let exe = p.exe.to_string_lossy();
    match p.kind {
        Kind::Pwsh | Kind::WindowsPowerShell => (pty::pwsh_cmdline(&exe), Vec::new()),
        Kind::Cmd => (format!("\"{exe}\""), vec![("PROMPT".into(), cmd_prompt())]),
        Kind::Wsl => (format!("\"{exe}\" -d \"{}\"", p.distro.as_deref().unwrap_or("").replace('"', "")), Vec::new()),
    }
}

/// `pty::cmd_prompt_env`'s prompt with the folder mark (OSC 9;9) added, so the tab can be named after the folder.
fn cmd_prompt() -> String {
    let marks = pty::cmd_prompt_env().1;
    match marks.split_once("$e]133;A$e\\") {
        Some((d, rest)) => format!("{d}$e]9;9;$P$e\\$e]133;A$e\\{rest}"),
        None => marks,
    }
}

struct Live(Session);

impl Shell for Live {
    fn term(&self) -> Arc<Mutex<Term>> {
        self.0.term()
    }
    fn write(&self, bytes: &[u8]) {
        let _ = self.0.write(bytes);
    }
    fn resize(&self, cols: u16, rows: u16) {
        let _ = self.0.resize(cols, rows);
    }
    fn exited(&self) -> Option<u32> {
        self.0.exited()
    }
}

pub struct Real {
    hwnd: AtomicIsize,
    profiles: Arc<Mutex<Vec<Profile>>>,
    /// The WSL distributions have been asked for and the answer is in `profiles`.
    wsl_done: Arc<AtomicBool>,
    /// The programs of the PATH, collected by a thread that starts with the window.
    programs: Arc<Mutex<Vec<String>>>,
}

impl Real {
    /// The shells that need no asking are found now, the WSL distributions (`wsl.exe -l -q` may have to wake the WSL service up) on a
    /// thread of their own; the window is told when they are in.
    #[must_use]
    pub fn new() -> Arc<Self> {
        let me = Arc::new(Self { hwnd: AtomicIsize::new(0), profiles: Arc::new(Mutex::new(shells::detect(&Machine))), wsl_done: Arc::new(AtomicBool::new(false)), programs: Arc::new(Mutex::new(Vec::new())) });
        let programs = Arc::clone(&me.programs);
        std::thread::spawn(move || *programs.lock().unwrap_or_else(|e| e.into_inner()) = scan_path());
        let (profiles, done, me2) = (Arc::clone(&me.profiles), Arc::clone(&me.wsl_done), Arc::clone(&me));
        std::thread::spawn(move || {
            let wsl = Machine.system_dir().join("wsl.exe");
            if wsl.is_file()
                && let Some(out) = list_wsl(&wsl)
            {
                let found = shells::wsl_profiles(wsl, &shells::parse_wsl_list(&out));
                if !found.is_empty() {
                    profiles.lock().unwrap_or_else(|e| e.into_inner()).extend(found);
                }
            }
            done.store(true, Ordering::SeqCst);
            let h = me2.hwnd.load(Ordering::SeqCst);
            if h != 0 {
                winrust_ui::window::post(h, MSG_PROFILES, 0, 0);
            }
        });
        me
    }

    /// Waits (for at most `ms`) until the WSL distributions are listed: a name on the command line may be one of them.
    pub fn wait_for_wsl(&self, ms: u64) {
        let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        while !self.wsl_done.load(Ordering::SeqCst) && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

/// What `wsl.exe -l -q` printed, without a console window.
fn list_wsl(wsl: &Path) -> Option<Vec<u8>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new(wsl).args(["-l", "-q"]).creation_flags(CREATE_NO_WINDOW).stdin(std::process::Stdio::null()).output().ok()?;
    out.status.success().then_some(out.stdout)
}

impl Backend for Real {
    fn profiles(&self) -> Vec<Profile> {
        self.profiles.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn home(&self) -> PathBuf {
        std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default()
    }

    fn spawn(&self, s: &Spawn, wake: Wake) -> Result<Box<dyn Shell>, String> {
        let (line, env) = command_line(&s.profile);
        let cwd = s.cwd.as_deref().filter(|d| d.is_dir());
        Session::spawn(&line, cwd, s.cols, s.rows, &env, wake).map(|x| Box::new(Live(x)) as Box<dyn Shell>).map_err(|e| e.to_string())
    }

    fn clipboard(&self) -> Option<String> {
        winrust_ui::window::clipboard_text(self.hwnd.load(Ordering::SeqCst))
    }

    fn set_clipboard(&self, text: &str) {
        winrust_ui::window::set_clipboard_text(self.hwnd.load(Ordering::SeqCst), text);
    }

    fn branch(&self, dir: &Path) -> Option<String> {
        git_branch(dir)
    }

    fn open_link(&self, uri: &str) {
        // a program's link is opened only if it is a web page or a mail address: a `file:` or a `ms-settings:` link would start things
        let lower = uri.to_ascii_lowercase();
        if !(lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")) || uri.chars().any(char::is_control) {
            return;
        }
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide: Vec<u16> = uri.encode_utf16().chain(Some(0)).collect();
        let verb: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
        // SAFETY: both strings are NUL-terminated and outlive the call.
        unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), wide.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    }

    fn now_ms(&self) -> u64 {
        winrust_ui::anim::now_ms()
    }

    fn set_window(&self, hwnd: isize) {
        self.hwnd.store(hwnd, Ordering::SeqCst);
    }

    fn list_dir(&self, dir: &Path) -> Vec<Entry> {
        let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
        rd.filter_map(Result::ok).map(|e| Entry { name: e.file_name().to_string_lossy().into_owned(), dir: e.file_type().is_ok_and(|t| t.is_dir()) }).collect()
    }

    fn commands(&self) -> Vec<String> {
        let mut all: Vec<String> = BUILTINS.iter().map(|s| (*s).to_owned()).collect();
        all.extend(self.programs.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned());
        all
    }

    fn git_dirty(&self, dir: &Path, done: Box<dyn FnOnce(Option<u32>) + Send>) {
        let dir = dir.to_path_buf();
        std::thread::spawn(move || done(git_dirty(&dir)));
    }

    fn local_time(&self) -> String {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let mut t = SYSTEMTIME { wYear: 0, wMonth: 0, wDay: 0, wDayOfWeek: 0, wHour: 0, wMinute: 0, wSecond: 0, wMilliseconds: 0 };
        // SAFETY: fills the struct it is given.
        unsafe { GetLocalTime(&mut t) };
        format!("{:02}:{:02}", t.wHour, t.wMinute)
    }

    fn history(&self) -> Vec<String> {
        let Some(path) = history_path() else { return Vec::new() };
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let mut out: Vec<String> = Vec::new();
        for line in text.lines().rev() {
            if !line.is_empty() && !out.iter().any(|o| o == line) {
                out.push(line.to_owned());
            }
            if out.len() >= crate::app::composer::KEEP {
                break;
            }
        }
        out
    }

    fn remember(&self, cmd: &str) {
        use std::io::Write;
        let Some(path) = history_path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // one command to a line: a command that came from a paste with line breaks would split into several
        let line: String = cmd.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{line}");
        }
    }

    fn settings(&self) -> String {
        settings_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default()
    }

    fn save_settings(&self, text: &str) {
        let Some(path) = settings_path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, text);
    }
}

/// `%APPDATA%\WinRust\rs-term.txt`: the settings, a `key=value` to a line (they follow the user from machine to machine, as the other
/// apps' settings under %APPDATA% do; the history is the machine's own, under %LOCALAPPDATA%).
fn settings_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("WinRust").join("rs-term.txt"))
}

/// `%LOCALAPPDATA%\WinRust\rs-term-history.txt`: the commands, one to a line, the oldest first.
fn history_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("WinRust").join("rs-term-history.txt"))
}

/// The names of the programs of the PATH: the files that Windows runs by their name, without the extension.
fn scan_path() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for dir in Machine::dirs() {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.filter_map(Result::ok) {
            let p = e.path();
            let ext = p.extension().and_then(|x| x.to_str()).map(str::to_ascii_lowercase);
            if matches!(ext.as_deref(), Some("exe" | "cmd" | "bat" | "com" | "ps1"))
                && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
            {
                names.push(stem.to_owned());
            }
        }
    }
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

/// The number of lines `git status --porcelain` prints for the work tree of `dir`; `None` when it is not one (or git is not there).
fn git_dirty(dir: &Path) -> Option<u32> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["status", "--porcelain", "--no-optional-locks"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    out.status.success().then(|| out.stdout.split(|b| *b == b'\n').filter(|l| !l.is_empty()).count() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(kind: Kind, distro: Option<&str>) -> Profile {
        Profile { kind, name: "x".into(), short: "x".into(), exe: PathBuf::from(r"C:\Windows\System32\x.exe"), distro: distro.map(str::to_owned) }
    }

    #[test]
    fn powershell_takes_the_integration_as_a_command() {
        let (line, env) = command_line(&profile(Kind::Pwsh, None));
        assert!(line.starts_with("\"C:\\Windows\\System32\\x.exe\" -NoLogo -NoExit -EncodedCommand "));
        assert!(env.is_empty());
    }

    #[test]
    fn command_prompt_carries_its_marks_and_its_folder_in_the_prompt() {
        let (line, env) = command_line(&profile(Kind::Cmd, None));
        assert_eq!(line, "\"C:\\Windows\\System32\\x.exe\"");
        assert_eq!(env[0].0, "PROMPT");
        let p = &env[0].1;
        assert!(p.contains("$e]133;D$e\\") && p.contains("$e]9;9;$P$e\\") && p.contains("$e]133;A$e\\") && p.ends_with("$e]133;B$e\\"));
        assert!(p.find("133;D").unwrap() < p.find("9;9").unwrap() && p.find("9;9").unwrap() < p.find("133;A").unwrap());
    }

    #[test]
    fn wsl_starts_the_distribution_and_quotes_it() {
        let (line, _) = command_line(&profile(Kind::Wsl, Some("Ubuntu-22.04")));
        assert_eq!(line, "\"C:\\Windows\\System32\\x.exe\" -d \"Ubuntu-22.04\"");
        let (line, _) = command_line(&profile(Kind::Wsl, Some("a\" & calc & \"")));
        assert!(!line[line.find("-d").unwrap()..].contains("\" & calc"));
    }

    #[test]
    fn the_machine_has_cmd_and_powershell() {
        let p = shells::detect(&Machine);
        assert!(p.iter().any(|x| x.kind == Kind::Cmd && x.exe.is_file()));
        assert!(p.iter().any(|x| x.kind == Kind::WindowsPowerShell && x.exe.is_file()));
    }
}
