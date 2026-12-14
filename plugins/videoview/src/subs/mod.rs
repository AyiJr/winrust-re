//! Step 1.6. Subtitle text: bytes to text (a BOM, UTF-8, the ANSI code page as the fallback), the cue lookup at a time with the delay
//! applied, and the choice of parser by extension. `srt` and `ass` are its two parsers.
//!
//! The cues are plain text (`types::Cue`): styles, positions and tags are dropped by the parsers, so an `.ass` file shows its dialogue
//! as unstyled lines (PLAN 2.3). `beside` finds the subtitle files that sit next to a video, for the probe to put into `Media::sub_files`.
use std::io;
use std::path::Path;

use windows_sys::Win32::Globalization::{GetACP, MultiByteToWideChar};

use crate::types::{Cue, Secs, SubFile};

pub mod ass;
pub mod srt;

/// The extensions of the subtitle files the player reads, as it looks for them beside a video.
pub const EXTS: [&str; 3] = ["srt", "ass", "ssa"];

/// A subtitle file bigger than this is not read: it is not a subtitle file.
const MAX_BYTES: u64 = 16 << 20;

// ---------------------------------------------------------------------------------------------------------------------
// bytes to text

/// The text of a subtitle file's bytes: UTF-16 or UTF-8 with its mark, UTF-8 without one, and anything that is not valid UTF-8 read in
/// the system's ANSI code page (the cp1251 `.srt` of a Russian film on a Russian Windows).
pub fn decode(bytes: &[u8]) -> String {
    // SAFETY: GetACP takes nothing and only reads a system setting.
    decode_in(bytes, unsafe { GetACP() })
}

/// `decode`, with the code page of the fallback given.
pub fn decode_in(bytes: &[u8], codepage: u32) -> String {
    let utf16 = |b: &[u8], le: bool| {
        let units: Vec<u16> = b.chunks_exact(2).map(|p| if le { u16::from_le_bytes([p[0], p[1]]) } else { u16::from_be_bytes([p[0], p[1]]) }).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => return utf16(rest, true),
        [0xFE, 0xFF, rest @ ..] => return utf16(rest, false),
        _ => {}
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => ansi(bytes, codepage),
    }
}

fn ansi(bytes: &[u8], codepage: u32) -> String {
    let lossy = || String::from_utf8_lossy(bytes).into_owned();
    let Ok(len) = i32::try_from(bytes.len()) else { return lossy() };
    if len == 0 {
        return String::new();
    }
    // SAFETY: `bytes` is valid for `len` bytes; the first call only measures, the second writes at most `n` units into a buffer of `n`.
    unsafe {
        let n = MultiByteToWideChar(codepage, 0, bytes.as_ptr(), len, std::ptr::null_mut(), 0);
        if n <= 0 {
            return lossy();
        }
        let mut out = vec![0u16; n as usize];
        let n = MultiByteToWideChar(codepage, 0, bytes.as_ptr(), len, out.as_mut_ptr(), n);
        if n <= 0 {
            return lossy();
        }
        String::from_utf16_lossy(&out[..n as usize])
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the parsers' common ground

/// A time of the subtitle formats, seconds: `H:MM:SS,mmm` (SubRip), `H:MM:SS.cc` (ASS), `MM:SS.mmm`. The fraction is a decimal fraction
/// of any length. Anything else, a sign and an exponent included, is `None`.
pub(crate) fn parse_time(s: &str) -> Option<Secs> {
    fn whole(s: &str) -> Option<f64> {
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) { None } else { s.parse::<f64>().ok() }
    }
    let parts: Vec<&str> = s.trim().split(':').collect();
    let (h, m, sec) = match parts.as_slice() {
        [m, s] => (0.0, whole(m)?, *s),
        [h, m, s] => (whole(h)?, whole(m)?, *s),
        _ => return None,
    };
    let (int, frac) = match sec.split_once([',', '.']) {
        Some((i, f)) => (i, Some(f)),
        None => (sec, None),
    };
    let frac = match frac {
        None => 0.0,
        Some(f) if !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()) => format!("0.{f}").parse::<f64>().ok()?,
        Some(_) => return None,
    };
    Some(h * 3600.0 + m * 60.0 + whole(int)? + frac)
}

