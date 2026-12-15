//! The devices as Windows has them (SetupAPI and CfgMgr32), and [`Real`]: the only code that changes a device or a driver. Reading
//! changes nothing; it runs on a worker thread.
use std::collections::HashMap;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::Properties::*;
use windows_sys::Win32::Foundation::{CloseHandle, DEVPROPKEY, FILETIME, GetLastError, HWND, INVALID_HANDLE_VALUE, SYSTEMTIME};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows_sys::core::GUID;
use winrust_common::wide;

use crate::guard::System;
use crate::model::{self, Dev, Driver, Happened, Stamp};
use crate::texts;

/// `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS`: the disks a volume lies on.
const IOCTL_DISK_EXTENTS: u32 = 0x0056_0000;

/// A device information set, destroyed with it.
struct Set(HDEVINFO);

impl Drop for Set {
    fn drop(&mut self) {
        // SAFETY: a set of ours, destroyed once.
        unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

fn info() -> SP_DEVINFO_DATA {
    SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() }
}

/// A property's type and bytes.
fn prop(set: HDEVINFO, d: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<(u32, Vec<u8>)> {
    let (mut ty, mut need) = (0u32, 0u32);
    // SAFETY: the first call only asks for the size; the second writes at most `need` bytes into a buffer that long.
    unsafe {
        SetupDiGetDevicePropertyW(set, d, key, &mut ty, null_mut(), 0, &mut need, 0);
        if need == 0 {
            return None;
        }
        let mut buf = vec![0u8; need as usize];
        (SetupDiGetDevicePropertyW(set, d, key, &mut ty, buf.as_mut_ptr(), need, &mut need, 0) != 0).then_some((ty, buf))
    }
}

/// A string property (the first of a list).
fn text(set: HDEVINFO, d: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> String {
    match prop(set, d, key) {
        Some((DEVPROP_TYPE_STRING | DEVPROP_TYPE_STRING_LIST, b)) => {
            let w: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|&c| c != 0).collect();
            String::from_utf16_lossy(&w).trim().to_string()
        }
        _ => String::new(),
    }
}

fn local(ft: FILETIME) -> Option<Stamp> {
    // SAFETY: plain conversions between locals.
    unsafe {
        let (mut utc, mut loc): (SYSTEMTIME, SYSTEMTIME) = (std::mem::zeroed(), std::mem::zeroed());
        if FileTimeToSystemTime(&ft, &mut utc) == 0 || SystemTimeToTzSpecificLocalTime(null(), &utc, &mut loc) == 0 {
            return None;
        }
        (loc.wYear > 1601).then_some(Stamp { y: loc.wYear, m: loc.wMonth as u8, d: loc.wDay as u8, hh: loc.wHour as u8, mm: loc.wMinute as u8 })
    }
}

fn time(set: HDEVINFO, d: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<Stamp> {
    match prop(set, d, key) {
        Some((DEVPROP_TYPE_FILETIME, b)) if b.len() >= 8 => {
            let v = u64::from_le_bytes(b[..8].try_into().ok()?);
            local(FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 })
        }
        _ => None,
    }
}

fn instance_id(set: HDEVINFO, d: &SP_DEVINFO_DATA) -> String {
    let mut buf = [0u16; 512];
    let mut need = 0u32;
    // SAFETY: the buffer's length is passed with it.
    if unsafe { SetupDiGetDeviceInstanceIdW(set, d, buf.as_mut_ptr(), buf.len() as u32, &mut need) } == 0 {
        return String::new();
    }
    winrust_common::from_wide(&buf)
}

fn devnode_id(dn: u32) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: the buffer's length is passed with it.
    if unsafe { CM_Get_Device_IDW(dn, buf.as_mut_ptr(), buf.len() as u32, 0) } != CR_SUCCESS {
        return String::new();
    }
    winrust_common::from_wide(&buf)
}

/// Windows' name of a class, cached by its GUID.
fn class_title(guid: &GUID, cache: &mut HashMap<u128, String>) -> String {
    let key = u128::from(guid.data1) << 96 | u128::from(guid.data2) << 80 | u128::from(guid.data3) << 64 | u128::from(u64::from_be_bytes(guid.data4));
    cache
        .entry(key)
        .or_insert_with(|| {
            let mut buf = [0u16; 256];
            let mut need = 0u32;
            // SAFETY: the buffer's length is passed with it.
            let ok = unsafe { SetupDiGetClassDescriptionW(guid, buf.as_mut_ptr(), buf.len() as u32, &mut need) } != 0;
            if ok { winrust_common::from_wide(&buf) } else { String::new() }
        })
        .clone()
}

/// Where the system drive lies: the disks under it and every devnode from each up to the root, by instance ID. None when it could
/// not be found out; the caller then guards more widely.
fn system_path() -> Option<Vec<String>> {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let disks = disk_numbers(&format!(r"\\.\{drive}"))?;
    let mut ids = Vec::new();
    // SAFETY: an interface set of ours; every buffer is passed with its length; handles are closed once.
    unsafe {
        let set = Set(SetupDiGetClassDevsW(&GUID_DEVINTERFACE_DISK, null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE));
        if set.0 == INVALID_HANDLE_VALUE as isize {
            return None;
        }
        for i in 0.. {
            let mut iface = SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInterfaces(set.0, null(), &GUID_DEVINTERFACE_DISK, i, &mut iface) == 0 {
                break;
            }
            let mut buf = vec![0u32; 512];
            let detail = buf.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let mut dev = info();
            if SetupDiGetDeviceInterfaceDetailW(set.0, &iface, detail, (buf.len() * 4) as u32, null_mut(), &mut dev) == 0 {
                continue;
            }
            let path = std::slice::from_raw_parts(std::ptr::addr_of!((*detail).DevicePath).cast::<u16>(), buf.len() * 2 - 2);
            let Some(n) = device_number(path) else { continue };
            if disks.contains(&n) {
                let mut dn = dev.DevInst;
                loop {
                    ids.push(devnode_id(dn));
                    let mut parent = 0;
                    if CM_Get_Parent(&mut parent, dn, 0) != CR_SUCCESS {
                        break;
                    }
                    dn = parent;
                }
            }
        }
    }
    (!ids.is_empty()).then_some(ids)
}

/// Opens a device path for no access (enough for the questions asked here).
fn open(path: &[u16]) -> Option<isize> {
    // SAFETY: a NUL-terminated path; the handle is the caller's to close.
    let h = unsafe { CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut()) };
    (h != INVALID_HANDLE_VALUE).then_some(h as isize)
}

