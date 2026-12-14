//! Steps 0.4 and 3.4. The probe: an `IMFSourceReader` for the facts of a file (`Media`: length, picture size and rate, codec, audio
//! tracks) and for the seek bar's preview frames. It is a reader of its own and never touches the engine that plays the file; the probe
//! thread of step 3.4 owns one `Probe` per open file and posts what it makes to the window with `MSG_PROBE`.
//!
//! The reader is made with video processing on, so a frame comes out as RGB32 whatever the codec; it decodes in software (the preview
//! is small and a keyframe is enough), then the frame is shrunk to the preview's width here.
//!
//! What it does not do yet: chapters, subtitle files beside the video (steps 1.7 and 3.5), and the written-out language and
//! "Track 2" labels of the audio list, which are texts (`t!`) and belong to the view. `videoview --selftest probe <clip> [folder]`
//! prints the facts, the attributes the reader's presentation holds (PLAN S5), and the time of ten previews (S8).
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use windows::Win32::System::Variant::{VT_CLSID, VT_I8};
use windows::core::{GUID, Interface, PCWSTR};

use crate::engine::mf::{Show, Startup, engine_error, variant_number, variant_text};
use crate::types::{ErrorKind, Hdr, Media, Pixels, PlayError, Secs, Track, VideoInfo};

/// A reader on one file, for preview frames. Made by [`open`], together with the file's facts.
pub struct Probe {
    reader: IMFSourceReader,
    /// The video stream's index when its frames can be read as pictures (a codec with no decoder has none).
    video: Option<u32>,
    /// Last: Media Foundation stays started until the reader is let go.
    _mf: Startup,
}

/// One preview frame.
pub struct Thumb {
    /// The time of the frame the reader gave, seconds: the key frame the seek landed on, not the time asked for.
    pub at: Secs,
    pub pixels: Pixels,
    /// How long the seek and the decode took.
    pub took: Duration,
}

fn wide(path: &Path) -> Vec<u16> {
    path.to_string_lossy().encode_utf16().chain(Some(0)).collect()
}

fn failed(what: &str, e: &windows::core::Error) -> PlayError {
    let mut p = engine_error(0, e.code().0 as u32);
    p.detail = format!("{what}: {e}");
    p
}

/// The four-character code of a Media Foundation video subtype, when it is one ("H264", "hvc1"); `None` for a GUID of another kind.
fn fourcc_of(g: &GUID) -> Option<String> {
    // the system's own base, and the one the mp4 source makes for a sample entry it has no name for (seen with "zzz1" and "mp4v"),
    // whose first number holds the four characters the other way round
    let system = g.data2 == 0 && g.data3 == 0x10 && g.data4 == [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71];
    let mp4 = g.data2 == 0x767a && g.data3 == 0x494d && g.data4 == [0xb4, 0x78, 0xf2, 0x9d, 0x25, 0xdc, 0x90, 0x37];
    let (base, b) = (system || mp4, if mp4 { g.data1.to_be_bytes() } else { g.data1.to_le_bytes() });
    (base && b.iter().all(|c| c.is_ascii_graphic() || *c == b' ')).then(|| String::from_utf8_lossy(&b).into_owned())
}

/// The display name of a video codec by its four-character code; an unknown one is shown as its code.
fn video_codec(fourcc: &str) -> String {
    match fourcc.to_ascii_uppercase().as_str() {
        "H264" | "AVC1" | "X264" | "H.264" => "H.264".into(),
        "HEVC" | "HVC1" | "HEV1" | "H265" | "DVH1" | "DVHE" => "HEVC (H.265)".into(),
        "AV01" | "AV1" => "AV1".into(),
        "VP90" | "VP09" => "VP9".into(),
        "VP80" => "VP8".into(),
        "MP4V" | "MP4S" | "M4S2" | "XVID" | "DIVX" | "DX50" | "FMP4" => "MPEG-4".into(),
        "WMV1" => "WMV 7".into(),
        "WMV2" => "WMV 8".into(),
        "WMV3" => "WMV 9".into(),
        "WVC1" | "WMVA" => "VC-1".into(),
        "MPG1" | "MP1V" => "MPEG-1".into(),
        "MPG2" | "MP2V" | "MPEG" => "MPEG-2".into(),
        "MJPG" => "Motion JPEG".into(),
        "IV50" => "Indeo 5".into(),
        "IV41" | "IV40" => "Indeo 4".into(),
        "IV31" | "IV32" => "Indeo 3".into(),
        "" => String::new(),
        other => other.to_string(),
    }
}