/// The lines of a cue's text trimmed, the empty ones dropped, joined by `\n`.
pub(crate) fn tidy(text: &str) -> String {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// A file's text with its mark dropped and every line break written `\n` (`\r\n`, and the lone `\r` of old files), ready for `.lines()`.
pub(crate) fn normalise(text: &str) -> String {
    text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n")
}

/// The cues of a subtitle file's text, chosen by its extension (`srt`, `ass`, `ssa`, any case); other extensions have none. Cues come in
/// the file's order and are not yet cleaned: `Subs::new` sorts them and drops the empty ones.
pub fn parse(ext: &str, text: &str) -> Vec<Cue> {
    match ext.to_ascii_lowercase().as_str() {
        "srt" => srt::parse(text),
        "ass" | "ssa" => ass::parse(text),
        _ => Vec::new(),
    }
}

/// Reads and parses the subtitle file at `path`.
pub fn read(path: &Path) -> io::Result<Vec<Cue>> {
    if std::fs::metadata(path)?.len() > MAX_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "too big for a subtitle file"));
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if !EXTS.contains(&ext.to_ascii_lowercase().as_str()) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a subtitle file"));
    }
    Ok(parse(ext, &decode(&std::fs::read(path)?)))
}

// ---------------------------------------------------------------------------------------------------------------------
// the cues of one source

/// The cues of a subtitle source, in order of their start, and the lookup of what is on the screen at a time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Subs {
    cues: Vec<Cue>,
    /// The longest a cue lasts: how far back from a time the lookup has to look.
    longest: Secs,
}

impl Subs {
    pub fn new(cues: Vec<Cue>) -> Self {
        let mut s = Self::default();
        s.add(cues);
        s
    }

    /// Adds cues to what is held (an engine sends them a few at a time, and may send one twice): the empty and the backwards ones are
    /// dropped, a cue already held is not held twice, and the order stays that of the starts.
    pub fn add(&mut self, cues: Vec<Cue>) {
        for c in cues {
            if c.text.trim().is_empty() || !c.start.is_finite() || !c.end.is_finite() || c.end <= c.start {
                continue;
            }
            let at = self.cues.partition_point(|x| x.start <= c.start);
            if self.cues[..at].iter().rev().take_while(|x| x.start == c.start).any(|x| x.end == c.end && x.text == c.text) {
                continue;
            }
            self.longest = self.longest.max(c.end - c.start);
            self.cues.insert(at, c);
        }
    }

    pub fn cues(&self) -> &[Cue] {
        &self.cues
    }

    pub fn len(&self) -> usize {
        self.cues.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cues.is_empty()
    }

