//! The registry as this program sees it: one trait for every read and every write. The window, the safety rules (`ops`), find and import
//! only ever hold a `dyn Registry`; `live::Live` is Windows' registry, [`Fake`] a registry in memory for the tests and the renders,
//! which writes down each write in order and can be told to fail one.
use std::collections::BTreeMap;
use std::io;
use std::sync::Mutex;

use crate::model::{ROOTS, Value, leaf, parent, under};
use crate::regfile::Section;

/// One who may open a key, as the permissions dialog shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ace {
    pub who: String,
    pub full: bool,
    pub read: bool,
}

pub trait Registry: Send + Sync {
    /// The names of the subkeys, in the registry's order.
    fn subkeys(&self, path: &str) -> io::Result<Vec<String>>;
    fn values(&self, path: &str) -> io::Result<Vec<Value>>;
    fn has_subkeys(&self, path: &str) -> bool;
    fn exists(&self, path: &str) -> bool;
    /// Whether this process may write here; asking writes nothing.
    fn writable(&self, path: &str) -> bool;
    /// Who may do what (only for showing: nothing here writes an ACL).
    fn access(&self, path: &str) -> Vec<Ace>;

    // the writes: nothing else in the program changes the registry

    /// Makes the key (and those above it); true when it was not there before.
    fn create_key(&self, path: &str) -> io::Result<bool>;
    fn set_value(&self, path: &str, v: &Value) -> io::Result<()>;
    fn delete_value(&self, path: &str, name: &str) -> io::Result<()>;
    /// Removes the key and everything under it.
    fn delete_tree(&self, path: &str) -> io::Result<()>;
}

/// The subkeys sorted as the tree shows them.
pub fn sorted_subkeys(r: &dyn Registry, path: &str) -> io::Result<Vec<String>> {
    let mut k = r.subkeys(path)?;
    k.sort_by_key(|s| s.to_lowercase());
    Ok(k)
}

