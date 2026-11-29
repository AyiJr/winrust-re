//! From the window's keys and mouse to what a program in the pseudo console reads: key codes into `keys.rs`' xterm encoding, the mouse into
//! xterm's mouse reports (the legacy one and SGR), the wheel into arrow keys for a full-screen program that did not ask for the mouse.
use crate::keys::{self, Key, Mods};
use crate::vt::term::{Mouse, Term};

pub const VK_BACK: u32 = 0x08;
pub const VK_TAB: u32 = 0x09;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_SPACE: u32 = 0x20;
pub const VK_PRIOR: u32 = 0x21;
pub const VK_NEXT: u32 = 0x22;
pub const VK_END: u32 = 0x23;
pub const VK_HOME: u32 = 0x24;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;
pub const VK_INSERT: u32 = 0x2D;
pub const VK_DELETE: u32 = 0x2E;
pub const VK_F1: u32 = 0x70;
pub const VK_F12: u32 = 0x7B;
pub const VK_OEM_PLUS: u32 = 0xBB;
pub const VK_OEM_MINUS: u32 = 0xBD;
pub const VK_OEM_COMMA: u32 = 0xBC;
pub const VK_OEM_4: u32 = 0xDB;
pub const VK_OEM_5: u32 = 0xDC;
pub const VK_OEM_6: u32 = 0xDD;
pub const VK_ADD: u32 = 0x6B;
pub const VK_SUBTRACT: u32 = 0x6D;

/// What a key sends to the program, or `None` for a key that sends nothing by itself (a letter, which arrives as text; a modifier).
///
/// Ctrl and Alt together are AltGr on most keyboards: the character it makes arrives as text, so the key sends nothing here (a Ctrl+Alt
/// letter would be sent twice, once as the control code and once as the character).
#[must_use]
pub fn key_bytes(vk: u32, ctrl: bool, shift: bool, alt: bool, app_cursor: bool) -> Option<Vec<u8>> {
    if ctrl && alt {
        return None;
    }
    let mods = Mods { shift, ctrl, alt };
    let key = match vk {
        VK_RETURN => Key::Enter,
        VK_TAB => Key::Tab,
        VK_BACK => Key::Backspace,
        VK_ESCAPE => Key::Escape,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_END => Key::End,
        VK_HOME => Key::Home,
        VK_LEFT => Key::Left,
        VK_UP => Key::Up,
        VK_RIGHT => Key::Right,
        VK_DOWN => Key::Down,
        VK_INSERT => Key::Insert,
        VK_DELETE => Key::Delete,
        VK_F1..=VK_F12 => Key::F((vk - VK_F1) as u8 + 1),
        // a letter is text unless Ctrl or Alt is held with it: then the key is the one that is sent, with the letter it stands for
        0x41..=0x5A if ctrl || alt => Key::Char(if shift && !ctrl { vk as u8 as char } else { (vk as u8 as char).to_ascii_lowercase() }),
        0x30..=0x39 if alt => Key::Char(vk as u8 as char),
        VK_SPACE if ctrl || alt => Key::Char(' '),
        VK_OEM_4 if ctrl || alt => Key::Char('['),
        VK_OEM_5 if ctrl || alt => Key::Char('\\'),
        VK_OEM_6 if ctrl || alt => Key::Char(']'),
        _ => return None,
    };
    Some(keys::encode(key, mods, app_cursor))
}

/// The modifier keys held with a mouse event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// A mouse report in the form the program asked for. `button` is 0 left, 1 middle, 2 right, 64 and 65 the wheel up and down, 3 for a
/// release in the legacy form; `row` and `col` count from 0. `None` when the form cannot say it (the legacy one stops at column 222).
#[must_use]
pub fn mouse_report(button: u8, press: bool, motion: bool, held: Held, row: usize, col: usize, sgr: bool) -> Option<Vec<u8>> {
    let mut b = button + if motion { 32 } else { 0 } + if held.shift { 4 } else { 0 } + if held.alt { 8 } else { 0 } + if held.ctrl { 16 } else { 0 };
    if sgr {
        return Some(format!("\x1b[<{};{};{}{}", b, col + 1, row + 1, if press { 'M' } else { 'm' }).into_bytes());
    }
    if col > 222 || row > 222 {
        return None;
    }
    if !press && button < 64 {
        b = 3 + (b - button);
    }
    Some(vec![0x1b, b'[', b'M', 32 + b, 33 + col as u8, 33 + row as u8])
}

/// Whether the mouse belongs to the program: it asked for reports and Shift is not held (Shift hands it back to the terminal, to select).
#[must_use]
pub fn mouse_is_the_program_s(term: &Term, shift: bool) -> bool {
    term.mouse() != Mouse::Off && !shift
}

