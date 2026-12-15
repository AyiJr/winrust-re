//! Starting a Windows program that one of ours stands in for. The stand-in is made with the `Debugger` value of "Image File Execution
//! Options" (IFEO), so a plain start of the system's program would start ours again; a process made for debugging is not looked up there.

use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE},
    System::{
        Diagnostics::Debug::{DebugActiveProcessStop, DebugSetProcessKillOnExit},
        Threading::{CreateProcessW, DEBUG_ONLY_THIS_PROCESS, PROCESS_INFORMATION, STARTUPINFOW},
    },
};

/// Starts `exe` with the command line `cmdline` past IFEO and lets it go at once: it is not debugged and outlives us. The process
/// handle (the caller closes it), or the error of `CreateProcessW`.
pub fn spawn_past(exe: &str, cmdline: &str) -> Result<HANDLE, u32> {
    // SAFETY: NUL-terminated strings and zeroed structures that live for the call; the thread handle is closed once.
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let mut cmd = crate::wide(cmdline);
        let ok = CreateProcessW(crate::wide(exe).as_ptr(), cmd.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, DEBUG_ONLY_THIS_PROCESS, std::ptr::null(), std::ptr::null(), &si, &mut pi);
        if ok == 0 {
            return Err(GetLastError());
        }
        DebugSetProcessKillOnExit(0); // our exit must not take it down
        DebugActiveProcessStop(pi.dwProcessId);
        CloseHandle(pi.hThread);
        Ok(pi.hProcess)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};

    #[test]
    fn a_process_started_past_ifeo_is_released_and_runs_to_its_end() {
        let cmd = std::env::var("ComSpec").unwrap();
        let h = spawn_past(&cmd, &format!("\"{cmd}\" /c exit 7")).expect("spawn");
        let mut code = 0u32;
        // SAFETY: a handle of ours, closed once.
        unsafe {
            assert_eq!(WaitForSingleObject(h, 10_000), 0, "a process we did not let go would hang here");
            GetExitCodeProcess(h, &mut code);
            CloseHandle(h);
        }
        assert_eq!(code, 7);
    }
}
