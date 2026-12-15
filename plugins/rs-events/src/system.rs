//! What the viewer asks of Windows besides the Event Log: its rights and the way to more, Windows' own viewer when ours cannot draw,
//! where a saved copy goes, the computer's name, and the window of a viewer already running.
use std::path::PathBuf;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HWND};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::Diagnostics::Debug::{DebugActiveProcessStop, DebugSetProcessKillOnExit};
use windows_sys::Win32::System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW};
use windows_sys::Win32::System::Threading::{CreateProcessW, DEBUG_ONLY_THIS_PROCESS, PROCESS_INFORMATION, STARTUPINFOW};
use windows_sys::Win32::UI::Shell::{FOLDERID_Documents, IsUserAnAdmin, SHGetKnownFolderPath, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SW_RESTORE, SendMessageW, SetForegroundWindow, ShowWindow, WM_COPYDATA};
use winrust_common::{from_wide, wide};

use crate::evt::LogId;

/// The class of the viewer's window.
pub const CLASS: &str = "WinRustEvents";
/// `dwData` of what a second start hands to the window that is there ("EVNT").
pub const HANDOVER: usize = 0x4556_4E54;

pub fn is_admin() -> bool {
    // SAFETY: no arguments.
    unsafe { IsUserAnAdmin() != 0 }
}

/// Starts this program again with administrator rights (Windows asks the user), opening `log`. True when it started.
pub fn relaunch_as_admin(log: &LogId) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let open = match log {
        LogId::Channel(c) => format!("\"/c:{c}\""),
        LogId::File(p) => format!("\"/l:{}\"", p.display()),
    };
    let args = format!("{} {open}", crate::cmdline::RELAUNCHED);
    // SAFETY: NUL-terminated strings that live for the call.
    unsafe { ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide(&exe.to_string_lossy()).as_ptr(), wide(&args).as_ptr(), null(), 1) as usize > 32 }
}

/// Starts a process under the debugger and lets it go at once: such a start passes the IFEO "Debugger" entry that sends eventvwr.exe
/// to us. A copy of `rtaskmgr-win32/src/sys.rs`; it belongs in `common/` (the notepad branch moves it there): share it then.
fn spawn_past_ifeo(exe: &str, cmdline: &str) -> Result<(), u32> {
    // SAFETY: plain process creation with locals; the handles are closed here.
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let mut cmd = wide(cmdline);
        if CreateProcessW(wide(exe).as_ptr(), cmd.as_mut_ptr(), null(), null(), 0, DEBUG_ONLY_THIS_PROCESS, null(), null(), &si, &mut pi) == 0 {
            return Err(GetLastError());
        }
        DebugSetProcessKillOnExit(0);
        DebugActiveProcessStop(pi.dwProcessId);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        Ok(())
    }
}

/// Windows' own Event Viewer, past the redirect to us: what runs when this PC cannot draw our window. `args` are eventvwr's own.
pub fn start_windows_viewer(args: &[String]) -> bool {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let exe = format!(r"{root}\System32\eventvwr.exe");
    let line = std::iter::once(format!("\"{exe}\"")).chain(args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() })).collect::<Vec<_>>().join(" ");
    spawn_past_ifeo(&exe, &line).is_ok()
}

/// The user's Documents, where a saved copy of a log goes.
pub fn documents() -> PathBuf {
    // SAFETY: the string is the system's to free, freed after it is copied.
    unsafe {
        let mut p = null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Documents, 0, null_mut(), &mut p) == 0 && !p.is_null() {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            windows_sys::Win32::System::Com::CoTaskMemFree(p.cast());
            return PathBuf::from(s);
        }
    }
    std::env::var_os("USERPROFILE").map_or_else(std::env::temp_dir, |u| PathBuf::from(u).join("Documents"))
}

pub fn computer() -> String {
    let mut buf = [0u16; 256];
    let mut n = buf.len() as u32;
    // SAFETY: the buffer is as long as is said.
    if unsafe { GetComputerNameExW(ComputerNameDnsHostname, buf.as_mut_ptr(), &mut n) } == 0 {
        return String::new();
    }
    from_wide(&buf[..n as usize]).to_uppercase()
}

/// What a second start hands over: the log to open, and the filter.
pub fn handover_bytes(log: Option<&LogId>, filter: Option<&str>) -> Vec<u8> {
    let log = match log {
        Some(LogId::Channel(c)) => format!("c{c}"),
        Some(LogId::File(p)) => format!("l{}", p.display()),
        None => String::new(),
    };
    format!("{log}\n{}", filter.unwrap_or_default()).into_bytes()
}

pub fn handover_parse(data: &[u8]) -> (Option<LogId>, Option<String>) {
    let s = String::from_utf8_lossy(data);
    let (log, filter) = s.split_once('\n').unwrap_or((&s, ""));
    let log = match log.split_at_checked(1) {
        Some(("c", c)) if !c.is_empty() => Some(LogId::Channel(c.into())),
        Some(("l", p)) if !p.is_empty() => Some(LogId::File(p.into())),
        _ => None,
    };
    (log, (!filter.is_empty()).then(|| filter.to_owned()))
}

/// A viewer is running: it is brought forward and handed what this start was asked to open. True when one took it.
pub fn hand_over(log: Option<&LogId>, filter: Option<&str>) -> bool {
    // SAFETY: a lookup by our own class; the data lives for the (synchronous) send.
    unsafe {
        let h: HWND = FindWindowW(wide(CLASS).as_ptr(), null());
        if h.is_null() {
            return false;
        }
        let data = handover_bytes(log, filter);
        let cds = COPYDATASTRUCT { dwData: HANDOVER, cbData: data.len() as u32, lpData: data.as_ptr() as *mut _ };
        SendMessageW(h, WM_COPYDATA, 0, &cds as *const _ as isize);
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_second_start_hands_over_comes_back_whole() {
        for (log, filter) in [(Some(LogId::Channel("Microsoft-Windows-PowerShell/Operational".into())), None), (Some(LogId::File(r"C:\Журналы\a b.evtx".into())), Some("*[System[EventID=41]]")), (None, None)] {
            let bytes = handover_bytes(log.as_ref(), filter);
            assert_eq!(handover_parse(&bytes), (log, filter.map(String::from)));
        }
        assert_eq!(handover_parse(b""), (None, None));
        assert_eq!(handover_parse(b"x\n"), (None, None));
    }
}
