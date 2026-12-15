//! A value of the registry as bytes, and what is read from them: the text of the table, which editor may change them, the numbers of
//! the number editor. The bytes are the truth: a value is written back exactly as it was read unless an editor changed it, and an
//! editor is only offered when its text gives back the very same bytes.

pub const REG_NONE: u32 = 0;
pub const REG_SZ: u32 = 1;
pub const REG_EXPAND_SZ: u32 = 2;
pub const REG_BINARY: u32 = 3;
pub const REG_DWORD: u32 = 4;
pub const REG_MULTI_SZ: u32 = 7;
pub const REG_QWORD: u32 = 11;

/// The five roots, in the tree's order.
pub const ROOTS: [&str; 5] = ["HKEY_CLASSES_ROOT", "HKEY_CURRENT_USER", "HKEY_LOCAL_MACHINE", "HKEY_USERS", "HKEY_CURRENT_CONFIG"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    /// "" is the key's default value.
    pub name: String,
    pub kind: u32,
    pub data: Vec<u8>,
}

impl Value {
    pub fn new(name: &str, kind: u32, data: Vec<u8>) -> Self {
        Self { name: name.into(), kind, data }
    }
    pub fn sz(name: &str, s: &str) -> Self {
        Self::new(name, REG_SZ, sz_bytes(s))
    }
    pub fn dword(name: &str, v: u32) -> Self {
        Self::new(name, REG_DWORD, v.to_le_bytes().to_vec())
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// paths

/// The full name of a root from its short one or itself (`HKCU`, `hkey_current_user`); None for anything else.
pub fn root_name(s: &str) -> Option<&'static str> {
    let u = s.to_ascii_uppercase();
    let short = ["HKCR", "HKCU", "HKLM", "HKU", "HKCC"];
    ROOTS.iter().zip(short).find(|(r, s)| u == **r || u == *s).map(|(r, _)| *r)
}

/// A path as the user may type it (`Computer\HKCU\Software\`, `hklm/software`) in its full form, or None when its root is not one.
pub fn normalize(p: &str) -> Option<String> {
    let p = p.trim().replace('/', "\\");
    let p = p.trim_matches('\\');
    let p = ["Computer\\", "Компьютер\\"].iter().find_map(|c| p.get(..c.len()).filter(|h| h.eq_ignore_ascii_case(c)).map(|_| &p[c.len()..])).unwrap_or(p);
    let (head, rest) = p.split_once('\\').unwrap_or((p, ""));
    let root = root_name(head)?;
    let rest: Vec<&str> = rest.split('\\').filter(|s| !s.is_empty()).collect();
    Some(if rest.is_empty() { root.into() } else { format!("{root}\\{}", rest.join("\\")) })
}

pub fn parent(p: &str) -> &str {
    p.rfind('\\').map_or("", |i| &p[..i])
}

pub fn leaf(p: &str) -> &str {
    p.rfind('\\').map_or(p, |i| &p[i + 1..])
}

/// How deep a key is: a root is 0.
pub fn depth(p: &str) -> usize {
    p.matches('\\').count()
}

/// `p` is `top` or lies under it (case does not matter, as in the registry).
pub fn under(p: &str, top: &str) -> bool {
    p.len() >= top.len() && p[..top.len()].eq_ignore_ascii_case(top) && (p.len() == top.len() || p.as_bytes()[top.len()] == b'\\')
}

/// The short form for the menus: HKCU\Software.
pub fn short(p: &str) -> String {
    let (head, rest) = p.split_once('\\').unwrap_or((p, ""));
    let s = match head {
        "HKEY_CLASSES_ROOT" => "HKCR",
        "HKEY_CURRENT_USER" => "HKCU",
        "HKEY_LOCAL_MACHINE" => "HKLM",
        "HKEY_USERS" => "HKU",
        "HKEY_CURRENT_CONFIG" => "HKCC",
        h => h,
    };
    if rest.is_empty() { s.into() } else { format!("{s}\\{rest}") }
}

/// A name a new or renamed key or value may have: not empty, no backslash, at most 255 characters.
pub fn name_ok(n: &str) -> bool {
    !n.trim().is_empty() && !n.contains('\\') && n.chars().count() <= 255
}

// ---------------------------------------------------------------------------------------------------------------------
// strings

pub fn sz_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn units(b: &[u8]) -> Vec<u16> {
    b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect()
}

/// The text of string data up to its first NUL (what Windows shows), whatever the bytes are.
pub fn sz_text(b: &[u8]) -> String {
    let u = units(b);
    let end = u.iter().position(|&c| c == 0).unwrap_or(u.len());
    String::from_utf16_lossy(&u[..end])
}

/// The text of string data when writing it back gives the same bytes: an even length, one NUL at the end and none before it, valid
/// UTF-16. Anything else is edited as bytes.
pub fn sz_exact(b: &[u8]) -> Option<String> {
    let u = units(b);
    if !b.len().is_multiple_of(2) || u.last() != Some(&0) || u[..u.len() - 1].contains(&0) {
        return None;
    }
    String::from_utf16(&u[..u.len() - 1]).ok()
}

pub fn multi_bytes(list: &[String]) -> Vec<u8> {
    let mut u: Vec<u16> = Vec::new();
    for s in list {
        u.extend(s.encode_utf16());
        u.push(0);
    }
    u.push(0);
    u.into_iter().flat_map(u16::to_le_bytes).collect()
}

/// The strings of multi-string data when writing them back gives the same bytes; an empty list is the data of two zero bytes.
pub fn multi_exact(b: &[u8]) -> Option<Vec<String>> {
    if !b.len().is_multiple_of(2) {
        return None;
    }
    let u = units(b);
    let body = u.strip_suffix(&[0])?;
    let list: Vec<String> = if body.is_empty() { Vec::new() } else { body.strip_suffix(&[0])?.split(|&c| c == 0).map(String::from_utf16).collect::<Result<_, _>>().ok()? };
    (multi_bytes(&list) == b).then_some(list)
}

/// The strings of any multi-string data, for the table: split at each NUL, the empty end dropped.
fn multi_loose(b: &[u8]) -> Vec<String> {
    let u = units(b);
    u.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

// ---------------------------------------------------------------------------------------------------------------------
// what the table shows

/// The name in the Type column.
pub fn type_name(kind: u32) -> String {
    match kind {
        REG_NONE => "REG_NONE".into(),
        REG_SZ => "REG_SZ".into(),
        REG_EXPAND_SZ => "REG_EXPAND_SZ".into(),
        REG_BINARY => "REG_BINARY".into(),
        REG_DWORD => "REG_DWORD".into(),
        5 => "REG_DWORD_BIG_ENDIAN".into(),
        6 => "REG_LINK".into(),
        REG_MULTI_SZ => "REG_MULTI_SZ".into(),
        8 => "REG_RESOURCE_LIST".into(),
        9 => "REG_FULL_RESOURCE_DESCRIPTOR".into(),
        10 => "REG_RESOURCE_REQUIREMENTS_LIST".into(),
        REG_QWORD => "REG_QWORD".into(),
        k => format!("0x{k:x}"),
    }
}

/// The badge before a name and its hue (`TB` of the mockup).
pub fn badge(kind: u32) -> (&'static str, f32) {
    match kind {
        REG_SZ => ("ab", 235.0),
        REG_EXPAND_SZ => ("%ab", 205.0),
        REG_DWORD => ("32", 155.0),
        REG_QWORD => ("64", 120.0),
        REG_MULTI_SZ => ("ab+", 285.0),
        REG_BINARY => ("01", 30.0),
        _ => ("··", 260.0),
    }
}

pub fn hex_bytes(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
}

/// The integer of four or eight bytes.
pub fn number(v: &Value) -> Option<u64> {
    match (v.kind, v.data.len()) {
        (REG_DWORD, 4) => Some(u64::from(u32::from_le_bytes(v.data[..4].try_into().ok()?))),
        (REG_QWORD, 8) => Some(u64::from_le_bytes(v.data[..8].try_into().ok()?)),
        _ => None,
    }
}

/// The Data column (at most 300 characters, as the spec asks); None for "(value not set)", a default value without data.
pub fn data_text(v: &Value) -> Option<String> {
    if v.name.is_empty() && v.data.is_empty() && v.kind == REG_SZ {
        return None;
    }
    let t = match v.kind {
        REG_SZ | REG_EXPAND_SZ => sz_text(&v.data),
        REG_DWORD | REG_QWORD if number(v).is_some() => {
            let n = number(v).unwrap_or(0);
            if v.kind == REG_DWORD { format!("0x{n:08x} ({n})") } else { format!("0x{n:016x} ({n})") }
        }
        REG_MULTI_SZ => multi_loose(&v.data).join("  ·  "),
        _ if v.data.is_empty() => String::new(),
        _ => hex_bytes(&v.data[..v.data.len().min(100)]),
    };
    Some(t.chars().take(300).collect())
}

// ---------------------------------------------------------------------------------------------------------------------
// the editors

/// Which editor a value gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditAs {
    Text,
    Number,
    Multi,
    Bytes,
    /// REG_NONE and types we do not know: shown and kept, not edited.
    Not,
}

pub fn edit_as(v: &Value) -> EditAs {
    match v.kind {
        REG_SZ | REG_EXPAND_SZ if sz_exact(&v.data).is_some() || v.data.is_empty() => EditAs::Text,
        REG_DWORD | REG_QWORD if number(v).is_some() => EditAs::Number,
        REG_MULTI_SZ if multi_exact(&v.data).is_some() || v.data.is_empty() => EditAs::Multi,
        REG_SZ | REG_EXPAND_SZ | REG_DWORD | REG_QWORD | REG_MULTI_SZ | REG_BINARY => EditAs::Bytes,
        _ => EditAs::Not,
    }
}

/// What a number in the editor is wrong with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumErr {
    Empty,
    Digits,
    /// Above the maximum of the type.
    Big,
}

