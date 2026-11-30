//! topbar: which app a window belongs to. The window of a helper process (Steam's steamwebhelper.exe, a Squirrel app's versioned
//! exe, a Java app under javaw.exe, a Store app in ApplicationFrameHost) is not the app's own exe: pinning that exe starts nothing
//! and names the button after the helper. [`resolve`] finds the app the window stands for, in this order:
//!   a. what the window says itself: RelaunchCommand (with its display name and icon), then its AppUserModelID (or the package's
//!      own) matched to a Start menu shortcut that carries it or to an app of the Apps folder (a Store app);
//!   b. a Start menu shortcut of the app: one whose target is the window's exe, or the exe of an ancestor process of the same
//!      install tree (`steamwebhelper.exe` <- `steam.exe`), or an exe next to it / in its parent folder (Squirrel:
//!      `discord\app-1.0.9\Discord.exe` <- `discord\Update.exe --processStart Discord.exe`);
//!   c. the ancestor exe itself, named by its product name;
//!   d. the window's own exe, as before.
//! The resolution is a pure function over what was read ([`Window`], the shortcuts, the Store apps); the reading is below it
//! ([`of`] for a window, cached). The result names the pin's target, its name and icon, and the running button's label and group.
use super::*;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------------------------------------------------
// the pure part

/// One process of a window's chain: its exe (lower-case path) and what it was started with (`None` = could not be read).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Proc {
    pub exe: String,
    pub args: Option<String>,
}

/// What a window says about how to start its app again (System.AppUserModel.Relaunch*), the values as the app wrote them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Relaunch {
    pub command: String,
    /// The display name, already a plain string (`@dll,-12` resources are loaded by the reader).
    pub name: String,
    /// "path[,index]" of the icon.
    pub icon: String,
}

/// What was read of a window: its process and the parents, its properties.
#[derive(Clone, Debug, Default)]
pub(crate) struct Window {
    /// `[the window's process, its parent, the parent's parent...]`; as far as they could be read.
    pub chain: Vec<Proc>,
    /// The window's own AppUserModelID ("" = none).
    pub aumid: String,
    pub relaunch: Option<Relaunch>,
    /// The AppUserModelID of the package the process runs in (a Store app's), "" for a plain process.
    pub pkg_aumid: String,
}

/// A Start menu shortcut, read once.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Link {
    pub path: String,
    pub name: String,
    /// Lower-case exe path, "" if it has none (a Store app's).
    pub target: String,
    pub args: String,
    pub aumid: String,
}

/// An app of the shell's Apps folder: the Store apps and the apps that carry an explicit AppUserModelID.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Store {
    pub id: String,
    pub name: String,
}

/// What the machine has to offer: the Start menu shortcuts and the Apps folder.
#[derive(Default)]
pub(crate) struct Known {
    pub links: Vec<Link>,
    pub store: Vec<Store>,
}

