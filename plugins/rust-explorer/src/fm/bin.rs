//! The Recycle Bin as a place of the window (`::bin`, like This PC): its rows are the deleted items, with where they came from and when;
//! the search box filters them; Restore, Restore all, Delete permanently and Empty are in the menus, on Delete and on the preview's
//! button. What changes the bin is done by a worker of the [`Backend`] (`Do::BinRestore`, `BinPurge`, `BinEmpty`) and the window is told
//! how it went ([`Fm::bin_done`]), then lists the bin again: it is not watched.
use std::path::PathBuf;

use winrust_common::{t, tf};
use winrust_ui::{
    frame::Cx,
    widgets::overlay::{Dialog, MenuItem},
};

use super::{
    backend::{BinDone, BinItem, BinOp, Do},
    model::{Fm, TAG_BIN_EMPTY, TAG_BIN_PURGE, TAG_PURGE},
    text,
};
use crate::Row;

// the choices of the menus (the folder's menu counts from 40 and an item's from 16, clear of the others)
pub const F_BIN_RESTORE_ALL: usize = 40;
pub const F_BIN_EMPTY: usize = 41;
pub const I_BIN_RESTORE: usize = 16;

const RESTORE_IC: &str = "M4 12a8 8 0 1 0 2.5-5.8M4 4v5h5";
const DEL_IC: &str = "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13";

/// Puts the items in the order of the header: 0 name, 1 where from, 2 when deleted, 3 size (the ties go by name, then by file).
pub fn sort_bin(v: &mut [BinItem], (col, asc): (usize, bool)) {
    v.sort_by(|a, b| {
        let (na, nb) = (a.name(), b.name());
        let o = match col {
            1 => a.from().to_lowercase().cmp(&b.from().to_lowercase()),
            2 => a.deleted.cmp(&b.deleted),
            3 => a.size.cmp(&b.size),
            _ => crate::natural::natural_cmp(&na, &nb),
        };
        (if asc { o } else { o.reverse() }).then_with(|| crate::natural::natural_cmp(&na, &nb)).then_with(|| a.info.cmp(&b.info))
    });
}

/// What the toast says of a batch: the first failure (and how many more), or what was done.
#[must_use]
pub fn done_text(d: &BinDone) -> String {
    if let Some((name, why)) = d.failed.first() {
        let more = d.failed.len() - 1;
        let tail = if more > 0 { tf!(" (и ещё {})", " (and {} more)", ja: " (他 {} 件)", pt: " (e mais {})", zh: "（还有 {} 项）", more) } else { String::new() };
        let head = if d.op == BinOp::Restore {
            tf!("Не удалось восстановить «{}»: {}", "Couldn\u{2019}t restore \u{201C}{}\u{201D}: {}", ja: "「{}」を元に戻せません: {}", pt: "Não foi possível restaurar \u{201C}{}\u{201D}: {}", zh: "无法还原「{}」：{}", name, why)
        } else {
            tf!("Не удалось удалить «{}»: {}", "Couldn\u{2019}t delete \u{201C}{}\u{201D}: {}", ja: "「{}」を削除できません: {}", pt: "Não foi possível excluir \u{201C}{}\u{201D}: {}", zh: "无法删除「{}」：{}", name, why)
        };
        format!("{head}{tail}")
    } else {
        match (d.op, d.done) {
            (_, 0) => t!("Корзина уже пуста", "Nothing left to do", ja: "対象の項目はありません", pt: "Nada a fazer", zh: "没有可处理的项目").to_string(),
            (BinOp::Restore, 1) => tf!("Восстановлено: «{}»", "Restored \u{201C}{}\u{201D}", ja: "「{}」を元に戻しました", pt: "\u{201C}{}\u{201D} restaurado", zh: "已还原「{}」", d.first),
            (BinOp::Restore, n) => tf!("Восстановлено: {}", "{} restored", ja: "{} を元に戻しました", pt: "{} restaurados", zh: "已还原 {}", text::items(n)),
            (BinOp::Purge, 1) => tf!("«{}» удалён навсегда", "\u{201C}{}\u{201D} deleted permanently", ja: "「{}」を完全に削除しました", pt: "\u{201C}{}\u{201D} excluído permanentemente", zh: "已永久删除「{}」", d.first),
            (BinOp::Purge, n) => tf!("Удалено навсегда: {}", "{} deleted permanently", ja: "{} を完全に削除しました", pt: "{} excluídos permanentemente", zh: "已永久删除 {}", text::items(n)),
            (BinOp::Empty, _) => tf!("Корзина очищена · освобождено {}", "Recycle Bin emptied \u{00B7} {} freed", ja: "ごみ箱を空にしました · {} 解放", pt: "Lixeira esvaziada \u{00B7} {} liberados", zh: "回收站已清空 · 释放 {}", crate::size_text(d.bytes)),
        }
    }
}