/// The number typed in hexadecimal or decimal, for a value of `bits` (32 or 64).
pub fn parse_num(s: &str, hex: bool, bits: u32) -> Result<u64, NumErr> {
    let s = s.trim();
    if s.is_empty() {
        return Err(NumErr::Empty);
    }
    if !s.chars().all(|c| if hex { c.is_ascii_hexdigit() } else { c.is_ascii_digit() }) {
        return Err(NumErr::Digits);
    }
    // leading zeros do not count towards the length a u128 can hold
    let digits = s.trim_start_matches('0');
    let n = if digits.is_empty() { Ok(0) } else { u128::from_str_radix(digits, if hex { 16 } else { 10 }) };
    let max = if bits == 32 { u128::from(u32::MAX) } else { u128::from(u64::MAX) };
    match n {
        Ok(n) if n <= max => Ok(n as u64),
        _ => Err(NumErr::Big),
    }
}

pub fn num_bytes(n: u64, bits: u32) -> Vec<u8> {
    if bits == 32 { (n as u32).to_le_bytes().to_vec() } else { n.to_le_bytes().to_vec() }
}

/// The hexadecimal grid: the bytes, the cell the caret is in (`len` is the "+" after the last) and the first digit of a byte being typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hex {
    pub bytes: Vec<u8>,
    pub cur: usize,
    pub hi: Option<u8>,
}

