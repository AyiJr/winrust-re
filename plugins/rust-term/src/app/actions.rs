//! The things the window does that a key, a button or the command palette asks for, and the keys that ask for them. One list, so the
//! palette shows exactly what the shortcuts do, with the same key hints.
use super::input::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A new tab with the profile at this index (the picker's order); `None` is the default profile.
    NewTab(Option<usize>),
    /// The focused pane (the tab, when it is its only one).
    ClosePane,
    /// "Split pane right".
    Split,
    /// The pane this many places to the right (negative: left) takes the keys.
    Pane(i8),
    /// The find bar (Ctrl+F in the block view, Ctrl+Shift+F anywhere).
    Find,
    /// The command palette (Ctrl+Shift+P, the caption's "Commands").
    Palette,
    /// The blocks of the focused pane are cleared away (Ctrl+L in the composer).
    ClearScreen,
    /// The history popup of the composer (Ctrl+R in the composer).
    SearchHistory,
    /// New tabs open with the profile at this index from now on.
    MakeDefault(usize),
    /// The current tab with all its panes.
    CloseTab,
    /// The shell of the focused pane, which ended, starts again (Enter does it too).
    Restart,
    /// The settings panel (Ctrl+,).
    Settings,
    /// Light or dark, or the suite's choice.
    Theme(super::settings::Theme),
    NextTab,
    PrevTab,
    /// The tab at this place (Alt+1 ..), counted from 0.
    GoTab(usize),
    Copy,
    Paste,
    /// Text size: +1, -1, or back to the default (0).
    Zoom(i8),
    /// A page, up (negative) or down, of the scrollback.
    ScrollPage(i8),
    ScrollTop,
    ScrollBottom,
    SelectAll,
}

impl Action {
    /// The keys that do it, as a menu writes them.
    #[must_use]
    pub fn hint(self) -> String {
        match self {
            Action::NewTab(None) => "Ctrl+Shift+T".into(),
            Action::NewTab(Some(i)) if i < 9 => format!("Ctrl+Shift+{}", i + 1),
            Action::NewTab(Some(_)) | Action::MakeDefault(_) | Action::CloseTab | Action::Theme(_) => String::new(),
            Action::Settings => "Ctrl+,".into(),
            Action::Restart => "Enter".into(),
            Action::ClosePane => "Ctrl+Shift+W".into(),
            Action::Split => "Ctrl+Shift+D".into(),
            Action::Pane(d) if d < 0 => "Alt+\u{2190}".into(),
            Action::Pane(_) => "Alt+\u{2192}".into(),
            Action::Find => "Ctrl+F".into(),
            Action::Palette => "Ctrl+Shift+P".into(),
            Action::ClearScreen => "Ctrl+L".into(),
            Action::SearchHistory => "Ctrl+R".into(),
            Action::NextTab => "Ctrl+Tab".into(),
            Action::PrevTab => "Ctrl+Shift+Tab".into(),
            Action::GoTab(i) => format!("Alt+{}", i + 1),
            Action::Copy => "Ctrl+Shift+C".into(),
            Action::Paste => "Ctrl+Shift+V".into(),
            Action::Zoom(1) => "Ctrl+=".into(),
            Action::Zoom(-1) => "Ctrl+-".into(),
            Action::Zoom(_) => "Ctrl+0".into(),
            Action::ScrollPage(d) if d < 0 => "Shift+PgUp".into(),
            Action::ScrollPage(_) => "Shift+PgDn".into(),
            Action::ScrollTop => "Ctrl+Shift+Home".into(),
            Action::ScrollBottom => "Ctrl+Shift+End".into(),
            Action::SelectAll => "Ctrl+Shift+A".into(),
        }
    }
}