/// What starts the app (and what a pin of it holds).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Launch {
    /// A shortcut file: pinned as a copy of it, so its target, arguments and icon stay.
    Lnk(String),
    /// A Store app: started by its app id, as the launcher does.
    Aumid(String),
    Exe { exe: String, args: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Via {
    Relaunch,
    Aumid,
    Shortcut,
    Ancestor,
    Own,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Resolved {
    pub name: String,
    pub launch: Launch,
    /// The exe the app is known by on the bar (lower-case): what a pin's target is compared with, and what the windows of the app
    /// are grouped by.
    pub exe: String,
    pub args: String,
    /// The window's own AppUserModelID, lower-case.
    pub aumid: String,
    /// What the shell is asked for the icon: a shortcut, `shell:AppsFolder\<id>` or an exe.
    pub icon_from: String,
    pub via: Via,
}

pub(crate) fn dir_of(p: &str) -> &str {
    p.rsplit_once('\\').map_or("", |x| x.0)
}

fn file_of(p: &str) -> &str {
    p.rsplit('\\').next().unwrap_or(p)
}

/// "steamwebhelper.exe" -> "Steamwebhelper".
pub(crate) fn stem_title(exe: &str) -> String {
    let f = file_of(exe);
    let f = f.rsplit_once('.').map_or(f, |(a, _)| a);
    f.chars().take(1).flat_map(char::to_uppercase).chain(f.chars().skip(1)).collect()
}

/// A folder that many unrelated programs share (a drive, the Windows folder, Program Files, the user's AppData): sharing it makes
/// two exes neighbours of no one.
fn too_broad(dir: &str) -> bool {
    let d = dir.trim_end_matches('\\').to_lowercase();
    let Some((_, tail)) = d.split_once('\\') else { return true }; // "c:" or ""
    matches!(tail, "windows" | "windows\\system32" | "windows\\syswow64" | "program files" | "program files (x86)" | "programdata" | "users" | "program files\\windowsapps")
        || tail.ends_with("\\appdata\\local")
        || tail.ends_with("\\appdata\\roaming")
        || tail.ends_with("\\appdata\\local\\programs")
        || (tail.starts_with("users\\") && !tail["users\\".len()..].contains('\\'))
}

/// `a` is `b`, or lies under it (whole folder names).
fn under(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.len() > b.len() && a.is_char_boundary(b.len()) && a[..b.len()].eq_ignore_ascii_case(b) && a[b.len()..].starts_with('\\')
}

/// Two exes of one install: one's folder is the other's, or lies under it, and that folder is not one everything shares.
fn same_tree(a: &str, b: &str) -> bool {
    let (da, db) = (dir_of(a), dir_of(b));
    let (short, long) = if da.len() <= db.len() { (da, db) } else { (db, da) };
    under(long, short) && !too_broad(short)
}

/// The processes of the chain that belong to the window's own install: the process itself, then the parents as long as each is
/// of the same tree as the one before it (a parent in Explorer's folder is the shell that started it, not the app).
fn tree(chain: &[Proc]) -> &[Proc] {
    let mut n = chain.len().min(1);
    while n < chain.len() && same_tree(&chain[n - 1].exe, &chain[n].exe) {
        n += 1;
    }
    &chain[..n]
}

fn norm_args(a: &str) -> String {
    a.replace('"', "").split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// How well a shortcut's arguments say it is the one the process was started from: 3 the same, 2 the process has them among its
/// own, 1 the shortcut has none, 0 other arguments.
fn args_score(link: &str, process: Option<&str>) -> u8 {
    let l = norm_args(link);
    match process.map(norm_args) {
        Some(p) if !l.is_empty() && p == l => 3,
        Some(p) if !l.is_empty() && p.contains(&l) => 2,
        _ if l.is_empty() => 1,
        _ => 0,
    }
}

/// The shortcut whose target is `exe`; of several (two browser profiles, two Java apps under one javaw.exe) the one whose arguments
/// match what the process was started with, else the first. A host (javaw.exe runs any Java app) takes no shortcut of other arguments.
fn by_target<'a>(links: &'a [Link], p: &Proc) -> Option<&'a Link> {
    let host = is_host(&p.exe);
    let mut best: Option<(&Link, u8)> = None;
    for l in links.iter().filter(|l| !l.target.is_empty() && l.target == p.exe) {
        let s = args_score(&l.args, p.args.as_deref());
        if best.is_none_or(|b| s > b.1) {
            best = Some((l, s));
        }
    }
    best.filter(|b| !host || b.1 > 0).map(|b| b.0)
}

/// A shortcut to another exe of the same folder or the parent folder (Squirrel's `Update.exe --processStart App.exe` stands in the
/// parent of the `app-1.2.3` folder the running exe lives in). The shortcut that names the exe in its arguments, or is named like it,
/// is the one; any other only when it is the only one near.
// ponytail: a shortcut that is merely near (a "Foo Help" next to foo.exe) is taken when alone; a name or argument rule would need
// a table per vendor
fn near<'a>(links: &'a [Link], p: &Proc) -> Option<&'a Link> {
    let (dir, file) = (dir_of(&p.exe), file_of(&p.exe));
    let stem = file.rsplit_once('.').map_or(file, |x| x.0);
    let parent = dir_of(dir);
    let close: Vec<&Link> = links
        .iter()
        .filter(|l| l.target.ends_with(".exe") && l.target != p.exe)
        .filter(|l| {
            let ld = dir_of(&l.target);
            (ld.eq_ignore_ascii_case(dir) || ld.eq_ignore_ascii_case(parent)) && !too_broad(ld)
        })
        .collect();
    close
        .iter()
        .find(|l| norm_args(&l.args).contains(&file.to_lowercase()))
        .or_else(|| close.iter().find(|l| l.name.to_lowercase().contains(&stem.to_lowercase())))
        .or_else(|| if close.len() == 1 { close.first() } else { None })
        .copied()
}

/// "\"C:\x\app.exe\" --flag" -> ("c:\x\app.exe", "--flag"). None when no exe stands at its start.
pub(crate) fn split_command(cmd: &str) -> Option<(String, String)> {
    let c = cmd.trim();
    let (exe, rest) = if let Some(q) = c.strip_prefix('"') {
        q.split_once('"')?
    } else {
        let low = c.to_lowercase();
        let end = low.match_indices(".exe").map(|(i, _)| i + 4).find(|&e| low[e..].chars().next().is_none_or(char::is_whitespace))?;
        c.split_at(end)
    };
    let exe = exe.trim();
    exe.to_lowercase().ends_with(".exe").then(|| (exe.to_lowercase(), rest.trim().to_string()))
}

