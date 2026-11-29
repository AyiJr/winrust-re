//! topbar: the pinned apps: the shortcuts Windows keeps for the taskbar read and kept in order, pinning and unpinning, and a
//! pinned button dragged to another place (split out of main.rs; shares its items through `super::*`).
use super::*;

/// A pinned app button held with the left button: dragging it over another pinned button moves it there (#73). The click is
/// done when the button comes up without a drag.
pub(crate) struct ButtonDrag {
    pub(crate) pin: usize, // the pin's place in PINS now (it changes as the button moves)
    pub(crate) start: (i32, i32),
    pub(crate) moved: bool,
    /// The bar it is dragged on, where the pointer is now (client pixels) and how far along the bar the pointer was from
    /// the middle of the button when it took it: the button is drawn under the pointer as it was taken.
    pub(crate) hwnd: HWND,
    pub(crate) at: (i32, i32),
    pub(crate) grip: i32,
}

impl ButtonDrag {
    /// The middle of the carried button, in client pixels of its bar.
    pub(crate) fn carried(&self, vert: bool) -> (i32, i32) {
        if vert { (self.at.0, self.at.1 - self.grip) } else { (self.at.0 - self.grip, self.at.1) }
    }
}

/// The pinned button being carried along `bar`, for its painter: the key of the slot it holds now and where its middle is
/// along the bar (window-local DIPs). Nothing until the press has become a drag.
pub(crate) fn carried_button(bar: &bars::BarCx) -> Option<(i32, f32)> {
    let (pin, at) = BUTTON_DRAG.with_borrow(|d| d.as_ref().filter(|d| d.moved && d.hwnd == bar.hwnd).map(|d| (d.pin, d.carried(vert()))))?;
    let slot = bar.btns.borrow().iter().position(|b| BTNS.with_borrow(|v| v.get(b.idx).and_then(|x| x.pin)) == Some(pin))?;
    Some((slot as i32 + 1, (if vert() { at.1 } else { at.0 }) as f32 / bar.scale.get()))
}

thread_local! {
    pub(crate) static BUTTON_DRAG: RefCell<Option<ButtonDrag>> = const { RefCell::new(None) };
}

/// Where `from` goes when it is moved to `to`: the others shift by one. false when nothing moves.
fn move_item<T>(items: &mut [T], from: usize, to: usize) -> bool {
    if from >= items.len() || to >= items.len() || from == to {
        return false;
    }
    if from < to { items[from..=to].rotate_left(1) } else { items[to..=from].rotate_right(1) }
    true
}

/// The pin behind app button `key` of the bar being served, if it is a pinned one.
pub(crate) fn pin_of_key(key: i32) -> Option<usize> {
    btn_at(key).and_then(|b| b.0)
}

/// Moves pin `from` to the place of pin `to`, keeps the order and lays the buttons out again.
pub(crate) fn reorder_pins(from: usize, to: usize) -> bool {
    if !PINS.with_borrow_mut(|p| move_item(p, from, to)) {
        return false;
    }
    refresh_buttons();
    true
}

/// Target exe of a shortcut (lower-case), "" if it has none (e.g. Store apps).
pub(crate) unsafe fn lnk_target(lnk: &[u16]) -> String {
    (|| -> Option<String> {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        sl.cast::<IPersistFile>().ok()?.Load(PCWSTR(lnk.as_ptr()), STGM(0)).ok()?;
        let mut b = [0u16; 520];
        sl.GetPath(&mut b, null_mut(), 0).ok()?;
        let path = String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0)?]);
        if !path.is_empty() {
            return Some(path.to_lowercase());
        }
        // shell links without a file target (the File Explorer pin) usually take their icon from the app's exe:
        // "%windir%\explorer.exe,0" -> match the app's windows by that exe
        let mut idx = 0;
        sl.GetIconLocation(&mut b, &mut idx).ok()?;
        let icon = String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0)?]);
        let icon = expand_env(&icon).to_lowercase();
        icon.ends_with(".exe").then_some(icon)
    })()
    .unwrap_or_default()
}