/// `path` and, when `deep`, every key under it with their values, each key before its subkeys: what a backup or an export holds.
pub fn sections(r: &dyn Registry, path: &str, deep: bool) -> io::Result<Vec<Section>> {
    let mut out = vec![(path.to_string(), r.values(path)?)];
    if deep {
        for k in sorted_subkeys(r, path)? {
            out.extend(sections(r, &format!("{path}\\{k}"), true)?);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------------------
// the registry in memory

#[derive(Default)]
struct Mem {
    /// Lower-case path: the path as written, and the values.
    keys: BTreeMap<String, (String, Vec<Value>)>,
    log: Vec<String>,
    fail: Vec<&'static str>,
    /// `set_value` stores something else than it is given (a copy that does not match).
    garble: bool,
    admin: bool,
    acl: Vec<Ace>,
}

pub struct Fake(Mutex<Mem>);

impl Default for Fake {
    fn default() -> Self {
        Self::new()
    }
}

impl Fake {
    /// The five roots, nothing in them; HKEY_CURRENT_USER alone may be written until [`Fake::admin`].
    pub fn new() -> Self {
        let mut m = Mem::default();
        for r in ROOTS {
            m.keys.insert(r.to_lowercase(), (r.into(), Vec::new()));
        }
        Self(Mutex::new(m))
    }

    fn m(&self) -> std::sync::MutexGuard<'_, Mem> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A key with its values (and those above it), without a line in the log.
    pub fn put(&self, path: &str, values: Vec<Value>) -> &Self {
        let mut m = self.m();
        let mut p = path;
        while !p.is_empty() {
            m.keys.entry(p.to_lowercase()).or_insert_with(|| (p.to_string(), Vec::new()));
            p = parent(p);
        }
        m.keys.get_mut(&path.to_lowercase()).expect("just made").1 = values;
        self
    }

    pub fn set_admin(&self, on: bool) {
        self.m().admin = on;
    }

    pub fn set_acl(&self, acl: Vec<Ace>) {
        self.m().acl = acl;
    }

    /// The writes so far, in order: `create_key <path>`, `set_value <path>|<name>`, `delete_value ..`, `delete_tree <path>`.
    #[cfg(test)]
    pub fn log(&self) -> Vec<String> {
        self.m().log.clone()
    }

    /// The next writes of this kind fail.
    #[cfg(test)]
    pub fn fail(&self, what: &'static str) {
        self.m().fail.push(what);
    }

    #[cfg(test)]
    pub fn garble(&self) {
        self.m().garble = true;
    }

    fn write(&self, what: &'static str, path: &str, line: String) -> io::Result<std::sync::MutexGuard<'_, Mem>> {
        let mut m = self.m();
        if !(m.admin || under(path, "HKEY_CURRENT_USER")) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        if m.fail.contains(&what) {
            return Err(io::Error::other(format!("{what} fails (test)")));
        }
        m.log.push(line);
        Ok(m)
    }
}

fn missing() -> io::Error {
    io::Error::from(io::ErrorKind::NotFound)
}

impl Registry for Fake {
    fn subkeys(&self, path: &str) -> io::Result<Vec<String>> {
        let m = self.m();
        if !m.keys.contains_key(&path.to_lowercase()) {
            return Err(missing());
        }
        let lp = path.to_lowercase();
        Ok(m.keys.iter().filter(|(k, _)| parent(k) == lp).map(|(_, (p, _))| leaf(p).to_string()).collect())
    }

    fn values(&self, path: &str) -> io::Result<Vec<Value>> {
        self.m().keys.get(&path.to_lowercase()).map(|k| k.1.clone()).ok_or_else(missing)
    }

    fn has_subkeys(&self, path: &str) -> bool {
        let lp = path.to_lowercase();
        self.m().keys.keys().any(|k| parent(k) == lp)
    }

    fn exists(&self, path: &str) -> bool {
        self.m().keys.contains_key(&path.to_lowercase())
    }

    fn writable(&self, path: &str) -> bool {
        self.m().admin || under(path, "HKEY_CURRENT_USER")
    }

    fn access(&self, _path: &str) -> Vec<Ace> {
        self.m().acl.clone()
    }

    fn create_key(&self, path: &str) -> io::Result<bool> {
        let mut m = self.write("create_key", path, format!("create_key {path}"))?;
        let new = !m.keys.contains_key(&path.to_lowercase());
        let mut p = path;
        while !p.is_empty() {
            m.keys.entry(p.to_lowercase()).or_insert_with(|| (p.to_string(), Vec::new()));
            p = parent(p);
        }
        Ok(new)
    }

    fn set_value(&self, path: &str, v: &Value) -> io::Result<()> {
        let mut m = self.write("set_value", path, format!("set_value {path}|{}", v.name))?;
        let mut v = v.clone();
        if m.garble {
            v.data.push(0xEE);
        }
        let list = &mut m.keys.get_mut(&path.to_lowercase()).ok_or_else(missing)?.1;
        match list.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&v.name)) {
            Some(x) => *x = v,
            None => list.push(v),
        }
        Ok(())
    }

    fn delete_value(&self, path: &str, name: &str) -> io::Result<()> {
        let mut m = self.write("delete_value", path, format!("delete_value {path}|{name}"))?;
        let list = &mut m.keys.get_mut(&path.to_lowercase()).ok_or_else(missing)?.1;
        let n = list.len();
        list.retain(|x| !x.name.eq_ignore_ascii_case(name));
        if list.len() == n { Err(missing()) } else { Ok(()) }
    }

    fn delete_tree(&self, path: &str) -> io::Result<()> {
        let mut m = self.write("delete_tree", path, format!("delete_tree {path}"))?;
        if !path.contains('\\') {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        let lp = path.to_lowercase();
        if !m.keys.contains_key(&lp) {
            return Err(missing());
        }
        m.keys.retain(|k, _| !under(k, &lp));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fake_keeps_keys_values_and_its_log() {
        let f = Fake::new();
        f.put("HKEY_CURRENT_USER\\Software\\B", vec![Value::dword("x", 1)]).put("HKEY_CURRENT_USER\\Software\\a", vec![]);
        assert_eq!(sorted_subkeys(&f, "HKEY_CURRENT_USER\\Software").unwrap(), vec!["a", "B"]);
        assert!(f.has_subkeys("HKEY_CURRENT_USER") && !f.has_subkeys("HKEY_CURRENT_USER\\Software\\a"));
        assert!(f.create_key("HKEY_CURRENT_USER\\Software\\a\\c").unwrap());
        assert!(!f.create_key("hkey_current_user\\software\\A").unwrap());
        f.set_value("HKEY_CURRENT_USER\\Software\\B", &Value::dword("X", 2)).unwrap();
        assert_eq!(f.values("HKEY_CURRENT_USER\\Software\\B").unwrap(), vec![Value::dword("X", 2)]);
        let s = sections(&f, "HKEY_CURRENT_USER\\Software", true).unwrap();
        assert_eq!(s.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["HKEY_CURRENT_USER\\Software", "HKEY_CURRENT_USER\\Software\\a", "HKEY_CURRENT_USER\\Software\\a\\c", "HKEY_CURRENT_USER\\Software\\B"]);
        f.delete_tree("HKEY_CURRENT_USER\\Software\\a").unwrap();
        assert!(!f.exists("HKEY_CURRENT_USER\\Software\\a\\c"));
        assert_eq!(f.log().len(), 4);
        assert_eq!(f.set_value("HKEY_LOCAL_MACHINE", &Value::dword("x", 1)).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        f.fail("delete_value");
        assert!(f.delete_value("HKEY_CURRENT_USER\\Software\\B", "X").is_err());
    }
}
