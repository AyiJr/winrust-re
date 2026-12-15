//! The bytes of a file and the text in the window: which encoding a file is in, and writing it back the same.
//!
//! Nothing is lost on the way in. A byte that means nothing in the file's encoding becomes the unit U+DC00 + byte (a lone half of a pair,
//! which no valid text has) and turns back into that byte on the way out. [`encode`] counts what the chosen encoding cannot hold.
use crate::buffer::{Buffer, CR, LF, Units};
use windows_sys::Win32::Globalization::{GetACP, GetLocaleInfoW, IsDBCSLeadByteEx, MB_ERR_INVALID_CHARS, MultiByteToWideChar, WC_NO_BEST_FIT_CHARS, WideCharToMultiByte};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enc {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Ansi,
}

impl Enc {
    pub const ALL: [Enc; 5] = [Enc::Utf8, Enc::Utf8Bom, Enc::Utf16Le, Enc::Utf16Be, Enc::Ansi];
    /// The name in the status bar, the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Enc::Utf8 => "UTF-8",
            Enc::Utf8Bom => "UTF-8 BOM",
            Enc::Utf16Le => "UTF-16 LE",
            Enc::Utf16Be => "UTF-16 BE",
            Enc::Ansi => "ANSI",
        }
    }
}

/// How a file is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub enc: Enc,
    /// A UTF-16 file starts with its mark. One that had none is written back without it.
    pub mark: bool,
}

impl Format {
    pub const fn new(enc: Enc) -> Self {
        Self { enc, mark: true }
    }
}

/// What was read: the text, how to write it back, and the encoding whose meaningless bytes it holds, if it has any.
pub struct Decoded {
    pub text: Buffer,
    pub format: Format,
    pub raw: Option<Enc>,
}

const ESCAPE: u16 = 0xDC00;

/// Why a file is not opened.
#[derive(Debug, PartialEq, Eq)]
pub struct Binary;

fn high(u: u16) -> bool {
    (0xD800..0xDC00).contains(&u)
}
fn low(u: u16) -> bool {
    (0xDC00..0xE000).contains(&u)
}

/// The code page "ANSI" means. A Windows set to UTF-8 everywhere still has a code page for the user's language, and that one is meant: such
/// a file is in ANSI because it is not UTF-8.
pub fn ansi_page() -> u32 {
    // SAFETY: plain queries; the second writes a number into a local of the size it is told.
    unsafe {
        let acp = GetACP();
        if acp != 65001 {
            return acp;
        }
        const USER: u32 = 0x0400; // LOCALE_USER_DEFAULT
        const PAGE: u32 = 0x1004 | 0x2000_0000; // LOCALE_IDEFAULTANSICODEPAGE | LOCALE_RETURN_NUMBER
        let mut n = 0u32;
        if GetLocaleInfoW(USER, PAGE, (&raw mut n).cast(), 2) > 0 && n != 0 && n != 65001 { n } else { 1252 }
    }
}

/// Collects units into chunks that do not end inside a pair.
#[derive(Default)]
struct Sink {
    done: Vec<Units>,
    part: Vec<u16>,
}

impl Sink {
    fn push(&mut self, u: &[u16]) {
        for piece in u.chunks(8192) {
            self.part.extend_from_slice(piece);
            if self.part.len() >= 16 * 1024 {
                // the last unit may be the first of a pair: it waits for the next piece
                let keep = self.part.pop_if(|u| *u == CR || high(*u));
                self.done.push(Units::new(&self.part));
                self.part.clear();
                self.part.extend(keep);
            }
        }
    }
    fn finish(mut self) -> Buffer {
        self.done.push(Units::new(&self.part));
        Buffer::from_chunks(self.done)
    }
}

/// UTF-16 without its mark: an even number of bytes, no zero character, and nearly every unit of one half of the bytes is zero, as in text
/// that is mostly Latin.
fn unmarked_utf16(b: &[u8]) -> Option<Enc> {
    let head = &b[..b.len().min(4096) & !1];
    if !b.len().is_multiple_of(2) || head.len() < 4 {
        return None;
    }
    let n = head.len() / 2;
    let zeros = |odd: usize| head.iter().skip(odd).step_by(2).filter(|&&c| c == 0).count();
    let (even, odd) = (zeros(0), zeros(1));
    if odd * 10 >= n * 7 && even == 0 {
        Some(Enc::Utf16Le)
    } else if even * 10 >= n * 7 && odd == 0 {
        Some(Enc::Utf16Be)
    } else {
        None
    }
}

