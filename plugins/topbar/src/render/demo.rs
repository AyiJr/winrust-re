//! What the panels of the mockup hold for `--render-panel`: the made-up machine of quick settings and the calendar, the
//! notifications and pop-ups, the jump list, previews, Task view, the switcher and the menus, and the fake windows behind them.
use super::*;

thread_local! {
    pub(super) static DEMO: std::cell::RefCell<Vec<ui::tray_popup::Cell>> = const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    static PICKS: std::cell::RefCell<Vec<ui::tray_pick::Row>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Exes whose icons stand in for the tray icons of the mockup's eight programs.
pub(super) const PICK_EXES: [&str; 8] = [
    r"C:\Windows\System32\SecurityHealthSystray.exe",
    r"C:\Windows\System32\mmc.exe",
    r"C:\Windows\System32\control.exe",
    r"C:\Windows\System32\cmd.exe",
    r"C:\Windows\System32\mstsc.exe",
    r"C:\Windows\System32\notepad.exe",
    r"C:\Windows\System32\dxdiag.exe",
    r"C:\Windows\System32\charmap.exe",
];

/// The rows of a lighter bar's tray menu in one of the mockup's states: `three` chosen (the default), `none`, `limit` (four,
/// the rest step back) and `closed` (four chosen, Spotify not running).
pub(super) fn demo_picks(state: &str, icon: &dyn Fn(&str) -> windows::Win32::UI::WindowsAndMessaging::HICON) {
    let apps = [
        ("Windows Security", "Protected"),
        ("OneDrive", "Syncing 3 files"),
        ("Telegram", "2 unread chats"),
        ("Discord", "Online"),
        ("Mistgate VPN", "Disconnected"),
        ("Spotify", "Paused"),
        ("NVIDIA Settings", "Driver is up to date"),
        ("WinRust updater", "Update ready"),
    ];
    let on: &[usize] = match state {
        "none" => &[],
        "limit" => &[0, 1, 2, 3],
        "closed" => &[0, 1, 2, 5],
        _ => &[0, 1, 2],
    };
    let rows = apps.iter().enumerate().map(|(i, (name, sub))| {
        let away = state == "closed" && i == 5;
        let sub = if away { t!("Закрыто · вернётся при запуске", "Closed · returns when it starts", ja: "終了 · 起動すると戻ります", pt: "Fechado · volta ao iniciar", zh: "已关闭 · 启动后恢复") } else { sub };
        ui::tray_pick::Row { key: name.to_lowercase(), name: name.to_string(), sub: sub.to_string(), icon: icon(PICK_EXES[i]), on: on.contains(&i), away }
    });
    // as the bar lists them: the programs that run, then the chosen ones that do not
    let (run, away): (Vec<_>, Vec<_>) = rows.partition(|r| !r.away);
    PICKS.set(run.into_iter().chain(away).collect());
}

pub(super) fn demo_pick_rows() -> Vec<ui::tray_pick::Row> {
    PICKS.with_borrow(Clone::clone)
}

pub(super) fn demo_cells() -> Vec<ui::tray_popup::Cell> {
    DEMO.with_borrow(|d| d.iter().map(|c| ui::tray_popup::Cell { icon: c.icon, tip: c.tip.clone(), token: c.token }).collect())
}

/// What the quick settings panel shows when it is drawn into a PNG: the mockup's state, not the machine's.
pub(super) struct Demo {
    on: Vec<usize>,
    vol: Option<(i32, bool)>,
    bright: Option<i32>,
    battery: Option<(i32, bool)>,
    media: bool,
    wifi_on: bool,
    /// `order=<tiles by place>`: the order the user is supposed to have made.
    order: ui::qs_order::Order,
    /// `hide=<tiles>`: tiles this pretended machine has nothing for.
    hidden: Vec<usize>,
}

impl Demo {
    pub(super) fn from(args: &[String]) -> Self {
        let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(k).and_then(|v| v.strip_prefix('=')));
        let num = |k: &str| get(k).and_then(|v| v.parse::<i32>().ok());
        Self {
            on: get("on").map_or(vec![1, 7], |v| v.split(',').filter_map(|n| n.parse().ok()).collect()),
            vol: Some((num("vol").unwrap_or(72), args.iter().any(|a| a == "muted"))),
            bright: num("bright"),
            battery: if get("batt") == Some("none") { None } else { Some((num("batt").unwrap_or(98), args.iter().any(|a| a == "charging"))) },
            media: args.iter().any(|a| a == "media"),
            wifi_on: !args.iter().any(|a| a == "wifioff"),
            // the tiles named come first, in that order; the rest follow as the design has them (what a saved file means)
            order: get("order").map_or(ui::qs_order::DEFAULT, |v| ui::qs_order::parse(&v.split(',').filter_map(|n| ui::qs_order::IDS.get(n.parse::<usize>().ok()?).copied()).collect::<Vec<_>>().join("\n"))),
            hidden: get("hide").map_or(Vec::new(), |v| v.split(',').filter_map(|n| n.parse().ok()).collect()),
        }
    }
}

