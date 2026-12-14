//! Step 1.7. Readers of a file's chapters from bytes: Matroska `Chapters` and MP4 `chpl`, giving `Vec<Chapter>`. Tested on byte fixtures built
//! in the tests.
//!
//! Nothing in Media Foundation lists chapters (PLAN 1.5), so the probe reads them itself. The readers work on anything that can be read
//! and sought (`read_from`), and look only at the few top-level headers that lead to the chapters, never through the whole file:
//!
//! * Matroska (`.mkv`, `.webm`, `.mka`): the `Chapters` element of the `Segment`, found through the `SeekHead` when the file has one.
//!   The default (else the first) edition that is not hidden is used; its top-level chapters, without the hidden and the disabled ones.
//!   A chapter with titles in several languages is shown in the interface language, else English, else the first.
//! * MP4 (`.mp4`, `.m4v`, `.mov`): the Nero `chpl` box in `moov/udta`. QuickTime chapter tracks are not read (PLAN: "later").
//!
//! The result is what `Media::chapters` wants: ordered by start, the first at 0, no two at one time; empty for a file without chapters or
//! one that cannot be read (chapters are a nicety, never an error).
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use winrust_common::Lang;

use crate::types::{Chapter, Secs};

/// Biggest chapter data read into memory: Matroska's `Chapters` element, MP4's `moov` box.
const MAX_BYTES: u64 = 32 << 20;
/// How many top-level elements are walked looking for the chapters before the search gives up.
const MAX_STEPS: usize = 200_000;

/// The chapters of the file at `path`, titled for `lang`; none when there are none or the file cannot be read.
pub fn read(path: &Path, lang: Lang) -> Vec<Chapter> {
    File::open(path).and_then(|mut f| read_from(&mut f, lang)).unwrap_or_default()
}

/// The chapters of a Matroska or MP4 stream, whichever it turns out to be.
pub fn read_from<R: Read + Seek>(r: &mut R, lang: Lang) -> io::Result<Vec<Chapter>> {
    let mut magic = [0u8; 4];
    let n = read_at(r, 0, &mut magic)?;
    let raw = if n == 4 && magic == EBML_MAGIC {
        mkv_chapters(r)?.map(|p| mkv_parse(&p, lang))
    } else {
        mp4_moov(r)?.and_then(|moov| mp4_chpl(&moov))
    };
    Ok(finish(raw.unwrap_or_default()))
}

/// Puts raw `(start, title)` pairs in the shape `Media::chapters` has: by start, one to a time, and the first at 0 (a file whose first
/// chapter starts later gets an untitled one before it, so that every time is in a chapter).
fn finish(mut raw: Vec<(Secs, String)>) -> Vec<Chapter> {
    raw.retain(|(t, _)| t.is_finite() && *t >= 0.0);
    raw.sort_by(|a, b| a.0.total_cmp(&b.0));
    raw.dedup_by(|b, a| a.0 == b.0);
    let mut out: Vec<Chapter> = raw.into_iter().map(|(start, title)| Chapter { start, title }).collect();
    if out.first().is_some_and(|c| c.start > 0.0) {
        out.insert(0, Chapter { start: 0.0, title: String::new() });
    }
    out
}

