//! Steps 3.2, 3.3 and 3.6. What the program asks Windows for: the browse dialogs, known folders, saving a PNG, keeping the screen awake.

// ---------------------------------------------------------------------------------------------------------------------
// steps 3.6 and 3.7 (error card, save frame): the functions below are the ones of those steps

/// Opens an `ms-windows-store://` address: the Store shows the page of the decoder the error card names. Reaches outside the process
/// (starts the Store), so only the program's own window calls it, never a test or a render.
pub fn open_store(url: &str) {
    use winrust_common::wide;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    // SAFETY: NUL-terminated strings that live for the call; the verb is the default one of the address's protocol.
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
}
