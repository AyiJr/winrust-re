//! What plays now, for the Dynamic Island: one thread that listens to Windows' media sessions (the same source as the player in
//! Quick settings, whose copy it keeps fresh too) and reads the track, its place and its cover when a player says that one of
//! them changed. It runs only between [`start`] and [`stop`]. Every [`LOOK`] it asks only which player plays: Windows' current
//! session may be a paused one while another plays, and a player that starts says nothing to those who do not listen to it (#532).

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::ui::anim;
use crate::ui::island::{Cover, Place, Track};

/// A cover is kept at this many pixels a side: enough for the 52 px one at 400 %.
const COVER: u32 = 208;
/// A player that changes the track says so in several events: they are read once, this long after the first.
const SETTLE: Duration = Duration::from_millis(60);
/// How often the players are asked which of them plays.
const LOOK: Duration = Duration::from_secs(2);

/// The app id of the session to follow: the current one while it plays, else the first that plays, else the one followed so far
/// (`previous`) while it is still there, so its pause button stays with it, else the current one (#532).
fn choose(current: Option<&str>, previous: Option<&str>, sessions: &[(String, bool)]) -> Option<String> {
    if let Some(c) = current.filter(|c| sessions.iter().any(|s| s.0 == *c && s.1)) {
        return Some(c.to_string());
    }
    if let Some(s) = sessions.iter().find(|s| s.1) {
        return Some(s.0.clone());
    }
    previous.filter(|p| sessions.iter().any(|s| s.0 == *p)).or(current).map(str::to_string)
}

/// The session [`choose`] picks among the manager's.
pub(crate) fn preferred(m: &Manager, previous: Option<&Session>) -> Option<Session> {
    let id = |s: &Session| s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
    let all: Vec<Session> = m.GetSessions().ok().map(|l| l.into_iter().collect()).unwrap_or_default();
    let rows: Vec<(String, bool)> = all.iter().map(|s| (id(s), s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|st| st == Status::Playing))).collect();
    let current = m.GetCurrentSession().ok();
    let pick = choose(current.as_ref().map(id).as_deref(), previous.map(id).as_deref(), &rows)?;
    all.into_iter().find(|s| id(s) == pick).or(current)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ask {
    /// Another program plays now.
    Session,
    /// The title, the artist or the cover changed.
    Media,
    /// Paused, resumed, another place in the track.
    Place,
    Stop,
}

static ASK: Mutex<Option<Sender<Ask>>> = Mutex::new(None);
static NOW: Mutex<Option<Track>> = Mutex::new(None);
/// Counts the starts: a thread that was told to stop must not write over the next one's reading.
static RUN: AtomicU64 = AtomicU64::new(0);

/// Starts listening; `hwnd` gets `msg` each time [`now`] may have changed, the first time after the first reading.
pub fn start(hwnd: isize, msg: u32) {
    let (tx, rx) = channel();
    let run = RUN.fetch_add(1, Relaxed) + 1;
    *ASK.lock().unwrap() = Some(tx.clone());
    std::thread::spawn(move || listen(&tx, &rx, run, hwnd, msg));
}

/// Stops listening: the events are given back and the thread ends.
pub fn stop() {
    RUN.fetch_add(1, Relaxed);
    if let Some(tx) = ASK.lock().unwrap().take() {
        let _ = tx.send(Ask::Stop);
    }
    *NOW.lock().unwrap() = None;
}

/// Reads the player again (after a button of ours); nothing while nobody listens.
pub fn refresh() {
    if let Some(tx) = ASK.lock().unwrap().as_ref() {
        let _ = tx.send(Ask::Place);
    }
}

/// The last reading.
pub fn now() -> Option<Track> {
    NOW.lock().unwrap().clone()
}

/// The session that is listened to, with the tokens of its three events.
struct Heard {
    s: Session,
    tokens: [Option<i64>; 3],
}

impl Heard {
    fn new(s: Session, tx: &Sender<Ask>) -> Self {
        let on = |ask: Ask| {
            let tx = tx.clone();
            move || {
                let _ = tx.send(ask);
                Ok(())
            }
        };
        let (media, play, place) = (on(Ask::Media), on(Ask::Place), on(Ask::Place));
        let tokens = [
            s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| media())).ok(),
            s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| play())).ok(),
            s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| place())).ok(),
        ];
        Self { s, tokens }
    }
}

