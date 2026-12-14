//! Step 3.5, the subtitles' own side of the engine and of the window.
//!
//! * [`InBand`]: the subtitle tracks inside a file, through `IMFTimedText` of the media engine (PLAN spike S4). The engine lists the file's
//!   text tracks and fills each track's cue list as the container's subtitle samples are read; this turns the cues into `Event::Cues`.
//!   Where the file has no such track the list stays empty and nothing is said. The tracks are numbered by their place in the engine's
//!   list (the ordinal), which the window maps to the probe's subtitle streams (`Media::subs`, file order).
//! * [`browse`]: the file dialog of "Add subtitles".
//!
//! What a real MKV or MP4 gives here is not known: the Media Foundation sink writer cannot make a file with a subtitle stream (the spike
//! in the tests below says what each sink answers), so the cue reading is tested on a track made through the API, not on one that
//! came from a container.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::core::{Interface, PWSTR};
use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};

use crate::types::{Cue, Event, SubSource};

/// A file whose engine lists no text track this long after its metadata is let alone: it has none.
const WAIT: Duration = Duration::from_secs(5);
/// How often the cue lists are looked at.
const EVERY: Duration = Duration::from_millis(400);

/// The text tracks of the open file, as the media engine sees them.
pub(crate) struct InBand {
    pub(crate) tt: IMFTimedText,
    since: Instant,
    last: Option<Instant>,
    /// No track came in `WAIT`: not looked at again.
    idle: bool,
    /// The ordinal of the track the player shows, `None` for none.
    pick: Option<u32>,
    /// What the tracks were last told: how many there were and which was picked.
    told: Option<(u32, Option<u32>)>,
    /// How many cues of each track were handed over.
    sent: Vec<u32>,
    /// Events made and not yet taken.
    pub(crate) ready: Vec<Event>,
}

impl InBand {
    /// `None` where the engine has no timed text interface (or refuses in-band tracks).
    pub(crate) fn new(engine: &IMFMediaEngineEx) -> Option<Self> {
        // SAFETY: a plain call: the engine gives its timed text object as a service
        let tt: IMFTimedText = unsafe { engine.cast::<IMFGetService>().ok()?.GetService(&MF_MEDIA_ENGINE_TIMEDTEXT).ok()? };
        // SAFETY: a plain call.
        unsafe { tt.SetInBandEnabled(true).ok()? };
        Some(Self { tt, since: Instant::now(), last: None, idle: false, pick: None, told: None, sent: Vec::new(), ready: Vec::new() })
    }

    /// Shows the track with this ordinal (or none): the other tracks are let go. Takes effect at the next `poll`.
    pub(crate) fn select(&mut self, ordinal: Option<u32>) {
        self.pick = ordinal;
        self.told = None;
        self.last = None;
        self.idle = false;
        self.since = Instant::now();
    }

    /// How many text tracks the engine lists now, for the tests' messages.
    #[cfg(test)]
    pub(crate) fn tracks_len(&self) -> usize {
        self.tracks().len()
    }

    /// The text tracks in the engine's order.
    fn tracks(&self) -> Vec<IMFTimedTextTrack> {
        // SAFETY: plain calls on the list the engine made.
        unsafe {
            let Ok(list) = self.tt.GetTextTracks() else { return Vec::new() };
            (0..list.GetLength()).filter_map(|i| list.GetTrack(i).ok()).filter(|t| matches!(t.GetTrackKind(), MF_TIMED_TEXT_TRACK_KIND_SUBTITLES | MF_TIMED_TEXT_TRACK_KIND_CAPTIONS)).collect()
        }
    }

    /// Looks at the tracks now and then, and makes an `Event::Cues` of the cues that came since. True when there is something to take in
    /// `ready`. Called by the engine's `frame_due`, which the window calls on every tick.
    pub(crate) fn poll(&mut self) -> bool {
        let now = Instant::now();
        if self.idle || self.last.is_some_and(|l| now.duration_since(l) < EVERY) {
            return false;
        }
        self.last = Some(now);
        let tracks = self.tracks();
        if tracks.is_empty() {
            self.idle = now.duration_since(self.since) > WAIT;
            return false;
        }
        let count = tracks.len() as u32;
        if self.told != Some((count, self.pick)) {
            // SAFETY: plain calls.
            unsafe {
                for (k, t) in tracks.iter().enumerate() {
                    let _ = self.tt.SelectTrack(t.GetId(), self.pick == Some(k as u32));
                }
            }
            self.told = Some((count, self.pick));
        }
        self.sent.resize(tracks.len(), 0);
        let before = self.ready.len();
        for (k, t) in tracks.iter().enumerate() {
            let cues = read_new(t, &mut self.sent[k]);
            if !cues.is_empty() {
                self.ready.push(Event::Cues { source: SubSource::Embedded(k as u32), cues });
            }
        }
        self.ready.len() > before
    }
}

