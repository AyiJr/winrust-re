//! The states the design shows ("Preview states" of DeviceManager.dc.html) for the renders, on the design's own devices: nothing of
//! this machine is read, nothing is written, nothing is changed.
use super::*;
use crate::model::{Driver, Happened};

pub const STATES: [&str; 22] = [
    "attention", "all", "network", "search", "nothing", "disconnected", "all-fine", "disabled", "no-driver", "protected", "more-menu", "view-menu", "context-menu", "confirm-disable", "refusal",
    "confirm-uninstall", "confirm-rollback", "restart", "not-admin", "maximized",
    // not in the mockup's list: no device chosen, a scan running
    "no-selection", "scanning",
];

/// The design's "today", so the renders do not change with the date.
const TODAY: Stamp = Stamp { y: 2026, m: 12, d: 16, hh: 9, mm: 40 };

/// The design's devices (`devs()`): (id, class, name, state, maker, hardware ID, driver, earlier driver).
#[allow(clippy::type_complexity)]
const DEVS: [(&str, &str, &str, St, &str, &str, Option<(&str, Stamp, &str)>, bool); 15] = [
    ("spk", "AudioEndpoint", "Speakers (Realtek Audio)", St::Ok, "Realtek", "HDAUDIO\\FUNC_01&VEN_10EC&DEV_0295", Some(("6.0.9652.1", Stamp::day(2026, 3, 12), "Realtek Semiconductor")), true),
    ("mic", "AudioEndpoint", "Microphone Array (Intel Smart Sound)", St::Ok, "Intel", "INTELAUDIO\\CTLR_DEV_51C8", Some(("10.29.0.9677", Stamp::day(2025, 11, 4), "Intel")), false),
    ("bt", "Bluetooth", "Intel Wireless Bluetooth", St::Ok, "Intel", "USB\\VID_8087&PID_0033", Some(("23.80.0.3", Stamp::day(2026, 6, 18), "Intel")), true),
    ("cam", "Camera", "Integrated Webcam", St::Problem, "Realtek", "USB\\VID_0BDA&PID_5538&MI_00", Some(("10.0.26100.1", Stamp::day(2024, 5, 21), "Microsoft")), false),
    ("gpu", "Display", "NVIDIA GeForce RTX 4070", St::Ok, "NVIDIA", "PCI\\VEN_10DE&DEV_2786", Some(("32.0.15.6614", Stamp::day(2026, 10, 28), "NVIDIA")), true),
    ("ssd", "DiskDrive", "Samsung SSD 990 PRO 2TB", St::Ok, "Samsung", "SCSI\\DISK&VEN_NVME&PROD_SAMSUNG_SSD_990", Some(("10.0.26100.1", Stamp::day(2006, 6, 21), "Microsoft")), false),
    ("usbhdd", "DiskDrive", "WD Elements 2621 USB Device", St::Gone, "Western Digital", "USBSTOR\\DISK&VEN_WD&PROD_ELEMENTS_2621", Some(("10.0.26100.1", Stamp::day(2006, 6, 21), "Microsoft")), false),
    ("kbd", "Keyboard", "HID Keyboard Device", St::Ok, "(Standard keyboards)", "HID\\VID_046D&PID_C33F&MI_00", Some(("10.0.26100.1", Stamp::day(2006, 6, 21), "Microsoft")), false),
    ("mouse", "Mouse", "HID-compliant mouse", St::Ok, "Microsoft", "HID\\VID_046D&PID_C09D", Some(("10.0.26100.1", Stamp::day(2006, 6, 21), "Microsoft")), false),
    ("wifi", "Net", "Intel Wi-Fi 6E AX211 160MHz", St::Ok, "Intel", "PCI\\VEN_8086&DEV_51F1", Some(("23.80.1.2", Stamp::day(2026, 7, 2), "Intel")), true),
    ("eth", "Net", "Realtek Gaming 2.5GbE Family Controller", St::Off, "Realtek", "PCI\\VEN_10EC&DEV_8125", Some(("10.72.524.2024", Stamp::day(2024, 5, 24), "Realtek")), false),
    ("unk", "", "Unknown USB Device", St::NoDriver, "", "USB\\VID_1A86&PID_7523", None, false),
    ("cpu", "Processor", "Intel Core i7-13700K", St::Ok, "Intel", "ACPI\\GENUINEINTEL_-_INTEL64", Some(("10.0.26100.1", Stamp::day(2009, 4, 21), "Microsoft")), false),
    ("usb", "USB", "USB Root Hub (USB 3.0)", St::Ok, "(Standard USB HUBs)", "USB\\ROOT_HUB30", Some(("10.0.26100.1", Stamp::day(2025, 1, 9), "Microsoft")), false),
    ("usbc", "USB", "USB Composite Device", St::Ok, "(Standard USB Host Controller)", "USB\\COMPOSITE", Some(("10.0.26100.1", Stamp::day(2006, 6, 21), "Microsoft")), false),
];

