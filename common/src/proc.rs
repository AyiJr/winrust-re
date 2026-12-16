//! Process helpers on plain Win32, so nobody has to start PowerShell (30-60 MB and 0.3 s) just to list or end a process.
use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::{
            Debug::ReadProcessMemory,
            ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
        },
        Threading::{OpenProcess, TerminateProcess},
    },
};

const _: () = assert!(size_of::<usize>() == 8, "the PEB offsets below are x64"); // shortcut: x64 only, add the x86 offsets if a 32-bit build appears

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(h: *mut c_void, class: u32, out: *mut c_void, len: u32, ret: *mut u32) -> i32;
}

/// Calls `f` with every running process (one snapshot).
fn each(mut f: impl FnMut(&PROCESSENTRY32W)) {
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if s == INVALID_HANDLE_VALUE {
            return;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(s, &mut e) != 0;
        while ok {
            f(&e);
            ok = Process32NextW(s, &mut e) != 0;
        }
        CloseHandle(s);
    }
}

/// `(pid, exe name)` of every running process.
pub fn list() -> Vec<(u32, String)> {
    let mut v = vec![];
    each(|e| {
        let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
        v.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
    });
    v
}

/// Pids of the running processes that one of `parents` started.
pub fn children(parents: &[u32]) -> Vec<u32> {
    let mut v = vec![];
    if !parents.is_empty() {
        each(|e| if parents.contains(&e.th32ParentProcessID) { v.push(e.th32ProcessID) });
    }
    v
}

/// Exe file name of one process (`SearchHost.exe`), without a snapshot of all of them. None when it cannot be opened.
pub fn exe_name(pid: u32) -> Option<String> {
    exe_path(pid).map(|path| path.rsplit('\\').next().unwrap_or("").to_string())
}

/// Full path of the exe of one process. None when it cannot be opened.
pub fn exe_path(pid: u32) -> Option<String> {
    use windows_sys::Win32::System::Threading::{PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let (mut b, mut n) = ([0u16; 520], 520u32);
        let ok = QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n) != 0;
        CloseHandle(h);
        // On failure `n` is not a length (a path longer than the buffer sets it to the size needed): never slice with it then.
        if !ok || n as usize > b.len() {
            return None;
        }
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// Ends every process started from the exe at `path`. By path, not by name: `taskkill /im wiztree.exe` also ends the real
/// WizTree (its 32-bit exe is WizTree.exe), and a name is no proof of anything. Returns how many were ended (after upstream #476).
pub fn kill_exe(path: &std::path::Path) -> usize {
    let want = path.to_string_lossy().to_lowercase();
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { return 0 };
    let hits: Vec<u32> = pids(&name).into_iter().filter(|&p| exe_path(p).is_some_and(|e| e.to_lowercase() == want)).collect();
    hits.iter().for_each(|&p| kill(p));
    hits.len()
}

/// Pids of the processes with this exe name (case-insensitive, e.g. `explorer.exe`).
pub fn pids(name: &str) -> Vec<u32> {
    list().into_iter().filter(|(_, n)| n.eq_ignore_ascii_case(name)).map(|p| p.0).collect()
}

/// The command line of a process of the same user, read from its PEB. None when it cannot be opened.
pub fn cmdline(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(0x0410, 0, pid); // QUERY_INFORMATION | VM_READ
        if h.is_null() {
            return None;
        }
        let read = |addr: usize, buf: *mut c_void, n: usize| ReadProcessMemory(h, addr as *const c_void, buf, n, null_mut()) != 0;
        let r = (|| {
            let mut pbi = [0usize; 6]; // PROCESS_BASIC_INFORMATION: [1] = PebBaseAddress
            if NtQueryInformationProcess(h, 0, pbi.as_mut_ptr().cast(), 48, null_mut()) != 0 {
                return None;
            }
            let mut params = 0usize; // PEB.ProcessParameters
            if !read(pbi[1] + 0x20, (&mut params as *mut usize).cast(), 8) {
                return None;
            }
            let mut us = [0u8; 16]; // RTL_USER_PROCESS_PARAMETERS.CommandLine, a UNICODE_STRING: len u16, max u16, pad, buffer ptr
            if !read(params + 0x70, us.as_mut_ptr().cast(), 16) {
                return None;
            }
            // The length is the target's own word (a u16, so at most 64 KB): rounded down to whole characters, or an odd one would
            // make the read one byte longer than the buffer.
            let len = (u16::from_le_bytes([us[0], us[1]]) & !1) as usize;
            let buf = usize::from_le_bytes(us[8..16].try_into().ok()?);
            let mut w = vec![0u16; len / 2];
            if len != 0 && !read(buf, w.as_mut_ptr().cast(), len) {
                return None;
            }
            Some(String::from_utf16_lossy(&w))
        })();
        CloseHandle(h);
        r
    }
}

