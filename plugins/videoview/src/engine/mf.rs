//! The Media Foundation engine: `IMFMediaEngineEx` in frame-server mode on a Direct3D device of its own (PLAN 1.3). The engine decodes,
//! plays the sound and keeps the clock; the window never sees a Media Foundation type, only [`Frame`]s: a premultiplied BGRA texture
//! shared with the UI's device (`Canvas::shared_picture`) when the UI is on a hardware adapter, plain pixels when it is not.
//!
//! * The device is made on the UI's adapter (`Config::adapter_luid`), because a shared handle does not cross adapters; without a
//!   luid, or when that adapter cannot be opened, frames are read back to the CPU.
//! * A frame is two steps, both on the UI thread: `frame_due` asks `OnVideoStreamTick` whether the engine has a new picture,
//!   `take_frame` has it scaled into a texture (`TransferVideoFrame`). Two textures take turns, so the one the UI is drawing is never
//!   the one being written.
//! * The engine's notifications arrive on its own threads. They are queued and announced to the window with one post; `events` turns
//!   them into [`Event`]s on the UI thread. Every `open` makes a new engine instance with its own generation, so what the last file's
//!   instance still says is dropped.
//!
//! `selftest` (`videoview --selftest engine <clip> [folder]`) and the tests drive the engine through [`Rig`], with a message-only
//! window to post to, so nothing is shown on the desktop.
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HMODULE, LUID, RECT};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4, IDXGIResource};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Variant::{VT_CLSID, VT_I4, VT_I8, VT_LPWSTR, VT_R8, VT_UI4, VT_UI8};
use windows::core::{BSTR, HRESULT, Interface, implement};
use winrust_ui::gfx::{Gfx, Picture, Surface};

use super::{Caps, Config, Engine, EngineKind, Frame, FrameData, Stats};
use crate::timedtext::InBand;
use crate::types::{ErrorKind, Event, MSG_ENGINE, Pixels, PlayError, Secs, Source};

/// Media Foundation is started for as long as this lives (it counts, so every user of it makes one). Also makes sure the thread has
/// COM: the UI thread already does, and the call is then refused harmlessly; a worker or a test thread gets a multithreaded
/// apartment for the rest of its life.
pub(crate) struct Startup;

impl Startup {
    pub(crate) fn new() -> windows::core::Result<Self> {
        // SAFETY: plain initialisation calls with no pointers.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        }
        Ok(Startup)
    }
}

impl Drop for Startup {
    fn drop(&mut self) {
        // SAFETY: balances the MFStartup of `new`.
        unsafe {
            let _ = MFShutdown();
        }
    }
}

/// The engine's own error, as the player's.
fn failed(what: &str, e: &windows::core::Error) -> PlayError {
    PlayError { kind: classify(0, e.code()), codec: String::new(), code: e.code().0, detail: format!("{what}: {e}") }
}

// ---------------------------------------------------------------------------------------------------------------------
// the notifications

/// What the engine said on its own threads, waiting for the UI thread.
struct Hub {
    queue: Mutex<VecDeque<Raw>>,
    /// A post is on its way: no second one is made until `take` has emptied the queue.
    announced: AtomicBool,
    hwnd: isize,
    msg: u32,
}

/// One notification: the instance's generation, the event and its two parameters.
type Raw = (u64, u32, usize, u32);

impl Hub {
    fn push(&self, raw: Raw) {
        if let Ok(mut q) = self.queue.lock() {
            q.push_back(raw);
        }
        if self.hwnd != 0 && !self.announced.swap(true, Ordering::SeqCst) {
            winrust_ui::window::post(self.hwnd, self.msg, 0, 0);
        }
    }

    fn take(&self) -> Vec<Raw> {
        self.announced.store(false, Ordering::SeqCst);
        self.queue.lock().map(|mut q| q.drain(..).collect()).unwrap_or_default()
    }
}

#[implement(IMFMediaEngineNotify)]
struct Notify {
    hub: Arc<Hub>,
    gen_: u64,
}

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, param1: usize, param2: u32) -> windows::core::Result<()> {
        self.hub.push((self.gen_, event, param1, param2));
        Ok(())
    }
}

/// What the engine says about a file it could not play, as the player's error. The numbers are Media Foundation's: `code` is the
/// engine's coarse class (`MF_MEDIA_ENGINE_ERR`), `hr` the HRESULT behind it.
pub(crate) fn engine_error(code: usize, hr: u32) -> PlayError {
    let kind = classify(code, HRESULT(hr as i32));
    PlayError { kind, codec: String::new(), code: hr as i32, detail: format!("Media Foundation engine error {code}, HRESULT {hr:#010x}") }
}

/// `HRESULT_FROM_WIN32(n)`.
const fn win32(n: u32) -> HRESULT {
    HRESULT((0x8007_0000 | n) as i32)
}

/// The HRESULT of a failure of the internet stack (`ERROR_INTERNET_*`, 12000 + n).
const fn inet(n: u32) -> HRESULT {
    HRESULT((0x8007_0000 | (12000 + n)) as i32)
}

/// A stream's codec has no decoder on this machine. Seen on this build for a stream of a codec nobody has (`mf` tests).
const NO_DECODER: &[HRESULT] = &[MF_E_TOPO_CODEC_NOT_FOUND];

/// The container, or something in it, is not one the engine plays (and protected content, which it will not play either).
const UNSUPPORTED: &[HRESULT] = &[
    MF_E_UNSUPPORTED_BYTESTREAM_TYPE,
    MF_E_UNSUPPORTED_FORMAT,
    MF_E_UNSUPPORTED_SCHEME,
    MF_E_UNSUPPORTED_REPRESENTATION,
    MF_E_INVALIDMEDIATYPE,
    MF_E_NO_MORE_TYPES,
    MF_E_TOPO_CANNOT_CONNECT,
    MF_E_TOPO_UNSUPPORTED,
    MF_E_ASF_UNSUPPORTED_STREAM_TYPE,
    MF_E_MP3_NOTMP3,
    MF_E_MP3_NOTSUPPORTED,
    MF_E_DRM_UNSUPPORTED,
    MF_E_HARDWARE_DRM_UNSUPPORTED,
    MF_E_UNSUPPORTED_CONTENT_PROTECTION_SYSTEM,
    MF_E_TOPO_CANNOT_FIND_DECRYPTOR,
];

/// The file is not where it was.
const NOT_FOUND: &[HRESULT] = &[win32(2), win32(3), win32(15), win32(123)]; // file, path, drive, name

/// The file is damaged or ends early.
const DAMAGED: &[HRESULT] = &[
    MF_E_INVALID_STREAM_DATA,
    MF_E_CANNOT_PARSE_BYTESTREAM,
    MF_E_INVALID_FILE_FORMAT,
    MF_E_INVALID_FORMAT,
    MF_E_ASF_PARSINGINCOMPLETE,
    MF_E_ASF_MISSINGDATA,
    MF_E_ASF_INVALIDDATA,
    MF_E_MP3_BAD_CRC,
    win32(23),   // ERROR_CRC
    win32(38),   // ERROR_HANDLE_EOF
    win32(1392), // ERROR_FILE_CORRUPT
    win32(1393), // ERROR_DISK_CORRUPT
];

/// A share or a link stopped answering.
const NETWORK: &[HRESULT] = &[
    MF_E_NET_CANNOTCONNECT,
    MF_E_NET_CONNECTION_FAILURE,
    MF_E_NET_NOCONNECTION,
    MF_E_NET_TIMEOUT,
    MF_E_NET_PROXY_TIMEOUT,
    MF_E_NET_SERVER_UNAVAILABLE,
    MF_E_NET_READ,
    MF_E_NET_WRITE,
    MF_E_NET_REQUIRE_NETWORK,
    MF_E_NET_RESOURCE_GONE,
    MF_E_NET_UDP_BLOCKED,
    MF_E_NET_PROTOCOL_DISABLED,
    MF_E_NET_CLIENT_CLOSE,
    MF_E_NET_BUSY,
    MF_E_NET_ERROR_FROM_PROXY,
    MF_E_NET_CACHE_NO_DATA,
    win32(53),   // ERROR_BAD_NETPATH
    win32(59),   // ERROR_UNEXP_NET_ERR
    win32(64),   // ERROR_NETNAME_DELETED
    win32(67),   // ERROR_BAD_NET_NAME
    win32(121),  // ERROR_SEM_TIMEOUT
    win32(1201), // ERROR_CONNECTION_UNAVAIL
    win32(1231), // ERROR_NETWORK_UNREACHABLE
    win32(1232), // ERROR_HOST_UNREACHABLE
    inet(2),     // ERROR_INTERNET_TIMEOUT
    inet(7),     // ERROR_INTERNET_NAME_NOT_RESOLVED
    inet(29),    // ERROR_INTERNET_CANNOT_CONNECT
    inet(30),    // ERROR_INTERNET_CONNECTION_ABORTED
    inet(31),    // ERROR_INTERNET_CONNECTION_RESET
];

/// What kind of failure an error is: the HRESULT decides when it is one that is known, otherwise the engine's coarse class
/// (`MF_MEDIA_ENGINE_ERR`: 2 network, 3 decode, 4 source not supported, 5 encrypted), otherwise `Other`. The codec's name is not known
/// here; the model adds it from the probe's facts.
pub(crate) fn classify(code: usize, hr: HRESULT) -> ErrorKind {
    let is = |list: &[HRESULT]| list.contains(&hr);
    if is(NO_DECODER) {
        ErrorKind::NoDecoder
    } else if is(NOT_FOUND) {
        ErrorKind::NotFound
    } else if is(NETWORK) {
        ErrorKind::Network
    } else if is(DAMAGED) {
        ErrorKind::Damaged
    } else if is(UNSUPPORTED) {
        ErrorKind::Unsupported
    } else {
        match code {
            2 => ErrorKind::Network,
            3 => ErrorKind::Damaged,
            4 | 5 => ErrorKind::Unsupported,
            _ => ErrorKind::Other,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the device and the textures

/// A Direct3D 11 device for the engine, with the video decoder's flag: on the adapter with `luid` when it is given and opens, else on
/// any hardware adapter, else WARP. The `bool` says whether it is on the luid (only then can its textures be shared with the UI).
fn make_device(luid: Option<i64>) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext, bool)> {
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
    let (mut dev, mut ctx) = (None, None);
    let mut on_luid = false;
    // SAFETY: device creation with out-params that are locals; the factory and the adapter live through the calls.
    unsafe {
        if let Some(l) = luid
            && let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory4>()
            && let Ok(a) = factory.EnumAdapterByLuid::<IDXGIAdapter>(LUID { LowPart: l as u32, HighPart: (l >> 32) as i32 })
        {
            on_luid = D3D11CreateDevice(&a, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)).is_ok();
        }
        if !on_luid && D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)).is_err() {
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
        }
        let (dev, ctx) = (dev.ok_or_else(windows::core::Error::empty)?, ctx.ok_or_else(windows::core::Error::empty)?);
        // the engine's threads use the device too
        let _ = ctx.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        Ok((dev, ctx, on_luid))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Written by the engine, read by the UI's device.
    Shared,
    /// Written by the engine, copied to a staging texture.
    Target,
    /// Read by the CPU.
    Staging,
}