/// The cues of a track after the first `sent` of them; `sent` is moved past what was read.
fn read_new(track: &IMFTimedTextTrack, sent: &mut u32) -> Vec<Cue> {
    let mut out = Vec::new();
    // SAFETY: plain calls on the track's own list; the strings are the engine's, freed after they are copied.
    unsafe {
        let Ok(list) = track.GetCueList() else { return out };
        let len = list.GetLength();
        for i in *sent..len {
            let Ok(cue) = list.GetCueByIndex(i) else { break };
            let lines: Vec<String> = (0..cue.GetLineCount()).filter_map(|j| cue.GetLine(j).ok()).filter_map(|l| l.GetText().ok()).map(take_text).collect();
            let text = lines.join("\n");
            if !text.trim().is_empty() {
                let start = cue.GetStartTime();
                out.push(Cue { start, end: start + cue.GetDuration(), text });
            }
        }
        *sent = len;
    }
    out
}

/// A string the engine allocated, copied and freed.
fn take_text(p: PWSTR) -> String {
    // SAFETY: the engine hands over a NUL-terminated string allocated with the COM allocator.
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// The file dialog of "Add subtitles": one subtitle file, `None` if it is cancelled. Modal over the window `owner`.
pub(crate) fn browse(owner: isize) -> Option<PathBuf> {
    let (subs, all) = (t!("Субтитры", "Subtitles", ja: "字幕", pt: "Legendas", zh: "字幕"), t!("Все файлы", "All files", ja: "すべてのファイル", pt: "Todos os arquivos", zh: "所有文件"));
    let filter: Vec<u16> = format!("{subs}\0*.srt;*.ass;*.ssa\0{all}\0*.*\0\0").encode_utf16().collect();
    let mut file = vec![0u16; 4096];
    // SAFETY: the structure and its buffers live for the call; the dialog is modal over our window.
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = owner as _;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrFile = file.as_mut_ptr();
        o.nMaxFile = file.len() as u32;
        o.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut o) == 0 {
            return None;
        }
    }
    let n = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file[..n])))
}

#[cfg(test)]
mod spike {
    use windows::core::PCWSTR;

    use super::*;
    use crate::engine::mf::Startup;

    /// Not a check: what each file sink says to a subtitle stream (spike S4: can a test clip with embedded subtitles be made?). On this
    /// machine every one answers `MF_E_INVALIDMEDIATYPE` (0xC00D3E98) or has no writer, so no test builds such a clip.
    /// `cargo test --release -p videoview which_subtitle_streams -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn which_subtitle_streams_does_a_sink_take() {
        let _mf = Startup::new().unwrap();
        let formats = [("SRT", MFSubtitleFormat_SRT), ("SSA", MFSubtitleFormat_SSA), ("TTML", MFSubtitleFormat_TTML), ("WebVTT", MFSubtitleFormat_WebVTT), ("ATSC", MFSubtitleFormat_ATSC), ("XML", MFSubtitleFormat_XML), ("Custom", MFSubtitleFormat_CustomUserData)];
        for ext in ["mp4", "mkv", "3gp", "ts"] {
            for (name, g) in &formats {
                let path = std::env::temp_dir().join(format!("winrust-vv-sub-spike.{ext}"));
                let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(Some(0)).collect();
                // SAFETY: a sink writer on a temp file, dropped at the end of the pass.
                unsafe {
                    let w = match MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, None) {
                        Ok(w) => w,
                        Err(e) => {
                            eprintln!("{ext} {name}: no writer: {e}");
                            continue;
                        }
                    };
                    let t = MFCreateMediaType().unwrap();
                    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Subtitle).unwrap();
                    t.SetGUID(&MF_MT_SUBTYPE, g).unwrap();
                    eprintln!("{ext} {name}: AddStream {:?}", w.AddStream(&t).map_err(|e| e.code()));
                }
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}
