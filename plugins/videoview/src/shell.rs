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

// ---------------------------------------------------------------------------------------------------------------------
// steps 3.6 and 3.7 (error card, save frame, reveal): one block of its own, so that the other steps' functions of this file and these
// never share an import

pub use own::{open_store, save_frame, screenshots_dir, show_in_folder};

mod own {
    use std::path::{Path, PathBuf};

    use crate::types::{Pixels, Secs};

    /// Where "save frame" puts a picture: the user's Screenshots folder (Pictures\Screenshots wherever Windows keeps Pictures, as the
    /// bar's PrtSc does), and only without an answer from Windows the usual place. Not created here.
    pub fn screenshots_dir() -> PathBuf {
        use windows::Win32::{
            System::Com::CoTaskMemFree,
            UI::Shell::{FOLDERID_Pictures, FOLDERID_Screenshots, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath},
        };
        let known = |id| {
            // SAFETY: the returned shell string is read and freed once.
            unsafe {
                SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok().and_then(|p| {
                    let s = p.to_string().ok().filter(|s| !s.is_empty()).map(PathBuf::from);
                    CoTaskMemFree(Some(p.0.cast()));
                    s
                })
            }
        };
        known(&FOLDERID_Screenshots)
            .or_else(|| known(&FOLDERID_Pictures).map(|p| p.join("Screenshots")))
            .unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Pictures").join("Screenshots"))
    }

    /// The name of a saved frame, without its extension: the file's own name and the position the frame is from, "film 01m23s" or
    /// "film 1h02m03s", with what a file name cannot hold taken out.
    pub fn frame_stem(file: &str, at: Secs) -> String {
        let stem = Path::new(file).file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let clean: String = stem.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(100).collect();
        let clean = clean.trim_matches(|c: char| c == '.' || c.is_whitespace());
        let s = at.max(0.0) as u64;
        let pos = if s >= 3600 { format!("{}h{:02}m{:02}s", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}m{:02}s", s / 60, s % 60) };
        if clean.is_empty() { format!("Video {pos}") } else { format!("{clean} {pos}") }
    }

    /// A file in `dir` that did not exist and now does, empty: `stem.ext`, else `stem (2).ext`, `(3)`... Made with `create_new`, so two
    /// frames saved in the same second, or by two copies of the program, never get one name and nothing is overwritten.
    fn reserve(dir: &Path, stem: &str, ext: &str) -> Option<PathBuf> {
        for n in 1..1000 {
            let path = dir.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") });
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Some(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return None,
            }
        }
        None
    }

    /// Writes `px` as a PNG into `dir` (made if it is missing), named from the video's file name and the position `at`. The path it went
    /// to, or `None` when the folder or the file could not be made or written (the half-made file is removed). Called on a thread of its
    /// own: it starts COM there and encodes with WIC through the UI crate.
    pub fn save_frame(dir: &Path, file: &str, at: Secs, px: &Pixels) -> Option<PathBuf> {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        // SAFETY: COM for WIC on this thread; refused harmlessly where the thread has it.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if px.w == 0 || px.h == 0 || px.bgra.len() < px.w as usize * px.h as usize {
            return None;
        }
        std::fs::create_dir_all(dir).ok()?;
        let path = reserve(dir, &frame_stem(file, at), "png")?;
        let written = winrust_ui::gfx::Gfx::new(1.0).is_ok_and(|g| g.save_png(&path.to_string_lossy(), px.w, px.h, &px.bgra).is_ok());
        if !written {
            let _ = std::fs::remove_file(&path);
        }
        written.then_some(path)
    }

