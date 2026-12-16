//! topbar: status (split out of main.rs; shares its items through `super::*`).
use super::*;

thread_local! {
    static EP_ID: RefCell<String> = const { RefCell::new(String::new()) }; // the device `EP` was made for
}

pub(crate) unsafe fn endpoint() -> Option<IAudioEndpointVolume> {
    EP.with_borrow_mut(|e| {
        if e.is_none() {
            *e = (|| -> windows::core::Result<IAudioEndpointVolume> {
                let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let d = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
                EP_ID.set(crate::audio::id_of(&d).unwrap_or_default());
                d.Activate(CLSCTX_ALL, None)
            })()
            .ok();
        }
        e.clone()
    })
}

/// A playback device came, went or became the default since the volume was last read. Set by the audio service's notification
/// thread, taken by the bar's tick.
static DEVICES_CHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// How many reads since the default output was looked up by hand (the safety net of [`read_volume`]).
static SINCE_LOOKUP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The notifications of Core Audio are lost when the audio service restarts, so the default is looked up by hand once a minute
/// of ticks as well.
const LOOKUP_EVERY: u32 = 60;

thread_local! {
    /// The enumerator the watcher is registered with, kept for as long as the bar runs; `Some(None)` = registering failed (the
    /// default output is then looked up on every read, as before the watcher existed).
    static WATCH: RefCell<Option<Option<(IMMDeviceEnumerator, windows::Win32::Media::Audio::IMMNotificationClient)>>> = const { RefCell::new(None) };
}

#[windows::core::implement(windows::Win32::Media::Audio::IMMNotificationClient)]
struct DeviceWatch;

#[allow(non_snake_case)] // the method names of the COM interface
impl windows::Win32::Media::Audio::IMMNotificationClient_Impl for DeviceWatch_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: windows::Win32::Media::Audio::DEVICE_STATE) -> windows::core::Result<()> {
        DEVICES_CHANGED.store(true, Relaxed);
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        DEVICES_CHANGED.store(true, Relaxed);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        DEVICES_CHANGED.store(true, Relaxed);
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, _: windows::Win32::Media::Audio::EDataFlow, _: windows::Win32::Media::Audio::ERole, _: &PCWSTR) -> windows::core::Result<()> {
        DEVICES_CHANGED.store(true, Relaxed);
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &windows::Win32::Foundation::PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Whether the default output must be looked up on this read: always without notifications, after one, and after `LOOKUP_EVERY`
/// reads (`since` have passed since the last lookup) in case a notification was lost.
fn lookup_due(watching: bool, changed: bool, since: u32) -> bool {
    !watching || changed || since + 1 >= LOOKUP_EVERY
}

/// Whether Windows tells us when the default output changes (registered on first use, on the bar's thread).
unsafe fn watching() -> bool {
    WATCH.with_borrow_mut(|w| {
        w.get_or_insert_with(|| {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let client: windows::Win32::Media::Audio::IMMNotificationClient = DeviceWatch.into();
            en.RegisterEndpointNotificationCallback(&client).ok()?;
            Some((en, client))
        })
        .is_some()
    })
}

pub(crate) unsafe fn read_volume() {
    // The default output can change under a working endpoint (headphones, the sound settings, another app): a device that is
    // still there answers happily for itself, so the default has to be looked at. Asking for it costs ~2 ms of the audio service's
    // and our time, which as a poll once a second was the largest part of the bar's idle CPU: it is looked at when Windows says
    // it changed (and once a minute in case that message was lost); without the notifications, on every read.
    let watch = watching();
    let changed = DEVICES_CHANGED.swap(false, Relaxed);
    let since = SINCE_LOOKUP.fetch_add(1, Relaxed);
    if lookup_due(watch, changed, since) {
        SINCE_LOOKUP.store(0, Relaxed);
        let id = (|| -> Option<String> {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            crate::audio::id_of(&en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?)
        })();
        if id.is_some_and(|id| EP_ID.with_borrow(|c| *c != id)) {
            EP.set(None);
        }
    }
    let v = endpoint().and_then(|e| Some(((e.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as i32, e.GetMute().ok()?.as_bool())));
    if v.is_none() {
        EP.set(None); // device changed: look the endpoint up again next time
    }
    VOL.set(v.unwrap_or((-1, false)));
}

pub(crate) unsafe fn set_volume(v: i32) {
    if let Some(e) = endpoint() {
        let _ = e.SetMasterVolumeLevelScalar(v.clamp(0, 100) as f32 / 100.0, null());
        let _ = e.SetMute(v <= 0, null()); // some drivers still play at 0 (after upstream #340)
        read_volume();
    }
}

pub(crate) unsafe fn add_volume(delta: i32) {
    if let Some(e) = endpoint() {
        let v = (VOL.get().0.max(0) + delta).clamp(0, 100);
        let _ = e.SetMasterVolumeLevelScalar(v as f32 / 100.0, null());
        let _ = e.SetMute(v == 0, null());
        read_volume();
    }
}

pub(crate) unsafe fn toggle_mute() {
    if let Some(e) = endpoint() {
        let _ = e.SetMute(!VOL.get().1, null());
        read_volume();
    }
}

thread_local! {
    static WLAN: Cell<usize> = const { Cell::new(0) }; // WLAN client handle, opened once (opening it talks to wlansvc every time)
}

pub(crate) unsafe fn read_wifi() {
    let mut h: HANDLE = WLAN.get() as HANDLE;
    let mut q = -1;
    if h.is_null() {
        let mut ver = 0u32;
        if !winrust_common::wlan_api() || WlanOpenHandle(2, null(), &mut ver, &mut h) != 0 {
            h = null_mut();
        }
        WLAN.set(h as usize);
    }
    if !h.is_null() {
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
        if WlanEnumInterfaces(h, null(), &mut list) != 0 {
            WlanCloseHandle(h, null()); // stale handle (service restarted): reopen next time
            WLAN.set(0);
        } else {
            let l = &*list;
            for i in 0..l.dwNumberOfItems as usize {
                let ifc = &*l.InterfaceInfo.as_ptr().add(i);
                let (mut size, mut data) = (0u32, null_mut());
                if ifc.isState == wlan_interface_state_connected && WlanQueryInterface(h, &ifc.InterfaceGuid, wlan_intf_opcode_current_connection, null(), &mut size, &mut data, null_mut()) == 0 {
                    q = (*(data as *const WLAN_CONNECTION_ATTRIBUTES)).wlanAssociationAttributes.wlanSignalQuality as i32;
                    WlanFreeMemory(data);
                }
            }
            WlanFreeMemory(list as *const _);
        }
    }
    WIFI.set(q);
    // Windows' own verdict (the same one its tray icon shows): a connection without internet is not "online"
    use windows_sys::Win32::Networking::WinSock::{NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintConstrainedInternetAccess, NetworkConnectivityLevelHintInternetAccess};
    type Hint = unsafe extern "system" fn(*mut NL_NETWORK_CONNECTIVITY_HINT) -> u32;
    // looked up at run time: it came with Windows 10 2004, and a static import kept the whole bar from starting before (#318)
    static HINT: std::sync::OnceLock<Option<Hint>> = std::sync::OnceLock::new();
    let get = *HINT.get_or_init(|| {
        let lib = LoadLibraryW(wide("iphlpapi.dll").as_ptr());
        if lib.is_null() {
            return None;
        }
        GetProcAddress(lib, c"GetNetworkConnectivityHint".as_ptr().cast()).map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, Hint>(f))
    });
    let mut hint: NL_NETWORK_CONNECTIVITY_HINT = zeroed();
    // a failed or missing call (old Windows) counts as online: never show "no internet" on a guess
    INET.set(get.is_none_or(|f| f(&mut hint) != 0) || {
        let lvl = hint.ConnectivityLevel;
        lvl == NetworkConnectivityLevelHintInternetAccess || lvl == NetworkConnectivityLevelHintConstrainedInternetAccess
    });
    WIRED.set(wired_in_use());
}

/// The interface that carries the default route is not Wi-Fi: a plugged-in cable outranks a Wi-Fi adapter that is still connected,
/// as in Windows' own tray icon (#628). No route at all: the Wi-Fi reading stands.
fn wired_in_use() -> bool {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetBestInterface, GetIfEntry, MIB_IFROW};
    const IF_TYPE_IEEE80211: u32 = 71;
    let mut idx = 0u32;
    // SAFETY: plain out-parameters.
    unsafe {
        if GetBestInterface(0, &mut idx) != 0 {
            return false;
        }
        let mut row: MIB_IFROW = zeroed();
        row.dwIndex = idx;
        GetIfEntry(&mut row) == 0 && row.dwType != IF_TYPE_IEEE80211
    }
}