/// "path,index" -> the path, when the index is the first icon (the shell is asked for a file's icon, not for the n-th).
fn icon_file(icon: &str) -> Option<String> {
    let (path, idx) = icon.rsplit_once(',').map_or((icon, "0"), |(p, i)| (p, i.trim()));
    let path = path.trim().trim_matches('"');
    (matches!(idx, "0" | "-0") && !path.is_empty()).then(|| path.to_lowercase())
}

/// A product name that says nothing about the app ("Microsoft® Windows® Operating System").
fn generic_product(n: &str) -> bool {
    let l = n.to_lowercase();
    l.trim().is_empty() || l.contains("operating system") || l.starts_with("microsoft") && l.contains("windows")
}

/// Whether the arguments of the window's process decide the answer: an exe that two shortcuts start with different arguments (two
/// browser profiles), or that hosts apps (javaw.exe: the shortcut that is its own is the one with its jar).
fn needs_args(w: &Window, known: &Known) -> bool {
    tree(&w.chain).iter().any(|p| {
        let n = known.links.iter().filter(|l| l.target == p.exe).count();
        n >= 2 || n == 1 && is_host(&p.exe)
    })
}

/// Which app a window stands for. `product` reads an exe's product name ("" = none).
pub(crate) fn resolve(w: &Window, known: &Known, product: &dyn Fn(&str) -> String) -> Resolved {
    let own = w.chain.first().cloned().unwrap_or_default();
    let aumid = w.aumid.to_lowercase();
    let res = |name: String, launch: Launch, exe: &str, args: &str, icon_from: String, via| Resolved { name, launch, exe: exe.to_lowercase(), args: args.to_string(), aumid: aumid.clone(), icon_from, via };
    let from_link = |l: &Link, via| res(l.name.clone(), Launch::Lnk(l.path.clone()), &l.target, &l.args, l.path.clone(), via);

    // a. the window's own word
    if let Some(r) = &w.relaunch
        && let Some((exe, args)) = split_command(&r.command)
    {
        let name = if r.name.is_empty() { stem_title(&exe) } else { r.name.clone() };
        let icon = icon_file(&r.icon).unwrap_or_else(|| exe.clone());
        return res(name, Launch::Exe { exe: exe.clone(), args: args.clone() }, &exe, &args, icon, Via::Relaunch);
    }
    let id = if w.aumid.is_empty() { &w.pkg_aumid } else { &w.aumid };
    if !id.is_empty() {
        if let Some(l) = known.links.iter().find(|l| l.aumid.eq_ignore_ascii_case(id)) {
            // a shortcut with no exe of its own (a Store app's) is started by its id
            let r = from_link(l, Via::Aumid);
            return if l.target.is_empty() { Resolved { launch: Launch::Aumid(id.clone()), exe: own.exe.clone(), ..r } } else { r };
        }
        if let Some(s) = known.store.iter().find(|s| s.id.eq_ignore_ascii_case(id)) {
            return res(s.name.clone(), Launch::Aumid(s.id.clone()), &own.exe, "", format!(r"shell:AppsFolder\{}", s.id), Via::Aumid);
        }
    }

    // b. a Start menu shortcut of the app
    let chain = tree(&w.chain);
    if let Some(l) = chain.iter().find_map(|p| by_target(&known.links, p)).or_else(|| chain.iter().find_map(|p| near(&known.links, p))) {
        return from_link(l, Via::Shortcut);
    }
    // c. the ancestor itself
    if let Some(top) = chain.last().filter(|_| chain.len() > 1) {
        let n = product(&top.exe);
        let name = if generic_product(&n) { stem_title(&top.exe) } else { n };
        return res(name, Launch::Exe { exe: top.exe.clone(), args: String::new() }, &top.exe, "", top.exe.clone(), Via::Ancestor);
    }
    // d. the window's exe
    let args = own.args.clone().unwrap_or_default();
    res(stem_title(&own.exe), Launch::Exe { exe: own.exe.clone(), args: args.clone() }, &own.exe, &args, own.exe.clone(), Via::Own)
}

impl Resolved {
    /// What "Open" hands to the shell: the shortcut, `shell:AppsFolder\<id>`, or the exe (its arguments are the shell's business).
    pub(crate) fn open_target(&self) -> String {
        match &self.launch {
            Launch::Lnk(p) => p.clone(),
            Launch::Aumid(id) => format!(r"shell:AppsFolder\{id}"),
            Launch::Exe { exe, .. } => exe.clone(),
        }
    }

