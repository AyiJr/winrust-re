//! Delete forever: the panel drawn inside the card, its worker (count, wipe, registry backup and sweep) and its texts.

use super::*;

// Drawn inside the card, in three stages, never touching anything before the user has seen the list:
//   Scanning  count the files, find the registry entries (read-only, on a thread)
//   Confirm   show all of it; Cancel is the default button
//   Working   delete the files; only if every one is gone: back up the registry entries to a .reg, then remove them
//   Done      what happened, with the backup file one click away

pub(crate) const WM_PURGE: u32 = WM_APP + 7; // lParam = Box<Purge> from a worker thread
pub(crate) const PANEL_H: i32 = 300;
pub(crate) const LIST_MAX: usize = 4;

pub(crate) enum Purge {
    Scanning(String),
    Confirm { path: String, files: u64, bytes: u64, hits: Vec<regsweep::Hit>, hot: usize }, // hot: 0 Cancel, 1 Delete
    Working(String),
    Done { path: String, title: String, lines: Vec<String>, ok: bool, backup: Option<String>, hot: usize }, // hot: 0 Close, 1 Show backup
}

pub(crate) fn post(h: isize, p: Purge) {
    unsafe { PostMessageW(h as HWND, WM_PURGE, 0, Box::into_raw(Box::new(p)) as isize) };
}

/// (files, bytes) under `p`; links are counted, never followed.
pub(crate) fn measure(p: &std::path::Path) -> (u64, u64) {
    use std::os::windows::fs::MetadataExt;
    let Ok(m) = fs::symlink_metadata(p) else { return (0, 0) };
    if m.file_attributes() & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != FILE_ATTRIBUTE_DIRECTORY {
        return (1, m.len());
    }
    fs::read_dir(p).map_or((0, 0), |rd| rd.flatten().map(|e| measure(&e.path())).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)))
}

/// Deletes `p` bottom-up, carrying on past failures. Read-only files are unlocked first; junctions and
/// symlinks are removed as links (what they point to is never touched). Returns what could not be removed.
pub(crate) fn wipe(p: &std::path::Path, failed: &mut Vec<String>) {
    use std::os::windows::fs::MetadataExt;
    let m = match fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return, // already gone
        // access denied and the like: the file may well still be there, and its registry references must not be removed
        Err(e) => return failed.push(format!("{}  ({})", p.display(), e.kind())),
    };
    let attrs = m.file_attributes();
    let (dir, link) = (attrs & FILE_ATTRIBUTE_DIRECTORY != 0, attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0);
    let before = failed.len();
    if dir && !link {
        if let Ok(rd) = fs::read_dir(p) {
            for e in rd.flatten() {
                wipe(&e.path(), failed);
            }
        }
        if failed.len() > before {
            return; // a child stayed, so the folder cannot go either; the child is already reported
        }
    }
    if !link && m.permissions().readonly() {
        let mut perm = m.permissions();
        #[allow(clippy::permissions_set_readonly_false)] // Windows only: this clears the read-only attribute, nothing more
        perm.set_readonly(false);
        let _ = fs::set_permissions(p, perm);
    }
    if let Err(e) = if dir { fs::remove_dir(p) } else { fs::remove_file(p) } {
        failed.push(format!("{}  ({})", p.display(), e.kind()));
    }
}

pub(crate) fn size_text(b: u64) -> String {
    let (v, u) = match b {
        0..1024 => return format!("{b} B"),
        1024..1_048_576 => (b as f64 / 1024.0, "KB"),
        1_048_576..1_073_741_824 => (b as f64 / 1_048_576.0, "MB"),
        _ => (b as f64 / 1_073_741_824.0, "GB"),
    };
    format!("{v:.1} {u}")
}

