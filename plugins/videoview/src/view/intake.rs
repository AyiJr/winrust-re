//! Step 3.3. Files coming in: the file dialog behind "Browse Videos", a drag over the window and its drop, and the paths a second launch
//! hands over (`single`). All of them end as `Cmd::Open` (videos and folders: the queue's own rules decide what plays) or
//! `Cmd::AddSubFile` (a subtitle file joins the file that plays). Kept in a file of its own so that the executor in `live.rs` has only
//! the one arm for it.
use std::path::{Path, PathBuf};

use winrust_ui::{anim, frame::Cx};

use super::View;
use crate::look;
use crate::shell;
use crate::single;
use crate::types::Cmd;
use crate::{queue, subs};

/// What a set of paths is for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sorted {
    /// Videos and folders: they become the queue.
    pub open: Vec<PathBuf>,
    /// Subtitle files: they join the file that plays.
    pub subs: Vec<PathBuf>,
}

impl Sorted {
    /// Whether there is anything to do with them.
    pub fn takes(&self) -> bool {
        !self.open.is_empty() || !self.subs.is_empty()
    }
}

fn is_sub(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| subs::EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Sorts `paths` into what opens and what is a subtitle; the rest is not ours. A subtitle file with nothing to belong to (no video
/// plays, none comes with it) is left out too, so a drag of one shows no "Drop to open" and a drop of one says so.
pub fn sort(paths: &[PathBuf], playing: bool) -> Sorted {
    let mut s = Sorted::default();
    for p in paths {
        if queue::is_video(p) || p.is_dir() {
            s.open.push(p.clone());
        } else if is_sub(p) {
            s.subs.push(p.clone());
        }
    }
    if !playing && s.open.is_empty() {
        s.subs.clear();
    }
    s
}

impl View {
    /// `App::drag_over`: the "Drop to open" frame shows while what is dragged is something the player takes, and goes when it is not.
    pub(super) fn on_drag_over(&mut self, paths: &[String]) -> bool {
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        let ok = sort(&paths, self.player.has_video()).takes();
        self.player.apply(Cmd::DropOver(ok), anim::now_ms());
        ok
    }

    /// `App::drop`: videos and folders open (a second set replaces the queue and leaves the mini player), subtitle files go to the file
    /// that plays. Anything else is told so.
    pub(super) fn on_drop(&mut self, paths: Vec<String>, cx: &mut Cx) {
        self.apply(Cmd::DropOver(false), cx);
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let sorted = sort(&paths, self.player.has_video());
        if !sorted.takes() {
            cx.toast_at(t!("Это не видео", "That isn’t a video", ja: "動画ではありません", pt: "Isso não é um vídeo", zh: "这不是视频"), None, look::toast::BOTTOM_UI);
            return;
        }
        if !sorted.open.is_empty() {
            self.apply(Cmd::Open(sorted.open), cx);
        }
        for s in sorted.subs {
            self.apply(Cmd::AddSubFile(s), cx);
        }
    }

    /// `App::copy_data`: a second launch's paths. They are left for the UI thread to take as a command (the sender waits for this answer,
    /// and opening a file is no quick thing), and the window comes forward at once.
    pub(super) fn on_copy_data(&mut self, tag: usize, data: &[u8], cx: &mut Cx) -> bool {
        if tag != single::TAG {
            return false;
        }
        let paths = single::unpack(data);
        if !paths.is_empty() {
            self.leave(Cmd::Open(paths));
        }
        single::bring_forward(cx.hwnd());
        true
    }

    /// `Fx::Browse`: the file dialog over the window, and what was picked is opened. Only the program's own window asks the system.
    pub(super) fn browse(&mut self, cx: &mut Cx) {
        if !self.live.system {
            return;
        }
        let files = shell::browse_videos(cx.hwnd());
        if !files.is_empty() {
            self.leave(Cmd::Open(files));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use winrust_ui::core::{App, Core};
    use winrust_ui::frame::Frame;
    use winrust_ui::gfx::Canvas;

    use crate::types::{MSG_PROBE, SubSource};

    /// The view as an `App` the test can still look into (the real window's host does what `Core` does here).
    struct Shell(Rc<RefCell<View>>);

    impl App for Shell {
        fn title(&self) -> String {
            self.0.borrow().title()
        }
        fn draw(&mut self, _c: &mut Canvas<'_>, _f: &mut Frame<'_>) {}
        fn message(&mut self, msg: u32, wp: usize, lp: isize, cx: &mut Cx) {
            self.0.borrow_mut().message(msg, wp, lp, cx);
        }
        fn copy_data(&mut self, tag: usize, data: &[u8], cx: &mut Cx) -> bool {
            self.0.borrow_mut().copy_data(tag, data, cx)
        }
        fn drag_over(&mut self, paths: &[String], x: f32, y: f32) -> bool {
            self.0.borrow_mut().drag_over(paths, x, y)
        }
        fn drag_leave(&mut self, cx: &mut Cx) {
            self.0.borrow_mut().drag_leave(cx);
        }
        fn drop(&mut self, paths: Vec<String>, x: f32, y: f32, cx: &mut Cx) {
            self.0.borrow_mut().drop(paths, x, y, cx);
        }
    }

    fn window() -> (Rc<RefCell<View>>, Core) {
        let view = Rc::new(RefCell::new(View::new()));
        let core = Core::new(Box::new(Shell(view.clone())), look::window::SIZE, 1.0, 0);
        (view, core)
    }

    /// A folder of its own under the temp folder, holding empty files of these names.
    fn folder(tag: &str, names: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("videoview-intake-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in names {
            std::fs::write(dir.join(n), b"").unwrap();
        }
        dir
    }

    fn strings(paths: &[PathBuf]) -> Vec<String> {
        paths.iter().map(|p| p.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn videos_and_folders_open_and_subtitles_wait_for_a_video() {
        let dir = folder("sort", &["a.mkv", "b.MP4", "a.srt", "notes.txt"]);
        let p = |n: &str| dir.join(n);
        let all = [p("a.mkv"), p("a.srt"), p("notes.txt"), dir.clone()];
        let with = sort(&all, false);
        assert_eq!((with.open.clone(), with.subs.clone()), (vec![p("a.mkv"), dir.clone()], vec![p("a.srt")]));
        // nothing is open and no video comes with it: a subtitle alone is not taken
        assert!(!sort(&[p("a.srt")], false).takes());
        assert!(sort(&[p("a.srt")], true).takes());
        // only what the player does not know
        assert!(!sort(&[p("notes.txt"), p("missing.xyz")], true).takes());
        assert!(!sort(&[], true).takes());
        // the extension may be in any case
        assert_eq!(sort(&[p("b.MP4")], false).open, vec![p("b.MP4")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_drop_frame_follows_the_drag_and_only_shows_for_what_the_player_takes() {
        let dir = folder("drag", &["a.mkv", "t.txt"]);
        let (view, mut core) = window();
        assert!(core.drag_over(&strings(&[dir.join("a.mkv")]), 10.0, 10.0));
        assert!(view.borrow().player.drop_on);
        // the drag moves on over the window: still on
        assert!(core.drag_over(&strings(&[dir.join("a.mkv")]), 400.0, 300.0));
        // it leaves: off
        core.drag_leave(0);
        assert!(!view.borrow().player.drop_on);
        // a text file: the frame does not come, and the drag is refused
        assert!(!core.drag_over(&strings(&[dir.join("t.txt")]), 10.0, 10.0));
        assert!(!view.borrow().player.drop_on);
        // a folder shows it, and a drag that turns into a refused one takes it away again
        assert!(core.drag_over(&strings(std::slice::from_ref(&dir)), 10.0, 10.0));
        assert!(view.borrow().player.drop_on);
        assert!(!core.drag_over(&strings(&[dir.join("t.txt")]), 10.0, 10.0));
        assert!(!view.borrow().player.drop_on);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_drop_opens_the_videos_and_hands_a_subtitle_file_to_the_one_that_plays() {
        let dir = folder("drop", &["a.mkv", "b.mkv", "sub.srt", "t.txt"]);
        let (view, mut core) = window();
        core.files(strings(&[dir.join("a.mkv")]), 5.0, 5.0, 0);
        {
            let v = view.borrow();
            // one file opens with its neighbours; the frame is off
            assert_eq!(v.player.queue.len(), 2);
            assert_eq!(v.player.queue.current().map(|e| e.name.as_str()), Some("a.mkv"));
            assert_eq!(v.title(), "a.mkv — Видеоплеер");
            assert!(!v.player.drop_on);
        }
        // the subtitle joins it and is the one shown
        core.files(strings(&[dir.join("sub.srt")]), 5.0, 5.0, 0);
        {
            let v = view.borrow();
            assert_eq!(v.player.sub, Some(SubSource::File(dir.join("sub.srt"))));
            assert_eq!(v.player.queue.len(), 2, "the queue is the same");
        }
        // a drop of nothing the player knows changes nothing
        core.files(strings(&[dir.join("t.txt")]), 5.0, 5.0, 0);
        assert_eq!(view.borrow().player.queue.current().map(|e| e.name.as_str()), Some("a.mkv"));
        // a folder replaces the queue
        core.files(strings(std::slice::from_ref(&dir)), 5.0, 5.0, 0);
        assert_eq!(view.borrow().player.queue.len(), 2);
        // two files named by hand are the queue exactly as given
        core.files(strings(&[dir.join("b.mkv"), dir.join("a.mkv")]), 5.0, 5.0, 0);
        let names: Vec<String> = view.borrow().player.queue.entries().iter().map(|e| e.name.clone()).collect();
        assert_eq!(names, ["b.mkv", "a.mkv"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_launch_s_paths_open_and_only_its_own_tag_is_taken() {
        let dir = folder("copy", &["x.mp4", "y.mp4"]);
        let (view, mut core) = window();
        let sent = vec![dir.join("y.mp4"), dir.join("x.mp4")];
        assert!(!core.copy_data(1234, &single::pack(&sent), 0), "somebody else's message is not ours");
        assert!(core.copy_data(single::TAG, &single::pack(&sent), 0));
        // the window opens them when it next takes its mail, not inside the sender's call
        assert_eq!(view.borrow().player.queue.len(), 0);
        core.message(MSG_PROBE, 0, 0, 0);
        let names: Vec<String> = view.borrow().player.queue.entries().iter().map(|e| e.name.clone()).collect();
        assert_eq!(names, ["y.mp4", "x.mp4"], "the queue is what the second launch was given, in its order");
        // no paths: it only comes forward, nothing changes
        assert!(core.copy_data(single::TAG, &single::pack(&[]), 0));
        core.message(MSG_PROBE, 0, 0, 0);
        assert_eq!(view.borrow().player.queue.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