fn make_texture(dev: &ID3D11Device, w: u32, h: u32, kind: Kind) -> windows::core::Result<ID3D11Texture2D> {
    let (usage, bind, cpu, misc) = match kind {
        Kind::Shared => (D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0, 0, D3D11_RESOURCE_MISC_SHARED.0),
        Kind::Target => (D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0, 0, 0),
        Kind::Staging => (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0, 0),
    };
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: usage,
        BindFlags: bind as u32,
        CPUAccessFlags: cpu as u32,
        MiscFlags: misc as u32,
    };
    let mut tex = None;
    // SAFETY: a texture description that is a local.
    unsafe { dev.CreateTexture2D(&desc, None, Some(&mut tex))? };
    tex.ok_or_else(windows::core::Error::empty)
}

/// A texture the engine writes and the UI's device reads: it and its handle.
struct Slot {
    tex: ID3D11Texture2D,
    w: u32,
    h: u32,
    handle: isize,
}

/// The CPU path: the engine writes `target`, which is copied to `staging` and read.
struct Stage {
    target: ID3D11Texture2D,
    staging: ID3D11Texture2D,
    w: u32,
    h: u32,
}

/// The size a `w` x `h` picture is drawn at to fit `target` (never bigger than itself); `target` 0 means "as it is".
fn fit((w, h): (u32, u32), (tw, th): (u32, u32)) -> (u32, u32) {
    if tw == 0 || th == 0 || (w <= tw && h <= th) || w == 0 || h == 0 {
        return (w, h);
    }
    let k = (f64::from(tw) / f64::from(w)).min(f64::from(th) / f64::from(h));
    (((f64::from(w) * k).round() as u32).max(1), ((f64::from(h) * k).round() as u32).max(1))
}

// ---------------------------------------------------------------------------------------------------------------------
// the engine

pub struct MediaFoundation {
    cfg: Config,
    hub: Arc<Hub>,
    /// The generation of the engine instance in use: what an older one posts is not ours.
    gen_: u64,
    engine: Option<IMFMediaEngineEx>,
    factory: IMFMediaEngineClassFactory,
    manager: IMFDXGIDeviceManager,
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    /// The device is on the UI's adapter, so its textures can be shared.
    shared: bool,
    slots: [Option<Slot>; 2],
    next_slot: usize,
    stage: Option<Stage>,
    // the file
    /// The metadata is known: calls that need the file are made now, not stored.
    opened: bool,
    want_play: bool,
    start: Secs,
    buffering: bool,
    /// The engine has a picture we have not taken yet.
    fresh: bool,
    serial: u64,
    /// What the user set, applied to every new engine instance.
    volume: (u8, bool),
    rate: f32,
    looped: bool,
    /// The audio stream the player picked and the subtitle track, both as their ordinals (among the file's audio streams, among the engine's text tracks):
    /// kept until the metadata is there, and for the tracks to be told again.
    audio_pick: Option<u32>,
    sub_pick: Option<u32>,
    /// The file's subtitle tracks, once its metadata is there (step 3.5).
    text: Option<InBand>,
    /// How long the GPU waits after a transfer took, in total, for the numbers of the self-test.
    gpu_wait: Duration,
    /// The HRESULT of the last transfer that failed (0 when the last one worked), for the self-test.
    transfer_error: std::cell::Cell<i32>,
    /// Last: Media Foundation stays started until everything above is let go.
    _mf: Startup,
}

/// Makes the engine; `Err` where this machine has no Media Foundation, no Direct3D device or no media engine.
pub fn create(cfg: Config) -> Result<Box<dyn Engine>, PlayError> {
    Ok(Box::new(make(cfg)?))
}

fn make(cfg: Config) -> Result<MediaFoundation, PlayError> {
    let mf = Startup::new().map_err(|e| failed("Media Foundation did not start", &e))?;
    let (device, ctx, on_luid) = make_device(cfg.adapter_luid).map_err(|e| failed("no Direct3D device", &e))?;
    // SAFETY: the manager is told about the device it will lend to the engine's threads; the factory is a COM class.
    let (manager, factory) = unsafe {
        let (mut token, mut manager) = (0, None);
        MFCreateDXGIDeviceManager(&mut token, &mut manager).map_err(|e| failed("no DXGI device manager", &e))?;
        let manager: IMFDXGIDeviceManager = manager.ok_or_else(|| failed("no DXGI device manager", &windows::core::Error::empty()))?;
        manager.ResetDevice(&device, token).map_err(|e| failed("the device manager refused the device", &e))?;
        let factory: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| failed("no media engine on this machine", &e))?;
        (manager, factory)
    };
    let hub = Arc::new(Hub { queue: Mutex::new(VecDeque::new()), announced: AtomicBool::new(false), hwnd: cfg.hwnd, msg: cfg.msg });
    Ok(MediaFoundation {
        cfg,
        hub,
        gen_: 0,
        engine: None,
        factory,
        manager,
        device,
        ctx,
        shared: on_luid && cfg.adapter_luid.is_some(),
        slots: [None, None],
        next_slot: 0,
        stage: None,
        opened: false,
        want_play: false,
        start: 0.0,
        buffering: false,
        fresh: false,
        serial: 0,
        audio_pick: None,
        sub_pick: None,
        text: None,
        volume: (100, false),
        rate: 1.0,
        looped: false,
        gpu_wait: Duration::ZERO,
        transfer_error: std::cell::Cell::new(0),
        _mf: mf,
    })
}

/// A number out of a property variant of any of the integer or float kinds.
pub(crate) fn variant_number(pv: &PROPVARIANT) -> Option<u64> {
    // SAFETY: the union member read is the one the variant's type says is set.
    unsafe {
        let a = &pv.Anonymous.Anonymous;
        match a.vt {
            VT_UI8 => Some(a.Anonymous.uhVal),
            VT_I8 => Some(a.Anonymous.hVal as u64),
            VT_UI4 => Some(u64::from(a.Anonymous.ulVal)),
            VT_I4 => Some(a.Anonymous.lVal as u64),
            VT_R8 => Some(a.Anonymous.dblVal as u64),
            _ => None,
        }
    }
}

/// A string out of a property variant (and the variant cleared), `None` for any other kind.
pub(crate) fn variant_text(mut pv: PROPVARIANT) -> Option<String> {
    // SAFETY: the string member is read only when the type says it is set; the variant owns it until it is cleared.
    unsafe {
        let a = &pv.Anonymous.Anonymous;
        let s = (a.vt == VT_LPWSTR && !a.Anonymous.pwszVal.is_null()).then(|| a.Anonymous.pwszVal.to_string().unwrap_or_default());
        let _ = PropVariantClear(&mut pv);
        s
    }
}