/// "3 файла", "3 files", "3 ファイル", "3 arquivos", "3 个文件": Russian needs three forms, the others one.
pub(crate) fn count_text(n: usize, ru: (&str, &str, &str), en: &str, ja: &str, pt: &str, zh: &str) -> String {
    match winrust_common::lang!() {
        winrust_common::Lang::Ru => format!("{n} {}", match (n % 10, n % 100) {
            (1, x) if x != 11 => ru.0,
            (2..=4, x) if !(12..=14).contains(&x) => ru.1,
            _ => ru.2,
        }),
        winrust_common::Lang::Ja => format!("{n} {ja}"),
        winrust_common::Lang::Pt => format!("{n} {pt}"),
        winrust_common::Lang::Zh => format!("{n} {zh}"),
        winrust_common::Lang::En => format!("{n} {en}{}", if n == 1 { "" } else { "s" }),
    }
}

pub(crate) fn files_text(n: usize) -> String {
    count_text(n, ("файл", "файла", "файлов"), "file", "ファイル", "arquivo", "个文件")
}

pub(crate) fn items_text(n: usize) -> String {
    count_text(n, ("элемент", "элемента", "элементов"), "item", "項目", "item", "个项目")
}

pub(crate) fn entries_text(n: usize) -> String {
    count_text(n, ("запись", "записи", "записей"), "registry entry", "エントリ", "entrada", "个注册表项")
}

pub(crate) fn results_text(n: usize) -> String {
    count_text(n, ("результат", "результата", "результатов"), "result", "件", "resultado", "个结果")
}

/// %LOCALAPPDATA%\rs-search\registry-backups\2026-11-15 10-42-07  name.reg
pub(crate) fn backup_path(p: &str) -> std::path::PathBuf {
    let mut t = unsafe { zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    let t: windows_sys::Win32::Foundation::SYSTEMTIME = t;
    let name: String = p.rsplit('\\').next().unwrap_or("item").chars().map(|c| if c.is_alphanumeric() || " .-_".contains(c) { c } else { '_' }).take(60).collect();
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| std::env::temp_dir().display().to_string());
    std::path::Path::new(&base)
        .join(r"rs-search\registry-backups")
        .join(format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}  {name}.reg", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond))
}

pub(crate) unsafe fn set_purge(h: HWND, p: Option<Purge>) {
    st(|s| {
        s.menu = None;
        s.purge = p;
        s.th = target_height(s);
    });
    start_anim(h);
    InvalidateRect(h, null(), 0);
}

pub(crate) unsafe fn begin_purge(h: HWND, p: &str) {
    set_purge(h, Some(Purge::Scanning(p.into())));
    let (hw, path) = (h as isize, p.to_string());
    std::thread::spawn(move || {
        let (files, bytes) = measure(std::path::Path::new(&path));
        let hits = regsweep::scan(&path);
        post(hw, Purge::Confirm { path, files, bytes, hits, hot: 0 });
    });
}

