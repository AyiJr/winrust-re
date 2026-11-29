//! The picker and the recording drawn into PNGs from a made-up desktop (`--render-panel shot|shot-window|shot-full|shot-opts|
//! shot-count|rec-pick|rec-live`), and the live windows checked on a stage (`--render-panel shot-live`).
use super::*;

/// A desktop to work on: a bright wallpaper with three light windows, so the dimming of the picker shows (1:1 at `k`).
pub(crate) fn demo_screen(w: i32, h: i32, k: f32) -> Vec<u32> {
    let mut px: Vec<u32> = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let c = |a: f32, b: f32| (a + (b - a) * (0.55 * x + 0.45 * y)) as u32;
            0xff00_0000 | c(70.0, 196.0) << 16 | c(130.0, 110.0) << 8 | c(220.0, 214.0)
        })
        .collect();
    let mut rect = |x0: f32, y0: f32, x1: f32, y1: f32, col: u32| {
        for y in ((y0 * k) as i32).max(0)..((y1 * k) as i32).min(h) {
            for x in ((x0 * k) as i32).max(0)..((x1 * k) as i32).min(w) {
                px[(y * w + x) as usize] = col;
            }
        }
    };
    // back to front: the picker's list is topmost first
    for (n, &(_, x, y, ww, hh)) in DEMO_WINDOWS.iter().enumerate().rev() {
        rect(x, y, x + ww, y + hh, 0xfff4_f5f9);
        rect(x, y, x + ww, y + 36.0, 0xffdf_e3ec);
        rect(x + 14.0, y + 12.0, x + 60.0, y + 24.0, 0xffb4_bccd);
        let hero = [0xff4a_7be0_u32, 0xffe0_6a4a, 0xff3f_b07a][n % 3];
        rect(x + 24.0, y + 64.0, x + ww * 0.5, y + hh * 0.5, hero);
        rect(x + ww * 0.58, y + 64.0, x + ww - 24.0, y + 84.0, 0xffc9_cfdc);
        rect(x + ww * 0.58, y + 100.0, x + ww * 0.85, y + 116.0, 0xffdc_e0ea);
        rect(x + 24.0, y + hh * 0.62, x + ww - 24.0, y + hh * 0.62 + 18.0, 0xffd2_d7e3);
        rect(x + 24.0, y + hh * 0.62 + 34.0, x + ww * 0.7, y + hh * 0.62 + 50.0, 0xffe2_e6ef);
    }
    px
}

const DEMO_WINDOWS: [(&str, f32, f32, f32, f32); 3] = [("Terminal", 900.0, 60.0, 380.0, 300.0), ("File manager", 520.0, 240.0, 860.0, 560.0), ("Photo viewer", 60.0, 130.0, 760.0, 470.0)];

/// The demo's windows as a picker would list them (topmost first).
pub(crate) fn demo_windows(k: f32) -> Vec<Win> {
    DEMO_WINDOWS
        .into_iter()
        .enumerate()
        .map(|(i, (t, x, y, w, h))| Win { rect: IRect::new((x * k) as i32, (y * k) as i32, ((x + w) * k) as i32, ((y + h) * k) as i32), title: t.into(), hwnd: i as isize + 1 })
        .collect()
}