impl MediaFoundation {
    /// A new engine instance in frame-server mode (no window, no visual): it renders only when asked to.
    fn new_engine(&mut self) -> windows::core::Result<IMFMediaEngineEx> {
        self.gen_ += 1;
        // SAFETY: attributes made here and handed to the factory, which keeps what it needs.
        unsafe {
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 3)?;
            let attrs = attrs.ok_or_else(windows::core::Error::empty)?;
            let notify: IMFMediaEngineNotify = Notify { hub: self.hub.clone(), gen_: self.gen_ }.into();
            attrs.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            attrs.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &self.manager)?;
            attrs.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            self.factory.CreateInstance(0, &attrs)?.cast()
        }
    }

    /// The size the picture is shown at, in pixels: the stream's own, widened or narrowed to the display aspect (a stream with
    /// non-square pixels).
    pub(crate) fn display_size(&self) -> Option<(u32, u32)> {
        let e = self.engine.as_ref()?;
        let (mut w, mut h, mut ax, mut ay) = (0u32, 0u32, 0u32, 0u32);
        // SAFETY: out-params that are locals.
        unsafe {
            e.GetNativeVideoSize(Some(&mut w), Some(&mut h)).ok()?;
            if w == 0 || h == 0 {
                return None;
            }
            if e.GetVideoAspectRatio(Some(&mut ax), Some(&mut ay)).is_ok() && ax > 0 && ay > 0 {
                let dw = (u64::from(h) * u64::from(ax) / u64::from(ay)) as u32;
                if dw > 0 && dw.abs_diff(w) > 1 {
                    w = dw;
                }
            }
        }
        Some((w, h))
    }

    /// Whether the engine says it can play at `rate` (the numbers of the self-test, and of S3).
    pub(crate) fn rate_supported(&self, rate: f64) -> Option<bool> {
        // SAFETY: a plain query.
        self.engine.as_ref().map(|e| unsafe { e.IsPlaybackRateSupported(rate).as_bool() })
    }

    /// The engine's own count of a statistic, 0 when it has none.
    fn statistic(&self, id: MF_MEDIA_ENGINE_STATISTIC) -> u64 {
        // SAFETY: a plain query.
        self.engine.as_ref().and_then(|e| unsafe { e.GetStatistics(id).ok() }).and_then(|pv| variant_number(&pv)).unwrap_or(0)
    }

    /// Has the engine draw its current frame into `tex` (`w` x `h`), scaled; false when it has none.
    fn transfer(&self, tex: &ID3D11Texture2D, w: u32, h: u32) -> bool {
        let Some(e) = self.engine.as_ref() else { return false };
        let dst = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        let black = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
        // SAFETY: the texture is a render target of the engine's own device; the rectangle and the colour are locals.
        let r = unsafe { e.TransferVideoFrame(tex, None, &dst, Some(&black)) };
        self.transfer_error.set(r.as_ref().err().map_or(0, |e| e.code().0));
        r.is_ok()
    }

    /// Waits until the GPU has finished what was queued on the device (a shared texture is read by another device, with no lock
    /// between the two), and says how long it took.
    fn gpu_idle(&mut self) {
        let started = Instant::now();
        // SAFETY: an event query on our own device, polled with the raw vtable because `GetData` answers S_FALSE while the work is
        // still running and the bindings fold that into success (the same as `gfx::gpu_wait`).
        unsafe {
            let mut q: Option<ID3D11Query> = None;
            if self.device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut q)).is_ok()
                && let Some(q) = q
            {
                self.ctx.End(&q);
                self.ctx.Flush();
                while (Interface::vtable(&self.ctx).GetData)(Interface::as_raw(&self.ctx), Interface::as_raw(&q), std::ptr::null_mut(), 0, 0).0 != 0 && started.elapsed() < Duration::from_millis(100) {
                    std::hint::spin_loop();
                }
            }
        }
        self.gpu_wait += started.elapsed();
    }

    /// The engine's current frame at `w` x `h` as pixels (opaque, premultiplied BGRA).
    fn read_back(&mut self, w: u32, h: u32) -> Option<Pixels> {
        if self.stage.as_ref().is_none_or(|s| (s.w, s.h) != (w, h)) {
            let target = make_texture(&self.device, w, h, Kind::Target).ok()?;
            let staging = make_texture(&self.device, w, h, Kind::Staging).ok()?;
            self.stage = Some(Stage { target, staging, w, h });
        }
        let st = self.stage.as_ref()?;
        if !self.transfer(&st.target, w, h) {
            return None;
        }
        let mut bgra = Vec::with_capacity(w as usize * h as usize);
        // SAFETY: the staging texture is mapped for reading and every row read lies inside it; it is unmapped before the end.
        unsafe {
            self.ctx.CopyResource(&st.staging, &st.target);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&st.staging, 0, D3D11_MAP_READ, 0, Some(&mut m)).ok()?;
            for y in 0..h as usize {
                let row = (m.pData as *const u8).add(y * m.RowPitch as usize).cast::<u32>();
                bgra.extend(std::slice::from_raw_parts(row, w as usize).iter().map(|p| p | 0xFF00_0000));
            }
            self.ctx.Unmap(&st.staging, 0);
        }
        Some(Pixels { w, h, bgra })
    }

    /// One engine notification as the player's events, with what the engine does at that moment (a file that has just loaded
    /// is moved to its start and played if it was asked to).
    fn translate(&mut self, ev: u32, p1: usize, p2: u32, out: &mut Vec<Event>) {
        let Some(e) = self.engine.clone() else { return };
        // SAFETY: plain calls on the engine instance of this generation.
        unsafe {
            let now = e.GetCurrentTime();
            match MF_MEDIA_ENGINE_EVENT(ev as i32) {
                MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => {
                    self.opened = true;
                    self.text = InBand::new(&e);
                    if let (Some(t), Some(k)) = (self.text.as_mut(), self.sub_pick) {
                        t.select(Some(k));
                    }
                    self.apply_audio();
                    let d = e.GetDuration();
                    out.push(Event::Opened { duration: if d.is_finite() && d > 0.0 { d } else { 0.0 } });
                    if self.start > 0.0 {
                        let _ = e.SetCurrentTime(self.start);
                    }
                    if self.want_play {
                        let _ = e.Play();
                    }
                }
                MF_MEDIA_ENGINE_EVENT_PLAYING => {
                    if std::mem::take(&mut self.buffering) {
                        out.push(Event::Buffering(false));
                    }
                    out.push(Event::Playing(true));
                }
                MF_MEDIA_ENGINE_EVENT_PAUSE => out.push(Event::Playing(false)),
                MF_MEDIA_ENGINE_EVENT_WAITING | MF_MEDIA_ENGINE_EVENT_BUFFERINGSTARTED => {
                    if !std::mem::replace(&mut self.buffering, true) {
                        out.push(Event::Buffering(true));
                    }
                }
                MF_MEDIA_ENGINE_EVENT_CANPLAY | MF_MEDIA_ENGINE_EVENT_BUFFERINGENDED => {
                    if std::mem::take(&mut self.buffering) {
                        out.push(Event::Buffering(false));
                    }
                }
                MF_MEDIA_ENGINE_EVENT_SEEKED => {
                    self.fresh = true; // the frame the seek landed on, whatever the ticks said while it was seeking
                    out.push(Event::Seeked(now));
                }
                MF_MEDIA_ENGINE_EVENT_TIMEUPDATE | MF_MEDIA_ENGINE_EVENT_FRAMESTEPCOMPLETED => out.push(Event::Position(now)),
                MF_MEDIA_ENGINE_EVENT_ENDED => out.push(Event::Ended),
                TEXT_CUES => out.extend(self.text.iter_mut().flat_map(|t| std::mem::take(&mut t.ready))),
                MF_MEDIA_ENGINE_EVENT_ERROR => out.push(Event::Error(engine_error(p1, p2))),
                _ => {}
            }
        }
    }
}

/// What the engine says when the subtitle tracks have cues for the player (no event of the engine's own has this number).
const TEXT_CUES: MF_MEDIA_ENGINE_EVENT = MF_MEDIA_ENGINE_EVENT(0x7FFF_0001);

/// The major type of one of the engine's streams (`MFMediaType_Audio`, `MFMediaType_Video`, ...).
fn stream_major(e: &IMFMediaEngineEx, i: u32) -> Option<windows::core::GUID> {
    // SAFETY: the variant is read as a class id only when it says it is one, and cleared after.
    unsafe {
        let mut pv = e.GetStreamAttribute(i, &MF_MT_MAJOR_TYPE).ok()?;
        let a = &pv.Anonymous.Anonymous;
        let g = (a.vt == VT_CLSID && !a.Anonymous.puuid.is_null()).then(|| *a.Anonymous.puuid);
        let _ = PropVariantClear(&mut pv);
        g
    }
}

impl MediaFoundation {
    /// Plays the audio stream the player picked (once the file is open): that one is selected and the file's other audio streams are not.
    /// The engine does not number its streams as the source reader does (it puts the picture first), so a stream is named by its place among
    /// the audio streams, which both keep in the file's order.
    fn apply_audio(&self) {
        let (Some(want), Some(e), true) = (self.audio_pick, self.engine.as_ref(), self.opened) else { return };
        // SAFETY: plain calls on the engine instance.
        unsafe {
            let audio: Vec<u32> = (0..e.GetNumberOfStreams().unwrap_or(0)).filter(|&i| stream_major(e, i) == Some(MFMediaType_Audio)).collect();
            let Some(&want) = audio.get(want as usize) else { return };
            for &i in &audio {
                let _ = e.SetStreamSelection(i, i == want);
            }
            let _ = e.ApplyStreamSelections();
        }
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        self.close();
    }
}

impl Engine for MediaFoundation {
    fn kind(&self) -> EngineKind {
        EngineKind::MediaFoundation
    }

    fn caps(&self) -> Caps {
        // What the spike found (PLAN S1, S3, S9): a backward `FrameStep` works on this build (seen on H.264 in mp4; the self-test prints it for
        // any clip), the engine says it plays at 0.25 to 4 times but 0.5 to 2 is what the speed menu offers, and it cannot say whether it
        // decodes on the GPU, so `reports_hardware` stays false.
        Caps { approximate_seek: true, step_back: true, rate: (0.5, 2.0), shared_frames: self.shared, reports_buffered: true, ..Caps::default() }
    }

    fn open(&mut self, src: &Source, start: Secs, play: bool) -> Result<(), PlayError> {
        let Source::File(path) = src else {
            return Err(PlayError { kind: ErrorKind::Unsupported, codec: String::new(), code: 0, detail: "this engine opens files only".into() });
        };
        if !path.exists() {
            return Err(PlayError { kind: ErrorKind::NotFound, codec: String::new(), code: 0, detail: format!("{} is not there", path.display()) });
        }
        self.close();
        let e = self.new_engine().map_err(|e| failed("the media engine could not be made", &e))?;
        // SAFETY: plain calls on the new instance.
        unsafe {
            let _ = e.SetVolume(f64::from(self.volume.0) / 100.0);
            let _ = e.SetMuted(self.volume.1);
            let _ = e.SetLoop(self.looped);
            let _ = e.SetDefaultPlaybackRate(f64::from(self.rate));
            let _ = e.SetPlaybackRate(f64::from(self.rate));
            let _ = e.EnableTimeUpdateTimer(true);
            e.SetSource(&BSTR::from(path.to_string_lossy().as_ref())).map_err(|e| failed("the media engine refused the file", &e))?;
        }
        self.engine = Some(e);
        (self.want_play, self.start) = (play, start.max(0.0));
        Ok(())
    }

    fn close(&mut self) {
        if let Some(e) = self.engine.take() {
            // SAFETY: the instance is let go of for good.
            unsafe {
                let _ = e.Shutdown();
            }
        }
        // what the old instance still says belongs to a generation nobody listens to now
        self.gen_ += 1;
        self.slots = [None, None];
        self.stage = None;
        (self.opened, self.want_play, self.buffering, self.fresh) = (false, false, false, false);
        (self.audio_pick, self.sub_pick, self.text) = (None, None, None);
    }

    fn play(&mut self) {
        self.want_play = true;
        if let (true, Some(e)) = (self.opened, self.engine.as_ref()) {
            // SAFETY: a plain call.
            unsafe {
                let _ = e.Play();
            }
        }
    }

    fn pause(&mut self) {
        self.want_play = false;
        if let Some(e) = self.engine.as_ref() {
            // SAFETY: a plain call.
            unsafe {
                let _ = e.Pause();
            }
        }
    }