pub fn kill(pid: u32) {
    unsafe {
        let h = OpenProcess(1, 0, pid); // PROCESS_TERMINATE
        if !h.is_null() {
            TerminateProcess(h, 1);
            CloseHandle(h);
        }
    }
}

/// An explorer.exe started with no path: the one that runs as the shell. Folder windows (started with a path) and the COM host
/// (`/factory ... -Embedding`) are other explorer.exe processes and must stay.
fn is_shell_cmdline(c: &str) -> bool {
    // The program is the whole first token (quoted or not) and nothing follows it but an optional /NoUACCheck: a folder window
    // `explorer.exe /select,C:\Windows\explorer.exe` or `explorer.exe C:\x\explorer.exe` merely ends in the right letters.
    let c = c.trim();
    let (image, rest) = match c.strip_prefix('"') {
        Some(q) => q.split_once('"').unwrap_or((q, "")),
        None => c.split_once(char::is_whitespace).unwrap_or((c, "")),
    };
    let image = image.to_ascii_lowercase();
    (image == "explorer.exe" || image.ends_with(r"\explorer.exe")) && rest.split_whitespace().all(|a| a.eq_ignore_ascii_case("/nouaccheck") || a.eq_ignore_ascii_case("/loadsavedwindows")) // #512: after a restart
}

/// Pids of the explorer.exe processes that are a shell.
pub fn shell_explorers() -> Vec<u32> {
    pids("explorer.exe").into_iter().filter(|&p| cmdline(p).is_some_and(|c| is_shell_cmdline(&c))).collect()
}

/// How many shell Explorers were ended.
pub fn kill_shell_explorers() -> usize {
    let v = shell_explorers();
    v.iter().for_each(|&p| kill(p));
    v.len()
}

/// Whether the bar (window class `topbar`) is there AND answers. A bar blocked in its message loop still owns the window, and
/// has already hidden the system taskbar: counting it as up leaves the user with a bar that does not click and no taskbar.
/// SMTO_ABORTIFHUNG makes a hung window fail at once; a slow but live one gets 3 s. Callers act only on repeated failures.
pub fn bar_responsive() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_NULL};
    let class: Vec<u16> = "topbar".encode_utf16().chain([0]).collect();
    // SAFETY: a window lookup and a message with no pointers.
    unsafe {
        let bar = FindWindowW(class.as_ptr(), std::ptr::null());
        let mut r = 0usize;
        !bar.is_null() && SendMessageTimeoutW(bar, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, 3000, &mut r) != 0
    }
}

/// Whether this process runs with an elevated (administrator) token.
pub fn elevated() -> bool {
    use windows_sys::Win32::{Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation}, System::Threading::{GetCurrentProcess, OpenProcessToken}};
    let (mut t, mut e, mut n) = (null_mut(), TOKEN_ELEVATION { TokenIsElevated: 0 }, 0u32);
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) == 0 {
            return false;
        }
        let ok = GetTokenInformation(t, TokenElevation, &mut e as *mut _ as _, size_of::<TOKEN_ELEVATION>() as u32, &mut n);
        CloseHandle(t);
        ok != 0 && e.TokenIsElevated != 0
    }
}

/// Whether process `pid` runs elevated; None when its token cannot be read.
pub fn process_elevated(pid: u32) -> Option<bool> {
    use windows_sys::Win32::{Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation}, System::Threading::{OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION}};
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let (mut t, mut e, mut n) = (null_mut(), TOKEN_ELEVATION { TokenIsElevated: 0 }, 0u32);
        let ok = OpenProcessToken(p, TOKEN_QUERY, &mut t) != 0 && GetTokenInformation(t, TokenElevation, &mut e as *mut _ as _, size_of::<TOKEN_ELEVATION>() as u32, &mut n) != 0;
        if !t.is_null() {
            CloseHandle(t);
        }
        CloseHandle(p);
        ok.then_some(e.TokenIsElevated != 0)
    }
}

