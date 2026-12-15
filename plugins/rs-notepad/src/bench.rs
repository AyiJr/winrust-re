//! `--bench`: what big files cost. Files of 1 MB and 50 MB are made in a temporary folder and opened, typed into, scrolled, searched and
//! saved through the window's own code, each key with the frame it makes, into a surface in memory (no window). Memory is what the process
//! holds more than before the file was opened: the working set and the private bytes.
use std::fmt::Write as _;
use std::time::Instant;

use winrust_ui::core::Core;
use winrust_ui::frame::Mods;
use winrust_ui::gfx::{Gfx, Surface};
use winrust_ui::selftest::memory_now;

use crate::doc::Doc;
use crate::find::{Query, find_all};
use crate::view::demo::plain;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// A log's lines of unlike lengths, `size` bytes of them; a line in eight has letters beyond the Latin ones.
fn make(size: usize) -> Vec<u8> {
    let mut s = String::with_capacity(size + 200);
    let mut n = 0u64;
    while s.len() < size {
        n += 1;
        let _ = write!(s, "2026-12-15 12:{:02}:{:02}.{:03} [worker-{}] request {n} took {} ms", n / 60 % 60, n % 60, n * 7 % 1000, n % 16, n * 31 % 900);
        for k in 0..n % 5 {
            let _ = write!(s, " field{k}=value{}", n * (k + 3) % 10007);
        }
        s.push_str(if n.is_multiple_of(8) { " готово\r\n" } else { "\r\n" });
    }
    s.into_bytes()
}

fn line(what: &str, mut v: Vec<f64>) {
    v.sort_by(f64::total_cmp);
    println!("  {what:<34} mean {:7.2}   p95 {:7.2}   max {:7.2} ms", v.iter().sum::<f64>() / v.len() as f64, v[v.len() * 95 / 100], v[v.len() - 1]);
}

pub fn run() -> i32 {
    // SAFETY: COM for this thread, once; Direct2D's images need it.
    unsafe { windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32) };
    let dir = std::env::temp_dir().join(format!("rs-notepad-bench-{}", std::process::id()));
    if std::fs::create_dir_all(&dir).is_err() {
        return 1;
    }
    for size in [1usize << 20, 50 << 20] {
        let path = dir.join(format!("{}.log", size >> 20));
        // one byte under the limit at the most
        let bytes = make(size - 400);
        if std::fs::write(&path, &bytes).is_err() {
            return 1;
        }
        println!("{} MB, {} lines", size >> 20, bytes.iter().filter(|&&b| b == b'\n').count());
        drop(bytes);
        let Ok(mut g) = Gfx::new(1.0) else { return 1 };
        let mut surf = Surface::new();
        let (w0, p0) = memory_now();
        let t = Instant::now();
        let Ok(d) = Doc::open(1, &path, None) else { return 1 };
        let read = ms(t);
        let mut core = Core::new(Box::new(plain(d)), (1280.0, 720.0), 1.0, 0);
        let mut now = 1_000_000;
        let mut frame = |core: &mut Core, now: u64| {
            let _ = g.paint(&mut surf, 1280, 720, |c| core.draw(c, now));
        };
        frame(&mut core, now);
        println!("  open: read and decoded {read:.1} ms, with the first frame {:.1} ms", ms(t));
        let (w1, p1) = memory_now();
        println!("  memory: {:+.1} MB working set, {:+.1} MB private", w1 - w0, p1 - p0);
        for (name, vk) in [("at the start", 0x24), ("at the end", 0x23)] {
            core.key(vk, Mods { ctrl: true, shift: false }, false, now);
            frame(&mut core, now);
            for (what, text) in [("typing", Some("a")), ("Enter", None)] {
                let v = (0..200)
                    .map(|_| {
                        now += 30;
                        let t = Instant::now();
                        match text {
                            Some(s) => core.text(s, now),
                            None => {
                                core.key(0x0D, Mods::default(), false, now);
                            }
                        }
                        frame(&mut core, now);
                        ms(t)
                    })
                    .collect();
                line(&format!("{what} {name}, key + frame"), v);
            }
        }
        core.key(0x24, Mods { ctrl: true, shift: false }, false, now);
        let v = (0..200)
            .map(|_| {
                now += 16;
                let t = Instant::now();
                core.key(0x22, Mods::default(), false, now);
                frame(&mut core, now);
                ms(t)
            })
            .collect();
        line("Page Down, key + frame", v);
        drop(core);
        let Ok(mut d) = Doc::open(1, &path, None) else { return 1 };
        let t = Instant::now();
        let n = find_all(&d.buf, &Query { text: "Request 1".into(), case: false, word: false }).len();
        println!("  find all ({n} places) {:.1} ms", ms(t));
        d.typed("x", 0);
        let t = Instant::now();
        let (b, _) = d.bytes();
        let packed = ms(t);
        if d.write(&path, &b).is_err() {
            return 1;
        }
        println!("  save: encoded {packed:.1} ms, with the disk {:.1} ms", ms(t));
    }
    let _ = std::fs::remove_dir_all(&dir);
    0
}