pub(crate) unsafe fn run_purge(h: HWND) {
    let Some((path, hits)) = st(|s| match s.purge.take() {
        Some(Purge::Confirm { path, hits, .. }) => Some((path, hits)),
        other => {
            s.purge = other;
            None
        }
    }) else {
        return;
    };
    set_purge(h, Some(Purge::Working(path.clone())));
    let hw = h as isize;
    std::thread::spawn(move || {
        let (files, bytes) = measure(std::path::Path::new(&path));
        let mut failed = Vec::new();
        wipe(std::path::Path::new(&path), &mut failed);
        let done = |title: &str, lines: Vec<String>, ok: bool, backup: Option<String>| Purge::Done { path: path.clone(), title: title.into(), lines, ok, backup, hot: 0 };
        if !failed.is_empty() {
            let mut lines = vec![winrust_common::tf!("{} не удалось удалить (используется или нет доступа):", "{} could not be removed (in use or access denied):", ja: "{} を削除できませんでした（使用中またはアクセス拒否）:", pt: "{} não puderam ser removidos (em uso ou acesso negado):", zh: "{} 无法删除（正在使用或拒绝访问）：", items_text(failed.len()))];
            lines.extend(failed.iter().take(3).cloned());
            if failed.len() > 3 {
                lines.push(winrust_common::tf!("… и ещё {}", "... and {} more", ja: "…ほか {} 件", pt: "... e mais {}", zh: "……另有 {} 项", failed.len() - 3));
            }
            lines.push(winrust_common::t!("Реестр не тронут. Закройте использующую их программу и попробуйте снова.", "The registry was not touched. Close the program using them and try again.", ja: "レジストリは変更していません。使用中のプログラムを閉じて、もう一度お試しください。", pt: "O registro não foi alterado. Feche o programa que os usa e tente de novo.", zh: "未改动注册表。请关闭正在使用它们的程序后重试。").into());
            return post(hw, done(winrust_common::t!("Часть файлов осталась", "Some files are still there", ja: "一部のファイルが残っています", pt: "Alguns arquivos ainda estão lá", zh: "仍有部分文件未删除"), lines, false, None));
        }
        let mut lines = vec![winrust_common::tf!("{} удалено ({})", "{} removed ({})", ja: "{} 削除しました ({})", pt: "{} removidos ({})", zh: "已删除 {}（{}）", files_text(files as usize), size_text(bytes))];
        if hits.is_empty() {
            lines.push(winrust_common::t!("В реестре нет записей, указывающих на него.", "No registry entries pointed to it.", ja: "これを指すレジストリ エントリはありません。", pt: "Nenhuma entrada do registro apontava para ele.", zh: "没有指向它的注册表项。").into());
            return post(hw, done(winrust_common::t!("Удалено", "Deleted", ja: "削除しました", pt: "Excluído", zh: "已删除"), lines, true, None));
        }
        let bak = backup_path(&path);
        if let Err(e) = regsweep::backup(&hits, &bak) {
            lines.push(winrust_common::tf!("Реестр не тронут: не удалось записать копию ({}).", "Registry left as is: the backup could not be written ({}).", ja: "レジストリはそのままです: バックアップを書き込めませんでした ({}).", pt: "Registro mantido: não foi possível gravar o backup ({}).", zh: "注册表未改动：备份写入失败（{}）。", e));
            return post(hw, done(winrust_common::t!("Удалено, реестр сохранён", "Deleted, registry kept", ja: "削除しました（レジストリは保持）", pt: "Excluído, registro mantido", zh: "已删除，注册表保留"), lines, false, None));
        }
        let r = regsweep::delete(&hits);
        lines.push(winrust_common::tf!("Удалено: {}", "{} removed", ja: "{} 削除", pt: "{} removidas", zh: "已删除 {}", entries_text(r.removed)));
        if r.denied > 0 {
            lines.push(winrust_common::tf!("{} требуют прав администратора и оставлены как есть", "{} need administrator rights and were left in place", ja: "{} は管理者権限が必要なため残しました", pt: "{} exigem direitos de administrador e foram mantidas", zh: "{} 需要管理员权限，已保留", entries_text(r.denied)));
        }
        post(hw, done(winrust_common::t!("Удалено", "Deleted", ja: "削除しました", pt: "Excluído", zh: "已删除"), lines, r.denied == 0, Some(bak.display().to_string())));
    });
}

/// Enter / click on the panel's button `i`.
pub(crate) unsafe fn purge_press(h: HWND, i: usize) {
    let action = st(|s| match &s.purge {
        Some(Purge::Confirm { .. }) => Some(if i == 1 { 1 } else { 0 }),
        Some(Purge::Done { backup, .. }) => Some(if i == 1 && backup.is_some() { 2 } else { 3 }),
        _ => None,
    });
    match action {
        Some(1) => run_purge(h),
        Some(2) => {
            let b = st(|s| match &s.purge {
                Some(Purge::Done { backup, .. }) => backup.clone(),
                _ => None,
            });
            if let Some(b) = b {
                hide(h);
                winrust_common::reveal(&b);
            }
        }
        Some(_) => close_purge(h),
        None => {}
    }
}

