//! Find: the bar's search on a worker thread, the next hit, the line that says how far it got.
use super::*;

impl View {

    pub(super) fn open_find(&mut self, cx: &mut Cx) {
        if self.find.is_none() {
            self.find = Some(Find { tf: TextField::new(), opts: self.find_opts, run: None, at: None, msg: Msg::None, waiting: false });
        }
        cx.focus(ID_FIND_FIELD);
    }

    pub(super) fn close_find(&mut self) {
        if let Some(f) = self.find.take() {
            self.find_opts = f.opts;
            if let Some(r) = f.run {
                r.stop.store(true, Relaxed);
            }
        }
    }

    /// The text or the options changed: what was found is for something else.
    pub(super) fn find_changed(&mut self) {
        if let Some(f) = &mut self.find {
            if let Some(r) = f.run.take() {
                r.stop.store(true, Relaxed);
            }
            (f.at, f.msg, f.waiting) = (None, Msg::None, false);
        }
    }

    pub(super) fn find_next(&mut self, cx: &mut Cx) {
        let Some(f) = &mut self.find else { return self.open_find(cx) };
        let text = f.tf.text.trim().to_lowercase();
        if text.is_empty() || !f.opts.contains(&true) {
            return;
        }
        f.msg = Msg::None;
        match f.run.clone() {
            None => {
                let s = Arc::new(Search::default());
                let q = Query { text, keys: f.opts[0], names: f.opts[1], data: f.opts[2] };
                (f.run, f.at, f.waiting) = (Some(s.clone()), None, true);
                if self.hwnd == 0 {
                    find::run(&*self.reg, &ROOTS, &q, &s);
                } else {
                    let (reg, hwnd) = (self.reg.clone(), self.hwnd);
                    std::thread::spawn(move || {
                        find::run(&*reg, &ROOTS, &q, &s);
                        winrust_ui::window::post(hwnd, WM_READ, 0, 0);
                    });
                }
            }
            Some(_) => f.waiting = true,
        }
        self.find_tick(cx);
    }

    /// What the search found since the last look: the next hit when one was asked for, the end, and the next look while it runs.
    pub(super) fn find_tick(&mut self, cx: &mut Cx) {
        let Some(f) = &mut self.find else { return };
        let Some(s) = f.run.clone() else { return };
        let done = s.done.load(Relaxed);
        let next = f.at.map_or(0, |i| i + 1);
        let hit = s.hits().get(next).cloned();
        if f.waiting {
            match hit {
                Some(h) => {
                    (f.at, f.waiting) = (Some(next), false);
                    cx.focus(if h.value.is_none() { ID_TREE } else { ID_VALS });
                    self.go(&h.key, h.value);
                }
                None if done => {
                    let none = s.hits().is_empty();
                    (f.msg, f.waiting, f.at, f.run) = (if none { Msg::Nothing } else { Msg::NoMore }, false, None, None);
                }
                None => {}
            }
        }
        if !done {
            cx.wake_in(100);
        }
        cx.invalidate();
    }

    pub(super) fn stop_find(&mut self) {
        if let Some(f) = &mut self.find
            && let Some(r) = &f.run
            && !r.done.load(Relaxed)
        {
            r.stop.store(true, Relaxed);
            (f.msg, f.waiting) = (Msg::Stopped, false);
        }
    }

    pub(super) fn find_running(&self) -> bool {
        self.find.as_ref().is_some_and(|f| f.msg != Msg::Stopped && f.run.as_ref().is_some_and(|r| !r.done.load(Relaxed)))
    }

    /// The line at the right of the find bar.
    pub(super) fn find_text(&self) -> String {
        let Some(f) = &self.find else { return String::new() };
        if self.find_running() {
            let at = f.run.as_ref().map(|r| r.at()).unwrap_or_default();
            return texts::searching(if at.is_empty() { "HKEY_CLASSES_ROOT" } else { &at });
        }
        match f.msg {
            Msg::Stopped => texts::search_stopped().into(),
            Msg::NoMore => texts::no_more().into(),
            Msg::Nothing => texts::nothing_found().into(),
            Msg::None => match (f.at, &f.run) {
                (Some(i), Some(r)) => {
                    let n = r.hits().len();
                    texts::hit_of(i + 1, n, n >= MAX_HITS)
                }
                _ => String::new(),
            },
        }
    }

}