/// A normal-rights (not elevated) rs-shell or rust-explorer of this session: the parent whose token [`spawn_as_user`] borrows.
/// Another session's process is another user's.
fn normal_parent() -> Option<u32> {
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    let session_of = |p: u32| {
        let mut s = u32::MAX;
        // SAFETY: plain out-parameter.
        (unsafe { ProcessIdToSessionId(p, &mut s) } != 0).then_some(s)
    };
    let mine = session_of(std::process::id())?;
    ["rs-shell.exe", "rust-explorer.exe"].iter().flat_map(|n| pids(n)).find(|&p| session_of(p) == Some(mine) && process_elevated(p) == Some(false))
}

/// A process started by [`spawn_as_user`]: wait for it, or let it go (the handle is closed on drop).
pub struct Started(*mut c_void);

impl Started {
    /// Takes over the process handle `h`.
    pub(crate) fn own(h: *mut c_void) -> Self {
        Self(h)
    }

    /// The exit code of a process that has ended ([`Started::wait`]).
    #[must_use]
    pub fn exit_code(&self) -> u32 {
        let mut code = u32::MAX;
        // SAFETY: our own process handle, a plain out-parameter.
        unsafe { windows_sys::Win32::System::Threading::GetExitCodeProcess(self.0, &mut code) };
        code
    }

    #[must_use]
    pub fn pid(&self) -> u32 {
        // SAFETY: our own process handle.
        unsafe { windows_sys::Win32::System::Threading::GetProcessId(self.0) }
    }

    /// Waits up to `ms` for the process to end: true when it has.
    #[must_use]
    pub fn wait_for(&self, ms: u32) -> bool {
        // SAFETY: our own process handle.
        unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(self.0, ms) == 0 }
    }

    /// Ends the process.
    pub fn kill(&self) {
        // SAFETY: our own process handle.
        unsafe { TerminateProcess(self.0, 1) };
    }

    /// Waits until the process ends.
    pub fn wait(&self) {
        // SAFETY: our own process handle.
        unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(self.0, u32::MAX) };
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // SAFETY: closed once, here.
        unsafe { CloseHandle(self.0) };
    }
}

/// Starts `exe args` with the user's normal token. From an elevated process (the bar, WinRust Settings) the child is made a
/// child of a normal-rights process of this session, rs-shell or else the desktop, and gets its token
/// (PROC_THREAD_ATTRIBUTE_PARENT_PROCESS): a full normal token, unlike `runas /trustlevel`, whose restricted windows other
/// normal windows cannot even send a WM_COPYDATA. Not elevated: a plain start (the caller's own token). Elevated and the child
/// cannot be tied to such a process (none in this session, or the attribute does not set up): an error, never a start with the
/// caller's admin token reported as a success.
pub fn spawn_as_user(exe: &std::path::Path, args: &[String]) -> std::io::Result<Started> {
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
        PROC_THREAD_ATTRIBUTE_PARENT_PROCESS, PROCESS_CREATE_PROCESS, PROCESS_INFORMATION, STARTUPINFOEXW, UpdateProcThreadAttribute,
    };
    use std::os::windows::ffi::OsStrExt;
    let quote = |s: &str| if s.is_empty() || s.contains([' ', '\t', '"']) { format!("\"{}\"", s.replace('"', "\\\"")) } else { s.to_string() };
    let mut cmd: Vec<u16> = std::iter::once(quote(&exe.to_string_lossy())).chain(args.iter().map(|a| quote(a))).collect::<Vec<_>>().join(" ").encode_utf16().chain([0]).collect();
    let app: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let elevated = elevated();
    let parent = if elevated { normal_parent() } else { None };
    if elevated && parent.is_none() {
        return Err(std::io::Error::other("no normal-rights rs-shell or rust-explorer in this session to start the process under"));
    }
    // SAFETY: the attribute list lives in a buffer of the size Windows asked for, until CreateProcessW has used it; every handle is closed.
    unsafe {
        let mut si: STARTUPINFOEXW = std::mem::zeroed();
        si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        let mut buf: Vec<u8> = Vec::new();
        let mut parent_h = null_mut();
        let mut flags = 0;
        if let Some(p) = parent {
            parent_h = OpenProcess(PROCESS_CREATE_PROCESS, 0, p);
        }
        if !parent_h.is_null() {
            let mut size = 0usize;
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size);
            buf.resize(size, 0);
            let list = buf.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
            if InitializeProcThreadAttributeList(list, 1, 0, &mut size) != 0
                && UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize, (&raw const parent_h).cast(), size_of::<*mut c_void>(), null_mut(), null_mut()) != 0
            {
                si.lpAttributeList = list;
                flags = EXTENDED_STARTUPINFO_PRESENT;
            }
        }
        if elevated && flags == 0 {
            // without the attribute the child would get this process's admin token
            if !parent_h.is_null() {
                CloseHandle(parent_h);
            }
            return Err(std::io::Error::other("could not start the process under a normal-rights parent"));
        }
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = CreateProcessW(app.as_ptr(), cmd.as_mut_ptr(), null_mut(), null_mut(), 0, flags, null_mut(), null_mut(), &si.StartupInfo, &mut pi) != 0;
        let err = std::io::Error::last_os_error();
        if !si.lpAttributeList.is_null() {
            DeleteProcThreadAttributeList(si.lpAttributeList);
        }
        if !parent_h.is_null() {
            CloseHandle(parent_h);
        }
        if !ok {
            return Err(err);
        }
        CloseHandle(pi.hThread);
        Ok(Started(pi.hProcess))
    }
}

