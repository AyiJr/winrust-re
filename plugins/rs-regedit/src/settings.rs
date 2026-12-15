//! `%LOCALAPPDATA%\WinRust\rs-regedit.txt`: the key the window was at, the open branches, the favourites and the find options, as
//! `key=value` lines. A line that cannot be read costs only itself. The window's place is the toolkit's own file beside it.
use std::io;
use std::path::{Path, PathBuf};

use crate::model::normalize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub key: String,
    pub open: Vec<String>,
    pub favs: Vec<String>,
    /// Keys, names, data.
    pub find: [bool; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Self { key: "HKEY_CURRENT_USER".into(), open: vec!["HKEY_CURRENT_USER".into()], favs: Vec::new(), find: [true; 3] }
    }
}

impl Settings {
    pub fn format(&self) -> String {
        let mut s = format!("key={}\nfind={}\n", self.key, self.find.iter().map(|b| if *b { '1' } else { '0' }).collect::<String>());
        for o in &self.open {
            s += &format!("open={o}\n");
        }
        for f in &self.favs {
            s += &format!("fav={f}\n");
        }
        s
    }

    pub fn parse(text: &str) -> Self {
        let mut s = Self { open: Vec::new(), ..Self::default() };
        for (k, v) in text.trim_start_matches('\u{feff}').lines().filter_map(|l| l.split_once('=')) {
            let path = normalize(v);
            match (k.trim(), path) {
                ("key", Some(p)) => s.key = p,
                ("open", Some(p)) if s.open.len() < 2000 => s.open.push(p),
                ("fav", Some(p)) if s.favs.len() < 100 && !s.favs.contains(&p) => s.favs.push(p),
                ("find", _) => {
                    let b: Vec<bool> = v.trim().chars().map(|c| c == '1').collect();
                    if b.len() == 3 && b.contains(&true) {
                        s.find = [b[0], b[1], b[2]];
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).map_or_else(|_| Self::default(), |t| Self::parse(&t))
    }

    /// Writes so that a crash leaves the old file or the new one.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(format!(".{}.tmp", std::process::id()));
        let tmp = PathBuf::from(tmp);
        let done = std::fs::write(&tmp, self.format()).and_then(|()| std::fs::rename(&tmp, path));
        if done.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_comes_back_and_nonsense_costs_only_itself() {
        let dir = std::env::temp_dir().join(format!("rs-regedit-settings-{}", std::process::id()));
        let path = dir.join("deep").join("rs-regedit.txt");
        assert_eq!(Settings::load(&path), Settings::default());
        let s = Settings { key: "HKEY_LOCAL_MACHINE\\SOFTWARE".into(), open: vec!["HKEY_CURRENT_USER".into(), "HKEY_LOCAL_MACHINE".into()], favs: vec!["HKEY_CURRENT_USER\\Software\\WinRust".into()], find: [true, false, true] };
        s.save(&path).unwrap();
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
        let odd = Settings::parse("key=HKXX\\a\nfind=000\nfind=12\nopen=hkcu\\x\nfav=HKCU\nfav=HKEY_CURRENT_USER\n=\nnothing");
        assert_eq!((odd.key.as_str(), odd.find, odd.open.len(), odd.favs.len()), ("HKEY_CURRENT_USER", [true; 3], 1, 1));
    }
}
