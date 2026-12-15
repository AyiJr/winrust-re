//! `%LOCALAPPDATA%\WinRust\rs-calc.txt`: the mode, degrees or radians, the word, the memory, the converter's choice and the history, as `key=value` lines. A line that
//! cannot be read costs only itself. The window's place is the toolkit's own file beside it. Paths are handed in, so a test never sees the real one.
use std::io;
use std::path::{Path, PathBuf};

use crate::history;
use crate::model::{Conv, MODES, Model};
use crate::num::Num;
use crate::prog::WORDS;
use crate::units::{CATEGORIES, TEMP};

const MODE_IDS: [&str; 4] = ["std", "sci", "prog", "conv"];

pub fn format(m: &Model) -> String {
    let mode = MODES.iter().position(|x| *x == m.mode).unwrap_or(0);
    let cat = &CATEGORIES[m.conv.cat];
    let mut s = format!("mode={}\ndeg={}\nword={}\n", MODE_IDS[mode], u8::from(m.deg), m.bits);
    if let Some(v) = m.mem {
        s += &format!("mem={}\n", v.full());
    }
    s += &format!("conv={} {} {} {}\n", cat.id, cat.units[m.conv.from].0, cat.units[m.conv.to].0, m.conv.val);
    for e in &m.hist {
        s += &format!("hist={}\n", history::format(e));
    }
    s
}

fn conv(v: &str) -> Option<Conv> {
    let mut w = v.split(' ');
    let id = w.next()?;
    let cat = CATEGORIES.iter().position(|c| c.id == id)?;
    let mut unit = || w.next().and_then(|u| CATEGORIES[cat].units.iter().position(|x| x.0 == u));
    let (from, to) = (unit()?, unit()?);
    let val = w.next().filter(|v| v.len() <= 24 && Num::parse(v).is_some_and(|n| !n.is_neg() || cat == TEMP))?;
    Some(Conv { cat, from, to, val: val.into() })
}

/// Puts what `text` says into `m`.
pub fn apply(m: &mut Model, text: &str) {
    for (k, v) in text.trim_start_matches('\u{feff}').lines().filter_map(|l| l.split_once('=')) {
        match k.trim() {
            "mode" => {
                if let Some(i) = MODE_IDS.iter().position(|x| *x == v.trim()) {
                    m.set_mode(MODES[i]);
                }
            }
            "deg" => m.deg = v.trim() != "0",
            "word" => {
                if let Some(w) = WORDS.iter().find(|w| w.1.to_string() == v.trim()) {
                    m.bits = w.1;
                }
            }
            "mem" => m.mem = Num::parse(v.trim()).and_then(|n| n.check().ok()),
            "conv" => {
                if let Some(c) = conv(v) {
                    m.conv = c;
                }
            }
            "hist" if m.hist.len() < history::LIMIT => m.hist.extend(history::parse(v)),
            _ => {}
        }
    }
}

pub fn load(m: &mut Model, path: &Path) {
    apply(m, &std::fs::read_to_string(path).unwrap_or_default());
}

/// Writes so that a crash leaves the old file or the new one: a temporary file beside it, then a rename.
pub fn save(m: &Model, path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let done = std::fs::write(&tmp, format(m)).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Entry, Value};
    use crate::locale::Loc;
    use crate::model::Mode;

    #[test]
    fn everything_comes_back() {
        let dir = std::env::temp_dir().join(format!("rs-calc-test-{}", std::process::id()));
        let path = dir.join("deep").join("rs-calc.txt");
        let mut m = Model::new(Loc::plain());
        load(&mut m, &path); // no file: the defaults
        assert_eq!((m.mode, m.deg, m.bits, m.mem), (Mode::Std, true, 64, None));
        m.set_mode(Mode::Prog);
        (m.deg, m.bits) = (false, 16);
        m.mem = Some(Num::ONE.div(Num::small(3)).unwrap());
        m.conv = Conv { cat: TEMP, from: 0, to: 2, val: "-12.5".into() };
        m.hist = vec![
            Entry { expr: "1 ÷ 3".into(), text: "0.333333333333333".into(), value: Value::Real(m.mem.unwrap()) },
            Entry { expr: "0 − 1".into(), text: "FFFF".into(), value: Value::Int(-1) },
        ];
        save(&m, &path).unwrap();
        save(&m, &path).unwrap(); // over the old one
        let mut r = Model::new(Loc::plain());
        load(&mut r, &path);
        assert_eq!((r.mode, r.deg, r.bits, r.mem, &r.conv, &r.hist), (m.mode, m.deg, m.bits, m.mem, &m.conv, &m.hist));
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "no temporary file stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nonsense_in_the_file_costs_only_itself() {
        let mut m = Model::new(Loc::plain());
        apply(&mut m, "mode=cooking\nword=12\nmem=1e999999\nconv=length km parsec 1\nconv=length km mi -5\nhist=x\ty\tz\nhist=\n\n=\nhist=2.e0\t2\t1 + 1\ndeg=0");
        assert_eq!((m.mode, m.bits, m.mem, m.deg), (Mode::Std, 64, None, false));
        assert_eq!((m.conv.val.as_str(), m.hist.len(), m.hist[0].expr.as_str()), ("1", 1, "1 + 1"));
    }
}
