//! The player in the states of the design (`--render state=<name>`, `--bench`, `--selftest`): the mockup's demo files with their facts
//! (`VP:309-328`), a `Player` brought into each of its "Preview states" (`VP:570-579`) through the model's own commands and events, and
//! for the picture a still painted in code. No file is read or written and no engine runs (PLAN 5.1).
//!
//! The stills stand in for the mockup's five posters, which are not in the mockup's folder: a sky, three ribbons of light, a disc and
//! a line of ground, in five palettes. The disc is round, so a picture that is stretched shows it. The same painter makes the big
//! frame, the small copy the glow is blurred from, the seek preview and the queue's thumbnails.
use std::path::PathBuf;

use winrust_common::Lang;
use winrust_ui::core::App;

use super::View;
use crate::look;
use crate::model::Player;
use crate::queue::Queue;
use crate::types::{
    AbLoop, Chapter, Cmd, Cue, Entry, ErrorKind, Event, Hdr, Media, Ms, Pixels, PlayError, Pop, Resume, Secs, Settings, Side, SubSize, SubSource, Track, VideoInfo,
};

/// What `--render-all` goes through: the mockup's "Preview states" list (`VP:570-579`) and the two placements of `Main`
/// (PLAN 5.2), in the order of the plan's table. `--render` accepts exactly these names.
pub const STATES: [&str; 33] = [
    // playback
    "paused", "playing", "buffering", "up-next", "finished",
    // controls
    "hidden", "seek-preview", "resumed",
    // menus
    "speed", "subs-audio", "more",
    // side panel
    "queue", "details",
    // file
    "hdr-chapters", "vertical", "no-subtitles", "unsupported", "nothing-open", "drop",
    // picture
    "fit-ambient", "fit-bars", "fill",
    // extras
    "ab-loop", "speed-150", "subs-large", "subs-off",
    // window
    "fullscreen", "mini", "mini-playing",
    // what comes and goes on the picture (step 3.1; the mockup has no state for them)
    "hud", "toast", "toast-action", "flash",
];

/// The clock the demo's commands are given, and a time that never comes: a timer set there (the resumed chip, the up-next countdown,
/// the controls of "playing") stands still whatever clock draws the frame, as the mockup's pinned states do.
const NOW: Ms = 1_000_000;
const HELD: Ms = Ms::MAX / 2;
/// When the host's `--render` takes its picture: 1 400 ms after the first frame, which is at `NOW`. A notice that comes and goes (the
/// HUD, a toast, the flash) is given a start that many milliseconds before, so the picture catches it in the middle of its time.
const SHOT: Ms = NOW + 1_400;

// ---------------------------------------------------------------------------------------------------------------------
// the stills

/// A still's palette: the sky from top to bottom, three ribbons, the ground and where it begins (a share of the height), and a disc
/// (its middle as shares of the frame, its radius as a share of the short side, its colour).
struct Scene {
    sky: (u32, u32),
    ribbons: [u32; 3],
    ground: u32,
    horizon: f32,
    disc: Option<(f32, f32, f32, u32)>,
}

const AURORA: Scene = Scene { sky: (0x040818, 0x0b2233), ribbons: [0x2be28a, 0x1fb6c9, 0x7a5cf0], ground: 0x03050a, horizon: 0.80, disc: Some((0.80, 0.16, 0.035, 0xf4f1e6)) };
const MOUNTAINS: Scene = Scene { sky: (0x26386b, 0xf2a66b), ribbons: [0xf7c9a0, 0xe98a7a, 0xb86a8f], ground: 0x1b2440, horizon: 0.66, disc: Some((0.30, 0.50, 0.06, 0xfff0c8)) };
const BLOOM: Scene = Scene { sky: (0x2a0a24, 0xb8346a), ribbons: [0xff9ec4, 0xf06aa0, 0xffd0a8], ground: 0x14301c, horizon: 0.86, disc: Some((0.50, 0.45, 0.16, 0xffd45e)) };
const WAVES: Scene = Scene { sky: (0x9fd6ee, 0x1c6aa0), ribbons: [0xffffff, 0xd6f2ff, 0x7fd0e8], ground: 0x0a3a66, horizon: 0.72, disc: None };
const DESKTOP: Scene = Scene { sky: (0x1b2236, 0x2f3a5c), ribbons: [0x3a4a78, 0x44558a, 0x2c3860], ground: 0x10141f, horizon: 0.93, disc: None };

