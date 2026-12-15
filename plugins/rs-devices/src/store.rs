//! `%LOCALAPPDATA%\WinRust\rs-devices.txt`: whether disconnected devices are shown, the category and the device the user was at, as
//! `key=value` lines. A line that cannot be read costs only itself. The window's place is the toolkit's own file beside it.
use std::io;
use std::path::{Path, PathBuf};

use crate::model::{Cat, Pick};

#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub show_gone: bool,
    pub pick: Pick,
}

impl Default for Saved {
    fn default() -> Self {
        Self { show_gone: false, pick: Pick { cat: Cat::Attention, sel: None } }
    }
}

pub fn format(s: &Saved) -> String {
    let cat = match &s.pick.cat {
        Cat::Attention => "attention".to_string(),
        Cat::All => "all".to_string(),
        Cat::Group(g) => format!("class:{g}"),
    };
    let mut out = format!("gone={}\ncat={cat}\n", u8::from(s.show_gone));
    if let Some(id) = &s.pick.sel {
        out += &format!("sel={id}\n");
    }
    out
}

pub fn parse(text: &str) -> Saved {
    let mut s = Saved::default();
    for (k, v) in text.trim_start_matches('\u{feff}').lines().filter_map(|l| l.split_once('=')) {
        match (k.trim(), v.trim()) {
            ("gone", v) => s.show_gone = v == "1",
            ("cat", "attention") => s.pick.cat = Cat::Attention,
            ("cat", "all") => s.pick.cat = Cat::All,
            ("cat", v) if v.len() > 6 && v.starts_with("class:") => s.pick.cat = Cat::Group(v[6..].to_string()),
            ("sel", v) if !v.is_empty() && v.len() < 400 => s.pick.sel = Some(v.to_string()),
            _ => {}
        }
    }
    s
}

pub fn load(path: &Path) -> Saved {
    parse(&std::fs::read_to_string(path).unwrap_or_default())
}

/// Writes so that a crash leaves the old file or the new one: a temporary file beside it, then a rename.
pub fn save(s: &Saved, path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let done = std::fs::write(&tmp, format(s)).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_comes_back() {
        let dir = std::env::temp_dir().join(format!("rs-devices-test-{}", std::process::id()));
        let path = dir.join("deep").join("rs-devices.txt");
        assert_eq!(load(&path), Saved::default());
        let s = Saved { show_gone: true, pick: Pick { cat: Cat::Group("Network adapters".into()), sel: Some("PCI\\VEN_8086&DEV_51F1\\3&11583659&0&A3".into()) } };
        save(&s, &path).unwrap();
        save(&s, &path).unwrap();
        assert_eq!(load(&path), s);
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "no temporary file stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nonsense_costs_only_itself() {
        let s = parse("gone=maybe\ncat=class:\ncat=cooking\nsel=\n=\nsel=USB\\X");
        assert_eq!(s, Saved { show_gone: false, pick: Pick { cat: Cat::Attention, sel: Some("USB\\X".into()) } });
    }
}