    /// What the windows of one app are grouped by (the window's own AppUserModelID tells two web apps of one browser apart).
    pub(crate) fn group(&self) -> String {
        format!("{}|{}", self.exe, self.aumid)
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the reading

fn prop_text(ps: &windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore, pid: u32) -> String {
    use windows::{Win32::{Foundation::PROPERTYKEY, System::Com::{CoTaskMemFree, StructuredStorage::PropVariantToStringAlloc}}, core::GUID};
    let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid };
    // SAFETY: the string is allocated by the call, copied and freed here.
    unsafe {
        let Ok(v) = ps.GetValue(&key) else { return String::new() };
        let Ok(p) = PropVariantToStringAlloc(&v) else { return String::new() };
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// A resource string ("@C:\x\app.dll,-101") loaded, or the text itself.
unsafe fn load_text(s: &str) -> String {
    if !s.starts_with('@') {
        return s.to_string();
    }
    let mut b = [0u16; 260];
    if windows_sys::Win32::UI::Shell::SHLoadIndirectString(wide(s).as_ptr(), b.as_mut_ptr(), b.len() as u32, null_mut()) >= 0 { wstr_of(&b) } else { String::new() }
}

/// The relaunch properties of a window (None when it sets no command).
unsafe fn relaunch_of(h: HWND) -> Option<Relaunch> {
    use windows::Win32::{Foundation::HWND as WHWND, UI::Shell::PropertiesSystem::SHGetPropertyStoreForWindow};
    let ps = SHGetPropertyStoreForWindow::<windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore>(WHWND(h)).ok()?;
    let command = expand_env(&prop_text(&ps, 2)); // RelaunchCommand
    // an app that sets no command (or one that is not a file here) leaves the question to the rules below
    let (exe, _) = split_command(&command)?;
    std::path::Path::new(&exe).is_file().then(|| Relaunch { command, icon: expand_env(&prop_text(&ps, 3)), name: load_text(&prop_text(&ps, 4)) })
}

/// The package a process runs in, as an AppUserModelID ("" for a plain process).
unsafe fn package_aumid(pid: u32) -> String {
    use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    let p = OpenProcess(0x1000, 0, pid);
    if p.is_null() {
        return String::new();
    }
    let (mut b, mut n) = ([0u16; 130], 130u32);
    let rc = GetApplicationUserModelId(p, &mut n, b.as_mut_ptr());
    CloseHandle(p);
    if rc == 0 { wstr_of(&b) } else { String::new() }
}

thread_local! {
    static SNAP: RefCell<(u64, HashMap<u32, u32>)> = RefCell::new((0, HashMap::new())); // when, pid -> parent pid
}

/// The parent of a process, from a snapshot of all of them kept for a second or two.
unsafe fn parent_of(pid: u32) -> Option<u32> {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    let now = now_ms();
    if SNAP.with_borrow(|s| now.saturating_sub(s.0) > 1500 || !s.1.contains_key(&pid)) {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if s == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut m = HashMap::new();
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(s, &mut e) != 0;
        while ok {
            m.insert(e.th32ProcessID, e.th32ParentProcessID);
            ok = Process32NextW(s, &mut e) != 0;
        }
        CloseHandle(s);
        SNAP.set((now, m));
    }
    SNAP.with_borrow(|s| s.1.get(&pid).copied())
}

unsafe fn created(pid: u32) -> Option<u64> {
    use windows_sys::Win32::System::Threading::GetProcessTimes;
    let p = OpenProcess(0x1000, 0, pid);
    if p.is_null() {
        return None;
    }
    let (mut c, mut x, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = zeroed();
    let ok = GetProcessTimes(p, &mut c, &mut x, &mut k, &mut u) != 0;
    CloseHandle(p);
    ok.then(|| (u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime))
}

fn exe_of_pid(pid: u32) -> Option<String> {
    use windows_sys::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;
    // SAFETY: a query into a local buffer; a failure leaves the length untouched and is not read.
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let (mut b, mut n) = ([0u16; 520], 520u32);
        let ok = QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n) != 0;
        CloseHandle(p);
        (ok && n as usize <= b.len()).then(|| String::from_utf16_lossy(&b[..n as usize]).to_lowercase())
    }
}

/// The window's process and its parents (at most eight): a parent that is gone and whose number someone else has now (it started
/// after its child) ends the chain.
unsafe fn chain_of(pid: u32) -> Vec<Proc> {
    let mut v = Vec::new();
    let (mut cur, mut born) = (pid, created(pid));
    while v.len() < 8 {
        let Some(exe) = exe_of_pid(cur) else { break };
        v.push(Proc { exe, args: None });
        let Some(parent) = parent_of(cur).filter(|&p| p != 0 && p != cur) else { break };
        let (pb, cb) = (created(parent), born);
        if pb.is_none() || cb.is_none() || pb > cb {
            break;
        }
        (cur, born) = (parent, pb);
    }
    v
}

/// What a process was started with, read from its memory: only when it matters (see [`needs_args`]) or for a pin, so that nothing
/// (an anti-cheat, an EDR) sees the bar reading every process.
fn args_of_pid(pid: u32) -> Option<String> {
    winrust_common::proc::cmdline(pid).map(|c| args_of_cmdline(&c))
}

/// An exe's product name from its version resource ("Steam"), "" if it has none.
fn product_of(exe: &str) -> String {
    notify::version_string(exe, "ProductName").unwrap_or_default()
}

/// A Start menu shortcut read: its target, arguments and AppUserModelID.
unsafe fn read_link(path: &str, name: &str) -> Link {
    let w = wide(path);
    Link { path: path.to_string(), name: name.to_string(), target: lnk_target(&w), args: lnk_args(&w), aumid: lnk_aumid(&w) }
}

/// The shortcuts of the Start menu and the Apps folder entries, read from what `apps::load` listed.
pub(crate) unsafe fn read_known() -> Known {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); // a thread of its own
    let mut k = Known::default();
    for a in apps::all() {
        let path = wstr_of(&a.path);
        if let Some(id) = path.strip_prefix(r"shell:AppsFolder\") {
            k.store.push(Store { id: id.to_string(), name: a.name });
        } else if path.to_lowercase().ends_with(".lnk") {
            k.links.push(read_link(&path, &a.name));
        }
    }
    // the Apps folder also lists what the Start menu has shortcuts for; the ones that carry an id answer to it, the rest are
    // plain apps found already
    for (name, id) in apps::apps_folder() {
        if !k.store.iter().any(|s| s.id.eq_ignore_ascii_case(&id)) && (id.contains('!') || id.contains('.') && !id.contains('\\')) {
            k.store.push(Store { id, name });
        }
    }
    k
}

static KNOWN: Mutex<Option<(u32, u64, Arc<Known>)>> = Mutex::new(None); // the app list's generation it was read at, when, what
static READING: AtomicBool = AtomicBool::new(false);

/// What the machine has: read on a thread of its own once the app list is there, and again (at most once a minute) when the list
/// changed. Until the first reading is done: `None`.
fn known() -> Option<Arc<Known>> {
    let (gen_, now) = (apps::GEN.load(Relaxed), unsafe { now_ms() });
    let cur = KNOWN.lock().unwrap().clone();
    let stale = cur.as_ref().is_none_or(|c| c.0 != gen_ && now.saturating_sub(c.1) > 60_000);
    if stale && gen_ > 0 && !READING.swap(true, Relaxed) {
        thread::spawn(move || {
            // SAFETY: COM is initialised for this thread alone.
            let k = unsafe { read_known() };
            *KNOWN.lock().unwrap() = Some((gen_, unsafe { now_ms() }, Arc::new(k)));
            READING.store(false, Relaxed);
        });
    }
    cur.map(|c| c.2)
}

/// The same, read on this thread (the live test).
#[cfg(test)]
pub(crate) unsafe fn known_now() -> Arc<Known> {
    let k = Arc::new(read_known());
    *KNOWN.lock().unwrap() = Some((apps::GEN.load(Relaxed), now_ms(), k.clone()));
    k
}

/// What is read of a window; `with_args` also reads what its process was started with.
pub(crate) unsafe fn window_facts(h: HWND, aumid: &str, with_args: bool) -> Window {
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    let mut chain = chain_of(pid);
    if let (true, Some(own)) = (with_args, chain.first_mut()) {
        own.args = args_of_pid(pid);
    }
    Window { chain, aumid: aumid.to_string(), relaunch: relaunch_of(h), pkg_aumid: package_aumid(pid) }
}

/// The app of window `h` read afresh, with the arguments of its process: for pinning it (the pin keeps them).
pub(crate) unsafe fn fresh(h: HWND) -> Rc<Resolved> {
    let k = known();
    let empty = Known::default();
    Rc::new(resolve(&window_facts(h, &win_aumid(h), true), k.as_deref().unwrap_or(&empty), &product_of))
}

/// What was answered for a window: its process, when, how many times it was asked, the answer.
type Seen = (u32, u64, u8, Rc<Resolved>);

thread_local! {
    // by hwnd, on the same cadence as the AppUserModelID in refresh.rs
    static SEEN: RefCell<HashMap<usize, Seen>> = RefCell::new(HashMap::new());
}

/// The app of window `h` (`aumid` is its AppUserModelID, which the caller has at hand). Kept for a while like the rest of what is read
/// of a window; before the shortcuts are known the answer is asked again soon.
pub(crate) unsafe fn of(h: HWND, aumid: &str) -> Rc<Resolved> {
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    let now = now_ms();
    if let Some(r) = SEEN.with_borrow(|m| m.get(&(h as usize)).filter(|e| e.0 == pid && now.saturating_sub(e.1) < meta_ttl(e.2)).map(|e| e.3.clone())) {
        return r;
    }
    let k = known();
    let empty = Known::default();
    let mut f = window_facts(h, aumid, false);
    if k.as_deref().is_some_and(|k| needs_args(&f, k)) && !f.chain.is_empty() {
        f.chain[0].args = args_of_pid(pid);
    }
    let r = Rc::new(resolve(&f, k.as_deref().unwrap_or(&empty), &product_of));
    SEEN.with_borrow_mut(|m| {
        let reads = m.get(&(h as usize)).filter(|e| e.0 == pid).map_or(0, |e| e.2.saturating_add(1));
        if m.len() > 512 {
            m.clear(); // closed windows never leave on their own
        }
        // no shortcuts yet: look again in a moment (the stamp is set back so it is stale after 0.5 s)
        let when = if k.is_some() { now } else { now.saturating_sub(meta_ttl(reads).saturating_sub(500)) };
        m.insert(h as usize, (pid, when, reads, r.clone()));
    });
    r
}

// ---------------------------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn p(exe: &str, args: Option<&str>) -> Proc {
        Proc { exe: exe.to_string(), args: args.map(str::to_string) }
    }
    fn link(name: &str, target: &str, args: &str) -> Link {
        Link { path: format!(r"c:\sm\{name}.lnk"), name: name.to_string(), target: target.to_string(), args: args.to_string(), aumid: String::new() }
    }
    fn win(chain: Vec<Proc>) -> Window {
        Window { chain, ..Window::default() }
    }
    fn product(exe: &str) -> String {
        match file_of(exe) {
            "steam.exe" => "Steam".into(),
            "spotify.exe" => "Spotify".into(),
            "notepad.exe" => "Microsoft® Windows® Operating System".into(),
            _ => String::new(),
        }
    }
    fn known(links: Vec<Link>) -> Known {
        Known { links, store: vec![] }
    }
    const STEAM: &str = r"c:\program files (x86)\steam\steam.exe";
    const HELPER: &str = r"c:\program files (x86)\steam\bin\cef\cef.win7x64\steamwebhelper.exe";

    #[test]
    fn the_window_of_steams_helper_is_steam() {
        let k = known(vec![link("Steam", STEAM, ""), link("Notepad", r"c:\windows\system32\notepad.exe", "")]);
        let w = win(vec![p(HELPER, Some("--type=renderer")), p(STEAM, None), p(r"c:\windows\explorer.exe", None)]);
        let r = resolve(&w, &k, &product);
        assert_eq!((r.name.as_str(), r.via, r.exe.as_str()), ("Steam", Via::Shortcut, STEAM));
        assert_eq!(r.launch, Launch::Lnk(r"c:\sm\Steam.lnk".into()));
        // the helper's own windows and Steam's own are one group
        let own = resolve(&win(vec![p(STEAM, None)]), &k, &product);
        assert_eq!(r.group(), own.group());
    }

    #[test]
    fn a_squirrel_app_takes_the_shortcut_to_its_updater_with_the_arguments() {
        let (up, app) = (r"c:\users\a\appdata\local\discord\update.exe", r"c:\users\a\appdata\local\discord\app-1.0.9002\discord.exe");
        // the shell started the exe, nothing of the install is above it: found by the folder next to it
        let k = known(vec![link("Discord", up, "--processStart Discord.exe"), link("Other", r"c:\users\a\appdata\local\other\update.exe", "--processStart Other.exe")]);
        let r = resolve(&win(vec![p(app, None), p(r"c:\windows\explorer.exe", None)]), &k, &product);
        assert_eq!((r.name.as_str(), r.via, r.exe.as_str(), r.args.as_str()), ("Discord", Via::Shortcut, up, "--processStart Discord.exe"));
        // with the updater as the parent it is the ancestor's shortcut
        let r = resolve(&win(vec![p(app, None), p(up, None)]), &k, &product);
        assert_eq!((r.name.as_str(), r.via), ("Discord", Via::Shortcut));
        // a shortcut next to it that is not its own (another app's updater, named another exe) is no one's
        let k = known(vec![link("Other", r"c:\users\a\appdata\local\discord\update.exe", "--processStart Other.exe"), link("Help", r"c:\users\a\appdata\local\discord\help.exe", "")]);
        assert_eq!(resolve(&win(vec![p(app, None)]), &k, &product).via, Via::Own, "two near ones and none its own");
    }

    #[test]
    fn a_plain_app_is_itself_and_a_shortcut_to_it_names_it() {
        let exe = r"c:\program files\spotify\spotify.exe";
        let r = resolve(&win(vec![p(exe, None)]), &known(vec![]), &product);
        assert_eq!((r.name.as_str(), r.via, r.exe.as_str(), r.launch.clone()), ("Spotify", Via::Own, exe, Launch::Exe { exe: exe.into(), args: String::new() }));
        let r = resolve(&win(vec![p(exe, None)]), &known(vec![link("Spotify Premium", exe, "")]), &product);
        assert_eq!((r.name.as_str(), r.via), ("Spotify Premium", Via::Shortcut));
        // the arguments the process has are kept when there is no shortcut
        let r = resolve(&win(vec![p(exe, Some("--profile x"))]), &known(vec![]), &product);
        assert_eq!(r.launch, Launch::Exe { exe: exe.into(), args: "--profile x".into() });
    }

    #[test]
    fn a_window_that_says_how_to_relaunch_is_believed() {
        let mut w = win(vec![p(r"c:\x\helper.exe", None)]);
        w.relaunch = Some(Relaunch { command: "\"C:\\X\\Real App.exe\" --room 4".into(), name: "Real".into(), icon: r"C:\X\real.ico,0".into() });
        let r = resolve(&w, &known(vec![link("Helper", r"c:\x\helper.exe", "")]), &product);
        assert_eq!((r.name.as_str(), r.via, r.exe.as_str(), r.args.as_str(), r.icon_from.as_str()), ("Real", Via::Relaunch, r"c:\x\real app.exe", "--room 4", r"c:\x\real.ico"));
        assert_eq!(r.launch, Launch::Exe { exe: r"c:\x\real app.exe".into(), args: "--room 4".into() });
        // without a display name: the exe's; an icon of another index is not asked for
        w.relaunch = Some(Relaunch { command: r"c:\x\real.exe".into(), name: String::new(), icon: r"c:\x\real.dll,3".into() });
        let r = resolve(&w, &known(vec![]), &product);
        assert_eq!((r.name.as_str(), r.icon_from.as_str()), ("Real", r"c:\x\real.exe"));
        // a command that is no exe is not one
        w.relaunch = Some(Relaunch { command: "cmd /c start x".into(), ..Relaunch::default() });
        assert_eq!(resolve(&w, &known(vec![]), &product).via, Via::Own);
    }

    #[test]
    fn the_app_id_finds_the_shortcut_that_carries_it_or_the_store_app() {
        let mut l = link("Chat", r"c:\x\chat\update.exe", "--processStart chat.exe");
        l.aumid = "com.squirrel.Chat.Chat".into();
        let k = Known { links: vec![link("Z", r"c:\z.exe", ""), l], store: vec![Store { id: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(), name: "Calculator".into() }] };
        let mut w = win(vec![p(r"c:\x\chat\app-1\chat.exe", None)]);
        w.aumid = "com.squirrel.chat.chat".into();
        let r = resolve(&w, &k, &product);
        assert_eq!((r.name.as_str(), r.via, r.args.as_str()), ("Chat", Via::Aumid, "--processStart chat.exe"));
        // a Store app in the frame host: by its id, the window's exe stays for the bar's own matching
        let mut w = win(vec![p(r"c:\windows\system32\applicationframehost.exe", None)]);
        w.aumid = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into();
        let r = resolve(&w, &k, &product);
        assert_eq!((r.name.as_str(), r.via, r.launch.clone()), ("Calculator", Via::Aumid, Launch::Aumid("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into())));
        assert_eq!(r.icon_from, r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App");
        // a packaged process: the package's id
        let mut w = win(vec![p(r"c:\program files\windowsapps\claude_1_x64__abc\app\claude.exe", None)]);
        w.pkg_aumid = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into();
        assert_eq!(resolve(&w, &k, &product).via, Via::Aumid);
        // an id nobody knows leaves it to the rules below
        w.pkg_aumid = "Nobody!App".into();
        assert_eq!(resolve(&w, &k, &product).via, Via::Own);
    }

    #[test]
    fn two_shortcuts_to_one_exe_go_by_the_arguments_of_the_process() {
        let chrome = r"c:\program files\chrome\chrome.exe";
        let k = known(vec![link("Chrome", chrome, ""), link("Chrome Work", chrome, "--profile-directory=\"Profile 2\""), link("Chrome Play", chrome, "--profile-directory=Profile 3")]);
        let name = |args: Option<&str>| resolve(&win(vec![p(chrome, args)]), &k, &product).name;
        assert_eq!(name(Some("--profile-directory=\"Profile 2\" --flag")), "Chrome Work");
        assert_eq!(name(Some("--profile-directory=Profile 3")), "Chrome Play");
        assert_eq!(name(Some("")), "Chrome", "no arguments: the plain one");
        assert_eq!(name(None), "Chrome", "unknown: the first");
        // a host takes only a shortcut that is its own: a Java app does not become another Java app
        let java = r"c:\program files\java\bin\javaw.exe";
        let k = known(vec![link("App A", java, "-jar c:\\a\\a.jar"), link("App B", java, "-jar \"c:\\b\\b.jar\"")]);
        let r = |args: Option<&str>| resolve(&win(vec![p(java, args)]), &k, &product);
        assert_eq!(r(Some("-jar c:\\b\\b.jar")).name, "App B");
        assert_eq!(r(Some("-jar c:\\c\\c.jar")).via, Via::Own);
        assert_eq!(r(Some("-jar c:\\c\\c.jar")).name, "Javaw");
    }

    #[test]
    fn the_arguments_of_a_process_are_read_only_when_they_decide() {
        let chrome = r"c:\program files\chrome\chrome.exe";
        let two = known(vec![link("Chrome", chrome, ""), link("Chrome Work", chrome, "--profile-directory=Work")]);
        let one = known(vec![link("Chrome", chrome, "")]);
        let w = win(vec![p(chrome, None)]);
        assert!(needs_args(&w, &two), "two shortcuts to one exe");
        assert!(!needs_args(&w, &one) && !needs_args(&w, &known(vec![])), "one or none: nothing to tell apart");
        let java = r"c:\program files\java\bin\javaw.exe";
        assert!(needs_args(&win(vec![p(java, None)]), &known(vec![link("App", java, "-jar a.jar")])), "a host's shortcut is its own by its arguments");
        assert!(!needs_args(&win(vec![p(java, None)]), &known(vec![])));
    }

    #[test]
    fn no_shortcut_leaves_the_ancestor_named_by_its_product() {
        let r = resolve(&win(vec![p(HELPER, None), p(STEAM, None), p(r"c:\windows\explorer.exe", None)]), &known(vec![]), &product);
        assert_eq!((r.name.as_str(), r.via, r.exe.as_str()), ("Steam", Via::Ancestor, STEAM));
        assert_eq!(r.launch, Launch::Exe { exe: STEAM.into(), args: String::new() });
        // a product that says nothing ("Microsoft Windows") gives the file's name
        let r = resolve(&win(vec![p(r"c:\apps\foo\bin\x.exe", None), p(r"c:\apps\foo\notepad.exe", None)]), &known(vec![]), &product);
        assert_eq!(r.name, "Notepad");
    }

    #[test]
    fn the_shell_and_shared_folders_are_not_an_install() {
        let k = known(vec![link("Calculator", r"c:\windows\system32\calc.exe", ""), link("Explorer", r"c:\windows\explorer.exe", "")]);
        // notepad started from Explorer: it stays notepad, not the shell, and not its neighbour in system32
        let w = win(vec![p(r"c:\windows\system32\notepad.exe", None), p(r"c:\windows\explorer.exe", None)]);
        let r = resolve(&w, &k, &product);
        assert_eq!((r.name.as_str(), r.via), ("Notepad", Via::Own));
        assert!(!same_tree(r"c:\windows\system32\a.exe", r"c:\windows\explorer.exe"));
        assert!(same_tree(HELPER, STEAM) && same_tree(STEAM, HELPER));
        assert!(!same_tree(r"c:\program files\a\a.exe", r"c:\program files\b\b.exe"));
        assert!(too_broad(r"c:\users\ann\appdata\local") && too_broad(r"c:\") && too_broad(r"c:\users\ann") && !too_broad(r"c:\users\ann\appdata\local\discord"));
    }

    #[test]
    fn commands_and_icons_are_taken_apart() {
        assert_eq!(split_command(r#""C:\A B\x.exe" -a "b c""#), Some((r"c:\a b\x.exe".into(), r#"-a "b c""#.into())));
        assert_eq!(split_command(r"C:\A B\x.exe -a"), Some((r"c:\a b\x.exe".into(), "-a".into())));
        assert_eq!(split_command("rundll32 x"), None);
        assert_eq!(icon_file(r"C:\a.ico"), Some(r"c:\a.ico".into()));
        assert_eq!(icon_file(r"c:\a.dll,0"), Some(r"c:\a.dll".into()));
        assert_eq!(icon_file(r"c:\a.dll,-12"), None);
    }

    /// Read-only: every top-level window of this machine, with the app it resolves to.
    #[test]
    #[ignore = "reads this machine's windows"]
    fn live_every_window_and_its_app() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            apps::load();
            let k = known_now();
            println!("{} start menu shortcuts, {} store apps", k.links.len(), k.store.len());
            let mut wins: Vec<HWND> = Vec::new();
            EnumWindows(Some(collect), &mut wins as *mut _ as LPARAM);
            let mut lines = Vec::new();
            for w in wins {
                let aumid = win_aumid(w);
                let f = window_facts(w, &aumid, true);
                let r = resolve(&f, &k, &product_of);
                let own = f.chain.first().map(|c| c.exe.as_str()).unwrap_or("?");
                let parents: Vec<&str> = f.chain.iter().skip(1).map(|c| file_of(&c.exe)).collect();
                let how = match &r.launch {
                    Launch::Lnk(p) => format!("lnk {p}"),
                    Launch::Aumid(i) => format!("aumid {i}"),
                    Launch::Exe { exe, args } => format!("exe {exe} args [{args}]"),
                };
                lines.push(format!("{own} (parents {parents:?}; aumid {aumid:?}; relaunch {}) -> {:?} | {:?} | {how} | target {} args [{}]", f.relaunch.is_some(), r.name, r.via, r.exe, r.args));
            }
            lines.sort();
            for l in &lines {
                println!("{l}");
            }
        }
    }
}
