//! The right-click menu of a result: open, run as administrator, show in folder, Start pins, rename in the input box,
//! the Recycle Bin, and the door to the delete-forever panel.

use super::*;

// item 3 is "Add to Start" / "Remove from Start" (the label is picked when drawing)
pub(crate) fn menu_labels() -> [&'static str; 7] {
    [
        winrust_common::t!("Открыть", "Open", ja: "開く", pt: "Abrir", zh: "打开"),
        winrust_common::t!("Запуск от имени администратора", "Run as administrator", ja: "管理者として実行", pt: "Executar como administrador", zh: "以管理员身份运行"),
        winrust_common::t!("Показать в папке", "Show in folder", ja: "フォルダーで表示", pt: "Mostrar na pasta", zh: "在文件夹中显示"),
        winrust_common::t!("Добавить в Пуск", "Add to Start", ja: "スタートに追加", pt: "Adicionar ao Iniciar", zh: "添加到开始菜单"),
        winrust_common::t!("Переименовать", "Rename", ja: "名前の変更", pt: "Renomear", zh: "重命名"),
        winrust_common::t!("В корзину", "Move to Recycle Bin", ja: "ごみ箱に移動", pt: "Mover para a Lixeira", zh: "移动到回收站"),
        winrust_common::t!("Удалить навсегда и очистить реестр", "Delete forever + clean registry", ja: "完全に削除してレジストリを整理", pt: "Excluir para sempre e limpar o registro", zh: "永久删除并清理注册表"),
    ]
}

pub(crate) fn menu_len() -> usize {
    7
}

/// topbar's Start list: one path per line (the same file topbar reads when its Start panel opens).
pub(crate) fn start_file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("topbar-start.txt")
}

pub(crate) fn start_pins() -> Vec<String> {
    fs::read_to_string(start_file()).map(|s| s.lines().filter(|l| !l.is_empty()).map(String::from).collect()).unwrap_or_default()
}

pub(crate) fn start_pinned(p: &str) -> bool {
    start_pins().iter().any(|x| x.eq_ignore_ascii_case(p))
}

pub(crate) fn start_toggle(p: &str) {
    let mut v = start_pins();
    match v.iter().position(|x| x.eq_ignore_ascii_case(p)) {
        Some(i) => drop(v.remove(i)),
        None => v.push(p.to_string()),
    }
    let _ = fs::write(start_file(), v.join("\n"));
}
pub(crate) const MENU_W: i32 = 270;
pub(crate) const MENU_ITEM_H: i32 = 32;
pub(crate) const MENU_PAD: i32 = 6;
pub(crate) const DANGER: Rgb = (248, 113, 113);

pub(crate) struct MenuSt {
    x: i32,
    y: i32,
    pub(super) hot: usize,
    pub(super) path: String,
}

/// Modal box over the card; `busy` keeps the card from closing when it loses focus to the box.
pub(crate) unsafe fn ask_box(h: HWND, text: &str, flags: u32) -> i32 {
    st(|s| s.busy = true);
    let r = MessageBoxW(h, wide(text).as_ptr(), wide("rs launcher").as_ptr(), flags | MB_TOPMOST | MB_SETFOREGROUND);
    st(|s| s.busy = false);
    r
}

/// Drive roots, system and profile folders are never touched from here.
pub(crate) fn protected(p: &str) -> bool {
    let l = p.trim_end_matches('\\').to_lowercase();
    if !l.contains('\\') {
        return true; // "c:"
    }
    let var = |k: &str| std::env::var(k).ok().map(|v| v.trim_end_matches('\\').to_lowercase());
    let win = var("SystemRoot");
    if win.as_ref().is_some_and(|w| l == *w || l.starts_with(&format!("{w}\\"))) {
        return true;
    }
    let profile = var("USERPROFILE");
    let users = profile.as_ref().and_then(|p| p.rsplit_once('\\').map(|(d, _)| d.to_string()));
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramData"].iter().filter_map(|k| var(k)).chain(profile).chain(users).any(|x| l == x)
}

// The menu is drawn inside the card (no system popup: that one is light-themed and its modal loop
// stalls the animation timers). x/y are client pixels of the click.
pub(crate) fn menu_rect(s: &St, m: &MenuSt) -> (i32, i32, i32, i32) {
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let (w, h) = (p(MENU_W), p(MENU_PAD) * 2 + menu_len() as i32 * p(MENU_ITEM_H));
    let l = m.x.min(p(W) - w - p(6)).max(p(6));
    let t = m.y.min(s.height.round() as i32 - h - p(6)).max(0);
    (l, t, l + w, t + h)
}

/// None = no menu open; Some(None) = click outside it; Some(Some(i)) = on item i.
pub(crate) fn menu_hit(x: i32, y: i32) -> Option<Option<usize>> {
    st(|s| {
        let m = s.menu.as_ref()?;
        let (l, t, r, b) = menu_rect(s, m);
        let p = |v: i32| (v as f32 * s.scale).round() as i32;
        Some((x >= l && x < r && y >= t && y < b).then(|| (((y - t - p(MENU_PAD)) / p(MENU_ITEM_H)).max(0) as usize).min(menu_len() - 1)))
    })
}

