//! What may be done to a device, and the order in which it is done. These are the hard rules: the window greys and asks by them, and
//! `run` asks them again of the device as Windows has it at the moment of the call, so no button, menu or stale list gets past them.
//!
//! The system is a trait: `sys::Real` is the only implementation that changes anything; the tests drive a fake that writes down
//! every call.
use crate::model::{Dev, St};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Enable,
    Disable,
    Update,
    Rollback,
    Uninstall,
}

/// The setup classes Windows cannot do without (design spec 8: system, computer, disk drives, display adapters, keyboards, mice,
/// HID, storage and SCSI controllers, volumes, processors). Never disabled or uninstalled here.
pub const PROTECTED: [&str; 11] = ["System", "Computer", "DiskDrive", "Display", "Keyboard", "Mouse", "HIDClass", "SCSIAdapter", "HDC", "Volume", "Processor"];

/// Windows needs it: a protected class, or a device on the way to the system drive whatever its class.
pub fn protected(d: &Dev) -> bool {
    d.system_disk || PROTECTED.iter().any(|c| c.eq_ignore_ascii_case(&d.class))
}

/// Whether the action means anything for the device in its state (a menu row that does not is grey).
pub fn applies(d: &Dev, a: Act) -> bool {
    match a {
        Act::Enable => d.st == St::Off,
        Act::Disable => !matches!(d.st, St::Off | St::Gone | St::NoDriver),
        Act::Update => d.st != St::Gone,
        Act::Rollback => d.prev && d.driver.is_some() && d.st != St::Gone,
        Act::Uninstall => true,
    }
}

/// The answer to "do this".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Done at once (enable; update opens Windows' own wizard, which asks for itself).
    Go,
    /// Done once the user said yes to a question that names the device.
    Ask,
    /// Never: Windows needs the device.
    Protected,
    /// Not without administrator rights.
    NeedsAdmin,
    /// Means nothing in the device's state.
    NotNow,
}

pub fn verdict(d: &Dev, a: Act, admin: bool) -> Verdict {
    if !applies(d, a) {
        Verdict::NotNow
    } else if !admin {
        Verdict::NeedsAdmin
    } else if matches!(a, Act::Disable | Act::Uninstall) && protected(d) {
        Verdict::Protected
    } else if matches!(a, Act::Disable | Act::Rollback | Act::Uninstall) {
        Verdict::Ask
    } else {
        Verdict::Go
    }
}

/// What the window asks of Windows. Errors are Windows' codes (a CONFIGRET or a Win32 error).
pub trait System {
    /// The device read again now; None when Windows no longer knows it.
    fn fresh(&mut self, id: &str) -> Option<Dev>;
    fn enable(&mut self, id: &str) -> Result<(), u32>;
    fn disable(&mut self, id: &str) -> Result<(), u32>;
    /// Its problem code now (0: none) and whether it waits for a restart; None when it is not present.
    fn status(&mut self, id: &str) -> Option<(u32, bool)>;
    /// The rest answer whether Windows wants a restart.
    fn uninstall(&mut self, id: &str) -> Result<bool, u32>;
    fn update(&mut self, id: &str) -> Result<bool, u32>;
    fn rollback(&mut self, id: &str) -> Result<bool, u32>;
    fn rescan(&mut self) -> Result<(), u32>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    Ok,
    /// It takes effect after a restart.
    Restart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    Refused(Verdict),
    /// Windows no longer knows the device.
    Missing,
    Api(u32),
    /// Windows took the call and the device is as it was.
    NoChange,
}

/// Does `a` to the device `id` (the user has said yes where it asks): the rules again on the device as it is now, the one call, and
/// for enable and disable its state read back. Nothing is called once a step fails.
pub fn run(sys: &mut dyn System, a: Act, id: &str, admin: bool) -> Result<Done, Fail> {
    let d = sys.fresh(id).ok_or(Fail::Missing)?;
    match verdict(&d, a, admin) {
        Verdict::Go | Verdict::Ask => {}
        v => return Err(Fail::Refused(v)),
    }
    let restart = match a {
        Act::Enable | Act::Disable => {
            if a == Act::Enable { sys.enable(id) } else { sys.disable(id) }.map_err(Fail::Api)?;
            match sys.status(id) {
                Some((code, waits)) if waits || code == 14 => true,
                Some((code, _)) if (code == 22) == (a == Act::Disable) => false,
                _ => return Err(Fail::NoChange),
            }
        }
        Act::Update => sys.update(id).map_err(Fail::Api)?,
        Act::Rollback => sys.rollback(id).map_err(Fail::Api)?,
        Act::Uninstall => sys.uninstall(id).map_err(Fail::Api)?,
    };
    Ok(if restart { Done::Restart } else { Done::Ok })
}