/// The display name of an audio subtype: the wave-format tag in its first four bytes, for the few that are not tags a name of their own.
fn audio_codec(g: &GUID) -> String {
    match g.data1 {
        0xa7fb_87af => return "E-AC-3".into(), // MFAudioFormat_Dolby_DDPlus
        0xe06d_802c => return "AC-3".into(),   // MFAudioFormat_Dolby_AC3, the DirectShow guid and not a wave-format tag
        _ => {}
    }
    let base = g.data2 == 0 && g.data3 == 0x10;
    match (base, g.data1) {
        (true, 0x0001) => "PCM".into(),
        (true, 0x0003) => "PCM float".into(),
        (true, 0x0008) => "DTS".into(),
        (true, 0x0055) => "MP3".into(),
        (true, 0x0160..=0x0161) => "WMA".into(),
        (true, 0x0162) => "WMA Pro".into(),
        (true, 0x0163) => "WMA Lossless".into(),
        (true, 0x1600 | 0x1610) => "AAC".into(),
        (true, 0x2000) => "AC-3".into(),
        (true, 0x674f | 0x6771) => "Vorbis".into(),
        (true, 0x704f) => "Opus".into(),
        (true, 0xf1ac) => "FLAC".into(),
        (_, tag) => format!("{tag:#06x}"),
    }
}

/// "2.0", "5.1": the channel layout, with no word in it.
fn layout(channels: u32) -> String {
    match channels {
        6 => "5.1".into(),
        8 => "7.1".into(),
        n => format!("{n}.0"),
    }
}

fn pair(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

/// The video stream's facts from the type the file declares.
fn video_info(t: &IMFMediaType, size: u64, duration: Secs) -> VideoInfo {
    // SAFETY: plain attribute reads on a media type.
    unsafe {
        let sub = t.GetGUID(&MF_MT_SUBTYPE).unwrap_or_default();
        let fourcc = fourcc_of(&sub).unwrap_or_default();
        let (mut w, mut h) = t.GetUINT64(&MF_MT_FRAME_SIZE).map(pair).unwrap_or_default();
        // pixels that are not square are shown widened or narrowed
        if let Ok((n, d)) = t.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).map(pair)
            && n > 0
            && d > 0
            && n != d
        {
            w = (u64::from(w) * u64::from(n) / u64::from(d)) as u32;
        }
        // a phone's video is stored sideways and turned by the container
        if matches!(t.GetUINT32(&MF_MT_VIDEO_ROTATION), Ok(90 | 270)) {
            std::mem::swap(&mut w, &mut h);
        }
        let fps = t.GetUINT64(&MF_MT_FRAME_RATE).map(pair).ok().filter(|&(_, d)| d > 0).map_or(0.0, |(n, d)| n as f32 / d as f32);
        let transfer = t.GetUINT32(&MF_MT_TRANSFER_FUNCTION).unwrap_or(0);
        let hdr = if fourcc.eq_ignore_ascii_case("dvh1") || fourcc.eq_ignore_ascii_case("dvhe") {
            Some(Hdr::DolbyVision)
        } else if transfer == MFVideoTransFunc_2084.0 as u32 {
            Some(Hdr::Hdr10)
        } else if transfer == MFVideoTransFunc_HLG.0 as u32 {
            Some(Hdr::Hlg)
        } else {
            None
        };
        // the depth is not in the type; HDR is 10 bits, and so are the profiles of H.264 and HEVC that are for it
        let profile = t.GetUINT32(&MF_MT_MPEG2_PROFILE).unwrap_or(0);
        let ten = hdr.is_some() || (sub == MFVideoFormat_HEVC && profile == 2) || (sub == MFVideoFormat_H264 && matches!(profile, 110 | 122 | 244));
        let bitrate = if duration > 0.0 { (size as f64 * 8.0 / duration).min(f64::from(u32::MAX)) as u32 } else { 0 };
        VideoInfo { codec: video_codec(&fourcc), fourcc, width: w, height: h, fps, bitrate, bit_depth: if ten { 10 } else { 8 }, hdr }
    }
}