fn rgb(c: u32) -> [f32; 3] {
    [((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32]
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// The scene at `w` x `h` pixels. Everything is placed by shares of the frame and its waves run in units of the frame's height, so any
/// size shows the same picture and a tall frame is a narrow cut of it, not a squeezed one.
fn paint(s: &Scene, w: u32, h: u32) -> Pixels {
    let (wf, hf) = (w as f32, h as f32);
    let short = wf.min(hf);
    // what depends on the column alone: each ribbon's middle line and brightness, and the top of the ground
    let columns: Vec<([f32; 3], [f32; 3], f32)> = (0..w)
        .map(|x| {
            let a = (x as f32 + 0.5) / hf;
            let line = |i: usize| 0.28 + 0.14 * i as f32 + 0.07 * (a * 2.3 + i as f32 * 1.9).sin() + 0.03 * (a * 6.1 + i as f32).sin();
            let gain = |i: usize| 0.85 * (0.55 + 0.45 * (a * 3.7 + i as f32 * 2.4).sin());
            ([line(0), line(1), line(2)], [gain(0), gain(1), gain(2)], s.horizon + 0.05 * (a * 4.3).sin() + 0.025 * (a * 11.7 + 1.3).sin())
        })
        .collect();
    let (top, bottom, ground) = (rgb(s.sky.0), rgb(s.sky.1), rgb(s.ground));
    let ribbons = s.ribbons.map(rgb);
    let mut bgra = Vec::with_capacity(w as usize * h as usize);
    for y in 0..h {
        let v = (y as f32 + 0.5) / hf;
        for (x, (line, gain, ground_top)) in columns.iter().enumerate() {
            let mut c = mix(top, bottom, v);
            for i in 0..3 {
                let d = (v - line[i]) / (0.05 + 0.02 * i as f32);
                let g = (-d * d).exp() * gain[i];
                c = [c[0] + ribbons[i][0] * g, c[1] + ribbons[i][1] * g, c[2] + ribbons[i][2] * g];
            }
            if let Some((dx, dy, radius, colour)) = s.disc {
                let (px, py) = (((x as f32 + 0.5) / wf - dx) * wf, (v - dy) * hf);
                // one pixel of soft edge
                c = mix(c, rgb(colour), (radius * short - (px * px + py * py).sqrt() + 0.5).clamp(0.0, 1.0));
            }
            c = mix(c, ground, ((v - ground_top) * hf + 0.5).clamp(0.0, 1.0));
            let ch = |v: f32| v.clamp(0.0, 255.0) as u32;
            bgra.push(0xff00_0000 | ch(c[0]) << 16 | ch(c[1]) << 8 | ch(c[2]));
        }
    }
    Pixels { w, h, bgra }
}

/// A frame of `video`'s shape whose longer side is `long` pixels.
fn sized(video: (u32, u32), long: u32) -> (u32, u32) {
    let k = long as f32 / video.0.max(video.1).max(1) as f32;
    (((video.0 as f32 * k).round() as u32).max(1), ((video.1 as f32 * k).round() as u32).max(1))
}

/// The pictures a demo shows in place of video, as pixels: the view puts them on the GPU at its first frame.
pub struct Stills {
    /// The picture of the file that plays; `None` when nothing plays (no file, or one that failed).
    pub frame: Option<Pixels>,
    /// A small copy of it, for the glow (`look::stage::GLOW_PX` on its longer side).
    pub glow: Option<Pixels>,
    /// The seek bar's preview frame.
    pub preview: Option<Pixels>,
    /// A small picture of every file of the queue that has one, by path: the queue's rows and the up-next card.
    pub thumbs: Vec<(PathBuf, Pixels)>,
}

/// The stills of a demo player: its file's picture big enough for the solo mockup's window at scale 1.5, and the small ones.
pub fn stills(p: &Player) -> Stills {
    let scene = |e: &Entry| FILES.iter().find(|f| f.name == e.name).and_then(|f| Some((f.scene?, f.size)));
    let cur = p.queue.current().filter(|_| p.has_video()).and_then(scene);
    let at = |long: u32| {
        cur.map(|(s, v)| {
            let (w, h) = sized(v, long);
            paint(s, w, h)
        })
    };
    Stills {
        frame: at(1280),
        glow: at(look::stage::GLOW_PX),
        preview: at(2 * look::seekbar::PREVIEW.0 as u32),
        thumbs: p
            .queue
            .entries()
            .iter()
            .filter_map(|e| {
                let (s, v) = scene(e)?;
                let (w, h) = sized(v, 256);
                Some((e.path.clone(), paint(s, w, h)))
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the mockup's files (`VP:309-328`)

const MB: f64 = 1024.0 * 1024.0;
const GB: f64 = 1024.0 * MB;

/// A minute of 2026 as seconds since 1970 (UTC): the mockup's "modified" dates are all of that year.
const fn stamp(month: usize, day: i64, hour: i64, minute: i64) -> i64 {
    const BEFORE: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    // 56 years and their 14 leap days lie between 1970 and 2026
    (20454 + BEFORE[month - 1] + day - 1) * 86400 + hour * 3600 + minute * 60
}

struct File {
    name: &'static str,
    /// Its picture; `None` for the file that does not play.
    scene: Option<&'static Scene>,
    size: (u32, u32),
    duration: Secs,
    fps: f32,
    /// Display name and four-character code.
    codec: (&'static str, &'static str),
    bit_depth: u8,
    hdr: Option<Hdr>,
    bitrate: u32,
    bytes: f64,
    modified: i64,
    /// Label and format line.
    audio: &'static [(&'static str, &'static str)],
    /// English and Russian subtitle tracks inside the file.
    subs: bool,
    /// Start, English title, Russian title.
    chapters: &'static [(Secs, &'static str, &'static str)],
}

const ORIGINAL_48: &[(&str, &str)] = &[("Original", "AAC · Stereo · 48 kHz")];

const FILES: [File; 9] = [
    File { name: "Iceland — aurora night.mp4", scene: Some(&AURORA), size: (3840, 2160), duration: 768.0, fps: 60.0, codec: ("HEVC (H.265)", "hvc1"), bit_depth: 10, hdr: Some(Hdr::Hdr10), bitrate: 42_600_000, bytes: 4.09 * GB, modified: stamp(11, 12, 23, 41),
        audio: &[("English", "AAC · 5.1 · 48 kHz"), ("Русский", "AAC · Stereo · 48 kHz")], subs: true,
        chapters: &[(0.0, "Arrival", "Приезд"), (95.0, "Blue hour", "Синий час"), (262.0, "First lights", "Первые огни"), (471.0, "Corona", "Корона"), (655.0, "Dawn", "Рассвет")] },
    File { name: "Mountains timelapse.mkv", scene: Some(&MOUNTAINS), size: (1920, 1080), duration: 207.0, fps: 24.0, codec: ("AV1", "av01"), bit_depth: 8, hdr: None, bitrate: 8_200_000, bytes: 212.0 * MB, modified: stamp(11, 14, 20, 10),
        audio: &[("Music", "Opus · Stereo · 48 kHz")], subs: false, chapters: &[] },
    File { name: "Bloom macro.mov", scene: Some(&BLOOM), size: (1080, 1920), duration: 75.0, fps: 30.0, codec: ("H.264", "avc1"), bit_depth: 8, hdr: None, bitrate: 16_000_000, bytes: 150.0 * MB, modified: stamp(11, 20, 18, 5),
        audio: &[("Original", "AAC · Stereo · 44.1 kHz")], subs: false, chapters: &[] },
    File { name: "Waves loop.webm", scene: Some(&WAVES), size: (2560, 1440), duration: 42.0, fps: 30.0, codec: ("VP9", "vp09"), bit_depth: 8, hdr: None, bitrate: 11_400_000, bytes: 59.8 * MB, modified: stamp(10, 30, 11, 22),
        audio: &[("Original", "Opus · Stereo · 48 kHz")], subs: false, chapters: &[] },
    File { name: "Screen recording 2026-12-11.mp4", scene: Some(&DESKTOP), size: (2880, 1800), duration: 485.0, fps: 60.0, codec: ("H.264", "avc1"), bit_depth: 8, hdr: None, bitrate: 9_800_000, bytes: 594.0 * MB, modified: stamp(12, 11, 19, 27),
        audio: &[("System sound", "AAC · Stereo · 48 kHz"), ("Microphone", "AAC · Mono · 48 kHz")], subs: false, chapters: &[] },
    File { name: "MVI_0412.mp4", scene: Some(&AURORA), size: (1920, 1080), duration: 134.0, fps: 30.0, codec: ("H.264", "avc1"), bit_depth: 8, hdr: None, bitrate: 24_000_000, bytes: 402.0 * MB, modified: stamp(10, 18, 12, 30),
        audio: ORIGINAL_48, subs: false, chapters: &[] },
    // the file the "unsupported" state is about (`VP:519`, `VP:564`): nothing of it is known but its size and its codec
    File { name: "old_camera.avi", scene: None, size: (0, 0), duration: 0.0, fps: 0.0, codec: ("Indeo 5", "IV50"), bit_depth: 8, hdr: None, bitrate: 0, bytes: 86.4 * MB, modified: 0,
        audio: &[], subs: false, chapters: &[] },
    File { name: "MVI_0413.mp4", scene: Some(&MOUNTAINS), size: (1920, 1080), duration: 96.0, fps: 30.0, codec: ("H.264", "avc1"), bit_depth: 8, hdr: None, bitrate: 24_000_000, bytes: 288.0 * MB, modified: stamp(10, 19, 9, 2),
        audio: ORIGINAL_48, subs: false, chapters: &[] },
    File { name: "Northern lights — full film.mkv", scene: Some(&AURORA), size: (3840, 2160), duration: 5412.0, fps: 24.0, codec: ("HEVC (H.265)", "hvc1"), bit_depth: 10, hdr: Some(Hdr::DolbyVision), bitrate: 58_100_000, bytes: 39.3 * GB, modified: stamp(9, 2, 21, 14),
        audio: &[("English", "E-AC-3 · Atmos 7.1"), ("Русский", "AC-3 · 5.1")], subs: true,
        chapters: &[(0.0, "Prologue", "Пролог"), (640.0, "North", "Север"), (1890.0, "The long night", "Долгая ночь"), (3320.0, "Storm", "Буря"), (4700.0, "Light", "Свет")] },
];

/// The mockup's three folders (`VP:322-328`): where it is, which of `FILES` are in it, and whether it is on the network.
#[derive(Clone, Copy)]
enum Folder {
    Videos,
    Broken,
    Network,
}

impl Folder {
    fn files(self) -> (&'static str, &'static [usize], bool) {
        match self {
            Folder::Videos => (r"C:\Users\Daniiar\Videos", &[0, 1, 2, 3, 4], false),
            Folder::Broken => (r"D:\Camera", &[5, 6, 7], false),
            Folder::Network => (r"Z:\Films", &[8], true),
        }
    }
}

/// The ids of the subtitle tracks inside a demo file.
const SUB_EN: u32 = 100;
const SUB_RU: u32 = 101;

/// The demo's subtitles (`VP:478-481`): six lines, one every six seconds, each on the screen for 4.6 s, round and round.
const LINES_EN: [&str; 6] = [
    "We left the city just after sunset.",
    "Out here the sky does most of the talking.",
    "Wait for it… there. Did you see that?",
    "It moves like a curtain in slow wind.",
    "Nobody said a word for ten minutes.",
    "By morning it was as if nothing had happened.",
];
const LINES_RU: [&str; 6] = [
    "Мы выехали из города сразу после заката.",
    "Здесь небо говорит за всех.",
    "Подожди… вот. Ты видел?",
    "Оно движется, как занавес на слабом ветру.",
    "Минут десять никто не произнёс ни слова.",
    "К утру всё было так, будто ничего и не случилось.",
];

fn cues(lines: &[&str; 6], duration: Secs) -> Vec<Cue> {
    (0..(duration / 6.0) as usize).map(|k| Cue { start: k as f64 * 6.0, end: k as f64 * 6.0 + 4.6, text: lines[k % 6].to_owned() }).collect()
}

fn entry(f: &File, dir: &str) -> Entry {
    Entry { path: PathBuf::from(dir).join(f.name), name: f.name.to_owned(), size: f.bytes as u64, modified: f.modified }
}

/// What the probe would say of the file. A file's own words (track names, chapter titles) are in the interface's language where the
/// mockup has both.
fn media(f: &File, dir: &str, network: bool, ru: bool) -> Media {
    let e = entry(f, dir);
    let sub = |id, label: &str, lang: &str| Track { id, label: label.to_owned(), lang: lang.to_owned(), detail: String::new(), default: id == SUB_EN };
    Media {
        path: e.path,
        name: e.name,
        size: e.size,
        modified: e.modified,
        duration: f.duration,
        video: Some(VideoInfo { codec: f.codec.0.to_owned(), fourcc: f.codec.1.to_owned(), width: f.size.0, height: f.size.1, fps: f.fps, bitrate: f.bitrate, bit_depth: f.bit_depth, hdr: f.hdr }),
        audio: f.audio.iter().enumerate().map(|(i, (label, detail))| Track { id: i as u32, label: (*label).to_owned(), lang: String::new(), detail: (*detail).to_owned(), default: i == 0 }).collect(),
        subs: if f.subs { vec![sub(SUB_EN, "English", "en"), sub(SUB_RU, "Русский", "ru")] } else { Vec::new() },
        sub_files: Vec::new(),
        chapters: f.chapters.iter().map(|&(start, en, r)| Chapter { start, title: if ru { r } else { en }.to_owned() }).collect(),
        network,
    }
}

/// A player with `folder` as its queue and file `index` open at `t`, playing, as the engine and the probe would have brought it
/// there. The Videos folder comes with the places three of its files were left at (`VP:329`), which the queue's rows show.
fn open(folder: Folder, index: usize, t: Secs) -> Player {
    let ru = matches!(lang!(), Lang::Ru);
    let (dir, which, network) = folder.files();
    let entries: Vec<Entry> = which.iter().map(|&i| entry(&FILES[i], dir)).collect();
    let left = |i: usize, seconds: Secs| {
        let e = entry(&FILES[i], dir);
        Resume { path: e.path, seconds, duration: FILES[i].duration, size: e.size, modified: e.modified, audio: 0, sub: None, sub_delay: 0.0 }
    };
    let resume = if matches!(folder, Folder::Videos) { vec![left(1, 128.0), left(4, 40.0), left(3, 42.0)] } else { Vec::new() };
    let mut p = Player::new(Settings::default(), resume);
    p.start(Queue::from_entries(entries, index), NOW);
    let f = &FILES[which[index]];
    let mut say = |e: Event| drop(p.apply(Cmd::Event(e), NOW));
    say(Event::Media(Box::new(media(f, dir, network, ru))));
    if f.scene.is_none() {
        say(Event::Error(PlayError { kind: ErrorKind::NoDecoder, codec: f.codec.0.to_owned(), code: 0, detail: format!("no decoder for {}", f.codec.1) }));
    } else {
        say(Event::Opened { duration: f.duration });
        say(Event::Seeked(t));
        if f.subs {
            say(Event::Cues { source: SubSource::Embedded(SUB_EN), cues: cues(&LINES_EN, f.duration) });
            say(Event::Cues { source: SubSource::Embedded(SUB_RU), cues: cues(&LINES_RU, f.duration) });
            p.apply(Cmd::SetSub(Some(SubSource::Embedded(if ru { SUB_RU } else { SUB_EN }))), NOW);
        }
    }
    // the chip of a resumed file belongs to the "resumed" state alone
    p.resumed = None;
    p
}

/// The player of `state`: the mockup's first state (the Videos folder, its first file paused at 04:37) with that state's patch
/// (`VP:570-577`). `""`, what the host's benchmark and self-tests ask for, is that first state.
pub fn player(state: &str) -> Player {
    use Folder::{Broken, Network, Videos};
    let (folder, index, t) = match state {
        "nothing-open" => return Player::new(Settings::default(), Vec::new()),
        "buffering" => (Network, 0, 1912.0),
        "up-next" => (Videos, 0, 768.0),
        "finished" => (Videos, 4, 485.0),
        "resumed" => (Videos, 1, 128.0),
        "vertical" => (Videos, 2, 21.0),
        "no-subtitles" => (Videos, 1, 64.0),
        "unsupported" => (Broken, 1, 0.0),
        "ab-loop" => (Videos, 0, 281.0),
        _ => (Videos, 0, 277.0),
    };
    let mut p = open(folder, index, t);
    let say = |p: &mut Player, c: Cmd| drop(p.apply(c, NOW));
    if !matches!(state, "playing" | "buffering" | "hidden" | "mini-playing") {
        say(&mut p, Cmd::PlayPause);
    }
    match state {
        "playing" => p.ui_at = HELD,
        "buffering" => {
            say(&mut p, Cmd::Event(Event::Buffering(true)));
            // the mockup's own stand-in for a file on the network (`VP:461`): the engine has what is two seconds ahead, no more
            p.buffered = vec![(0.0, t + 2.0)];
            p.ui_pin = Some(true);
        }
        "up-next" | "finished" => {
            say(&mut p, Cmd::Event(Event::Ended));
            // the card stands at "5 s", as the mockup's does
            p.up_next = p.up_next.map(|_| HELD);
        }
        "hidden" => p.ui_pin = Some(false),
        "seek-preview" => {
            say(&mut p, Cmd::BarHover(0.62));
            p.ui_pin = Some(true);
        }
        "resumed" => p.resumed = Some((t, HELD)),
        "speed" => say(&mut p, Cmd::TogglePop(Pop::Speed)),
        "subs-audio" => say(&mut p, Cmd::TogglePop(Pop::Subs)),
        "more" => say(&mut p, Cmd::TogglePop(Pop::More)),
        "queue" => say(&mut p, Cmd::SetSide(Some(Side::Queue))),
        "details" => say(&mut p, Cmd::SetSide(Some(Side::Details))),
        "drop" => say(&mut p, Cmd::DropOver(true)),
        "fit-bars" => say(&mut p, Cmd::ToggleAmbient),
        "fill" => say(&mut p, Cmd::ToggleAspect),
        "ab-loop" => p.ab = Some(AbLoop { a: 262.0, b: Some(330.0) }),
        "speed-150" => say(&mut p, Cmd::SetSpeed(1.5)),
        "subs-large" => say(&mut p, Cmd::SetSubSize(SubSize::Large)),
        "subs-off" => say(&mut p, Cmd::SetSub(None)),
        "fullscreen" => say(&mut p, Cmd::ToggleFull),
        "mini" | "mini-playing" => say(&mut p, Cmd::ToggleMini),
        _ => {}
    }
    // what the commands flashed on the way is not part of the state
    p.hud = None;
    p.toast = None;
    // the notices come after that, with the start the picture finds them at
    let came = |p: &mut Player, c: Cmd, ago: Ms| drop(p.apply(c, SHOT - ago));
    match state {
        "hud" => {
            came(&mut p, Cmd::VolumeStep(5), 300);
        }
        "toast" => came(&mut p, Cmd::Event(Event::Saved(None)), 1000),
        "toast-action" => came(&mut p, Cmd::Event(Event::Saved(Some(PathBuf::from(r"C:\Users\You\Videos\Screenshots\Aurora 04-37.png")))), 1000),
        "flash" => came(&mut p, Cmd::SaveFrame, 110),
        _ => {}
    }
    p
}

/// The window for `state`, with its stills.
pub fn demo(state: &str) -> Box<dyn App> {
    let p = player(state);
    let stills = stills(&p);
    Box::new(View::with(p, Some(stills)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::EndCard;
    use crate::types::{Aspect, Stand};

    #[test]
    fn the_states_are_the_plans_and_each_is_made() {
        // 5 playback, 3 controls, 3 menus, 2 side panel, 6 file, 3 picture, 4 extras, 3 window, 4 notices
        assert_eq!(STATES.len(), 33);
        let mut seen = STATES.to_vec();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), STATES.len(), "a name twice");
        for s in STATES {
            let p = player(s);
            // what the commands flashed on the way is not part of a state, but the four notices are the states of their own
            assert_eq!((p.hud.is_some(), p.toast.is_some(), p.flash.is_some()), (s == "hud", s.starts_with("toast"), s == "flash"), "{s}");
            // every state but the empty window has a file, and all but the failed one a picture of the file's own shape
            assert_eq!(p.queue.is_empty(), s == "nothing-open", "{s}");
            let st = stills(&p);
            assert_eq!(st.frame.is_some(), p.has_video(), "{s}");
            if let (Some(px), Some(v)) = (&st.frame, p.media.as_ref().and_then(|m| m.video.as_ref())) {
                assert_eq!(px.bgra.len(), (px.w * px.h) as usize, "{s}");
                assert!((px.w as f32 / px.h as f32 - v.width as f32 / v.height as f32).abs() < 0.01, "{s}");
                assert_eq!(st.glow.as_ref().map(|g| g.w.max(g.h)), Some(look::stage::GLOW_PX), "{s}");
            }
        }
        assert!(!demo("paused").title().is_empty());
    }

    #[test]
    fn each_state_is_the_mockups_patch() {
        let at = |s: &str| player(s);
        // the first state: the first of five, paused at 04:37 with its controls up, a chaptered 4K HDR file with a subtitle on
        let p = at("paused");
        assert_eq!((p.queue.len(), p.queue.index(), p.t, p.playing, p.duration), (5, 0, 277.0, false, 768.0));
        assert_eq!(p.chips(), ["4K", "HDR", "60 fps"]);
        assert_eq!(p.media.as_ref().map(|m| (m.chapters.len(), m.audio.len(), m.size)), Some((5, 2, 4_391_604_060)));
        // the three places of `VP:329`, and its own, which the pause wrote
        assert!(p.controls_visible(NOW) && p.subtitle().is_some() && p.resume().len() == 4);
        // playback
        assert!(at("playing").playing && at("playing").controls_visible(NOW + 60_000), "the controls of the playing state stay");
        let b = at("buffering");
        assert!(b.buffering && b.playing && b.media.as_ref().is_some_and(|m| m.network) && b.chips() == ["4K", "Dolby Vision"]);
        assert_eq!(at("up-next").end_card(NOW + 60_000), EndCard::UpNext { left: 5.0 });
        assert_eq!(at("finished").end_card(NOW), EndCard::Replay);
        // controls
        assert!(!at("hidden").controls_visible(NOW) && at("hidden").playing);
        assert_eq!(at("seek-preview").hover, Some(0.62));
        assert_eq!((at("resumed").resumed_chip(NOW + 60_000), at("resumed").t, at("no-subtitles").resumed_chip(NOW)), (Some(128.0), 128.0, None));
        // menus and panels
        assert_eq!((at("speed").pop, at("subs-audio").pop, at("more").pop), (Some(Pop::Speed), Some(Pop::Subs), Some(Pop::More)));
        assert_eq!((at("queue").side, at("details").side), (Some(Side::Queue), Some(Side::Details)));
        // files
        assert_eq!(at("vertical").media.as_ref().and_then(|m| m.video.as_ref()).map(|v| (v.width, v.height)), Some((1080, 1920)));
        assert!(at("no-subtitles").sub_sources().is_empty());
        let bad = at("unsupported");
        assert!(!bad.has_video() && bad.error.as_ref().is_some_and(|e| e.codec == "Indeo 5") && bad.queue.has_next());
        assert!(at("drop").drop_on);
        // picture
        assert_eq!((at("fit-ambient").aspect, at("fit-ambient").ambient), (Aspect::Fit, true));
        assert_eq!((at("fit-bars").aspect, at("fit-bars").ambient), (Aspect::Fit, false));
        assert_eq!(at("fill").aspect, Aspect::Fill);
        // extras
        assert_eq!((at("ab-loop").ab, at("ab-loop").t), (Some(AbLoop { a: 262.0, b: Some(330.0) }), 281.0));
        assert_eq!((at("speed-150").speed, at("subs-large").sub_size, at("subs-off").sub), (1.5, SubSize::Large, None));
        // window
        assert_eq!((at("fullscreen").stand, at("mini").stand, at("mini-playing").stand), (Stand::Full, Stand::Mini, Stand::Mini));
        assert!(at("mini").mini_chrome_visible() && !at("mini-playing").mini_chrome_visible());
        // notices: each is mid-way through its time when the host's picture is taken, and not after the next second
        let hud = at("hud");
        assert_eq!(hud.hud(SHOT).map(|h| h.text.as_str()), Some("77%"));
        assert!(hud.hud(SHOT + 700).is_none() && hud.volume == 77);
        let toast = at("toast");
        assert!(toast.toast(SHOT).is_some_and(|t| t.action.is_none()) && toast.toast(SHOT + 3500).is_none());
        let action = at("toast-action");
        assert!(action.toast(SHOT).is_some_and(|t| t.action.as_ref().is_some_and(|a| matches!(*a.then, Cmd::Reveal(_)))));
        let flash = at("flash");
        assert!(flash.flashing(SHOT) && !flash.flashing(SHOT + 400) && flash.toast(SHOT).is_none());
    }

    #[test]
    fn a_still_is_the_same_picture_at_any_size_and_its_disc_is_round() {
        // the disc of the aurora still: as many pixels across as down, in a wide frame and in a small one
        for (w, h) in [(1280, 720), (320, 180)] {
            let px = paint(&AURORA, w, h);
            let disc = 0xff00_0000 | 0xf4f1e6;
            let (cx, cy) = ((0.80 * w as f32) as u32, (0.16 * h as f32) as u32);
            let across = (0..w).filter(|&x| px.bgra[(cy * w + x) as usize] == disc).count();
            let down = (0..h).filter(|&y| px.bgra[(y * w + cx) as usize] == disc).count();
            assert!(across > 4 && across.abs_diff(down) <= 1, "{w}x{h}: {across} across, {down} down");
            assert!((across as f32 - 2.0 * 0.035 * h as f32).abs() <= 2.0, "{w}x{h}: {across}");
        }
        assert_eq!((sized((3840, 2160), 1280), sized((1080, 1920), 1280), sized((0, 0), 64)), ((1280, 720), (720, 1280), (1, 1)));
        // 2026-11-12 23:41 UTC
        assert_eq!(stamp(11, 12, 23, 41), 1_794_526_860);
    }
}