impl Drop for Heard {
    fn drop(&mut self) {
        let [media, play, place] = self.tokens;
        let _ = media.map(|t| self.s.RemoveMediaPropertiesChanged(t));
        let _ = play.map(|t| self.s.RemovePlaybackInfoChanged(t));
        let _ = place.map(|t| self.s.RemoveTimelinePropertiesChanged(t));
    }
}

fn listen(tx: &Sender<Ask>, rx: &Receiver<Ask>, run: u64, hwnd: isize, msg: u32) {
    // SAFETY: COM for this thread.
    unsafe { _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
    // (right after the sign-in the service may not be there yet)
    let manager = loop {
        if let Some(m) = Manager::RequestAsync().ok().and_then(|a| a.join().ok()) {
            break m;
        }
        if rx.recv_timeout(Duration::from_secs(5)) == Ok(Ask::Stop) {
            return;
        }
    };
    let other = tx.clone();
    let token = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = other.send(Ask::Session);
        Ok(())
    }));
    let mut heard: Option<Heard> = None;
    let mut track: Option<Track> = None;
    let mut asks = vec![Ask::Session];
    while !asks.contains(&Ask::Stop) {
        if asks.contains(&Ask::Session) {
            heard = preferred(&manager, heard.as_ref().map(|h| &h.s)).map(|s| Heard::new(s, tx));
        }
        let media = asks.iter().any(|a| *a != Ask::Place);
        track = heard.as_ref().and_then(|h| read(&h.s, track.filter(|_| !media)));
        // Quick settings' player shows the same
        let app = heard.as_ref().and_then(|h| h.s.SourceAppUserModelId().ok()).map(|h| h.to_string()).unwrap_or_default();
        *crate::quick::MEDIA.lock().unwrap() = track.as_ref().map(|t| crate::quick::Media { title: t.title.clone(), artist: t.artist.clone(), playing: t.playing, app: app.clone() });
        {
            let mut now = NOW.lock().unwrap();
            if RUN.load(Relaxed) != run {
                break;
            }
            now.clone_from(&track);
        }
        // SAFETY: a message to a window of ours; one that is gone gets nothing.
        unsafe { PostMessageW(hwnd as _, msg, 0, 0) };
        let id = |s: &Session| s.SourceAppUserModelId().map(|h| h.to_string()).ok();
        let first = loop {
            match rx.recv_timeout(LOOK) {
                Ok(a) => break a,
                // another player may play now: followed only when it is not the one already heard
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    let heard_id = heard.as_ref().and_then(|h| id(&h.s));
                    if preferred(&manager, heard.as_ref().map(|h| &h.s)).and_then(|s| id(&s)) != heard_id {
                        break Ask::Session;
                    }
                }
                Err(_) => break Ask::Stop,
            }
        };
        if first != Ask::Stop {
            std::thread::sleep(SETTLE);
        }
        asks = std::iter::once(first).chain(rx.try_iter()).collect();
    }
    if let Ok(t) = token {
        let _ = manager.RemoveCurrentSessionChanged(t);
    }
}

/// What the session says; `known`: the same track as before, whose names and cover need not be read again.
fn read(s: &Session, known: Option<Track>) -> Option<Track> {
    let status = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).ok()?;
    if status == Status::Closed || status == Status::Stopped {
        return None;
    }
    let playing = status == Status::Playing;
    let names = || {
        let p = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let text = |t: windows::core::Result<windows::core::HSTRING>| t.map(|t| t.to_string().trim().to_string()).unwrap_or_default();
        let cover = p.Thumbnail().ok().and_then(|t| cover(&t)).map(Arc::new);
        Some(Track { title: text(p.Title()), artist: text(p.Artist()), cover, ..Track::default() })
    };
    let t = known.or_else(names)?;
    Some(Track { playing, place: place(s, playing), ..t })
}

