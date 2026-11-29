//! Windows pseudo console and its terminal reader.
use crate::vt::term::Term;
use std::ffi::c_void;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows_sys::Win32::System::Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole, SetConsoleCtrlHandler};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
    InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION, STARTUPINFOEXW,
    TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
};

pub const PWSH_INIT: &str = include_str!("term-init.ps1");
fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}
/// The environment block for CreateProcessW: `base` (ours) with `extra` set over it, sorted by name, as UTF-16 `NAME=value\0` ending in
/// an empty entry. Taken as OS strings: Windows lets a name or value hold an unpaired surrogate, and `std::env::vars()` panics on one.
fn environment_block(mut vars: Vec<(std::ffi::OsString, std::ffi::OsString)>, extra: &[(String, String)]) -> Vec<u16> {
    for (key, value) in extra {
        vars.retain(|(k, _)| !k.eq_ignore_ascii_case(key));
        vars.push((key.into(), value.into()));
    }
    vars.sort_by_key(|(k, _)| k.to_string_lossy().to_uppercase());
    let mut block: Vec<u16> = vars.iter().flat_map(|(k, v)| k.encode_wide().chain(Some(b'=' as u16)).chain(v.encode_wide()).chain(Some(0))).collect();
    block.push(0);
    block
}
fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let (mut read, mut write) = (null_mut(), null_mut());
    if unsafe { CreatePipe(&mut read, &mut write, null(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { (OwnedHandle::from_raw_handle(read), OwnedHandle::from_raw_handle(write)) })
}
fn dimensions(cols: u16, rows: u16) -> io::Result<COORD> {
    if cols == 0 || rows == 0 || cols > i16::MAX as u16 || rows > i16::MAX as u16 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid console dimensions"));
    }
    Ok(COORD {
        X: cols as i16,
        Y: rows as i16,
    })
}
fn hresult(hr: i32) -> io::Result<()> {
    if hr < 0 {
        Err(io::Error::from_raw_os_error(hr))
    } else {
        Ok(())
    }
}
struct Console(HPCON);
impl Drop for Console {
    fn drop(&mut self) {
        unsafe {
            ClosePseudoConsole(self.0);
        }
    }
}
struct Attributes(*mut c_void);
impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe {
            DeleteProcThreadAttributeList(self.0);
        }
    }
}

pub struct Pty {
    console: Option<Console>,
    input: File,
    output: Option<PtyReader>,
    process: OwnedHandle,
}
pub struct PtyReader(File);
impl Read for PtyReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}
impl Pty {
    pub fn spawn(cmdline: &str, cwd: Option<&Path>, cols: u16, rows: u16, env: &[(String, String)]) -> io::Result<Self> {
        let size = dimensions(cols, rows)?;
        if cmdline.contains('\0')
            || cwd.is_some_and(|p| p.as_os_str().encode_wide().any(|c| c == 0))
            || env
                .iter()
                .any(|(k, v)| k.is_empty() || k.contains(['=', '\0']) || v.contains('\0'))
        {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "NUL or invalid environment key"));
        }
        let (input_read, input_write) = pipe()?;
        let (output_read, output_write) = pipe()?;
        let mut console = 0;
        hresult(unsafe {
            CreatePseudoConsole(
                size,
                input_read.as_raw_handle(),
                output_write.as_raw_handle(),
                0,
                &mut console,
            )
        })?;
        let console = Console(console);
        drop(input_read);
        drop(output_write);
        let mut bytes = 0usize;
        unsafe {
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut bytes);
        }
        let mut storage = vec![0usize; bytes.div_ceil(std::mem::size_of::<usize>())];
        let ptr = storage.as_mut_ptr().cast();
        if unsafe { InitializeProcThreadAttributeList(ptr, 1, 0, &mut bytes) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let attrs = Attributes(ptr);
        if unsafe {
            UpdateProcThreadAttribute(
                attrs.0,
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                console.0 as *const c_void,
                std::mem::size_of::<HPCON>(),
                null_mut(),
                null(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut startup: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
        startup.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        // empty std handles: without this a child of a process whose stdout is redirected (cargo test, a service) writes
        // there instead of into the pseudo console
        startup.StartupInfo.dwFlags = windows_sys::Win32::System::Threading::STARTF_USESTDHANDLES;
        startup.lpAttributeList = attrs.0;
        let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        let mut command = wide(std::ffi::OsStr::new(cmdline));
        let directory = cwd.map(|p| wide(p.as_os_str()));
        let environment = environment_block(std::env::vars_os().collect(), env);
        // a process that was started with Ctrl+C ignored (some launchers and hosts start their children so) hands that on to the
        // processes it starts, and Ctrl+C would then stop nothing that runs in the shell: the shell gets the normal handling
        unsafe { SetConsoleCtrlHandler(None, 0) };
        let ok = unsafe {
            CreateProcessW(
                null(),
                command.as_mut_ptr(),
                null(),
                null(),
                0,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                environment.as_ptr().cast(),
                directory.as_ref().map_or(null(), |v| v.as_ptr()),
                &startup.StartupInfo,
                &mut process,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        unsafe {
            CloseHandle(process.hThread);
        }
        Ok(Self {
            console: Some(console),
            input: File::from(input_write),
            output: Some(PtyReader(File::from(output_read))),
            process: unsafe { OwnedHandle::from_raw_handle(process.hProcess) },
        })
    }
    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        (&self.input).write_all(bytes)
    }
    pub fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        hresult(unsafe { ResizePseudoConsole(self.console.as_ref().unwrap().0, dimensions(cols, rows)?) })
    }
    pub fn reader(&mut self) -> Option<PtyReader> {
        self.output.take()
    }
    pub fn exit_code(&self) -> Option<u32> {
        self.wait(0)
    }
    pub fn wait(&self, timeout_ms: u32) -> Option<u32> {
        if unsafe { WaitForSingleObject(self.process.as_raw_handle(), timeout_ms) } != WAIT_OBJECT_0 {
            return None;
        }
        let mut code = 0;
        if unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) } == 0 {
            None
        } else {
            Some(code)
        }
    }
}
impl Drop for Pty {
    fn drop(&mut self) {
        if self.exit_code().is_none() {
            unsafe {
                TerminateProcess(self.process.as_raw_handle(), 1);
            }
        }
        drop(self.output.take());
        drop(self.console.take());
    }
}