impl Fm {
    /// The rows of the bin: what the filter leaves of everything in it, in the order of the header (`bin` is made beside them: one
    /// item to a row). A row is called by the item's `$I` file, which is what names the item to the machine.
    pub fn bin_rows(&mut self) -> Vec<Row> {
        let q = self.bin_filter.clone();
        let mut v: Vec<BinItem> = self.bin_all.iter().filter(|i| crate::recycle::matches(i, &q)).cloned().collect();
        sort_bin(&mut v, self.sort);
        self.bin = v;
        self.bin.iter().map(|i| Row { name: i.info.to_string_lossy().into_owned(), dir: i.dir, size: i.size, time: i.deleted, icon: -1, hdr: false }).collect()
    }

    /// The status line: "5 275 items · 12.4 GB", the count of what the filter leaves, or that the bin is empty.
    #[must_use]
    pub fn bin_status(&self) -> String {
        let (shown, all) = (self.bin.len(), self.bin_all.len());
        if all == 0 {
            return t!("Пусто", "Empty", ja: "空", pt: "Vazia", zh: "空").into();
        }
        if shown != all {
            return tf!("Найдено: {} из {}", "{} of {} items", ja: "{} / {} 個の項目", pt: "{} de {} itens", zh: "{} / {} 个项目", shown, all);
        }
        format!("{} \u{00B7} {}", text::items(all), crate::size_text(self.bin_all.iter().map(|i| i.size).sum()))
    }

    /// What the search box asks of the bin is not empty.
    #[must_use]
    pub fn bin_filtering(&self) -> bool {
        !self.bin_filter.trim().is_empty()
    }

    /// The box was typed in (or cleared): the bin shows what matches, and keeps what was picked.
    pub fn bin_set_filter(&mut self, q: &str, cx: &mut Cx) {
        let q = q.trim();
        if q == self.bin_filter {
            return;
        }
        self.bin_filter = q.to_string();
        self.resort(cx);
        self.list.shown = None;
    }

    /// The box was edited: the filter follows the text as it is typed.
    pub fn bin_follow_box(&mut self, cx: &mut Cx) {
        if self.at_bin() {
            let q = self.srch.text.clone();
            self.bin_set_filter(&q, cx);
        }
    }

    /// The items of the picked rows (their `$I` files).
    #[must_use]
    pub fn bin_selected(&self) -> Vec<PathBuf> {
        let mut idx: Vec<usize> = self.list.sel.iter().copied().filter(|&i| i < self.bin.len()).collect();
        idx.sort_unstable();
        idx.into_iter().map(|i| self.bin[i].info.clone()).collect()
    }

    /// What a drag of the picked rows carries: their `$R` files, those of the drive of the row pressed (the shell makes one drag of the
    /// items of one folder, and the bin of each drive is one).
    #[must_use]
    pub fn bin_drag_paths(&self, pressed: usize) -> Vec<PathBuf> {
        let Some(from) = self.bin.get(pressed).and_then(|i| i.data.parent()) else { return Vec::new() };
        let mut idx: Vec<usize> = self.list.sel.iter().copied().filter(|&i| i < self.bin.len()).collect();
        idx.sort_unstable();
        idx.into_iter().map(|i| &self.bin[i].data).filter(|d| d.parent() == Some(from)).cloned().collect()
    }