    fn seek(&mut self, t: Secs, exact: bool) {
        if !self.opened {
            self.start = t.max(0.0);
            return;
        }
        if let Some(e) = self.engine.as_ref() {
            // what is waiting is from before the seek
            self.fresh = false;
            let mode = if exact { MF_MEDIA_ENGINE_SEEK_MODE_NORMAL } else { MF_MEDIA_ENGINE_SEEK_MODE_APPROXIMATE };
            // SAFETY: a plain call.
            unsafe {
                let _ = e.SetCurrentTimeEx(t.max(0.0), mode);
            }
        }
    }

    fn set_rate(&mut self, rate: f32) {
        self.rate = rate;
        if let Some(e) = self.engine.as_ref() {
            // SAFETY: plain calls.
            unsafe {
                let _ = e.SetDefaultPlaybackRate(f64::from(rate));
                let _ = e.SetPlaybackRate(f64::from(rate));
            }
        }
    }

    fn set_volume(&mut self, percent: u8, muted: bool) {
        self.volume = (percent.min(100), muted);
        if let Some(e) = self.engine.as_ref() {
            // SAFETY: plain calls.
            unsafe {
                let _ = e.SetVolume(f64::from(self.volume.0) / 100.0);
                let _ = e.SetMuted(muted);
            }
        }
    }

    /// `track` is the ordinal of the audio stream among the file's audio streams (the window maps the probe's stream indexes to it).
    fn select_audio(&mut self, track: u32) {
        self.audio_pick = Some(track);
        self.apply_audio();
    }

    /// `track` is the ordinal of the text track among the engine's (the window maps the probe's subtitle streams to them). The cues come
    /// back as `Event::Cues` with the file's own times: the window applies the delay (`set_sub_delay` stays the trait's no-op).
    fn select_sub(&mut self, track: Option<u32>) {
        self.sub_pick = track;
        if let Some(t) = self.text.as_mut() {
            t.select(track);
        }
    }

    fn set_loop(&mut self, on: bool) {
        self.looped = on;
        if let Some(e) = self.engine.as_ref() {
            // SAFETY: a plain call.
            unsafe {
                let _ = e.SetLoop(on);
            }
        }
    }

    fn position(&self) -> Secs {
        // SAFETY: a plain query.
        self.engine.as_ref().map_or(0.0, |e| unsafe { e.GetCurrentTime() })
    }

    fn events(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        for (gen_, ev, p1, p2) in self.hub.take() {
            if gen_ == self.gen_ {
                self.translate(ev, p1, p2, &mut out);
            }
        }
        out
    }

    fn frame_due(&mut self) -> bool {
        // asked every time, even when a frame is already waiting: the engine moves on (and finishes a seek) only as it is ticked
        let Some(e) = self.engine.as_ref().filter(|_| self.opened) else { return false };
        // the subtitle tracks of the file are looked at on the window's ticks too; what they found is announced like the engine's events
        if let Some(t) = self.text.as_mut()
            && t.poll()
        {
            self.hub.push((self.gen_, TEXT_CUES.0 as u32, 0, 0));
        }
        let base: &IMFMediaEngine = e;
        let mut pts = 0i64;
        // SAFETY: the raw vtable call, because S_OK (a new frame) and S_FALSE (none) both come back as success from the bindings.
        let (hr, seeking) = unsafe { ((Interface::vtable(base).OnVideoStreamTick)(Interface::as_raw(base), &mut pts), e.IsSeeking().as_bool()) };
        // the engine must be asked even while it seeks (it finishes the seek only as it is ticked), but what it shows until then is
        // from before the seek; the frame the seek lands on is announced by `Seeked`
        if hr.0 == 0 && !seeking {
            self.fresh = true;
        }
        self.fresh
    }

    fn take_frame(&mut self, target: (u32, u32)) -> Option<Frame> {
        if !self.frame_due() {
            return None;
        }
        let (w, h) = fit(self.display_size()?, target);
        let data = if self.shared {
            let i = self.next_slot;
            if self.slots[i].as_ref().is_none_or(|s| (s.w, s.h) != (w, h)) {
                let tex = make_texture(&self.device, w, h, Kind::Shared).ok()?;
                // SAFETY: a legacy shared handle belongs to the texture; it needs no closing.
                let handle = unsafe { tex.cast::<IDXGIResource>().ok()?.GetSharedHandle().ok()? };
                self.slots[i] = Some(Slot { tex, w, h, handle: handle.0 as isize });
            }
            let slot = self.slots[i].as_ref()?;
            if !self.transfer(&slot.tex, w, h) {
                return None;
            }
            let handle = slot.handle;
            self.gpu_idle();
            self.next_slot ^= 1;
            FrameData::Shared(handle)
        } else {
            FrameData::Pixels(self.read_back(w, h)?)
        };
        self.fresh = false;
        self.serial += 1;
        Some(Frame { w, h, serial: self.serial, data })
    }

    fn frame_step(&mut self, back: bool) {
        if let Some(e) = self.engine.as_ref() {
            self.want_play = false;
            self.fresh = false;
            // SAFETY: a plain call; the engine pauses by itself.
            unsafe {
                let _ = e.FrameStep(!back);
            }
        }
    }

    fn grab(&mut self) -> Option<Pixels> {
        let (w, h) = self.display_size()?;
        self.read_back(w, h)
    }

    fn grab_scaled(&mut self, target: (u32, u32)) -> Option<Pixels> {
        let (w, h) = fit(self.display_size()?, target);
        self.read_back(w, h)
    }

    fn stats(&self) -> Stats {
        let mut buffered = Vec::new();
        // SAFETY: plain queries on the engine's time range.
        unsafe {
            if let Some(r) = self.engine.as_ref().and_then(|e| e.GetBuffered().ok()) {
                for i in 0..r.GetLength() {
                    if let (Ok(a), Ok(b)) = (r.GetStart(i), r.GetEnd(i)) {
                        buffered.push((a, b));
                    }
                }
            }
        }
        Stats { rendered: self.statistic(MF_MEDIA_ENGINE_STATISTIC_FRAMES_RENDERED), dropped: self.statistic(MF_MEDIA_ENGINE_STATISTIC_FRAMES_DROPPED), hardware: None, buffered }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the rig: what the self-test and the tests drive the engine with

/// A window nobody sees (a message-only window) that the engine posts `MSG_ENGINE` to, and that counts what arrives.
mod hidden {
    use super::*;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if msg == MSG_ENGINE {
            // SAFETY: the counter is the one `create` stored, freed only after the window is destroyed.
            let n = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const AtomicU32;
            if !n.is_null() {
                unsafe { (*n).fetch_add(1, Ordering::Relaxed) };
            }
            return LRESULT(0);
        }
        // SAFETY: the default handling of a message this procedure does not know.
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    pub(super) fn create() -> isize {
        // SAFETY: a class of our own, a window under HWND_MESSAGE (never shown, not on the desktop) and the counter its procedure uses.
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(wndproc), lpszClassName: w!("WinRustVideoEngineRig"), ..Default::default() };
            RegisterClassW(&class); // refused when an earlier rig of this process made it, which is fine
            let Ok(hwnd) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("WinRustVideoEngineRig"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) else { return 0 };
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(AtomicU32::new(0))) as isize);
            hwnd.0 as isize
        }
    }

    pub(super) fn posts(hwnd: isize) -> u32 {
        // SAFETY: reads the counter `create` stored.
        let n = unsafe { GetWindowLongPtrW(HWND(hwnd as *mut _), GWLP_USERDATA) } as *const AtomicU32;
        if n.is_null() { 0 } else { unsafe { (*n).load(Ordering::Relaxed) } }
    }

    pub(super) fn pump() {
        let mut msg = MSG::default();
        // SAFETY: the usual loop of this thread's windows.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    pub(super) fn destroy(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        // SAFETY: our own window; the counter is freed once nothing can reach it.
        unsafe {
            let n = GetWindowLongPtrW(HWND(hwnd as *mut _), GWLP_USERDATA) as *mut AtomicU32;
            let _ = DestroyWindow(HWND(hwnd as *mut _));
            if !n.is_null() {
                drop(Box::from_raw(n));
            }
        }
    }
}

/// An engine with a window to post to, and what it said.
pub(crate) struct Rig {
    pub eng: MediaFoundation,
    hwnd: isize,
    /// Every event so far, with when it was taken.
    pub log: Vec<(Instant, Event)>,
}

impl Rig {
    /// `Err` where the machine cannot make the engine; a test then skips.
    pub(crate) fn new(luid: Option<i64>) -> Result<Rig, PlayError> {
        // SAFETY: COM for the UI's pictures on this thread, as the real window thread has it.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let hwnd = hidden::create();
        let eng = make(Config { hwnd, msg: MSG_ENGINE, adapter_luid: luid })?;
        Ok(Rig { eng, hwnd, log: Vec::new() })
    }

    /// How many posts reached the window.
    pub(crate) fn posts(&self) -> u32 {
        hidden::posts(self.hwnd)
    }

    /// Delivers the window's messages and takes the engine's events.
    pub(crate) fn poll(&mut self) {
        hidden::pump();
        // what the player's tick thread does: the engine in frame-server mode moves on only as it is asked whether a frame is due
        self.eng.frame_due();
        for e in self.eng.events() {
            self.log.push((Instant::now(), e));
        }
    }

    /// Polls until `done` or `ms` have passed.
    pub(crate) fn wait(&mut self, ms: u64, mut done: impl FnMut(&mut Rig) -> bool) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            self.poll();
            if done(self) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Waits for an event of the log after index `from` that `pred` likes; its index.
    pub(crate) fn wait_event(&mut self, ms: u64, from: usize, pred: impl Fn(&Event) -> bool) -> Option<usize> {
        let mut at = None;
        self.wait(ms, |r| {
            at = r.log.iter().enumerate().skip(from).find(|(_, (_, e))| pred(e)).map(|(i, _)| i);
            at.is_some()
        });
        at
    }

    /// Waits for the next new frame.
    pub(crate) fn next_frame(&mut self, target: (u32, u32), ms: u64) -> Option<Frame> {
        let mut got = None;
        self.wait(ms, |r| {
            got = r.eng.take_frame(target);
            got.is_some()
        });
        got
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.eng.close();
        hidden::destroy(self.hwnd);
    }
}

/// Frames as the UI would draw them: shared textures through `Canvas::shared_picture` on the UI's own device, kept per texture.
pub(crate) struct Show {
    gfx: Gfx,
    surf: Surface,
    pics: HashMap<(isize, u32, u32), Picture>,
}