/// The encoding of a file, by its mark, then by what its bytes can be. `Err` for a file that is not text.
pub fn detect(b: &[u8]) -> Result<Format, Binary> {
    let marked = match b {
        [0xEF, 0xBB, 0xBF, ..] => Some(Enc::Utf8Bom),
        // the mark of UTF-32 starts with that of UTF-16: such a file is full of zero characters, which is not text here
        [0xFF, 0xFE, 0, 0, ..] => return Err(Binary),
        [0xFF, 0xFE, ..] => Some(Enc::Utf16Le),
        [0xFE, 0xFF, ..] => Some(Enc::Utf16Be),
        _ => None,
    };
    if let Some(e) = marked {
        return Ok(Format::new(e));
    }
    if let Some(enc) = unmarked_utf16(b) {
        return Ok(Format { enc, mark: false });
    }
    // a zero byte near the start is no text (git's rule); further on it may be a hole a crash left in a log, and is kept
    if b[..b.len().min(8000)].contains(&0) {
        return Err(Binary);
    }
    Ok(Format::new(if std::str::from_utf8(b).is_ok() { Enc::Utf8 } else { Enc::Ansi }))
}

/// Reads a file's bytes in `f` (a mark is taken off).
pub fn decode(b: &[u8], f: Format) -> Decoded {
    let mut s = Sink::default();
    let mut raw = false;
    match f.enc {
        Enc::Utf8 | Enc::Utf8Bom => {
            let body = if f.enc == Enc::Utf8Bom { b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b) } else { b };
            let mut wide = Vec::new();
            for c in body.utf8_chunks() {
                // a piece at a time, so that no second copy of the whole text is made
                let mut rest = c.valid();
                while !rest.is_empty() {
                    let mut n = rest.len().min(16 * 1024);
                    while !rest.is_char_boundary(n) {
                        n -= 1;
                    }
                    let (a, z) = rest.split_at(n);
                    wide.clear();
                    wide.extend(a.encode_utf16());
                    s.push(&wide);
                    rest = z;
                }
                for &x in c.invalid() {
                    raw = true;
                    s.push(&[ESCAPE + u16::from(x)]);
                }
            }
        }
        Enc::Utf16Le | Enc::Utf16Be => {
            let le = f.enc == Enc::Utf16Le;
            let mark: [u8; 2] = if le { [0xFF, 0xFE] } else { [0xFE, 0xFF] };
            let body = if f.mark { b.strip_prefix(&mark).unwrap_or(b) } else { b };
            let (pairs, rest) = body.as_chunks::<2>();
            let mut wide = Vec::new();
            for p in pairs.chunks(8192) {
                wide.clear();
                wide.extend(p.iter().map(|x| if le { u16::from_le_bytes(*x) } else { u16::from_be_bytes(*x) }));
                s.push(&wide);
            }
            // half a character at the end of a cut file
            for &x in rest {
                raw = true;
                s.push(&[ESCAPE + u16::from(x)]);
            }
        }
        Enc::Ansi => {
            let page = ansi_page();
            raw = if dbcs(page) { decode_dbcs(b, page, &mut s) } else { decode_sbcs(b, page, &mut s) };
        }
    }
    Decoded { text: s.finish(), format: f, raw: raw.then_some(f.enc) }
}

fn dbcs(page: u32) -> bool {
    matches!(page, 932 | 936 | 949 | 950)
}

/// What a byte sequence is in `page`, if it is a character that is written back as the same bytes.
fn char_of(bytes: &[u8], page: u32) -> Option<u16> {
    let mut u = [0u16; 4];
    // SAFETY: the lengths are those of the slices.
    let n = unsafe { MultiByteToWideChar(page, MB_ERR_INVALID_CHARS, bytes.as_ptr(), bytes.len() as i32, u.as_mut_ptr(), u.len() as i32) };
    (n == 1 && bytes_of(u[0], page).as_deref() == Some(bytes)).then_some(u[0])
}

/// The bytes of a unit in `page`, if it has it.
fn bytes_of(u: u16, page: u32) -> Option<Vec<u8>> {
    let (mut b, mut used) = ([0u8; 8], 0i32);
    // SAFETY: the lengths are those of the locals; no best fit, so a letter that is only alike is "not there".
    let n = unsafe { WideCharToMultiByte(page, WC_NO_BEST_FIT_CHARS, &raw const u, 1, b.as_mut_ptr(), b.len() as i32, std::ptr::null(), &mut used) };
    (n > 0 && used == 0).then(|| b[..n as usize].to_vec())
}