/// The action a key is bound to (Ctrl, Shift, Alt as held). Everything else goes to the program in the console: a shell is full of its
/// own Ctrl+letter, so the window keeps to Ctrl+Shift for what it does itself, as Windows Terminal does, and to the few keys no shell uses.
/// `alt_screen`: a full-screen program has no scrollback, and gets Shift+PgUp itself.
#[must_use]
pub fn shortcut(vk: u32, ctrl: bool, shift: bool, alt: bool, alt_screen: bool) -> Option<Action> {
    let letter = |c: char| vk == c as u32;
    if ctrl && shift && !alt {
        return match vk {
            _ if letter('T') => Some(Action::NewTab(None)),
            _ if letter('W') => Some(Action::ClosePane),
            _ if letter('D') => Some(Action::Split),
            _ if letter('F') => Some(Action::Find),
            _ if letter('P') => Some(Action::Palette),
            _ if letter('C') => Some(Action::Copy),
            _ if letter('V') => Some(Action::Paste),
            _ if letter('A') => Some(Action::SelectAll),
            0x31..=0x39 => Some(Action::NewTab(Some((vk - 0x31) as usize))),
            VK_TAB => Some(Action::PrevTab),
            VK_HOME if !alt_screen => Some(Action::ScrollTop),
            VK_END if !alt_screen => Some(Action::ScrollBottom),
            _ => None,
        };
    }
    if ctrl && !shift && !alt {
        return match vk {
            VK_TAB => Some(Action::NextTab),
            VK_OEM_PLUS | VK_ADD => Some(Action::Zoom(1)),
            VK_OEM_MINUS | VK_SUBTRACT => Some(Action::Zoom(-1)),
            0x30 | 0x60 => Some(Action::Zoom(0)),
            VK_INSERT => Some(Action::Copy),
            VK_OEM_COMMA => Some(Action::Settings),
            _ => None,
        };
    }
    if shift && !ctrl && !alt {
        return match vk {
            VK_INSERT => Some(Action::Paste),
            VK_PRIOR if !alt_screen => Some(Action::ScrollPage(-1)),
            VK_NEXT if !alt_screen => Some(Action::ScrollPage(1)),
            _ => None,
        };
    }
    if alt && !ctrl && !shift {
        return match vk {
            0x31..=0x39 => Some(Action::GoTab((vk - 0x31) as usize)),
            _ => None,
        };
    }
    None
}

/// The keys that move between the panes of a divided tab (Alt+Left, Alt+Right, as in Windows Terminal); with one pane they are the
/// program's.
#[must_use]
pub fn pane_key(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<Action> {
    match vk {
        VK_LEFT if alt && !ctrl && !shift => Some(Action::Pane(-1)),
        VK_RIGHT if alt && !ctrl && !shift => Some(Action::Pane(1)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_own_keys_are_ctrl_shift() {
        assert_eq!(shortcut('T' as u32, true, true, false, false), Some(Action::NewTab(None)));
        assert_eq!(shortcut('W' as u32, true, true, false, false), Some(Action::ClosePane));
        assert_eq!(shortcut('D' as u32, true, true, false, false), Some(Action::Split));
        assert_eq!(shortcut('C' as u32, true, true, false, false), Some(Action::Copy));
        assert_eq!(shortcut('V' as u32, true, true, false, false), Some(Action::Paste));
        assert_eq!(shortcut(0x32, true, true, false, false), Some(Action::NewTab(Some(1))));
    }

    #[test]
    fn a_shells_own_keys_are_left_to_it() {
        for c in "CDLRZAUKWEF".chars() {
            assert_eq!(shortcut(c as u32, true, false, false, false), None, "Ctrl+{c}");
        }
        assert_eq!(shortcut('B' as u32, false, false, true, false), None, "Alt+B moves a word back");
    }

    #[test]
    fn tabs_text_size_and_the_scrollback() {
        assert_eq!(shortcut(VK_TAB, true, false, false, false), Some(Action::NextTab));
        assert_eq!(shortcut(VK_TAB, true, true, false, false), Some(Action::PrevTab));
        assert_eq!(shortcut(VK_OEM_PLUS, true, false, false, false), Some(Action::Zoom(1)));
        assert_eq!(shortcut(0x30, true, false, false, false), Some(Action::Zoom(0)));
        assert_eq!(shortcut(0x33, false, false, true, false), Some(Action::GoTab(2)));
        assert_eq!(shortcut(VK_PRIOR, false, true, false, false), Some(Action::ScrollPage(-1)));
    }

    #[test]
    fn a_full_screen_program_keeps_its_page_keys() {
        assert_eq!(shortcut(VK_PRIOR, false, true, false, true), None);
        assert_eq!(shortcut(VK_HOME, true, true, false, true), None);
        assert_eq!(shortcut(VK_HOME, true, true, false, false), Some(Action::ScrollTop));
    }

    #[test]
    fn hints_are_written_as_the_design_writes_them() {
        assert_eq!(Action::NewTab(None).hint(), "Ctrl+Shift+T");
        assert_eq!(Action::NewTab(Some(0)).hint(), "Ctrl+Shift+1");
        assert_eq!(Action::NewTab(Some(11)).hint(), "");
        assert_eq!(Action::Zoom(-1).hint(), "Ctrl+-");
        assert_eq!(Action::Split.hint(), "Ctrl+Shift+D");
    }

    #[test]
    fn alt_and_an_arrow_move_between_panes() {
        assert_eq!(pane_key(VK_LEFT, false, false, true), Some(Action::Pane(-1)));
        assert_eq!(pane_key(VK_RIGHT, false, false, true), Some(Action::Pane(1)));
        assert_eq!(pane_key(VK_RIGHT, true, false, true), None, "AltGr is not Alt");
        assert_eq!(pane_key(VK_UP, false, false, true), None);
    }
}