pub struct Session {
    pty: Pty,
    term: Arc<Mutex<Term>>,
    reader: Option<JoinHandle<()>>,
}
/// What a session calls when something happened to it: the reader fed new output into the terminal, or the process ended.
pub type Notify = Arc<dyn Fn() + Send + Sync>;
impl Session {
    pub fn new(cmdline: &str, cwd: Option<&Path>, cols: u16, rows: u16, notify: Box<dyn Fn() + Send>) -> io::Result<Self> {
        let notify = Mutex::new(notify);
        Self::spawn(cmdline, cwd, cols, rows, &[], Arc::new(move || (notify.lock().unwrap_or_else(|e| e.into_inner()))()))
    }
    /// Like [`Session::new`] with environment variables set for the child, and `notify` also called once the process has exited
    /// (the output pipe of a pseudo console stays open until the console itself is closed, so the reader alone never says so).
    pub fn spawn(cmdline: &str, cwd: Option<&Path>, cols: u16, rows: u16, env: &[(String, String)], notify: Notify) -> io::Result<Self> {
        let mut pty = Pty::spawn(cmdline, cwd, cols, rows, env)?;
        watch_exit(&pty, &notify);
        let mut output = pty.reader().unwrap();
        let input = pty.input.try_clone()?;
        let term = Arc::new(Mutex::new(Term::new(cols as usize, rows as usize)));
        let shared = Arc::clone(&term);
        let reader = thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match output.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let replies = {
                            let mut t = shared.lock().unwrap_or_else(|e| e.into_inner());
                            t.feed(&buf[..n]);
                            t.take_replies()
                        };
                        if !replies.is_empty() {
                            let _ = (&input).write_all(&replies);
                        }
                        notify();
                    }
                }
            }
        });
        Ok(Self {
            pty,
            term,
            reader: Some(reader),
        })
    }
    pub fn term(&self) -> Arc<Mutex<Term>> {
        Arc::clone(&self.term)
    }
    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        self.pty.write(bytes)
    }
    pub fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        // the console's repaint for the new size may be read before the terminal below is resized: told first, the terminal takes the
        // size the repaint announces when that comes first
        self.term.lock().unwrap_or_else(|e| e.into_inner()).asked(cols as usize, rows as usize);
        self.pty.resize(cols, rows)?;
        self.term
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .resize(cols as usize, rows as usize);
        Ok(())
    }
    pub fn exited(&self) -> Option<u32> {
        self.pty.exit_code()
    }
}
/// A thread that waits for the process on a handle of its own (the session may be gone by then) and calls `notify` when it ends.
fn watch_exit(pty: &Pty, notify: &Notify) {
    use windows_sys::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut dup: HANDLE = null_mut();
    // SAFETY: duplicates the process handle into this process; the copy is owned by the thread below.
    let ok = unsafe { DuplicateHandle(GetCurrentProcess(), pty.process.as_raw_handle(), GetCurrentProcess(), &mut dup, 0, 0, DUPLICATE_SAME_ACCESS) };
    if ok == 0 {
        return;
    }
    let owned = SendHandle(unsafe { OwnedHandle::from_raw_handle(dup) });
    let notify = Arc::clone(notify);
    thread::spawn(move || {
        let owned = owned;
        unsafe { WaitForSingleObject(owned.0.as_raw_handle(), u32::MAX) };
        notify();
    });
}
/// A process handle may be waited on from any thread.
struct SendHandle(OwnedHandle);
unsafe impl Send for SendHandle {}

