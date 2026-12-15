//! Find: a walk over the whole registry in the tree's order, on a worker thread. The hits come in as they are found (the first one is
//! shown at once while the walk goes on), the window reads how far it got, and Esc stops it between two keys.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use crate::model::{self, REG_EXPAND_SZ, REG_MULTI_SZ, REG_SZ, Value, leaf};
use crate::reg::{Registry, sorted_subkeys};

/// More are not kept: the walk goes on only to say it was cut.
pub const MAX_HITS: usize = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    /// Lower case.
    pub text: String,
    pub keys: bool,
    pub names: bool,
    pub data: bool,
}

/// A key, or a value of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub key: String,
    pub value: Option<String>,
}

/// What a running search shares with the window.
#[derive(Default)]
pub struct Search {
    pub stop: AtomicBool,
    pub done: AtomicBool,
    /// Of 1000.
    pub permille: AtomicU32,
    pub keys: AtomicU32,
    /// The key being looked at (now and then).
    pub at: Mutex<String>,
    pub hits: Mutex<Vec<Hit>>,
}

impl Search {
    pub fn hits(&self) -> std::sync::MutexGuard<'_, Vec<Hit>> {
        self.hits.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    pub fn at(&self) -> String {
        self.at.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

/// The text a value is searched in: all of a string, the strings of a multi-string, the hexadecimal of bytes.
fn text_of(v: &Value) -> String {
    match v.kind {
        REG_SZ | REG_EXPAND_SZ => model::sz_text(&v.data),
        REG_MULTI_SZ => model::data_text(v).unwrap_or_default(),
        _ => model::number(v).map_or_else(|| model::hex_bytes(&v.data), |_| model::data_text(v).unwrap_or_default()),
    }
}

fn add(s: &Search, h: Hit) {
    let mut l = s.hits();
    if l.len() < MAX_HITS {
        l.push(h);
    }
}

/// One key: its name and its values. False once stopped.
fn visit(r: &dyn Registry, path: &str, q: &Query, s: &Search) -> bool {
    if s.stop.load(Relaxed) {
        return false;
    }
    let n = s.keys.fetch_add(1, Relaxed);
    if n.is_multiple_of(256)
        && let Ok(mut at) = s.at.lock()
    {
        *at = path.to_string();
    }
    if q.keys && path.contains('\\') && leaf(path).to_lowercase().contains(&q.text) {
        add(s, Hit { key: path.into(), value: None });
    }
    if q.names || q.data {
        for v in r.values(path).unwrap_or_default() {
            if (q.names && v.name.to_lowercase().contains(&q.text)) || (q.data && text_of(&v).to_lowercase().contains(&q.text)) {
                add(s, Hit { key: path.into(), value: Some(v.name) });
            }
        }
    }
    true
}

/// `path` and all under it, depth first in the tree's order.
fn walk(r: &dyn Registry, path: &str, q: &Query, s: &Search) -> bool {
    let mut stack = vec![path.to_string()];
    while let Some(p) = stack.pop() {
        if !visit(r, &p, q, s) {
            return false;
        }
        let kids = sorted_subkeys(r, &p).unwrap_or_default();
        stack.extend(kids.into_iter().rev().map(|k| format!("{p}\\{k}")));
    }
    true
}

/// Searches `roots` (and all under them) for `q`; ends with `done` set, stopped or not.
pub fn run(r: &dyn Registry, roots: &[&str], q: &Query, s: &Search) {
    let n = roots.len().max(1) as f32;
    'all: for (i, root) in roots.iter().enumerate() {
        if !visit(r, root, q, s) {
            break;
        }
        // the progress goes by the keys of the first level: it moves on in steps a person can see
        let kids = sorted_subkeys(r, root).unwrap_or_default();
        let m = kids.len().max(1) as f32;
        for (j, k) in kids.iter().enumerate() {
            s.permille.store((1000.0 * (i as f32 + j as f32 / m) / n) as u32, Relaxed);
            if !walk(r, &format!("{root}\\{k}"), q, s) {
                break 'all;
            }
        }
    }
    s.permille.store(1000, Relaxed);
    s.done.store(true, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reg::{Ace, Fake};
    use std::io;

    fn fake() -> Fake {
        let f = Fake::new();
        f.put("HKEY_CURRENT_USER\\Software\\WinRust\\Bar", vec![Value::sz("Position", "bottom"), Value::dword("Opacity", 85)]);
        f.put("HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run", vec![Value::sz("WinRust", "\"C:\\Program Files\\WinRust\\winrust.exe\" --autostart"), Value::sz("OneDrive", "x")]);
        f.put("HKEY_LOCAL_MACHINE\\SOFTWARE\\WinRust", vec![Value::sz("InstallPath", "C:\\Program Files\\WinRust")]);
        f.put("HKEY_CLASSES_ROOT\\.txt", vec![Value::new("Layout", 3, vec![0x57, 0x52])]);
        f
    }

    fn q(t: &str, keys: bool, names: bool, data: bool) -> Query {
        Query { text: t.to_lowercase(), keys, names, data }
    }

    fn hits(f: &dyn Registry, roots: &[&str], q: &Query) -> Vec<Hit> {
        let s = Search::default();
        run(f, roots, q, &s);
        assert!(s.done.load(Relaxed) && s.permille.load(Relaxed) == 1000);
        s.hits().clone()
    }

    #[test]
    fn hits_come_in_the_trees_order_by_each_option() {
        let f = fake();
        let all = hits(&f, &crate::model::ROOTS, &q("WinRust", true, true, true));
        let shown: Vec<String> = all.iter().map(|h| format!("{}|{}", h.key, h.value.as_deref().unwrap_or("-"))).collect();
        assert_eq!(
            shown,
            [
                "HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run|WinRust",
                "HKEY_CURRENT_USER\\Software\\WinRust|-",
                "HKEY_LOCAL_MACHINE\\SOFTWARE\\WinRust|-",
                "HKEY_LOCAL_MACHINE\\SOFTWARE\\WinRust|InstallPath",
            ]
        );
        assert_eq!(hits(&f, &["HKEY_CURRENT_USER"], &q("winrust", true, false, false)).len(), 1);
        assert_eq!(hits(&f, &["HKEY_CURRENT_USER"], &q("winrust", false, true, false)).len(), 1);
        assert_eq!(hits(&f, &["HKEY_CURRENT_USER"], &q("bottom", false, false, true)).len(), 1);
        assert_eq!(hits(&f, &["HKEY_CURRENT_USER"], &q("(85)", false, false, true)).len(), 1, "a number as the table shows it");
        assert_eq!(hits(&f, &["HKEY_CLASSES_ROOT"], &q("57 52", false, false, true)).len(), 1, "bytes in hexadecimal");
        assert!(hits(&f, &["HKEY_CURRENT_USER"], &q("bottom", true, true, false)).is_empty());
    }

    /// A registry that pulls the stop cord after a few keys, as Esc does.
    struct Stopper<'a>(&'a Fake, &'a Search, AtomicU32);

    impl Registry for Stopper<'_> {
        fn subkeys(&self, p: &str) -> io::Result<Vec<String>> {
            if self.2.fetch_add(1, Relaxed) == 3 {
                self.1.stop.store(true, Relaxed);
            }
            self.0.subkeys(p)
        }
        fn values(&self, p: &str) -> io::Result<Vec<Value>> {
            self.0.values(p)
        }
        fn has_subkeys(&self, p: &str) -> bool {
            self.0.has_subkeys(p)
        }
        fn exists(&self, p: &str) -> bool {
            self.0.exists(p)
        }
        fn writable(&self, _: &str) -> bool {
            false
        }
        fn access(&self, _: &str) -> Vec<Ace> {
            Vec::new()
        }
        fn create_key(&self, _: &str) -> io::Result<bool> {
            unreachable!("find writes nothing")
        }
        fn set_value(&self, _: &str, _: &Value) -> io::Result<()> {
            unreachable!("find writes nothing")
        }
        fn delete_value(&self, _: &str, _: &str) -> io::Result<()> {
            unreachable!("find writes nothing")
        }
        fn delete_tree(&self, _: &str) -> io::Result<()> {
            unreachable!("find writes nothing")
        }
    }

    #[test]
    fn a_stopped_search_ends_between_two_keys() {
        let f = fake();
        for i in 0..50 {
            f.put(&format!("HKEY_CURRENT_USER\\Software\\Many\\K{i:02}"), vec![Value::sz("WinRust", "x")]);
        }
        let s = Search::default();
        run(&Stopper(&f, &s, AtomicU32::new(0)), &crate::model::ROOTS, &q("winrust", true, true, true), &s);
        assert!(s.done.load(Relaxed));
        assert!(s.keys.load(Relaxed) < 10, "{} keys after the stop", s.keys.load(Relaxed));
        assert!(s.hits().len() < 3);
        let s2 = Search::default();
        s2.stop.store(true, Relaxed);
        run(&f, &crate::model::ROOTS, &q("winrust", true, true, true), &s2);
        assert!(s2.done.load(Relaxed) && s2.hits().is_empty() && s2.keys.load(Relaxed) == 0);
        assert!(f.log().is_empty());
    }
}
