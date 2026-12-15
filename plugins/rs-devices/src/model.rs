//! What the window shows, with no window and no Windows: a device as it was read, its state, the classes it is grouped by, and what
//! the list holds for a category and a search. `sys.rs` fills it from SetupAPI, `view/demo.rs` from the design's data.

/// How a device is doing (`det.st` of the design).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum St {
    #[default]
    Ok,
    /// Turned off by the user (problem 22).
    Off,
    /// No driver (28, and the codes that mean the same: 1 not configured, 18 reinstall).
    NoDriver,
    /// Any other problem code.
    Problem,
    /// Known to Windows but not present now.
    Gone,
}

impl St {
    /// A state that needs the user: it is counted, flagged and listed under "Needs attention".
    pub fn bad(self) -> bool {
        matches!(self, St::NoDriver | St::Problem)
    }
}

/// The state from what CfgMgr32 said: `None` when the device has no devnode now (not present), else its problem code (0 = none).
pub fn state(problem: Option<u32>) -> St {
    match problem {
        None | Some(45) => St::Gone,
        Some(0) => St::Ok,
        Some(22) => St::Off,
        Some(1 | 18 | 28) => St::NoDriver,
        Some(_) => St::Problem,
    }
}

/// A local date and time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stamp {
    pub y: u16,
    pub m: u8,
    pub d: u8,
    pub hh: u8,
    pub mm: u8,
}

impl Stamp {
    pub const fn day(y: u16, m: u8, d: u8) -> Self {
        Self { y, m, d, hh: 0, mm: 0 }
    }
    pub fn same_day(self, o: Stamp) -> bool {
        (self.y, self.m, self.d) == (o.y, o.m, o.d)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Driver {
    pub version: String,
    pub date: Option<Stamp>,
    pub provider: String,
}

/// What the device's own dates say happened to it (`det.events`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happened {
    /// It reported this problem code when it last started.
    Problem(u32),
    Started,
    Configured,
    DriverInstalled,
    Removed,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dev {
    /// The device instance ID: what every call names it by, and what the selection is kept by.
    pub id: String,
    pub name: String,
    /// The setup class name (`Net`, `DiskDrive`); empty for a device without a class.
    pub class: String,
    /// The class as the list shows it (Windows' description of it).
    pub group: String,
    pub mfr: String,
    /// The first hardware ID.
    pub hw: String,
    pub driver: Option<Driver>,
    pub st: St,
    pub code: u32,
    /// An earlier driver may be there to roll back to.
    pub prev: bool,
    /// On the way from the system drive to the root: the disk itself, its controller, the bus it hangs on.
    pub system_disk: bool,
    /// Newest first.
    pub events: Vec<(Option<Stamp>, Happened)>,
}

/// The icon and colour of a class (`CL` and `HUE` of the design, and a few classes it did not draw).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Audio,
    Bluetooth,
    Camera,
    Display,
    Monitor,
    Disk,
    Keyboard,
    Mouse,
    Net,
    Other,
    Cpu,
    System,
    Usb,
    Battery,
    Printer,
    Generic,
}

pub fn kind(class: &str) -> Kind {
    match class.to_ascii_lowercase().as_str() {
        "" | "unknown" => Kind::Other,
        "audioendpoint" | "media" | "audioprocessingobject" => Kind::Audio,
        "bluetooth" | "bthledevice" => Kind::Bluetooth,
        "camera" | "image" => Kind::Camera,
        "display" => Kind::Display,
        "monitor" => Kind::Monitor,
        "diskdrive" | "cdrom" | "scsiadapter" | "hdc" | "volume" | "wpd" => Kind::Disk,
        "keyboard" => Kind::Keyboard,
        "mouse" | "hidclass" => Kind::Mouse,
        "net" | "netservice" | "netclient" => Kind::Net,
        "processor" => Kind::Cpu,
        "system" | "computer" | "firmware" | "securitydevices" => Kind::System,
        "usb" | "usbdevice" | "ports" => Kind::Usb,
        "battery" => Kind::Battery,
        "printer" | "printqueue" => Kind::Printer,
        _ => Kind::Generic,
    }
}

/// What the middle of the window lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cat {
    Attention,
    All,
    /// One class, by the name the list shows.
    Group(String),
}

/// The devices that are shown at all: present ones (and the disconnected ones when asked), matching the search.
pub fn visible(devs: &[Dev], show_gone: bool, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    (0..devs.len())
        .filter(|&i| {
            let d = &devs[i];
            (show_gone || d.st != St::Gone) && (q.is_empty() || format!("{} {} {}", d.name, d.hw, d.mfr).to_lowercase().contains(&q))
        })
        .collect()
}

/// The classes that have a visible device, in alphabetical order.
pub fn groups(devs: &[Dev], vis: &[usize]) -> Vec<String> {
    let mut g: Vec<String> = Vec::new();
    for &i in vis {
        if !g.contains(&devs[i].group) {
            g.push(devs[i].group.clone());
        }
    }
    g.sort_by_key(|s| s.to_lowercase());
    g
}