/// The windows of the demo's strip, topmost first: the three the demo screen draws, three that are hidden behind them, one minimized
/// and two on a second monitor (right of the first); `n` of them are used. (x, y, w, h in DIPs, the program
/// whose icon the card shows, minimized.)
const DEMO_STRIP: [(&str, f32, f32, f32, f32, &str, bool); 14] = [
    ("Terminal", 900.0, 60.0, 380.0, 300.0, r"C:\Windows\System32\cmd.exe", false),
    ("File manager", 520.0, 240.0, 860.0, 560.0, r"C:\Windows\explorer.exe", false),
    ("Photo viewer", 60.0, 130.0, 760.0, 470.0, r"C:\Windows\System32\mspaint.exe", false),
    ("Lemxy/WinRust \u{b7} GitHub \u{2014} Edge", 560.0, 280.0, 700.0, 440.0, r"C:\Windows\System32\mmc.exe", false),
    ("Telegram", 100.0, 170.0, 420.0, 380.0, r"C:\Windows\System32\SnippingTool.exe", false),
    ("Claude", 90.0, 160.0, 600.0, 420.0, r"C:\Windows\System32\charmap.exe", false),
    ("Untitled \u{2014} Notepad", 300.0, 200.0, 600.0, 400.0, r"C:\Windows\System32\notepad.exe", true),
    ("Spotify", 1500.0, 100.0, 700.0, 500.0, r"C:\Windows\System32\calc.exe", false),
    ("Discord", 1600.0, 300.0, 700.0, 500.0, r"C:\Windows\regedit.exe", false),
    ("Windows PowerShell", 700.0, 120.0, 500.0, 300.0, r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", true),
    ("Settings", 1500.0, 150.0, 800.0, 600.0, r"C:\Windows\System32\control.exe", false),
    ("Resource Monitor", 1520.0, 180.0, 800.0, 600.0, r"C:\Windows\System32\perfmon.exe", false),
    ("Disk Management", 150.0, 175.0, 500.0, 300.0, r"C:\Windows\System32\diskmgmt.msc", true),
    ("Event Viewer", 1700.0, 220.0, 700.0, 500.0, r"C:\Windows\System32\eventvwr.exe", false),
];

/// A made-up window picture for a window that is not on the demo screen: a title bar, a sidebar and some content in a colour of its own.
fn demo_picture(seed: usize, w: i32, h: i32) -> Vec<u32> {
    let hue = [(40u32, 90u32, 200u32), (30, 160, 120), (200, 90, 50), (120, 70, 190), (20, 130, 170), (190, 150, 40)][seed % 6];
    let mut px = vec![0xff1c_1e26u32; (w * h) as usize];
    let mut rect = |x0: f32, y0: f32, x1: f32, y1: f32, c: u32| {
        for y in ((y0 * h as f32) as i32).max(0)..((y1 * h as f32) as i32).min(h) {
            for x in ((x0 * w as f32) as i32).max(0)..((x1 * w as f32) as i32).min(w) {
                px[(y * w + x) as usize] = 0xff00_0000 | c;
            }
        }
    };
    rect(0.0, 0.0, 1.0, 0.07, 0x2a2c36);
    rect(0.0, 0.07, 0.22, 1.0, 0x23252e);
    rect(0.30, 0.18, 0.62, 0.46, hue.0 << 16 | hue.1 << 8 | hue.2);
    rect(0.68, 0.18, 0.94, 0.26, 0x3a3d4a);
    rect(0.68, 0.32, 0.88, 0.38, 0x2f323e);
    rect(0.30, 0.56, 0.94, 0.64, 0x2f323e);
    rect(0.30, 0.72, 0.80, 0.78, 0x2a2d38);
    px
}

/// The demo's strip: the cards for the windows of `DEMO_STRIP` seen from the first of two monitors, their icons and the pictures the
/// host would have given them (cut from the demo screen for the windows in sight, a made-up picture for the others).
unsafe fn demo_strip(scale: f32, mon: Mon, screen: &[u32], n: usize) -> (Vec<PickWin>, Vec<(isize, model::Thumb)>) {
    let mons = [mon, Mon { rect: IRect::new(mon.rect.r, 0, mon.rect.r * 2, mon.rect.b), scale }];
    let list: Vec<_> = DEMO_STRIP.iter().take(n).collect();
    let raw: Vec<RawWin> = list
        .iter()
        .enumerate()
        .map(|(i, &&(t, x, y, w, h, _, min))| RawWin { hwnd: i as isize + 1, title: t.into(), rect: IRect::new((x * scale) as i32, (y * scale) as i32, ((x + w) * scale) as i32, ((y + h) * scale) as i32), minimized: min })
        .collect();
    let mut strip = model::strip_of(&raw, &mons, 0);
    let mut thumbs = Vec::new();
    for w in &mut strip {
        let n = (w.hwnd - 1) as usize;
        let ic = item_icon(list[n].5, 48);
        (w.icon, w.tint) = (ic as isize, (!ic.is_null()).then(|| icon_color(ic)));
        match w.at {
            Where::Visible => {
                let r = w.rect.intersect(mon.rect).unwrap_or(w.rect);
                let (px, cw, ch) = crop(screen, mon.rect, r);
                thumbs.extend(model::thumb_of(&px, cw, ch, scale).map(|t| (w.hwnd, t)));
            }
            Where::Covered | Where::Monitor(_) => {
                let (pw, ph) = ((w.rect.w() / 2).max(2), (w.rect.h() / 2).max(2));
                thumbs.extend(model::thumb_of(&demo_picture(n, pw, ph), pw, ph, scale).map(|t| (w.hwnd, t)));
            }
            Where::Minimized => {}
        }
    }
    (strip, thumbs)
}

/// Renders one picker state to `file` (device pixels, the monitor is 1440 x 900 DIPs at `scale`).
pub(crate) unsafe fn render(args: &[String]) {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let (Some(file), Some(what)) = (args.first(), args.get(1)) else { return };
    let get = |k: &str| args.iter().skip(2).find_map(|a| a.strip_prefix(k).and_then(|v| v.strip_prefix('=')));
    let scale: f32 = get("scale").and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let t: u64 = get("t").and_then(|v| v.parse().ok()).unwrap_or(5000);
    let lang = get("lang").unwrap_or("en");
    i18n::set_lang(i18n::Lang::parse(lang));
    i18n::style::set_accent(i18n::style::Accent::parse(get("accent").unwrap_or("blue")));
    let (w, h) = ((1440.0 * scale).round() as i32, (900.0 * scale).round() as i32);
    let mon = Mon { rect: IRect::new(0, 0, w, h), scale };
    let mut gfx = Gfx::new(scale).expect("the renderer");
    let screen = demo_screen(w, h, scale);
    let base = 1_000_000u64;
    let mut surf = Surface::new();
    let flag = |n: &str| args.iter().skip(2).any(|a| a == n);
    let region = |x: f32, y: f32, ww: f32, hh: f32| IRect::new((x * scale) as i32, (y * scale) as i32, ((x + ww) * scale) as i32, ((y + hh) * scale) as i32);
    let mut opts = Opts { kind: if flag("rec") || what.starts_with("rec") { Kind::Rec } else { Kind::Shot }, ..Opts::default() };
    for a in args.iter().skip(2) {
        match a.as_str() {
            "window" => opts.mode = Mode::Window,
            "full" => opts.mode = Mode::Full,
            "noclip" => opts.clip = false,
            "nomic" => opts.mic = false,
            "delay" => opts.delay = 3,
            _ => {}
        }
    }
    let mut snip = Snip::new(vec![mon], demo_windows(scale), opts, 0, base);
    snip.opts.mode = opts.mode;
    let pic_px = screen.clone();
    let mut pic: Option<Picture> = None;
    let present = |gfx: &mut Gfx, surf: &mut Surface, snip: &Snip, t: u64, pic: &mut Option<Picture>| {
        let _ = gfx.paint(surf, w, h, |c| {
            if pic.is_none() {
                *pic = c.pixels(&pic_px, w, h);
            }
            snip.paint(c, 0, pic.as_ref(), t);
        });
    };
    let mut out: Vec<u32>;
    let mut size = (w, h);
    match what.as_str() {
        "shot" | "shot-window" | "shot-full" | "shot-opts" | "rec-pick" | "shot-strip" | "rec-strip" => {
            match what.as_str() {
                "shot-strip" | "rec-strip" => {
                    snip.set_mode(Mode::Window, base);
                    if !flag("nowin") {
                        let (strip, thumbs) = demo_strip(scale, mon, &screen, get("n").and_then(|v| v.parse().ok()).unwrap_or(9));
                        snip.set_strip(strip, base);
                        for (h, th) in thumbs {
                            snip.set_thumb(h, th);
                        }
                    } else {
                        snip.set_strip(Vec::new(), base);
                    }
                    if let Some(n) = get("scroll").and_then(|v| v.parse::<f32>().ok()) {
                        snip.scroll_by(n);
                    }
                    if let Some(i) = get("card").and_then(|v| v.parse::<usize>().ok()) {
                        snip.point_at(Some(Ctl::Pick(i)), base + 1);
                    } else if flag("onstrip") {
                        snip.point_at(Some(Ctl::Strip), base + 1);
                    } else if let Some(p) = get("cur").and_then(|v| v.split_once(',')).and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))) {
                        snip.move_to(((p.0 * scale) as i32, (p.1 * scale) as i32), base + 1);
                    }
                    if flag("press") {
                        snip.press((0, 0), Hit::Ctl(Ctl::Pick(get("card").and_then(|v| v.parse().ok()).unwrap_or(0))), base + 2);
                    }
                }
                "shot-window" => {
                    snip.set_mode(Mode::Window, base);
                    snip.move_to(((get("x").and_then(|v| v.parse::<f32>().ok()).unwrap_or(620.0) * scale) as i32, (get("y").and_then(|v| v.parse::<f32>().ok()).unwrap_or(340.0) * scale) as i32), base);
                }
                "shot-full" => snip.set_mode(Mode::Full, base),
                _ => {
                    if !flag("empty") {
                        let (x, y, ww, hh) = (452.0, 188.0, 520.0, 330.0);
                        let r = if what == "rec-pick" { region(300.0, 120.0, 840.0, 560.0) } else { region(x, y, ww, hh) };
                        let p = (r.l, r.t);
                        snip.press(p, Hit::Canvas, base);
                        snip.move_to((r.r, r.b), base + 1);
                        snip.release(base + 2);
                    } else if let Some(p) = get("cur").and_then(|v| v.split_once(',')).and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))) {
                        snip.move_to(((p.0 * scale) as i32, (p.1 * scale) as i32), base);
                    }
                    if what == "shot-opts" {
                        snip.press((0, 0), Hit::Ctl(Ctl::Gear), base + 3);
                    }
                }
            }
            if let Some(i) = get("hover").and_then(|v| v.parse::<usize>().ok()) {
                let c = [Ctl::Kind(Kind::Shot), Ctl::Kind(Kind::Rec), Ctl::Mode(Mode::Region), Ctl::Mode(Mode::Window), Ctl::Mode(Mode::Full), Ctl::Gear, Ctl::Close, Ctl::Cancel, Ctl::Copy, Ctl::Go][i.min(9)];
                snip.point_at(Some(c), base + 3);
            }
            if flag("flash") {
                snip.flash(base + 4);
            }
            if flag("rec-kind") {
                snip.set_kind(Kind::Rec, base + 4);
            }
            present(&mut gfx, &mut surf, &snip, base + t, &mut pic);
            out = surf.pixels().to_vec();
            if let Some(f) = get("dump") {
                let lay = snip.layout(0, &mut |s, f| gfx.measure(s, f));
                let text: String = lay.items.iter().map(|(c, r)| format!("{c:?} {:.1},{:.1},{:.1},{:.1}\n", r.x, r.y, r.w, r.h)).chain([format!("tool {:?}\npop {:?}\nbar {:?}\nlabel {:?}\n", lay.tool, lay.pop, lay.bar, lay.label)]).collect();
                let _ = std::fs::write(f, text);
            }
        }
        "shot-count" => {
            // what the screen shows during a countdown: the desktop and the disc
            out = screen.clone();
            let sz = 180.0;
            let px = (sz * scale).round() as i32;
            let mut disc = Surface::new();
            let _ = gfx.paint(&mut disc, px, px, |c| model::paint_count(c, sz, get("n").and_then(|v| v.parse().ok()).unwrap_or(3), base, base + t.min(5000)));
            crate::render::blend(&mut out, (w, h), disc.pixels(), px, ((w - px) / 2, (h - px) / 2), 255);
        }
        "rec-live" => {
            out = screen.clone();
            let area = region(get("ax").and_then(|v| v.parse().ok()).unwrap_or(300.0), get("ay").and_then(|v| v.parse().ok()).unwrap_or(120.0), 840.0, 560.0);
            let secs: u64 = get("secs").and_then(|v| v.parse().ok()).unwrap_or(12);
            let view = RecView { time: model::clock_text(secs), meter: (!flag("nomic")).then(|| model::meter_bars(get("level").and_then(|v| v.parse().ok()).unwrap_or(0.6), 0.3)), hot: f32::from(flag("hot")), down: false, since: base, leaving: None, window: flag("window"), full: false };
            let m = Mon { rect: IRect::new(0, 0, w, h), scale };
            let margin = (8.0 * scale).round() as i32;
            let fr = IRect::new(area.l - margin, area.t - margin, area.r + margin, area.b + margin);
            let mut s1 = Surface::new();
            let ad = area.dip(fr, scale);
            let _ = gfx.paint(&mut s1, fr.w(), fr.h(), |c| model::paint_rec_frame(c, ad, &view, base + t));
            crate::render::blend(&mut out, (w, h), s1.pixels(), fr.w(), (fr.l, fr.t), 255);
            let width = model::pill_width(&mut |s, f| gfx.measure(s, f), !flag("nomic"), "0:00");
            let (wd, ht) = (((width + 2.0 * PAD) * scale).round() as i32, ((44.0 + 2.0 * PAD) * scale).round() as i32);
            let top = model::pill_top(area.dip(m.rect, scale), 900.0, false);
            let mut s2 = Surface::new();
            let _ = gfx.paint(&mut s2, wd, ht, |c| model::paint_pill(c, (PAD, PAD), &view, base + t));
            let x = ((1440.0 - width) / 2.0 * scale).round() as i32 - (PAD * scale).round() as i32;
            let y = (top * scale).round() as i32 - (PAD * scale).round() as i32;
            crate::render::blend(&mut out, (w, h), s2.pixels(), wd, (x, y), 255);
        }
        _ => return,
    }
    if let Some(rect) = get("crop").and_then(|v| {
        let n: Vec<f32> = v.split(',').filter_map(|p| p.parse().ok()).collect();
        (n.len() == 4).then(|| ((n[0] * scale) as i32, (n[1] * scale) as i32, (n[2] * scale) as i32, (n[3] * scale) as i32))
    }) {
        let (x0, y0, x1, y1) = (rect.0.max(0), rect.1.max(0), rect.2.min(w), rect.3.min(h));
        let mut c = Vec::new();
        for y in y0..y1 {
            c.extend_from_slice(&out[(y * w + x0) as usize..(y * w + x1) as usize]);
        }
        size = (x1 - x0, y1 - y0);
        out = c;
    }
    if gfx.save_png(file, size.0 as u32, size.1 as u32, &out).is_err() {
        let _ = std::fs::write(format!("{file}.err.txt"), "could not write the png");
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// `--render-panel shot-live <report.txt>`: the real windows on a stage

/// The pixel at a screen point as (r, g, b).
unsafe fn pixel(x: i32, y: i32) -> (i32, i32, i32) {
    let dc = GetDC(null_mut());
    let c = GetPixel(dc, x, y);
    ReleaseDC(null_mut(), dc);
    ((c & 255) as i32, ((c >> 8) & 255) as i32, ((c >> 16) & 255) as i32)
}

fn near(a: (i32, i32, i32), b: (i32, i32, i32), tol: i32) -> bool {
    (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol && (a.2 - b.2).abs() <= tol
}

/// Opens the picker on a fake 480 x 300 desktop in the top left corner of the screen (never active, each phase gone within two
/// seconds), drives it with the model's own input handlers and reads pixels back: that the thread starts, the composed windows
/// show what was painted, a selection brightens its inside, the recording's frame and control come up where they should, and that
/// the thread ends when everything is closed. Nothing is captured, saved or put on the clipboard, and no input is sent.
pub(crate) unsafe fn smoke(args: &[String]) {
    use std::sync::mpsc;
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    SetThreadDpiAwarenessContext(-4isize as _);
    let mut report = Vec::new();
    let mut check = |name: &str, ok: bool, detail: String| report.push(format!("{} {name}: {detail}", if ok { "ok  " } else { "FAIL" }));
    let mon = Mon { rect: IRect::new(0, 0, 480, 300), scale: 1.0 };
    let (red, blue) = ((200, 60, 60), (60, 60, 200));
    let frozen: Vec<u32> = (0..480 * 300).map(|i| if i % 480 < 240 { 0xff00_0000 | (200 << 16) | (60 << 8) | 60 } else { 0xff00_0000 | (60 << 16) | (60 << 8) | 200 }).collect();
    STAGED.store(true, Relaxed);
    *STAGE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Stage { mons: vec![mon], wins: Vec::new(), frozen: vec![frozen] });
    open(Kind::Shot);
    thread::sleep(Duration::from_millis(900));
    let class = wide("topbar_snip");
    check("the picker window exists", !FindWindowW(class.as_ptr(), null()).is_null(), String::new());
    // the scrim over the picture: .5 of (5, 7, 12) over the colour
    let dimmed = |c: (i32, i32, i32)| ((c.0 + 5) / 2, (c.1 + 7) / 2, (c.2 + 12) / 2);
    let (l, r) = (pixel(40, 200), pixel(440, 200));
    check("the frozen picture shows, dimmed", near(l, dimmed(red), 8) && near(r, dimmed(blue), 8), format!("left {l:?} want {:?}, right {r:?} want {:?}", dimmed(red), dimmed(blue)));
    let bar = pixel(388, 40); // glass between the mode buttons and the gear: the 480-wide stage is narrower than the toolbar, which then keeps its right end on it
    check("the toolbar is drawn over it", bar.0 < 60 && bar.1 < 60 && bar.2 < 70, format!("{bar:?}"));
    // drag a selection through the handlers
    let (tx, rx) = mpsc::channel();
    send(Cmd::Run(Box::new(move |h| unsafe {
        h.on_move((100, 100));
        h.on_press((100, 100));
        h.on_move((300, 220));
        h.on_release();
        let ready = h.pick.as_ref().map(|p| (p.snip.ready(), p.snip.target()));
        let lay = h.pick.as_mut().map(|p| {
            let g = &mut p.views[0].gfx;
            p.snip.layout(0, &mut |t, f| g.measure(t, f))
        });
        let _ = tx.send((ready, lay.and_then(|l| l.rect_of(Ctl::Go))));
    })));
    thread::sleep(Duration::from_millis(500));
    let (ready, go) = rx.recv_timeout(Duration::from_secs(2)).unwrap_or((None, None));
    check("the drag made a selection", ready == Some((true, Some(IRect::new(100, 100, 300, 220)))), format!("{ready:?}"));
    let inside = pixel(150, 160);
    check("its inside is not dimmed", near(inside, red, 6), format!("{inside:?} want {red:?}"));
    if let Some(g) = go {
        let at = pixel(g.x as i32 + 4, (g.y + g.h / 2.0) as i32);
        check("the Done button is in the accent colour", at.2 > at.0 + 40, format!("{at:?} at {:.0},{:.0}", g.x, g.y));
    } else {
        check("the Done button has a place", false, "no layout".into());
    }
    cancel();
    thread::sleep(Duration::from_millis(500));
    check("the picker is gone", FindWindowW(class.as_ptr(), null()).is_null(), String::new());
    // the recording's frame and control, without a recorder
    let area = IRect::new(60, 60, 420, 240);
    let (tx, rx) = mpsc::channel();
    send(Cmd::Run(Box::new(move |h| unsafe {
        let _ = tx.send(h.show_rec(None, area, mon, (true, false), None));
    })));
    thread::sleep(Duration::from_millis(700));
    check("the recording windows came up", rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false), String::new());
    let ring = pixel(58, 150);
    check("the frame's ring is red just outside the area", near(ring, (229, 72, 77), 24), format!("{ring:?}"));
    // the control: centred at the top, its Stop button is red
    let mut gfx = Gfx::new(1.0).expect("the renderer");
    let width = model::pill_width(&mut |s, f| gfx.measure(s, f), true, "0:00");
    let stop = model::stop_rect(&mut |s, f| gfx.measure(s, f), true, "0:00");
    let x0 = ((480.0 - width) / 2.0).round();
    let at = pixel((x0 + stop.x + 3.0) as i32, (16.0 + stop.cy()) as i32);
    check("the control's Stop button is red", near(at, (229, 72, 77), 24), format!("{at:?} at {:.0},{:.0}", x0 + stop.x + 3.0, 16.0 + stop.cy()));
    check("a recording shows on the bar's clock source", recording(), String::new());
    send(Cmd::StopRec);
    thread::sleep(Duration::from_millis(500));
    check("the recording state is cleared", !recording(), String::new());
    check("the control is gone", FindWindowW(wide("topbar_snip_pill").as_ptr(), null()).is_null(), String::new());
    thread::sleep(Duration::from_millis(100));
    check("the thread has ended", LINK.lock().unwrap_or_else(|e| e.into_inner()).hwnd == 0, String::new());
    STAGED.store(false, Relaxed);
    let text = report.join("\n");
    println!("{text}");
    if let Some(f) = args.first() {
        let _ = std::fs::write(f, &text);
    }
}
