//! Windows' own dialogs: which files to open, where to save, which font. Each is modal over the window and returns what was chosen.
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::LOGFONTW;
use windows_sys::Win32::UI::Controls::Dialogs::{
    CF_FORCEFONTEXIST, CF_INITTOLOGFONTSTRUCT, CF_NOVERTFONTS, CF_SCREENFONTS, CHOOSEFONTW, ChooseFontW, GetOpenFileNameW, GetSaveFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY,
    OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use winrust_common::{from_wide, wide, wide_os};

use crate::store::Settings;

fn filter() -> Vec<u16> {
    let text = t!("Текстовые документы", "Text documents", ja: "テキスト ドキュメント", pt: "Documentos de texto", zh: "文本文档");
    let all = t!("Все файлы", "All files", ja: "すべてのファイル", pt: "Todos os arquivos", zh: "所有文件");
    format!("{text} (*.txt)\0*.txt\0{all}\0*.*\0\0").encode_utf16().collect()
}

/// One file is its full path; several are the folder and then each name, every one ended by a NUL, the list by a second.
fn picked(buf: &[u16]) -> Vec<PathBuf> {
    let parts: Vec<PathBuf> = buf.split(|&c| c == 0).take_while(|p| !p.is_empty()).map(|p| PathBuf::from(OsString::from_wide(p))).collect();
    match parts.split_first() {
        Some((dir, names)) if !names.is_empty() => names.iter().map(|n| dir.join(n)).collect(),
        _ => parts,
    }
}

/// "Open…", starting in the folder of `near`.
pub fn open(owner: isize, near: Option<&Path>) -> Vec<PathBuf> {
    let filter = filter();
    let dir = near.and_then(Path::parent).map(wide_os);
    // room for a long list of long names: a buffer that is too small makes the dialog fail
    let mut file = vec![0u16; 1 << 16];
    // SAFETY: the structure and its buffers live for the call; the dialog is modal over our window.
    let ok = unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = owner as HWND;
        o.lpstrFilter = filter.as_ptr();
        o.nFilterIndex = 2; // a text file has any extension
        o.lpstrFile = file.as_mut_ptr();
        o.nMaxFile = file.len() as u32;
        o.lpstrInitialDir = dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
        o.Flags = OFN_EXPLORER | OFN_ALLOWMULTISELECT | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
        GetOpenFileNameW(&mut o) != 0
    };
    if ok { picked(&file) } else { Vec::new() }
}

/// "Save as…": the path, after Windows has asked about a file that is there. `name` is the file's name, or its whole path.
pub fn save(owner: isize, name: &Path) -> Option<PathBuf> {
    let filter = filter();
    let mut file: Vec<u16> = name.as_os_str().encode_wide().collect();
    file.resize(1 << 15, 0);
    let ext = wide("txt");
    // SAFETY: as above.
    let ok = unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = owner as HWND;
        o.lpstrFilter = filter.as_ptr();
        // ".txt" is added to a bare name only while the text documents are listed: "Makefile" can be saved under "All files"
        o.nFilterIndex = if name.extension().is_none_or(|x| x.eq_ignore_ascii_case("txt")) { 1 } else { 2 };
        o.lpstrFile = file.as_mut_ptr();
        o.nMaxFile = file.len() as u32;
        o.lpstrDefExt = if o.nFilterIndex == 1 { ext.as_ptr() } else { std::ptr::null() };
        o.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
        GetSaveFileNameW(&mut o) != 0
    };
    if ok { picked(&file).pop() } else { None }
}

/// The font of `s` for GDI, `px` high.
pub fn logfont(s: &Settings, family: &str, px: i32) -> LOGFONTW {
    // SAFETY: plain data.
    let mut l: LOGFONTW = unsafe { std::mem::zeroed() };
    (l.lfHeight, l.lfWeight, l.lfItalic, l.lfCharSet) = (-px, i32::from(s.weight), u8::from(s.italic), 1);
    for (d, u) in l.lfFaceName[..31].iter_mut().zip(family.encode_utf16()) {
        *d = u;
    }
    l
}

/// "Font…": changes `s` to what was chosen; `family` is the face in use. False when it was cancelled.
pub fn font(owner: isize, s: &mut Settings, family: &str) -> bool {
    // the dialog counts in the pixels of the system's scale
    // SAFETY: a plain query; then the structures live for the call.
    unsafe {
        let dc = windows_sys::Win32::Graphics::Gdi::GetDC(std::ptr::null_mut());
        let dpi = windows_sys::Win32::Graphics::Gdi::GetDeviceCaps(dc, 90) as f32; // LOGPIXELSY
        windows_sys::Win32::Graphics::Gdi::ReleaseDC(std::ptr::null_mut(), dc);
        let k = dpi / 96.0;
        let mut l = logfont(s, family, (s.size * k).round() as i32);
        let mut c: CHOOSEFONTW = std::mem::zeroed();
        c.lStructSize = size_of::<CHOOSEFONTW>() as u32;
        c.hwndOwner = owner as HWND;
        c.lpLogFont = &mut l;
        c.Flags = CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT | CF_FORCEFONTEXIST | CF_NOVERTFONTS;
        if ChooseFontW(&mut c) == 0 {
            return false;
        }
        s.family = from_wide(&l.lfFaceName);
        // tenths of a point
        s.size = (c.iPointSize as f32 / 10.0 * 96.0 / 72.0).clamp(4.0, 200.0);
        s.weight = l.lfWeight.clamp(100, 950) as u16;
        s.italic = l.lfItalic != 0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_picked_file_is_its_path_and_several_are_a_folder_and_names() {
        let w = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        assert_eq!(picked(&w("C:\\a b.txt\0\0\0")), [PathBuf::from("C:\\a b.txt")]);
        assert_eq!(picked(&w("C:\\docs\0a.txt\0б.md\0\0")), [PathBuf::from("C:\\docs\\a.txt"), PathBuf::from("C:\\docs\\б.md")]);
        assert!(picked(&[0; 4]).is_empty());
    }
}