/// The category as it is shown: "Needs attention" with nothing in it, or a class with no device left, is "All devices".
pub fn shown(cat: &Cat, devs: &[Dev], vis: &[usize]) -> Cat {
    match cat {
        Cat::Attention if !vis.iter().any(|&i| devs[i].st.bad()) => Cat::All,
        Cat::Group(g) if !vis.iter().any(|&i| &devs[i].group == g) => Cat::All,
        c => c.clone(),
    }
}

/// The list: sections with a title (empty: no heading) and their devices. A search lists every class with headings.
pub fn listing(devs: &[Dev], vis: &[usize], cat: &Cat, searching: bool) -> Vec<(String, Vec<usize>)> {
    let all = || groups(devs, vis).into_iter().map(|g| (g.clone(), vis.iter().copied().filter(|&i| devs[i].group == g).collect())).collect();
    if searching {
        return all();
    }
    match shown(cat, devs, vis) {
        Cat::Attention => vec![(String::new(), vis.iter().copied().filter(|&i| devs[i].st.bad()).collect())],
        Cat::All => all(),
        Cat::Group(g) => vec![(String::new(), vis.iter().copied().filter(|&i| devs[i].group == g).collect())],
    }
}

/// The category and the device the user is at. They outlive a new reading of the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub cat: Cat,
    pub sel: Option<String>,
}

impl Pick {
    /// After the tree was read again: the device stays chosen while Windows still knows it (by its instance ID, so a renamed or
    /// re-sorted device is kept), the class while it still has a device. Nothing else moves.
    pub fn settle(&mut self, devs: &[Dev]) {
        if self.sel.as_ref().is_some_and(|id| !devs.iter().any(|d| &d.id == id)) {
            self.sel = None;
        }
        if let Cat::Group(g) = &self.cat
            && !devs.iter().any(|d| &d.group == g)
        {
            self.cat = Cat::All;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, group: &str, st: St) -> Dev {
        Dev { id: id.into(), name: format!("{id} device"), group: group.into(), hw: format!("PCI\\VEN_{id}"), st, ..Dev::default() }
    }

    #[test]
    fn problem_codes_make_states() {
        assert_eq!(state(None), St::Gone);
        assert_eq!(state(Some(0)), St::Ok);
        assert_eq!(state(Some(22)), St::Off);
        for c in [1, 18, 28] {
            assert_eq!(state(Some(c)), St::NoDriver, "{c}");
        }
        for c in [10, 43, 31, 52, 14] {
            assert_eq!(state(Some(c)), St::Problem, "{c}");
        }
        assert_eq!(state(Some(45)), St::Gone);
        assert!(St::Problem.bad() && St::NoDriver.bad() && !St::Off.bad() && !St::Gone.bad());
    }

    #[test]
    fn the_list_follows_category_search_and_disconnected() {
        let devs = vec![dev("a", "Net", St::Ok), dev("b", "Net", St::Off), dev("c", "Cam", St::Problem), dev("d", "Disk", St::Gone)];
        let vis = visible(&devs, false, "");
        assert_eq!(vis, [0, 1, 2]);
        assert_eq!(visible(&devs, true, "").len(), 4);
        assert_eq!(groups(&devs, &vis), ["Cam", "Net"]);
        assert_eq!(listing(&devs, &vis, &Cat::Attention, false), [(String::new(), vec![2])]);
        assert_eq!(listing(&devs, &vis, &Cat::Group("Net".into()), false), [(String::new(), vec![0, 1])]);
        assert_eq!(listing(&devs, &vis, &Cat::All, false), [("Cam".into(), vec![2]), ("Net".into(), vec![0, 1])]);
        // a class that has nothing visible, and an empty "needs attention", are "all devices"
        assert_eq!(shown(&Cat::Group("Disk".into()), &devs, &vis), Cat::All);
        let fine = visible(&devs[..2], false, "");
        assert_eq!(shown(&Cat::Attention, &devs[..2], &fine), Cat::All);
        // the search looks at the name, the hardware ID and the maker, and lists by class
        let q = visible(&devs, false, "ven_c");
        assert_eq!(listing(&devs, &q, &Cat::Group("Net".into()), true), [("Cam".into(), vec![2])]);
        assert!(visible(&devs, false, "nothing like it").is_empty());
    }

    #[test]
    fn a_new_reading_keeps_the_selection_and_the_class() {
        let mut p = Pick { cat: Cat::Group("Net".into()), sel: Some("b".into()) };
        // read again: other order, other states, a new device
        let again = vec![dev("x", "Net", St::Ok), dev("b", "Net", St::Ok), dev("a", "Net", St::Off)];
        p.settle(&again);
        assert_eq!(p, Pick { cat: Cat::Group("Net".into()), sel: Some("b".into()) });
        // the device was uninstalled, the class went with it
        p.settle(&[dev("c", "Cam", St::Ok)]);
        assert_eq!(p, Pick { cat: Cat::All, sel: None });
    }

    #[test]
    fn classes_have_kinds() {
        assert_eq!(kind("Net"), Kind::Net);
        assert_eq!(kind("DISKDRIVE"), Kind::Disk);
        assert_eq!(kind(""), Kind::Other);
        assert_eq!(kind("SoftwareComponent"), Kind::Generic);
    }
}