    /// The row an item is shown in the preview as: its name, with where it was and when it went.
    #[must_use]
    pub fn bin_facts(&self, i: usize) -> Vec<(String, String)> {
        let Some(it) = self.bin.get(i) else { return Vec::new() };
        let mut v = vec![(t!("Размер", "Size", ja: "サイズ", pt: "Tamanho", zh: "大小").to_string(), crate::size_text(it.size))];
        v.push((t!("Удалён", "Deleted", ja: "削除日時", pt: "Excluído", zh: "删除时间").to_string(), text::long_date(it.deleted, self.clock)));
        v.push((t!("Где был", "Was in", ja: "元の場所", pt: "Estava em", zh: "原位置").to_string(), it.from()));
        v
    }

    // -----------------------------------------------------------------------------------------------------------------
    // what is done

    /// Restore: the picked items, or with `all` everything the bin shows now (what the filter leaves).
    pub fn bin_restore(&mut self, all: bool) {
        let ids = if all { self.bin.iter().map(|i| i.info.clone()).collect() } else { self.bin_selected() };
        if !ids.is_empty() {
            self.be.run(self.hwnd, Do::BinRestore(ids));
        }
    }

    /// Delete permanently asks first, with the button that cancels the one that has the focus.
    pub fn bin_purge_ask(&mut self, cx: &mut Cx) {
        let ids = self.bin_selected();
        if ids.is_empty() {
            return;
        }
        let name = if let [one] = ids.as_slice() { self.bin.iter().find(|i| i.info == *one).map(BinItem::name) } else { None };
        self.ask_for_good(TAG_BIN_PURGE, ids, name, cx);
    }