/// "c:\program files\windowsapps\claude_5.1.0.0_x64__pzs8\app\claude.exe" -> ("claude_pzs8", "app\claude.exe"):
/// the package family (name + publisher id, the same across versions) and the path inside the package folder.
pub(crate) fn msix_family(target: &str) -> Option<(String, String)> {
    let l = target.to_lowercase();
    let (_, tail) = l.split_once(r"\windowsapps\")?;
    let (folder, rest) = tail.split_once('\\')?;
    let parts: Vec<&str> = folder.split('_').collect(); // name_version_arch_resourceid_publisherid
    (parts.len() == 5).then(|| (format!("{}_{}", parts[0], parts[4]), rest.to_string()))
}

/// A pin of a Store (MSIX) app points into its versioned package folder, which is gone after every app update
/// ("Windows cannot find ...\Claude_5.11492.5.0_x64__...\claude.exe"). Re-points the .lnk to the installed version.
/// Returns the new target (lower-case), None if the target exists or is not in a package.
pub(crate) unsafe fn fix_msix_pin(lnk: &[u16], target: &str) -> Option<String> {
    use windows_sys::Win32::Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily};
    if target.is_empty() || std::path::Path::new(target).exists() {
        return None;
    }
    let (family, rest) = msix_family(target)?;
    let fam = wide(&family);
    let (mut count, mut len) = (0u32, 0u32);
    GetPackagesByPackageFamily(fam.as_ptr(), &mut count, null_mut(), &mut len, null_mut()); // sizes only
    if count == 0 {
        return None; // the app was uninstalled
    }
    let (mut names, mut buf) = (vec![null_mut::<u16>(); count as usize], vec![0u16; len as usize]);
    if GetPackagesByPackageFamily(fam.as_ptr(), &mut count, names.as_mut_ptr(), &mut len, buf.as_mut_ptr()) != 0 {
        return None;
    }
    let mut path = [0u16; 520];
    let mut plen = path.len() as u32;
    if GetPackagePathByFullName(names[0], &mut plen, path.as_mut_ptr()) != 0 {
        return None;
    }
    let new = std::path::Path::new(&wstr_of(&path)).join(&rest);
    if !new.exists() {
        return None;
    }
    let new = new.to_string_lossy().to_lowercase();
    let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let pf = sl.cast::<IPersistFile>().ok()?;
    pf.Load(PCWSTR(lnk.as_ptr()), STGM(0)).ok()?;
    sl.SetPath(PCWSTR(wide(&new).as_ptr())).ok()?;
    pf.Save(PCWSTR(lnk.as_ptr()), true).ok()?;
    Some(new)
}

fn pin_order_file() -> PathBuf {
    appdata_file("topbar-pin-order.txt")
}

/// The pins' current order, as the .lnk file names, one per line.
pub(crate) unsafe fn save_pin_order() {
    let text: String = PINS.with_borrow(|p| p.iter().map(|x| format!("{}
", std::path::Path::new(&wstr_of(&x.lnk)).file_name().unwrap_or_default().to_string_lossy())).collect());
    let _ = std::fs::write(pin_order_file(), text);
}

/// What makes two pins the same app: the target exe and its arguments, or the app id of a Store app (no file target).
/// ("", "") when neither is known.
unsafe fn pin_key(lnk: &[u16]) -> (String, String) {
    let target = lnk_target(lnk);
    if !target.is_empty() {
        return (target, lnk_args(lnk).to_lowercase());
    }
    let id = lnk_aumid(lnk).to_lowercase();
    (if id.is_empty() { id } else { format!("aumid:{id}") }, String::new())
}

/// The AppUserModelID a shortcut carries (Store and web app pins), "" if none.
pub(crate) unsafe fn lnk_aumid(lnk: &[u16]) -> String {
    use windows::{core::GUID, Win32::{Foundation::PROPERTYKEY, System::Com::{CoTaskMemFree, StructuredStorage::PropVariantToStringAlloc}, UI::Shell::PropertiesSystem::IPropertyStore}};
    (|| -> Option<String> {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        sl.cast::<IPersistFile>().ok()?.Load(PCWSTR(lnk.as_ptr()), STGM(0)).ok()?;
        let ps: IPropertyStore = sl.cast().ok()?;
        let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 }; // PKEY_AppUserModel_ID
        let v = ps.GetValue(&key).ok()?;
        let p = PropVariantToStringAlloc(&v).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    })()
    .unwrap_or_default()
}

/// The AppUserModelID a window carries (Store apps, installed web apps), "" if none.
pub(crate) unsafe fn win_aumid(h: HWND) -> String {
    use windows::{core::GUID, Win32::{Foundation::{HWND as WHWND, PROPERTYKEY}, System::Com::{CoTaskMemFree, StructuredStorage::PropVariantToStringAlloc}, UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow}}};
    (|| -> Option<String> {
        let ps: IPropertyStore = SHGetPropertyStoreForWindow(WHWND(h)).ok()?;
        let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 }; // PKEY_AppUserModel_ID
        let p = PropVariantToStringAlloc(&ps.GetValue(&key).ok()?).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    })()
    .unwrap_or_default()
    .to_lowercase()
}