fn read_at<R: Read + Seek>(r: &mut R, pos: u64, buf: &mut [u8]) -> io::Result<usize> {
    r.seek(SeekFrom::Start(pos))?;
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

fn read_vec<R: Read + Seek>(r: &mut R, pos: u64, len: u64) -> io::Result<Option<Vec<u8>>> {
    if len > MAX_BYTES {
        return Ok(None);
    }
    let mut v = vec![0u8; len as usize];
    let n = read_at(r, pos, &mut v)?;
    v.truncate(n);
    Ok((n as u64 == len).then_some(v))
}

fn be(b: &[u8]) -> u64 {
    b.iter().take(8).fold(0, |a, &x| a << 8 | u64::from(x))
}

// ---------------------------------------------------------------------------------------------------------------------
// Matroska (EBML)

const EBML_MAGIC: [u8; 4] = [0x1A, 0x45, 0xDF, 0xA3];
const SEGMENT: u32 = 0x1853_8067;
const SEEK_HEAD: u32 = 0x114D_9B74;
const SEEK: u32 = 0x4DBB;
const SEEK_ID: u32 = 0x53AB;
const SEEK_POSITION: u32 = 0x53AC;
const CLUSTER: u32 = 0x1F43_B675;
const CHAPTERS: u32 = 0x1043_A770;
const EDITION: u32 = 0x45B9;
const EDITION_HIDDEN: u32 = 0x45BD;
const EDITION_DEFAULT: u32 = 0x45DB;
const ATOM: u32 = 0xB6;
const TIME_START: u32 = 0x91;
const ATOM_HIDDEN: u32 = 0x98;
const ATOM_ENABLED: u32 = 0x4598;
const DISPLAY: u32 = 0x80;
const CHAP_STRING: u32 = 0x85;
const CHAP_LANGUAGE: u32 = 0x437C;
const CHAP_LANGUAGE_IETF: u32 = 0x437D;

/// An element's id (its marker bits kept, as the specification writes ids), its size (`None` when unknown) and the bytes the two take.
fn header(b: &[u8]) -> Option<(u32, Option<u64>, usize)> {
    let first = *b.first()?;
    let id_len = first.leading_zeros() as usize + 1;
    if id_len > 4 || b.len() < id_len {
        return None;
    }
    let id = be(&b[..id_len]) as u32;
    let rest = &b[id_len..];
    let s0 = *rest.first()?;
    let size_len = s0.leading_zeros() as usize + 1;
    if size_len > 8 || rest.len() < size_len {
        return None;
    }
    // the length marker is the first set bit of the first byte; what follows it in that byte is the top of the value
    let value = rest[1..size_len].iter().fold(u64::from(s0) & ((1u64 << (8 - size_len)) - 1), |a, &x| a << 8 | u64::from(x));
    let unknown = value == (1u64 << (7 * size_len)) - 1;
    Some((id, (!unknown).then_some(value), id_len + size_len))
}

/// The elements one level deep in `data`, as `(id, payload)`; an element that runs past the end (or has no size) gets what is left.
fn elements(mut data: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    std::iter::from_fn(move || {
        let (id, size, hl) = header(data)?;
        let end = size.and_then(|n| usize::try_from(n).ok()).and_then(|n| hl.checked_add(n)).map_or(data.len(), |e| e.min(data.len()));
        let payload = &data[hl..end];
        data = &data[end..];
        Some((id, payload))
    })
}

fn first_of(data: &[u8], id: u32) -> Option<&[u8]> {
    elements(data).find(|e| e.0 == id).map(|e| e.1)
}

/// Where the `Chapters` element is, from the `SeekHead`'s payload: bytes from the start of the segment's body.
fn chapters_position(seek_head: &[u8]) -> Option<u64> {
    elements(seek_head).filter(|e| e.0 == SEEK).find_map(|(_, seek)| {
        let id = first_of(seek, SEEK_ID)?;
        (be(id) == u64::from(CHAPTERS)).then(|| first_of(seek, SEEK_POSITION).map(be))?
    })
}

/// The payload of the `Chapters` element, found by walking the segment's top-level elements, and jumping over the clusters by the
/// `SeekHead`'s word when it gave one.
fn mkv_chapters<R: Read + Seek>(r: &mut R) -> io::Result<Option<Vec<u8>>> {
    let file_end = r.seek(SeekFrom::End(0))?;
    let head = |r: &mut R, at: u64| -> io::Result<Option<(u32, Option<u64>, u64)>> {
        let mut b = [0u8; 12];
        let n = read_at(r, at, &mut b)?;
        Ok(header(&b[..n]).map(|(id, size, hl)| (id, size, hl as u64)))
    };
    let Some((_, Some(ebml), hl)) = head(r, 0)? else { return Ok(None) };
    let seg_at = hl + ebml;
    let Some((SEGMENT, size, hl)) = head(r, seg_at)? else { return Ok(None) };
    let body = seg_at + hl;
    let body_end = size.map_or(file_end, |s| body.saturating_add(s).min(file_end));
    let (mut pos, mut jump, mut jumped): (u64, Option<u64>, bool) = (body, None, false);
    for _ in 0..MAX_STEPS {
        if pos >= body_end {
            break;
        }
        let Some((id, size, hl)) = head(r, pos)? else { break };
        match id {
            CHAPTERS => return size.map_or(Ok(None), |n| read_vec(r, pos + hl, n)),
            SEEK_HEAD => {
                if let Some(v) = size.and_then(|n| read_vec(r, pos + hl, n.min(1 << 16)).transpose()) {
                    jump = chapters_position(&v?).map(|p| body + p);
                }
            }
            // the first cluster: the head's word is tried once, and if it does not lead to the chapters the walk goes on as it was
            CLUSTER if !jumped => {
                jumped = true;
                if let Some(at) = jump
                    && let Some((CHAPTERS, Some(n), hl)) = head(r, at)?
                {
                    return read_vec(r, at + hl, n);
                }
            }
            _ => {}
        }
        // an element of unknown size cannot be stepped over
        let Some(n) = size else { break };
        pos = pos.saturating_add(hl).saturating_add(n);
    }
    Ok(None)
}

/// The language codes an interface language is written with in a Matroska file (ISO 639-2 and 639-1).
fn codes(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::En => &["en", "eng"],
        Lang::Ru => &["ru", "rus"],
        Lang::Ja => &["ja", "jpn"],
        Lang::Pt => &["pt", "por"],
        Lang::Zh => &["zh", "zho", "chi", "cmn"],
    }
}

