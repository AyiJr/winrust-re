//! The Media Foundation engine: `IMFMediaEngineEx` in frame-server mode on a device of its own (PLAN 1.3). A skeleton: it answers the
//! trait and does nothing; step 0.3 (the engine spike) writes it, and its own types stay in this file.
use super::{Caps, Config, Engine, EngineKind, Frame};
use crate::types::{ErrorKind, Event, PlayError, Secs, Source};

pub struct MediaFoundation {
    #[allow(dead_code)]
    cfg: Config,
}

/// Makes the engine; step 0.3 starts Media Foundation, the second device and the engine here and answers `Err` where they cannot be.
pub fn create(cfg: Config) -> Result<Box<dyn Engine>, PlayError> {
    Ok(Box::new(MediaFoundation { cfg }))
}

impl Engine for MediaFoundation {
    fn kind(&self) -> EngineKind {
        EngineKind::MediaFoundation
    }
    fn caps(&self) -> Caps {
        Caps::default()
    }
    fn open(&mut self, _src: &Source, _start: Secs, _play: bool) -> Result<(), PlayError> {
        Err(PlayError { kind: ErrorKind::Other, codec: String::new(), code: 0, detail: "the Media Foundation engine is not written yet".into() })
    }
    fn close(&mut self) {}
    fn play(&mut self) {}
    fn pause(&mut self) {}
    fn seek(&mut self, _t: Secs, _exact: bool) {}
    fn set_rate(&mut self, _rate: f32) {}
    fn set_volume(&mut self, _percent: u8, _muted: bool) {}
    fn set_loop(&mut self, _on: bool) {}
    fn position(&self) -> Secs {
        0.0
    }
    fn events(&mut self) -> Vec<Event> {
        Vec::new()
    }
    fn frame_due(&mut self) -> bool {
        false
    }
    fn take_frame(&mut self, _target: (u32, u32)) -> Option<Frame> {
        None
    }
}