/// Taskbar pins the user removed from our bar: Windows still lists them in `FavoritesResolve`, they must not come back.
fn unpinned_file() -> PathBuf {
    appdata_file(r"topbar-taskband\unpinned.txt")
}

fn key_line(k: &(String, String)) -> String {
    format!("{}|{}", k.0, k.1)
}

/// Windows keeps every taskbar pin, in order, as serialized shortcuts in `Taskband\FavoritesResolve` (also those with no
/// .lnk in the TaskBar folder: Steam, Chrome app shortcuts, #93). Each one is written out as a .lnk of our own, named by
/// target and arguments so the name stays the same between runs. Returns (key = target + args, file) in the taskbar's order.
unsafe fn taskband_links() -> Vec<((String, String), PathBuf)> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
    let mut n = 0u32;
    let (key, val) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband"), wide("FavoritesResolve"));
    if RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), RRF_RT_REG_BINARY, null_mut(), null_mut(), &mut n) != 0 || n == 0 {
        return vec![];
    }
    let mut blob = vec![0u8; n as usize];
    if RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), RRF_RT_REG_BINARY, null_mut(), blob.as_mut_ptr().cast(), &mut n) != 0 {
        return vec![];
    }
    // every entry starts with the ShellLink header (size 0x4C + the shell link CLSID)
    const HEAD: [u8; 20] = [0x4C, 0, 0, 0, 0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    let starts: Vec<usize> = (0..blob.len().saturating_sub(HEAD.len())).filter(|&i| blob[i..i + HEAD.len()] == HEAD).collect();
    let dir = appdata_file("topbar-taskband");
    let _ = std::fs::create_dir_all(&dir);
    // copies from an earlier run: a pin removed in Windows since must not linger
    std::fs::read_dir(&dir).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"))).for_each(|e| {
        let _ = std::fs::remove_file(e.path());
    });
    let tmp = dir.join("tmp.lnk");
    let gone: Vec<String> = std::fs::read_to_string(unpinned_file()).unwrap_or_default().lines().map(str::to_string).collect();
    let mut out = vec![];
    for (k, &a) in starts.iter().enumerate() {
        let b = starts.get(k + 1).copied().unwrap_or(blob.len());
        if std::fs::write(&tmp, &blob[a..b]).is_err() {
            continue;
        }
        let key = pin_key(&wide(&tmp.to_string_lossy()));
        if key.0.is_empty() || gone.contains(&key_line(&key)) {
            continue;
        }
        // most entries point at a .lnk (the pin's own in the TaskBar folder, or one in ImplicitAppShortcuts for a browser
        // profile): that file is the pin; one whose file is gone (File Explorer replaced by rust-explorer) is no pin at all.
        // The unpinned list holds the resolved key (unpin() reads it from that same file), so it is checked after resolving.
        if key.0.ends_with(".lnk") {
            let real = PathBuf::from(&key.0);
            let rk = pin_key(&wide(&real.to_string_lossy()));
            if real.is_file() && !rk.0.is_empty() && !gone.contains(&key_line(&rk)) {
                out.push((rk, real));
            }
            continue;
        }
        // a readable, stable file name: the exe's name (or the app id's) plus a hash of the whole key
        let base = key.0.strip_prefix("aumid:").unwrap_or_else(|| std::path::Path::new(&key.0).file_stem().and_then(|s| s.to_str()).unwrap_or(""));
        let stem: String = base.chars().map(|c| if c.is_alphanumeric() || "._-".contains(c) { c } else { '_' }).take(40).collect();
        let h = key_line(&key).bytes().fold(5381u32, |h, c| h.wrapping_mul(33) ^ c as u32);
        let file = dir.join(format!("{stem}-{h:08x}.lnk"));
        if std::fs::copy(&tmp, &file).is_ok() {
            out.push((key, file));
        }
    }
    let _ = std::fs::remove_file(tmp);
    out
}