/// How well a title written in `langs` suits `lang`: 0 for the interface language, 1 for English, 2 for anything else.
fn rank(langs: &[String], lang: Lang) -> u8 {
    let is = |wanted: &[&str]| langs.iter().any(|l| wanted.contains(&l.split('-').next().unwrap_or("")));
    if is(codes(lang)) {
        0
    } else if is(&["en", "eng"]) {
        1
    } else {
        2
    }
}

/// The title of a chapter atom: the best of its `ChapterDisplay` entries. A display with no language is English, as the format says.
fn title(atom: &[u8], lang: Lang) -> String {
    let mut best: Option<(u8, String)> = None;
    for (_, d) in elements(atom).filter(|e| e.0 == DISPLAY) {
        let mut text = String::new();
        let mut langs: Vec<String> = Vec::new();
        for (id, v) in elements(d) {
            let s = || String::from_utf8_lossy(v).trim_end_matches('\0').trim().to_ascii_lowercase();
            match id {
                CHAP_STRING => text = String::from_utf8_lossy(v).trim_end_matches('\0').trim().to_owned(),
                CHAP_LANGUAGE | CHAP_LANGUAGE_IETF => langs.push(s()),
                _ => {}
            }
        }
        if langs.is_empty() {
            langs.push("eng".into());
        }
        let r = rank(&langs, lang);
        if best.as_ref().is_none_or(|b| r < b.0) {
            best = Some((r, text));
        }
    }
    best.map_or_else(String::new, |b| b.1)
}

/// `(start, title)` of the chapters in a `Chapters` element's payload.
fn mkv_parse(payload: &[u8], lang: Lang) -> Vec<(Secs, String)> {
    let flag = |e: &[u8], id: u32| first_of(e, id).map(be);
    let editions: Vec<&[u8]> = elements(payload).filter(|e| e.0 == EDITION).map(|e| e.1).collect();
    let shown = |e: &[u8]| flag(e, EDITION_HIDDEN) != Some(1);
    let default = editions.iter().copied().filter(|e| shown(e)).find(|e| flag(e, EDITION_DEFAULT) == Some(1));
    let Some(edition) = default.or_else(|| editions.iter().copied().find(|e| shown(e))) else {
        return Vec::new();
    };
    elements(edition)
        .filter(|e| e.0 == ATOM)
        .filter(|(_, a)| flag(a, ATOM_HIDDEN) != Some(1) && flag(a, ATOM_ENABLED) != Some(0))
        .filter_map(|(_, a)| Some((first_of(a, TIME_START).map(be)? as f64 / 1e9, title(a, lang))))
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------------
// MP4 (ISO boxes)

/// A box's type, its payload and the bytes it takes, from the start of `b`; `end` is what a box of size 0 runs to.
fn mp4_box(b: &[u8]) -> Option<([u8; 4], &[u8], usize)> {
    let size = be(b.get(..4)?);
    let kind: [u8; 4] = b.get(4..8)?.try_into().ok()?;
    let (hl, total) = match size {
        0 => (8, b.len() as u64),
        1 => (16, be(b.get(8..16)?)),
        n => (8, n),
    };
    let total = usize::try_from(total).ok().filter(|&t| t >= hl)?;
    Some((kind, b.get(hl..total.min(b.len()))?, total.min(b.len())))
}

fn mp4_children(mut data: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let (kind, payload, taken) = mp4_box(data)?;
        data = &data[taken..];
        Some((kind, payload))
    })
}