/// What the network icon shows.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Link {
    Wifi(i32),      // on wifi with internet, signal 0..100
    NoInternet(i32), // on wifi, but no way out
    Cable,          // internet over ethernet
    Offline,        // no connection at all
}

pub(crate) fn net() -> Link {
    if WIRED.get() {
        return if INET.get() { Link::Cable } else { Link::Offline };
    }
    match (WIFI.get(), INET.get()) {
        (q, true) if q >= 0 => Link::Wifi(q),
        (q, false) if q >= 0 => Link::NoInternet(q),
        (_, true) => Link::Cable,
        _ => Link::Offline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_icon_state() {
        use super::{INET, Link, WIFI, WIRED, net};
        let at = |q: i32, inet: bool| {
            WIFI.set(q);
            INET.set(inet);
            net()
        };
        WIRED.set(true);
        assert!(at(80, true) == Link::Cable, "a cable in use outranks connected Wi-Fi (#628)");
        assert!(at(80, false) == Link::Offline);
        WIRED.set(false);
        assert!(at(80, true) == Link::Wifi(80));
        assert!(at(80, false) == Link::NoInternet(80)); // wifi without a way out: the warning icon
        assert!(at(-1, true) == Link::Cable);
        assert!(at(-1, false) == Link::Offline); // nothing at all: the crossed-out wifi icon
    }

    #[test]
    fn the_default_output_is_looked_up_on_a_notification_and_now_and_then_not_on_every_read() {
        assert!(!lookup_due(true, false, 0), "nothing happened: the cached endpoint answers");
        assert!(lookup_due(true, true, 0), "Windows said the default changed");
        assert!(lookup_due(false, false, 0), "no notifications: every read looks, as it always did");
        assert!(!lookup_due(true, false, LOOKUP_EVERY - 2));
        assert!(lookup_due(true, false, LOOKUP_EVERY - 1), "the safety net for a lost notification");
    }
}