/// `%SystemRoot%\explorer.exe`: never a bare name (PATH) and not a hardcoded `C:\Windows`.
pub fn system_explorer() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("explorer.exe")
}

/// The bar must release taskman before Explorer creates its taskbar.
fn tell_bar_explorer_starting() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, RegisterWindowMessageW, SendMessageTimeoutW, SMTO_ABORTIFHUNG};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    unsafe {
        let bar = FindWindowW(wide("topbar").as_ptr(), std::ptr::null());
        if !bar.is_null() {
            let mut result = 0;
            SendMessageTimeoutW(bar, RegisterWindowMessageW(wide(crate::settings::LEND_MSG).as_ptr()), crate::settings::EXPLORER_STARTING, 0, SMTO_ABORTIFHUNG, 1000, &mut result);
        }
    }
}

fn repair_needed(explorer_running: bool, taskman_null: bool) -> bool {
    explorer_running && taskman_null
}

/// Restart a shell Explorer that missed taskman registration. Do not call while a bar is still running.
pub fn repair_shell_explorer() -> std::io::Result<()> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    let user32: Vec<u16> = "user32.dll".encode_utf16().chain([0]).collect();
    let get = unsafe { GetProcAddress(GetModuleHandleW(user32.as_ptr()), c"GetTaskmanWindow".as_ptr().cast()) };
    let Some(get) = get else { return Ok(()) };
    let get = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn() -> windows_sys::Win32::Foundation::HWND>(get) };
    // an Explorer started a moment ago (the desktop plugin's uninstall just before the bar's) registers within seconds: wait for it
    for _ in 0..12 {
        if !repair_needed(!shell_explorers().is_empty(), unsafe { get().is_null() }) { return Ok(()); }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    kill_shell_explorers();
    for _ in 0..20 {
        if shell_explorers().is_empty() { break; }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    if !shell_explorers().is_empty() { return Err(std::io::Error::other("could not stop shell Explorer")); }
    start_shell_explorer()?;
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if !shell_explorers().is_empty() { return Ok(()); }
    }
    Err(std::io::Error::other("Explorer did not start"))
}