fn audio_track(reader: &IMFSourceReader, stream: u32, t: &IMFMediaType, first: bool) -> Track {
    // SAFETY: plain attribute reads on a media type and on the stream's descriptor.
    unsafe {
        let name = reader.GetPresentationAttribute(stream, &MF_SD_STREAM_NAME).ok().and_then(variant_text).unwrap_or_default();
        let lang = reader.GetPresentationAttribute(stream, &MF_SD_LANGUAGE).ok().and_then(variant_text).unwrap_or_default();
        let codec = audio_codec(&t.GetGUID(&MF_MT_SUBTYPE).unwrap_or_default());
        let (ch, rate) = (t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0), t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(0));
        let mut detail = vec![codec];
        if ch > 0 {
            detail.push(layout(ch));
        }
        if rate > 0 {
            detail.push(format!("{} kHz", f64::from(rate) / 1000.0));
        }
        Track { id: stream, label: name, lang, detail: detail.join(" \u{b7} "), default: first }
    }
}

/// Opens `path`: its facts, and a reader that can make preview frames. `Err` says why the file cannot be read at all (the error card's
/// reason); a file whose picture has no decoder still gets its facts, only `thumbnail` has nothing to say for it.
pub fn open(path: &Path) -> Result<(Probe, Media), PlayError> {
    let meta = std::fs::metadata(path).map_err(|e| PlayError {
        kind: if e.kind() == std::io::ErrorKind::NotFound { ErrorKind::NotFound } else { ErrorKind::Other },
        codec: String::new(),
        code: e.raw_os_error().unwrap_or(0),
        detail: format!("{}: {e}", path.display()),
    })?;
    let mf = Startup::new().map_err(|e| failed("Media Foundation did not start", &e))?;
    let w = wide(path);
    // SAFETY: a reader on a file, attributes made here; every pointer is to a local that outlives the call.
    let reader = unsafe {
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1).map_err(|e| failed("no attributes", &e))?;
        let attrs = attrs.ok_or_else(|| failed("no attributes", &windows::core::Error::empty()))?;
        let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);
        MFCreateSourceReaderFromURL(PCWSTR(w.as_ptr()), &attrs).map_err(|e| failed("the file cannot be read", &e))?
    };
    let mut media = Media {
        path: path.to_path_buf(),
        name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        size: meta.len(),
        modified: meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64),
        network: {
            let p = path.to_string_lossy();
            (p.starts_with(r"\\") && !p.starts_with(r"\\?\") && !p.starts_with(r"\\.\")) || p.starts_with(r"\\?\UNC\")
        },
        ..Media::default()
    };
    // SAFETY: plain queries on the reader.
    unsafe {
        media.duration = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).ok().and_then(|v| variant_number(&v)).map_or(0.0, |hns| hns as f64 / 1e7);
        let mut video = None;
        for i in 0..64u32 {
            let t = match reader.GetNativeMediaType(i, 0) {
                Ok(t) => t,
                Err(e) if e.code() == MF_E_INVALIDSTREAMNUMBER => break,
                Err(_) => continue,
            };
            let major = t.GetGUID(&MF_MT_MAJOR_TYPE).unwrap_or_default();
            if major == MFMediaType_Video && video.is_none() {
                video = Some(i);
                media.video = Some(video_info(&t, media.size, media.duration));
            } else if major == MFMediaType_Audio {
                let first = media.audio.is_empty();
                media.audio.push(audio_track(&reader, i, &t, first));
            } else if major == MFMediaType_Subtitle {
                let (sub, first) = (t.GetGUID(&MF_MT_SUBTYPE).unwrap_or_default(), media.subs.is_empty());
                let mut track = audio_track(&reader, i, &t, first);
                track.detail = fourcc_of(&sub).unwrap_or_default();
                media.subs.push(track);
            }
        }
        // only the picture is read from now on, as RGB32; a refusal means there is no decoder for it
        let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
        let readable = video.filter(|&v| {
            let ok = MFCreateMediaType().is_ok_and(|t| {
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).is_ok()
                    && t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).is_ok()
                    && reader.SetCurrentMediaType(v, None, &t).is_ok()
            });
            ok && reader.SetStreamSelection(v, true).is_ok()
        });
        Ok((Probe { reader, video: readable, _mf: mf }, media))
    }
}

