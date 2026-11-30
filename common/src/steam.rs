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
fn read(path: &Path) -> Vec<(String, Value)> {
    fs::read(path).map_or_else(|_| Vec::new(), |b| parse(&String::from_utf8_lossy(&b)))
}

/// Steam's registered folder, if it exists.
pub fn root() -> Option<PathBuf> {
    [(r"HKCU\Software\Valve\Steam", "SteamPath"), (r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath")]
        .iter().filter_map(|(key, name)| crate::reg::get_text(key, name)).map(PathBuf::from).find(|p| p.is_dir())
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
            let dir = apps.join("common").join(installdir);
            if !dir.is_dir() || !seen.insert(appid) { continue; }
            let number = |key| text(state, key).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            let played = number("LastPlayed");
            out.push(Game { appid, name: name.to_string(), icon: icon(root, appid, &dir), dir, size: number("SizeOnDisk"), last_played: if played == 0 { number("LastUpdated") } else { played } });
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
fn icon(root: &Path, id: u32, dir: &Path) -> Option<PathBuf> {
    let cache = root.join("appcache").join("librarycache");
    let sub = cache.join(id.to_string());
    let mut images: Vec<_> = fs::read_dir(sub).ok().into_iter().flatten().flatten().filter_map(|e| {
        let p = e.path(); let m = e.metadata().ok()?;
        let name = e.file_name().to_string_lossy().to_lowercase();
        let ext = p.extension()?.to_string_lossy().to_lowercase();
        (m.is_file() && (ext == "jpg" || ext == "png") && !["header", "library_hero", "logo"].iter().any(|s| name.contains(s))).then_some((!name.contains("icon"), m.len(), p))
    }).collect();
    images.sort();
    if let Some((_, _, p)) = images.into_iter().next() { return Some(p); }
    for suffix in ["icon.jpg", "library_600x900.jpg", "header.jpg"] {
        let p = cache.join(format!("{id}_{suffix}")); if p.is_file() { return Some(p); }
    }
    fs::read_dir(dir).ok()?.flatten().filter_map(|e| {
        let p = e.path(); let m = e.metadata().ok()?;
        let name = e.file_name().to_string_lossy().to_lowercase();
        (m.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) && !["unins", "crash", "unitycrashhandler", "vc_redist", "dxsetup"].iter().any(|s| name.starts_with(s))).then_some((m.len(), p))
    }).max().map(|(_, p)| p)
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
        put(&dir.join("game.exe"), "1234"); put(&dir.join("crash.exe"), "123456789");
        assert_eq!(icon(root, 9, &dir), Some(dir.join("game.exe")));
        let cache = root.join("appcache/librarycache");
        put(&cache.join("9_header.jpg"), "a"); put(&cache.join("9_icon.jpg"), "a");
        assert_eq!(icon(root, 9, &dir), Some(cache.join("9_icon.jpg")));
        put(&cache.join("9/small.png"), "a"); put(&cache.join("9/my_icon.jpg"), "123"); put(&cache.join("9/header.png"), "");
        assert_eq!(icon(root, 9, &dir), Some(cache.join("9/my_icon.jpg")));
        fs::remove_file(cache.join("9/my_icon.jpg")).unwrap();
        assert_eq!(icon(root, 9, &dir), Some(cache.join("9/small.png")));
    }
    #[test]
    fn uris() {
        assert_eq!(appid_of_uri("STEAM://RunGameId/123//args"), Some(123));
        assert_eq!(appid_of_uri("steam://run/42/"), Some(42));
        for s in ["steam://uninstall/1", "steam://run/1/x", "steam://run/-1", "steam://run/4294967296", "steam://run/1?x"] { assert_eq!(appid_of_uri(s), None); }
        assert_eq!(run_uri(2), "steam://rungameid/2"); assert_eq!(uninstall_uri(2), "steam://uninstall/2");
    }
}