impl Show {
    pub(crate) fn new() -> Option<Show> {
        // SAFETY: COM for WIC on this thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        Some(Show { gfx: Gfx::new(1.0).ok()?, surf: Surface::new(), pics: HashMap::new() })
    }

    /// The UI's adapter, so the engine's device goes on it; `None` on a software renderer.
    pub(crate) fn luid(&self) -> Option<i64> {
        winrust_ui::gfx::adapter_luid()
    }

    /// What the UI draws for this frame, as pixels.
    pub(crate) fn pixels(&mut self, f: &Frame) -> Option<Pixels> {
        match &f.data {
            FrameData::Pixels(p) => Some(p.clone()),
            FrameData::Shared(handle) => {
                let Show { gfx, surf, pics } = self;
                let key = (*handle, f.w, f.h);
                gfx.paint(surf, f.w as i32, f.h as i32, |c| {
                    if !pics.contains_key(&key)
                        && let Some(p) = c.shared_picture(key.0, f.w, f.h)
                    {
                        pics.insert(key, p);
                    }
                    if let Some(p) = pics.get(&key) {
                        c.picture(p, 0.0, 0.0);
                    }
                })
                .ok()?;
                pics.contains_key(&key).then(|| Pixels { w: f.w, h: f.h, bgra: surf.pixels().to_vec() })
            }
        }
    }

    pub(crate) fn save_png(&self, path: &Path, p: &Pixels) -> bool {
        self.gfx.save_png(&path.to_string_lossy(), p.w, p.h, &p.bgra).is_ok()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// `videoview --selftest engine <clip> [folder]`

/// What the self-test says: printed as it goes and kept for the report file (a window-less exe has no console of its own, so the
/// owner may be running it with the output redirected).
struct Report {
    text: String,
}

impl Report {
    fn say(&mut self, line: impl AsRef<str>) {
        println!("{}", line.as_ref());
        self.text.push_str(line.as_ref());
        self.text.push_str("\r\n");
    }
}

/// Opens the clip with the engine on a message-only window, plays it for a short while, seeks, steps, changes the speed, runs to the
/// end, and prints what it saw; pictures go to `folder` as PNGs. Muted: a self-test makes no noise. 0 when nothing went wrong.
pub fn selftest(args: &[String]) -> i32 {
    let Some(clip) = args.first() else {
        eprintln!("videoview --selftest engine <clip> [folder for the pictures]");
        return 2;
    };
    let dir = args.get(1).map_or_else(|| std::env::temp_dir().join("videoview-selftest"), PathBuf::from);
    let _ = std::fs::create_dir_all(&dir);
    let mut rep = Report { text: String::new() };
    let code = run_selftest(&mut rep, Path::new(clip), &dir);
    let _ = std::fs::write(dir.join("engine-report.txt"), &rep.text);
    code
}

fn run_selftest(rep: &mut Report, clip: &Path, dir: &Path) -> i32 {
    let Some(mut show) = Show::new() else {
        rep.say("FAIL no Direct2D on this machine");
        return 1;
    };
    let luid = show.luid();
    rep.say(format!("clip {}  pictures and report in {}", clip.display(), dir.display()));
    rep.say(format!("the UI is on {}", luid.map_or("a software renderer: frames come as pixels".into(), |l| format!("adapter luid {l:#x}: frames are shared textures"))));
    let mut rig = match Rig::new(luid) {
        Ok(r) => r,
        Err(e) => {
            rep.say(format!("FAIL the engine could not be made: {}", e.detail));
            return 1;
        }
    };
    let caps = rig.eng.caps();
    rep.say(format!("caps: shared_frames {}, approximate_seek {}, step_back {}, rate {:?}", caps.shared_frames, caps.approximate_seek, caps.step_back, caps.rate));
    rig.eng.set_volume(0, true);
    let mut bad = 0;
    let png = |rep: &mut Report, show: &mut Show, name: &str, f: &Frame| match show.pixels(f) {
        Some(p) if show.save_png(&dir.join(name), &p) => rep.say(format!("  wrote {name} ({}x{})", p.w, p.h)),
        _ => rep.say(format!("  could not write {name}")),
    };

    // opening, and the first picture
    let t0 = Instant::now();
    if let Err(e) = rig.eng.open(&Source::File(clip.to_path_buf()), 0.0, false) {
        rep.say(format!("FAIL open: {}", e.detail));
        return 1;
    }
    let opened = rig.wait_event(15_000, 0, |e| matches!(e, Event::Opened { .. } | Event::Error(_)));
    let duration = match opened.map(|i| rig.log[i].1.clone()) {
        Some(Event::Opened { duration }) => duration,
        Some(Event::Error(e)) => {
            rep.say(format!("FAIL the engine says: {:?} {}", e.kind, e.detail));
            return 1;
        }
        _ => {
            rep.say("FAIL no Opened event in 15 s");
            return 1;
        }
    };
    rep.say(format!("opened after {} ms; duration {duration:.3} s; native size {:?}", t0.elapsed().as_millis(), rig.eng.display_size()));
    let Some(first) = rig.next_frame((1920, 1080), 10_000) else {
        rep.say("FAIL no first frame in 10 s");
        return 1;
    };
    rep.say(format!("first frame after {} ms: {}x{}, {}", t0.elapsed().as_millis(), first.w, first.h, if matches!(first.data, FrameData::Shared(_)) { "shared texture" } else { "pixels" }));
    png(rep, &mut show, "first.png", &first);

    // playing
    let stats0 = rig.eng.stats();
    let (p0, started) = (rig.eng.position(), Instant::now());
    rig.eng.play();
    let (mut taken, mut last, mut gaps) = (0u32, None::<Frame>, 0u32);
    let mut prev = Instant::now();
    while started.elapsed() < Duration::from_millis(2000) {
        rig.poll();
        if let Some(f) = rig.eng.take_frame((1920, 1080)) {
            taken += 1;
            if prev.elapsed() > Duration::from_millis(80) {
                gaps += 1;
            }
            prev = Instant::now();
            last = Some(f);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let (p1, took) = (rig.eng.position(), started.elapsed());
    let stats1 = rig.eng.stats();
    rep.say(format!("played {:.2} s of wall time: position {p0:.3} -> {p1:.3}; {taken} frames taken ({:.1} a second), {gaps} gaps over 80 ms", took.as_secs_f64(), f64::from(taken) / took.as_secs_f64()));
    rep.say(format!("engine statistics: rendered {} -> {}, dropped {} -> {}; GPU waits after transfers {} ms in all", stats0.rendered, stats1.rendered, stats0.dropped, stats1.dropped, rig.eng.gpu_wait.as_millis()));
    if p1 - p0 < 1.0 {
        rep.say("FAIL the clock did not run");
        bad += 1;
    }
    if let Some(f) = &last {
        png(rep, &mut show, "playing.png", f);
    }
    match rig.eng.grab() {
        Some(g) => {
            rep.say(format!("grab: {}x{}", g.w, g.h));
            let name = "grab.png";
            if show.save_png(&dir.join(name), &g) {
                rep.say(format!("  wrote {name}"));
            }
        }
        None => rep.say("grab: nothing"),
    }
    rig.eng.pause();
    rig.wait(500, |_| false);

    // seeking
    for (i, (frac, exact)) in [(0.5, true), (0.25, false), (0.75, true), (0.1, false)].into_iter().enumerate() {
        let want = duration * frac;
        let from = rig.log.len();
        let t = Instant::now();
        rig.eng.seek(want, exact);
        let seeked = rig.wait_event(10_000, from, |e| matches!(e, Event::Seeked(_))).map(|_| t.elapsed());
        let frame = rig.next_frame((1920, 1080), 5_000);
        let shown = frame.is_some().then(|| t.elapsed());
        rep.say(format!(
            "seek {} to {want:.2} s: Seeked after {:?} ms, new frame after {:?} ms, position then {:.3} s",
            if exact { "exact" } else { "approximate" },
            seeked.map(|d| d.as_millis()),
            shown.map(|d| d.as_millis()),
            rig.eng.position()
        ));
        if seeked.is_none() || frame.is_none() {
            rep.say("FAIL no Seeked event or no frame after it");
            let seen: Vec<String> = rig.log[from..].iter().map(|(at, e)| format!("{} ms {e:?}", at.duration_since(t).as_millis())).collect();
            rep.say(format!("  events since the seek: {}; last transfer error {:#x}", seen.join("; "), rig.eng.transfer_error.get()));
            bad += 1;
        }
        if let Some(f) = frame {
            png(rep, &mut show, &format!("seek{i}.png"), &f);
        }
    }

    // frame stepping
    rig.eng.seek(duration * 0.3, true);
    rig.wait(1500, |_| false);
    let _ = rig.next_frame((0, 0), 1000);
    let p = rig.eng.position();
    let mut stepped = Vec::new();
    for back in [false, false, true, true] {
        let from = rig.log.len();
        rig.eng.frame_step(back);
        rig.wait_event(2000, from, |e| matches!(e, Event::Position(_)));
        let fr = rig.next_frame((0, 0), 1000).is_some();
        stepped.push((if back { "back" } else { "forward" }, rig.eng.position(), fr));
    }
    rep.say(format!("frame step from {p:.3} s: {}", stepped.iter().map(|(d, t, f)| format!("{d} -> {t:.3} s (new frame {f})")).collect::<Vec<_>>().join(", ")));

    // speed
    let supported: Vec<String> = [0.25, 0.5, 0.75, 1.5, 2.0, 3.0, 4.0].iter().map(|&r| format!("{r}x {}", rig.eng.rate_supported(r).map_or("?", |s| if s { "yes" } else { "no" }))).collect();
    rep.say(format!("playback rates the engine says it supports: {}", supported.join(", ")));
    for rate in [2.0f32, 0.5] {
        rig.eng.pause();
        rig.eng.seek(duration * 0.1, true);
        rig.wait(300, |_| false);
        rig.eng.set_rate(rate);
        rig.eng.play();
        rig.wait(300, |_| false);
        let (a, t) = (rig.eng.position(), Instant::now());
        rig.wait(600, |_| false);
        let moved = rig.eng.position() - a;
        rep.say(format!("speed {rate}: the position moved {moved:.3} s in {:.3} s of wall time (ratio {:.2})", t.elapsed().as_secs_f64(), moved / t.elapsed().as_secs_f64()));
    }
    rig.eng.set_rate(1.0);

    // the end
    rig.eng.pause();
    rig.eng.seek((duration - 1.0).max(0.0), true);
    rig.wait(600, |_| false);
    let from = rig.log.len();
    let t = Instant::now();
    rig.eng.play();
    match rig.wait_event(8000, from, |e| matches!(e, Event::Ended)) {
        Some(_) => rep.say(format!("Ended arrived {} ms after play from 1 s before the end; position {:.3} s", t.elapsed().as_millis(), rig.eng.position())),
        None => {
            rep.say("FAIL no Ended event");
            bad += 1;
        }
    }
    let errors: Vec<&Event> = rig.log.iter().map(|(_, e)| e).filter(|e| matches!(e, Event::Error(_))).collect();
    rep.say(format!("events {} in all, {} errors {errors:?}; {} posts reached the window", rig.log.len(), errors.len(), rig.posts()));
    bad += errors.len() as i32;
    rig.eng.close();
    rep.say(if bad == 0 { "engine self-test: all good".into() } else { format!("engine self-test: {bad} things wrong") });
    i32::from(bad != 0)
}

// ---------------------------------------------------------------------------------------------------------------------
// a clip the tests make themselves

/// A small H.264 clip made with the sink writer: four colours one second each at 25 frames a second, and in each picture the number of
/// the frame as eight black and white cells along the bottom, so a test can tell which frame it got. For the engine and the probe.
#[cfg(test)]
pub(crate) mod synth {
    use super::*;
    use std::sync::atomic::AtomicU32;

    pub const W: u32 = 160;
    pub const H: u32 = 96;
    pub const FPS: u32 = 25;
    pub const FRAMES: u32 = 100;
    /// The colour of each second, as r, g, b.
    pub const COLOURS: [[u8; 3]; 4] = [[230, 40, 40], [40, 200, 60], [50, 80, 230], [240, 220, 40]];

    pub fn colour_of(frame: u32) -> [u8; 3] {
        COLOURS[(frame / FPS).min(3) as usize]
    }

    /// The clip's file, deleted when this is dropped.
    pub struct Clip {
        pub path: PathBuf,
    }

    impl Drop for Clip {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    fn pair(a: u32, b: u32) -> u64 {
        (u64::from(a) << 32) | u64::from(b)
    }

    fn picture(n: u32) -> Vec<u8> {
        let [r, g, b] = colour_of(n);
        let mut px = vec![0u8; (W * H * 4) as usize];
        for y in 0..H {
            for x in 0..W {
                // the last 16 rows hold the number, most significant bit first
                let bit = (y >= H - 16).then(|| (n >> (7 - x / (W / 8))) & 1);
                let [pb, pg, pr] = match bit {
                    Some(1) => [255, 255, 255],
                    Some(_) => [0, 0, 0],
                    None => [b, g, r],
                };
                let at = ((y * W + x) * 4) as usize;
                px[at..at + 4].copy_from_slice(&[pb, pg, pr, 255]);
            }
        }
        px
    }

    /// The clip, or `None` where this machine has no H.264 (or AAC) encoder: a test then skips. A failure after the encoder was
    /// accepted is not a missing encoder, and panics.
    pub fn make(audio: bool) -> Option<Clip> {
        make_with(usize::from(audio))
    }

    /// The same with `audio` sound tracks (a tone each: 440 Hz, 880 Hz, ...), `None` as above.
    pub fn make_with(audio: usize) -> Option<Clip> {
        static N: AtomicU32 = AtomicU32::new(0);
        let _mf = Startup::new().ok()?;
        let path = std::env::temp_dir().join(format!("winrust-vv-synth-{}-{}.mp4", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let clip = Clip { path };
        let wide: Vec<u16> = clip.path.to_string_lossy().encode_utf16().chain(Some(0)).collect();
        // SAFETY: a sink writer on a file of ours, fed memory buffers that are copied into the samples.
        unsafe {
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 2).ok()?;
            let attrs = attrs?;
            attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1).ok()?;
            let writer = MFCreateSinkWriterFromURL(windows::core::PCWSTR(wide.as_ptr()), None, &attrs).ok()?;
            let out = MFCreateMediaType().ok()?;
            out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).ok()?;
            out.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).ok()?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, 1_000_000).ok()?;
            out.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).ok()?;
            out.SetUINT64(&MF_MT_FRAME_SIZE, pair(W, H)).ok()?;
            out.SetUINT64(&MF_MT_FRAME_RATE, pair(FPS, 1)).ok()?;
            out.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1)).ok()?;
            out.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, FPS).ok()?; // a key frame a second, so an approximate seek has somewhere to land
            let video = writer.AddStream(&out).ok()?;
            let input = MFCreateMediaType().ok()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).ok()?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).ok()?;
            input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).ok()?;
            input.SetUINT64(&MF_MT_FRAME_SIZE, pair(W, H)).ok()?;
            input.SetUINT64(&MF_MT_FRAME_RATE, pair(FPS, 1)).ok()?;
            input.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1)).ok()?;
            input.SetUINT32(&MF_MT_DEFAULT_STRIDE, W * 4).ok()?; // positive: rows top-down
            writer.SetInputMediaType(video, &input, None).ok()?;
            let mut sound = Vec::new();
            for _ in 0..audio {
                let out = MFCreateMediaType().ok()?;
                out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
                out.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC).ok()?;
                out.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2).ok()?;
                out.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000).ok()?;
                out.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).ok()?;
                out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000).ok()?;
                let stream = writer.AddStream(&out).ok()?;
                let input = MFCreateMediaType().ok()?;
                input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
                input.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).ok()?;
                input.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2).ok()?;
                input.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000).ok()?;
                input.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).ok()?;
                input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4).ok()?;
                input.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 192_000).ok()?;
                writer.SetInputMediaType(stream, &input, None).ok()?;
                sound.push(stream);
            }
            writer.BeginWriting().ok()?;
            let sample = |data: &[u8], time: i64, dur: i64| -> IMFSample {
                let buf = MFCreateMemoryBuffer(data.len() as u32).expect("a buffer");
                let (mut p, mut _max) = (std::ptr::null_mut(), 0);
                buf.Lock(&mut p, None, None).expect("lock");
                std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
                buf.Unlock().expect("unlock");
                buf.SetCurrentLength(data.len() as u32).expect("length");
                let s = MFCreateSample().expect("a sample");
                s.AddBuffer(&buf).expect("add");
                s.SetSampleTime(time).expect("time");
                s.SetSampleDuration(dur).expect("duration");
                s
            };
            let step = 10_000_000 / i64::from(FPS);
            for n in 0..FRAMES {
                writer.WriteSample(video, &sample(&picture(n), i64::from(n) * step, step)).expect("a video sample");
                for (k, &a) in sound.iter().enumerate() {
                    let mut pcm = Vec::with_capacity(48_000 / FPS as usize * 4);
                    for i in 0..48_000 / FPS {
                        let v = ((f64::from(n * (48_000 / FPS) + i) * std::f64::consts::TAU * 440.0 * (k + 1) as f64 / 48_000.0).sin() * 3000.0) as i16;
                        pcm.extend_from_slice(&v.to_le_bytes());
                        pcm.extend_from_slice(&v.to_le_bytes());
                    }
                    writer.WriteSample(a, &sample(&pcm, i64::from(n) * step, step)).expect("an audio sample");
                }
            }
            writer.Finalize().expect("the clip is finished");
        }
        Some(clip)
    }

    /// The colour around a point of a picture, r, g, b.
    pub fn colour_at(p: &Pixels, x: u32, y: u32) -> [u8; 3] {
        let (mut sum, mut n) = ([0u32; 3], 0);
        for yy in y.saturating_sub(2)..(y + 3).min(p.h) {
            for xx in x.saturating_sub(2)..(x + 3).min(p.w) {
                let v = p.bgra[(yy * p.w + xx) as usize];
                sum[0] += (v >> 16) & 255;
                sum[1] += (v >> 8) & 255;
                sum[2] += v & 255;
                n += 1;
            }
        }
        [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8]
    }

    /// The frame number burnt into a picture of the clip (at its own size).
    pub fn number_of(p: &Pixels) -> u32 {
        (0..8).fold(0, |acc, k| {
            let [r, g, b] = colour_at(p, (p.w / 8) * k + p.w / 16, p.h - p.h / 12);
            (acc << 1) | u32::from(u32::from(r) + u32::from(g) + u32::from(b) > 380)
        })
    }

    /// Whether two colours are the same to the eye of a lossy codec and two colour matrices.
    pub fn alike(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= 28)
    }
}

