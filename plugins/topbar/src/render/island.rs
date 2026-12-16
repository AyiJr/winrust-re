//! `topbar --render-panel <file.png> island [line|compact|open] [music|paused|none] [track=0..3] [batt=<percent>|batt=no] [charging]
//! [remind] [muted] [notch] [thin] [pin] [hover=prev|play|next] [press] [fs] [still] [t=<ms>] [ran=<ms>] [scale=1.5] [op=85] [light]
//! [lang=ru]`
//!
//! The Dynamic Island in one state of the mockup, on a plain backdrop the size of its window. `t=<ms>` is so long after the change
//! from the compact view to the asked one (5 s: at rest), `ran=<ms>` how long a long title has run. And its part of `--bench`.
use super::*;
use i18n::style::Anim;
use std::sync::Arc;
use ui::island::{Cover, Facts, Island, Place, Track, Zone};

/// The mockup's tracks: title, artist, elapsed and left in seconds, whether there is a cover.
const TRACKS: [(&str, &str, i64, i64, bool); 4] = [
    ("Blinding Lights", "The Weeknd", 84, 141, true),
    ("Bohemian Rhapsody", "Queen", 158, 89, true),
    ("Several Species of Small Furry Animals Gathered Together in a Cave and Grooving with a Pict", "Pink Floyd", 41, 307, true),
    ("", "", 182, 43, false),
];

/// A made-up cover: warm light over a dark hill, in another colour for each track.
fn cover(n: usize) -> Arc<Cover> {
    const SIDE: u32 = 208;
    let (sky, sun) = [([24.0, 18.0, 60.0], [250.0, 90.0, 60.0]), ([20.0, 60.0, 80.0], [240.0, 210.0, 120.0]), ([60.0, 24.0, 70.0], [90.0, 200.0, 230.0])][n % 3];
    let px = (0..SIDE * SIDE).map(|i| {
        let (x, y) = ((i % SIDE) as f32 / SIDE as f32, (i / SIDE) as f32 / SIDE as f32);
        let d = ((x - 0.62).powi(2) + (y - 0.42).powi(2)).sqrt();
        let glow = if d < 0.16 { 1.0 } else { (1.0 - (d - 0.16) / 0.6).clamp(0.0, 1.0).powi(2) * 0.8 };
        let hill = if y > 0.72 + 0.1 * (x * 7.0).sin() { 0.25 } else { 1.0 };
        (0..3).fold(0xff00_0000, |p, k| p | (((sky[k] + (sun[k] - sky[k]) * glow) * hill) as u32) << (16 - 8 * k))
    });
    Arc::new(Cover { side: SIDE, px: px.collect() })
}

pub(crate) fn demo_track(n: usize, playing: bool, now: u64) -> Track {
    let (title, artist, at, left, art) = TRACKS[n % TRACKS.len()];
    Track { title: title.into(), artist: artist.into(), playing, place: Some(Place { at: at * 1000, len: (at + left) * 1000, stamp: now }), cover: art.then(|| cover(n)) }
}

pub(crate) fn demo_facts() -> Facts {
    Facts {
        time: "03:57".into(),
        date: t!("чт, 26 нояб.", "Thu, 26 Nov", ja: "11月26日 (木)", pt: "qui, 26 nov", zh: "11月26日 周四").into(),
        battery: Some((98, false)),
        volume: Some((72, false)),
        reminder: None,
        notch: false,
        thin: false,
        hidden: false,
        motion: Anim::Full,
        opacity: 85,
        keep: false,
        max_line: false,
    }
}

