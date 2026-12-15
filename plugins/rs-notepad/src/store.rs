//! What the program remembers between runs: `%LOCALAPPDATA%\WinRust\rs-notepad.txt`, `key=value` lines. An unknown key or a value that
//! cannot be read costs nothing but itself. The window's size and place are the toolkit's.
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub wrap: bool,
    pub numbers: bool,
    /// Per cent.
    pub zoom: u32,
    /// Empty: the mockup's first face this machine has.
    pub family: String,
    /// DIPs at 100 %.
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
}

pub const ZOOM: std::ops::RangeInclusive<u32> = 20..=500;
pub const SIZE: f32 = 13.0;

impl Default for Settings {
    fn default() -> Self {
        Self { wrap: true, numbers: true, zoom: 100, family: String::new(), size: SIZE, weight: 400, italic: false }
    }
}

impl Settings {
    /// The face the text is set in.
    pub fn face(&self) -> String {
        if self.family.is_empty() { winrust_ui::gfx::Para::first_family(&["Cascadia Mono", "JetBrains Mono", "Consolas"]).to_owned() } else { self.family.clone() }
    }
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            let flag = |old: bool| match v {
                "1" => true,
                "0" => false,
                _ => old,
            };
            match k.trim() {
                "wrap" => s.wrap = flag(s.wrap),
                "numbers" => s.numbers = flag(s.numbers),
                "italic" => s.italic = flag(s.italic),
                "zoom" => s.zoom = v.parse().map_or(s.zoom, |z: u32| z.clamp(*ZOOM.start(), *ZOOM.end())),
                "font" => s.family = v.to_owned(),
                "size" => s.size = v.parse().ok().filter(|z| (4.0..=200.0).contains(z)).unwrap_or(s.size),
                "weight" => s.weight = v.parse().ok().filter(|w| (100..=950).contains(w)).unwrap_or(s.weight),
                _ => {}
            }
        }
        s
    }
    pub fn text(&self) -> String {
        let b = u8::from;
        format!("wrap={}\nnumbers={}\nzoom={}\nfont={}\nsize={}\nweight={}\nitalic={}\n", b(self.wrap), b(self.numbers), self.zoom, self.family, self.size, self.weight, b(self.italic))
    }
    pub fn load(p: &Path) -> Self {
        std::fs::read_to_string(p).map_or_else(|_| Self::default(), |t| Self::parse(&t))
    }
    /// A setting that cannot be written is forgotten with the window; the text is not touched by it.
    pub fn keep(&self, p: &Path) {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = crate::save::save(p, self.text().as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_back_and_nonsense_costs_only_itself() {
        let s = Settings { wrap: false, numbers: false, zoom: 150, family: "Cascadia Mono".into(), size: 14.5, weight: 600, italic: true };
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("zoom=9000\r\nwrap=maybe\nsize=nan\nweight=-3\nnew key=1\nnumbers=0"), Settings { zoom: 500, numbers: false, ..Settings::default() });
    }
}