fn devices() -> Vec<Dev> {
    let at = |d, hh, mm| Some(Stamp { y: 2026, m: if d == 16 { 12 } else { 11 }, d, hh, mm });
    DEVS.iter()
        .map(|&(id, class, name, st, mfr, hw, drv, prev)| {
            let code = match st {
                St::Problem => 10,
                St::NoDriver => 28,
                St::Off => 22,
                _ => 0,
            };
            let events = if st == St::Problem {
                vec![(at(16, 9, 13), Happened::Problem(10)), (at(16, 9, 13), Happened::Configured), (Some(Stamp::day(2026, 12, 2)), Happened::DriverInstalled)]
            } else {
                vec![(at(16, 9, 13), Happened::Started), (at(28, 0, 0), Happened::Configured)]
            };
            Dev {
                id: id.into(),
                name: name.into(),
                class: class.into(),
                group: texts::class(model::kind(class)).into(),
                mfr: mfr.into(),
                hw: hw.into(),
                driver: drv.map(|(v, date, p)| Driver { version: v.into(), date: Some(date), provider: p.into() }),
                st,
                code,
                prev,
                system_disk: false,
                events,
            }
        })
        .collect()
}

pub fn demo(state: &str) -> Box<dyn App> {
    let mut devs = devices();
    if state == "all-fine" {
        devs.retain(|d| !d.st.bad());
    }
    let group = |k| Cat::Group(texts::class(k).into());
    let (cat, sel) = match state {
        "attention" | "confirm-uninstall" => (Cat::Attention, Some("cam")),
        "no-driver" => (Cat::Attention, Some("unk")),
        "all" => (Cat::All, Some("spk")),
        "no-selection" => (Cat::All, None),
        "all-fine" => (Cat::All, Some("wifi")),
        "disconnected" => (group(Kind::Disk), Some("usbhdd")),
        "protected" | "refusal" => (group(Kind::Display), Some("gpu")),
        "disabled" => (group(Kind::Net), Some("eth")),
        _ => (group(Kind::Net), Some("wifi")),
    };
    let saved = Saved { show_gone: state == "disconnected", pick: Pick { cat, sel: sel.map(String::from) } };
    let mut v = View::new(devs, saved, state != "not-admin", "WORKSTATION".into(), TODAY);
    match state {
        "search" => v.q.set_text("intel"),
        "nothing" => v.q.set_text("thunderbolt"),
        "scanning" => v.scanning = true,
        _ => {}
    }
    v.opening = match state {
        "context-menu" => Some(Opening::Menu(400.0, 200.0)),
        "confirm-uninstall" => Some(Opening::Ask(Act::Uninstall)),
        "confirm-rollback" => Some(Opening::Ask(Act::Rollback)),
        "restart" => Some(Opening::Restart),
        _ => None,
    };
    v.clicks = match state {
        "more-menu" => vec![ID_MORE],
        "view-menu" => vec![ID_VIEW],
        // the card's second button: Disable
        "confirm-disable" | "refusal" => vec![ID_ACT + 1],
        _ if v.opening.is_some() => vec![ID_DEMO],
        _ => Vec::new(),
    };
    Box::new(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_has_its_device_and_changes_nothing() {
        for s in STATES {
            let v = demo(s);
            let _ = v.title();
        }
        // the states that click "Disable" find it where they click
        for s in ["confirm-disable", "refusal"] {
            let d = devices().into_iter().find(|d| d.id == if s == "refusal" { "gpu" } else { "wifi" }).unwrap();
            assert_eq!(side::buttons(&d)[1].0, Act::Disable, "{s}");
        }
        // the design's protected devices are the classes the rules protect
        let prot: Vec<String> = devices().into_iter().filter(guard::protected).map(|d| d.id).collect();
        assert_eq!(prot, ["gpu", "ssd", "usbhdd", "kbd", "mouse", "cpu"]);
    }
}
