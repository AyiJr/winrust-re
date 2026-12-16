//! Registry reads/writes through documented Win32 calls only (no reg.exe, no shell, no strings run as commands).
use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::*, System::Registry::*, UI::WindowsAndMessaging::*};

pub use winrust_common::wide;

pub fn dword(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    let rc = unsafe { RegGetValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut v as *mut u32 as _, &mut n) };
    (rc == ERROR_SUCCESS).then_some(v)
}

pub fn string(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut n = size_of_val(&buf) as u32;
    let rc = unsafe { RegGetValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, null_mut(), buf.as_mut_ptr() as _, &mut n) };
    // n counts bytes including the closing NUL
    (rc == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..(n as usize / 2).saturating_sub(1)]))
}

/// Whether `root\key` has a value `name`, of any type.
pub fn has_value(root: HKEY, key: &str, name: &str) -> bool {
    unsafe { RegGetValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_ANY, null_mut(), null_mut(), null_mut()) == ERROR_SUCCESS }
}

/// Writes a REG_DWORD under HKCU (the key is created when missing).
pub fn set_hkcu_dword(key: &str, name: &str, v: u32) -> bool {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), REG_DWORD, &v as *const u32 as _, 4) == ERROR_SUCCESS }
}

/// Tells running programs the theme changed. In a thread: a hung window can hold the broadcast for seconds.
pub fn announce_theme() {
    std::thread::spawn(|| {
        let what = wide("ImmersiveColorSet");
        unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, what.as_ptr() as isize, SMTO_ABORTIFHUNG, 2000, null_mut()) };
    });
}

/// A REG_SZ of any length (the 256-character `string` is too short for uninstall commands).
pub fn string_long(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut n = 0u32;
    let (k, v) = (wide(key), wide(name));
    if unsafe { RegGetValueW(root, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), &mut n) } != ERROR_SUCCESS || n < 2 {
        return None;
    }
    let mut buf = vec![0u16; n as usize / 2 + 1];
    let mut n2 = (buf.len() * 2) as u32;
    let rc = unsafe { RegGetValueW(root, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, null_mut(), buf.as_mut_ptr() as _, &mut n2) };
    (rc == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..(n2 as usize / 2).saturating_sub(1)]))
}

/// Writes a REG_SZ under HKCU (the key is created when missing); an empty text deletes the value.
pub fn set_hkcu_string(key: &str, name: &str, v: &str) -> bool {
    unsafe {
        if v.is_empty() {
            let rc = RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr());
            return rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND;
        }
        let w = wide(v);
        RegSetKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), REG_SZ, w.as_ptr() as _, (w.len() * 2) as u32) == ERROR_SUCCESS
    }
}

/// The names of the subkeys of `root\key`.
pub fn subkeys(root: HKEY, key: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut h: HKEY = null_mut();
        if RegOpenKeyExW(root, wide(key).as_ptr(), 0, KEY_READ, &mut h) != ERROR_SUCCESS {
            return out;
        }
        for i in 0.. {
            let mut buf = [0u16; 256];
            let mut n = buf.len() as u32;
            if RegEnumKeyExW(h, i, buf.as_mut_ptr(), &mut n, null_mut(), null_mut(), null_mut(), null_mut()) != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..n as usize]));
        }
        RegCloseKey(h);
    }
    out
}


/// Lets the user pick a picture and sets it as the wallpaper. Err(()) when cancelled or refused.
pub fn pick_wallpaper(owner: HWND) -> Result<(), ()> {
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    let mut file = [0u16; 1024];
    let filter: Vec<u16> = "Images\0*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.tif;*.tiff;*.webp\0\0".encode_utf16().collect();
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return Err(());
    }
    // SPI_SETDESKWALLPAPER writes the registry value and tells the desktop (rust-explorer follows it like explorer)
    let ok = unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, file.as_mut_ptr() as _, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) };
    if ok == 0 {
        return Err(());
    }
    let n = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    crate::wall::remember(&String::from_utf16_lossy(&file[..n]));
    winrust_common::deskwall::main_to_bar(); // a desktop of the bar's with a picture of its own would hide it
    Ok(())
}

/// What to call drive `d` in a list: its volume label, else what kind of drive it is. A network drive is never asked for its label
/// (a share that is gone would make the window wait).
pub fn drive_label(d: char) -> String {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeInformationW};
    let root = wide(&format!("{d}:\\"));
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) }; // 2 removable, 3 fixed, 4 network, 5 disc
    let network = t!("Сетевой диск", "Network drive", ja: "ネットワーク ドライブ", pt: "Unidade de rede", zh: "网络驱动器");
    if kind == 4 {
        return network.into();
    }
    let mut name = [0u16; 261];
    let ok = unsafe { GetVolumeInformationW(root.as_ptr(), name.as_mut_ptr(), name.len() as u32, null_mut(), null_mut(), null_mut(), null_mut(), 0) };
    let n = name.iter().position(|&c| c == 0).unwrap_or(0);
    if ok != 0 && n > 0 {
        return String::from_utf16_lossy(&name[..n]);
    }
    match kind {
        2 => t!("Съёмный диск", "Removable drive", ja: "リムーバブル ドライブ", pt: "Unidade removível", zh: "可移动驱动器"),
        5 => t!("Дисковод", "Disc drive", ja: "ディスク ドライブ", pt: "Unidade de disco", zh: "光盘驱动器"),
        _ => t!("Локальный диск", "Local disk", ja: "ローカル ディスク", pt: "Disco local", zh: "本地磁盘"),
    }
    .into()
}

/// The shell's folder chooser: the folder picked, None when it was cancelled. The window thread has COM (apartment) from `audio::init`.
pub fn pick_folder(owner: HWND) -> Option<String> {
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW, SHGetPathFromIDListW},
    };
    let title = wide(t!("Какую папку исключить из поиска?", "Which folder should search leave out?", ja: "検索から除外するフォルダーを選んでください", pt: "Qual pasta a pesquisa deve ignorar?", zh: "要从搜索中排除哪个文件夹？"));
    let mut shown = [0u16; 260];
    // SAFETY: BROWSEINFOW is plain data; the title and the name buffer outlive the call.
    let mut bi: BROWSEINFOW = unsafe { std::mem::zeroed() };
    (bi.hwndOwner, bi.pszDisplayName, bi.lpszTitle, bi.ulFlags) = (owner, shown.as_mut_ptr(), title.as_ptr(), BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE);
    let pidl = unsafe { SHBrowseForFolderW(&bi) };
    if pidl.is_null() {
        return None;
    }
    let mut path = [0u16; 260];
    let ok = unsafe { SHGetPathFromIDListW(pidl, path.as_mut_ptr()) };
    unsafe { CoTaskMemFree(pidl as _) };
    let n = path.iter().position(|&c| c == 0).unwrap_or(0);
    (ok != 0 && n > 0).then(|| String::from_utf16_lossy(&path[..n]))
}