impl Probe {
    /// The frame the reader lands on when it seeks to `t` (a key frame at or before it, as the preview wants), at most `width` pixels
    /// wide. `None` when the file has no picture the reader can decode, or the seek or the decode fails.
    pub fn thumbnail(&mut self, t: Secs, width: u32) -> Option<Thumb> {
        let v = self.video?;
        let started = Instant::now();
        // SAFETY: a seek and reads on our own reader; the sample's buffer is locked for the copy and unlocked after it.
        unsafe {
            let mut pos = PROPVARIANT::default();
            let inner = &mut *pos.Anonymous.Anonymous;
            inner.vt = VT_I8;
            inner.Anonymous.hVal = (t.max(0.0) * 1e7) as i64;
            self.reader.SetCurrentPosition(&GUID::zeroed(), &pos).ok()?;
            // the first reads after a seek may be stream ticks with no sample
            let (mut sample, mut at) = (None, 0i64);
            for _ in 0..64 {
                let (mut flags, mut s) = (0u32, None);
                self.reader.ReadSample(v, 0, None, Some(&mut flags), Some(&mut at), Some(&mut s)).ok()?;
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    return None;
                }
                if s.is_some() {
                    sample = s;
                    break;
                }
            }
            let ty = self.reader.GetCurrentMediaType(v).ok()?;
            let (w, h) = ty.GetUINT64(&MF_MT_FRAME_SIZE).map(pair).ok()?;
            let buf = sample?.ConvertToContiguousBuffer().ok()?;
            let full = read_rgb32(&buf, w, h, ty.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or(0) as i32)?;
            Some(Thumb { at: at as f64 / 1e7, pixels: shrink(&full, width), took: started.elapsed() })
        }
    }
}

/// The picture in a sample's buffer as opaque BGRA, top row first. A buffer that knows its own orientation says it with the pitch;
/// otherwise the stride of the type says it (negative: the rows are bottom-up).
fn read_rgb32(buf: &IMFMediaBuffer, w: u32, h: u32, stride: i32) -> Option<Pixels> {
    let mut bgra = Vec::with_capacity(w as usize * h as usize);
    // SAFETY: the buffer is locked while rows are read; every row read lies inside what the lock reported.
    unsafe {
        if let Ok(b2) = buf.cast::<IMF2DBuffer>() {
            let (mut first, mut pitch) = (std::ptr::null_mut(), 0i32);
            b2.Lock2D(&mut first, &mut pitch).ok()?;
            for y in 0..h as i64 {
                let row = first.offset((y * i64::from(pitch)) as isize).cast::<u32>();
                bgra.extend(std::slice::from_raw_parts(row, w as usize).iter().map(|p| p | 0xFF00_0000));
            }
            let _ = b2.Unlock2D();
        } else {
            let (mut data, mut len) = (std::ptr::null_mut(), 0u32);
            buf.Lock(&mut data, None, Some(&mut len)).ok()?;
            let pitch = if stride == 0 { w as i64 * 4 } else { i64::from(stride) };
            let ok = len as i64 >= pitch.abs() * i64::from(h);
            if ok {
                let top = if pitch < 0 { data.offset(((i64::from(h) - 1) * -pitch) as isize) } else { data };
                for y in 0..i64::from(h) {
                    let row = top.offset((y * pitch) as isize).cast::<u32>();
                    bgra.extend(std::slice::from_raw_parts(row, w as usize).iter().map(|p| p | 0xFF00_0000));
                }
            }
            let _ = buf.Unlock();
            if !ok {
                return None;
            }
        }
    }
    Some(Pixels { w, h, bgra })
}

