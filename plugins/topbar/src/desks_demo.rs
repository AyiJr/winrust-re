//! topbar: the bar's own desktops on a made-up machine, for the renders: Task view (`--render-panel <png> taskview own`, with
//! `hover=2001` a tile's cross and `drag=<card>,<tile>` a window card carried onto a tile), Start (`--render-panel <png> start
//! own`) and the bar's buttons of one desktop (`--render <png> desk=<n>`). Three desktops, the second one named, windows of the
//! mockup's apps (`render::APPS`) on each, built through the same model and the same tiles as the live bar; nothing of the
//! machine the picture is made on.
use super::*;
use crate::desks::{Model, Seen, WinId};
use std::rc::Rc;
use ui::taskview::{Desk, OwnedIcon, TaskView, WinCard};

type Hi = windows::Win32::UI::WindowsAndMessaging::HICON;

/// The demo's pictures, drawn here (nothing of the machine): the main background and the first three desktops' own.
const PICTURES: [&str; 4] = ["main", "dusk", "sea", "hills"];

/// A 24-bit BMP file of `w` × `h` whose pixel at (x, y) is `px(x, y)` (red, green, blue).
pub(crate) fn bmp_file(w: u32, h: u32, px: impl Fn(u32, u32) -> (u8, u8, u8)) -> Vec<u8> {
    let stride = (w * 3).div_ceil(4) * 4;
    let size = 54 + stride * h;
    let mut b = Vec::with_capacity(size as usize);
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&size.to_le_bytes());
    b.extend_from_slice(&[0, 0, 0, 0]);
    b.extend_from_slice(&54u32.to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(w as i32).to_le_bytes());
    b.extend_from_slice(&(h as i32).to_le_bytes()); // bottom-up rows
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&24u16.to_le_bytes());
    b.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let (r, g, bl) = px(x, y);
            b.extend_from_slice(&[bl, g, r]);
        }
        b.resize(b.len() + (stride - w * 3) as usize, 0);
    }
    b
}

/// The colour of picture `name` at a point (fractions of its width and height).
pub(crate) fn picture_at(name: &str, x: f32, y: f32) -> (u8, u8, u8) {
    let mix = |a: (f32, f32, f32), b: (f32, f32, f32), t: f32| {
        let t = t.clamp(0.0, 1.0);
        ((a.0 + (b.0 - a.0) * t) as u8, (a.1 + (b.1 - a.1) * t) as u8, (a.2 + (b.2 - a.2) * t) as u8)
    };
    match name {
        // a sun low over a violet evening
        "dusk" => {
            let d = ((x - 0.68) * 1.78).hypot(y - 0.62);
            if d < 0.12 { (255, 196, 120) } else { mix((46.0, 22.0, 84.0), (238.0, 120.0, 82.0), y * 1.1 + 0.25 / (d * 8.0 + 1.0)) }
        }
        // waves on a deep sea under a pale sky
        "sea" => {
            let wave = 0.55 + 0.025 * (x * 18.0).sin();
            if y < wave { mix((168.0, 214.0, 232.0), (98.0, 170.0, 210.0), y / wave) } else { mix((22.0, 112.0, 150.0), (8.0, 34.0, 70.0), (y - wave) * 2.2 + 0.08 * (x * 40.0 + y * 90.0).sin()) }
        }
        // green hills one behind another
        "hills" => {
            let back = 0.48 + 0.08 * (x * 5.0).sin();
            let front = 0.68 + 0.06 * (x * 7.0 + 1.3).sin();
            if y > front { mix((52.0, 120.0, 60.0), (24.0, 70.0, 34.0), (y - front) * 3.0) } else if y > back { (86, 150, 92) } else { mix((230.0, 236.0, 214.0), (150.0, 196.0, 220.0), y * 2.0) }
        }
        // the main background: a calm blue-grey slope
        _ => mix((36.0, 52.0, 86.0), (12.0, 16.0, 28.0), x * 0.5 + y * 0.6),
    }
}