pub(crate) unsafe fn render_island(args: &[String]) {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let Some(file) = args.first() else { return };
    // the language and the accent are this process's alone
    std::env::set_var("ProgramData", std::env::temp_dir().join("topbar-render"));
    let val = |k: &str| args.iter().find_map(|a| a.strip_prefix(k).and_then(|a| a.strip_prefix('=')));
    let has = |k: &str| args.iter().any(|a| a == k);
    i18n::set_lang(i18n::Lang::parse(val("lang").unwrap_or("en")));
    i18n::style::set_accent(i18n::style::Accent::parse(val("accent").unwrap_or("blue")));
    i18n::style::set_light(has("light"));
    let scale: f32 = val("scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let t: u64 = val("t").and_then(|s| s.parse().ok()).unwrap_or(5000);
    let ran: u64 = val("ran").and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut f = demo_facts();
    f.battery = if val("batt") == Some("no") { None } else { Some((val("batt").and_then(|s| s.parse().ok()).unwrap_or(98), has("charging"))) };
    f.volume = Some((72, has("muted")));
    f.reminder = has("remind").then(|| (t!("Сегодня, 15:30", "Today, 15:30", ja: "今日 15:30", pt: "Hoje, 15:30", zh: "今天 15:30").into(), t!("Позвонить маме", "Call mom", ja: "母に電話", pt: "Ligar para a mãe", zh: "给妈妈打电话").into()));
    (f.notch, f.thin) = (has("notch"), has("thin"));
    // maxline: a window is maximized and the island rests as the line near the edge; keep: a playing track keeps it open
    (f.max_line, f.keep) = (has("maxline"), has("keep"));
    f.opacity = val("op").and_then(|s| s.parse().ok()).unwrap_or(85);
    if has("still") {
        f.motion = Anim::Off;
    }
    let Ok(mut gfx) = ui::gfx::Gfx::new(scale) else { return };
    // long before: the compact view at rest, with its music
    let t0 = 100_000 + ran;
    let mut isl = Island::new(f, 0);
    if !has("none") {
        let n = val("track").and_then(|s| s.parse().ok()).unwrap_or(0);
        isl.set_track(Some(demo_track(n, !has("paused"), t0 + t)), 100_000);
    }
    let _ = isl.frame(&mut gfx, t0 - 1);
    isl.wants(t0, |w| {
        w.pin = has("pin");
        w.hover = has("open");
        w.folded = has("line");
    });
    if has("fs") {
        let f = Facts { hidden: true, ..isl.facts().clone() };
        isl.set_facts(f, t0);
    }
    if let Some(z) = val("hover") {
        isl.point(Some(match z { "prev" => Zone::Prev, "next" => Zone::Next, _ => Zone::Play }), t0);
    }
    if has("press") {
        isl.press(t0);
    }
    // (motion that is off leaves nothing to wait for)
    let _ = isl.frame(&mut gfx, t0 + t);
    let (alpha, dy) = isl.fade(t0 + t);
    let (w, h) = isl.surface().size();
    let mut canvas: Vec<u32> = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let c = |a: f32, b: f32| (a + (b - a) * (x * 0.4 + y * 0.6)) as u32;
            if i18n::style::light() { 0xff00_0000 | c(176.0, 222.0) << 16 | c(200.0, 214.0) << 8 | c(232.0, 226.0) } else { 0xff00_0000 | c(38.0, 92.0) << 16 | c(58.0, 66.0) << 8 | c(92.0, 110.0) }
        })
        .collect();
    blend(&mut canvas, (w, h), isl.surface().pixels(), w, (0, (dy * scale).round() as i32), (alpha * 255.0).round() as u8);
    if gfx.save_png(file, w as u32, h as u32, &canvas).is_err() {
        let _ = std::fs::write(format!("{file}.err.txt"), "could not write the png");
    }
}

/// The island's lines of `--bench`: a frame while it grows, and the ones the equalizer and a long title ask for.
pub(super) unsafe fn bench() {
    for (name, n, open) in [("island-grow", 0, None), ("island-compact", 0, Some(false)), ("island-long", 2, Some(false)), ("island-open", 2, Some(true))] {
        let Ok(mut gfx) = ui::gfx::Gfx::new(1.0) else { return };
        let mut isl = Island::new(demo_facts(), 0);
        isl.set_track(Some(demo_track(n, true, 0)), 0);
        isl.wants(0, |w| w.pin = open == Some(true));
        let _ = isl.frame(&mut gfx, 5000);
        isl.wants(5000, |w| w.pin = open != Some(false));
        let mut bench = Bench::new();
        for i in 0..120u64 {
            windows_sys::Win32::Graphics::Dwm::DwmFlush();
            ui::gfx::bench_start();
            let start = std::time::Instant::now();
            isl.frame(&mut gfx, 5000 + i * if open.is_none() { 4 } else { 33 });
            let elapsed = start.elapsed();
            let end = ui::gfx::bench_end();
            let start = std::time::Instant::now();
            bench.show(0, isl.surface(), 255);
            ui::gfx::commit();
            bench.record(elapsed, end, start.elapsed(), ui::gfx::gpu_wait());
        }
        bench.report(name);
    }
}
