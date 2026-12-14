//! Step 3.4. The shelf thread: shell thumbnails and properties (duration, frame size) for the queue's rows, the way the file manager gets
//! them (`IShellItemImageFactory`, as `rust-explorer/src/fm/live.rs` does; PLAN 1.5). Windows keeps both on disk, so no file is opened
//! by Media Foundation just to list it. Results go to the window through the closure `spawn` is given (the view leaves them for the UI
//! thread and posts `MSG_SHELF`).
//!
//! One list of files is worked at a time, in the order given; a new list replaces the old one between two files, so a folder skipped
//! through in a hurry does not keep the thread busy with rows nobody sees.
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use windows::Win32::Foundation::{PROPERTYKEY, SIZE};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, HBITMAP, ReleaseDC};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::PropertiesSystem::{GPS_DEFAULT, IPropertyStore, SHGetPropertyStoreFromParsingName};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY};
use windows::core::{GUID, HSTRING};

use crate::engine::mf::variant_number;
use crate::types::{Pixels, Secs};

/// What the shell knows of one file: whatever it had (a file with no thumbnail or no properties still comes back, with those empty).
pub struct Row {
    pub path: PathBuf,
    /// The length in seconds; 0 when the shell has none.
    pub duration: Secs,
    /// The frame's width and height; `None` when the shell has none.
    pub frame: Option<(u32, u32)>,
    /// The shell's thumbnail, premultiplied; `None` when it has none.
    pub pixels: Option<Pixels>,
}

/// `System.Media.Duration` (100 ns units), `System.Video.FrameWidth` and `FrameHeight`: the keys of `propkey.h`, written out here because the
/// header's constants sit behind a feature of the `windows` crate that nothing else uses.
const DURATION: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x64440490_4c8b_11d1_8b70_080036b11a03), pid: 3 };
const FRAME_WIDTH: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x64440491_4c8b_11d1_8b70_080036b11a03), pid: 3 };
const FRAME_HEIGHT: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x64440491_4c8b_11d1_8b70_080036b11a03), pid: 4 };

#[derive(Default)]
struct Job {
    /// The list to work, taken by the thread; the width of the thumbnails asked for.
    files: Option<(Vec<PathBuf>, i32)>,
    /// Counts the lists given: a list is old once this has moved.
    serial: u64,
    stop: bool,
}

struct Slot {
    job: Mutex<Job>,
    wake: Condvar,
}

/// The thread; dropping it lets the thread end after the file it is at.
pub struct Worker {
    slot: Arc<Slot>,
}

/// Starts the thread. `send` is called on it for each file done.
pub fn spawn(send: impl Fn(Row) + Send + 'static) -> Option<Worker> {
    let slot = Arc::new(Slot { job: Mutex::new(Job::default()), wake: Condvar::new() });
    let s = slot.clone();
    thread::Builder::new().name("videoview-shelf".into()).spawn(move || serve(&s, &send)).ok()?;
    Some(Worker { slot })
}

impl Worker {
    /// Works `files` in order, thumbnails `side` pixels across at most, instead of whatever list was being worked.
    pub fn want(&self, files: Vec<PathBuf>, side: i32) {
        if let Ok(mut j) = self.slot.job.lock() {
            j.files = Some((files, side));
            j.serial += 1;
            self.slot.wake.notify_one();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Ok(mut j) = self.slot.job.lock() {
            j.stop = true;
            self.slot.wake.notify_one();
        }
    }
}

fn serve(slot: &Slot, send: &dyn Fn(Row)) {
    // SAFETY: COM for this thread; the shell's image factory and property stores are asked about one path at a time.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    loop {
        let ((files, side), serial) = {
            let Ok(mut j) = slot.job.lock() else { return };
            loop {
                if j.stop {
                    return;
                }
                if let Some(f) = j.files.take() {
                    break (f, j.serial);
                }
                j = match slot.wake.wait(j) {
                    Ok(j) => j,
                    Err(_) => return,
                };
            }
        };
        for path in files {
            if slot.job.lock().is_ok_and(|j| j.stop || j.serial != serial) {
                break;
            }
            send(describe(path, side));
        }
    }
}

/// What the shell has for `path`.
fn describe(path: PathBuf, side: i32) -> Row {
    let wide = HSTRING::from(path.as_os_str());
    let (mut duration, mut frame) = (0.0, None);
    // SAFETY: shell calls with a path that outlives them; the property store is read and let go.
    unsafe {
        if let Ok(store) = SHGetPropertyStoreFromParsingName::<_, _, IPropertyStore>(&wide, None, GPS_DEFAULT) {
            let number = |k: &PROPERTYKEY| store.GetValue(k).ok().and_then(|v| variant_number(&v));
            duration = number(&DURATION).map_or(0.0, |hns| hns as f64 / 1e7);
            frame = number(&FRAME_WIDTH).zip(number(&FRAME_HEIGHT)).map(|(w, h)| (w as u32, h as u32)).filter(|&(w, h)| w > 0 && h > 0);
        }
    }
    Row { pixels: thumbnail(&wide, side), path, duration, frame }
}

/// The shell's thumbnail of the file, at most `side` pixels across, as premultiplied BGRA.
fn thumbnail(wide: &HSTRING, side: i32) -> Option<Pixels> {
    // SAFETY: the factory is asked for a bitmap, which is read and deleted here.
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(wide, None).ok()?;
        let bmp = f.GetImage(SIZE { cx: side, cy: side }, SIIGBF_THUMBNAILONLY).ok()?;
        let got = pixels_of(bmp);
        let _ = DeleteObject(bmp.into());
        got
    }
}