impl qp::Host for Demo {
    fn tick(&mut self, _wifi_page: bool) {}

    fn state(&mut self) -> qp::State {
        let status = ["Not connected", "Off", "Off", "Off", "Off", "Off", "Off", "Off", "Win+P"];
        let on_text = ["Home network", "On", "On", "On", "On", "On", "On", "On", "Win+P"];
        // Dark style is on while the mode is dark, whatever `on=` says
        let on = |i: usize| if i == 5 { !i18n::style::light() } else { self.on.contains(&i) };
        let tiles = (0..9).map(|i| qp::Tile { on: on(i), status: (if on(i) { on_text[i] } else { status[i] }).into(), hidden: self.hidden.contains(&i) }).collect();
        qp::State {
            tiles,
            vol: self.vol,
            bright: self.bright,
            media: self.media.then(|| qp::Media { title: "Midnight City".into(), artist: "M83".into(), playing: true }),
            battery: self.battery,
            audio: std::rc::Rc::new(demo_audio()),
        }
    }

    fn order(&mut self) -> ui::qs_order::Order {
        self.order
    }
    fn tile(&mut self, _i: usize, _cx: &mut ui::panel::Cx) {}
    fn volume(&mut self, _percent: i32) {}
    fn mute(&mut self) {}
    fn audio_set(&mut self, _input: bool, _id: &str) {}
    fn brightness(&mut self, _percent: i32, _done: bool) {}
    fn media(&mut self, _cmd: u8) {}
    fn settings(&mut self, _uri: &'static str, _cx: &mut ui::panel::Cx) {}
    fn wifi_open(&mut self) {}

    fn wifi(&mut self) -> qp::Wifi {
        let net = |ssid: &str, quality, secure, saved, connected| qp::Network { ssid: ssid.into(), quality, secure, saved, connected };
        let nets = if self.wifi_on {
            vec![net("Home network", 85, true, true, true), net("Office", 70, true, true, false), net("Cafe Guest", 62, false, false, false), net("Neighbour 5G", 45, true, false, false), net("DIRECT-roku-1F", 30, true, false, false)]
        } else {
            Vec::new()
        };
        qp::Wifi {
            on: self.wifi_on,
            link: self.wifi_on.then(|| qp::Link { phy: "Wi\u{2011}Fi 6".into(), down: 866, up: 866, auth: "WPA2\u{2011}Personal".into() }),
            status: (!self.wifi_on).then(|| ("Turned off".to_string(), qp::Tone::Dim)),
            nets,
            joining: None,
            offline: false,
        }
    }

    fn wifi_power(&mut self, _on: bool) {}
    fn wifi_pick(&mut self, _ssid: &str) -> qp::Join {
        qp::Join::Started
    }
    fn wifi_join(&mut self, _ssid: &str, _password: &str) {}
    fn wifi_leave(&mut self) {}
    fn wifi_forget(&mut self, _ssid: &str) {}
}

/// The devices of the mockup's fake machine.
fn demo_audio() -> qp::Audio {
    use qp::Kind::{Headphones, Microphone, Monitor, Speakers};
    let d = |name: &str, sub: &str, kind, current| qp::Device { id: name.into(), name: name.into(), sub: sub.into(), kind, current };
    qp::Audio {
        outputs: vec![d("Speakers", "Realtek Audio \u{b7} built-in", Speakers, true), d("WH-1000XM5", "Bluetooth \u{b7} battery 80%", Headphones, false), d("DELL U2723QE", "Monitor speakers \u{b7} HDMI", Monitor, false)],
        inputs: vec![d("Microphone Array", "Realtek Audio \u{b7} built-in", Microphone, true), d("WH-1000XM5", "Bluetooth headset", Headphones, false)],
    }
}

thread_local! {
    pub(super) static DEMO_DATE: std::cell::Cell<(i32, i32, i32)> = const { std::cell::Cell::new((2026, 11, 26)) };
}

pub(super) fn demo_now() -> ui::cal_popup::Now {
    ui::cal_popup::Now { date: DEMO_DATE.get(), time: "03:57".into(), min: 3 * 60 + 57, tick: NOTIFY_BASE }
}

/// `y-m-d` or `y-m` as numbers.
pub(super) fn parse_date(v: &str) -> Option<(i32, i32, i32)> {
    let mut p = v.split('-').map(|n| n.parse::<i32>().ok());
    Some((p.next()??, p.next()??, p.next().flatten().unwrap_or(1)))
}

// ---------------------------------------------------------------------------------------------------------------------
// the notifications of the mockup, for `--render-panel calendar` and `popups`

/// The clock of the notification renders: the frame at `t` ms stands at `NOTIFY_BASE + t`, so notes can be hours old.
pub(super) const NOTIFY_BASE: u64 = 36_000_000;

fn demo_app(key: &str) -> notify::App {
    use notify::{App, AppIcon};
    let (name, icon) = match key {
        "telegram" => ("Telegram", AppIcon::Plate("M20.5 4.5L3.5 11l5 2 2 6 3-4 5 3z", 0x37aee2, 0x1e96c8)),
        "discord" => ("Discord", AppIcon::Plate("M6 8c3-2 9-2 12 0 1 3 1 7-1 10-2 1-3 1-5 0-2 1-3 1-5 0-2-3-2-7-1-10zM9.5 12.5h.01M14.5 12.5h.01", 0x7a84f7, 0x4752c4)),
        "tm" => ("Task Manager", AppIcon::Plate("M4 18V9M9 18V5M14 18v-7M19 18V7", 0x3a3f4b, 0x22252d)),
        "winrust" => ("WinRust", AppIcon::Winrust),
        "cal" => ("Calendar", AppIcon::Plate("M5 8h14v11H5zM5 11h14M9 5v3M15 5v3", 0xe5484d, 0xc13a40)),
        "rec" => ("Screen recording", AppIcon::Plate("M12 18a6 6 0 1 0 0-12 6 6 0 0 0 0 12zM12 12h.01", 0xe5484d, 0xc13a40)),
        _ => ("Screenshot", AppIcon::Plate("M8 5H5v3M16 5h3v3M8 19H5v-3M16 19h3v-3M12 12h.01", 0x7b6cf0, 0x5b4bd8)),
    };
    App { key: key.into(), name: name.into(), icon }
}

/// Fills the store the way the mockup's states do: the seven notes of `NDEF` (`notes=demo`, the default) or none, the pop-ups
/// of `popups` (`pops=msg,shot,cal,sus`), Do not disturb, an open stack, an answer being typed, "Clear all" just pressed.
pub(super) fn demo_notes(popups: bool, which: &str, expand: &str, reply: Option<&str>, (dnd, undo): (bool, bool), pops: &str, base: u64) {
    use notify::{Act, Do, Note};
    let min = 60_000u64;
    let wall = r"C:\Windows\Web\Wallpaper\Windows\img19.jpg";
    let acts = |l: &[(&str, Do)]| l.iter().map(|(t, d)| Act { label: (*t).into(), does: d.clone() }).collect::<Vec<_>>();
    let chat = || acts(&[("Reply", Do::Reply), ("Mark as read", Do::Read)]);
    let go = |s: &str| Do::Open(s.into());
    let mk = |app: &str, title: &str, body: &str, a: Vec<Act>| Note::new(demo_app(app), title, body).acts(a);
    let asel = || mk("telegram", "Asel", "Скинула новые макеты установщика, глянь когда будет минутка", chat()).avatar('A', 0xf472b6, 0xbe185d);
    notify::with(|s| {
        *s = notify::Store::new();
        if popups {
            for (k, name) in pops.split(',').enumerate() {
                let n = match name {
                    "shot" => mk("snip", "Screenshot saved", "Copied to clipboard \u{b7} Pictures \u{203a} Screenshots", acts(&[("Open", go("x")), ("Show in folder", Do::Show("x".into()))])).image(wall),
                    "rec" => mk("rec", "Screen recording saved", "Videos \u{203a} Captures \u{203a} Recording 2026-11-26 207.mp4 \u{b7} 2.4 MB", acts(&[("Open", go("x")), ("Show in folder", Do::Show("x".into()))])).image(wall).video("0:24"),
                    "cal" => mk("cal", "Design sync in 10 minutes", "19:30 \u{2013} 20:00 \u{b7} Google Meet", acts(&[("Join", go("x")), ("Snooze", Do::Read)])),
                    "long" => mk("telegram", "A very long title that does not fit on one line of a pop-up at all, truly", "The body of this one runs on and on and on, past the three lines a pop-up allows, so that its last line has to end in an ellipsis instead of spilling out of the card over the buttons.", chat()).avatar('A', 0xf472b6, 0xbe185d),
                    "sus" => mk("tm", "winhelper.exe looks suspicious", "Unsigned, runs from %TEMP% and opens outbound connections.", acts(&[("End task", go("x")), ("Show", Do::Show("x".into()))])).danger(),
                    _ => mk("telegram", "Asel", "Ты тут? Созвонимся в 19:30?", chat()).avatar('A', 0xf472b6, 0xbe185d),
                };
                s.push(n, base + [0, 500, 950][k.min(2)]);
            }
        } else {
            s.open_centre(); // the centre is on show: nothing pops up
            if which == "demo" || undo {
                // oldest first, the list stands newest first; the first four are read
                let list = [
                    (180, mk("discord", "#design-review", "Kira: the new Alt+Tab looks great, ship it", vec![]).avatar('#', 0x818cf8, 0x4338ca), false),
                    (120, mk("telegram", "WinRust chat", "Lemxy: new nightly is up, please test the topbar on 2 monitors", chat()).avatar('W', 0x34d399, 0x047857), false),
                    (60, mk("snip", "Screenshot saved", "Pictures \u{203a} Screenshots \u{203a} desktop.png", acts(&[("Open", go("x")), ("Show in folder", Do::Show("x".into()))])).image(wall), false),
                    (60, mk("winrust", "WinRust 0.5.2 is ready", "Faster search indexing and a new Terminal. Restart the bar to update.", acts(&[("Update now", go("x")), ("Later", Do::Read)])), false),
                    (21, mk("tm", "winhelper.exe looks suspicious", "Unsigned, runs from %TEMP% and opens outbound connections.", acts(&[("End task", go("x")), ("Show", Do::Show("x".into()))])).danger(), true),
                    (14, mk("telegram", "Dima", "PR с фото-вьюером посмотрел, пара комментов по анимации", chat()).avatar('D', 0x60a5fa, 0x1d4ed8), true),
                    (2, asel(), true),
                ];
                for (ago, n, unread) in list {
                    let id = s.push(n, base.saturating_sub(ago * min));
                    if !unread {
                        s.mark_read(id);
                    }
                }
            }
            if which == "rec" {
                s.push(mk("rec", "Screen recording saved", "Videos \u{203a} Captures \u{203a} Recording 2026-11-26 207.mp4 \u{b7} 2.4 MB", acts(&[("Open", go("x")), ("Show in folder", Do::Show("x".into()))])).image(wall).video("0:24"), base);
            }
            if undo {
                s.clear_all(base);
                s.tick(base + 400);
            }
        }
        s.set_dnd(dnd);
        if !expand.is_empty() {
            s.toggle_stack(expand);
        }
        if let (Some(text), Some(id)) = (reply, s.notes().iter().find(|n| n.acts.iter().any(|a| a.does == Do::Reply)).map(|n| n.id)) {
            s.start_reply(id);
            text.chars().for_each(|c| s.reply_char(c));
        }
    });
}

/// `popups`: the cards of the pop-up stack over the desktop, with the bar.
pub(super) fn render_popups(
    (gfx, canvas): (&mut ui::gfx::Gfx, &mut [u32]),
    (sw, sh): (i32, i32),
    (file, scale, t): (&str, f32, u64),
    (anchor, hover): (ui::panel::Anchor, Option<i32>),
    (p, bar_surf): (&barui::Placement, &ui::gfx::Surface),
) {
    let mut stack = ui::notice_pop::Stack::new(scale, anchor);
    let snap = canvas.to_vec();
    let mut grab = |x: i32, y: i32, w: i32, h: i32| {
        Some((0..h).flat_map(|row| snap[((y + row) * sw + x) as usize..((y + row) * sw + x + w) as usize].iter().copied()).collect::<Vec<u32>>())
    };
    // the first frame takes the backdrop, then the one asked for
    let _ = stack.frame(gfx, NOTIFY_BASE, &mut grab);
    let _ = stack.frame(gfx, NOTIFY_BASE + t, &mut grab);
    // the pointer comes onto a card, and what it does to the card has time to run
    let after = if hover.is_some() { 400 } else { 0 };
    if let Some(k) = hover {
        stack.point_at(usize::try_from(k).unwrap_or(0));
        let _ = stack.frame(gfx, NOTIFY_BASE + t + 10, &mut grab);
    }
    let shown = stack.frame(gfx, NOTIFY_BASE + t + after, &mut grab);
    let (surf, shade) = stack.surfaces();
    blend(canvas, (sw, sh), shade.pixels(), shown.shade.2, (shown.shade.0, shown.shade.1), 255);
    blend(canvas, (sw, sh), surf.pixels(), shown.win.2, (shown.win.0, shown.win.1), 255);
    blend(canvas, (sw, sh), bar_surf.pixels(), p.win.2, (p.win.0, p.win.1), p.alpha);
    let m = (30.0 * scale) as i32;
    let (x0, y0, x1, y1) = ((shown.win.0 - m).max(0), (shown.win.1 - m).max(0), sw, sh);
    let (w, h) = (x1 - x0, y1 - y0);
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in y0..y1 {
        out.extend_from_slice(&canvas[(y * sw + x0) as usize..(y * sw + x1) as usize]);
    }
    if gfx.save_png(file, w as u32, h as u32, &out).is_err() {
        let _ = std::fs::write(format!("{file}.err.txt"), "could not write the png");
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// what the panels of the mockup hold, for `--render-panel`

type Hi = windows::Win32::UI::WindowsAndMessaging::HICON;

const DEMO_EXES: [&str; 3] = [r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", r"C:\Windows\explorer.exe", r"C:\Windows\System32\notepad.exe"];

pub(crate) fn demo_icon(icon: &dyn Fn(&str) -> Hi, i: usize) -> Hi {
    let ic = icon(DEMO_EXES[i % 3]);
    if ic.0.is_null() { icon(r"C:\Windows\System32\notepad.exe") } else { ic }
}

pub(crate) fn demo_jump(side: Side, n_wins: usize, recent: bool, kill: bool, icon: &dyn Fn(&str) -> Hi, at: i32) -> Box<dyn ui::panel::Content> {
    use ui::jump::{Act, Data, JumpPanel, Recent, Win};
    let titles = ["Lemxy/WinRust \u{b7} GitHub", "heydamir/unslop \u{b7} GitHub", "New Tab"];
    let wins: Vec<Win> = (0..n_wins.min(3)).map(|i| Win { hwnd: i as isize + 1, title: titles[i].into(), active: i == 0 }).collect();
    let running = !wins.is_empty();
    let name = ["Claude", "File manager", "Microsoft Edge", "Spotify", "Task Manager", "Outlook", "Discord", "Telegram"][(at.max(1) as usize - 1) % 8];
    let meta = if running { format!("Pinned \u{b7} {} window{}", wins.len(), if wins.len() == 1 { "" } else { "s" }) } else { "Pinned \u{b7} not running".into() };
    let act = |icon: &'static str, label: &str| Act { icon, label: label.into() };
    let acts = vec![
        act("M4 5h16v14H4zM12 9v6M9 12h6", "New window"),
        act("M12 17v5M9 4h6l-1 5 3 3v2H7v-2l3-3zM3 3l18 18", "Unpin from the bar"),
        act("M15 6l-6 6 6 6", "Move left"),
        act("M9 6l6 6-6 6", "Move right"),
        act("M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM14 16.5h6", "Remove from Start"),
    ];
    let recent = if recent {
        vec![Recent { name: "WinRust".into(), folder: true }, Recent { name: "README.md".into(), folder: false }, Recent { name: "Plan 2027.docx".into(), folder: false }]
    } else {
        Vec::new()
    };
    let d = Data {
        icon: demo_icon(icon, 0),
        name: name.into(),
        meta,
        running,
        wins,
        recent,
        acts,
        close: running.then(|| if n_wins > 1 { "Close all windows".to_string() } else { "Close window".to_string() }),
        kill: (running && kill).then(|| "End process".to_string()),
        mark: running.then(|| ui::jump::MarkColor { chosen: Some(0xf472b6), icon: ui::gfx::Rgba::hex(APPS[(at.max(1) as usize - 1) % 8].1) }),
    };
    Box::new(JumpPanel::new(d, side, |_| {}))
}

/// `media`: the player's strip on the second window (`state=playing` or `paused`).
pub(super) fn demo_preview(n_wins: usize, icon: &dyn Fn(&str) -> Hi, at: i32, media: Option<bool>) -> Box<dyn ui::panel::Content> {
    use ui::preview::{Card, CardMedia, PreviewPanel};
    let titles = ["Lemxy/WinRust \u{b7} GitHub", "heydamir/unslop \u{b7} GitHub", "New Tab"];
    let cards: Vec<Card> = (0..n_wins.min(3)).map(|i| Card { hwnd: i as isize + 1, title: titles[i].into(), src: (1280, 720 + 80 * i as i32), minimized: false, current: i == 0, media: None }).collect();
    let mut cards = cards;
    if let Some(playing) = media {
        let i = 1.min(cards.len().saturating_sub(1));
        cards[i].media = Some(CardMedia { title: "Blinding Lights".into(), artist: "The Weeknd".into(), playing, progress: 0.38 });
    }
    let color = APPS[(at.max(1) as usize - 1) % 8].1;
    Box::new(PreviewPanel::new(cards, demo_icon(icon, 0), ui::gfx::Rgba::hex(color), false, |_| {}))
}

pub(crate) fn demo_taskview(scale: f32, screen: (i32, i32), n_wins: usize, n_desks: usize, icon: &dyn Fn(&str) -> Hi) -> Box<dyn ui::panel::Content> {
    use std::rc::Rc;
    use ui::taskview::{Desk, OwnedIcon, TaskView, WinCard};
    let fr = |l: f32, t: f32, w: f32, h: f32| ((l * scale) as i32, (t * scale) as i32, ((l + w) * scale) as i32, ((t + h) * scale) as i32);
    let frames = [fr(300.0, 120.0, 850.0, 560.0), fr(520.0, 200.0, 760.0, 300.0), fr(80.0, 90.0, 640.0, 420.0), fr(700.0, 60.0, 600.0, 400.0)];
    let titles = ["File manager", "Task Manager", "Lemxy/WinRust \u{b7} GitHub", "Notepad"];
    let cards: Vec<WinCard> = (0..n_wins.min(4))
        .map(|i| WinCard { hwnd: i as isize + 1, title: titles[i].into(), icon: Rc::new(OwnedIcon(demo_icon(icon, i + 1))), frame: frames[i], minimized: i == 2 })
        .collect();
    let on_first = [(0.2, 0.13, 0.59, 0.62), (0.36, 0.22, 0.52, 0.33)];
    let desks: Vec<Desk> = (0..n_desks)
        .map(|i| Desk { name: format!("Desktop {}", i + 1), current: i == 0, wallpaper: r"C:\Windows\Web\Wallpaper\Windows\img19.jpg".into(), wins: if i == 0 { on_first.iter().map(|&r| (0, r)).collect() } else { Vec::new() }, icons: Vec::new(), own_wall: false })
        .collect();
    // Windows' own desktops (Explorer is the shell): no dragging windows onto tiles, but a tile has its cross
    Box::new(TaskView::new(scale, screen, desks, n_desks < 4, cards, false, |_| {}).removable(true))
}

/// The card a demo switcher shows as chosen: `Switch::selected` is a plain function, so the state is handed over here.
static DEMO_SW_SEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

/// `state=desk-on` is the switcher opened from the desktop after Show desktop: every window minimized and the first one, the window
/// that was in front, chosen. Without a state the second card is chosen, as Alt+Tab opens it: with `wins=1` that is the desktop's
/// card, which only a lone window on screen has.
pub(super) fn demo_switcher(scale: f32, screen: (i32, i32), n_wins: usize, per_monitor: bool, state: &str, icon: &dyn Fn(&str) -> Hi) -> Box<dyn ui::panel::Content> {
    use std::rc::Rc;
    use ui::taskview::{DeskCard, OwnedIcon, Switch, Switcher, WinCard};
    let desk_on = state == "desk-on";
    let sel = if desk_on { 0 } else { 1 };
    DEMO_SW_SEL.store(sel, std::sync::atomic::Ordering::Relaxed);
    let fr = |l: f32, t: f32, w: f32, h: f32| ((l * scale) as i32, (t * scale) as i32, ((l + w) * scale) as i32, ((t + h) * scale) as i32);
    let frames = [fr(300.0, 120.0, 850.0, 560.0), fr(520.0, 200.0, 760.0, 300.0), fr(80.0, 90.0, 640.0, 420.0), fr(700.0, 60.0, 600.0, 400.0)];
    let titles = ["File manager", "Task Manager", "Lemxy/WinRust \u{b7} GitHub", "Notepad"];
    let cards: Vec<WinCard> = (0..n_wins)
        .map(|i| WinCard { hwnd: i as isize + 1, title: titles[i % 4].into(), icon: Rc::new(OwnedIcon(demo_icon(icon, i + 1))), frame: frames[i % 4], minimized: desk_on || i == 3 })
        .collect();
    // A deterministic window image exercises the same snapshot drawing path as a captured window.
    if let Some(icon) = demo_snapshot() { crate::snapshots::insert(4, Rc::new(OwnedIcon(icon)), 480, 270); }
    let selected = || DEMO_SW_SEL.load(std::sync::atomic::Ordering::Relaxed);
    // the desktop's card shows one of Windows' own wallpapers, as the Task view demo's tiles do: nothing of this machine's
    let panel = Switcher::new(scale, (0, 0, screen.0, screen.1), cards, per_monitor, Switch { selected, point: |_| {}, pick: |_| {}, focus: || false });
    // the live switcher's rule: the desktop's card follows a lone window on screen, never more windows nor the desktop itself
    if n_wins == 1 && !desk_on { Box::new(panel.desktop(DeskCard { wallpaper: r"C:\Windows\Web\Wallpaper\Windows\img19.jpg".into() })) } else { Box::new(panel) }
}

fn demo_snapshot() -> Option<Hi> {
    // SAFETY: the bitmap and mask are local; CreateIconIndirect copies them into the returned icon.
    unsafe {
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = 480;
        info.bmiHeader.biHeight = -270;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits = null_mut();
        let bmp = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() || bits.is_null() { return None; }
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, 480 * 270);
        for y in 0..270 { for x in 0..480 {
            let color = if y < 28 { 0x252933 } else if y < 43 { 0x343b49 } else if x < 90 { 0x202630 } else if (60..150).contains(&y) && (110..255).contains(&x) { 0x3c6290 } else if (164..175).contains(&y) || (189..195).contains(&y) { 0x555e70 } else { 0x181e28 };
            pixels[y * 480 + x] = 0xff000000 | color;
        } }
        let mask = CreateBitmap(480, 270, 1, 1, null());
        let icon = CreateIconIndirect(&ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: bmp });
        if !mask.is_null() { DeleteObject(mask); }
        DeleteObject(bmp);
        (!icon.is_null()).then(|| wicon(icon))
    }
}

pub(super) fn demo_menu(kind: &str, side: Side, max_h: f32, sub_left: bool) -> Box<dyn ui::panel::Content> {
    if kind == "winx" {
        // SAFETY: reads the machine's icons for the tiles, on the renderer's thread.
        return unsafe { menus::winx_content(side, max_h, sub_left) };
    }
    let (items, w) = menus::bar_menu_items(kind);
    Box::new(ui::menu::MenuPanel::new(items, w, max_h, side, |_| {}))
}

/// Something that looks like a window where a live thumbnail would be: a title bar, a tab, a few lines.
pub(crate) fn fake_window(canvas: &mut [u32], (sw, sh): (i32, i32), r: (i32, i32, i32, i32), seed: usize) {
    let (w, h) = (r.2 - r.0, r.3 - r.1);
    let hero = [0xff3a5f8a_u32, 0xff8a4a3a, 0xff3a8a5f][seed % 3];
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (r.0 + x, r.1 + y);
            if px < 0 || py < 0 || px >= sw || py >= sh {
                continue;
            }
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let line = (0.3..0.4).contains(&fy) && (0.58..0.94).contains(&fx) || (0.45..0.52).contains(&fy) && (0.58..0.84).contains(&fx) || (0.7..0.76).contains(&fy) && (0.06..0.9).contains(&fx);
            let c = if fy < 0.1 {
                0xff26272f
            } else if (0.12..0.2).contains(&fy) && (0.05..0.95).contains(&fx) {
                0xff32343c
            } else if (0.3..0.6).contains(&fy) && (0.06..0.5).contains(&fx) {
                hero
            } else if line {
                0xff3a3c46
            } else {
                0xff1d1e24
            };
            canvas[(py * sw + px) as usize] = c;
        }
    }
}