impl Hex {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes, cur: 0, hi: None }
    }

    /// A key of the grid (`vk`, and the hexadecimal digit it types if it is one); true when it was one of the grid's.
    pub fn key(&mut self, vk: u32, digit: Option<u8>) -> bool {
        let n = self.bytes.len();
        match (vk, digit) {
            (_, Some(d)) => match self.hi.take() {
                None => self.hi = Some(d),
                Some(h) => {
                    let b = h << 4 | d;
                    if self.cur < n { self.bytes[self.cur] = b } else { self.bytes.push(b) }
                    self.cur += 1;
                }
            },
            (0x25, _) => (self.cur, self.hi) = (self.cur.saturating_sub(1), None),
            (0x27, _) => (self.cur, self.hi) = ((self.cur + 1).min(n), None),
            (0x26, _) => (self.cur, self.hi) = (self.cur.saturating_sub(8), None),
            (0x28, _) => (self.cur, self.hi) = ((self.cur + 8).min(n), None),
            (0x24, _) => (self.cur, self.hi) = (0, None),
            (0x23, _) => (self.cur, self.hi) = (n, None),
            (0x2E | 0x08, _) if self.hi.is_some() => self.hi = None,
            (0x2E, _) if self.cur < n => {
                self.bytes.remove(self.cur);
            }
            (0x08, _) if self.cur > 0 => {
                self.cur -= 1;
                self.bytes.remove(self.cur);
            }
            (0x2E | 0x08, _) => {}
            _ => return false,
        }
        true
    }
}

