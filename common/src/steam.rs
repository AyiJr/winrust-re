//! Discover locally installed Steam games without starting Steam or reading file contents.
use std::{collections::HashSet, fs, path::{Path, PathBuf}};

/// An installed Steam game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub appid: u32,
    pub name: String,
    /// The game's folder: <library>\steamapps\common\<installdir>.
    pub dir: PathBuf,
    /// Bytes on disk as Steam records them (0 when unknown).
    pub size: u64,
    /// Unix seconds of the last play or update (0 when unknown).
    pub last_played: u64,
    /// An existing Steam cache image, or a likely game executable.
    pub icon: Option<PathBuf>,
    /// The game's likely main program ([`main_exe`], a guess), found where the games are read, so no one else walks the disk for it.
    pub exe: Option<PathBuf>,
}

#[derive(Debug)]
pub(crate) enum Value { Text(String), Block(Vec<(String, Value)>) }

// Iterative block parsing limits nesting by available memory rather than the call stack.
pub(crate) fn parse(input: &str) -> Vec<(String, Value)> {
    let mut chars = input.trim_start_matches('\u{feff}').chars().peekable();
    let mut tokens = Vec::new();
    while let Some(c) = chars.next() {
        if c.is_whitespace() { continue; }
        if c == '/' && chars.peek() == Some(&'/') {
            for ch in chars.by_ref() { if ch == '\n' { break; } }
            continue;
        }
        if c == '{' || c == '}' { tokens.push(c.to_string()); continue; }
        let mut t = String::new();
        if c == '"' {
            while let Some(ch) = chars.next() {
                if ch == '"' { break; }
                if ch == '\\' {
                    match chars.next() {
                        Some('\\') => t.push('\\'), Some('"') => t.push('"'),
                        Some('n') => t.push('\n'), Some('t') => t.push('\t'),
                        Some(other) => { t.push('\\'); t.push(other); }, None => t.push('\\'),
                    }
                } else { t.push(ch); }
            }
        } else {
            t.push(c);
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() || ch == '{' || ch == '}' { break; }
                t.push(ch); chars.next();
            }
        }
        // Mark strings separately so quoted braces remain ordinary values.
        tokens.push(format!("s{t}"));
    }
    type Frame = (Option<String>, Vec<(String, Value)>);
    let mut stack: Vec<Frame> = vec![(None, Vec::new())];
    let mut key: Option<String> = None;
    for token in tokens {
        match token.as_str() {
            "{" => { if let Some(k) = key.take() { stack.push((Some(k), Vec::new())); } },
            "}" => {
                key = None;
                if stack.len() > 1 && let Some((Some(k), v)) = stack.pop() && let Some(parent) = stack.last_mut() {
                    parent.1.push((k, Value::Block(v)));
                }
            },
            _ => {
                let t = token[1..].to_string();
                if let Some(k) = key.take() { if let Some(parent) = stack.last_mut() { parent.1.push((k, Value::Text(t))); } }
                else { key = Some(t); }
            },
        }
    }
    while stack.len() > 1 {
        if let Some((Some(k), v)) = stack.pop() && let Some(parent) = stack.last_mut() { parent.1.push((k, Value::Block(v))); }
    }
    stack.pop().map_or_else(Vec::new, |(_, v)| v)
}
fn field<'a>(v: &'a [(String, Value)], name: &str) -> Option<&'a Value> {
    v.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v)
}
fn text<'a>(v: &'a [(String, Value)], name: &str) -> Option<&'a str> {
    match field(v, name)? { Value::Text(s) => Some(s), Value::Block(_) => None }
}
fn block<'a>(v: &'a [(String, Value)], name: &str) -> Option<&'a [(String, Value)]> {
    match field(v, name)? { Value::Block(b) => Some(b), Value::Text(_) => None }
}
// Steam's files are a few KB; a hostile or damaged one is cut at 8 MB instead of read whole.
fn read(path: &Path) -> Vec<(String, Value)> {
    use std::io::Read;
    let mut bytes = Vec::new();
    if fs::File::open(path).and_then(|f| f.take(8 << 20).read_to_end(&mut bytes)).is_err() && bytes.is_empty() { return Vec::new(); }
    parse(&String::from_utf8_lossy(&bytes))
}

