//! What the Search page's lines do: the folder chooser, the drive picked from the list, the name typed in the field, a rule removed.
//! The rules live in `search-exclude.txt` (excl.rs); every change is written at once, and the search reads the file on every query.

use super::*;
use crate::excl;

/// The key of the line that holds the name field (an error stands under it).
const NAME_KEY: &str = "ex-add-name";

impl Settings {
    /// Leaves `value` out of search: it is written to the file, and the page says so (or why not). `typed`: it came from the name
    /// field, which then empties, and a refusal stands under it (otherwise in the toast).
    fn excl_add(&mut self, value: &str, typed: bool, cx: &mut Cx) {
        let o = os();
        match excl::add(&o.excl_text(), value) {
            Ok((text, shown)) => {
                if o.excl_save(&text) {
                    if typed {
                        self.fields.excl.set_text("");
                        self.field_err.clear();
                    }
                    self.say(excl::added_text(&shown), cx);
                } else {
                    self.say(excl::save_failed(), cx);
                }
            }
            Err(e) => {
                let msg = excl::error_text(&e);
                if typed {
                    self.fail(NAME_KEY, msg);
                } else {
                    self.say(msg, cx);
                }
            }
        }
        self.read_page();
        cx.invalidate();
    }

    /// "Add" or Enter in the name field.
    pub(super) fn excl_add_typed(&mut self, cx: &mut Cx) {
        let v = self.fields.excl.text.clone();
        self.excl_add(&v, true, cx);
    }

    /// "Add a folder…": the folder chooser; a folder that was picked is left out.
    pub(super) fn excl_folder(&mut self, cx: &mut Cx) {
        if let Some(dir) = os().excl_pick_folder(self.hwnd) {
            self.excl_add(&dir, false, cx);
        }
    }

    /// Entry `i` of the list of drives that are not left out yet.
    pub(super) fn excl_drive(&mut self, i: usize, cx: &mut Cx) {
        if let Some(d) = excl::free().get(i) {
            self.excl_add(&format!("{d}:"), false, cx);
        }
    }

    /// "Remove" on a rule: its lines go from the file, every other line stays.
    pub(super) fn excl_remove(&mut self, rule: &str, cx: &mut Cx) {
        let o = os();
        if o.excl_save(&excl::remove(&o.excl_text(), rule)) {
            self.say(excl::removed_text(rule), cx);
        } else {
            self.say(excl::save_failed(), cx);
        }
        self.read_page();
        cx.invalidate();
    }
}