/// Scan for hardware changes.
pub fn scan(sys: &mut dyn System) -> Result<(), Fail> {
    sys.rescan().map_err(Fail::Api)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Driver;

    fn dev(class: &str, st: St) -> Dev {
        Dev { id: "PCI\\X".into(), name: "X".into(), class: class.into(), st, prev: true, driver: Some(Driver::default()), ..Dev::default() }
    }

    #[test]
    fn every_protected_class_is_refused_disable_and_uninstall() {
        for class in PROTECTED.iter().chain(&["display", "HIDCLASS"]) {
            let d = dev(class, St::Ok);
            assert_eq!(verdict(&d, Act::Disable, true), Verdict::Protected, "{class}");
            assert_eq!(verdict(&d, Act::Uninstall, true), Verdict::Protected, "{class}");
            assert_eq!(verdict(&dev(class, St::Gone), Act::Uninstall, true), Verdict::Protected, "{class} disconnected");
            // its driver can still be looked after
            assert_eq!(verdict(&d, Act::Update, true), Verdict::Go, "{class}");
            assert_eq!(verdict(&d, Act::Rollback, true), Verdict::Ask, "{class}");
        }
    }

    #[test]
    fn the_device_of_the_system_drive_is_refused_whatever_its_class() {
        let d = Dev { system_disk: true, ..dev("USB", St::Ok) };
        assert!(protected(&d));
        assert_eq!(verdict(&d, Act::Disable, true), Verdict::Protected);
        assert_eq!(verdict(&d, Act::Uninstall, true), Verdict::Protected);
    }

    #[test]
    fn an_ordinary_device_asks_first() {
        let d = dev("Net", St::Ok);
        assert!(!protected(&d));
        assert_eq!(verdict(&d, Act::Disable, true), Verdict::Ask);
        assert_eq!(verdict(&d, Act::Uninstall, true), Verdict::Ask);
        assert_eq!(verdict(&d, Act::Rollback, true), Verdict::Ask);
        assert_eq!(verdict(&d, Act::Update, true), Verdict::Go);
        assert_eq!(verdict(&d, Act::Enable, true), Verdict::NotNow, "it is on");
        assert_eq!(verdict(&dev("Net", St::Off), Act::Enable, true), Verdict::Go);
        assert_eq!(verdict(&dev("Net", St::Off), Act::Disable, true), Verdict::NotNow);
        assert_eq!(verdict(&dev("Net", St::Gone), Act::Update, true), Verdict::NotNow);
        assert_eq!(verdict(&dev("", St::NoDriver), Act::Disable, true), Verdict::NotNow);
        assert_eq!(verdict(&Dev { prev: false, ..d.clone() }, Act::Rollback, true), Verdict::NotNow);
        // without rights nothing that changes a device goes
        for a in [Act::Disable, Act::Uninstall, Act::Update, Act::Rollback] {
            assert_eq!(verdict(&d, a, false), Verdict::NeedsAdmin, "{a:?}");
        }
    }

    /// A system that writes down what it is asked and answers what the test set.
    struct Fake {
        dev: Option<Dev>,
        calls: Vec<&'static str>,
        fails: Option<u32>,
        after: Option<(u32, bool)>,
        restart: bool,
    }

    impl Fake {
        fn new(d: Dev) -> Self {
            Self { dev: Some(d), calls: Vec::new(), fails: None, after: Some((22, false)), restart: false }
        }
        fn call(&mut self, name: &'static str) -> Result<(), u32> {
            self.calls.push(name);
            self.fails.map_or(Ok(()), Err)
        }
    }

    impl System for Fake {
        fn fresh(&mut self, _id: &str) -> Option<Dev> {
            self.calls.push("fresh");
            self.dev.clone()
        }
        fn enable(&mut self, _id: &str) -> Result<(), u32> {
            self.call("enable")
        }
        fn disable(&mut self, _id: &str) -> Result<(), u32> {
            self.call("disable")
        }
        fn status(&mut self, _id: &str) -> Option<(u32, bool)> {
            self.calls.push("status");
            self.after
        }
        fn uninstall(&mut self, _id: &str) -> Result<bool, u32> {
            self.call("uninstall").map(|()| self.restart)
        }
        fn update(&mut self, _id: &str) -> Result<bool, u32> {
            self.call("update").map(|()| self.restart)
        }
        fn rollback(&mut self, _id: &str) -> Result<bool, u32> {
            self.call("rollback").map(|()| self.restart)
        }
        fn rescan(&mut self) -> Result<(), u32> {
            self.call("rescan")
        }
    }

    #[test]
    fn disable_reads_again_calls_once_and_checks_the_result() {
        let mut s = Fake::new(dev("Net", St::Ok));
        assert_eq!(run(&mut s, Act::Disable, "PCI\\X", true), Ok(Done::Ok));
        assert_eq!(s.calls, ["fresh", "disable", "status"]);

        // Windows took it but the device waits for a restart
        let mut s = Fake { after: Some((0, true)), ..Fake::new(dev("Net", St::Ok)) };
        assert_eq!(run(&mut s, Act::Disable, "PCI\\X", true), Ok(Done::Restart));

        // Windows took it and nothing changed
        let mut s = Fake { after: Some((0, false)), ..Fake::new(dev("Net", St::Ok)) };
        assert_eq!(run(&mut s, Act::Disable, "PCI\\X", true), Err(Fail::NoChange));

        // the call failed: nothing after it
        let mut s = Fake { fails: Some(23), ..Fake::new(dev("Net", St::Ok)) };
        assert_eq!(run(&mut s, Act::Disable, "PCI\\X", true), Err(Fail::Api(23)));
        assert_eq!(s.calls, ["fresh", "disable"]);
    }

    #[test]
    fn enable_wants_the_device_on_afterwards() {
        let mut s = Fake { after: Some((0, false)), ..Fake::new(dev("Net", St::Off)) };
        assert_eq!(run(&mut s, Act::Enable, "PCI\\X", true), Ok(Done::Ok));
        assert_eq!(s.calls, ["fresh", "enable", "status"]);
        let mut s = Fake { after: Some((22, false)), ..Fake::new(dev("Net", St::Off)) };
        assert_eq!(run(&mut s, Act::Enable, "PCI\\X", true), Err(Fail::NoChange));
        let mut s = Fake { after: None, ..Fake::new(dev("Net", St::Off)) };
        assert_eq!(run(&mut s, Act::Enable, "PCI\\X", true), Err(Fail::NoChange), "it went away");
    }

    #[test]
    fn the_rules_are_asked_again_of_the_device_as_it_is_now() {
        // the list said USB; read again, it carries the system drive: refused before any call
        let mut s = Fake::new(Dev { system_disk: true, ..dev("USB", St::Ok) });
        assert_eq!(run(&mut s, Act::Uninstall, "PCI\\X", true), Err(Fail::Refused(Verdict::Protected)));
        assert_eq!(s.calls, ["fresh"]);
        // a protected class, however it was asked for
        for a in [Act::Disable, Act::Uninstall] {
            let mut s = Fake::new(dev("Display", St::Ok));
            assert_eq!(run(&mut s, a, "PCI\\X", true), Err(Fail::Refused(Verdict::Protected)));
            assert_eq!(s.calls, ["fresh"]);
        }
        // gone meanwhile
        let mut s = Fake { dev: None, ..Fake::new(dev("Net", St::Ok)) };
        assert_eq!(run(&mut s, Act::Disable, "PCI\\X", true), Err(Fail::Missing));
        assert_eq!(s.calls, ["fresh"]);
        // no rights
        let mut s = Fake::new(dev("Net", St::Ok));
        assert_eq!(run(&mut s, Act::Disable, "PCI\\X", false), Err(Fail::Refused(Verdict::NeedsAdmin)));
        assert_eq!(s.calls, ["fresh"]);
        // switched off meanwhile: disabling means nothing now
        let mut s = Fake::new(dev("Net", St::Off));
        assert_eq!(run(&mut s, Act::Disable, "PCI\\X", true), Err(Fail::Refused(Verdict::NotNow)));
    }

    #[test]
    fn the_driver_calls_and_uninstall_pass_the_restart_on() {
        for (a, name) in [(Act::Update, "update"), (Act::Rollback, "rollback"), (Act::Uninstall, "uninstall")] {
            let mut s = Fake { restart: true, ..Fake::new(dev("Net", St::Problem)) };
            assert_eq!(run(&mut s, a, "PCI\\X", true), Ok(Done::Restart), "{name}");
            assert_eq!(s.calls, ["fresh", name]);
            let mut s = Fake { fails: Some(5), ..Fake::new(dev("Net", St::Problem)) };
            assert_eq!(run(&mut s, a, "PCI\\X", true), Err(Fail::Api(5)), "{name}");
        }
        let mut s = Fake::new(dev("Net", St::Ok));
        assert_eq!(scan(&mut s), Ok(()));
        assert_eq!(s.calls, ["rescan"]);
    }
}