/// The tests that play a clip are timed for a machine with a video card and a sound device. GitHub's runner has neither and
/// is several times slower, so they fail there by chance, a different one each run; they skip on it and run on every desk.
#[cfg(test)]
fn on_ci() -> bool {
    let ci = std::env::var_os("CI").is_some();
    if ci {
        eprintln!("skipped: a playback test, not run on the CI machine");
    }
    ci
}

/// Step 3.5: the tracks of a file, on clips the tests make.
#[cfg(test)]
mod tracks {
    use super::synth;
    use super::*;
    use crate::types::SubSource;

    /// The engine's streams as (major type is audio, selected), in the engine's order.
    fn streams(r: &Rig) -> Vec<(bool, bool)> {
        let e = r.eng.engine.as_ref().expect("an engine");
        // SAFETY: plain queries.
        unsafe { (0..e.GetNumberOfStreams().unwrap()).map(|i| (stream_major(e, i) == Some(MFMediaType_Audio), e.GetStreamSelection(i).unwrap().as_bool())).collect() }
    }

    fn open(r: &mut Rig, clip: &synth::Clip, play: bool) {
        let from = r.log.len();
        r.eng.open(&Source::File(clip.path.clone()), 0.0, play).expect("the clip opens");
        r.wait_event(15_000, from, |e| matches!(e, Event::Opened { .. } | Event::Error(_))).expect("an event about the open");
        assert!(matches!(r.log.iter().skip(from).find(|(_, e)| matches!(e, Event::Opened { .. } | Event::Error(_))).map(|(_, e)| e), Some(Event::Opened { .. })));
    }