/// Closes the panel; a path that is gone also leaves the result list.
pub(crate) unsafe fn close_purge(h: HWND) {
    st(|s| {
        if let Some(Purge::Done { path, .. }) = &s.purge
            && fs::symlink_metadata(path).is_err()
        {
            let p = path.clone();
            s.results.retain(|r| *r != p);
            s.sel = s.sel.min(s.results.len().saturating_sub(1));
            s.top = s.top.min(s.sel);
        }
    });
    set_purge(h, None);
}

/// Button rectangles of the panel (client px): [left one, right one]; the right one may be absent.
pub(crate) fn purge_buttons(s: &St) -> Vec<(i32, i32, i32, i32)> {
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let (w, bottom) = (p(W), p(INPUT_H + PAD + PANEL_H));
    let (bw, bh) = (p(150), p(36));
    let (t, b) = (bottom - p(20) - bh, bottom - p(20));
    let right = (w - p(22) - bw, t, w - p(22), b);
    let left = (right.0 - p(10) - p(110), t, right.0 - p(10), b);
    match &s.purge {
        Some(Purge::Confirm { .. }) => vec![left, right],
        Some(Purge::Done { backup: Some(_), .. }) => vec![left, right],
        Some(Purge::Done { .. }) => vec![(w - p(22) - p(110), t, w - p(22), b)],
        _ => vec![],
    }
}

pub(crate) fn purge_hit(x: i32, y: i32) -> Option<usize> {
    st(|s| purge_buttons(s).iter().position(|&(l, t, r, b)| x >= l && x < r && y >= t && y < b))
}