fn sbcs_table(page: u32) -> [u16; 256] {
    std::array::from_fn(|i| if i < 128 { i as u16 } else { char_of(&[i as u8], page).unwrap_or(ESCAPE + i as u16) })
}

fn decode_sbcs(b: &[u8], page: u32, s: &mut Sink) -> bool {
    let table = sbcs_table(page);
    let mut wide = Vec::new();
    for part in b.chunks(8192) {
        wide.clear();
        wide.extend(part.iter().map(|&x| table[x as usize]));
        s.push(&wide);
    }
    b.iter().any(|&x| low(table[x as usize]))
}

fn decode_dbcs(b: &[u8], page: u32, s: &mut Sink) -> bool {
    let (mut i, mut raw) = (0, false);
    let mut seen = std::collections::HashMap::new();
    let mut wide = Vec::new();
    while i < b.len() {
        let x = b[i];
        if x < 0x80 {
            wide.push(u16::from(x));
            i += 1;
        } else {
            // SAFETY: a plain query.
            let two = unsafe { IsDBCSLeadByteEx(page, x) } != 0 && i + 1 < b.len();
            let seq = &b[i..i + 1 + usize::from(two)];
            match *seen.entry(seq).or_insert_with(|| char_of(seq, page)) {
                Some(u) => {
                    wide.push(u);
                    i += seq.len();
                }
                None => {
                    raw = true;
                    wide.push(ESCAPE + u16::from(x));
                    i += 1;
                }
            }
        }
        if wide.len() >= 8192 {
            s.push(&wide);
            wide.clear();
        }
    }
    s.push(&wide);
    raw
}

/// The characters an encoding cannot hold: how many, and the first of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    pub count: usize,
    pub first: String,
}

impl Lost {
    fn add(&mut self, c: Option<char>) {
        if self.count == 0 {
            self.first = c.unwrap_or(char::REPLACEMENT_CHARACTER).to_string();
        }
        self.count += 1;
    }
}

/// The bytes of a file for `text` in `f`. What does not fit is a question mark (U+FFFD in Unicode) and is counted. `raw`: the encoding
/// whose bytes without a meaning the text holds (see [`decode`]); they go back out in that one only, in another they would spoil the file.
pub fn encode(text: &Buffer, f: Format, raw: Option<Enc>) -> (Vec<u8>, Lost) {
    let kind = |e: Enc| match e {
        Enc::Utf8 | Enc::Utf8Bom => 0,
        Enc::Utf16Le | Enc::Utf16Be => 1,
        Enc::Ansi => 2,
    };
    let own = raw.is_some_and(|e| kind(e) == kind(f.enc));
    let foreign = raw.is_some_and(|e| kind(e) != 1) && !own;
    let mut out = Vec::with_capacity(text.len() + text.len() / 8 + 3);
    let mut lost = Lost::default();
    match f.enc {
        Enc::Utf8Bom => out.extend(b"\xEF\xBB\xBF"),
        Enc::Utf16Le if f.mark => out.extend([0xFF, 0xFE]),
        Enc::Utf16Be if f.mark => out.extend([0xFE, 0xFF]),
        _ => {}
    }
    let page = if f.enc == Enc::Ansi { ansi_page() } else { 0 };
    let mut seen: std::collections::HashMap<u16, Option<Vec<u8>>> = std::collections::HashMap::new();
    let len = text.len();
    let mut at = 0;
    for chunk in text.chunks() {
        at += chunk.len();
        if let (Units::Narrow(v), Enc::Utf8 | Enc::Utf8Bom) = (chunk, f.enc)
            && v.is_ascii()
        {
            out.extend_from_slice(v);
            continue;
        }
        let v = chunk.to_vec();
        let mut i = 0;
        while i < v.len() {
            let u = v[i];
            i += 1;
            // the odd byte at the end of a cut UTF-16 file: its unit may look like the second half of the character before it
            let tail = |i: usize| own && kind(f.enc) == 1 && at == len && i + 1 == v.len() && (ESCAPE..ESCAPE + 256).contains(&v[i]);
            let pair = high(u) && v.get(i).copied().is_some_and(low) && !tail(i);
            let c = if pair {
                i += 1;
                char::decode_utf16([u, v[i - 1]]).next().and_then(Result::ok)
            } else {
                char::from_u32(u32::from(u))
            };
            let escaped = !pair && (ESCAPE..ESCAPE + 256).contains(&u);
            let byte = (escaped && own && (kind(f.enc) != 1 || tail(i - 1))).then_some((u & 255) as u8);
            match f.enc {
                Enc::Utf8 | Enc::Utf8Bom => match (c, byte) {
                    (Some(c), _) => out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
                    (None, Some(b)) => out.push(b),
                    (None, None) => {
                        lost.add(None);
                        out.extend_from_slice("\u{FFFD}".as_bytes());
                    }
                },
                Enc::Utf16Le | Enc::Utf16Be => {
                    let units = if pair { &v[i - 2..i] } else { &v[i - 1..i] };
                    if let Some(b) = byte {
                        out.push(b);
                        continue;
                    }
                    if escaped && foreign {
                        lost.add(None);
                    }
                    for u in units {
                        out.extend(if f.enc == Enc::Utf16Le { u.to_le_bytes() } else { u.to_be_bytes() });
                    }
                }
                Enc::Ansi => {
                    if let Some(b) = byte {
                        out.push(b);
                    } else if !pair && u < 0x80 {
                        out.push(u as u8);
                    } else {
                        let bytes = if pair { None } else { seen.entry(u).or_insert_with(|| bytes_of(u, page)).as_deref() };
                        match bytes {
                            Some(b) => out.extend_from_slice(b),
                            None => {
                                lost.add(c);
                                out.push(b'?');
                            }
                        }
                    }
                }
            }
        }
    }
    (out, lost)
}

