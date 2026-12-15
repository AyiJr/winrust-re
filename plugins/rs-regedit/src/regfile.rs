//! .reg files: what regedit writes, byte for byte (UTF-16 LE with its BOM, "Windows Registry Editor Version 5.00", `dword:`, `hex:`,
//! `hex(2):`, `hex(7):`, `hex(b):`, hex lines wrapped before column 80 with a backslash and two spaces), and our own reader of them, which
//! turns a file into the list of what it would change. Import, restore and the check of every backup go through that list.
use crate::model::{self, REG_BINARY, REG_DWORD, REG_SZ, Value};

pub const HEADER: &str = "Windows Registry Editor Version 5.00";

/// One step of a file: a key made (or kept), a key removed with all inside it, a value set, a value removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Key(String),
    DeleteKey(String),
    Set(String, Value),
    DeleteValue(String, String),
}

/// A key and its values: what an export writes, in the order given (a key before what is under it).
pub type Section = (String, Vec<Value>);

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// regedit's hex data: `xx,` until the line reaches 77 characters, then `\`, a line break and two spaces.
fn hex_data(out: &mut String, mut line: usize, data: &[u8]) {
    for (i, b) in data.iter().enumerate() {
        out.push_str(&format!("{b:02x}"));
        if i + 1 == data.len() {
            break;
        }
        out.push(',');
        line += 3;
        if line >= 77 {
            out.push_str("\\\r\n  ");
            line = 2;
        }
    }
}

/// One value's line(s), with the line break.
pub fn value_line(v: &Value) -> String {
    let mut out = if v.name.is_empty() { "@=".to_string() } else { format!("\"{}\"=", esc(&v.name)) };
    let line = out.encode_utf16().count();
    match (v.kind, model::sz_exact(&v.data)) {
        (REG_SZ, Some(s)) if !s.contains(['\r', '\n']) => out += &format!("\"{}\"", esc(&s)),
        (REG_DWORD, _) if v.data.len() == 4 => out += &format!("dword:{:08x}", u32::from_le_bytes([v.data[0], v.data[1], v.data[2], v.data[3]])),
        (kind, _) => {
            let prefix = if kind == REG_BINARY { "hex:".to_string() } else { format!("hex({kind:x}):") };
            out += &prefix;
            hex_data(&mut out, line + prefix.len(), &v.data);
        }
    }
    out + "\r\n"
}

/// The text of a file of `sections`.
pub fn export_text(sections: &[Section]) -> String {
    let mut s = format!("{HEADER}\r\n\r\n");
    for (path, values) in sections {
        s += &format!("[{path}]\r\n");
        for v in values {
            s += &value_line(v);
        }
        s += "\r\n";
    }
    s
}

/// The file's bytes: UTF-16 LE after its BOM, as regedit writes.
pub fn export(sections: &[Section]) -> Vec<u8> {
    [0xFF, 0xFE].into_iter().chain(export_text(sections).encode_utf16().flat_map(u16::to_le_bytes)).collect()
}

/// What `export(sections)` does as steps, for comparing a file read back with what was meant to be in it.
pub fn sections_ops(sections: &[Section]) -> Vec<Op> {
    let mut ops = Vec::new();
    for (path, values) in sections {
        ops.push(Op::Key(path.clone()));
        ops.extend(values.iter().map(|v| Op::Set(path.clone(), v.clone())));
    }
    ops
}

// ---------------------------------------------------------------------------------------------------------------------
// reading

/// What is wrong with a file: the line (from 1) and what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bad {
    pub line: usize,
    pub why: &'static str,
}

/// The text of a file: UTF-16 LE with a BOM (version 5), else UTF-8 or the 8-bit text of REGEDIT4 files.
pub fn decode(b: &[u8]) -> String {
    if let Some(rest) = b.strip_prefix(&[0xFF, 0xFE]) {
        let u: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return String::from_utf16_lossy(&u);
    }
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    // ponytail: the 8-bit files of REGEDIT4 are read as Latin-1, not in the machine's ANSI code page
    String::from_utf8(b.to_vec()).unwrap_or_else(|_| b.iter().map(|&c| char::from(c)).collect())
}

