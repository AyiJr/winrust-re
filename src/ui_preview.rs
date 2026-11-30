//! `installer-ui`: the installer's window with fake install steps, so that it can be looked at, measured and checked from an ordinary
//! shell. The real exe (plugin-launcher.exe) asks for administrator rights and installs for real; this is an example target, which
//! build.rs gives no manifest, and whose steps change nothing (`ui_fake.rs`).
//!
//! ```text
//! cargo run --release --example installer-ui -- --render out.png state=choose [light] [scale=1.5]
//! cargo run --release --example installer-ui -- --render-all <dir>            every state, dark and light, scale 1 and 1.5
//! cargo run --release --example installer-ui -- --render-previews <dir>       every row's preview, dark and light, in the design's
//!                                                                             window and maximized on 1920 x 1080 and 2560 x 1440;
//!                                                                             one row also at the smallest window and at 150 %
//! cargo run --release --example installer-ui -- --bench [open|hover|glide|resize|rest|all]
//! cargo run --release --example installer-ui -- --selftest window | memory
//! ```
//! States: choose, installing, done (each also as -ru, -ja, -pt, -zh), p-explorer, p-term, p-keys, p-tree, p-purge, sel-rec, sel-all,
//! sel-none, installed, confirm, remove-all, failed, newer, p-<row id> (any row's preview). The stage is the mockup's 1080 x 720.

#[path = "selection.rs"]
#[allow(dead_code)] // the command line's name lookup
mod selection;
#[path = "ui/mod.rs"]
mod ui;
#[path = "ui_fake.rs"]
#[allow(dead_code)] // what only the tests ask of the fake
mod fake;
#[path = "ui_states.rs"]
mod states;

use std::sync::Arc;

use winrust_ui::core::App;
use winrust_ui::render::{Opts, render_with};
use winrust_common::style;

fn demo(state: &str) -> Box<dyn App> {
    states::demo(Arc::new(fake::Fake::new()), state)
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // the mockup's stage is 1080 x 720 (the window 1000 x 640 in it)
    if args.iter().any(|a| a == "--render") {
        for (k, v) in [("w", "1080"), ("h", "720")] {
            if !args.iter().any(|a| a.starts_with(&format!("{k}="))) {
                args.push(format!("{k}={v}"));
            }
        }
    }
    if let Some(i) = args.iter().position(|a| a == "--render-all") {
        let Some(dir) = args.get(i + 1) else { std::process::exit(2) };
        // SAFETY: COM for WIC on this thread, once.
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let _ = std::fs::create_dir_all(dir);
        let mut failed = 0u32;
        for state in states::STATES {
            for (theme, light) in [("dark", false), ("light", true)] {
                for scale in [1.0, 1.5] {
                    style::set_light(light);
                    let name = if scale == 1.0 { format!("{dir}/{state}-{theme}.png") } else { format!("{dir}/{state}-{theme}-x{scale}.png") };
                    failed += u32::from(!render_with(demo(state), &Opts { w: 1080.0, h: 720.0, scale, ..Opts::default() }, &name));
                }
            }
        }
        println!("{} pictures, {failed} failed", states::STATES.len() * 4);
        // not std::process::exit: the loader's teardown releases the Direct2D objects of this thread after DXGI is gone and
        // raises 0x87A, which became the exit code (2170) although every picture was drawn
        winrust_ui::window::quit(failed);
    }
    if let Some(i) = args.iter().position(|a| a == "--render-previews") {
        let Some(dir) = args.get(i + 1) else { std::process::exit(2) };
        // SAFETY: COM for WIC on this thread, once.
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let _ = std::fs::create_dir_all(dir);
        let (mut n, mut failed) = (0u32, 0u32);
        let mut shoot = |id: &str, size: &str, o: Opts| {
            for (theme, light) in [("dark", false), ("light", true)] {
                style::set_light(light);
                n += 1;
                failed += u32::from(!render_with(demo(&format!("p-{id}")), &o, &format!("{dir}/{id}-{size}-{theme}.png")));
            }
        };
        for row in &ui::catalog::ROWS {
            shoot(row.id, "design", Opts { w: 1080.0, h: 720.0, ..Opts::default() });
            shoot(row.id, "1920x1080", Opts { w: 1920.0, h: 1080.0, max: true, ..Opts::default() });
            shoot(row.id, "2560x1440", Opts { w: 2560.0, h: 1440.0, max: true, ..Opts::default() });
        }
        // the smallest window, and 150 %: the design's window, and the two screens maximized (their pixels, so fewer DIPs)
        for id in ["disk", "purge"] {
            shoot(id, "min", Opts { w: 860.0, h: 560.0, max: true, ..Opts::default() });
            shoot(id, "design-x1.5", Opts { w: 1080.0, h: 720.0, scale: 1.5, ..Opts::default() });
            shoot(id, "1920x1080-x1.5", Opts { w: 1280.0, h: 720.0, scale: 1.5, max: true, ..Opts::default() });
            shoot(id, "2560x1440-x1.5", Opts { w: 2560.0 / 1.5, h: 960.0, scale: 1.5, max: true, ..Opts::default() });
        }
        println!("{n} pictures, {failed} failed");
        winrust_ui::window::quit(failed);
    }
    if let Some(code) = winrust_ui::render::cli(&args, demo, &states::STATES) {
        winrust_ui::window::quit(code as u32);
    }
    eprintln!("installer-ui --render <png> state=<name> [light] [scale=1.5] | --render-all <dir> | --render-previews <dir> | --bench [..] | --selftest window|memory");
    std::process::exit(2);
}