/// Writes the demo's pictures into a scratch folder of the temp directory (once) and gives their files, the main one first.
pub(crate) fn pictures() -> Vec<String> {
    let dir = std::env::temp_dir().join("winrust-desks-demo");
    let _ = std::fs::create_dir_all(&dir);
    PICTURES
        .iter()
        .map(|name| {
            let p = dir.join(format!("{name}.bmp"));
            if !p.is_file() {
                let (w, h) = (640u32, 360u32);
                let _ = std::fs::write(&p, bmp_file(w, h, |x, y| picture_at(name, x as f32 / w as f32, y as f32 / h as f32)));
            }
            p.to_string_lossy().into_owned()
        })
        .collect()
}
/// The screen the demo windows are placed on, DIPs.
const SCREEN: (i32, i32) = (1440, 900);

/// A window of the demo: handle, app (index into `render::APPS`), title, desktop, frame on [`SCREEN`], minimized.
type DemoWin = (isize, usize, &'static str, usize, (i32, i32, i32, i32), bool);

const WINS: [DemoWin; 7] = [
    (1, 1, "File manager", 0, (300, 120, 1150, 680), false),
    (2, 4, "Task Manager", 0, (520, 200, 1280, 500), false),
    (3, 2, "Lemxy/WinRust \u{b7} GitHub", 0, (80, 90, 720, 510), true),
    (4, 7, "Telegram", 1, (120, 80, 620, 760), false),
    (5, 5, "Inbox \u{b7} Outlook", 1, (560, 60, 1360, 700), false),
    (6, 3, "Spotify", 2, (90, 70, 760, 640), false),
    (7, 0, "Claude", 2, (780, 70, 1350, 640), false),
];

fn seen(desk: usize) -> Vec<Seen> {
    WINS.iter()
        .filter(|w| w.3 == desk)
        .map(|w| Seen { id: WinId { hwnd: w.0, pid: 1000 + w.0 as u32, tid: 2000 + w.0 as u32, born: 1 }, frame: w.4, iconic: w.5 })
        .collect()
}

/// The model as the user left it, with `n` desktops (at least three; the ones past the third are empty): each desktop's windows
/// seen on it, the bar gone on to the next, and back on the first.
pub(crate) fn model_of(n: usize) -> Model {
    let mut m = Model::default();
    for _ in 1..n.max(3) {
        m.create();
    }
    m.rename(1, "Mail");
    // the first three desktops have pictures of their own; the others show the main background
    let pics = pictures();
    m.desks.iter_mut().zip(pics.iter().skip(1)).for_each(|(d, p)| d.wallpaper = p.clone());
    let mut t = 0;
    for d in [0, 1, 2] {
        if d > 0 {
            m.switch(d, t);
        }
        t += 10_000;
        m.seen(t, &seen(d), |_| true);
    }
    m.switch(0, t);
    m.seen(t + 10_000, &seen(0), |_| true);
    m
}

/// The demo's three desktops.
pub(crate) fn model() -> Model {
    model_of(3)
}

fn app_of(h: isize) -> usize {
    WINS.iter().find(|w| w.0 == h).map_or(0, |w| w.1)
}

unsafe fn app_icon(icon: &dyn Fn(&str) -> Hi, app: usize) -> Rc<OwnedIcon> {
    let ic = icon(render::APPS[app % render::APPS.len()].3);
    Rc::new(OwnedIcon(if ic.0.is_null() { render::demo_icon(icon, app) } else { ic }))
}

/// The tiles of `n` desktops. In a picture nothing is live, so the current desktop's windows are drawn like the others', with
/// icons.
pub(crate) unsafe fn tiles(icon: &dyn Fn(&str) -> Hi, n: usize) -> Vec<Desk> {
    let m = model_of(n);
    m.tiles((0, 0), SCREEN)
        .into_iter()
        .enumerate()
        .map(|(i, wins)| Desk {
            name: if m.desks[i].name.is_empty() { format!("Desktop {}", i + 1) } else { m.desks[i].name.clone() },
            current: i == m.cur,
            wallpaper: if m.desks[i].wallpaper.is_empty() { pictures()[0].clone() } else { m.desks[i].wallpaper.clone() },
            icons: wins.iter().map(|&(h, _)| Some(app_icon(icon, app_of(h)))).collect(),
            own_wall: !m.desks[i].wallpaper.is_empty(),
            wins: wins.into_iter().map(|(_, r)| (0, r)).collect(),
        })
        .collect()
}

/// Task view over the demo desktops: the current desktop's windows as cards, a card carried onto a tile with `drag`.
pub(crate) unsafe fn taskview(scale: f32, screen: (i32, i32), icon: &dyn Fn(&str) -> Hi, drag: Option<(usize, usize)>, n: usize, menu: Option<usize>) -> Box<dyn ui::panel::Content> {
    let m = model_of(n);
    let s = |v: i32| (v as f32 * scale) as i32;
    let cards: Vec<WinCard> = m
        .on(m.cur)
        .iter()
        .rev()
        .map(|w| {
            let (l, t, r, b) = w.frame;
            let title = WINS.iter().find(|x| x.0 == w.id.hwnd).map_or("", |x| x.2);
            WinCard { hwnd: w.id.hwnd, title: title.into(), icon: app_icon(icon, app_of(w.id.hwnd)), frame: (s(l), s(t), s(r), s(b)), minimized: w.iconic }
        })
        .collect();
    let desks = tiles(icon, n);
    let tv = TaskView::new(scale, screen, desks, vdesk::can_add(m.desks.len()), cards, false, |_| {}).movable(true).removable(true).wallpapers(true);
    let tv = match menu {
        Some(i) => tv.menu_open(i),
        None => tv,
    };
    Box::new(match drag {
        Some((card, tile)) => tv.carrying(card, tile),
        None => tv,
    })
}

/// How many windows app `app` (of `render::APPS`) has on desktop `desk` of the demo: its button's dots on that desktop's bar.
pub(crate) fn windows_of(app: usize, desk: usize) -> usize {
    let m = model();
    m.desks.get(desk).map_or(0, |_| m.wins.iter().filter(|w| m.desk_of(w.id.hwnd) == Some(desk) && app_of(w.id.hwnd) == app % render::APPS.len()).count())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_demo_has_three_desktops_with_their_own_windows() {
        let m = super::model();
        assert_eq!((m.desks.len(), m.cur), (3, 0));
        assert_eq!(m.on(0).len(), 3);
        assert_eq!(m.on(1).len(), 2);
        assert_eq!(m.on(2).len(), 2);
        assert_eq!(m.hidden().len(), 4, "the other desktops' windows are hidden");
        let t = m.tiles((0, 0), super::SCREEN);
        assert_eq!(t.iter().map(Vec::len).collect::<Vec<_>>(), vec![2, 2, 2], "the minimized window has no rectangle");
        // the bar of the second desktop: Telegram and Outlook have a window there, File manager none
        assert_eq!((super::windows_of(7, 1), super::windows_of(5, 1), super::windows_of(1, 1)), (1, 1, 0));
        assert_eq!(super::windows_of(1, 0), 1);
        // the three have pictures of their own, all different
        let walls: Vec<&str> = m.desks.iter().map(|d| d.wallpaper.as_str()).collect();
        assert!(walls.iter().all(|w| !w.is_empty()) && walls[0] != walls[1] && walls[1] != walls[2]);
    }

    #[test]
    fn a_drawn_picture_is_a_bmp_of_its_size() {
        let b = super::bmp_file(3, 2, |x, y| (x as u8, y as u8, 7));
        assert_eq!(&b[..2], b"BM");
        assert_eq!(b.len(), 54 + 12 * 2, "rows of 9 bytes padded to 12");
        assert_eq!(u32::from_le_bytes([b[2], b[3], b[4], b[5]]) as usize, b.len());
        assert_eq!(&b[54..57], &[7, 1, 0], "bottom-up: the first row is the last, blue first");
    }
}