/// The digit of a typed character in the hexadecimal grid.
pub fn hex_digit(c: char) -> Option<u8> {
    c.to_digit(16).map(|d| d as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_read_as_the_user_types_them() {
        assert_eq!(normalize("Computer\\HKCU\\Software\\"), Some("HKEY_CURRENT_USER\\Software".into()));
        assert_eq!(normalize("hklm/software//x"), Some("HKEY_LOCAL_MACHINE\\software\\x".into()));
        assert_eq!(normalize("HKEY_USERS"), Some("HKEY_USERS".into()));
        assert_eq!(normalize("HKXX\\a"), None);
        assert_eq!((parent("A\\b\\c"), leaf("A\\b\\c"), depth("A\\b\\c")), ("A\\b", "c", 2));
        assert!(under("HKEY_CURRENT_USER\\Software\\X", "hkey_current_user\\software") && !under("HKEY_CURRENT_USER\\SoftwareX", "HKEY_CURRENT_USER\\Software"));
        assert_eq!(short("HKEY_LOCAL_MACHINE\\SOFTWARE"), "HKLM\\SOFTWARE");
        assert!(name_ok("New Key #1") && !name_ok("") && !name_ok("  ") && !name_ok("a\\b") && !name_ok(&"x".repeat(256)));
    }

    #[test]
    fn strings_round_trip_or_are_left_to_the_bytes() {
        assert_eq!(sz_exact(&sz_bytes("bottom")), Some("bottom".into()));
        assert_eq!(sz_exact(&sz_bytes("")), Some(String::new()));
        assert_eq!(sz_exact(b"a\0"), None, "no NUL at the end");
        assert_eq!(sz_exact(b"a\0\0\0b\0\0\0"), None, "a NUL inside");
        assert_eq!(sz_exact(b"a\0\0"), None, "an odd length");
        assert_eq!(sz_text(b"a\0\0\0b\0\0\0"), "a");
        let l: Vec<String> = ["explorer.exe", "", "notepad.exe"].map(String::from).into();
        assert_eq!(multi_exact(&multi_bytes(&l)), Some(l.clone()));
        assert_eq!(multi_exact(&[0, 0]), Some(Vec::new()));
        assert_eq!(multi_bytes(&[]), vec![0, 0]);
        assert_eq!(multi_exact(b"a\0\0\0"), None, "one NUL at the end only");
        assert_eq!(multi_exact(b"a\0\0\0\0"), None, "odd");
        assert_eq!(edit_as(&Value::new("x", REG_MULTI_SZ, b"a\0\0\0".to_vec())), EditAs::Bytes);
        assert_eq!(edit_as(&Value::new("x", REG_SZ, b"a\0b".to_vec())), EditAs::Bytes);
        assert_eq!(edit_as(&Value::new("x", REG_DWORD, vec![1, 2])), EditAs::Bytes);
        assert_eq!(edit_as(&Value::new("x", REG_NONE, vec![1, 2])), EditAs::Not);
        assert_eq!(edit_as(&Value::new("x", 0x4242, vec![])), EditAs::Not);
        assert_eq!(edit_as(&Value::dword("x", 3)), EditAs::Number);
    }

    #[test]
    fn the_table_shows_each_type() {
        assert_eq!(data_text(&Value::dword("Opacity", 85)).unwrap(), "0x00000055 (85)");
        assert_eq!(data_text(&Value::new("q", REG_QWORD, 0x0123_4567_89ab_cdefu64.to_le_bytes().to_vec())).unwrap(), "0x0123456789abcdef (81985529216486895)");
        assert_eq!(data_text(&Value::new("m", REG_MULTI_SZ, multi_bytes(&["a".into(), "b".into()]))).unwrap(), "a  ·  b");
        assert_eq!(data_text(&Value::new("b", REG_BINARY, vec![1, 0x2c])).unwrap(), "01 2C");
        assert_eq!(data_text(&Value::new("", REG_SZ, vec![])), None);
        assert_eq!(data_text(&Value::sz("x", &"y".repeat(400))).unwrap().len(), 300);
        assert_eq!(type_name(0x4242), "0x4242");
    }

    #[test]
    fn numbers_are_checked_against_their_type() {
        assert_eq!(parse_num("55", true, 32), Ok(0x55));
        assert_eq!(parse_num("85", false, 32), Ok(85));
        assert_eq!(parse_num("FFFFFFFF", true, 32), Ok(0xFFFF_FFFF));
        assert_eq!(parse_num("1FFFFFFFF", true, 32), Err(NumErr::Big));
        assert_eq!(parse_num("4294967296", false, 32), Err(NumErr::Big));
        assert_eq!(parse_num("18446744073709551615", false, 64), Ok(u64::MAX));
        assert_eq!(parse_num("18446744073709551616", false, 64), Err(NumErr::Big));
        assert_eq!(parse_num("99999999999999999999999999999999999999999", false, 64), Err(NumErr::Big));
        assert_eq!(parse_num("0000000000000000000000000000000001", true, 32), Ok(1));
        assert_eq!(parse_num("", true, 32), Err(NumErr::Empty));
        assert_eq!(parse_num("12G", true, 32), Err(NumErr::Digits));
        assert_eq!(parse_num("A", false, 32), Err(NumErr::Digits));
        assert_eq!(parse_num("-1", false, 32), Err(NumErr::Digits));
        assert_eq!(num_bytes(0x0102, 32), vec![2, 1, 0, 0]);
    }

    #[test]
    fn the_grid_types_moves_and_deletes() {
        let mut h = Hex::new(vec![1, 2, 3]);
        h.key(0, Some(0xA));
        assert_eq!(h.hi, Some(0xA));
        h.key(0, Some(0xB));
        assert_eq!((h.bytes.clone(), h.cur), (vec![0xAB, 2, 3], 1));
        h.key(0x23, None); // End: the "+" cell
        h.key(0, Some(0));
        h.key(0, Some(0xF));
        assert_eq!((h.bytes.clone(), h.cur), (vec![0xAB, 2, 3, 0x0F], 4));
        h.key(0x08, None);
        assert_eq!(h.bytes, vec![0xAB, 2, 3]);
        h.key(0x24, None);
        h.key(0x2E, None);
        assert_eq!((h.bytes.clone(), h.cur), (vec![2, 3], 0));
        h.key(0, Some(1));
        h.key(0x2E, None); // Delete with half a byte typed drops the half
        assert_eq!((h.bytes.clone(), h.hi), (vec![2, 3], None));
        assert!(!h.key(0x41, None));
        assert_eq!(hex_digit('f'), Some(15));
        assert_eq!(hex_digit('g'), None);
    }
}
