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

/// The wallpaper of every demo desktop (one Windows ships, not the machine's own choice).
const WALL: &str = r"C:\Windows\Web\Wallpaper\Windows\img19.jpg";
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
    m.desks.iter_mut().for_each(|d| d.wallpaper = WALL.into());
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
            wallpaper: m.desks[i].wallpaper.clone(),
            icons: wins.iter().map(|&(h, _)| Some(app_icon(icon, app_of(h)))).collect(),
            wins: wins.into_iter().map(|(_, r)| (0, r)).collect(),
        })
        .collect()
}

/// Task view over the demo desktops: the current desktop's windows as cards, a card carried onto a tile with `drag`.
pub(crate) unsafe fn taskview(scale: f32, screen: (i32, i32), icon: &dyn Fn(&str) -> Hi, drag: Option<(usize, usize)>, n: usize) -> Box<dyn ui::panel::Content> {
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
    let tv = TaskView::new(scale, screen, desks, vdesk::can_add(m.desks.len()), cards, false, |_| {}).movable(true);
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
    }
}