/// The payload of the file's `moov` box, found by stepping over the top-level boxes (`mdat` is never read).
fn mp4_moov<R: Read + Seek>(r: &mut R) -> io::Result<Option<Vec<u8>>> {
    let file_end = r.seek(SeekFrom::End(0))?;
    let mut pos = 0u64;
    for _ in 0..MAX_STEPS {
        let mut b = [0u8; 16];
        let got = read_at(r, pos, &mut b)?;
        if got < 8 {
            break;
        }
        let (hl, total) = match be(&b[..4]) {
            0 => (8, file_end - pos),
            1 if got == 16 => (16, be(&b[8..16])),
            1 => break,
            size => (8, size),
        };
        if total < hl {
            break;
        }
        if &b[4..8] == b"moov" {
            return read_vec(r, pos + hl, total - hl);
        }
        pos = pos.saturating_add(total);
    }
    Ok(None)
}

/// `(start, title)` of the chapters in the Nero `chpl` box of a `moov` payload (`moov/udta/chpl`): a version and flags word, a reserved
/// word, the count, then per chapter a start in 100 ns units (u64), the length of its name (u8) and the name in UTF-8.
fn mp4_chpl(moov: &[u8]) -> Option<Vec<(Secs, String)>> {
    let udta = mp4_children(moov).find(|b| &b.0 == b"udta")?.1;
    let chpl = mp4_children(udta).find(|b| &b.0 == b"chpl")?.1;
    let count = usize::from(*chpl.get(8)?);
    let mut rest = chpl.get(9..)?;
    let mut out = Vec::new();
    for _ in 0..count {
        let start = be(rest.get(..8)?);
        let len = usize::from(*rest.get(8)?);
        let name = rest.get(9..9 + len)?;
        out.push((start as f64 / 1e7, String::from_utf8_lossy(name).trim_end_matches('\0').trim().to_owned()));
        rest = &rest[9 + len..];
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    // --- byte builders -------------------------------------------------------------------------------------------

    /// An EBML element: its id's bytes, a size in the shortest form, the payload.
    fn el(id: u32, payload: &[u8]) -> Vec<u8> {
        let mut out: Vec<u8> = id.to_be_bytes().into_iter().skip_while(|&b| b == 0).collect();
        let n = payload.len() as u64;
        match n {
            0..=126 => out.push(0x80 | n as u8),
            127..=16382 => out.extend([0x40 | (n >> 8) as u8, n as u8]),
            _ => {
                out.push(0x01);
                out.extend(n.to_be_bytes()[1..].iter());
            }
        }
        out.extend_from_slice(payload);
        out
    }

    fn uint(id: u32, v: u64) -> Vec<u8> {
        let b = v.to_be_bytes();
        let skip = b.iter().take_while(|&&x| x == 0).count().min(7);
        el(id, &b[skip..])
    }

    fn text(id: u32, s: &str) -> Vec<u8> {
        el(id, s.as_bytes())
    }

    fn cat(parts: &[Vec<u8>]) -> Vec<u8> {
        parts.concat()
    }

    /// `ChapterAtom` at `seconds`, with a title in each `(language, string)`.
    fn atom(seconds: u64, titles: &[(&str, &str)]) -> Vec<u8> {
        let mut parts = vec![uint(0x73C4, seconds + 1), uint(TIME_START, seconds * 1_000_000_000)];
        for (lang, s) in titles {
            parts.push(el(DISPLAY, &cat(&[text(CHAP_STRING, s), text(CHAP_LANGUAGE, lang)])));
        }
        el(ATOM, &cat(&parts))
    }

    fn chapters_element(editions: &[Vec<u8>]) -> Vec<u8> {
        el(CHAPTERS, &cat(editions))
    }

    fn edition(flags: &[Vec<u8>], atoms: &[Vec<u8>]) -> Vec<u8> {
        el(EDITION, &cat(&[cat(flags), cat(atoms)]))
    }

    fn ebml_header() -> Vec<u8> {
        el(EBML_MAGIC_ID, &text(0x4282, "matroska"))
    }
    const EBML_MAGIC_ID: u32 = 0x1A45_DFA3;

    fn cluster() -> Vec<u8> {
        el(CLUSTER, &[7u8; 300])
    }

    fn mkv(segment_body: &[u8]) -> Vec<u8> {
        cat(&[ebml_header(), el(SEGMENT, segment_body)])
    }

    fn seek_head(position: u64) -> Vec<u8> {
        // the position as four bytes always, so that the size of the head does not depend on it
        let pos = el(SEEK_POSITION, &(position as u32).to_be_bytes());
        el(SEEK_HEAD, &el(SEEK, &cat(&[el(SEEK_ID, &CHAPTERS.to_be_bytes()), pos])))
    }

    fn sample_chapters() -> Vec<u8> {
        chapters_element(&[edition(&[], &[atom(0, &[("eng", "Arrival")]), atom(95, &[("eng", "Blue hour")]), atom(262, &[("eng", "First lights")])])])
    }

    fn read_bytes(bytes: Vec<u8>, lang: Lang) -> Vec<Chapter> {
        read_from(&mut Cursor::new(bytes), lang).unwrap()
    }

    fn pairs(c: &[Chapter]) -> Vec<(f64, &str)> {
        c.iter().map(|c| (c.start, c.title.as_str())).collect()
    }

    // --- Matroska --------------------------------------------------------------------------------------------------

    #[test]
    fn matroska_chapters_before_the_first_cluster() {
        let file = mkv(&cat(&[el(0xEC, &[0; 20]), sample_chapters(), cluster()]));
        let c = read_bytes(file, Lang::En);
        assert_eq!(pairs(&c), [(0.0, "Arrival"), (95.0, "Blue hour"), (262.0, "First lights")]);
    }

    #[test]
    fn matroska_chapters_after_the_clusters_are_found_through_the_seek_head() {
        // the head says where the chapters are: the clusters between are stepped over, never read
        let body_without_head = cat(&[cluster(), cluster(), cluster()]);
        let head_len = seek_head(0).len() as u64;
        let at = head_len + body_without_head.len() as u64;
        let body = cat(&[seek_head(at), body_without_head, sample_chapters()]);
        let c = read_bytes(mkv(&body), Lang::En);
        assert_eq!(pairs(&c), [(0.0, "Arrival"), (95.0, "Blue hour"), (262.0, "First lights")]);
        // a cluster of unknown size cannot be stepped over, so only the head's word can lead past it
        let live_cluster = cat(&[CLUSTER.to_be_bytes().to_vec(), vec![0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], vec![7; 50]]);
        let at = head_len + live_cluster.len() as u64;
        let body = cat(&[seek_head(at), live_cluster.clone(), sample_chapters()]);
        assert_eq!(read_bytes(mkv(&body), Lang::En).len(), 3);
        let body = cat(&[live_cluster, sample_chapters()]);
        assert!(read_bytes(mkv(&body), Lang::En).is_empty());
        // a head that lies sends the walk on through the file all the same
        let lying = cat(&[seek_head(5), cluster(), sample_chapters()]);
        assert_eq!(read_bytes(mkv(&lying), Lang::En).len(), 3);
        // without a head the clusters are stepped over one by one
        let none = cat(&[cluster(), cluster(), sample_chapters()]);
        assert_eq!(read_bytes(mkv(&none), Lang::En).len(), 3);
    }

    #[test]
    fn a_segment_of_unknown_size_and_a_file_without_chapters() {
        let mut file = ebml_header();
        file.extend([0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
        file.extend(el(0xEC, &[0; 4]));
        file.extend(sample_chapters());
        assert_eq!(read_bytes(file, Lang::En).len(), 3);
        assert!(read_bytes(mkv(&cat(&[cluster(), cluster()])), Lang::En).is_empty());
        assert!(read_bytes(mkv(&[]), Lang::En).is_empty());
    }

    #[test]
    fn the_title_is_in_the_interface_language_else_english_else_the_first() {
        let c = chapters_element(&[edition(
            &[],
            &[
                atom(0, &[("eng", "Arrival"), ("rus", "Приезд")]),
                atom(95, &[("fre", "Heure bleue"), ("eng", "Blue hour")]),
                atom(262, &[("ger", "Erste Lichter")]),
                atom(300, &[("jpn", "夜明け"), ("chi", "黎明")]),
            ],
        )]);
        let file = mkv(&cat(&[c, cluster()]));
        assert_eq!(pairs(&read_bytes(file.clone(), Lang::Ru)), [(0.0, "Приезд"), (95.0, "Blue hour"), (262.0, "Erste Lichter"), (300.0, "夜明け")]);
        assert_eq!(pairs(&read_bytes(file.clone(), Lang::En)), [(0.0, "Arrival"), (95.0, "Blue hour"), (262.0, "Erste Lichter"), (300.0, "夜明け")]);
        assert_eq!(pairs(&read_bytes(file, Lang::Zh))[3], (300.0, "黎明"));
    }

    #[test]
    fn a_title_with_no_language_is_english_and_ietf_tags_count() {
        let no_lang = el(ATOM, &cat(&[uint(TIME_START, 0), el(DISPLAY, &text(CHAP_STRING, "Plain"))]));
        let ietf = el(
            ATOM,
            &cat(&[uint(TIME_START, 10_000_000_000), el(DISPLAY, &cat(&[text(CHAP_STRING, "Capítulo"), text(CHAP_LANGUAGE_IETF, "pt-BR")])), el(DISPLAY, &cat(&[text(CHAP_STRING, "Chapter"), text(CHAP_LANGUAGE, "eng")]))]),
        );
        let file = mkv(&cat(&[chapters_element(&[edition(&[], &[no_lang, ietf])]), cluster()]));
        assert_eq!(pairs(&read_bytes(file.clone(), Lang::Pt)), [(0.0, "Plain"), (10.0, "Capítulo")]);
        assert_eq!(pairs(&read_bytes(file, Lang::En)), [(0.0, "Plain"), (10.0, "Chapter")]);
    }

    #[test]
    fn hidden_and_disabled_chapters_and_the_edition_chosen() {
        let hidden_atom = el(ATOM, &cat(&[uint(TIME_START, 5_000_000_000), uint(ATOM_HIDDEN, 1), el(DISPLAY, &text(CHAP_STRING, "hidden"))]));
        let disabled_atom = el(ATOM, &cat(&[uint(TIME_START, 6_000_000_000), uint(ATOM_ENABLED, 0), el(DISPLAY, &text(CHAP_STRING, "disabled"))]));
        let secret = edition(&[uint(EDITION_HIDDEN, 1)], &[atom(0, &[("eng", "secret")])]);
        let first = edition(&[], &[atom(0, &[("eng", "first")])]);
        let default = edition(&[uint(EDITION_DEFAULT, 1)], &[atom(0, &[("eng", "A")]), hidden_atom, disabled_atom, atom(20, &[("eng", "B")])]);
        let file = mkv(&cat(&[chapters_element(&[secret.clone(), first.clone(), default]), cluster()]));
        assert_eq!(pairs(&read_bytes(file, Lang::En)), [(0.0, "A"), (20.0, "B")]);
        // no default edition: the first that is not hidden
        let file = mkv(&cat(&[chapters_element(&[secret, first]), cluster()]));
        assert_eq!(pairs(&read_bytes(file, Lang::En)), [(0.0, "first")]);
    }

    #[test]
    fn chapters_are_put_in_order_with_the_first_at_zero() {
        // out of order, two at one time, and the first not at the start of the file
        let file = mkv(&cat(&[chapters_element(&[edition(&[], &[atom(90, &[("eng", "C")]), atom(30, &[("eng", "B")]), atom(30, &[("eng", "B again")])])]), cluster()]));
        assert_eq!(pairs(&read_bytes(file, Lang::En)), [(0.0, ""), (30.0, "B"), (90.0, "C")]);
    }

    #[test]
    fn long_elements_and_cut_files_do_not_panic() {
        // an element with a two-byte size: a title of 200 bytes
        let long = "x".repeat(200);
        let file = mkv(&cat(&[chapters_element(&[edition(&[], &[atom(0, &[("eng", &long)])])]), cluster()]));
        assert_eq!(read_bytes(file.clone(), Lang::En)[0].title, long);
        // the same file cut at every length gives something or nothing, never a panic
        for n in 0..file.len() {
            let _ = read_from(&mut Cursor::new(file[..n].to_vec()), Lang::En);
        }
        assert!(read_bytes(vec![0x1A, 0x45, 0xDF, 0xA3, 0xFF], Lang::En).is_empty());
        assert!(read_bytes(Vec::new(), Lang::En).is_empty());
    }

    // --- MP4 -------------------------------------------------------------------------------------------------------

    fn boxx(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend(kind);
        out.extend_from_slice(payload);
        out
    }

    /// A `chpl` box payload: version 1, flags 0, a reserved word, the count, and the chapters (start in 100 ns, name).
    fn chpl(entries: &[(u64, &str)]) -> Vec<u8> {
        let mut p = vec![1, 0, 0, 0, 0, 0, 0, 0, entries.len() as u8];
        for (t, name) in entries {
            p.extend((t * 10_000_000).to_be_bytes());
            p.push(name.len() as u8);
            p.extend(name.as_bytes());
        }
        boxx(b"chpl", &p)
    }

    fn mp4(chapters: &[u8]) -> Vec<u8> {
        let udta = boxx(b"udta", &cat(&[boxx(b"meta", &[0; 12]), chapters.to_vec()]));
        let moov = boxx(b"moov", &cat(&[boxx(b"mvhd", &[0; 100]), udta]));
        cat(&[boxx(b"ftyp", b"isom\0\0\0\0isomiso2"), boxx(b"free", &[0; 10]), boxx(b"mdat", &[9; 400]), moov])
    }

    #[test]
    fn mp4_chapters_from_the_nero_box() {
        let file = mp4(&chpl(&[(0, "Intro"), (95, "Blue hour"), (262, "Финал")]));
        assert_eq!(pairs(&read_bytes(file, Lang::En)), [(0.0, "Intro"), (95.0, "Blue hour"), (262.0, "Финал")]);
    }

    #[test]
    fn mp4_boxes_of_the_big_kind_and_the_last_one() {
        // an `mdat` with a 64-bit size (size 1, then the real one), and a `moov` that runs to the end of the file (size 0)
        let moov_payload = {
            let udta = boxx(b"udta", &chpl(&[(0, "A"), (7, "B")]));
            cat(&[boxx(b"mvhd", &[0; 20]), udta])
        };
        let mut file = boxx(b"ftyp", b"isom\0\0\0\0");
        let mdat = [5u8; 64];
        file.extend(1u32.to_be_bytes());
        file.extend(b"mdat");
        file.extend((16 + mdat.len() as u64).to_be_bytes());
        file.extend(mdat);
        file.extend(0u32.to_be_bytes());
        file.extend(b"moov");
        file.extend(&moov_payload);
        assert_eq!(pairs(&read_bytes(file, Lang::En)), [(0.0, "A"), (7.0, "B")]);
    }

    #[test]
    fn mp4_without_chapters_or_with_a_broken_box_has_none() {
        let no_chpl = boxx(b"moov", &boxx(b"udta", &boxx(b"meta", &[0; 8])));
        assert!(read_bytes(cat(&[boxx(b"ftyp", b"isom"), no_chpl]), Lang::En).is_empty());
        assert!(read_bytes(boxx(b"ftyp", b"isom"), Lang::En).is_empty());
        // a count that promises more chapters than there are bytes: nothing is taken from it
        let mut p = vec![1, 0, 0, 0, 0, 0, 0, 0, 3];
        p.extend(0u64.to_be_bytes());
        p.push(1);
        p.push(b'A');
        let liar = mp4(&boxx(b"chpl", &p));
        assert!(read_bytes(liar.clone(), Lang::En).is_empty());
        for n in 0..liar.len() {
            let _ = read_from(&mut Cursor::new(liar[..n].to_vec()), Lang::En);
        }
        assert!(read_bytes(b"not a media file at all, just text".to_vec(), Lang::En).is_empty());
    }

    #[test]
    fn a_path_that_is_not_there_has_no_chapters() {
        assert!(read(&std::env::temp_dir().join("videoview-test-no-such-file.mkv"), Lang::En).is_empty());
    }

    #[test]
    fn a_file_on_disk_is_read_the_same_way() {
        let dir = std::env::temp_dir().join(format!("videoview-test-chapters-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.mp4");
        std::fs::write(&p, mp4(&chpl(&[(0, "One"), (3, "Two")]))).unwrap();
        assert_eq!(pairs(&read(&p, Lang::En)), [(0.0, "One"), (3.0, "Two")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
