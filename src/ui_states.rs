//! The window in the states of the design (`--render state=<name>`, `--render-all`, `--bench`, the tests): a demo backend and the
//! switches and the job put where the state names them. Not part of the installer: only the preview and test targets include it.
use std::sync::{Arc, Mutex};

use winrust_common::Lang;
use winrust_ui::core::App;
use winrust_ui::frame::Cx;

use crate::ui::Installer;
use crate::ui::app::{ID_INSTALL, ID_REMOVE_ALL, ID_UPDATE_MENU, Phase};
use crate::ui::catalog::{ROWS, index_of};
use crate::ui::model::{Backend, Job, Step};

/// The mockup's "Recommended" selection (`Component.rec()`), by row id.
pub const RECOMMENDED: [&str; 9] = ["topbar", "shell", "explorer", "search", "taskmgr", "term", "settings", "photo", "video"];

/// What `--render-all` goes through: the three steps and the previews of the design's "Preview states", the three selections, the
/// steps in every language, and a few more (what is installed, the confirmations, a failure, a newer version).
pub const STATES: [&str; 47] = [
    "choose", "installing", "done", "p-explorer", "p-term", "p-keys", "p-tree", "p-purge", "sel-rec", "sel-all", "sel-none", "choose-ru", "installing-ru", "done-ru", "choose-ja",
    "installing-ja", "done-ja", "choose-pt", "installing-pt", "done-pt", "choose-zh", "installing-zh", "done-zh", "installed", "confirm", "remove-all", "failed", "newer", "failed-ru",
    "confirm-zh", "remove-all-ja", "exapp", "exapp-included", "exapp-only", "sel-safe", "sel-safe-ru", "tools", "tools-ru", "upd-menu", "upd-all", "upd-some", "upd-none", "upd-menu-ru", "upd-all-ru",
    "upd-some-ja", "upd-some-pt", "upd-none-zh",
];

/// The state of a demo for the host's `--render` (`state=<name>`).
#[must_use]
pub fn demo(be: Arc<dyn Backend>, state: &str) -> Box<dyn App> {
    let mut s = Installer::new(be, Lang::En);
    apply_state(&mut s, state);
    Box::new(s)
}