/// `p` reduced to `width` pixels across (by averaging the pixels that fall into each new one), the same shape; a picture that is
/// already that narrow stays as it is.
fn shrink(p: &Pixels, width: u32) -> Pixels {
    if width == 0 || p.w <= width || p.h == 0 {
        return p.clone();
    }
    let (tw, th) = (width, ((u64::from(p.h) * u64::from(width) + u64::from(p.w) / 2) / u64::from(p.w)).max(1) as u32);
    let mut bgra = Vec::with_capacity(tw as usize * th as usize);
    for y in 0..th {
        let (y0, y1) = (u64::from(y) * u64::from(p.h) / u64::from(th), ((u64::from(y) + 1) * u64::from(p.h) / u64::from(th)).max(u64::from(y) * u64::from(p.h) / u64::from(th) + 1));
        for x in 0..tw {
            let (x0, x1) = (u64::from(x) * u64::from(p.w) / u64::from(tw), ((u64::from(x) + 1) * u64::from(p.w) / u64::from(tw)).max(u64::from(x) * u64::from(p.w) / u64::from(tw) + 1));
            let (mut sum, mut n) = ([0u64; 3], 0u64);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let v = p.bgra[(yy * u64::from(p.w) + xx) as usize];
                    sum[0] += u64::from(v >> 16 & 255);
                    sum[1] += u64::from(v >> 8 & 255);
                    sum[2] += u64::from(v & 255);
                    n += 1;
                }
            }
            bgra.push(0xFF00_0000 | ((sum[0] / n) as u32) << 16 | ((sum[1] / n) as u32) << 8 | (sum[2] / n) as u32);
        }
    }
    Pixels { w: tw, h: th, bgra }
}

// ---------------------------------------------------------------------------------------------------------------------
// `videoview --selftest probe <clip> [folder]`

/// What an attribute is called, when this file knows its name; else its GUID.
fn attr_name(g: &GUID) -> String {
    let names = [
        (MF_PD_DURATION, "MF_PD_DURATION"),
        (MF_PD_MIME_TYPE, "MF_PD_MIME_TYPE"),
        (MF_PD_TOTAL_FILE_SIZE, "MF_PD_TOTAL_FILE_SIZE"),
        (MF_PD_AUDIO_ENCODING_BITRATE, "MF_PD_AUDIO_ENCODING_BITRATE"),
        (MF_PD_VIDEO_ENCODING_BITRATE, "MF_PD_VIDEO_ENCODING_BITRATE"),
        (MF_PD_LAST_MODIFIED_TIME, "MF_PD_LAST_MODIFIED_TIME"),
        (MF_SD_LANGUAGE, "MF_SD_LANGUAGE"),
        (MF_SD_STREAM_NAME, "MF_SD_STREAM_NAME"),
        (MF_MT_MAJOR_TYPE, "MF_MT_MAJOR_TYPE"),
        (MF_MT_SUBTYPE, "MF_MT_SUBTYPE"),
        (MF_MT_FRAME_SIZE, "MF_MT_FRAME_SIZE"),
        (MF_MT_FRAME_RATE, "MF_MT_FRAME_RATE"),
        (MF_MT_AVG_BITRATE, "MF_MT_AVG_BITRATE"),
        (MF_MT_TRANSFER_FUNCTION, "MF_MT_TRANSFER_FUNCTION"),
        (MF_MT_VIDEO_PRIMARIES, "MF_MT_VIDEO_PRIMARIES"),
        (MF_MT_VIDEO_ROTATION, "MF_MT_VIDEO_ROTATION"),
        (MF_MT_MPEG2_PROFILE, "MF_MT_MPEG2_PROFILE"),
        (MF_MT_PIXEL_ASPECT_RATIO, "MF_MT_PIXEL_ASPECT_RATIO"),
        (MF_MT_AUDIO_NUM_CHANNELS, "MF_MT_AUDIO_NUM_CHANNELS"),
        (MF_MT_AUDIO_SAMPLES_PER_SECOND, "MF_MT_AUDIO_SAMPLES_PER_SECOND"),
        (MF_MT_AUDIO_BITS_PER_SAMPLE, "MF_MT_AUDIO_BITS_PER_SAMPLE"),
    ];
    names.iter().find(|(n, _)| n == g).map_or_else(|| format!("{g:?}"), |(_, s)| (*s).to_string())
}

/// A property variant in a few words (and cleared).
fn summary(mut pv: PROPVARIANT) -> String {
    // SAFETY: the union member read is the one the type says is set.
    unsafe {
        let vt = pv.Anonymous.Anonymous.vt;
        if let Some(n) = variant_number(&pv) {
            n.to_string()
        } else if vt == VT_CLSID && !pv.Anonymous.Anonymous.Anonymous.puuid.is_null() {
            let g = *pv.Anonymous.Anonymous.Anonymous.puuid;
            let _ = PropVariantClear(&mut pv);
            fourcc_of(&g).map_or_else(|| format!("{g:?}"), |f| format!("'{f}'"))
        } else {
            // a string, or a kind this dump does not show (a blob, a vector)
            variant_text(pv).unwrap_or_else(|| format!("(type {})", vt.0))
        }
    }
}

