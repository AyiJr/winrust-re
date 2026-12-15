//! The work that waits on Windows, each piece on a thread of its own that ends with it: at rest nothing runs. What a thread finds goes
//! into an inbox and a message wakes the window ([`MSG`]).
//!
//! * the layout (on opening, F5, a drive that came or went, and after every operation);
//! * the bounds Windows allows a partition to be resized within, for the resize dialog;
//! * an operation the user confirmed, through `ops::run` on the real storage, telling each step as it starts.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use crate::layout::{Key, Layout};
use crate::ops::{self, Fail, Request, Step};
use crate::real::Real;
use crate::reader::{self, Here};
use crate::wmi::{Com, Wmi};

/// `WM_APP + 1`: the inbox has something.
pub const MSG: u32 = 0x8001;

pub enum Msg {
    Layout(Result<Layout, String>),
    Bounds { at: Key, r: Result<(u64, u64), String> },
    Step(Step),
    Done(Result<(), Fail>),
}

/// Where the threads put what they found.
#[derive(Clone, Default)]
pub struct Post {
    pub hwnd: isize,
    inbox: Arc<Mutex<Vec<Msg>>>,
}

impl Post {
    pub fn send(&self, m: Msg) {
        self.inbox.lock().unwrap().push(m);
        if self.hwnd != 0 {
            winrust_ui::window::post(self.hwnd, MSG, 0, 0);
        }
    }
    pub fn take(&self) -> Vec<Msg> {
        std::mem::take(&mut *self.inbox.lock().unwrap())
    }
}

/// The layout of this PC, read on the calling thread (a worker, or the benchmark).
pub fn read_layout() -> Result<Layout, String> {
    let _com = Com::init();
    reader::read(&Wmi::connect()?, &Here::now())
}

#[derive(Default)]
pub struct Jobs {
    pub post: Post,
    reading: Arc<AtomicBool>,
    /// Asked to read again while a reading ran: it reads once more when it ends.
    again: Arc<AtomicBool>,
}

impl Jobs {
    pub fn new(hwnd: isize) -> Self {
        let mut j = Self::default();
        j.post.hwnd = hwnd;
        j
    }

    pub fn read(&self) {
        if self.reading.swap(true, Relaxed) {
            self.again.store(true, Relaxed);
            return;
        }
        let (post, reading, again) = (self.post.clone(), self.reading.clone(), self.again.clone());
        std::thread::spawn(move || {
            loop {
                post.send(Msg::Layout(read_layout()));
                if again.swap(false, Relaxed) {
                    continue;
                }
                reading.store(false, Relaxed);
                // a request that came between the two lines above is not lost: it reads again unless a new thread took it
                if !again.swap(false, Relaxed) || reading.swap(true, Relaxed) {
                    break;
                }
            }
        });
    }

    pub fn bounds(&self, at: Key) {
        let post = self.post.clone();
        std::thread::spawn(move || {
            let _com = Com::init();
            let r = Real::connect(0).and_then(|mut s| ops::Storage::supported_size(&mut s, at));
            post.send(Msg::Bounds { at, r });
        });
    }

    /// Does what the user confirmed (see `ops::run`), then reads the layout again.
    pub fn run(&self, req: Request) {
        let post = self.post.clone();
        let hwnd = post.hwnd;
        std::thread::spawn(move || {
            let _com = Com::init();
            let r = match Real::connect(hwnd) {
                Ok(mut s) => ops::run(&mut s, &req, &mut |st| post.send(Msg::Step(st))),
                Err(e) => Err(Fail::System(e)),
            };
            post.send(Msg::Done(r));
        });
    }
}