    fn rig() -> Option<Rig> {
        if super::on_ci() {
            return None;
        }
        match Rig::new(None) {
            Ok(mut r) => {
                r.eng.set_volume(0, true);
                Some(r)
            }
            Err(e) => {
                eprintln!("skipped: no media engine here: {}", e.detail);
                None
            }
        }
    }

    #[test]
    fn the_audio_track_is_switched_before_and_after_the_file_is_open_and_the_clip_goes_on_playing() {
        let Some(clip) = synth::make_with(2) else {
            eprintln!("skipped: this machine has no H.264 or AAC encoder");
            return;
        };
        let Some(mut r) = rig() else { return };
        let (_probe, media) = crate::probe::open(&clip.path).expect("the probe opens the clip");
        if media.audio.len() != 2 {
            eprintln!("skipped: the sink writer made {} audio streams, not two", media.audio.len());
            return;
        }
        open(&mut r, &clip, true);
        let all = streams(&r);
        let audio: Vec<usize> = (0..all.len()).filter(|&i| all[i].0).collect();
        eprintln!("the engine's streams (audio, selected) {all:?}; the probe's audio ids {:?}", media.audio.iter().map(|t| t.id).collect::<Vec<_>>());
        assert_eq!(audio.len(), 2, "two audio streams in the engine too");
        for want in [1u32, 0, 1, 0] {
            r.eng.select_audio(want);
            let now = streams(&r);
            assert!(audio.iter().enumerate().all(|(k, &i)| now[i].1 == (k as u32 == want)), "only audio stream {want} is selected: {now:?}");
            // the clip plays on with the track
            let at = r.eng.position();
            // a slow machine (the CI runner) takes more than one wait to start again after the switch
            for _ in 0..10 {
                r.wait(600, |_| false);
                if r.eng.position() > at + 0.2 {
                    break;
                }
            }
            assert!(r.eng.position() > at + 0.2, "the clip stopped after the switch to {want}: {at} -> {}", r.eng.position());
            assert!(!r.log.iter().any(|(_, e)| matches!(e, Event::Error(_))), "an error after the switch: {:?}", r.log.last());
        }
        // a track that is not there is left alone
        r.eng.select_audio(7);
        assert_eq!(streams(&r).iter().filter(|s| s.0 && s.1).count(), 1, "the audio choice is left alone");        // a pick made before the metadata waits for it, and is gone with the file
        r.eng.close();
        r.eng.select_audio(1);
        open(&mut r, &clip, false);
        assert_eq!(r.eng.audio_pick, None, "a new file starts with its own tracks");
    }

    #[test]
    fn a_file_without_subtitle_tracks_says_nothing_and_a_track_made_through_the_api_gives_its_cues() {
        let Some(clip) = synth::make(true) else {
            eprintln!("skipped: this machine has no H.264 or AAC encoder");
            return;
        };
        let Some(mut r) = rig() else { return };
        r.eng.select_sub(Some(0)); // before the file: waits, and is let go with `open`
        open(&mut r, &clip, false);
        let Some(tt) = r.eng.text.as_ref().map(|t| t.tt.clone()) else {
            eprintln!("skipped: the engine has no timed text interface");
            return;
        };
        r.eng.select_sub(Some(0));
        r.wait(1_500, |_| false);
        assert!(r.log.iter().all(|(_, e)| !matches!(e, Event::Cues { .. } | Event::Error(_))), "a file with no subtitles says nothing: {:?}", r.log);
        // a track made through the API, with the same interface the container's tracks come through
        // SAFETY: plain calls.
        unsafe {
            let track = match tt.AddTrack(windows::core::w!("Test"), windows::core::w!("en"), MF_TIMED_TEXT_TRACK_KIND_SUBTITLES) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("skipped: the engine refuses a track made by the API: {e}");
                    return;
                }
            };
            let list = track.GetCueList().expect("a cue list");
            list.AddTextCue(1.0, 1.5, windows::core::w!("Hello"), None).expect("a cue");
            list.AddTextCue(3.0, 0.5, windows::core::w!("Bye"), None).expect("a cue");
        }
        r.eng.select_sub(Some(0));
        let got = r.wait_event(5_000, 0, |e| matches!(e, Event::Cues { .. }));
        let Some(at) = got else {
            eprintln!("the track made through the API gave no cues: the text tracks listed are {}", r.eng.text.as_ref().map_or(0, |t| t.tracks_len()));
            return;
        };
        let Event::Cues { source, cues } = &r.log[at].1 else { unreachable!() };
        assert_eq!(*source, SubSource::Embedded(0));
        let got: Vec<_> = cues.iter().map(|c| (c.start, c.end, c.text.as_str())).collect();
        assert_eq!(got, vec![(1.0, 2.5, "Hello"), (3.0, 3.5, "Bye")]);
        // the same cues are not said twice
        r.wait(1_200, |_| false);
        assert_eq!(r.log.iter().filter(|(_, e)| matches!(e, Event::Cues { .. })).count(), 1);
    }
}
#[cfg(test)]
mod tests {
    use super::synth::{self, alike, colour_at, colour_of, number_of};
    use super::*;

    /// A rig and a clip, or `None` (with the reason) where the machine has no encoder or no engine: the test then skips.
    fn rig(luid: Option<i64>) -> Option<(Rig, synth::Clip)> {
        if super::on_ci() {
            return None;
        }
        let Some(clip) = synth::make(false) else {
            eprintln!("skipped: this machine has no H.264 encoder");
            return None;
        };
        match Rig::new(luid) {
            Ok(mut r) => {
                r.eng.set_volume(0, true);
                Some((r, clip))
            }
            Err(e) => {
                eprintln!("skipped: no media engine here: {}", e.detail);
                None
            }
        }
    }

    fn open(r: &mut Rig, clip: &synth::Clip, start: Secs, play: bool) -> f64 {
        let from = r.log.len();
        r.eng.open(&Source::File(clip.path.clone()), start, play).expect("the clip opens");
        let at = r.wait_event(15_000, from, |e| matches!(e, Event::Opened { .. } | Event::Error(_))).expect("an event about the open");
        match &r.log[at].1 {
            Event::Opened { duration } => *duration,
            e => panic!("the clip did not open: {e:?}"),
        }
    }

    /// Not a check: `cargo test -p videoview keep_the_synthesised_clip -- --ignored` with `VIDEOVIEW_KEEP_CLIP=<file.mp4>` leaves the clip the tests
    /// make where the self-tests can be pointed at it (`videoview --selftest engine <file.mp4> <folder>`).
    #[test]
    #[ignore]
    fn keep_the_synthesised_clip() {
        let (Some(to), Some(clip)) = (std::env::var_os("VIDEOVIEW_KEEP_CLIP"), synth::make(true)) else { return };
        std::fs::copy(&clip.path, to).expect("the clip is copied");
    }