/// A quoted string from the first `"` of `s`: its text and what follows the closing quote.
fn quoted(s: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut it = s.strip_prefix('"')?.char_indices();
    while let Some((i, c)) = it.next() {
        match c {
            '"' => return Some((out, &s[i + 2..])),
            '\\' => match it.next() {
                Some((_, '\\')) => out.push('\\'),
                Some((_, '"')) => out.push('"'),
                Some((_, o)) => {
                    out.push('\\');
                    out.push(o);
                }
                None => return None,
            },
            c => out.push(c),
        }
    }
    None
}

fn hex_list(s: &str) -> Option<Vec<u8>> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if s.is_empty() {
        return Some(Vec::new());
    }
    s.split(',').map(|x| if x.len() == 2 { u8::from_str_radix(x, 16).ok() } else { None }).collect()
}

/// The data after `=`: a value, or None for `-` (remove it).
fn data(d: &str, name: &str, v4: bool) -> Result<Option<Value>, &'static str> {
    if d == "-" {
        return Ok(None);
    }
    if d.starts_with('"') {
        let (s, rest) = quoted(d).ok_or("a string without its closing quote")?;
        return if rest.trim().is_empty() { Ok(Some(Value::sz(name, &s))) } else { Err("something after the string") };
    }
    if let Some(h) = d.strip_prefix("dword:") {
        let n = (h.len() == 8).then(|| u32::from_str_radix(h, 16).ok()).flatten().ok_or("a dword is eight hexadecimal digits")?;
        return Ok(Some(Value::dword(name, n)));
    }
    let (kind, body) = if let Some(b) = d.strip_prefix("hex:") {
        (REG_BINARY, b)
    } else {
        let r = d.strip_prefix("hex(").ok_or("not a string, a dword or hex")?;
        let (k, b) = r.split_once("):").ok_or("hex( without its ):")?;
        (u32::from_str_radix(k, 16).map_err(|_| "the type in hex( ) is not a number")?, b)
    };
    let mut bytes = hex_list(body).ok_or("hex bytes are two digits each, with commas between")?;
    if v4 && matches!(kind, 1 | 2 | 7) {
        // REGEDIT4 kept these as 8-bit text: Windows stores them as UTF-16
        bytes = bytes.iter().flat_map(|&c| [c, 0]).collect();
    }
    Ok(Some(Value::new(name, kind, bytes)))
}

/// The steps of a file, or the first line that is not one.
pub fn parse(text: &str) -> Result<Vec<Op>, Bad> {
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    let first = lines.iter().position(|l| !l.trim().is_empty()).unwrap_or(0);
    let v4 = match lines.get(first).map(|l| l.trim()) {
        Some(HEADER) => false,
        Some("REGEDIT4") => true,
        _ => return Err(Bad { line: first + 1, why: "not a registry file" }),
    };
    let mut ops = Vec::new();
    let mut key: Option<String> = None;
    let mut i = first + 1;
    while i < lines.len() {
        let at = i + 1;
        let mut line = lines[i].trim().to_string();
        i += 1;
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        let bad = |why| Bad { line: at, why };
        if let Some(inner) = line.strip_prefix('[') {
            let inner = inner.strip_suffix(']').ok_or_else(|| bad("a key without its closing ]"))?;
            let (del, p) = inner.strip_prefix('-').map_or((false, inner), |p| (true, p));
            let p = model::normalize(p).ok_or_else(|| bad("a key outside the five roots"))?;
            key = if del { ops.push(Op::DeleteKey(p)); None } else { ops.push(Op::Key(p.clone())); Some(p) };
            continue;
        }
        // a value's hex goes on over the lines that end with a backslash
        while line.ends_with('\\') && line.contains("=hex") && i < lines.len() {
            line.pop();
            line += lines[i].trim();
            i += 1;
        }
        let k = key.clone().ok_or_else(|| bad("a value before any key"))?;
        let (name, rest) = if let Some(r) = line.strip_prefix('@') { (String::new(), r) } else { quoted(&line).ok_or_else(|| bad("a value's name must be quoted"))? };
        let d = rest.strip_prefix('=').ok_or_else(|| bad("no = after the name"))?;
        match data(d.trim(), &name, v4).map_err(bad)? {
            Some(v) => ops.push(Op::Set(k, v)),
            None => ops.push(Op::DeleteValue(k, name)),
        }
    }
    Ok(ops)
}

/// What an import says before it asks: how many keys and values, how much it removes, and the key all of it lies under.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub keys: usize,
    pub values: usize,
    pub removes: usize,
    pub under: String,
}