fn attribute_lines(a: &IMFAttributes) -> Vec<String> {
    // SAFETY: plain reads of an attribute store.
    unsafe {
        (0..a.GetCount().unwrap_or(0))
            .filter_map(|i| {
                let (mut g, mut pv) = (GUID::zeroed(), PROPVARIANT::default());
                a.GetItemByIndex(i, &mut g, Some(&mut pv)).ok()?;
                Some(format!("{} = {}", attr_name(&g), summary(pv)))
            })
            .collect()
    }
}

/// Opens the clip, prints what the reader knows of it, and makes ten preview frames (a PNG each in `folder`) with the time of each.
pub fn selftest(args: &[String]) -> i32 {
    let Some(clip) = args.first() else {
        eprintln!("videoview --selftest probe <clip> [folder for the pictures]");
        return 2;
    };
    let dir = args.get(1).map_or_else(|| std::env::temp_dir().join("videoview-selftest"), PathBuf::from);
    let _ = std::fs::create_dir_all(&dir);
    let mut text = String::new();
    let mut say = |line: String| {
        println!("{line}");
        text.push_str(&line);
        text.push_str("\r\n");
    };
    let code = run_selftest(&mut say, Path::new(clip), &dir);
    let _ = std::fs::write(dir.join("probe-report.txt"), &text);
    code
}

