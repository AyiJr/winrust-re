//! Printing, with GDI as every Windows program does it: the text in the window's face at its own size (the zoom is the screen's), wrapped to
//! the paper, the file's name above and the page's number below.
use windows_sys::Win32::Foundation::{GetLastError, GlobalFree, HWND, SIZE};
use windows_sys::Win32::Graphics::Gdi::{CreateDCW, CreateFontIndirectW, DeleteDC, DeleteObject, GetDeviceCaps, GetTextExtentExPointW, GetTextMetricsW, HDC, SelectObject, SetBkMode, TEXTMETRICW, TextOutW};
use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows_sys::Win32::UI::Controls::Dialogs::{PD_NOPAGENUMS, PD_NOSELECTION, PD_RETURNDC, PD_RETURNDEFAULT, PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGW, PrintDlgW};
use winrust_common::wide;

use crate::buffer::Buffer;
use crate::shell::logfont;
use crate::store::Settings;

/// A printer that was chosen. It may go to another thread: only one uses it at a time.
pub struct Printer(HDC);
// SAFETY: a device context has no thread of its own; the value is moved, not shared.
unsafe impl Send for Printer {}

impl Drop for Printer {
    fn drop(&mut self) {
        // SAFETY: the context is ours.
        unsafe { DeleteDC(self.0) };
    }
}

fn dialog(owner: isize, flags: u32) -> Option<Printer> {
    // SAFETY: the structure lives for the call; what it hands back is ours to free.
    unsafe {
        let mut p: PRINTDLGW = std::mem::zeroed();
        p.lStructSize = size_of::<PRINTDLGW>() as u32;
        p.hwndOwner = owner as HWND;
        p.Flags = PD_RETURNDC | flags;
        let ok = PrintDlgW(&mut p) != 0;
        for h in [p.hDevMode, p.hDevNames] {
            if !h.is_null() {
                GlobalFree(h);
            }
        }
        (ok && !p.hDC.is_null()).then(|| Printer(p.hDC))
    }
}

impl Printer {
    /// Windows' dialog.
    pub fn ask(owner: isize) -> Option<Printer> {
        dialog(owner, PD_NOPAGENUMS | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE)
    }
    /// The printer of that name, or the default one (`/PT` and `/P`).
    pub fn named(name: Option<&str>) -> Option<Printer> {
        let Some(n) = name else { return dialog(0, PD_RETURNDEFAULT) };
        // SAFETY: NUL-terminated names that live for the call.
        let dc = unsafe { CreateDCW(std::ptr::null(), wide(n).as_ptr(), std::ptr::null(), std::ptr::null()) };
        (!dc.is_null()).then_some(Printer(dc))
    }
}

/// The text of a line with its tabs as blanks, to the stops of four columns.
fn untab(line: &[u16]) -> Vec<u16> {
    let mut v = Vec::with_capacity(line.len());
    for &u in line {
        if u == 9 {
            v.resize((v.len() / 4 + 1) * 4, 32);
        } else {
            v.push(u);
        }
    }
    v
}

/// Cuts a line to the paper: `fits` says how many units from the start of what it is given have room. It is cut after a blank if there is
/// one, never inside a pair.
fn rows(line: &[u16], fits: impl Fn(&[u16]) -> usize) -> Vec<&[u16]> {
    let mut v = Vec::new();
    let mut rest = line;
    loop {
        let n = fits(rest);
        if n >= rest.len() {
            v.push(rest);
            return v;
        }
        let mut n = n.max(1);
        if let Some(b) = rest[..n].iter().rposition(|&u| u == 32) {
            n = b + 1;
        }
        if (0xDC00..0xE000).contains(&rest[n]) && (0xD800..0xDC00).contains(&rest[n - 1]) {
            n = if n > 1 { n - 1 } else { n + 1 };
        }
        v.push(&rest[..n]);
        rest = &rest[n..];
        if rest.is_empty() {
            return v;
        }
    }
}