/// The app as the design's states have it.
fn apply_state(app: &mut Installer, state: &str) {
    let (base, lang) = match state.rsplit_once('-') {
        Some((b, "en")) => (b, Some(Lang::En)),
        Some((b, "ru")) => (b, Some(Lang::Ru)),
        Some((b, "ja")) => (b, Some(Lang::Ja)),
        Some((b, "pt")) => (b, Some(Lang::Pt)),
        Some((b, "zh")) => (b, Some(Lang::Zh)),
        _ => (state, None),
    };
    if let Some(l) = lang {
        app.lang = l;
    }
    let rec = |me: &mut Installer| {
        for r in 0..ROWS.len() {
            me.model.sel[r] = RECOMMENDED.contains(&ROWS[r].id) && me.model.live(r);
        }
    };
    let queue = |me: &Installer| -> Vec<Step> {
        let mut v: Vec<Step> = (0..ROWS.len()).filter(|&r| me.model.live(r) && me.model.sel[r]).filter_map(|r| me.model.own(r).map(|m| Step { row: r, m, install: true })).collect();
        v.sort_by_key(|s| s.m);
        v
    };
    match base {
        "" => {}
        "choose" | "sel-rec" => rec(app),
        "sel-all" => {
            for r in 0..ROWS.len() {
                app.model.sel[r] = app.model.live(r);
            }
        }
        "sel-none" => app.model.sel.iter_mut().for_each(|s| *s = false),
        // "Safe set" on a fresh machine, the disk map in the preview
        "sel-safe" => {
            app.model.safe_set();
            app.peek = index_of("disk").unwrap_or(0);
        }
        // the file manager alone (the design's "File manager only"): next to the recommended set without the full one, in the full
        // one ("Already included"), and as the only thing chosen (the footer says Windows does not change)
        "exapp" | "exapp-included" | "exapp-only" => {
            rec(app);
            let (full, alone) = (index_of("explorer").unwrap_or(0), index_of("exapp").unwrap_or(0));
            app.model.sel[full] = base == "exapp-included";
            if base == "exapp-only" {
                app.model.sel.iter_mut().for_each(|s| *s = false);
                app.model.sel[alone] = true;
            }
            app.peek = alone;
        }
        // the Windows tools' group scrolled into view, none of them chosen (they never are by default), Notepad in the preview
        "tools" => {
            rec(app);
            app.peek = index_of("notepad").unwrap_or(0);
            let (_, heads, content) = Installer::layout();
            app.scroll.set_extent(content, 510.0); // the list's viewport in the design's window
            app.scroll.scroll_to(heads[2] - 8.0, 0);
            app.scroll.settle();
        }
        // `p-<row id>`: that row's preview (`p-keys` and `p-tree` are the design's names of two of them)
        b if b.starts_with("p-") => {
            rec(app);
            app.peek = index_of(match &b[2..] {
                "keys" => "reshell",
                "tree" => "disk",
                id => id,
            })
            .or(index_of("explorer"))
            .unwrap_or(0);
        }
        "installing" | "done" | "failed" => {
            rec(app);
            let steps = queue(app);
            let n = steps.len();
            let at = 3.min(n.saturating_sub(1));
            app.peek = steps.get(at).map_or(app.peek, |s| s.row);
            let mut j = Job { steps: steps.clone(), ..Job::default() };
            if base == "installing" {
                j.pos = at;
                j.results = (0..at).map(|_| Ok("installed".to_string())).collect();
                app.phase = Phase::Busy;
                app.last_pos = at;
                app.job = Arc::new(Mutex::new(j));
            } else {
                j.pos = n;
                j.finished = true;
                j.results = (0..n).map(|k| if base == "failed" && k == 2 { Err("the service could not be stopped (error 1051)".to_string()) } else { Ok("installed".to_string()) }).collect();
                app.job = Arc::new(Mutex::new(j.clone()));
                app.finish(&j);
                app.peek = steps.first().map_or(app.peek, |s| s.row);
            }
        }
        "installed" => {
            // a machine that has the bar, the file manager and the search, with the file manager switched off
            let mut mods = app.model.mods.clone();
            for m in &mut mods {
                m.installed = matches!(m.name, "topbar" | "rust-explorer" | "rust-search" | "rust-settings");
            }
            app.model.refresh(mods);
            app.model.reset_selection();
            if let Some(r) = index_of("explorer") {
                app.model.sel[r] = false;
            }
            app.peek = index_of("search").unwrap_or(0);
        }
        // "Update" with its arrow on a machine that has the design's recommended set: the arrow's menu, and the choice dialog with
        // everything ticked, some of it (the bar, the file manager, the terminal) and none
        "upd-menu" | "upd-all" | "upd-some" | "upd-none" => {
            let mut mods = app.model.mods.clone();
            for m in &mut mods {
                m.installed = matches!(m.name, "topbar" | "rust-explorer" | "rust-search" | "rtaskmgr-win32" | "rs-term" | "rust-settings" | "photoview" | "videoview");
            }
            app.model.refresh(mods);
            app.model.reset_selection();
            app.peek = index_of("topbar").unwrap_or(0);
            if base == "upd-menu" {
                app.demo_clicks = vec![ID_UPDATE_MENU];
            } else {
                app.open_pick(&mut Cx::default());
                if let Some(p) = &mut app.pick {
                    for (k, s) in p.steps.clone().iter().enumerate() {
                        p.on[k] = match base {
                            "upd-some" => ["topbar", "explorer", "term"].contains(&ROWS[s.row].id),
                            "upd-none" => false,
                            _ => true,
                        };
                    }
                }
            }
        }
        "confirm" => {
            rec(app);
            app.demo_clicks = vec![ID_INSTALL];
        }
        "remove-all" => {
            app.model.reset_selection();
            app.demo_clicks = vec![ID_REMOVE_ALL];
        }
        "newer" => *app.newer.lock().unwrap() = Some("v0.6.0".to_string()),
        _ => {}
    }
    if base == "confirm" {
        // the confirmation is about replacing Explorer
        if let Some(r) = index_of("explorer") {
            app.model.sel[r] = true;
        }
    }
    app.shot_fresh = true;
}