/// A wheel notch for a full-screen program without mouse reports (the alternate screen has no scrollback): three presses of the arrow.
#[must_use]
pub fn wheel_arrows(up: bool, notches: u32, app_cursor: bool) -> Vec<u8> {
    let one = keys::encode(if up { Key::Up } else { Key::Down }, Mods::default(), app_cursor);
    one.repeat(notches as usize * 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_letters_are_control_codes() {
        assert_eq!(key_bytes(0x43, true, false, false, false), Some(vec![3]));
        assert_eq!(key_bytes(0x44, true, false, false, false), Some(vec![4]));
        assert_eq!(key_bytes(VK_SPACE, true, false, false, false), Some(vec![0]));
        assert_eq!(key_bytes(VK_OEM_4, true, false, false, false), Some(vec![27]));
    }

    #[test]
    fn a_plain_letter_is_text_and_sends_nothing_by_itself() {
        assert_eq!(key_bytes(0x41, false, false, false, false), None);
        assert_eq!(key_bytes(0x41, false, true, false, false), None);
        assert_eq!(key_bytes(VK_SPACE, false, false, false, false), None);
    }

    #[test]
    fn alt_prefixes_escape() {
        assert_eq!(key_bytes(0x46, false, false, true, false), Some(b"\x1bf".to_vec()));
        assert_eq!(key_bytes(0x46, false, true, true, false), Some(b"\x1bF".to_vec()));
        assert_eq!(key_bytes(0x31, false, false, true, false), Some(b"\x1b1".to_vec()));
    }

    #[test]
    fn altgr_is_left_to_the_text_it_makes() {
        assert_eq!(key_bytes(0x51, true, false, true, false), None);
    }

    #[test]
    fn editing_keys_follow_the_cursor_mode() {
        assert_eq!(key_bytes(VK_UP, false, false, false, false), Some(b"\x1b[A".to_vec()));
        assert_eq!(key_bytes(VK_UP, false, false, false, true), Some(b"\x1bOA".to_vec()));
        assert_eq!(key_bytes(VK_LEFT, true, false, false, false), Some(b"\x1b[1;5D".to_vec()));
        assert_eq!(key_bytes(VK_DELETE, false, false, false, false), Some(b"\x1b[3~".to_vec()));
        assert_eq!(key_bytes(VK_F1, false, false, false, false), Some(b"\x1bOP".to_vec()));
        assert_eq!(key_bytes(VK_F1 + 4, false, false, false, false), Some(b"\x1b[15~".to_vec()));
        assert_eq!(key_bytes(VK_RETURN, false, false, false, false), Some(vec![13]));
        assert_eq!(key_bytes(VK_BACK, false, false, false, false), Some(vec![127]));
        assert_eq!(key_bytes(VK_TAB, false, true, false, false), Some(b"\x1b[Z".to_vec()));
    }

    #[test]
    fn the_mouse_is_reported_in_both_forms() {
        let none = Held::default();
        assert_eq!(mouse_report(0, true, false, none, 4, 9, true), Some(b"\x1b[<0;10;5M".to_vec()));
        assert_eq!(mouse_report(0, false, false, none, 4, 9, true), Some(b"\x1b[<0;10;5m".to_vec()));
        assert_eq!(mouse_report(2, true, true, Held { ctrl: true, ..none }, 0, 0, true), Some(b"\x1b[<50;1;1M".to_vec()));
        assert_eq!(mouse_report(0, true, false, none, 1, 2, false), Some(vec![27, b'[', b'M', 32, 35, 34]));
        assert_eq!(mouse_report(0, false, false, none, 1, 2, false), Some(vec![27, b'[', b'M', 35, 35, 34]));
        assert_eq!(mouse_report(64, true, false, none, 0, 0, false), Some(vec![27, b'[', b'M', 96, 33, 33]));
        assert_eq!(mouse_report(0, true, false, none, 0, 300, false), None);
    }

    #[test]
    fn the_wheel_is_three_arrows_a_notch() {
        assert_eq!(wheel_arrows(true, 2, false), b"\x1b[A".repeat(6));
        assert_eq!(wheel_arrows(false, 1, true), b"\x1bOB".repeat(3));
    }

    #[test]
    fn shift_gives_the_mouse_back_to_the_terminal() {
        let mut t = Term::new(10, 3);
        assert!(!mouse_is_the_program_s(&t, false));
        t.feed(b"\x1b[?1000h");
        assert!(mouse_is_the_program_s(&t, false));
        assert!(!mouse_is_the_program_s(&t, true));
    }
}