    /// The question before anything is deleted for good: `ids` are what goes when the red button answers it with `tag` (items of the
    /// bin, or files of a folder for Shift+Del), `name` is the one item's name.
    pub fn ask_for_good(&mut self, tag: u32, ids: Vec<PathBuf>, name: Option<String>, cx: &mut Cx) {
        let title = match &name {
            Some(n) => tf!("Удалить «{}» навсегда?", "Delete \u{201C}{}\u{201D} permanently?", ja: "「{}」を完全に削除しますか?", pt: "Excluir \u{201C}{}\u{201D} permanentemente?", zh: "永久删除「{}」？", n),
            None => tf!("Удалить навсегда: {}?", "Delete {} permanently?", ja: "{} を完全に削除しますか?", pt: "Excluir {} permanentemente?", zh: "永久删除 {}？", text::items(ids.len())),
        };
        let body = t!("Восстановить их потом не получится.", "They are gone for good: this can\u{2019}t be undone.", ja: "元に戻すことはできません。", pt: "Eles serão perdidos para sempre: isso não pode ser desfeito.", zh: "它们将被彻底删除，无法撤销。");
        self.bin_ask = ids;
        cx.dialog(tag, Dialog::new(title, body, &[t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"), t!("Удалить навсегда", "Delete permanently", ja: "完全に削除", pt: "Excluir permanentemente", zh: "永久删除")]).icon(DEL_IC, true));
    }

    /// Empty the Recycle Bin asks first, and says how much goes.
    pub fn bin_empty_ask(&mut self, cx: &mut Cx) {
        if self.bin_all.is_empty() {
            return;
        }
        // what the question is about is these: what is deleted when it is answered is these and no others
        self.bin_ask = self.bin_all.iter().map(|i| i.info.clone()).collect();
        let total: u64 = self.bin_all.iter().map(|i| i.size).sum();
        let body = tf!("{} ({}) будут удалены навсегда. Это нельзя отменить.", "{} ({}) will be deleted permanently. This can\u{2019}t be undone.", ja: "{} ({}) が完全に削除されます。元に戻すことはできません。", pt: "{} ({}) serão excluídos permanentemente. Isso não pode ser desfeito.", zh: "{}（{}）将被永久删除，无法撤销。", text::items(self.bin_all.len()), crate::size_text(total));
        cx.dialog(TAG_BIN_EMPTY, Dialog::new(t!("Очистить корзину?", "Empty the Recycle Bin?", ja: "ごみ箱を空にしますか?", pt: "Esvaziar a Lixeira?", zh: "清空回收站？"), body, &[t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"), t!("Очистить корзину", "Empty Recycle Bin", ja: "ごみ箱を空にする", pt: "Esvaziar Lixeira", zh: "清空回收站")]).icon(DEL_IC, true));
    }

    /// A dialog of the bin was answered: only the second button (the red one) does it.
    pub fn bin_dialog(&mut self, tag: u32, choice: usize) {
        let ids = std::mem::take(&mut self.bin_ask);
        if choice != 1 {
            return;
        }
        match tag {
            TAG_BIN_PURGE if !ids.is_empty() => self.be.run(self.hwnd, Do::BinPurge(ids)),
            TAG_BIN_EMPTY if !ids.is_empty() => self.be.run(self.hwnd, Do::BinEmpty(ids)),
            TAG_PURGE if !ids.is_empty() => self.be.run(self.hwnd, Do::Purge { paths: ids, dir: self.dir.clone() }),
            _ => {}
        }
    }

    /// The worker is done: the toast says how it went, and the bin is listed again.
    pub fn bin_done(&mut self, d: &BinDone, cx: &mut Cx) {
        let msg = done_text(d);
        cx.toast(msg, None);
        self.reload(cx);
    }

    // -----------------------------------------------------------------------------------------------------------------
    // menus

    /// The menu of the picked rows.
    #[must_use]
    pub fn bin_item_items(&self) -> Vec<MenuItem> {
        vec![
            MenuItem::new(t!("Восстановить", "Restore", ja: "元に戻す", pt: "Restaurar", zh: "还原")).icon(RESTORE_IC).value(I_BIN_RESTORE),
            MenuItem::sep(),
            MenuItem::new(t!("Удалить навсегда", "Delete permanently", ja: "完全に削除", pt: "Excluir permanentemente", zh: "永久删除")).icon(DEL_IC).kbd("Del").danger().value(super::ops::I_DELETE),
        ]
    }

    /// What the bin's own menu starts with: Restore all (what the filter leaves, when there is one) and Empty Recycle Bin, which says
    /// that the bin is empty when it is, as the bar's menu for the bin on the desktop does.
    #[must_use]
    pub fn bin_actions(&self) -> Vec<MenuItem> {
        let some = !self.bin.is_empty();
        let all = if self.bin_filtering() { t!("Восстановить найденное", "Restore found", ja: "見つかった項目を元に戻す", pt: "Restaurar encontrados", zh: "还原找到的项目") } else { t!("Восстановить всё", "Restore all", ja: "すべて元に戻す", pt: "Restaurar tudo", zh: "全部还原") };
        let mut empty = MenuItem::new(if self.bin_all.is_empty() { t!("Корзина пуста", "Recycle Bin is empty", ja: "ごみ箱は空です", pt: "A Lixeira está vazia", zh: "回收站为空") } else { t!("Очистить корзину", "Empty Recycle Bin", ja: "ごみ箱を空にする", pt: "Esvaziar Lixeira", zh: "清空回收站") }).icon(DEL_IC).value(F_BIN_EMPTY);
        if self.bin_all.is_empty() {
            empty = empty.disabled(true);
        } else {
            empty = empty.danger().kbd(text::items(self.bin_all.len()));
        }
        vec![MenuItem::new(all).icon(RESTORE_IC).disabled(!some).value(F_BIN_RESTORE_ALL), empty]
    }
}