/// The disk numbers a volume lies on.
fn disk_numbers(volume: &str) -> Option<Vec<u32>> {
    let h = open(&wide(volume))?;
    let mut out = [0u64; 1 + 3 * 32];
    let mut got = 0u32;
    // SAFETY: an output buffer of ours with its size; the handle is closed once.
    let ok = unsafe {
        let ok = DeviceIoControl(h as _, IOCTL_DISK_EXTENTS, null(), 0, out.as_mut_ptr().cast(), size_of_val(&out) as u32, &mut got, null_mut()) != 0;
        CloseHandle(h as _);
        ok
    };
    if !ok {
        return None;
    }
    // VOLUME_DISK_EXTENTS: a count (padded to 8), then extents of three u64 whose first u32 is the disk number
    let n = (out[0] as u32).min(32) as usize;
    Some((0..n).map(|i| out[1 + 3 * i] as u32).collect())
}

fn device_number(path: &[u16]) -> Option<u32> {
    let h = open(path)?;
    let mut num = STORAGE_DEVICE_NUMBER::default();
    let mut got = 0u32;
    // SAFETY: an output struct of ours with its size; the handle is closed once.
    let ok = unsafe {
        let ok = DeviceIoControl(h as _, IOCTL_STORAGE_GET_DEVICE_NUMBER, null(), 0, (&raw mut num).cast(), size_of::<STORAGE_DEVICE_NUMBER>() as u32, &mut got, null_mut()) != 0;
        CloseHandle(h as _);
        ok
    };
    ok.then_some(num.DeviceNumber)
}

/// Whether a device lies on the way to the system drive. When that way is not known every USB device is treated as if it did: a
/// system on a USB disk must not lose its controller.
fn on_system_path(id: &str, class: &str, path: Option<&[String]>) -> bool {
    match path {
        Some(p) => p.iter().any(|x| x.eq_ignore_ascii_case(id)),
        None => class.eq_ignore_ascii_case("USB"),
    }
}