impl Drop for Session {
    fn drop(&mut self) {
        if self.pty.exit_code().is_none() {
            unsafe {
                TerminateProcess(self.pty.process.as_raw_handle(), 1);
            }
        }
        drop(self.pty.console.take());
        if let Some(thread) = self.reader.take() {
            let _ = thread.join();
        }
    }
}

/// Windows PowerShell or pwsh with the shell integration (PWSH_INIT). The script goes in as -EncodedCommand: no file to
/// ship, no quoting, and the execution policy (Restricted on a fresh Windows) does not apply to it as it would to a .ps1.
pub fn pwsh_cmdline(exe: &str) -> String {
    let utf16le: Vec<u8> = PWSH_INIT.encode_utf16().flat_map(u16::to_le_bytes).collect();
    format!("\"{exe}\" -NoLogo -NoExit -EncodedCommand {}", base64(&utf16le))
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}
pub fn cmd_prompt_env() -> (String, String) {
    ("PROMPT".into(), "$e]133;D$e\\$e]133;A$e\\$P$G$e]133;B$e\\".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vt::blocks::Blocks;
    use std::time::{Duration, Instant};
    fn session(cmd: &str) -> Session {
        Session::new(cmd, None, 100, 30, Box::new(|| {})).unwrap()
    }
    fn until(mut f: impl FnMut() -> bool, seconds: u64) {
        let end = Instant::now() + Duration::from_secs(seconds);
        while !f() {
            assert!(Instant::now() < end, "timed out");
            thread::sleep(Duration::from_millis(20));
        }
    }
    #[test]
    #[ignore = "needs ConPTY: run with --ignored"]
    fn echo_and_exit() {
        let s = session("cmd.exe /d /c echo hello");
        until(|| s.exited().is_some(), 10);
        until(
            || {
                let term = s.term();
                let t = term.lock().unwrap();
                (t.first_line()..t.end_line()).any(|n| t.line_text(n).is_some_and(|x| x.contains("hello")))
            },
            10,
        );
        assert_eq!(s.exited(), Some(0));
    }
    #[test]
    #[ignore = "needs ConPTY: run with --ignored"]
    fn exit_three() {
        let s = session("cmd.exe /d /c exit 3");
        until(|| s.exited().is_some(), 10);
        assert_eq!(s.exited(), Some(3));
    }
    #[test]
    #[ignore = "needs ConPTY: run with --ignored"]
    fn resize_and_write() {
        let s = session("cmd.exe /d /k");
        s.resize(80, 24).unwrap();
        s.write(b"exit 5\r").unwrap();
        until(|| s.exited().is_some(), 10);
        assert_eq!(s.exited(), Some(5));
    }
    #[test]
    #[ignore = "needs ConPTY: run with --ignored"]
    fn powershell_block() {
        let s = session(&pwsh_cmdline("powershell.exe"));
        let mut blocks = Blocks::default();
        until(
            || {
                let term = s.term();
                let mut t = term.lock().unwrap();
                let marks = t.take_marks();
                blocks.ingest(marks, &t, 0);
                blocks.last().is_some_and(|b| b.input.is_some())
            },
            15,
        );
        s.write(b"cmd /c exit 3\r").unwrap();
        until(
            || {
                let term = s.term();
                let mut t = term.lock().unwrap();
                let marks = t.take_marks();
                blocks.ingest(marks, &t, 0);
                blocks
                    .list()
                    .iter()
                    .any(|b| b.exit == Some(3) && b.command == "cmd /c exit 3")
            },
            15,
        );
        s.write(b"exit\r").unwrap();
        until(|| s.exited().is_some(), 10);
    }
    #[test]
    #[ignore = "needs ConPTY: run with --ignored"]
    fn ctrl_c_stops_a_command_in_powershell() {
        let s = session(&pwsh_cmdline("powershell.exe"));
        let mut blocks = Blocks::default();
        let mut seen = |f: &dyn Fn(&Blocks, &crate::vt::term::Term) -> bool| {
            let term = s.term();
            let mut t = term.lock().unwrap();
            let marks = t.take_marks();
            blocks.ingest(marks, &t, 0);
            f(&blocks, &t)
        };
        until(|| seen(&|b, _| b.last().is_some_and(|b| b.input.is_some())), 15);
        s.write(b"ping -n 30 127.0.0.1\r").unwrap();
        until(|| seen(&|_, t| (t.first_line()..t.end_line()).any(|n| t.line_text(n).is_some_and(|x| x.contains("Reply from")))), 15);
        s.write(b"\x03").unwrap();
        until(|| seen(&|b, _| b.list().iter().any(|b| b.command.starts_with("ping") && b.end.is_some())), 6);
        s.write(b"exit\r").unwrap();
        until(|| s.exited().is_some(), 10);
    }
    #[test]
    #[ignore = "needs ConPTY: run with --ignored"]
    fn a_cmdlet_that_fails_after_a_native_failure_ends_with_1() {
        let s = session(&pwsh_cmdline("powershell.exe"));
        let mut blocks = Blocks::default();
        // the exit codes of the blocks that ended, the oldest first, as (command, code)
        let mut ended = || {
            let term = s.term();
            let mut t = term.lock().unwrap();
            let marks = t.take_marks();
            blocks.ingest(marks, &t, 0);
            let waiting = blocks.last().is_some_and(|b| b.input.is_some() && b.output.is_none());
            let done: Vec<(String, Option<i32>)> = blocks.list().iter().filter(|b| b.end.is_some() && b.output.is_some()).map(|b| (b.command.clone(), b.exit)).collect();
            (waiting, done)
        };
        until(|| ended().0, 15);
        for (i, cmd) in ["cmd /c exit 3", r"Get-Item C:\no-such-place", "cmd /c exit 3"].iter().enumerate() {
            s.write(format!("{cmd}\r").as_bytes()).unwrap();
            until(|| ended().1.len() > i, 15);
        }
        let codes: Vec<Option<i32>> = ended().1.into_iter().map(|(_, c)| c).collect();
        // the cmdlet is 1, not the 3 the native program left in $LASTEXITCODE; the same native failure again is 3 again
        assert_eq!(codes, [Some(3), Some(1), Some(3)]);
        s.write(b"exit\r").unwrap();
        until(|| s.exited().is_some(), 10);
    }
    /// A question about the blocks and the terminal.
    type Question<'a> = &'a dyn Fn(&Blocks, &Term) -> bool;
    /// A PowerShell session with the shell integration whose blocks are taken in from its marks at each look: `look` answers a question.
    fn integrated() -> (Session, impl FnMut(Question<'_>) -> bool) {
        let s = session(&pwsh_cmdline("powershell.exe"));
        let term = s.term();
        let mut blocks = Blocks::default();
        let look = move |f: &dyn Fn(&Blocks, &Term) -> bool| {
            let mut t = term.lock().unwrap();
            let marks = t.take_marks();
            blocks.ingest(marks, &t, 0);
            f(&blocks, &t)
        };
        (s, look)
    }
    /// Whether a line of the terminal from `from` on holds `text`.
    fn shows(t: &Term, from: u64, text: &str) -> bool {
        (from.max(t.first_line())..t.end_line()).any(|n| t.line_text(n).is_some_and(|x| x.contains(text)))
    }
    #[test]
    #[ignore = "needs ConPTY: run with --ignored"]
    fn a_program_that_clears_the_console_and_waits_at_its_top_is_marked_as_a_screen() {
        let (s, mut look) = integrated();
        until(|| look(&|b, _| b.last().is_some_and(|b| b.input.is_some())), 15);
        // some output first, so that the program's output begins well below the top of the screen it then clears
        s.write(b"1..8\r").unwrap();
        until(|| look(&|b, _| b.list().iter().any(|b| b.command == "1..8" && b.end.is_some()) && b.last().is_some_and(|b| b.input.is_some())), 15);
        s.write(b"powershell -NoProfile -Command \"Clear-Host; 'hello from the top'; Read-Host 'name'\"\r").unwrap();
        until(|| look(&|b, t| b.last().is_some_and(|b| b.running() && b.screen.is_some()) && shows(t, 0, "name:")), 20);
        s.write(b"me\r").unwrap();
        until(|| look(&|b, _| b.list().iter().any(|b| b.command.starts_with("powershell -NoProfile") && b.end.is_some())), 15);
        // the block's output is the screen the program left, not blank lines
        assert!(look(&|b, t| {
            let ps = b.list().iter().find(|b| b.command.starts_with("powershell -NoProfile")).unwrap();
            let r = ps.output_lines().unwrap();
            (r.start..r.end).any(|n| t.line_text(n).is_some_and(|x| x.contains("hello from the top")))
        }));
        s.write(b"exit\r").unwrap();
        until(|| s.exited().is_some(), 10);
    }
    #[test]
    #[ignore = "needs ConPTY: run with --ignored"]
    fn a_line_by_line_program_that_waits_for_input_is_no_screen() {
        let (s, mut look) = integrated();
        until(|| look(&|b, _| b.last().is_some_and(|b| b.input.is_some())), 15);
        // the backtick keeps the outer PowerShell from expanding `$_` itself
        s.write(b"powershell -NoProfile -Command \"'before'; Read-Host 'name' | ForEach-Object { 'hi ' + `$_ }\"\r").unwrap();
        until(|| look(&|_, t| shows(t, 0, "name:")), 20);
        s.write(b"me\r").unwrap();
        until(|| look(&|b, t| shows(t, 0, "hi me") && b.list().iter().any(|b| b.command.starts_with("powershell -NoProfile") && b.end.is_some())), 15);
        assert!(look(&|b, _| b.list().iter().all(|b| b.screen.is_none() && b.wiped.is_none())), "Read-Host stays a block of lines");
        s.write(b"exit\r").unwrap();
        until(|| s.exited().is_some(), 10);
    }
    #[test]
    #[ignore = "needs ConPTY: run with --ignored"]
    fn resizing_the_console_keeps_the_prompt_under_the_output() {
        let (s, mut look) = integrated();
        until(|| look(&|b, _| b.last().is_some_and(|b| b.input.is_some())), 15);
        s.write(b"1..40\r").unwrap();
        until(|| look(&|b, _| b.list().iter().any(|b| b.command == "1..40" && b.end.is_some()) && b.last().is_some_and(|b| b.input.is_some())), 15);
        // taller, shorter, taller again: each time the console repaints for its new size
        for (cols, rows) in [(100, 45), (100, 25), (100, 45)] {
            s.resize(cols, rows).unwrap();
            thread::sleep(Duration::from_millis(400));
        }
        // the prompt is still right under the last line of output, and the cursor on it: no blank rows came between
        assert!(look(&|b, t| {
            let prompt = b.last().unwrap().prompt;
            let cursor = t.end_line() - t.grid().rows() as u64 + t.grid().cursor().0 as u64;
            t.grid().rows() == 45 && t.line_text(prompt - 1).as_deref() == Some("40") && cursor == prompt
        }));
        s.write(b"exit\r").unwrap();
        until(|| s.exited().is_some(), 10);
    }
    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xFF, 0xFE, 0xFD]), "//79");
    }
    #[test]
    fn environment_block_survives_non_unicode_values() {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        let bad = OsString::from_wide(&[0x61, 0xD800, 0x62]); // an unpaired surrogate: not valid Unicode
        let block = environment_block(vec![("Zed".into(), bad), ("path".into(), "x".into())], &[("PATH".into(), "y".into())]);
        let mut want: Vec<u16> = "PATH=y\0Zed=a".encode_utf16().collect();
        want.extend([0xD800, 0x62, 0, 0]);
        assert_eq!(block, want);
    }
    #[test]
    fn shell_helpers() {
        assert_eq!(cmd_prompt_env().0, "PROMPT");
        let line = pwsh_cmdline("C:\\Program Files\\pwsh.exe");
        assert!(line.starts_with("\"C:\\Program Files\\pwsh.exe\" -NoLogo -NoExit -EncodedCommand "));
        assert!(line.len() < 32_000, "fits a command line");
    }
}