/// Pinned apps (the .lnk files Windows keeps for the taskbar) with their icons and target exe.
pub(crate) unsafe fn load_pins() {
    let Some(appdata) = std::env::var_os("APPDATA") else { return };
    let dir = PathBuf::from(appdata).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))).collect();
    files.sort();
    files.sort_by_key(|f| std::cmp::Reverse(lnk_uses(f))); // most used first (stable: ties stay alphabetical)
    // the Windows taskbar's own order (#90) and the pins that have no file in the folder (#93)
    let fav = taskband_links();
    let key_of = |f: &PathBuf| pin_key(&wide(&f.to_string_lossy()));
    let mut keys: Vec<_> = files.iter().map(key_of).collect();
    for (k, f) in &fav {
        if !keys.contains(k) {
            keys.push(k.clone());
            files.push(f.clone());
        }
    }
    let at: HashMap<PathBuf, usize> = files.iter().cloned().zip(&keys).map(|(f, k)| (f, fav.iter().position(|(fk, _)| fk == k).unwrap_or(usize::MAX))).collect();
    files.sort_by_key(|f| at[f]); // stable: pins the taskbar does not list keep the most-used order, after the listed ones
    // an order the user set (Move left / right) wins; pins not in it keep the order above, after the listed ones
    let order: Vec<String> = std::fs::read_to_string(pin_order_file()).unwrap_or_default().lines().map(|l| l.to_lowercase()).collect();
    files.sort_by_key(|f| order.iter().position(|n| *n == f.file_name().unwrap_or_default().to_string_lossy().to_lowercase()).unwrap_or(usize::MAX));
    for f in files {
        let lnk = wide(&f.to_string_lossy());
        let target = lnk_target(&lnk);
        let target = fix_msix_pin(&lnk, &target).unwrap_or(target);
        let icon = lnk_icon(&lnk, &target, bar_icon_px());
        let args = lnk_args(&lnk);
        let aumid = lnk_aumid(&lnk).to_lowercase();
        PINS.with_borrow_mut(|p| p.push(Pin { lnk, target, args, aumid, icon }));
    }
    // once: a File Explorer button for the installed file manager (the marker keeps an unpinned one gone)
    let marker = appdata_file("topbar-explorer-pin.txt");
    let rx = std::env::var_os("ProgramFiles").map(|pf| PathBuf::from(pf).join(r"rust-explorer\rust-explorer.exe"));
    if let Some(rx) = rx.filter(|rx| rx.is_file() && !marker.exists()) {
        pin_exe(&rx.to_string_lossy(), "");
        let _ = std::fs::write(marker, "1");
    }
}

/// The exe the File Explorer pin stands for (lower-case): its icon location, "%windir%\explorer.exe".
pub(crate) fn file_explorer_exe() -> String {
    expand_env(r"%windir%\explorer.exe").to_lowercase()
}

/// The windows of WinRust's file manager belong to the File Explorer pin when there is one: that pin is what the user clicks
/// to open "Explorer" here, and only windows of explorer.exe matched it, so its button never showed them (a minimized
/// window looked gone and the click started a second one). Without such a pin they keep their own exe's button.
pub(crate) fn as_pinned_exe(exe: &str, explorer: &str, explorer_pinned: bool) -> String {
    if explorer_pinned && exe.ends_with(r"\rust-explorer\rust-explorer.exe") { explorer.to_string() } else { exe.to_string() }
}

/// `...\app-1.0.9001\discord.exe` without the version folder: Squirrel apps (Discord, Slack...) move on every update.
fn unversioned(exe: &str) -> String {
    exe.split('\\').filter(|p| !p.strip_prefix("app-").is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))).collect::<Vec<_>>().join("\\")
}