/// One device of a set, as the window shows it; None for one Device Manager hides.
fn read(set: HDEVINFO, d: &SP_DEVINFO_DATA, classes: &mut HashMap<u128, String>, path: Option<&[String]>) -> Option<Dev> {
    let id = instance_id(set, d);
    let (mut status, mut problem) = (0u32, 0u32);
    // SAFETY: out-params of ours.
    let present = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, d.DevInst, 0) } == CR_SUCCESS;
    if present && status & DN_NO_SHOW_IN_DM != 0 {
        return None;
    }
    let code = if present && status & DN_HAS_PROBLEM != 0 { problem } else { 0 };
    let st = model::state(present.then_some(code));
    let mut name = text(set, d, &DEVPKEY_Device_FriendlyName);
    if name.is_empty() {
        name = text(set, d, &DEVPKEY_Device_DeviceDesc);
    }
    if name.is_empty() {
        name.clone_from(&id);
    }
    let class = text(set, d, &DEVPKEY_Device_Class);
    let zero = GUID::from_u128(0);
    let same = |a: &GUID, b: &GUID| (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4);
    let mut group = if class.is_empty() || same(&d.ClassGuid, &zero) { String::new() } else { class_title(&d.ClassGuid, classes) };
    if group.is_empty() {
        group = if class.is_empty() { texts::other_devices().into() } else { class.clone() };
    }
    let version = text(set, d, &DEVPKEY_Device_DriverVersion);
    let driver = (!version.is_empty()).then(|| Driver { version, date: time(set, d, &DEVPKEY_Device_DriverDate), provider: text(set, d, &DEVPKEY_Device_DriverProvider) });
    // ponytail: Windows keeps no plain flag for "an older driver is there"; a driver not from Microsoft usually replaced one that
    // was. DiRollbackDriver answers the truth, and its refusal is shown.
    let prev = driver.as_ref().is_some_and(|x| !x.provider.is_empty() && !x.provider.to_ascii_lowercase().starts_with("microsoft"));
    let arrived = time(set, d, &DEVPKEY_Device_LastArrivalDate);
    let mut events: Vec<(Option<Stamp>, Happened)> = [
        (arrived, Happened::Started),
        (time(set, d, &DEVPKEY_Device_FirstInstallDate), Happened::Configured),
        (time(set, d, &DEVPKEY_Device_InstallDate), Happened::DriverInstalled),
        (time(set, d, &DEVPKEY_Device_LastRemovalDate), Happened::Removed),
    ]
    .into_iter()
    .filter(|(t, _)| t.is_some())
    .collect();
    if st == model::St::Problem {
        events.retain(|e| e.1 != Happened::Started);
        events.push((arrived, Happened::Problem(code)));
    }
    events.sort_by_key(|e| std::cmp::Reverse(e.0));
    events.truncate(3);
    Some(Dev {
        system_disk: on_system_path(&id, &class, path),
        id,
        name,
        mfr: text(set, d, &DEVPKEY_Device_Manufacturer),
        hw: text(set, d, &DEVPKEY_Device_HardwareIds),
        class,
        group,
        driver,
        st,
        code,
        prev,
        events,
    })
}

/// Every device Windows knows, present or not, sorted by class and name.
pub fn read_all() -> Vec<Dev> {
    let path = system_path();
    let mut classes = HashMap::new();
    let mut devs = Vec::new();
    // SAFETY: a set of ours, enumerated until the end.
    unsafe {
        let set = Set(SetupDiGetClassDevsW(null(), null(), null_mut(), DIGCF_ALLCLASSES));
        if set.0 == INVALID_HANDLE_VALUE as isize {
            return devs;
        }
        for i in 0.. {
            let mut d = info();
            if SetupDiEnumDeviceInfo(set.0, i, &mut d) == 0 {
                break;
            }
            devs.extend(read(set.0, &d, &mut classes, path.as_deref()));
        }
    }
    devs.sort_by_cached_key(|d| (d.group.to_lowercase(), d.name.to_lowercase()));
    devs
}

/// `f` with one device opened by its instance ID (present or not).
fn with_device<T>(id: &str, f: impl FnOnce(HDEVINFO, &SP_DEVINFO_DATA) -> T) -> Option<T> {
    // SAFETY: a set of ours holding the one device.
    unsafe {
        let set = Set(SetupDiCreateDeviceInfoList(null(), null_mut()));
        if set.0 == INVALID_HANDLE_VALUE as isize {
            return None;
        }
        let mut d = info();
        if SetupDiOpenDeviceInfoW(set.0, wide(id).as_ptr(), null_mut(), 0, &mut d) == 0 {
            return None;
        }
        Some(f(set.0, &d))
    }
}

fn locate(id: &str) -> Result<u32, u32> {
    let mut dn = 0;
    // SAFETY: an out-param and a NUL-terminated ID.
    match unsafe { CM_Locate_DevNodeW(&mut dn, wide(id).as_ptr(), CM_LOCATE_DEVNODE_NORMAL) } {
        CR_SUCCESS => Ok(dn),
        e => Err(e),
    }
}