/// The pixels of a 32-bit bitmap as premultiplied BGRA (a thumbnail with no alpha at all is opaque).
fn pixels_of(bmp: HBITMAP) -> Option<Pixels> {
    // SAFETY: the bitmap is read through GetDIBits into a buffer of exactly width * height pixels.
    unsafe {
        let mut bm = BITMAP::default();
        if GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some((&raw mut bm).cast())) == 0 || bm.bmWidth <= 0 || bm.bmHeight == 0 {
            return None;
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
        let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u32; (w * h) as usize];
        let dc = GetDC(None);
        let n = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if n == 0 {
            return None;
        }
        premultiplied(&mut px);
        Some(Pixels { w: w as u32, h: h as u32, bgra: px })
    }
}

/// A thumbnail with no alpha at all is opaque; one with straight alpha is premultiplied, for Direct2D.
fn premultiplied(px: &mut [u32]) {
    if px.iter().all(|p| p >> 24 == 0) {
        px.iter_mut().for_each(|p| *p |= 0xff00_0000);
    } else if px.iter().any(|p| {
        let a = p >> 24;
        (p >> 16 & 255) > a || (p >> 8 & 255) > a || (p & 255) > a
    }) {
        for p in px {
            let a = *p >> 24;
            let m = |s: u32| ((*p >> s & 255) * a + 127) / 255;
            *p = a << 24 | m(16) << 16 | m(8) << 8 | m(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::engine::mf::synth;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("winrust-vv-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn collect(rx: &mpsc::Receiver<Row>, n: usize) -> Vec<Row> {
        let end = Instant::now() + Duration::from_secs(30);
        let mut rows = Vec::new();
        while rows.len() < n && Instant::now() < end {
            if let Ok(r) = rx.recv_timeout(Duration::from_millis(200)) {
                rows.push(r);
            }
        }
        rows
    }

    #[test]
    fn a_straight_alpha_thumbnail_is_premultiplied_and_one_without_alpha_is_opaque() {
        let mut opaque = vec![0x0010_2030, 0x0040_5060];
        premultiplied(&mut opaque);
        assert_eq!(opaque, vec![0xFF10_2030, 0xFF40_5060]);
        let mut straight = vec![0x80FF_FFFF, 0xFF11_2233];
        premultiplied(&mut straight);
        assert_eq!(straight, vec![0x8080_8080, 0xFF11_2233]);
        let mut already = vec![0x8040_4040];
        premultiplied(&mut already);
        assert_eq!(already, vec![0x8040_4040], "premultiplied already: no colour above its alpha");
    }

    #[test]
    fn the_shell_gives_the_length_and_the_frame_of_a_clip_and_nothing_for_a_file_that_is_no_video() {
        let Some(clip) = synth::make(true) else {
            eprintln!("skipped: this machine has no H.264 or AAC encoder");
            return;
        };
        let dir = temp_dir("shelf");
        let (video, junk) = (dir.join("clip.mp4"), dir.join("notes.mp4"));
        std::fs::copy(&clip.path, &video).unwrap();
        std::fs::write(&junk, vec![0x5Au8; 2048]).unwrap();
        let (tx, rx) = mpsc::channel();
        let worker = spawn(move |r| {
            let _ = tx.send(r);
        })
        .expect("the thread starts");
        let started = Instant::now();
        worker.want(vec![video.clone(), junk.clone()], 208);
        let rows = collect(&rx, 2);
        drop(worker);
        assert_eq!(rows.iter().map(|r| &r.path).collect::<Vec<_>>(), vec![&video, &junk], "in the order asked, one row each");
        let (a, b) = (&rows[0], &rows[1]);
        eprintln!(
            "shelf: clip {:.2} s {:?} thumbnail {:?}; junk {:.2} s {:?} thumbnail {:?}; both in {} ms",
            a.duration,
            a.frame,
            a.pixels.as_ref().map(|p| (p.w, p.h)),
            b.duration,
            b.frame,
            b.pixels.as_ref().map(|p| (p.w, p.h)),
            started.elapsed().as_millis()
        );
        if a.duration == 0.0 && a.frame.is_none() {
            eprintln!("skipped the rest: the shell has no property handler for mp4 here");
        } else {
            assert!((a.duration - 4.0).abs() < 0.2, "duration {}", a.duration);
            assert_eq!(a.frame, Some((synth::W, synth::H)));
        }
        if let Some(p) = &a.pixels {
            assert!(p.w > 0 && p.h > 0 && p.bgra.len() == (p.w * p.h) as usize && p.bgra.iter().all(|px| px >> 24 == 0xFF), "an opaque picture of the right size");
        }
        assert!(b.duration == 0.0 && b.frame.is_none() && b.pixels.is_none(), "a file that is no video has nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_list_replaces_the_one_being_worked_and_a_missing_file_comes_back_empty() {
        let dir = temp_dir("shelf-list");
        let gone: Vec<PathBuf> = (0..200).map(|i| dir.join(format!("missing-{i}.mp4"))).collect();
        let last = dir.join("last.mp4");
        let (tx, rx) = mpsc::channel();
        let worker = spawn(move |r| {
            let _ = tx.send(r);
        })
        .expect("the thread starts");
        worker.want(gone, 208);
        worker.want(vec![last.clone()], 208);
        let (mut rows, end) = (Vec::new(), Instant::now() + Duration::from_secs(10));
        while Instant::now() < end {
            if let Ok(r) = rx.recv_timeout(Duration::from_millis(200)) {
                let done = r.path == last;
                rows.push(r);
                if done {
                    break;
                }
            }
        }
        eprintln!("{} rows of 201 were worked before the newest list was done", rows.len());
        // whatever of the first list was started before the second came, the second is done, and last
        assert!(rows.last().is_some_and(|r| r.path == last), "the newest list is worked");
        assert!(rows.iter().all(|r| r.duration == 0.0 && r.frame.is_none() && r.pixels.is_none()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