pub(crate) unsafe fn open_menu(h: HWND, row: usize, x: i32, y: i32) {
    st(|s| {
        if let Some(path) = s.results.get(row).cloned() {
            s.sel = row;
            s.menu = Some(MenuSt { x, y, hot: 0, path });
            s.th = target_height(s); // room for the menu even under a single result
        }
    });
    start_anim(h);
}

pub(crate) unsafe fn close_menu(h: HWND) {
    st(|s| {
        if s.menu.take().is_some() {
            s.th = target_height(s);
        }
    });
    start_anim(h);
    InvalidateRect(h, null(), 0);
}

pub(crate) unsafe fn run_menu(h: HWND, i: usize) {
    let Some(p) = st(|s| s.menu.as_ref().map(|m| m.path.clone())) else { return };
    close_menu(h);
    match i {
        0 => open(h, false),
        1 => {
            AllowSetForegroundWindow(ASFW_ANY); // the elevated app may come to the front (#272)
            hide(h);
            ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide(&p).as_ptr(), null(), null(), SW_SHOWNORMAL);
        }
        2 => open(h, true),
        3 => start_toggle(&p),
        4 => begin_rename(h, &p),
        _ => remove(h, &p, i == 6),
    }
}

/// Rename happens in the input box itself: it shows the current name, Enter applies, Esc cancels.
pub(crate) unsafe fn begin_rename(h: HWND, p: &str) {
    if protected(p) {
        ask_box(h, winrust_common::t!("Это защищённое системное расположение.", "This is a protected system location.", ja: "これは保護されたシステムの場所です。", pt: "Este é um local protegido do sistema.", zh: "这是受保护的系统位置。"), MB_OK | MB_ICONWARNING);
        return;
    }
    KillTimer(h, T_DEBOUNCE);
    st(|s| {
        let name = p.rsplit('\\').next().unwrap_or(p);
        s.saved = std::mem::replace(&mut s.text, name.encode_utf16().collect());
        s.rename = Some(p.to_string());
        s.all = false;
        s.caret = true;
    });
    InvalidateRect(h, null(), 0);
}

pub(crate) unsafe fn end_rename(h: HWND, renamed_to: Option<String>) {
    st(|s| {
        if let (Some(old), Some(new)) = (s.rename.take(), renamed_to)
            && let Some(r) = s.results.iter_mut().find(|r| **r == old)
        {
            *r = new;
        }
        s.text = std::mem::take(&mut s.saved);
        s.all = false;
    });
    InvalidateRect(h, null(), 0);
}

pub(crate) unsafe fn finish_rename(h: HWND) {
    let Some(old) = st(|s| s.rename.clone()) else { return };
    let new = st(|s| String::from_utf16_lossy(&s.text)).trim().to_string();
    let (dir, cur) = old.rsplit_once('\\').unwrap_or(("", &old));
    if new.is_empty() || new.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        ask_box(h, "A name cannot be empty or contain \\ / : * ? \" < > |", MB_OK | MB_ICONWARNING);
        return; // stay in rename mode so it can be fixed
    }
    let dst = format!("{dir}\\{new}");
    if new != cur
        && let Err(e) = fs::rename(&old, &dst)
    {
        ask_box(h, &format!("Cannot rename:\n{e}"), MB_OK | MB_ICONERROR);
        return;
    }
    end_rename(h, Some(dst));
}

pub(crate) fn recycle(p: &str) -> Result<(), String> {
    let from: Vec<u16> = p.encode_utf16().chain([0, 0]).collect(); // double-NUL list
    let mut op: SHFILEOPSTRUCTW = unsafe { zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    // no FOF_NOCONFIRMATION: when an item is too big for the bin Windows asks before deleting it for good
    op.fFlags = (FOF_ALLOWUNDO | FOF_SILENT | FOF_NOERRORUI) as u16;
    let rc = unsafe { SHFileOperationW(&mut op) };
    let aborted = op.fAnyOperationsAborted;
    if rc != 0 || aborted != 0 { Err(winrust_common::tf!("Корзина не приняла файл (код {})", "Recycle Bin refused it (code {})", ja: "ごみ箱が受け付けませんでした (コード {})", pt: "A Lixeira recusou (código {})", zh: "回收站拒绝了该项目（代码 {}）", rc)) } else { Ok(()) }
}

pub(crate) fn note(text: &str, flags: u32) {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("rs launcher").as_ptr(), flags | MB_TOPMOST | MB_SETFOREGROUND) };
}

/// Recycle Bin: reversible, no question asked. "Delete forever" opens the purge panel instead.
pub(crate) unsafe fn remove(h: HWND, p: &str, purge: bool) {
    if protected(p) {
        ask_box(h, winrust_common::t!("Это защищённое системное расположение.", "This is a protected system location.", ja: "これは保護されたシステムの場所です。", pt: "Este é um local protegido do sistema.", zh: "这是受保护的系统位置。"), MB_OK | MB_ICONWARNING);
        return;
    }
    if purge {
        return begin_purge(h, p);
    }
    hide(h);
    let p = p.to_string();
    std::thread::spawn(move || {
        if let Err(e) = recycle(&p) {
            note(&format!("Cannot delete:\n{e}"), MB_OK | MB_ICONERROR);
        }
    });
}