/// A window of `exe` (with AppUserModelID `id`) belongs to a pin of another exe (#198): the same AppUserModelID, a pin of
/// Squirrel's launcher (`Update.exe --processStart App.exe`) or of an older version folder. All lower-case but `args`.
pub(crate) fn pin_of_other_exe(target: &str, args: &str, aumid: &str, exe: &str, id: &str) -> bool {
    if !aumid.is_empty() && aumid == id {
        return true;
    }
    let args = args.to_lowercase();
    if let (Some(dir), Some(at)) = (target.strip_suffix("\\update.exe"), args.find("--processstart")) {
        let name = args[at + "--processstart".len()..].trim_start_matches(['=', ' ', '"']).split(['"', ' ']).next().unwrap_or("");
        return !name.is_empty() && exe.strip_prefix(dir).is_some_and(|r| r.starts_with('\\') && r.rsplit('\\').next() == Some(name));
    }
    !exe.is_empty() && unversioned(target) == unversioned(exe)
}

fn pin_dir() -> PathBuf {
    appdata_file(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar")
}

pub(crate) unsafe fn unpin(i: usize) {
    let Some(p) = PINS.with_borrow_mut(|p| (i < p.len()).then(|| p.remove(i))) else { return };
    let n = p.lnk.iter().position(|&c| c == 0).unwrap_or(p.lnk.len());
    // remembered, or the next start would bring it back from the Windows taskbar's list
    let key = pin_key(&p.lnk);
    if !key.0.is_empty() {
        let mut t = std::fs::read_to_string(unpinned_file()).unwrap_or_default();
        t.push_str(&key_line(&key));
        t.push('\n');
        let _ = std::fs::create_dir_all(appdata_file("topbar-taskband"));
        let _ = std::fs::write(unpinned_file(), t);
    }
    // only a file that is the pin itself: one from ImplicitAppShortcuts (a browser profile's) belongs to the browser
    let file = PathBuf::from(String::from_utf16_lossy(&p.lnk[..n]));
    if pin_file_is_ours(&file, &[pin_dir(), appdata_file("topbar-taskband")]) {
        let _ = std::fs::remove_file(file);
    }
    destroy_icon(p.icon);
}

/// `file` sits directly in one of the folders that hold the bar's pins (the TaskBar folder, our copies of Taskband entries).
fn pin_file_is_ours(file: &std::path::Path, dirs: &[PathBuf]) -> bool {
    file.parent().is_some_and(|d| dirs.iter().any(|o| d.as_os_str().eq_ignore_ascii_case(o.as_os_str())))
}

/// Arguments of a shortcut ("" if none).
pub(crate) unsafe fn lnk_args(lnk: &[u16]) -> String {
    (|| -> Option<String> {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        sl.cast::<IPersistFile>().ok()?.Load(PCWSTR(lnk.as_ptr()), STGM(0)).ok()?;
        let mut b = [0u16; 2048];
        sl.GetArguments(&mut b).ok()?;
        Some(wstr_of(&b))
    })()
    .unwrap_or_default()
}

/// What a running process was started with, minus the exe (e.g. `--profile-directory="Profile 2"`).
pub(crate) fn proc_args(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    // the PEB first (microseconds); WMI only for a process that cannot be opened for reading
    let cl = winrust_common::proc::cmdline(pid).or_else(|| wmi::string(r"root\cimv2", &format!("SELECT CommandLine FROM Win32_Process WHERE ProcessId={pid}"), "CommandLine"));
    let cl = cl.map(|c| c.trim().to_string()).unwrap_or_default();
    let rest = match cl.strip_prefix('"') {
        Some(r) => r.split_once('"').map_or("", |x| x.1),
        None => cl.split_once(' ').map_or("", |x| x.1),
    };
    rest.trim().to_string()
}

/// Pins an app: a shortcut to its exe (with `args`) in the folder where Windows keeps taskbar pins.
/// A dropped .lnk is copied as it is, so its arguments (browser profile) and icon stay. Already pinned (same target and
/// arguments) = nothing.
pub(crate) unsafe fn pin_exe(path: &str, args: &str) {
    let is_lnk = path.to_lowercase().ends_with(".lnk");
    // targets are compared with exe_of(), which is lower-case
    let exe = if is_lnk { lnk_target(&wide(path)) } else { path.to_lowercase() };
    let args = if is_lnk { lnk_args(&wide(path)) } else { args.to_string() };
    let exe = exe.as_str();
    if exe.is_empty() || PINS.with_borrow(|p| p.iter().any(|p| p.target == exe && p.args == args)) {
        return;
    }
    let stem = std::path::Path::new(if is_lnk { path } else { exe }).file_stem().unwrap_or_default().to_string_lossy().to_string();
    let name: String = stem.chars().enumerate().map(|(i, c)| if i == 0 { c.to_ascii_uppercase() } else { c }).collect();
    let _ = std::fs::create_dir_all(pin_dir());
    // a free name: two pins of one exe with different arguments (two browser profiles) must not overwrite each other
    let Some(file) = (1..).map(|n| pin_dir().join(if n == 1 { format!("{name}.lnk") } else { format!("{name} ({n}).lnk") })).find(|p| !p.exists()) else { return };
    let lnk = wide(&file.to_string_lossy());
    let ok = if is_lnk && std::fs::copy(path, &file).is_ok() {
        Some(())
    } else {
        (|| -> Option<()> {
            let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            sl.SetPath(PCWSTR(wide(exe).as_ptr())).ok()?;
            if !args.is_empty() {
                sl.SetArguments(PCWSTR(wide(&args).as_ptr())).ok()?;
            }
            sl.cast::<IPersistFile>().ok()?.Save(PCWSTR(lnk.as_ptr()), true).ok()
        })()
    };
    if ok.is_some() {
        // pinned again: no longer on the unpinned list
        let line = key_line(&(exe.to_string(), args.to_lowercase()));
        if let Ok(t) = std::fs::read_to_string(unpinned_file()) {
            let _ = std::fs::write(unpinned_file(), t.lines().filter(|l| *l != line).map(|l| format!("{l}\n")).collect::<String>());
        }
        let icon = lnk_icon(&lnk, exe, bar_icon_px());
        PINS.with_borrow_mut(|p| p.push(Pin { lnk, target: exe.to_string(), args, aumid: String::new(), icon }));
    }
}

/// Files dropped on the bar: on the Start button they are added to Start (the panel opens and the new row pulses),
/// anywhere else they are pinned to the bar.
pub(crate) unsafe fn on_drop(hwnd: HWND, hd: HDROP) {
    let mut pt: POINT = zeroed();
    DragQueryPoint(hd, &mut pt);
    let n = DragQueryFileW(hd, u32::MAX, null_mut(), 0);
    let files: Vec<String> = (0..n)
        .map(|i| {
            let len = DragQueryFileW(hd, i, null_mut(), 0) as usize;
            let mut b = vec![0u16; len + 1];
            DragQueryFileW(hd, i, b.as_mut_ptr(), b.len() as u32);
            String::from_utf16_lossy(&b[..len])
        })
        .collect();
    DragFinish(hd);
    let h = bars::of(hwnd).map_or(NONE, |b| hit(&b, pt.x, pt.y));
    press(if h == NONE { 0 } else { h });
    if h == 0 {
        apps::pin_dropped(&files);
        if !ui::panel::is_open(ui::panel::Id::Start) {
            start_toggle();
        }
    } else {
        files.iter().for_each(|f| pin_exe(f, ""));
        refresh_buttons();
    }
    bars::invalidate_all();
}

#[cfg(test)]
mod tests {
    use super::pin_of_other_exe;

    #[test]
    fn windows_find_their_pin_across_exes() {
        let up = r"c:\users\a\appdata\local\discord\update.exe";
        let app = r"c:\users\a\appdata\local\discord\app-1.0.9002\discord.exe";
        assert!(pin_of_other_exe(up, "--processStart Discord.exe", "", app, ""));
        assert!(pin_of_other_exe(up, "--processStart=\"Discord.exe\"", "", app, ""));
        assert!(pin_of_other_exe(r"c:\users\a\appdata\local\discord\app-1.0.9001\discord.exe", "", "", app, ""));
        assert!(pin_of_other_exe(r"c:\x\launcher.exe", "", "com.app", app, "com.app"));
        assert!(!pin_of_other_exe(up, "--processStart Slack.exe", "", app, ""));
        assert!(!pin_of_other_exe(r"c:\x\launcher.exe", "", "", app, ""));
        assert!(!pin_of_other_exe("", "", "", app, ""));
    }

    #[test]
    fn unpinning_deletes_only_the_bars_own_pin_files() {
        use std::path::{Path, PathBuf};
        let dirs = [PathBuf::from(r"C:\u\TaskBar"), PathBuf::from(r"C:\u\topbar-taskband")];
        assert!(super::pin_file_is_ours(Path::new(r"c:\U\taskbar\Chrome.lnk"), &dirs));
        assert!(super::pin_file_is_ours(Path::new(r"C:\u\topbar-taskband\x-1.lnk"), &dirs));
        assert!(!super::pin_file_is_ours(Path::new(r"C:\u\TaskBar\ImplicitAppShortcuts\ab\Profile 2.lnk"), &dirs));
        assert!(!super::pin_file_is_ours(Path::new(r"C:\Users\x\Desktop\a.lnk"), &dirs));
    }

    #[test]
    fn a_dragged_pin_takes_the_place_it_is_dropped_on_and_the_others_shift() {
        let mut pins = vec!['a', 'b', 'c', 'd'];
        assert!(super::move_item(&mut pins, 0, 2));
        assert_eq!(pins, ['b', 'c', 'a', 'd']);
        assert!(super::move_item(&mut pins, 3, 0));
        assert_eq!(pins, ['d', 'b', 'c', 'a']);
        assert!(!super::move_item(&mut pins, 1, 1), "onto itself: nothing moves");
        assert!(!super::move_item(&mut pins, 1, 4), "past the end: nothing moves");
    }

    #[test]
    fn file_manager_windows_belong_to_the_file_explorer_pin() {
        use super::as_pinned_exe;
        let (rx, ex) = (r"c:\program files\rust-explorer\rust-explorer.exe", r"c:\windows\explorer.exe");
        assert_eq!(as_pinned_exe(rx, ex, true), ex); // the pin the user clicks gets the windows
        assert_eq!(as_pinned_exe(rx, ex, false), rx); // no such pin: the file manager's own pin keeps them
        assert_eq!(as_pinned_exe(r"c:\tools\other.exe", ex, true), r"c:\tools\other.exe");
    }

    #[test]
    fn msix_family_from_package_path() {
        let f = super::msix_family(r"C:\Program Files\WindowsApps\Claude_5.11492.5.0_x64__pzs8sxrjxfjjc\app\claude.exe");
        assert_eq!(f, Some(("claude_pzs8sxrjxfjjc".into(), r"app\claude.exe".into())));
        assert_eq!(super::msix_family(r"C:\Program Files\Steam\steam.exe"), None);
    }

    #[test]
    fn stale_claude_pin_resolves_to_installed_version() {
        // real system check: skipped where the Claude package is not installed (CI)
        let old = r"c:\program files\windowsapps\claude_5.11492.5.0_x64__pzs8sxrjxfjjc\app\claude.exe";
        let Some((fam, _)) = super::msix_family(old) else { panic!() };
        let mut n = 0u32;
        let mut len = 0u32;
        unsafe { windows_sys::Win32::Storage::Packaging::Appx::GetPackagesByPackageFamily(super::wide(&fam).as_ptr(), &mut n, std::ptr::null_mut(), &mut len, std::ptr::null_mut()) };
        if n == 0 {
            return;
        }
        let tmp = std::env::temp_dir().join("topbar-msix-test.lnk");
        let _ = std::fs::remove_file(&tmp);
        unsafe {
            use windows::Win32::System::Com::*;
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let sl: windows::Win32::UI::Shell::IShellLinkW = CoCreateInstance(&windows::Win32::UI::Shell::ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            sl.SetPath(windows::core::PCWSTR(super::wide(old).as_ptr())).unwrap();
            windows::core::Interface::cast::<IPersistFile>(&sl).unwrap().Save(windows::core::PCWSTR(super::wide(&tmp.to_string_lossy()).as_ptr()), true).unwrap();
            let lnk = super::wide(&tmp.to_string_lossy());
            let new = super::fix_msix_pin(&lnk, old).expect("re-pointed");
            assert!(std::path::Path::new(&new).exists() && new.ends_with(r"\app\claude.exe"), "{new}");
            assert_eq!(super::lnk_target(&lnk), new);
        }
        let _ = std::fs::remove_file(&tmp);
    }
}