/// Where the track is. Players report it now and then, with the time they did: the rest is counted from there.
fn place(s: &Session, playing: bool) -> Option<Place> {
    let t = s.GetTimelineProperties().ok()?;
    let (start, end, at) = (t.StartTime().ok()?.Duration, t.EndTime().ok()?.Duration, t.Position().ok()?.Duration);
    if end <= start {
        return None;
    }
    // FILETIME and the WinRT clock count the same: 100 ns since 1601
    let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as i64 / 100 + 116_444_736_000_000_000;
    Some(Place { at: placed_at(at - start, t.LastUpdatedTime().ok()?.UniversalTime, wall, playing), len: (end - start) / 10_000, stamp: anim::now_ms() })
}

/// The place in ms at `wall`, when it was `at` at `updated` (100 ns each). A player that never set the time of its report (or set
/// one ahead of now) is taken at its word.
fn placed_at(at: i64, updated: i64, wall: i64, playing: bool) -> i64 {
    const DAY: i64 = 24 * 3600 * 10_000_000;
    let ran = wall - updated;
    (at + if playing && (0..DAY).contains(&ran) { ran } else { 0 }) / 10_000
}

/// The middle square of the player's picture.
fn cover(t: &windows::Storage::Streams::IRandomAccessStreamReference) -> Option<Cover> {
    use windows::Storage::Streams::DataReader;
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
        WICRect,
    };
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    let stream = t.OpenReadAsync().ok()?.join().ok()?;
    let size = u32::try_from(stream.Size().ok()?).ok().filter(|n| (1..=16 << 20).contains(n))?;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let got = reader.LoadAsync(size).ok()?.join().ok()?;
    let mut data = vec![0u8; got as usize];
    reader.ReadBytes(&mut data).ok()?;
    // SAFETY: WIC on this thread (COM is up); every buffer outlives the calls that read it.
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = wic.CreateStream().ok()?;
        stream.InitializeFromMemory(&data).ok()?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h).ok()?;
        let cut = w.min(h);
        if cut == 0 || w.max(h) > 8192 {
            return None;
        }
        let clip = wic.CreateBitmapClipper().ok()?;
        clip.Initialize(&frame, &WICRect { X: ((w - cut) / 2) as i32, Y: ((h - cut) / 2) as i32, Width: cut as i32, Height: cut as i32 }).ok()?;
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(&clip, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
        let side = cut.min(COVER);
        let scaler = wic.CreateBitmapScaler().ok()?;
        scaler.Initialize(&conv, side, side, WICBitmapInterpolationModeFant).ok()?;
        let mut bytes = vec![0u8; (side * side * 4) as usize];
        scaler.CopyPixels(std::ptr::null(), side * 4, &mut bytes).ok()?;
        Some(Cover { side, px: bytes.as_chunks().0.iter().map(|p| u32::from_le_bytes(*p)).collect() })
    }
}

#[cfg(test)]
mod tests {
    use super::placed_at;

    #[test]
    fn the_player_that_plays_is_followed_and_a_paused_one_keeps_its_button() {
        use super::choose;
        let rows = |v: &[(&str, bool)]| v.iter().map(|(a, p)| (a.to_string(), *p)).collect::<Vec<_>>();
        assert_eq!(choose(Some("a"), None, &rows(&[("a", false), ("b", true)])).as_deref(), Some("b"), "Windows' current is paused, another plays (#532)");
        assert_eq!(choose(Some("a"), Some("b"), &rows(&[("b", true), ("a", true)])).as_deref(), Some("a"), "the current one, when it plays");
        assert_eq!(choose(Some("a"), Some("b"), &rows(&[("a", false), ("b", false)])).as_deref(), Some("b"), "paused: the one followed so far");
        assert_eq!(choose(Some("a"), Some("b"), &rows(&[("a", false)])).as_deref(), Some("a"), "it is gone: the current one");
        assert_eq!(choose(None, None, &rows(&[])), None);
    }

    #[test]
    fn the_place_is_counted_from_the_players_last_report() {
        const S: i64 = 10_000_000;
        assert_eq!(placed_at(60 * S, 1000 * S, 1005 * S, true), 65_000);
        assert_eq!(placed_at(60 * S, 1000 * S, 1005 * S, false), 60_000, "paused: it stands where it was");
        assert_eq!(placed_at(60 * S, 0, 400 * 24 * 3600 * S, true), 60_000, "no time of the report");
        assert_eq!(placed_at(60 * S, 1005 * S, 1000 * S, true), 60_000, "a report from the future");
    }
}
