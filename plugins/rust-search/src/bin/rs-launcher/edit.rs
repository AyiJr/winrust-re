//! The input field's edits (after upstream #289). The caret is always at the end of the text, and there is one selection: all of the
//! text, or none. Plain functions on the text, so they are tested without a window or the clipboard; the key handler in
//! rs-launcher.rs and clip.rs do the system's part.

/// The longest text the field takes, in UTF-16 units.
pub(crate) const MAX: usize = 200;

/// Ctrl+A. An empty field has nothing to select.
pub(crate) fn select_all(text: &[u16], all: &mut bool) {
    *all = !text.is_empty();
}

/// A typed character (a surrogate pair arrives as two): replaces the selection.
pub(crate) fn type_char(text: &mut Vec<u16>, all: &mut bool, c: u16) {
    if std::mem::take(all) {
        text.clear();
    }
    if text.len() < MAX {
        text.push(c);
    }
}

/// Backspace (`word`: Ctrl+Backspace): the selection, else one character or one word.
pub(crate) fn backspace(text: &mut Vec<u16>, all: &mut bool, word: bool) {
    if std::mem::take(all) {
        text.clear();
        return;
    }
    let drop_one = |t: &mut Vec<u16>| {
        if let Some(c) = t.pop()
            && (0xDC00..0xE000).contains(&c)
        {
            t.pop(); // second half of a surrogate pair
        }
    };
    drop_one(text);
    if word {
        while text.last().is_some_and(|c| *c != 0x20) {
            drop_one(text);
        }
    }
}

/// Delete: removes the selection; with the caret at the end there is nothing after it. True when the text changed.
pub(crate) fn delete(text: &mut Vec<u16>, all: &mut bool) -> bool {
    let had = std::mem::take(all);
    if had {
        text.clear();
    }
    had
}

/// What Ctrl+C takes: the whole field (no partial selection), None when it is empty (the clipboard is left alone).
pub(crate) fn copy(text: &[u16]) -> Option<String> {
    (!text.is_empty()).then(|| String::from_utf16_lossy(text))
}

/// The second half of Ctrl+X: the field is emptied, once the text is safely on the clipboard (a failed copy must not lose it).
pub(crate) fn clear(text: &mut Vec<u16>, all: &mut bool) {
    *all = false;
    text.clear();
}

/// A pasted text as one line: control characters (line breaks, tabs) become one space where they sit inside the text and go where
/// they are at its ends.
pub(crate) fn one_line(s: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        if c.is_control() {
            gap = true;
        } else {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    out
}

/// Ctrl+V: `clip` as one line replaces the selection, else goes to the end; what does not fit in `MAX` is left out. True when the
/// text changed.
pub(crate) fn paste(text: &mut Vec<u16>, all: &mut bool, clip: &str) -> bool {
    let line = one_line(clip);
    if line.is_empty() {
        return false;
    }
    if std::mem::take(all) {
        text.clear();
    }
    for c in line.chars() {
        let mut b = [0u16; 2];
        let u = c.encode_utf16(&mut b);
        if text.len() + u.len() > MAX {
            break; // a pair is not cut in two
        }
        text.extend_from_slice(u);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn s(t: &[u16]) -> String {
        String::from_utf16_lossy(t)
    }

    #[test]
    fn select_all_then_typing_replaces_everything() {
        let (mut t, mut all) = (w("notepad"), false);
        select_all(&t, &mut all);
        assert!(all);
        type_char(&mut t, &mut all, 'c' as u16);
        assert_eq!((s(&t), all), ("c".into(), false));
        type_char(&mut t, &mut all, 'm' as u16);
        assert_eq!(s(&t), "cm", "without a selection typing appends");
    }

    #[test]
    fn nothing_to_select_in_an_empty_field() {
        let mut all = true;
        select_all(&[], &mut all);
        assert!(!all);
    }

    #[test]
    fn backspace_and_delete_remove_the_selection_or_one_unit() {
        let (mut t, mut all) = (w("a b c"), false);
        backspace(&mut t, &mut all, false);
        assert_eq!(s(&t), "a b ");
        backspace(&mut t, &mut all, true);
        assert_eq!(s(&t), "a ", "Ctrl+Backspace drops the word after the spaces");
        select_all(&t, &mut all);
        backspace(&mut t, &mut all, true);
        assert_eq!((s(&t), all), (String::new(), false), "the selection goes whole, the word rule is not run on top of it");
        // Delete: nothing after the caret, unless everything is selected
        let (mut t, mut all) = (w("abc"), false);
        assert!(!delete(&mut t, &mut all) && s(&t) == "abc");
        select_all(&t, &mut all);
        assert!(delete(&mut t, &mut all) && t.is_empty() && !all);
        // a surrogate pair goes as one
        let (mut t, mut all) = (w("a\u{1F600}"), false);
        backspace(&mut t, &mut all, false);
        assert_eq!(s(&t), "a");
    }

    #[test]
    fn copy_takes_the_field_and_leaves_the_clipboard_alone_when_it_is_empty() {
        let (mut t, mut all) = (w("calc"), true);
        assert_eq!(copy(&t), Some("calc".into()));
        assert_eq!(copy(&[]), None);
        clear(&mut t, &mut all);
        assert!(t.is_empty() && !all);
        assert_eq!(copy(&t), None, "an emptied field copies nothing");
    }

    #[test]
    fn a_pasted_text_is_one_line() {
        assert_eq!(one_line("C:\\Users\\me"), "C:\\Users\\me");
        assert_eq!(one_line("\r\nnotepad\r\n"), "notepad", "the line breaks around it go");
        assert_eq!(one_line("a\r\nb\n\nc"), "a b c", "inside, a run of them is one space");
        assert_eq!(one_line("a\tb"), "a b");
        assert_eq!(one_line("\r\n\t"), "", "only breaks: nothing");
    }

    #[test]
    fn paste_replaces_the_selection_appends_otherwise_and_is_bounded() {
        let (mut t, mut all) = (w("old"), false);
        select_all(&t, &mut all);
        assert!(paste(&mut t, &mut all, "new\r\n"));
        assert_eq!((s(&t), all), ("new".into(), false));
        assert!(paste(&mut t, &mut all, " text"));
        assert_eq!(s(&t), "new text");
        // nothing pasteable: the selection stays, nothing changes
        let (mut t, mut all) = (w("keep"), true);
        assert!(!paste(&mut t, &mut all, "\r\n") && s(&t) == "keep" && all);
        // the limit, and a pair that does not fit is left out whole
        let (mut t, mut all) = (vec![], false);
        paste(&mut t, &mut all, &"x".repeat(MAX - 1));
        paste(&mut t, &mut all, "\u{1F600}");
        assert_eq!(t.len(), MAX - 1);
        paste(&mut t, &mut all, "yz");
        assert_eq!(t.len(), MAX);
    }
}