/// Starts Explorer as the shell with the user's normal token. An elevated caller (the bar, WinRust Settings) must not hand Explorer
/// its admin rights: [`spawn_as_user`] gives it the full normal token of rs-shell. Under the `runas /trustlevel` token it is a shell
/// that never shows a Store app (Settings stays a blue splash, its window cloaked): only the last resort.
pub fn start_shell_explorer() -> std::io::Result<()> {
    use std::{os::windows::process::CommandExt, process::Command};
    tell_bar_explorer_starting();
    let explorer = system_explorer();
    let explorer = explorer.as_path();
    if !elevated() {
        return Command::new(explorer).spawn().map(|_| ());
    }
    if spawn_as_user(explorer, &[]).is_ok() {
        return Ok(());
    }
    Command::new("runas.exe").args(["/trustlevel:0x20000"]).arg(explorer).creation_flags(0x0800_0000).status().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::is_shell_cmdline;

    #[test]
    fn only_a_bare_explorer_is_the_shell() {
        assert!(is_shell_cmdline(r"C:\Windows\explorer.exe"));
        assert!(is_shell_cmdline(r#""C:\Windows\explorer.exe""#));
        assert!(is_shell_cmdline(r#""C:\Windows\EXPLORER.EXE" /NoUACCheck "#));
        // what Winlogon and AutoRestartShell start: the full path in any case, or the bare name
        assert!(is_shell_cmdline(r"C:\WINDOWS\Explorer.EXE"));
        assert!(is_shell_cmdline("explorer.exe"));
        assert!(is_shell_cmdline(r"explorer.exe /NoUACCheck"));
        assert!(is_shell_cmdline(r"C:\Windows\explorer.exe /LOADSAVEDWINDOWS"));
        assert!(is_shell_cmdline(r"C:\Windows\explorer.exe /NoUACCheck /LOADSAVEDWINDOWS"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe C:\Users"));
        // a folder window whose argument happens to end in explorer.exe, a selection, a second /NoUACCheck argument
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe /select,C:\Windows\explorer.exe"));
        assert!(!is_shell_cmdline(r#"explorer.exe "C:\Windows\explorer.exe""#));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe /NoUACCheck /e,C:\x"));
        assert!(!is_shell_cmdline(r"C:\tools\notexplorer.exe"));
        assert!(!is_shell_cmdline(""));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe /factory,{5BD95610-9434-43C2-886C-57852CC8A120} -Embedding"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe ms-settings:"));
    }

    #[test]
    fn lists_own_process() {
        let me = std::process::id();
        assert!(super::list().iter().any(|(p, _)| *p == me));
        assert!(super::cmdline(me).is_some_and(|c| !c.is_empty()));
        let name = super::exe_name(me).unwrap();
        assert!(name.to_lowercase().ends_with(".exe") && !name.contains('\\'), "{name}");
        assert!(super::list().iter().any(|(p, n)| *p == me && n.eq_ignore_ascii_case(&name)));
    }

    /// Elevated with a normal-rights rs-shell or desktop around (the live machine): the child gets the normal token. Anywhere
    /// else, not elevated, it is a plain start that runs and is waited for; elevated with no such parent it is an error.
    #[test]
    fn a_process_started_as_the_user_runs_with_normal_rights() {
        let cmd = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe");
        let normal_parent = super::normal_parent().is_some();
        let started = super::spawn_as_user(&cmd, &["/c".into(), "ping -n 3 127.0.0.1 >nul".into()]);
        if super::elevated() && !normal_parent {
            assert!(started.is_err(), "an elevated caller with no normal-rights parent must not get a start with its own token");
            return;
        }
        let p = started.expect("started");
        if super::elevated() {
            assert_eq!(super::process_elevated(p.pid()), Some(false), "the child of an elevated caller has the user's normal token");
        }
        p.wait();
    }

    /// Ended by path: a copy of ping.exe in a temp folder is ended by its own path, and the same name from another folder is not.
    #[test]
    fn kill_exe_ends_the_exe_at_that_path_only() {
        let id = std::process::id();
        let dir = std::env::temp_dir().join(format!("winrust-kill-exe-{id}"));
        let other = dir.join("other");
        std::fs::create_dir_all(&other).unwrap();
        let ping = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\PING.EXE");
        let mine = dir.join(format!("wr-kill-{id}.exe"));
        std::fs::copy(&ping, &mine).unwrap();
        let mut child = std::process::Command::new(&mine).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let wanted = other.join(mine.file_name().unwrap());
        assert_eq!(super::exe_path(child.id()).map(|p| p.to_lowercase()), Some(mine.to_string_lossy().to_lowercase()));
        assert_eq!(super::kill_exe(&wanted), 0, "the same name in another folder is not ours to end");
        assert!(child.try_wait().unwrap().is_none(), "still running");
        assert_eq!(super::kill_exe(&mine), 1);
        assert!(child.wait().is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_the_children_of_a_process() {
        let mut child = std::process::Command::new("cmd").args(["/c", "ping -n 30 127.0.0.1 >nul"]).spawn().unwrap();
        let kids = super::children(&[std::process::id()]);
        let _ = child.kill();
        let _ = child.wait();
        assert!(kids.contains(&child.id()), "{kids:?}");
        assert!(super::children(&[]).is_empty());
    }
}
