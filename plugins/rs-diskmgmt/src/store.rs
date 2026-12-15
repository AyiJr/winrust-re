//! What the window remembers between runs, in `%LOCALAPPDATA%\WinRust\rs-diskmgmt.txt` as `key=value` lines: the volume that was
//! selected (its GUID path, which a new letter does not change). The window's place is the toolkit's own file.
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    pub volume: String,
}

pub fn path() -> PathBuf {
    winrust_common::local_file("rs-diskmgmt.txt")
}

impl Saved {
    pub fn parse(s: &str) -> Self {
        let mut v = Self::default();
        for (k, val) in s.trim_start_matches('\u{feff}').lines().filter_map(|l| l.split_once('=')) {
            let val = val.trim();
            // only what looks like a volume GUID path is taken; it is compared, never passed to Windows
            if k.trim() == "volume" && val.starts_with(r"\\?\Volume{") && val.ends_with(r"}\") && val.len() < 64 {
                v.volume = val.to_owned();
            }
        }
        v
    }

    pub fn text(&self) -> String {
        format!("volume={}\n", self.volume)
    }

    pub fn load(p: &Path) -> Self {
        std::fs::read_to_string(p).map(|s| Self::parse(&s)).unwrap_or_default()
    }

    pub fn save(&self, p: &Path) {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, self.text());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selected_volume_comes_back_and_nonsense_does_not() {
        let s = Saved { volume: r"\\?\Volume{0b1c2d3e-0000-0000-0000-100000000000}\".into() };
        assert_eq!(Saved::parse(&s.text()), s);
        assert_eq!(Saved::parse(""), Saved::default());
        assert_eq!(Saved::parse("volume=C:\\\njunk\n=\n"), Saved::default());
        let dir = std::env::temp_dir().join(format!("rs-diskmgmt-test-{}", std::process::id()));
        let p = dir.join("deep").join("rs-diskmgmt.txt");
        s.save(&p);
        assert_eq!(Saved::load(&p), s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