    /// The text on the screen when the video is at `t`, the subtitles `delay` seconds late (negative: early): the cues with
    /// `start <= t - delay < end`, the texts of overlapping ones one under the other in the order they started. `None` between cues.
    pub fn text_at(&self, t: Secs, delay: Secs) -> Option<String> {
        let ct = t - delay;
        let upto = self.cues.partition_point(|c| c.start <= ct);
        let mut on: Vec<&str> = self.cues[..upto].iter().rev().take_while(|c| c.start > ct - self.longest).filter(|c| ct < c.end).map(|c| c.text.as_str()).collect();
        on.reverse();
        (!on.is_empty()).then(|| on.join("\n"))
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// files beside a video

/// A language's name in itself, for the codes of ISO 639-1 and 639-2 that files and tracks use ("en" and "eng" are "English"); a
/// region (`pt-BR`) or any case is accepted. These are names of languages, not interface texts, so they are not translated.
pub fn language_name(code: &str) -> Option<&'static str> {
    let lower = code.trim().to_ascii_lowercase();
    let base = lower.split(['-', '_']).next().unwrap_or("");
    Some(match base {
        "en" | "eng" => "English",
        "ru" | "rus" => "Русский",
        "ja" | "jpn" => "日本語",
        "zh" | "zho" | "chi" => "中文",
        "pt" | "por" => "Português",
        "es" | "spa" => "Español",
        "fr" | "fra" | "fre" => "Français",
        "de" | "deu" | "ger" => "Deutsch",
        "it" | "ita" => "Italiano",
        "uk" | "ukr" => "Українська",
        "pl" | "pol" => "Polski",
        "tr" | "tur" => "Türkçe",
        "ko" | "kor" => "한국어",
        "nl" | "nld" | "dut" => "Nederlands",
        "cs" | "ces" | "cze" => "Čeština",
        "ar" | "ara" => "العربية",
        _ => return None,
    })
}

/// The subtitle files beside `video`: `name.srt`, `name.ass`, `name.ssa` and `name.<lang>.srt` (the same for the others), the name matched
/// without regard to case, in the order of their names. A file named for a language is labelled with the language's name and carries its
/// code; any other is labelled with its file name.
pub fn beside(video: &Path) -> Vec<SubFile> {
    let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().and_then(|s| s.to_str())) else { return Vec::new() };
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut found: Vec<SubFile> = rd
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if !e.metadata().ok()?.is_file() {
                return None;
            }
            let name = path.file_name()?.to_str()?.to_owned();
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            if !EXTS.contains(&ext.as_str()) {
                return None;
            }
            // `stem` then `.` then, optionally, the language and a `.`, then the extension
            let head = name.get(..stem.len()).filter(|h| h.eq_ignore_ascii_case(stem))?;
            let between = name.get(head.len()..name.len().checked_sub(ext.len() + 1)?)?;
            let middle = if between.is_empty() { "" } else { between.strip_prefix('.')? };
            let lang = if middle.is_empty() || language_name(middle).is_none() || middle.contains('.') { "" } else { middle };
            let label = if lang.is_empty() { name.clone() } else { language_name(lang)?.to_owned() };
            Some(SubFile { path, label, lang: lang.to_ascii_lowercase() })
        })
        .collect();
    found.sort_by(|a, b| a.path.file_name().map(|n| n.to_ascii_lowercase()).cmp(&b.path.file_name().map(|n| n.to_ascii_lowercase())));
    found
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn cue(start: Secs, end: Secs, text: &str) -> Cue {
        Cue { start, end, text: text.into() }
    }

    struct Tmp(PathBuf);

    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("videoview-test-subs-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }

        fn file(&self, name: &str) -> PathBuf {
            let p = self.0.join(name);
            std::fs::write(&p, b"1\n00:00:01,000 --> 00:00:02,000\nhi\n").unwrap();
            p
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn bytes_become_text_whatever_mark_they_start_with() {
        assert_eq!(decode_in("Привет".as_bytes(), 1251), "Привет");
        assert_eq!(decode_in(b"\xEF\xBB\xBFabc", 1251), "abc");
        assert_eq!(decode_in(b"\xFF\xFEa\x00\x4D\x04", 1251), "aэ");
        assert_eq!(decode_in(b"\xFE\xFF\x00a\x04\x4D", 1251), "aэ");
        assert_eq!(decode_in(b"", 1251), "");
    }

    #[test]
    fn what_is_not_utf8_is_read_in_the_ansi_code_page() {
        // "Привет, мир" as cp1251 wrote it
        let cp1251 = [0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2, 0x2C, 0x20, 0xEC, 0xE8, 0xF0];
        assert_eq!(decode_in(&cp1251, 1251), "Привет, мир");
        // the same bytes in cp1252 are other letters: the code page is the system's, not guessed
        assert_eq!(decode_in(&[0xE9], 1252), "é");
        assert_eq!(decode_in(&[0xE9], 1251), "й");
        // valid UTF-8 is never taken for ANSI
        assert_eq!(decode_in("é".as_bytes(), 1251), "é");
    }

    #[test]
    fn times_of_both_formats() {
        assert_eq!(parse_time("00:01:02,500"), Some(62.5));
        assert!((parse_time("1:02:03.04").unwrap() - 3723.04).abs() < 1e-9);
        assert_eq!(parse_time("0:00:01.5"), Some(1.5));
        assert_eq!(parse_time("02:03,250"), Some(123.25));
        assert_eq!(parse_time(" 00:00:07 "), Some(7.0));
        assert_eq!(parse_time("00:00:01,5000"), Some(1.5));
        for bad in ["", "12", "a:b:c", "00:00:-1", "00:00:1e3", "00:00:01,", "00:00:01.2.3", "1:2:3:4", "+0:00:01", "00:00:inf", "0:00:01,x"] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_parser_is_chosen_by_extension() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nA\n";
        assert_eq!(parse("SRT", srt), vec![cue(1.0, 2.0, "A")]);
        assert_eq!(parse("srt", srt).len(), 1);
        let ass = "[Events]\nFormat: Start, End, Text\nDialogue: 0:00:01.00,0:00:02.00,B\n";
        assert_eq!(parse("ass", ass), vec![cue(1.0, 2.0, "B")]);
        assert_eq!(parse("ssa", ass), vec![cue(1.0, 2.0, "B")]);
        assert!(parse("txt", srt).is_empty());
    }

    #[test]
    fn the_cue_on_the_screen_with_and_without_a_delay() {
        let s = Subs::new(vec![cue(10.0, 12.0, "one"), cue(2.0, 4.0, "zero"), cue(20.0, 21.0, "two")]);
        assert_eq!(s.cues().iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["zero", "one", "two"]);
        assert_eq!(s.text_at(1.9, 0.0), None);
        assert_eq!(s.text_at(2.0, 0.0).as_deref(), Some("zero"));
        assert_eq!(s.text_at(3.99, 0.0).as_deref(), Some("zero"));
        assert_eq!(s.text_at(4.0, 0.0), None);
        assert_eq!(s.text_at(15.0, 0.0), None);
        // a delay shows the text later (the video is at 12.5 when the cue of 10..12 is due 2.5 s late)
        assert_eq!(s.text_at(10.0, 2.5), None);
        assert_eq!(s.text_at(12.5, 2.5).as_deref(), Some("one"));
        assert_eq!(s.text_at(14.4, 2.5).as_deref(), Some("one"));
        assert_eq!(s.text_at(14.5, 2.5), None);
        // an early one (negative delay) shows it sooner
        assert_eq!(s.text_at(19.5, -1.0).as_deref(), Some("two"));
        assert_eq!(s.text_at(500.0, 0.0), None);
        assert_eq!(Subs::default().text_at(1.0, 0.0), None);
    }

    #[test]
    fn overlapping_cues_show_together_and_a_long_one_is_not_lost() {
        let s = Subs::new(vec![cue(0.0, 100.0, "long"), cue(10.0, 12.0, "a"), cue(11.0, 13.0, "b"), cue(50.0, 51.0, "c")]);
        assert_eq!(s.text_at(11.5, 0.0).as_deref(), Some("long\na\nb"));
        assert_eq!(s.text_at(12.5, 0.0).as_deref(), Some("long\nb"));
        assert_eq!(s.text_at(80.0, 0.0).as_deref(), Some("long"));
        assert_eq!(s.text_at(100.0, 0.0), None);
    }

    #[test]
    fn empty_backwards_and_repeated_cues_are_not_kept() {
        let mut s = Subs::new(vec![cue(1.0, 2.0, "x"), cue(1.0, 2.0, "  "), cue(3.0, 3.0, "zero length"), cue(5.0, 4.0, "backwards"), cue(f64::NAN, 9.0, "nan")]);
        assert_eq!(s.len(), 1);
        // an engine that sends the same cues again, or the next few: they are added to what is held
        s.add(vec![cue(1.0, 2.0, "x"), cue(1.0, 2.0, "y"), cue(0.5, 0.9, "before")]);
        assert_eq!(s.cues().iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["before", "x", "y"]);
        assert!(!s.is_empty());
    }

    #[test]
    fn files_beside_a_video_are_found_by_name_and_labelled() {
        let t = Tmp::new("beside");
        let video = t.0.join("Film.mp4");
        for n in ["Film.mp4", "film.SRT", "Film.en.srt", "Film.ru.ass", "Film.forced.srt", "Film.en.sdh.srt", "Film.ssa", "Film2.srt", "Other.srt", "Film.txt", "Film.pt-BR.srt"] {
            t.file(n);
        }
        std::fs::create_dir(t.0.join("Film.fr.srt")).unwrap();
        let found = beside(&video);
        let got: Vec<(String, &str, &str)> = found.iter().map(|f| (f.path.file_name().unwrap().to_string_lossy().into_owned(), f.label.as_str(), f.lang.as_str())).collect();
        assert_eq!(
            got,
            [
                ("Film.en.sdh.srt".to_string(), "Film.en.sdh.srt", ""),
                ("Film.en.srt".to_string(), "English", "en"),
                ("Film.forced.srt".to_string(), "Film.forced.srt", ""),
                ("Film.pt-BR.srt".to_string(), "Português", "pt-br"),
                ("Film.ru.ass".to_string(), "Русский", "ru"),
                ("film.SRT".to_string(), "film.SRT", ""),
                ("Film.ssa".to_string(), "Film.ssa", ""),
            ]
        );
        assert!(beside(&t.0.join("nothing").join("x.mp4")).is_empty());
    }

    #[test]
    fn language_names_come_from_two_and_three_letter_codes() {
        assert_eq!(language_name("en"), Some("English"));
        assert_eq!(language_name("ENG"), Some("English"));
        assert_eq!(language_name("rus"), Some("Русский"));
        assert_eq!(language_name("zh_CN"), Some("中文"));
        assert_eq!(language_name("forced"), None);
        assert_eq!(language_name(""), None);
    }

    #[test]
    fn a_subtitle_file_is_read_from_disk_in_its_own_encoding() {
        let t = Tmp::new("read");
        let p = t.0.join("a.srt");
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("1\r\n00:00:01,000 --> 00:00:02,500\r\nПривет\r\n".as_bytes());
        std::fs::write(&p, bytes).unwrap();
        assert_eq!(read(&p).unwrap(), vec![cue(1.0, 2.5, "Привет")]);
        let other = t.0.join("a.txt");
        std::fs::write(&other, b"x").unwrap();
        assert!(read(&other).is_err());
        assert!(read(&t.0.join("missing.srt")).is_err());
    }
}
