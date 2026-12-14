//! Steps 3.2, 3.3 and 3.6. What the program asks Windows for: the browse dialogs, known folders, saving a PNG, keeping the screen awake.

// ---------------------------------------------------------------------------------------------------------------------
// steps 3.2 and 3.3: the file dialog and the screen kept awake (the imports are inside the functions, so that the other steps'
// functions of this file stay apart from these)

/// What `SetThreadExecutionState` is given: while a video plays the display and the system stay on (`ES_CONTINUOUS` keeps it until it is
/// said again), otherwise `ES_CONTINUOUS` alone gives the power plan back.
pub fn awake_flags(on: bool) -> u32 {
    use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
    if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }
}

/// The screen must not sleep (`on`) or may again. A flag of the calling thread, so it is always the window's own thread that says it,
/// and it goes with the thread when the program ends.
pub fn keep_awake(on: bool) {
    use windows_sys::Win32::System::Power::SetThreadExecutionState;
    // SAFETY: sets a flag of this thread; nothing is passed by reference.
    unsafe { SetThreadExecutionState(awake_flags(on)) };
}

/// The file dialog's filter: "label NUL patterns NUL ... NUL NUL", the patterns of one entry separated by `;`.
pub fn dialog_filter(entries: &[(&str, String)]) -> Vec<u16> {
    let mut s = String::new();
    for (label, patterns) in entries {
        s.push_str(label);
        s.push('\0');
        s.push_str(patterns);
        s.push('\0');
    }
    s.push('\0');
    s.encode_utf16().collect()
}

/// `*.mp4;*.m4v;...` for the extensions the player opens.
fn video_patterns() -> String {
    crate::EXTS.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";")
}

/// The files a dialog with `OFN_ALLOWMULTISELECT | OFN_EXPLORER` left in its buffer: one file is its full path; several are the folder,
/// then each name, every one ended by a NUL, and the list by a second.
pub fn picked(buf: &[u16]) -> Vec<std::path::PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
    let parts: Vec<PathBuf> = buf.split(|&c| c == 0).take_while(|p| !p.is_empty()).map(|p| PathBuf::from(OsString::from_wide(p))).collect();
    match parts.split_first() {
        Some((dir, names)) if !names.is_empty() => names.iter().map(|n| dir.join(n)).collect(),
        _ => parts,
    }
}

/// The dialog for "Browse Videos": one or several files, an empty list if it is cancelled. Modal over `owner`.
pub fn browse_videos(owner: isize) -> Vec<std::path::PathBuf> {
    use windows_sys::Win32::{
        Foundation::HWND,
        UI::Controls::Dialogs::{GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW},
    };
    let videos = t!("Видео", "Video files", ja: "動画ファイル", pt: "Arquivos de vídeo", zh: "视频文件");
    let all = t!("Все файлы", "All files", ja: "すべてのファイル", pt: "Todos os arquivos", zh: "所有文件");
    let filter = dialog_filter(&[(videos, video_patterns()), (all, "*.*".to_owned())]);
    // room for a long list of long names: a buffer that is too small makes the dialog fail
    let mut file = vec![0u16; 1 << 16];
    // SAFETY: the structure and its buffers live for the call; the dialog is modal over our window.
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = owner as HWND;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrFile = file.as_mut_ptr();
        o.nMaxFile = file.len() as u32;
        o.Flags = OFN_EXPLORER | OFN_ALLOWMULTISELECT | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut o) == 0 {
            return Vec::new();
        }
    }
    picked(&file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn the_screen_is_held_awake_only_while_asked_and_released_with_one_flag() {
        use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
        assert_eq!(awake_flags(true), ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
        // ES_CONTINUOUS alone clears the request: the display may sleep again
        assert_eq!(awake_flags(false), ES_CONTINUOUS);
    }

    #[test]
    fn the_dialog_filter_lists_the_players_extensions_then_everything() {
        let f = dialog_filter(&[("Video files", video_patterns()), ("All files", "*.*".to_owned())]);
        let text = String::from_utf16(&f).unwrap();
        assert_eq!(text, "Video files\0*.mp4;*.m4v;*.mov;*.mkv;*.webm;*.avi;*.wmv\0All files\0*.*\0\0");
    }

    #[test]
    fn one_picked_file_is_its_full_path_and_several_are_a_folder_and_names() {
        let mut one = wide("C:\\Видео\\фильм.mkv");
        one.extend([0, 0, 0, 0]); // the rest of the buffer
        assert_eq!(picked(&one), vec![PathBuf::from("C:\\Видео\\фильм.mkv")]);

        let mut many = wide("C:\\Видео");
        for n in ["a b.mp4", "ещё.mkv", "c.webm"] {
            many.push(0);
            many.extend(wide(n));
        }
        many.extend([0, 0, 0, 0, 0]);
        assert_eq!(picked(&many), vec![PathBuf::from("C:\\Видео\\a b.mp4"), PathBuf::from("C:\\Видео\\ещё.mkv"), PathBuf::from("C:\\Видео\\c.webm")]);

        // a cancelled dialog leaves an empty buffer
        assert!(picked(&[0; 8]).is_empty());
        assert!(picked(&[]).is_empty());
    }
}
