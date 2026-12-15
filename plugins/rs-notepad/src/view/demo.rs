//! The window in the states of the design (`--render <png> <state>`, `--bench`, `--selftest`), with the mockup's three documents. Nothing of
//! the user's is read or written: no file, no setting, no clipboard.
use std::path::{Path, PathBuf};

use winrust_ui::core::App;
use winrust_ui::frame::{Cx, Id, Mods};
use winrust_ui::gfx::{Canvas, Rect};

use super::{EDIT, ENC, EOL, Env, FILE, TEXT, VIEW, View};
use crate::buffer::Buffer;
use crate::doc::Doc;
use crate::encoding::{Enc, Eol, Format, Lost};
use crate::save::OpenError;

pub const STATES: [&str; 23] = [
    "tabs", "one-tab", "unsaved", "empty", "menu-file", "menu-edit", "menu-view", "menu-encoding", "menu-lines", "find", "replace", "find-word", "not-found", "goto", "goto-bad", "save-changes", "ansi", "replaced", "not-text",
    "too-large", "no-numbers", "no-wrap", "zoom-150",
];

const README: &str = "# WinRust\n\nA Windows shell written in Rust: bar, launcher, file manager,\ntask manager and a few small tools that replace the stock ones.\n\n## Install\n\n1. Download WinRust.exe from the releases page\n2. Run it and pick what to replace: the bar, the file manager, or both\n3. Sign out and back in\n\nThe bar starts with Windows. To go back to the stock taskbar,\nopen Bar settings > Troubleshooting > Roll back.\n\n## Bar\n\n- The bar can sit on any edge, float, or shrink to a pill\n- Widgets: CPU, memory, Dynamic Island, alarms and timers\n- Right-click the bar for its settings\n\n## Build\n\n    cargo build --release\n\nNeeds Rust 1.83 or newer and the Windows 11 SDK.";
const CONFIG: &str = "[bar]\nside = \"bottom\"\nlayout = \"floating\"\nsize = 1\naccent = \"#62a0ea\"\n\n[island]\nenabled = true\nshape = \"island\"\nthin_when_idle = false\n\n[widgets]\ncpu = true\nmemory = true\ngraph = false";
const NOTES: &str = "v0.8.3 checklist\n\n- island: desktop PC view without the battery → done\n- reminders: ring through the alarm card\n- run dialog: admin checkbox, history\n- notepad: find panel instead of two tiny windows\n\nAsk Dima about the calculator layout.";

fn doc(path: &str, text: &str, eol: Eol, at: (usize, usize)) -> Doc {
    let mut d = Doc::new(0);
    d.buf = Buffer::from_units(&eol.apply(&text.encode_utf16().collect::<Vec<_>>()));
    d.path = Some(PathBuf::from(path));
    d.eol = eol;
    let p = d.buf.line_start(at.0) + at.1;
    d.ed.select(p, p);
    d
}

/// The view, and the menu item that is clicked before the picture.
struct Demo(View, Option<Id>);

/// A demo window has no host to give the keyboard to a field: this does what the window would.
fn give(v: &mut View, f: impl FnOnce(&mut View, &mut Cx)) -> Vec<winrust_ui::frame::Req> {
    let mut cx = Cx::default();
    f(v, &mut cx);
    cx.reqs
}