/// The calls that change a device. Nothing but the window, after the rules of `guard::run`, uses it; no test does.
pub struct Real {
    /// The owner of Windows' own windows (the driver wizard).
    pub hwnd: isize,
}

impl Real {
    /// A SetupAPI call that answers BOOL and "needs a restart".
    fn di(&self, id: &str, call: impl FnOnce(HWND, HDEVINFO, &SP_DEVINFO_DATA, &mut i32) -> i32) -> Result<bool, u32> {
        let hwnd = self.hwnd as HWND;
        with_device(id, |set, d| {
            let mut reboot = 0;
            // SAFETY: GetLastError straight after the call that set it.
            if call(hwnd, set, d, &mut reboot) == 0 { Err(unsafe { GetLastError() }) } else { Ok(reboot != 0) }
        })
        .unwrap_or(Err(CR_NO_SUCH_DEVINST))
    }
}

impl System for Real {
    fn fresh(&mut self, id: &str) -> Option<Dev> {
        let path = system_path();
        with_device(id, |set, d| read(set, d, &mut HashMap::new(), path.as_deref())).flatten()
    }

    fn enable(&mut self, id: &str) -> Result<(), u32> {
        let dn = locate(id)?;
        // SAFETY: a devnode just located.
        match unsafe { CM_Enable_DevNode(dn, 0) } {
            CR_SUCCESS => Ok(()),
            e => Err(e),
        }
    }

    fn disable(&mut self, id: &str) -> Result<(), u32> {
        let dn = locate(id)?;
        // SAFETY: a devnode just located. Persistent, as Device Manager's own disable is; no veto dialog of Windows' over ours.
        match unsafe { CM_Disable_DevNode(dn, CM_DISABLE_UI_NOT_OK | CM_DISABLE_PERSIST) } {
            CR_SUCCESS => Ok(()),
            e => Err(e),
        }
    }

    fn status(&mut self, id: &str) -> Option<(u32, bool)> {
        let dn = locate(id).ok()?;
        let (mut status, mut problem) = (0u32, 0u32);
        // SAFETY: out-params of ours.
        if unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, dn, 0) } != CR_SUCCESS {
            return None;
        }
        Some((if status & DN_HAS_PROBLEM != 0 { problem } else { 0 }, status & DN_NEED_RESTART != 0))
    }

    fn uninstall(&mut self, id: &str) -> Result<bool, u32> {
        // SAFETY: the set and the device are live for the call.
        self.di(id, |hwnd, set, d, reboot| unsafe { DiUninstallDevice(hwnd, set, d, 0, reboot) })
    }

    fn update(&mut self, id: &str) -> Result<bool, u32> {
        // SAFETY: as above. Windows' own wizard, the one its Device Manager opens.
        self.di(id, |hwnd, set, d, reboot| unsafe { DiShowUpdateDevice(hwnd, set, d, 0, reboot) })
    }

    fn rollback(&mut self, id: &str) -> Result<bool, u32> {
        // SAFETY: as above.
        self.di(id, |hwnd, set, d, reboot| unsafe { DiRollbackDriver(set, d, hwnd, 0, reboot) })
    }

    fn rescan(&mut self) -> Result<(), u32> {
        let mut root = 0;
        // SAFETY: the root devnode, then a synchronous re-enumeration of the tree under it (this runs on a worker thread).
        unsafe {
            match CM_Locate_DevNodeW(&mut root, null(), CM_LOCATE_DEVNODE_NORMAL) {
                CR_SUCCESS => {}
                e => return Err(e),
            }
            match CM_Reenumerate_DevNode(root, CM_REENUMERATE_SYNCHRONOUS) {
                CR_SUCCESS => Ok(()),
                e => Err(e),
            }
        }
    }
}

/// The local time now.
pub fn now() -> Stamp {
    // SAFETY: an out-param.
    let t = unsafe {
        let mut t: SYSTEMTIME = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    Stamp { y: t.wYear, m: t.wMonth as u8, d: t.wDay as u8, hh: t.wHour as u8, mm: t.wMinute as u8 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_system_path_usb_is_guarded() {
        let path = vec!["PCI\\VEN_1\\3&1".to_string(), "HTREE\\ROOT\\0".to_string()];
        assert!(on_system_path("pci\\ven_1\\3&1", "SCSIAdapter", Some(&path)));
        assert!(!on_system_path("USB\\ROOT_HUB30\\4&1", "USB", Some(&path)));
        assert!(on_system_path("USB\\ROOT_HUB30\\4&1", "USB", None));
        assert!(!on_system_path("PCI\\VEN_2", "Net", None));
    }
}