/// The line ends of a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eol {
    Crlf,
    Lf,
    Cr,
}

impl Eol {
    pub fn name(self) -> &'static str {
        match self {
            Eol::Crlf => "Windows (CRLF)",
            Eol::Lf => "Unix (LF)",
            Eol::Cr => "Macintosh (CR)",
        }
    }
    pub fn units(self) -> &'static [u16] {
        match self {
            Eol::Crlf => &[CR, LF],
            Eol::Lf => &[LF],
            Eol::Cr => &[CR],
        }
    }
    /// The kind most lines of `b` end with; Windows' own for a text of one line.
    pub fn of(b: &Buffer) -> Eol {
        let e = b.ends();
        if e.total() == 0 || (e.crlf >= e.lf && e.crlf >= e.cr) {
            Eol::Crlf
        } else if e.lf >= e.cr {
            Eol::Lf
        } else {
            Eol::Cr
        }
    }
    /// Every line end of `t` made this one.
    pub fn apply(self, t: &[u16]) -> Vec<u16> {
        let mut v = Vec::with_capacity(t.len() + 16);
        let mut i = 0;
        while i < t.len() {
            if t[i] == CR || t[i] == LF {
                i += usize::from(t[i] == CR && t.get(i + 1) == Some(&LF));
                v.extend_from_slice(self.units());
            } else {
                v.push(t[i]);
            }
            i += 1;
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::tests::Rng;

    fn back(b: &[u8]) -> (Format, Vec<u8>, Lost) {
        let f = detect(b).expect("text");
        let d = decode(b, f);
        let (out, lost) = encode(&d.text, d.format, d.raw);
        (f, out, lost)
    }

    fn utf16(s: &str, le: bool) -> Vec<u8> {
        s.encode_utf16().flat_map(|u| if le { u.to_le_bytes() } else { u.to_be_bytes() }).collect()
    }

    #[test]
    fn each_encoding_is_told_apart_and_written_back_byte_for_byte() {
        let s = "Привет, 世界 \u{1F600}\r\nline\nlast\r";
        let mark = |m: &[u8], b: Vec<u8>| [m, &b].concat();
        for (b, want) in [
            (s.as_bytes().to_vec(), Format::new(Enc::Utf8)),
            (mark(b"\xEF\xBB\xBF", s.as_bytes().to_vec()), Format::new(Enc::Utf8Bom)),
            (mark(&[0xFF, 0xFE], utf16(s, true)), Format::new(Enc::Utf16Le)),
            (mark(&[0xFE, 0xFF], utf16(s, false)), Format::new(Enc::Utf16Be)),
            (utf16("plain text\r\n", true), Format { enc: Enc::Utf16Le, mark: false }),
            (utf16("plain text\r\n", false), Format { enc: Enc::Utf16Be, mark: false }),
            (b"caf\xE9 \x80".to_vec(), Format::new(Enc::Ansi)),
            (Vec::new(), Format::new(Enc::Utf8)),
            (b"\xEF\xBB\xBF".to_vec(), Format::new(Enc::Utf8Bom)),
            (vec![0xFF, 0xFE], Format::new(Enc::Utf16Le)),
        ] {
            let (f, out, lost) = back(&b);
            assert_eq!((f, lost.count), (want, 0), "{b:?}");
            assert_eq!(out, b);
        }
    }

    #[test]
    fn bytes_without_a_meaning_survive_in_every_encoding() {
        let mut r = Rng(99);
        for n in 0..300 {
            let len = r.next(if n % 50 == 0 { 70_000 } else { 40 });
            let b: Vec<u8> = (0..len).map(|_| r.next(256) as u8).collect();
            for f in Enc::ALL.map(Format::new).into_iter().chain([Format { enc: Enc::Utf16Le, mark: false }]) {
                // what a file in that encoding starts with
                let m: &[u8] = match (f.enc, f.mark) {
                    (Enc::Utf8Bom, _) => b"\xEF\xBB\xBF",
                    (Enc::Utf16Le, true) => &[0xFF, 0xFE],
                    (Enc::Utf16Be, _) => &[0xFE, 0xFF],
                    _ => b"",
                };
                let file = [m, &b[..]].concat();
                let d = decode(&file, f);
                let (out, _) = encode(&d.text, f, d.raw);
                assert!(out == file, "{f:?}: {file:?}");
            }
        }
    }

    #[test]
    fn the_double_byte_pages_keep_every_sequence() {
        // the pages of Japanese, Chinese and Korean, whatever this machine's own is
        let mut r = Rng(3);
        for page in [932, 936, 949, 950] {
            let b: Vec<u8> = (0..6000).map(|_| r.next(256) as u8).collect();
            let mut s = Sink::default();
            decode_dbcs(&b, page, &mut s);
            let mut out = Vec::new();
            for u in s.finish().read(0..b.len()) {
                if low(u) { out.push((u & 255) as u8) } else { out.extend(bytes_of(u, page).unwrap()) }
            }
            assert!(out == b, "page {page}");
        }
    }

    #[test]
    fn what_does_not_fit_is_counted_and_named() {
        let t = Buffer::from_units(&"a → b → \u{1F600} é".encode_utf16().collect::<Vec<_>>());
        let (out, lost) = encode(&t, Format::new(Enc::Ansi), None);
        assert_eq!(lost, Lost { count: if bytes_of(0xE9, ansi_page()).is_some() { 3 } else { 4 }, first: "→".into() });
        assert_eq!(&out[..9], b"a ? b ? ?");
        assert_eq!(encode(&t, Format::new(Enc::Utf8), None).1.count, 0);
        // a lone half of a pair fits only in UTF-16
        let half = Buffer::from_units(&[0xD83D, 97]);
        assert_eq!(encode(&half, Format::new(Enc::Utf16Be), None), (vec![0xFE, 0xFF, 0xD8, 0x3D, 0, 97], Lost::default()));
        assert_eq!(encode(&half, Format::new(Enc::Utf8), None).1.count, 1);
        // a byte without a meaning would make a UTF-8 file no UTF-8: it is lost there, and said to be
        let odd = Buffer::from_units(&[97, 0xDC81]);
        assert_eq!(encode(&odd, Format::new(Enc::Ansi), Some(Enc::Ansi)), (vec![97, 0x81], Lost::default()));
        assert_eq!(encode(&odd, Format::new(Enc::Utf8), Some(Enc::Ansi)).1.count, 1);
    }

    #[test]
    fn a_program_is_not_text_and_a_hole_in_a_long_log_is() {
        assert_eq!(detect(b"MZ\x90\0\x03\0\0\0\x04\0"), Err(Binary));
        assert_eq!(detect(&[0xFF, 0xFE, 0, 0, 65, 0, 0, 0]), Err(Binary));
        let mut log = b"2026-12-15 start\r\n".repeat(600);
        log.extend([0; 4096]);
        log.extend(b"after\r\n");
        let (f, out, _) = back(&log);
        assert_eq!(f.enc, Enc::Utf8);
        assert!(out == log);
    }

    #[test]
    fn line_ends_are_named_by_the_most_and_made_alike_only_on_demand() {
        let b = |s: &str| Buffer::from_units(&s.encode_utf16().collect::<Vec<_>>());
        assert_eq!(Eol::of(&b("one line")), Eol::Crlf);
        assert_eq!(Eol::of(&b("a\nb\nc\r\n")), Eol::Lf);
        assert_eq!(Eol::of(&b("a\rb\r")), Eol::Cr);
        let mixed: Vec<u16> = "a\r\nb\nc\rd".encode_utf16().collect();
        assert_eq!(String::from_utf16(&Eol::Lf.apply(&mixed)).unwrap(), "a\nb\nc\nd");
        assert_eq!(String::from_utf16(&Eol::Crlf.apply(&mixed)).unwrap(), "a\r\nb\r\nc\r\nd");
    }
}