/// What the purge panel shows, snapshotted for one paint.
pub(crate) struct PView {
    glyph: (&'static str, Rgb),
    title: (String, Rgb),
    path: String,
    lines: Vec<(String, Rgb, bool)>, // text, colour, small
    note: String,
    buttons: Vec<Button>,
}

type Button = ((i32, i32, i32, i32), &'static str, bool, bool); // rect, label, danger, hot

pub(crate) fn purge_view(s: &St) -> Option<PView> {
    let rects = purge_buttons(s);
    let btn = |labels: &[(&'static str, bool)], hot: usize| rects.iter().zip(labels).enumerate().map(|(i, (r, (l, d)))| (*r, *l, *d, i == hot)).collect::<Vec<_>>();
    Some(match s.purge.as_ref()? {
        Purge::Scanning(path) => PView {
            glyph: ("\u{E721}", c_dim()),
            title: (winrust_common::t!("Проверяю, что будет удалено…", "Checking what will be removed\u{2026}", ja: "削除される内容を確認しています…", pt: "Verificando o que será removido…", zh: "正在检查要删除的内容…").into(), c_text()),
            path: path.clone(),
            lines: vec![(winrust_common::t!("Считаю файлы и ищу записи в реестре. Пока ничего не удалено.", "Counting files and searching the registry. Nothing is deleted yet.", ja: "ファイルを数え、レジストリを検索しています。まだ何も削除していません。", pt: "Contando arquivos e procurando no registro. Nada foi excluído ainda.", zh: "正在统计文件并搜索注册表，尚未删除任何内容。").into(), c_dim(), false)],
            note: String::new(),
            buttons: vec![],
        },
        Purge::Working(path) => PView {
            glyph: ("\u{E74D}", DANGER),
            title: (winrust_common::t!("Удаляю…", "Deleting\u{2026}", ja: "削除しています…", pt: "Excluindo…", zh: "正在删除…").into(), c_text()),
            path: path.clone(),
            lines: vec![(winrust_common::t!("Esc скроет карточку; результат появится при следующем Alt+Space.", "Esc hides this card; the result waits for the next Alt+Space.", ja: "Esc でこのカードを閉じます。結果は次回の Alt+Space で表示されます。", pt: "Esc oculta este cartão; o resultado aparece no próximo Alt+Space.", zh: "按 Esc 隐藏此卡片，结果会在下次 Alt+Space 时显示。").into(), c_dim(), false)],
            note: String::new(),
            buttons: vec![],
        },
        Purge::Confirm { path, files, bytes, hits, hot } => {
            let mut lines = vec![(format!("{}  \u{00B7}  {}", files_text(*files as usize), size_text(*bytes)), c_text(), false)];
            if hits.is_empty() {
                lines.push((winrust_common::t!("В реестре нет записей, указывающих на него.", "No registry entries point to it.", ja: "これを指すレジストリ エントリはありません。", pt: "Nenhuma entrada do registro aponta para ele.", zh: "没有指向它的注册表项。").into(), c_dim(), false));
            } else {
                lines.push((winrust_common::tf!("{} указывают на него и будут удалены:", "{} point to it and will be removed:", ja: "{} がこれを指しており、削除されます:", pt: "{} apontam para ele e serão removidas:", zh: "{} 指向它，将被删除：", entries_text(hits.len())), c_dim(), false));
                lines.extend(hits.iter().take(LIST_MAX).map(|h| (h.describe(), c_faint(), true)));
                if hits.len() > LIST_MAX {
                    lines.push((winrust_common::tf!("+ ещё {}", "+ {} more", ja: "ほか {} 件", pt: "+ {} mais", zh: "另有 {} 项", hits.len() - LIST_MAX), c_faint(), true));
                }
            }
            PView {
                glyph: ("\u{E74D}", DANGER),
                title: (winrust_common::t!("Удалить навсегда?", "Delete forever?", ja: "完全に削除しますか?", pt: "Excluir para sempre?", zh: "永久删除？").into(), DANGER),
                path: path.clone(),
                lines,
                note: if hits.is_empty() {
                    winrust_common::t!("Файлы минуют корзину, восстановить их будет нельзя.", "Files skip the Recycle Bin and cannot be restored.", ja: "ファイルはごみ箱を経由せず、復元できません。", pt: "Os arquivos não vão para a Lixeira e não podem ser restaurados.", zh: "文件不会进入回收站，且无法恢复。").into()
                } else {
                    winrust_common::t!("Файлы минуют корзину. Записи реестра сначала сохраняются в резервную копию .reg.", "Files skip the Recycle Bin. Registry entries are saved to a .reg backup first.", ja: "ファイルはごみ箱を経由しません。レジストリ エントリは先に .reg バックアップへ保存されます。", pt: "Os arquivos não vão para a Lixeira. As entradas do registro são salvas antes em um backup .reg.", zh: "文件不会进入回收站。注册表项会先保存为 .reg 备份。").into()
                },
                buttons: btn(&[
                    (winrust_common::t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"), false),
                    (winrust_common::t!("Удалить навсегда", "Delete forever", ja: "完全に削除", pt: "Excluir para sempre", zh: "永久删除"), true),
                ], *hot),
            }
        }
        Purge::Done { path, title, lines, ok, backup, hot } => PView {
            glyph: if *ok { ("\u{E73E}", c_accent()) } else { ("\u{E7BA}", DANGER) },
            title: (title.clone(), if *ok { c_text() } else { DANGER }),
            path: path.clone(),
            lines: lines.iter().enumerate().map(|(i, l)| (l.clone(), if i == 0 { c_text() } else { c_dim() }, false)).collect(),
            note: backup.as_ref().map_or(String::new(), |b| winrust_common::tf!("Копия (двойной щелчок — восстановить): {}", "Backup (double-click to restore): {}", ja: "バックアップ（ダブルクリックで復元）: {}", pt: "Backup (clique duplo para restaurar): {}", zh: "备份（双击可还原）：{}", b)),
            buttons: if backup.is_some() {
                btn(&[
                    (winrust_common::t!("Закрыть", "Close", ja: "閉じる", pt: "Fechar", zh: "关闭"), false),
                    (winrust_common::t!("Показать копию", "Show backup", ja: "バックアップを表示", pt: "Mostrar backup", zh: "显示备份"), false),
                ], *hot)
            } else {
                btn(&[(winrust_common::t!("Закрыть", "Close", ja: "閉じる", pt: "Fechar", zh: "关闭"), false)], 0)
            },
        },
    })
}

pub(crate) unsafe fn draw_purge(dc: HDC, w: i32, v: &View, pv: &PView) {
    let s = v.scale;
    let p = |x: i32| (x as f32 * s).round() as i32;
    let top = p(INPUT_H + PAD);
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    for ((l, t, r, b), _, danger, hot) in &pv.buttons {
        let (rad, l, t, bw, bh) = (8.0 * s, *l as f32, *t as f32, (*r - *l) as f32, (*b - *t) as f32);
        if *danger {
            // the destructive button stays an outline until it is the chosen one
            round_rect(g, l, t, bw, bh, rad, DANGER);
            if !*hot {
                round_rect(g, l + 1.5 * s, t + 1.5 * s, bw - 3.0 * s, bh - 3.0 * s, rad - 1.5 * s, c_bg());
            }
        } else {
            round_rect(g, l, t, bw, bh, rad, if *hot { c_menu_hot() } else { c_menu_bg() });
        }
    }
    GdipDeleteGraphics(g);
    let left = p(58);
    text(dc, v.fonts[F_ICON], pv.glyph.1, RECT { left: p(22), top: top + p(12), right: p(52), bottom: top + p(40) }, pv.glyph.0, DT_SINGLELINE | DT_VCENTER);
    text(dc, v.fonts[F_NAME], pv.title.1, RECT { left, top: top + p(12), right: w - p(22), bottom: top + p(40) }, &pv.title.0, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    text(dc, v.fonts[F_PATH], c_dim(), RECT { left, top: top + p(40), right: w - p(22), bottom: top + p(60) }, &pv.path, DT_SINGLELINE | DT_PATH_ELLIPSIS);
    let mut y = top + p(74);
    for (line, c, small) in &pv.lines {
        let hgt = p(if *small { 18 } else { 22 });
        let (font, indent) = if *small { (v.fonts[F_HINT], p(12)) } else { (v.fonts[F_PATH], 0) };
        text(dc, font, *c, RECT { left: left + indent, top: y, right: w - p(22), bottom: y + hgt }, line, DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS);
        y += hgt;
    }
    let bottom = top + p(PANEL_H);
    if !pv.note.is_empty() {
        text(dc, v.fonts[F_HINT], c_faint(), RECT { left: p(22), top: bottom - p(20 + 36 + 30), right: w - p(22), bottom: bottom - p(20 + 36 + 8) }, &pv.note, DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS);
    }
    for ((l, t, r, b), label, danger, hot) in &pv.buttons {
        let c = if *danger && *hot { (20, 20, 24) } else if *danger { DANGER } else { c_text() };
        text(dc, v.fonts[F_PATH], c, RECT { left: *l, top: *t, right: *r, bottom: *b }, label, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;

    #[test]
    fn wipe_unlocks_read_only_and_never_follows_junctions() {
        let base = std::env::temp_dir().join("rs-wipe-test-7c1d");
        let _ = fs::remove_dir_all(&base);
        let (doomed, outside) = (base.join("doomed"), base.join("outside"));
        fs::create_dir_all(doomed.join("sub")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let ro = doomed.join("sub").join("ro.txt");
        fs::write(&ro, "x").unwrap();
        let mut perm = fs::metadata(&ro).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&ro, perm).unwrap();
        fs::write(outside.join("keep.txt"), "keep").unwrap();
        let link = doomed.join("link");
        assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&outside).creation_flags(0x0800_0000).output().unwrap().status.success());

        assert_eq!(measure(&doomed), (2, 1), "ro.txt + the junction itself, target not counted");
        let mut failed = Vec::new();
        wipe(&doomed, &mut failed);
        assert!(failed.is_empty(), "{failed:?}");
        assert!(!doomed.exists());
        assert!(outside.join("keep.txt").exists(), "junction target must survive");
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn sizes() {
        assert_eq!(size_text(512), "512 B");
        assert_eq!(size_text(1536), "1.5 KB");
        assert_eq!(size_text(5 * 1_048_576), "5.0 MB");
    }
}