/// Steam's registered folder, if it exists.
pub fn root() -> Option<PathBuf> {
    [(r"HKCU\Software\Valve\Steam", "SteamPath"), (r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath")]
        .iter().filter_map(|(key, name)| crate::reg::get_text(key, name)).map(|s| PathBuf::from(s.replace('/', "\\"))).find(|p| p.is_dir())
}
/// Existing library folders, including the root, without case-insensitive duplicates.
pub fn libraries(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |p: PathBuf| {
        let key = p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
        if p.is_dir() && seen.insert(key) { out.push(p); }
    };
    add(root.to_path_buf());
    let doc = read(&root.join("steamapps").join("libraryfolders.vdf"));
    if let Some(folders) = block(&doc, "libraryfolders") {
        for (key, value) in folders {
            if key.parse::<u32>().is_err() { continue; }
            let path = match value { Value::Text(s) => Some(s.as_str()), Value::Block(v) => text(v, "path") };
            if let Some(p) = path { add(PathBuf::from(p)); }
        }
    }
    out
}
/// Installed games from the registered Steam root.
pub fn games() -> Vec<Game> { root().map_or_else(Vec::new, |r| games_in(&r)) }
/// Installed games from all libraries belonging to this root.
pub fn games_in(root: &Path) -> Vec<Game> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for library in libraries(root) {
        let apps = library.join("steamapps");
        let Ok(entries) = fs::read_dir(&apps) else { continue };
        let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let Some(filename) = path.file_name().and_then(|s| s.to_str()) else { continue };
            let lower = filename.to_ascii_lowercase();
            let Some(id) = lower.strip_prefix("appmanifest_").and_then(|s| s.strip_suffix(".acf")).and_then(|s| s.parse::<u32>().ok()) else { continue };
            let doc = read(&path);
            let Some(state) = block(&doc, "AppState") else { continue };
            let Some(appid) = text(state, "appid").and_then(|s| s.parse::<u32>().ok()).filter(|&n| n == id) else { continue };
            let Some(name) = text(state, "name") else { continue };
            let Some(installdir) = text(state, "installdir") else { continue };
            if text(state, "StateFlags").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0) & 4 == 0 || tool(appid, name) { continue; }
            // installdir is a folder name; an absolute or `..` value is not ours to follow.
            if name.trim().is_empty() || !Path::new(installdir).components().all(|c| matches!(c, std::path::Component::Normal(_))) { continue; }
            let dir = apps.join("common").join(installdir);
            if !dir.is_dir() || !seen.insert(appid) { continue; }
            let number = |key| text(state, key).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            let played = number("LastPlayed");
            out.push(Game { appid, name: name.to_string(), icon: icon(root, appid, &dir), exe: main_exe(&dir), dir, size: number("SizeOnDisk"), last_played: if played == 0 { number("LastUpdated") } else { played } });
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.appid.cmp(&b.appid)));
    out
}
// Known redistributables/runtimes and name prefixes exclude tools that Steam exposes as apps.
fn tool(id: u32, name: &str) -> bool {
    [228980, 1070560, 1391110, 1628350, 1493710, 2180100].contains(&id)
        || ["proton ", "steam linux runtime", "steamworks common redistributables", "steamworks sdk redist"].iter().any(|p| name.to_lowercase().starts_with(p))
}
// Newer Steam keeps `<appid>\<40 hex>.jpg` (the client icon) next to library_600x900.jpg and the like, and
// older/other pictures one folder deeper in hash-named folders; older Steam used flat `<appid>_icon.jpg`.
fn picture_rank(file: &str) -> Option<u8> {
    let lower = file.to_lowercase();
    let (stem, ext) = lower.rsplit_once('.')?;
    if ext != "jpg" && ext != "png" { return None; }
    if stem.len() == 40 && stem.bytes().all(|b| b.is_ascii_hexdigit()) { return Some(0); }
    if ["hero", "logo", "blur", "marker"].iter().any(|s| stem.contains(s)) { return None; }
    if stem.contains("icon") { Some(1) } else if stem.contains("600x900") || stem.contains("capsule") { Some(2) } else if stem.contains("header") { Some(3) } else { None }
}
fn icon(root: &Path, id: u32, dir: &Path) -> Option<PathBuf> {
    let cache = root.join("appcache").join("librarycache");
    let mut found: Vec<(u8, u8, PathBuf)> = Vec::new();
    let mut scan = |folder: &Path, depth: u8| {
        for e in fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_file = e.metadata().is_ok_and(|m| m.is_file() && m.len() > 0);
            if is_file && let Some(rank) = picture_rank(&name) { found.push((depth, rank, e.path())); }
        }
    };
    let sub = cache.join(id.to_string());
    scan(&sub, 0);
    for e in fs::read_dir(&sub).into_iter().flatten().flatten() {
        if e.metadata().is_ok_and(|m| m.is_dir()) { scan(&e.path(), 1); }
    }
    // The folder's own pictures first (icon, poster, header), then the deeper ones.
    found.sort();
    if let Some((_, _, p)) = found.into_iter().next() { return Some(p); }
    for suffix in ["icon.jpg", "library_600x900.jpg", "header.jpg"] {
        let p = cache.join(format!("{id}_{suffix}")); if p.is_file() { return Some(p); }
    }
    main_exe(dir)
}
/// The game's likely main program: the largest .exe in its folder, up to three folders down (Unreal keeps it in
/// `Binaries\Win64`, Valve's in `game\bin\win64`), that is not a crash reporter, an installer, an anti-cheat stub or in a folder of
/// redistributables. (A guess: Steam does not record it; it only picks a picture and a pin's fallback target.)
pub fn main_exe(dir: &Path) -> Option<PathBuf> {
    const JUNK: [&str; 15] = ["vconsole", "unins", "crash", "unitycrashhandler", "vc_redist", "vcredist", "dxsetup", "bssndrpt", "bugsplat", "dotnet", "ndp", "dxwebsetup", "easyanticheat", "eac", "launcher_helper"];
    const SKIP_DIRS: [&str; 7] = ["redist", "installer", "easyanticheat", "battleye", "directx", "thirdparty", "__installer"];
    fn walk(dir: &Path, depth: u8, best: &mut Option<(u64, PathBuf)>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            let name = e.file_name().to_string_lossy().to_lowercase();
            if m.is_dir() {
                if depth < 3 && !SKIP_DIRS.iter().any(|s| name.contains(s)) { walk(&e.path(), depth + 1, best); }
            } else if m.is_file() && name.ends_with(".exe") && !JUNK.iter().any(|s| name.starts_with(s)) && best.as_ref().is_none_or(|b| m.len() > b.0) {
                *best = Some((m.len(), e.path()));
            }
        }
    }
    let mut best = None;
    walk(dir, 0, &mut best);
    best.map(|(_, p)| p)
}
/// The folders of a path, in lower case, whatever the separators (`C:\A/b\\c` is `c:`, `a`, `b`, `c`).
fn parts(s: &str) -> Vec<String> {
    s.split(['\\', '/']).filter(|p| !p.is_empty()).map(str::to_lowercase).collect()
}
/// The game whose folder holds `path` (an exe of a running window): the folders of the game's are the first folders of the path,
/// compared one by one, in any case. Of nested install folders the deepest wins. `Game` does not hold `Game 2\a.exe`, and a folder
/// itself holds nothing of its own name.
pub fn owner<'a>(games: &'a [Game], path: &str) -> Option<&'a Game> {
    let p = parts(path);
    games
        .iter()
        .filter_map(|g| {
            let d = parts(&g.dir.to_string_lossy());
            (!d.is_empty() && p.len() > d.len() && p[..d.len()] == d[..]).then_some((d.len(), g))
        })
        .max_by_key(|(n, _)| *n)
        .map(|(_, g)| g)
}
/// Steam's launch URI.
pub fn run_uri(appid: u32) -> String { format!("steam://rungameid/{appid}") }
/// Steam's uninstall URI.
pub fn uninstall_uri(appid: u32) -> String { format!("steam://uninstall/{appid}") }
/// Extract an app ID from a Steam run URI.
pub fn appid_of_uri(uri: &str) -> Option<u32> {
    let (scheme, rest) = uri.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("steam") { return None; }
    let (action, rest) = rest.split_once('/')?;
    if !action.eq_ignore_ascii_case("run") && !action.eq_ignore_ascii_case("rungameid") { return None; }
    let (id, tail) = rest.split_once('/').map_or((rest, ""), |(a, b)| (a, b));
    if !tail.is_empty() && !tail.starts_with('/') { return None; }
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) { return None; }
    id.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("winrust-steam-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir_all(&p).unwrap(); Self(p)
        }
    }
    impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
    fn put(p: &Path, data: &str) { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, data).unwrap(); }
    fn manifest(root: &Path, id: u32, name: &str, flags: u32, folder: bool) {
        let apps = root.join("steamapps");
        put(&apps.join(format!("appmanifest_{id}.acf")), &format!("\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"{name}\" \"installdir\" \"g{id}\" \"StateFlags\" \"{flags}\" \"SizeOnDisk\" \"42\" \"LastPlayed\" \"0\" \"LastUpdated\" \"7\" }}"));
        if folder { fs::create_dir_all(apps.join("common").join(format!("g{id}"))).unwrap(); }
    }
    #[test]
    fn parser_is_tolerant() {
        let v = parse("\u{feff}// comment\r\n\"Root\" { key \"a\\n\\t\\\"b\\\\c\" //x\n unfinished { ok value");
        let b = block(&v, "root").unwrap();
        assert_eq!(text(b, "KEY"), Some("a\n\t\"b\\c"));
        assert_eq!(text(block(b, "unfinished").unwrap(), "ok"), Some("value"));
        assert!(parse("} { \"broken").is_empty());
    }
    #[test]
    fn discovers_libraries_and_games() {
        let temp = Temp::new(); let root = temp.0.join("root"); let other = temp.0.join("other");
        fs::create_dir_all(&other).unwrap();
        let encoded = other.to_string_lossy().replace('\\', "\\\\");
        put(&root.join("steamapps/libraryfolders.vdf"), &format!("\"libraryfolders\" {{ \"0\" {{ \"path\" \"{encoded}\" \"apps\" {{}} }} \"1\" \"{}\" }}", encoded.to_uppercase()));
        assert_eq!(libraries(&root).len(), 2);
        manifest(&root, 1, "zebra", 4, true); manifest(&other, 2, "Alpha", 4, true);
        manifest(&other, 1, "duplicate", 4, true); manifest(&root, 3, "partial", 2, true);
        manifest(&root, 4, "missing", 4, false); manifest(&root, 228980, "tool", 4, true);
        manifest(&root, 5, "Proton Experimental", 4, true);
        let games = games_in(&root); assert_eq!(games.iter().map(|g| g.appid).collect::<Vec<_>>(), [2, 1]);
        assert_eq!((games[0].size, games[0].last_played), (42, 7));
        put(&root.join("steamapps/libraryfolders.vdf"), &format!("libraryfolders {{ 1 \"{encoded}\" }}"));
        assert_eq!(libraries(&root).len(), 2);
    }
    #[test]
    fn images_and_executable_fallback() {
        let t = Temp::new(); let root = &t.0; let dir = root.join("game"); fs::create_dir_all(&dir).unwrap();
        put(&dir.join("game.exe"), "1234"); put(&dir.join("crash.exe"), "123456789"); put(&dir.join("BsSndRpt.exe"), "123456789012");
        assert_eq!(icon(root, 9, &dir), Some(dir.join("game.exe")));
        let cache = root.join("appcache/librarycache");
        put(&cache.join("9_header.jpg"), "a"); put(&cache.join("9_icon.jpg"), "a");
        assert_eq!(icon(root, 9, &dir), Some(cache.join("9_icon.jpg")));
        // Newer Steam: the folder's hash-named jpg is the icon, ahead of the poster and header.
        let hash = "0123456789abcdef0123456789abcdef01234567.jpg";
        put(&cache.join("9/library_header.jpg"), "a"); put(&cache.join("9/library_600x900.jpg"), "a"); put(&cache.join("9/library_hero.jpg"), "a"); put(&cache.join("9/logo.png"), "a");
        assert_eq!(icon(root, 9, &dir), Some(cache.join("9/library_600x900.jpg")));
        put(&cache.join(format!("9/{hash}")), "a");
        assert_eq!(icon(root, 9, &dir), Some(cache.join(format!("9/{hash}"))));
        // Only a header, or only pictures in hashed sub-folders.
        fs::remove_file(cache.join(format!("9/{hash}"))).unwrap(); fs::remove_file(cache.join("9/library_600x900.jpg")).unwrap();
        assert_eq!(icon(root, 9, &dir), Some(cache.join("9/library_header.jpg")));
        fs::remove_file(cache.join("9/library_header.jpg")).unwrap();
        let deep = cache.join("9/aa249c5e8cc8f90941bd1dbdc311773cd1afe065/library_header.jpg");
        put(&deep, "a");
        assert_eq!(icon(root, 9, &dir), Some(deep));
        // Hero, logo and empty files are never the picture.
        fs::remove_dir_all(cache.join("9")).unwrap(); fs::remove_file(cache.join("9_icon.jpg")).unwrap(); fs::remove_file(cache.join("9_header.jpg")).unwrap();
        put(&cache.join("9/library_hero.jpg"), "a"); put(&cache.join("9/library_600x900.jpg"), "");
        assert_eq!(icon(root, 9, &dir), Some(dir.join("game.exe")));
    }
    #[test]
    fn both_library_formats_and_broken_files() {
        let t = Temp::new(); let root = t.0.join("root"); let other = t.0.join("other"); fs::create_dir_all(&other).unwrap();
        let enc = other.to_string_lossy().replace('\\', "\\\\");
        let vdf = root.join("steamapps/libraryfolders.vdf");
        // New format: numbered blocks with "path"; old format: numbered plain values next to non-library keys.
        put(&vdf, &format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{enc}\"\n\t\t\"apps\"\n\t\t{{\n\t\t\t\"228980\"\t\t\"1\"\n\t\t}}\n\t}}\n}}"));
        assert_eq!(libraries(&root), [root.clone(), other.clone()]);
        put(&vdf, &format!("\"LibraryFolders\"\n{{\n\t\"TimeNextStatsReport\"\t\t\"99\"\n\t\"ContentStatsID\"\t\t\"-5\"\n\t\"1\"\t\t\"{enc}\"\n}}"));
        assert_eq!(libraries(&root), [root.clone(), other.clone()]);
        // A missing library folder is dropped; a damaged or non-UTF-8 vdf leaves just the root.
        put(&vdf, "\"libraryfolders\" { \"1\" \"Z:\\\\nowhere-at-all\" }");
        assert_eq!(libraries(&root), std::slice::from_ref(&root));
        fs::write(&vdf, [0xff, 0xfe, b'"', 0x80, b'{', 0xc3]).unwrap();
        assert_eq!(libraries(&root), std::slice::from_ref(&root));
        fs::write(&vdf, b"").unwrap();
        assert_eq!(libraries(&root), std::slice::from_ref(&root));
        // Truncated, binary and non-UTF-8 manifests are skipped without a panic; a good one still shows.
        let apps = root.join("steamapps");
        manifest(&root, 10, "Good", 4, true);
        let cut: &[u8] = b"\"AppState\" { \"appid\" \"11\" \"name\" \"Cut";
        let lossy: &[u8] = b"\"AppState\" { \"appid\" \"14\" \"name\" \"X\xff\" \"installdir\" \"g14\" \"StateFlags\" \"4\" }";
        for (id, bytes) in [(11, cut), (12, &[0xff, 0xfe, 0, 0x80][..]), (13, &b""[..]), (14, lossy)] {
            fs::write(apps.join(format!("appmanifest_{id}.acf")), bytes).unwrap();
        }
        fs::create_dir_all(apps.join("common/g14")).unwrap();
        // Bad bytes in a name are replaced, not fatal.
        let games = games_in(&root);
        assert_eq!(games.iter().map(|g| g.appid).collect::<Vec<_>>(), [10, 14]);
        assert!(games[1].name.starts_with('X'));
        // A manifest whose installdir climbs out of steamapps\common, or whose id disagrees with its file name, is ignored.
        put(&apps.join("appmanifest_20.acf"), "\"AppState\" { \"appid\" \"20\" \"name\" \"Up\" \"installdir\" \"..\\\\..\" \"StateFlags\" \"4\" }");
        put(&apps.join("appmanifest_21.acf"), "\"AppState\" { \"appid\" \"99\" \"name\" \"Liar\" \"installdir\" \"g10\" \"StateFlags\" \"4\" }");
        assert_eq!(games_in(&root).len(), 2);
    }
    #[test]
    fn flags_folder_duplicates_and_order() {
        let t = Temp::new(); let root = t.0.join("root"); let other = t.0.join("other"); fs::create_dir_all(&other).unwrap();
        let enc = other.to_string_lossy().replace('\\', "\\\\");
        put(&root.join("steamapps/libraryfolders.vdf"), &format!("\"libraryfolders\" {{ \"0\" {{ \"path\" \"{enc}\" }} }}"));
        // 4 = fully installed (a bit test, so an update running on top, 1028, still counts); 1026, 2 and 0 do not; no folder, no game.
        manifest(&root, 1, "beta", 4, true); manifest(&other, 2, "Alpha", 1028, true); manifest(&root, 3, "Half", 1026, true);
        manifest(&root, 4, "Gone", 4, false); manifest(&root, 5, "Zero", 0, true); manifest(&other, 6, "alpha", 4, true);
        // Same appid in both libraries: a stale copy without a folder does not shadow the real one.
        manifest(&root, 7, "Twice", 4, false); manifest(&other, 7, "Twice", 4, true);
        let games = games_in(&root);
        assert_eq!(games.iter().map(|g| (g.appid, g.name.as_str())).collect::<Vec<_>>(), [(2, "Alpha"), (6, "alpha"), (1, "beta"), (7, "Twice")]);
        assert!(games[3].dir.starts_with(&other));
        manifest(&root, 8, "Twice", 4, true); // another app with the same name stays a separate game
        assert_eq!(games_in(&root).len(), 5);
    }
    /// `cargo test -p winrust-common --release --offline -- --ignored --nocapture steam_live`: read-only, prints this machine's Steam.
    #[test]
    #[ignore]
    fn steam_live() {
        let Some(root) = root() else { println!("steam: not installed"); return };
        println!("root: {}", root.display());
        for l in libraries(&root) { println!("library: {}", l.display()); }
        let games = games_in(&root);
        for g in &games {
            println!("{:>8}  {}  | dir {} | icon {} | size {} | played {}", g.appid, g.name, g.dir.display(), g.icon.as_ref().map_or("-".into(), |p| p.display().to_string()), g.size, g.last_played);
        }
        println!("games: {}", games.len());
    }
    #[test]
    fn the_games_program_is_found_when_the_games_are_read() {
        // read once here, where the library is read: the bar's own thread never walks a game's folder for it
        let t = Temp::new(); let root = t.0.join("root");
        manifest(&root, 1, "With exe", 4, true); manifest(&root, 2, "Without", 4, true);
        put(&root.join("steamapps/common/g1/bin/game.exe"), "12345");
        let games = games_in(&root);
        assert_eq!(games[0].exe, Some(root.join("steamapps/common/g1/bin/game.exe")));
        assert_eq!(games[1].exe, None);
    }
    #[test]
    fn no_steam_is_no_games_and_no_panic() {
        let nowhere = Path::new(r"Z:
o\such\steam");
        assert!(libraries(nowhere).is_empty() && games_in(nowhere).is_empty());
        let t = Temp::new(); // a Steam folder with no steamapps at all
        assert_eq!(libraries(&t.0), std::slice::from_ref(&t.0));
        assert!(games_in(&t.0).is_empty());
    }
    #[test]
    fn the_game_a_path_belongs_to() {
        let game = |id, dir: &str| Game { appid: id, name: format!("g{id}"), dir: PathBuf::from(dir), size: 0, last_played: 0, icon: None, exe: None };
        let games = [game(1, r"H:\SteamLibrary\steamapps\common\Age of Empires IV"), game(2, r"H:\SteamLibrary\steamapps\common\Age")];
        let of = |p: &str| owner(&games, p).map(|g| g.appid);
        assert_eq!(of(r"h:\steamlibrary\steamapps\common\age of empires iv\RelicCardinal.exe"), Some(1));
        assert_eq!(of("H:/SteamLibrary/steamapps/common/Age/bin/x64/a.exe"), Some(2));
        assert_eq!(of(r"H:\SteamLibrary\steamapps\common\Age of Empires IV"), None); // the folder itself is no program in it
        assert_eq!(of(r"H:\SteamLibrary\steamapps\common\Age of Empires V\a.exe"), None);
        assert_eq!(of(r"C:\Program Files (x86)\Steam\steam.exe"), None);
        // by whole folders: `Game` is not a prefix of `Game 2`, nor of `Gamer`, however the path is spelled
        let games = [game(1, r"D:\Lib\Game"), game(2, r"D:\Lib\Game 2")];
        let of = |p: &str| owner(&games, p).map(|g| g.appid);
        assert_eq!(of(r"D:\Lib\Game 2\a.exe"), Some(2));
        assert_eq!(of(r"d:/lib/GAME/bin/a.exe"), Some(1));
        assert_eq!(of(r"D:\Lib\Gamer\a.exe"), None);
        assert_eq!(of(r"D:\Lib\\Game\\a.exe"), Some(1), "doubled separators");
        // nested install folders (a game inside another's folder): the deepest holds it, whichever is listed first
        for list in [[game(10, r"D:\Lib\Hub"), game(11, r"D:\Lib\Hub\Inner")], [game(11, r"D:\Lib\Hub\Inner"), game(10, r"D:\Lib\Hub")]] {
            let of = |p: &str| owner(&list, p).map(|g| g.appid);
            assert_eq!(of(r"d:\lib\hub\inner\bin\x.exe"), Some(11));
            assert_eq!(of(r"d:\lib\hub\other.exe"), Some(10));
        }
    }
    #[test]
    fn the_main_program_is_the_biggest_plain_exe() {
        let t = Temp::new();
        assert_eq!(main_exe(&t.0), None);
        put(&t.0.join("game.exe"), "12345"); put(&t.0.join("UnityCrashHandler64.exe"), "1234567890"); put(&t.0.join("unins000.exe"), "123456789012"); put(&t.0.join("readme.txt"), "123456789012345");
        assert_eq!(main_exe(&t.0), Some(t.0.join("game.exe")));
        // down in the folders: the real program of an Unreal or Source game, not a redistributable's or an anti-cheat's
        put(&t.0.join("Game/Binaries/Win64/Game-Win64-Shipping.exe"), "1234567890123456");
        put(&t.0.join("_CommonRedist/vcredist/vcredist_x64.exe"), "12345678901234567890123456789012");
        put(&t.0.join("EasyAntiCheat/EasyAntiCheat_EOS_Setup.exe"), "12345678901234567890123456789012");
        put(&t.0.join("game/bin/win64/vconsole2.exe"), "12345678901234567890123456789012345678901234567890"); // Source 2's console tool, not the game
        put(&t.0.join("a/b/c/d/too-deep.exe"), "12345678901234567890123456789012345678901234567890");
        assert_eq!(main_exe(&t.0), Some(t.0.join("Game/Binaries/Win64/Game-Win64-Shipping.exe")));
    }
    #[test]
    fn uris() {
        assert_eq!(appid_of_uri("STEAM://RunGameId/123//args"), Some(123));
        assert_eq!(appid_of_uri("steam://run/42/"), Some(42));
        for s in ["steam://uninstall/1", "steam://run/1/x", "steam://run/-1", "steam://run/4294967296", "steam://run/1?x"] { assert_eq!(appid_of_uri(s), None); }
        assert_eq!(run_uri(2), "steam://rungameid/2"); assert_eq!(uninstall_uri(2), "steam://uninstall/2");
    }
}