fn run_selftest(say: &mut dyn FnMut(String), clip: &Path, dir: &Path) -> i32 {
    let started = Instant::now();
    let (mut probe, media) = match open(clip) {
        Ok(p) => p,
        Err(e) => {
            say(format!("FAIL {:?}: {}", e.kind, e.detail));
            return 1;
        }
    };
    say(format!("clip {}  pictures and report in {}", clip.display(), dir.display()));
    say(format!("opened and described in {} ms", started.elapsed().as_millis()));
    say(format!("{media:#?}"));
    // what the reader's presentation holds, for the chapters question (PLAN S5): the presentation's own attributes, then each stream's
    // descriptor and the type it declares
    // SAFETY: the media source is asked of our own reader; its descriptor and the streams' are read and let go.
    unsafe {
        let mut raw = std::ptr::null_mut();
        if probe.reader.GetServiceForStream(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &GUID::zeroed(), &IMFMediaSource::IID, &mut raw).is_ok() {
            let source = IMFMediaSource::from_raw(raw);
            if let Ok(pd) = source.CreatePresentationDescriptor() {
                say("presentation descriptor:".into());
                for l in pd.cast::<IMFAttributes>().map(|a| attribute_lines(&a)).unwrap_or_default() {
                    say(format!("  {l}"));
                }
                for i in 0..pd.GetStreamDescriptorCount().unwrap_or(0) {
                    let (mut selected, mut sd) = (windows::core::BOOL(0), None);
                    if pd.GetStreamDescriptorByIndex(i, &mut selected, &mut sd).is_err() {
                        continue;
                    }
                    let Some(sd) = sd else { continue };
                    say(format!("stream descriptor {i}:"));
                    for l in sd.cast::<IMFAttributes>().map(|a| attribute_lines(&a)).unwrap_or_default() {
                        say(format!("  {l}"));
                    }
                    if let Ok(ty) = sd.GetMediaTypeHandler().and_then(|h| h.GetCurrentMediaType()) {
                        say("  its media type:".into());
                        for l in ty.cast::<IMFAttributes>().map(|a| attribute_lines(&a)).unwrap_or_default() {
                            say(format!("    {l}"));
                        }
                    }
                }
            }
        } else {
            say("the reader would not hand out its media source".into());
        }
    }
    if media.chapters.is_empty() {
        say("chapters: the probe reads none yet (step 1.7); if this file has chapters, look in the attributes above for an item that is a list of them (PLAN S5)".into());
    }
    let mut bad = 0;
    if probe.video.is_none() {
        say(if media.video.is_some() { "no preview frames: the reader cannot decode this picture".into() } else { "no picture in this file".into() });
        return 0;
    }
    let Some(show) = Show::new() else {
        say("FAIL no Direct2D on this machine, so no PNGs".into());
        return 1;
    };
    say("preview frames, 176 px wide, at the middle of ten equal parts of the file, in order:".into());
    let mut times = Vec::new();
    for k in 0..10 {
        let want = media.duration * (f64::from(k) + 0.5) / 10.0;
        match probe.thumbnail(want, 176) {
            Some(t) => {
                let name = format!("thumb-{k}.png");
                let wrote = show.save_png(&dir.join(&name), &t.pixels);
                say(format!("  asked {want:8.2} s: frame of {:8.2} s ({:+.2} s), {}x{}, {} ms{}", t.at, t.at - want, t.pixels.w, t.pixels.h, t.took.as_millis(), if wrote { format!(", {name}") } else { ", PNG not written".into() }));
                times.push(t.took.as_secs_f64() * 1000.0);
            }
            None => {
                say(format!("  asked {want:8.2} s: no frame"));
                bad += 1;
            }
        }
    }
    if !times.is_empty() {
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        let max = times.iter().copied().fold(0.0, f64::max);
        say(format!("preview time: mean {mean:.0} ms, slowest {max:.0} ms over {} frames", times.len()));
    }
    // the same position twice, and two near each other, as dragging the bar does
    for want in [media.duration * 0.5, media.duration * 0.5, media.duration * 0.5 + 1.0, media.duration * 0.5 + 2.0] {
        if let Some(t) = probe.thumbnail(want, 176) {
            say(format!("  again {want:8.2} s: frame of {:8.2} s, {} ms", t.at, t.took.as_millis()));
        }
    }
    say(if bad == 0 { "probe self-test: all good".into() } else { format!("probe self-test: {bad} previews missing") });
    i32::from(bad != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::mf::synth::{self, alike, colour_at, colour_of, number_of};

    fn clip() -> Option<synth::Clip> {
        let c = synth::make(true);
        if c.is_none() {
            eprintln!("skipped: this machine has no H.264 or AAC encoder");
        }
        c
    }

    #[test]
    fn the_synthesised_clip_is_described() {
        let Some(clip) = clip() else { return };
        let (_probe, m) = open(&clip.path).expect("the clip opens");
        assert_eq!(m.path, clip.path);
        assert!(m.name.starts_with("winrust-vv-synth-") && m.name.ends_with(".mp4"), "{}", m.name);
        assert_eq!(m.size, std::fs::metadata(&clip.path).unwrap().len());
        assert!(m.modified > 1_600_000_000, "{}", m.modified);
        assert!((m.duration - 4.0).abs() < 0.1, "duration {}", m.duration);
        let v = m.video.expect("a video stream");
        assert_eq!((v.width, v.height, v.codec.as_str(), v.fourcc.as_str(), v.bit_depth, v.hdr), (synth::W, synth::H, "H.264", "H264", 8, None));
        assert!((v.fps - 25.0).abs() < 0.01, "fps {}", v.fps);
        assert!(v.bitrate > 100_000, "bitrate {}", v.bitrate);
        assert_eq!(m.audio.len(), 1);
        assert!(m.audio[0].detail.starts_with("AAC \u{b7} 2.0 \u{b7} 48 kHz"), "{}", m.audio[0].detail);
        assert!(m.audio[0].default);
        assert!(m.subs.is_empty() && m.sub_files.is_empty() && m.chapters.is_empty() && !m.network);
    }

    #[test]
    fn a_preview_is_the_key_frame_the_seek_lands_on_and_shows_its_colour_and_number() {
        let Some(clip) = clip() else { return };
        let (mut probe, _) = open(&clip.path).expect("the clip opens");
        // the encoder decides where the key frames are (this one's software encoder: at 0 and 3 s, whatever the spacing asked for)
        let keys = key_times(&clip.path);
        eprintln!("key frames at {keys:?}");
        assert!(keys.first().is_some_and(|&k| k == 0.0));
        for t in [0.5, 1.5, 2.5, 3.5, 3.5, 0.2, 3.9, 0.0] {
            let th = probe.thumbnail(t, 80).unwrap_or_else(|| panic!("a preview at {t}"));
            let n = number_of(&th.pixels);
            eprintln!("preview at {t}: frame of {:.3} s, number {n}, colour {:?}, {} ms", th.at, colour_at(&th.pixels, 40, 20), th.took.as_millis());
            assert_eq!((th.pixels.w, th.pixels.h), (80, 48));
            let key = keys.iter().copied().filter(|&k| k <= t + 0.001).fold(0.0, f64::max);
            assert!((th.at - key).abs() < 0.001, "a seek to {t} s lands on the key frame of {key} s, not on the frame of {} s", th.at);
            assert!((f64::from(n) - th.at * 25.0).abs() <= 1.0, "the frame is number {n}, its time is {}", th.at);
            assert!(alike(colour_at(&th.pixels, 40, 20), colour_of(n)), "{:?}", colour_at(&th.pixels, 40, 20));
        }
    }

    /// The times of the key frames of the clip's own (compressed) video stream, read with a plain reader: what a seek can land on.
    fn key_times(path: &Path) -> Vec<f64> {
        let _mf = Startup::new().expect("media foundation");
        let w = wide(path);
        // SAFETY: a reader of our own, read to the end of the stream.
        unsafe {
            let reader = MFCreateSourceReaderFromURL(PCWSTR(w.as_ptr()), None).expect("a reader");
            let mut keys = Vec::new();
            loop {
                let (mut flags, mut s, mut at) = (0u32, None, 0i64);
                reader.ReadSample(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0, None, Some(&mut flags), Some(&mut at), Some(&mut s)).expect("a read");
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    return keys;
                }
                if s.is_some_and(|s| s.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0) {
                    keys.push(at as f64 / 1e7);
                }
            }
        }
    }

    #[test]
    fn a_picture_is_shrunk_by_averaging_and_a_narrow_one_is_left_alone() {
        let p = Pixels { w: 4, h: 2, bgra: vec![0xFF00_0000, 0xFF00_00FF, 0xFFFF_0000, 0xFFFF_FFFF, 0xFF00_0000, 0xFF00_00FF, 0xFFFF_0000, 0xFFFF_FFFF] };
        let s = shrink(&p, 2);
        assert_eq!((s.w, s.h), (2, 1));
        assert_eq!(s.bgra, vec![0xFF00_007F, 0xFFFF_7F7F], "blue and black make half blue; red and white a light red");
        assert_eq!(shrink(&p, 4), p);
        assert_eq!(shrink(&p, 100), p);
        assert_eq!(shrink(&p, 0), p);
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        let none = std::env::temp_dir().join("winrust-vv-no-such-dir").join("clip.mp4");
        assert_eq!(open(&none).err().expect("an error").kind, ErrorKind::NotFound);
        let junk = std::env::temp_dir().join(format!("winrust-vv-probe-junk-{}.mp4", std::process::id()));
        std::fs::write(&junk, vec![0x5Au8; 4096]).unwrap();
        let e = open(&junk).err();
        let _ = std::fs::remove_file(&junk);
        let e = e.expect("a file that is no video is refused");
        eprintln!("junk: {e:?}");
        assert!(matches!(e.kind, ErrorKind::Unsupported | ErrorKind::Damaged | ErrorKind::Other), "{e:?}");
        assert_ne!(e.code, 0);
    }

    #[test]
    fn the_names_of_codecs_are_the_designs() {
        assert_eq!(video_codec("hvc1"), "HEVC (H.265)");
        assert_eq!(video_codec("AV01"), "AV1");
        assert_eq!(video_codec("IV50"), "Indeo 5");
        assert_eq!(video_codec("ZZZZ"), "ZZZZ");
        assert_eq!(audio_codec(&MFAudioFormat_AAC), "AAC");
        assert_eq!(audio_codec(&MFAudioFormat_MP3), "MP3");
        assert_eq!(audio_codec(&MFAudioFormat_Dolby_AC3), "AC-3");
        assert_eq!(audio_codec(&MFAudioFormat_Dolby_DDPlus), "E-AC-3");
        assert_eq!(fourcc_of(&MFVideoFormat_H264).as_deref(), Some("H264"));
        assert_eq!(fourcc_of(&MFAudioFormat_Dolby_AC3), None, "a guid that is not of the four-character-code kind");
        assert_eq!(layout(2), "2.0");
        assert_eq!(layout(6), "5.1");
    }
}