pub fn demo(state: &str) -> Box<dyn App> {
    let mut v = View::new(Env { clip: Some(String::new()), ..Env::default() });
    let mut click = None;
    if !matches!(state, "empty") {
        v.add(doc(r"C:\Projects\WinRust\README.md", README, Eol::Crlf, (11, 61)));
    }
    if !matches!(state, "empty" | "one-tab" | "") {
        v.add(doc(r"C:\Users\Daniiar\Documents\notes.txt", NOTES, Eol::Crlf, (7, 37)));
        v.doc().orphan();
        v.add(doc(r"C:\Projects\WinRust\config.toml", CONFIG, Eol::Lf, (4, 18)));
        v.show(0);
    }
    let mut ask = None;
    let look = |v: &mut View, what: &str| {
        v.find.what.set_text(what);
        v.docs[0].ed.select(0, 0);
        give(v, |v, cx| v.open_find(false, cx));
    };
    match state {
        "" => v.quiet = true,
        "unsaved" => v.show(1),
        "menu-file" => click = Some(FILE),
        "menu-edit" => click = Some(EDIT),
        "menu-view" => click = Some(VIEW),
        "menu-encoding" => click = Some(ENC),
        "menu-lines" => click = Some(EOL),
        "find" | "replaced" => {
            look(&mut v, "bar");
            give(&mut v, |v, cx| (0..2).for_each(|_| v.step_hit(true, cx)));
            if state == "replaced" {
                v.find.with.set_text("panel");
                v.find.replace = true;
                ask = Some(give(&mut v, |v, cx| v.replace_all(cx)));
            }
        }
        "replace" => {
            look(&mut v, "bar");
            v.find.with.set_text("panel");
            v.find.replace = true;
        }
        "find-word" => {
            (v.find.word, v.find.case) = (true, true);
            look(&mut v, "Bar");
        }
        "not-found" => look(&mut v, "taskbar2"),
        "goto" | "goto-bad" => {
            give(&mut v, View::open_goto);
            v.find.line.set_text(if state == "goto" { "18" } else { "480" });
        }
        "save-changes" => ask = Some(give(&mut v, |v, cx| v.close_tab(1, cx))),
        "ansi" => {
            v.show(1);
            v.doc().format = Format::new(Enc::Ansi);
            let l = Lost { count: 3, first: "→".into() };
            ask = Some(give(&mut v, |_, cx| cx.dialog(0, super::files::lossy(&l, Enc::Ansi))));
        }
        "not-text" | "too-large" => {
            let (p, e) = if state == "not-text" { (r"C:\Windows\explorer.exe", OpenError::NotText) } else { (r"C:\Logs\backup.log", OpenError::TooLarge(212 << 20)) };
            let said = super::files::refused(Path::new(p), &e);
            ask = Some(give(&mut v, |_, cx| cx.toast_at(said, None, super::files::TOAST)));
        }
        "no-numbers" => v.set.numbers = false,
        "no-wrap" => {
            let long = README.replace("launcher, file manager,\n", "launcher, file manager, ").replace("the file manager, or both\n", "the file manager, or both, and the installer keeps a way back to everything Windows had before\n");
            v.docs[0] = doc(r"C:\Projects\WinRust\README.md", &long, Eol::Crlf, (10, 61));
            v.set.wrap = false;
        }
        "zoom-150" => v.set.zoom = 150,
        _ => {}
    }
    v.restyle();
    let d = Demo(v, click);
    match ask {
        // a toast and a dialog come through a click, as the window's requests do
        Some(reqs) => Box::new(Asked(d, Some(reqs))),
        None => Box::new(d),
    }
}

/// The benchmark's window: a text of its own, nothing around it.
pub fn plain(d: Doc) -> View {
    let mut v = View::new(Env { clip: Some(String::new()), ..Env::default() });
    v.add(d);
    v
}

/// Which field of the strip the picture shows with the keyboard.
fn focus(v: &View, f: &mut winrust_ui::frame::Frame<'_>) {
    if f.mo.hits.focus.is_none() && v.find.open {
        f.mo.hits.focus = Some(if v.find.goto { super::LINE } else if v.find.replace { super::WITH } else { super::FIND });
    }
}

impl App for Demo {
    fn title(&self) -> String {
        self.0.title()
    }
    fn min_size(&self) -> (f32, f32) {
        self.0.min_size()
    }
    fn caption_height(&self) -> f32 {
        self.0.caption_height()
    }
    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut winrust_ui::frame::Frame<'_>) {
        focus(&self.0, f);
        self.0.draw(c, f);
    }
    fn click(&mut self, id: Id, b: winrust_ui::frame::Button, x: f32, y: f32, cx: &mut Cx) {
        self.0.click(id, b, x, y, cx);
    }
    fn key(&mut self, vk: u32, m: Mods, cx: &mut Cx) -> bool {
        self.0.key(vk, m, cx)
    }
    fn text(&mut self, s: &str, cx: &mut Cx) {
        self.0.text(s, cx);
    }
    fn wheel(&mut self, id: Option<Id>, dx: f32, dy: f32, m: Mods, cx: &mut Cx) {
        self.0.wheel(id, dx, dy, m, cx);
    }
    fn demo_clicks(&self) -> Vec<Id> {
        self.1.into_iter().collect()
    }
}

/// A demo whose first click asks the window for what the state is about.
struct Asked(Demo, Option<Vec<winrust_ui::frame::Req>>);

impl App for Asked {
    fn title(&self) -> String {
        self.0.title()
    }
    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut winrust_ui::frame::Frame<'_>) {
        // under everything, so that the click on it reaches nothing else
        if self.1.is_some() {
            f.item(1, Rect::new(0.0, 0.0, 0.0, 0.0));
        }
        self.0.draw(c, f);
    }
    fn click(&mut self, _: Id, _: winrust_ui::frame::Button, _: f32, _: f32, cx: &mut Cx) {
        cx.reqs.extend(self.1.take().into_iter().flatten().filter(|r| !matches!(r, winrust_ui::frame::Req::Focus(_))));
    }
    fn demo_clicks(&self) -> Vec<Id> {
        vec![TEXT]
    }
}