/// Prints the text; `name` is the document's, `to` a file instead of the printer's own way out (the self-test). Err is Windows' error.
pub fn print(p: &Printer, name: &str, text: &Buffer, s: &Settings, family: &str, to: Option<&str>) -> Result<u32, u32> {
    let dc = p.0;
    // SAFETY: GDI calls on our own device context, with buffers of the lengths given; the font is put back and deleted.
    unsafe {
        let (dx, dy) = (GetDeviceCaps(dc, 88), GetDeviceCaps(dc, 90)); // LOGPIXELSX, LOGPIXELSY
        let (w, h) = (GetDeviceCaps(dc, 110), GetDeviceCaps(dc, 111)); // PHYSICALWIDTH, PHYSICALHEIGHT
        let (ox, oy) = (GetDeviceCaps(dc, 112), GetDeviceCaps(dc, 113)); // PHYSICALOFFSETX, PHYSICALOFFSETY
        // 20 mm of margin all round, from the edge of the paper
        let (mx, my) = (dx * 20 * 10 / 254, dy * 20 * 10 / 254);
        let (left, top, wide_, high) = (mx - ox, my - oy, (w - 2 * mx).max(1), (h - 2 * my).max(1));
        let font = CreateFontIndirectW(&logfont(s, family, (s.size * dy as f32 / 96.0).round() as i32));
        let was = SelectObject(dc, font.cast());
        SetBkMode(dc, 1); // TRANSPARENT
        let mut m: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut m);
        let lh = ((m.tmHeight + m.tmExternalLeading) * 115 / 100).max(1);
        // the name and an empty line above, an empty line and the number below
        let per = ((high / lh) - 4).max(1);
        let measure = |t: &[u16]| -> (usize, i32) {
            let (mut n, mut size) = (0i32, SIZE { cx: 0, cy: 0 });
            let len = t.len().min(8192) as i32;
            GetTextExtentExPointW(dc, t.as_ptr(), len, wide_, &mut n, std::ptr::null_mut(), &mut size);
            (if n == len && size.cx <= wide_ { t.len().min(8192) } else { n.max(0) as usize }, size.cx)
        };
        let out = |x: i32, y: i32, t: &[u16]| {
            TextOutW(dc, x, y, t.as_ptr(), t.len() as i32);
        };

        let (title, file) = (wide(name), to.map(wide));
        let info = DOCINFOW { cbSize: size_of::<DOCINFOW>() as i32, lpszDocName: title.as_ptr(), lpszOutput: file.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()), lpszDatatype: std::ptr::null(), fwType: 0 };
        let mut pages = 0;
        let done = (|| {
            if StartDocW(dc, &info) <= 0 {
                return false;
            }
            let mut row = per;
            let finish = |pages: u32| {
                let n: Vec<u16> = pages.to_string().encode_utf16().collect();
                out(left + (wide_ - measure(&n).1) / 2, top + (per + 3) * lh, &n);
                EndPage(dc) > 0
            };
            let mut at = 0;
            loop {
                let (end, next) = text.end_of_line(at);
                let line = untab(&text.read(at..end));
                for r in rows(&line, |t| measure(t).0) {
                    if row == per {
                        if (pages > 0 && !finish(pages)) || StartPage(dc) <= 0 {
                            return false;
                        }
                        (pages, row) = (pages + 1, 0);
                        // a printer's driver may forget the font with each page
                        SelectObject(dc, font.cast());
                        SetBkMode(dc, 1);
                        let head = &title[..title.len() - 1];
                        out(left + (wide_ - measure(head).1).max(0) / 2, top, head);
                    }
                    out(left, top + (row + 2) * lh, r);
                    row += 1;
                }
                // a line end at the very end of the text makes no empty line on the paper
                if next >= text.len() {
                    break;
                }
                at = next;
            }
            finish(pages) && EndDoc(dc) > 0
        })();
        let why = GetLastError();
        if !done {
            AbortDoc(dc);
        }
        SelectObject(dc, was);
        DeleteObject(font.cast());
        if done { Ok(pages) } else { Err(why) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn a_line_is_cut_to_the_paper_after_a_blank_and_never_inside_a_pair() {
        let cut = |s: &str, n: usize| rows(&w(s), |t| t.len().min(n)).iter().map(|r| String::from_utf16(r).expect("whole characters")).collect::<Vec<_>>();
        assert_eq!(cut("one two three", 8), ["one two ", "three"]);
        assert_eq!(cut("abcdefgh", 3), ["abc", "def", "gh"]);
        assert_eq!(cut("", 3), [""]);
        assert_eq!(cut("\u{1F600}\u{1F600}\u{1F600}", 3), ["\u{1F600}", "\u{1F600}", "\u{1F600}"]);
        assert_eq!(cut("\u{1F600}a", 1), ["\u{1F600}", "a"]);
        assert_eq!(untab(&w("a\tbcde\tf")), w("a   bcde    f"));
    }
}