    /// A copy of `clip` whose video sample entry says `to` where it said `from`: a file that reads as a container with a stream of a codec
    /// nobody has a decoder for (the entry's contents are the same bytes, which is all an absent decoder needs).
    fn recoded(clip: &synth::Clip, from: &[u8; 4], to: &[u8; 4]) -> PathBuf {
        let mut bytes = std::fs::read(&clip.path).unwrap();
        let at = bytes.windows(4).position(|w| w == from).expect("the sample entry");
        bytes[at..at + 4].copy_from_slice(to);
        let path = clip.path.with_extension(format!("{}.mp4", String::from_utf8_lossy(to)));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn engine_errors_are_sorted_by_their_hresult_then_by_the_engines_class() {
        use ErrorKind::*;
        // (the engine's class, the HRESULT, what the card is to say); the first two rows are what this build said for a stream
        // nobody decodes and for a file of a container it does not read (the tests below)
        let table: [(usize, u32, ErrorKind); 24] = [
            (4, 0xC00D_5212, NoDecoder),   // MF_E_TOPO_CODEC_NOT_FOUND
            (4, 0xC00D_36C4, Unsupported), // MF_E_UNSUPPORTED_BYTESTREAM_TYPE
            (3, 0xC00D_5212, NoDecoder),   // the class does not outvote a known HRESULT
            (4, 0xC00D_36B4, Unsupported), // MF_E_INVALIDMEDIATYPE
            (4, 0xC00D_5213, Unsupported), // MF_E_TOPO_CANNOT_CONNECT
            (4, 0xC00D_3700, Unsupported), // MF_E_DRM_UNSUPPORTED
            (0, 0xC00D_36BE, Damaged),     // MF_E_INVALID_FILE_FORMAT
            (0, 0xC00D_36CB, Damaged),     // MF_E_INVALID_STREAM_DATA
            (0, 0xC00D_36F0, Damaged),     // MF_E_CANNOT_PARSE_BYTESTREAM
            (0, 0x8007_0017, Damaged),     // ERROR_CRC
            (0, 0x8007_0002, NotFound),    // ERROR_FILE_NOT_FOUND
            (0, 0x8007_0003, NotFound),    // ERROR_PATH_NOT_FOUND
            (2, 0x8007_0002, NotFound),    // the file is the cause, not the network
            (0, 0xC00D_4278, Network),     // MF_E_NET_TIMEOUT
            (0, 0xC00D_4287, Network),     // MF_E_NET_CANNOTCONNECT
            (0, 0x8007_0035, Network),     // ERROR_BAD_NETPATH
            (0, 0x8007_0040, Network),     // ERROR_NETNAME_DELETED
            (0, 0x8007_2EE2, Network),     // ERROR_INTERNET_TIMEOUT
            (2, 0x8000_4005, Network),     // an HRESULT nobody knows: the engine's class decides
            (3, 0x8000_4005, Damaged),
            (4, 0x8000_4005, Unsupported),
            (5, 0x8000_4005, Unsupported),
            (1, 0x8000_4005, Other),       // aborted
            (0, 0xC00D_36B2, Other),       // MF_E_INVALIDREQUEST
        ];
        for (code, hr, want) in table {
            let e = engine_error(code, hr);
            assert_eq!(e.kind, want, "class {code}, HRESULT {hr:#010x}");
            assert_eq!(e.code, hr as i32);
            assert!(e.codec.is_empty() && e.detail.contains(&format!("{hr:#010x}")), "{e:?}");
        }
        // an error the engine's calls return goes through the same table
        assert_eq!(failed("x", &windows::core::Error::from(MF_E_TOPO_CODEC_NOT_FOUND)).kind, NoDecoder);
        assert_eq!(failed("x", &windows::core::Error::from(HRESULT(0x8007_0002_u32 as i32))).kind, NotFound);
    }

    #[test]
    fn a_stream_nobody_can_decode_ends_in_no_decoder_and_the_probe_names_its_codec() {
        let Some(clip) = synth::make(false) else {
            eprintln!("skipped: this machine has no H.264 encoder");
            return;
        };
        // a file that reads as an mp4 whose video says it is of a codec that has no decoder anywhere
        let path = recoded(&clip, b"avc1", b"zzz1");
        let Ok(mut r) = Rig::new(None) else { return };
        r.eng.open(&Source::File(path.clone()), 0.0, false).unwrap();
        let at = r.wait_event(15_000, 0, |e| matches!(e, Event::Error(_) | Event::Opened { .. }));
        let probed = crate::probe::open(&path).map(|(_, m)| m.video);
        let _ = std::fs::remove_file(&path);
        let Some(Event::Error(err)) = at.map(|i| r.log[i].1.clone()) else { panic!("expected an error event, got {at:?}") };
        assert_eq!((err.kind, err.code), (ErrorKind::NoDecoder, MF_E_TOPO_CODEC_NOT_FOUND.0), "{err:?}");
        let v = probed.expect("the container reads").expect("with a video stream");
        assert_eq!((v.fourcc.as_str(), v.codec.as_str()), ("zzz1", "ZZZ1"), "an unknown codec is shown as its code");
        // the codecs the card knows by name come out of the same stream type
        let path = recoded(&clip, b"avc1", b"mp2v");
        let v = crate::probe::open(&path).map(|(_, m)| m.video);
        let _ = std::fs::remove_file(&path);
        assert_eq!(v.unwrap().unwrap().codec, "MPEG-2");
    }

    #[test]
    fn a_picture_is_fitted_to_its_target_and_never_enlarged() {
        assert_eq!(fit((1920, 1080), (960, 960)), (960, 540));
        assert_eq!(fit((1080, 1920), (960, 960)), (540, 960));
        assert_eq!(fit((160, 96), (1920, 1080)), (160, 96), "a small picture stays small");
        assert_eq!(fit((160, 96), (0, 0)), (160, 96), "no target, as it is");
        assert_eq!(fit((4000, 1), (100, 100)), (100, 1), "never to nothing");
    }

    #[test]
    fn frames_at_known_times_have_the_right_colour_and_the_right_number() {
        let Some((mut r, clip)) = rig(None) else { return };
        let duration = open(&mut r, &clip, 0.0, false);
        assert!((duration - 4.0).abs() < 0.1, "duration {duration}");
        assert_eq!(r.eng.display_size(), Some((synth::W, synth::H)));
        let f = r.next_frame((1920, 1080), 10_000).expect("the first frame, paused");
        assert_eq!((f.w, f.h), (synth::W, synth::H));
        let FrameData::Pixels(p) = &f.data else { panic!("no luid was given, so pixels") };
        assert!(alike(colour_at(p, 80, 30), colour_of(0)), "{:?}", colour_at(p, 80, 30));
        assert!(number_of(p) <= 1, "frame {}", number_of(p));
        for t in [0.52, 1.48, 2.6, 3.88] {
            let from = r.log.len();
            r.eng.seek(t, true);
            r.wait_event(10_000, from, |e| matches!(e, Event::Seeked(_))).expect("Seeked");
            let f = r.next_frame((1920, 1080), 5_000).expect("a frame after the seek");
            let FrameData::Pixels(p) = &f.data else { panic!() };
            let (got, want) = (number_of(p), (t * f64::from(synth::FPS)) as u32);
            eprintln!("seek to {t}: frame {got}, wanted {want}, colour {:?}", colour_at(p, 80, 30));
            assert!(got.abs_diff(want) <= 1, "an exact seek to {t} s gave frame {got}, not {want}");
            assert!(alike(colour_at(p, 80, 30), colour_of(got)), "frame {got} has the colour {:?}", colour_at(p, 80, 30));
            assert!(alike(colour_at(p, 80, 30), colour_of(want)), "the colour of second {}", t as u32);
        }
        // the frame on the screen, as it was shown
        let g = r.eng.grab().expect("a grab");
        assert_eq!((g.w, g.h), (synth::W, synth::H));
        assert!(alike(colour_at(&g, 80, 30), colour_of(number_of(&g))));
    }

    #[test]
    fn a_shared_frame_is_drawn_by_the_ui_device_with_the_same_picture() {
        let Some(mut show) = Show::new() else { return };
        let Some(luid) = show.luid() else {
            eprintln!("skipped: the UI is on a software renderer");
            return;
        };
        let Some((mut r, clip)) = rig(Some(luid)) else { return };
        if !r.eng.caps().shared_frames {
            eprintln!("skipped: the engine's device did not open on the UI's adapter");
            return;
        }
        open(&mut r, &clip, 2.2, false);
        let f = r.next_frame((1920, 1080), 10_000).expect("a frame");
        assert!(matches!(f.data, FrameData::Shared(_)), "a texture, not pixels");
        let p = show.pixels(&f).expect("the UI device draws the texture");
        let grabbed = r.eng.grab().expect("a grab of the same frame");
        let (a, b) = (colour_at(&p, 80, 30), colour_at(&grabbed, 80, 30));
        assert!(alike(a, colour_of(55)) && alike(a, b), "the shared texture shows {a:?}, the grab {b:?}");
        assert_eq!(number_of(&p), number_of(&grabbed), "the same frame");
        assert!(number_of(&p).abs_diff(55) <= 1, "frame {}", number_of(&p));
        // a second frame comes in the other texture and is drawn too
        let from = r.log.len();
        r.eng.seek(0.4, true);
        r.wait_event(10_000, from, |e| matches!(e, Event::Seeked(_))).expect("Seeked");
        let f2 = r.next_frame((1920, 1080), 5_000).expect("a second frame");
        assert_ne!(f.data, f2.data, "the two frames are in two textures");
        let p2 = show.pixels(&f2).expect("drawn");
        assert!(alike(colour_at(&p2, 80, 30), colour_of(10)), "{:?}", colour_at(&p2, 80, 30));
    }

    #[test]
    fn playing_runs_the_clock_and_the_picture_follows_it_to_the_end() {
        let Some((mut r, clip)) = rig(None) else { return };
        open(&mut r, &clip, 2.2, true);
        let (mut last, mut frames, mut n_last) = (r.eng.position(), 0, 0);
        let ended = r.wait(10_000, |r| {
            let pos = r.eng.position();
            assert!(pos >= last - 0.001, "the clock went back from {last} to {pos}");
            last = pos;
            if let Some(f) = r.eng.take_frame((1920, 1080)) {
                let FrameData::Pixels(p) = &f.data else { panic!() };
                let n = number_of(p);
                assert!(n >= n_last, "frames out of order: {n} after {n_last}");
                assert!(alike(colour_at(p, 80, 30), colour_of(n)));
                (n_last, frames) = (n, frames + 1);
            }
            r.log.iter().any(|(_, e)| matches!(e, Event::Ended))
        });
        assert!(ended, "no Ended event; position {last}");
        assert!(frames >= 20, "only {frames} frames of the 45 in the last 1.8 s");
        assert!(n_last >= 90, "the last frame seen was {n_last}");
        assert!(r.log.iter().any(|(_, e)| matches!(e, Event::Playing(true))), "Playing(true) was never said");
        assert!(r.posts() > 0, "nothing was posted to the window");
        assert!(r.posts() as usize <= r.log.len() + 8, "{} posts for {} events", r.posts(), r.log.len());
    }

    #[test]
    fn a_second_open_replaces_the_first_and_the_first_ones_events_are_dropped() {
        let Some((mut r, clip)) = rig(None) else { return };
        open(&mut r, &clip, 0.0, false);
        let from = r.log.len();
        r.eng.open(&Source::File(clip.path.clone()), 3.0, false).expect("opens again");
        let opened = r.wait_event(15_000, from, |e| matches!(e, Event::Opened { .. })).expect("Opened for the second");
        assert!(r.log[from..opened].iter().all(|(_, e)| !matches!(e, Event::Opened { .. })), "the first file's Opened came again");
        let f = r.next_frame((0, 0), 10_000).expect("a frame");
        let FrameData::Pixels(p) = &f.data else { panic!() };
        assert!(number_of(p).abs_diff(75) <= 1, "the second open starts at 3 s, but this is frame {}", number_of(p));
        r.eng.close();
        assert_eq!(r.eng.position(), 0.0);
        assert!(r.eng.take_frame((0, 0)).is_none() && !r.eng.frame_due(), "a closed engine has no frame");
    }

    #[test]
    fn a_missing_file_is_refused_at_once_and_a_file_that_is_no_video_ends_in_an_error_event() {
        let Ok(mut r) = Rig::new(None) else { return };
        let e = r.eng.open(&Source::File(PathBuf::from("Z:\\no\\such\\clip.mp4")), 0.0, true).unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotFound);
        assert!(r.eng.open(&Source::Url("https://example.invalid/a.mp4".into()), 0.0, true).is_err(), "links are not this engine's yet");
        let junk = std::env::temp_dir().join(format!("winrust-vv-junk-{}.mp4", std::process::id()));
        std::fs::write(&junk, vec![0x5Au8; 4096]).unwrap();
        r.eng.open(&Source::File(junk.clone()), 0.0, true).expect("a refusal that is known only later is an event");
        let at = r.wait_event(15_000, 0, |e| matches!(e, Event::Error(_) | Event::Opened { .. }));
        let _ = std::fs::remove_file(&junk);
        let Some(Event::Error(err)) = at.map(|i| r.log[i].1.clone()) else { panic!("expected an error event, got {at:?}") };
        eprintln!("junk file: {err:?}");
        assert!(matches!(err.kind, ErrorKind::Unsupported | ErrorKind::Damaged | ErrorKind::NoDecoder), "{err:?}");
        assert_ne!(err.code, 0);
    }
}