    /// Opens the folder of `path` in the file manager with the file selected (what the viewer's "Show in folder" does). Starts a
    /// program, so only the program's own window calls it.
    pub fn show_in_folder(path: &Path) {
        use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};
        let w = winrust_common::wide_os(path.as_os_str());
        // SAFETY: an item id list made from a path and freed after the call; COM is up on the UI thread.
        unsafe {
            let pidl = ILCreateFromPathW(windows::core::PCWSTR(w.as_ptr()));
            if !pidl.is_null() {
                let _ = SHOpenFolderAndSelectItems(pidl, None, 0);
                ILFree(Some(pidl));
            }
        }
    }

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

    #[cfg(test)]
    mod tests {
        use super::*;

        /// A folder of its own under the temp folder, removed when it goes out of scope.
        struct Temp(PathBuf);

        impl Temp {
            fn new(what: &str) -> Self {
                Temp(std::env::temp_dir().join(format!("winrust-vv-{what}-{}", std::process::id())))
            }
        }

        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        fn picture(w: u32, h: u32) -> Pixels {
            Pixels { w, h, bgra: (0..w * h).map(|i| 0xFF00_0000 | (i * 7919)).collect() }
        }

        #[test]
        fn a_saved_frame_is_named_from_the_file_and_the_position() {
            assert_eq!(frame_stem("Iceland — aurora night.mp4", 83.9), "Iceland — aurora night 01m23s");
            assert_eq!(frame_stem("film.mkv", 3723.0), "film 1h02m03s");
            assert_eq!(frame_stem("a.b.c.mp4", 0.0), "a.b.c 00m00s");
            // what a file name cannot hold is taken out, and a name that is nothing still gives a name
            assert_eq!(frame_stem("who?: what|how*.mp4", 5.0), "who__ what_how_ 00m05s");
            assert_eq!(frame_stem("", 5.0), "Video 00m05s");
            assert_eq!(frame_stem(" ..mp4", -3.0), "Video 00m00s");
        }

        #[test]
        fn a_frame_is_written_as_a_png_of_its_own_size_into_a_folder_made_for_it_and_never_over_another() {
            let dir = Temp::new("shot");
            let folder = dir.0.join("Pictures").join("Screenshots");
            let px = picture(5, 3);
            let first = save_frame(&folder, "clip.mp4", 12.0, &px).expect("the folder is made and the file written");
            assert_eq!(first, folder.join("clip 00m12s.png"));
            let bytes = std::fs::read(&first).unwrap();
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
            // the header chunk says 5 x 3
            assert_eq!((u32::from_be_bytes(bytes[16..20].try_into().unwrap()), u32::from_be_bytes(bytes[20..24].try_into().unwrap())), (5, 3));
            // the same name again: the first stays as it was
            let second = save_frame(&folder, "clip.mp4", 12.4, &picture(2, 2)).expect("a second file");
            assert_eq!(second, folder.join("clip 00m12s (2).png"));
            assert_eq!(std::fs::read(&first).unwrap(), bytes);
            let third = save_frame(&folder, "clip.mp4", 12.0, &px).unwrap();
            assert_eq!(third, folder.join("clip 00m12s (3).png"));
            assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 3);
        }

        #[test]
        fn a_frame_that_cannot_be_written_leaves_nothing_behind() {
            let dir = Temp::new("shotfail");
            std::fs::create_dir_all(&dir.0).unwrap();
            // a file where the folder should be
            let blocked = dir.0.join("Screenshots");
            std::fs::write(&blocked, b"x").unwrap();
            assert_eq!(save_frame(&blocked, "clip.mp4", 1.0, &picture(2, 2)), None);
            // a picture with no pixels, or fewer than it says: nothing is made, not even the folder
            let folder = dir.0.join("ok");
            assert_eq!(save_frame(&folder, "clip.mp4", 1.0, &Pixels { w: 4, h: 4, bgra: vec![0; 15] }), None);
            assert!(!folder.exists());
        }

        #[test]
        fn the_screenshots_folder_is_one_called_screenshots() {
            // asks Windows only for a path: nothing is made or opened
            assert!(screenshots_dir().ends_with("Screenshots"), "{:?}", screenshots_dir());
        }
    }
}