pub fn summary(ops: &[Op]) -> Summary {
    let mut s = Summary::default();
    let mut common: Option<Vec<String>> = None;
    for op in ops {
        let p = match op {
            Op::Key(p) => {
                s.keys += 1;
                p
            }
            Op::Set(p, _) => {
                s.values += 1;
                p
            }
            Op::DeleteKey(p) | Op::DeleteValue(p, _) => {
                s.removes += 1;
                p
            }
        };
        let parts: Vec<String> = p.split('\\').map(str::to_string).collect();
        common = Some(match common {
            None => parts,
            Some(c) => c.into_iter().zip(parts).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).map(|(a, _)| a).collect(),
        });
    }
    s.under = common.unwrap_or_default().join("\\");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{REG_EXPAND_SZ, REG_MULTI_SZ, REG_NONE, REG_QWORD, multi_bytes, sz_bytes};

    fn sample() -> Vec<Section> {
        let bar = "HKEY_CURRENT_USER\\Software\\WinRust\\Bar".to_string();
        vec![
            (
                bar.clone(),
                vec![
                    Value::sz("", ""),
                    Value::dword("AutoHide", 1),
                    Value::new("InstallDir", REG_EXPAND_SZ, sz_bytes("%LOCALAPPDATA%\\WinRust")),
                    Value::new("LastRun", REG_QWORD, 0x0123_4567_89ab_cdefu64.to_le_bytes().to_vec()),
                    Value::new("Layout", REG_BINARY, vec![1, 0, 0, 0, 0x2c, 1, 0, 0, 0x80, 7, 0, 0, 0x30, 0, 0, 0, 0x57, 0x52, 0x42, 0x41, 0x52, 0]),
                    Value::new("PinnedApps", REG_MULTI_SZ, multi_bytes(&["a.exe".into(), "b.exe".into()])),
                    Value::sz("Say", "a \"quote\" and C:\\"),
                ],
            ),
            (bar + "\\Widgets", vec![]),
        ]
    }

    #[test]
    fn an_export_is_what_regedit_writes() {
        let want = concat!(
            "Windows Registry Editor Version 5.00\r\n",
            "\r\n",
            "[HKEY_CURRENT_USER\\Software\\WinRust\\Bar]\r\n",
            "@=\"\"\r\n",
            "\"AutoHide\"=dword:00000001\r\n",
            "\"InstallDir\"=hex(2):25,00,4c,00,4f,00,43,00,41,00,4c,00,41,00,50,00,50,00,44,\\\r\n",
            "  00,41,00,54,00,41,00,25,00,5c,00,57,00,69,00,6e,00,52,00,75,00,73,00,74,00,\\\r\n",
            "  00,00\r\n",
            "\"LastRun\"=hex(b):ef,cd,ab,89,67,45,23,01\r\n",
            "\"Layout\"=hex:01,00,00,00,2c,01,00,00,80,07,00,00,30,00,00,00,57,52,42,41,52,00\r\n",
            "\"PinnedApps\"=hex(7):61,00,2e,00,65,00,78,00,65,00,00,00,62,00,2e,00,65,00,78,\\\r\n",
            "  00,65,00,00,00,00,00\r\n",
            "\"Say\"=\"a \\\"quote\\\" and C:\\\\\"\r\n",
            "\r\n",
            "[HKEY_CURRENT_USER\\Software\\WinRust\\Bar\\Widgets]\r\n",
            "\r\n",
        );
        assert_eq!(export_text(&sample()), want);
        let b = export(&sample());
        assert_eq!(&b[..4], &[0xFF, 0xFE, b'W', 0]);
        assert_eq!(decode(&b), want);
    }

    #[test]
    fn a_long_binary_wraps_as_regedit_wraps_it() {
        // 11 characters of "Data"=hex: then 22 bytes reach column 77: 25 bytes on every line after
        let v = Value::new("Data", REG_BINARY, (0..60).collect());
        let t = value_line(&v);
        let lines: Vec<&str> = t.trim_end().split("\r\n").collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].len(), 78);
        assert!(lines[0].starts_with("\"Data\"=hex:00,01,") && lines[0].ends_with("15,\\"));
        assert_eq!(lines[1], format!("  {},\\", (22..47).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(",")));
        assert_eq!(lines[2], format!("  {}", (47..60).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(",")));
        assert_eq!(value_line(&Value::new("e", REG_BINARY, vec![])), "\"e\"=hex:\r\n");
        assert_eq!(value_line(&Value::new("n", REG_NONE, vec![])), "\"n\"=hex(0):\r\n");
        // a string of no bytes at all (not even its NUL) is kept as it is: `""` would come back as two bytes
        assert_eq!(value_line(&Value::new("", REG_SZ, vec![])), "@=hex(1):\r\n");
    }

    #[test]
    fn what_is_written_is_read_back_exactly() {
        let odd = vec![
            Value::new("odd", REG_BINARY, vec![1, 2, 3]),
            Value::new("nul inside", REG_SZ, b"a\0\0\0b\0\0\0".to_vec()),
            Value::new("no end", REG_SZ, b"ab".to_vec()),
            Value::new("odd sz", REG_SZ, b"a\0b".to_vec()),
            Value::new("multi gaps", REG_MULTI_SZ, multi_bytes(&["".into(), "x".into(), "".into()])),
            Value::new("multi odd", REG_MULTI_SZ, vec![0x61, 0, 0]),
            Value::new("short dword", REG_DWORD, vec![1, 2]),
            Value::new("none", REG_NONE, vec![9, 9]),
            Value::new("unknown", 0x4242, (0..200).map(|i| i as u8).collect()),
            Value::sz("crlf", "two\r\nlines"),
            Value::sz("ünïcødé 名前", "値"),
        ];
        let mut s = sample();
        s.push(("HKEY_LOCAL_MACHINE\\SOFTWARE\\X".into(), odd));
        let ops = parse(&decode(&export(&s))).unwrap();
        assert_eq!(ops, sections_ops(&s));
    }

    #[test]
    fn a_file_is_read_with_its_deletions_and_short_roots() {
        let t = "\u{feff}Windows Registry Editor Version 5.00\r\n\r\n; a comment\r\n[HKCU\\Software\\A]\r\n\"x\"=-\r\n@=\"d\"\r\n\"h\"=hex:01, 02 ,\\\r\n   03\r\n\r\n[-HKEY_CURRENT_USER\\Software\\B]\r\n";
        assert_eq!(
            parse(t).unwrap(),
            vec![
                Op::Key("HKEY_CURRENT_USER\\Software\\A".into()),
                Op::DeleteValue("HKEY_CURRENT_USER\\Software\\A".into(), "x".into()),
                Op::Set("HKEY_CURRENT_USER\\Software\\A".into(), Value::sz("", "d")),
                Op::Set("HKEY_CURRENT_USER\\Software\\A".into(), Value::new("h", REG_BINARY, vec![1, 2, 3])),
                Op::DeleteKey("HKEY_CURRENT_USER\\Software\\B".into()),
            ]
        );
        let v4 = parse("REGEDIT4\n[HKEY_CURRENT_USER\\A]\n\"e\"=hex(2):41,00\n").unwrap();
        assert_eq!(v4[1], Op::Set("HKEY_CURRENT_USER\\A".into(), Value::new("e", 2, vec![0x41, 0, 0, 0])));
    }

    #[test]
    fn what_is_not_a_registry_file_is_refused_at_its_line() {
        let h = "Windows Registry Editor Version 5.00\r\n";
        assert_eq!(parse("hello").unwrap_err().line, 1);
        assert_eq!(parse(&format!("{h}\"x\"=\"y\"")).unwrap_err(), Bad { line: 2, why: "a value before any key" });
        assert_eq!(parse(&format!("{h}[HKEY_NOWHERE\\x]")).unwrap_err().line, 2);
        assert_eq!(parse(&format!("{h}[HKCU\\x]\n\"a\"=dword:123")).unwrap_err().line, 3);
        assert_eq!(parse(&format!("{h}[HKCU\\x]\n\"a\"=hex:1,2")).unwrap_err().line, 3);
        assert_eq!(parse(&format!("{h}[HKCU\\x]\n\"a=\"b\"")).unwrap_err().line, 3);
        assert_eq!(parse(&format!("{h}[HKCU\\x")).unwrap_err().line, 2);
    }

    #[test]
    fn the_summary_names_what_the_file_lies_under() {
        let ops = sections_ops(&sample());
        assert_eq!(summary(&ops), Summary { keys: 2, values: 7, removes: 0, under: "HKEY_CURRENT_USER\\Software\\WinRust\\Bar".into() });
        let mixed = [Op::Key("HKEY_CURRENT_USER\\A\\B".into()), Op::DeleteKey("hkey_current_user\\a\\C".into())];
        assert_eq!(summary(&mixed).under, "HKEY_CURRENT_USER\\A");
    }
}
