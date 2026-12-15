//! The desktop's icons at the size the screen needs. The rows keep the shell's own icon numbers (`icon_of`); the list view gets a list of its
//! own, `px` pixels square (the desktop's size at the window's scale), filled one icon at a time from the shell's image list that fits
//! (a bigger one is scaled down with GDI+, not stretched by the list), and the picture the shell shows next to the pointer while
//! icons are dragged is made from the same icons.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::{cell::{Cell, RefCell}, collections::HashMap, result::Result::Ok};
use windows::Win32::UI::{Controls::IImageList, Shell::SHGetImageList};
use windows_sys::Win32::Graphics::{Gdi::*, GdiPlus::*};

// the shell's image lists (SHIL_*)
const SMALL: i32 = 1;
const LARGE: i32 = 0;
const EXTRALARGE: i32 = 2;
const JUMBO: i32 = 4;
/// From the smallest icons to the biggest.
const LISTS: [i32; 4] = [SMALL, LARGE, EXTRALARGE, JUMBO];

/// GDI+ pixel formats: 32 bit with alpha, as the icon's own bits are, and premultiplied, as the icon and the drag picture are made.
const PX_ARGB: i32 = 0x0026_200A;
const PX_PARGB: i32 = 0x000E_200B;

/// The list to take icons of `px` pixels from: the smallest whose icons (`sizes`, in the order of `LISTS`) are at least that big, so an
/// icon is only ever scaled down; the biggest when none is.
pub(crate) fn pick_list(px: i32, sizes: [i32; 4]) -> usize {
    sizes.iter().position(|&s| s >= px).unwrap_or(sizes.len() - 1)
}

/// Whether a big slot of the shell's list (`w` x `h`, `argb` pixels) holds only a small old icon in its top left corner: the shell has no
/// big picture of the item, and scaling the slot down would leave the icon tiny and off centre.
pub(crate) fn is_jumbo_corner_icon(w: i32, h: i32, argb: &[u32]) -> bool {
    if w < 128 || h < 128 || argb.len() < (w * h) as usize { return false; }
    let mut corner = false;
    for y in 0..h {
        for x in 0..w {
            if (argb[(y * w + x) as usize] >> 24) > 8 {
                if x >= 64 || y >= 64 { return false; }
                corner = true;
            }
        }
    }
    corner
}

thread_local! {
    /// What the shell's lists say their icons measure; 0 = not asked yet.
    static SIZES: Cell<[i32; 4]> = const { Cell::new([0; 4]) };
    /// The desktop's own list, its icon size, and where each of the shell's icons is in it.
    static LIST: Cell<(isize, i32)> = const { Cell::new((0, 0)) };
    static MAP: RefCell<HashMap<i32, i32>> = RefCell::new(HashMap::new());
}

fn shil_icon(shil: i32, idx: i32) -> HICON {
    // SAFETY: the shell's image list answers on this thread; the icon is ours to destroy.
    unsafe {
        let Ok(il) = SHGetImageList::<IImageList>(shil) else { return ptr::null_mut() };
        il.GetIcon(idx, ILD_TRANSPARENT).map_or(ptr::null_mut(), |h| h.0 as HICON)
    }
}

fn sizes() -> [i32; 4] {
    if SIZES.get()[0] == 0 {
        SIZES.set(LISTS.map(|shil| unsafe {
            let (mut cx, mut cy) = (0, 0);
            SHGetImageList::<IImageList>(shil).ok().and_then(|il| il.GetIconSize(&mut cx, &mut cy).ok()).map_or(0, |_| cx)
        }));
    }
    SIZES.get()
}

/// The colour bits of an icon (top-down BGRA, with the alpha of the icon; an icon without one gets it from its mask).
unsafe fn pixels(hicon: HICON) -> Option<(i32, i32, Vec<u32>)> {
    let mut ii: ICONINFO = std::mem::zeroed();
    if GetIconInfo(hicon, &mut ii) == 0 { return None; }
    let got = (|| {
        if ii.hbmColor.is_null() { return None; }
        let mut bm: BITMAP = std::mem::zeroed();
        if GetObjectW(ii.hbmColor as HGDIOBJ, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _) == 0 { return None; }
        let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
        if w <= 0 || h <= 0 || w > 512 || h > 512 { return None; }
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut px = vec![0u32; (w * h) as usize];
        let scr = GetDC(ptr::null_mut());
        let ok = GetDIBits(scr, ii.hbmColor, 0, h as u32, px.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS);
        if ok != 0 && !px.iter().any(|&p| (p >> 24) != 0) && !ii.hbmMask.is_null() {
            let mut mask = vec![0u32; (w * h) as usize];
            if GetDIBits(scr, ii.hbmMask, 0, h as u32, mask.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS) != 0 {
                for (p, m) in px.iter_mut().zip(&mask) { *p = if (*m & 0x00FF_FFFF) == 0 { *p | 0xFF00_0000 } else { 0 }; }
            }
        }
        ReleaseDC(ptr::null_mut(), scr);
        (ok != 0).then_some((w, h, px))
    })();
    if !ii.hbmColor.is_null() { DeleteObject(ii.hbmColor as HGDIOBJ); }
    if !ii.hbmMask.is_null() { DeleteObject(ii.hbmMask as HGDIOBJ); }
    got
}

/// `w` x `h` pixels of an icon as a `px` x `px` icon, scaled with GDI+'s best filter. Null when GDI+ is not there.
unsafe fn scaled(w: i32, h: i32, mut src_px: Vec<u32>, px: i32) -> HICON {
    let (mut src, mut dst) = (ptr::null_mut(), ptr::null_mut());
    if GdipCreateBitmapFromScan0(w, h, w * 4, PX_ARGB, src_px.as_mut_ptr() as *mut u8, &mut src) != 0 || src.is_null() { return ptr::null_mut(); }
    let mut out = vec![0u32; (px * px) as usize];
    if GdipCreateBitmapFromScan0(px, px, px * 4, PX_PARGB, out.as_mut_ptr() as *mut u8, &mut dst) != 0 || dst.is_null() {
        GdipDisposeImage(src as *mut GpImage);
        return ptr::null_mut();
    }
    let mut g: *mut GpGraphics = ptr::null_mut();
    if GdipGetImageGraphicsContext(dst as *mut GpImage, &mut g) == 0 && !g.is_null() {
        GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
        GdipDrawImageRectI(g, src as *mut GpImage, 0, 0, px, px);
        GdipDeleteGraphics(g);
    }
    let mut hicon: HICON = ptr::null_mut();
    if GdipCreateHICONFromBitmap(dst, &mut hicon) != 0 { hicon = ptr::null_mut(); }
    GdipDisposeImage(src as *mut GpImage);
    GdipDisposeImage(dst as *mut GpImage);
    hicon
}

/// The shell's icon number `idx` as an icon `px` pixels square, from the list that fits `px`. Null when the shell has none.
pub(crate) unsafe fn icon_at(idx: i32, px: i32) -> HICON {
    if idx < 0 || px < 1 { return ptr::null_mut(); }
    let sizes = sizes();
    let k = pick_list(px, sizes);
    let hicon = shil_icon(LISTS[k], idx);
    if hicon.is_null() { return ptr::null_mut(); }
    if sizes[k] == px && LISTS[k] != JUMBO { return hicon; } // as the shell drew it
    let mut got = pixels(hicon);
    DestroyIcon(hicon);
    if LISTS[k] == JUMBO && got.as_ref().is_some_and(|(w, h, a)| is_jumbo_corner_icon(*w, *h, a)) {
        // a small icon in the corner of the big slot: the list below it has the real thing
        let below = shil_icon(EXTRALARGE, idx);
        if !below.is_null() {
            if let Some(g) = pixels(below) { got = Some(g); }
            DestroyIcon(below);
        }
    }
    let Some((w, h, px_src)) = got else { return ptr::null_mut() };
    scaled(w, h, px_src, px)
}

/// The icon from the system's big list, stretched by Windows: for when the list above cannot be had (no GDI+).
unsafe fn stretched(idx: i32, px: i32) -> HICON {
    let mut fi: SHFILEINFOW = std::mem::zeroed();
    let src = SHGetFileInfoW(w("C:\\").as_ptr(), 0, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_LARGEICON);
    let raw = ImageList_GetIcon(src as _, idx, ILD_NORMAL);
    if raw.is_null() { return raw; }
    let resized = CopyImage(raw as _, IMAGE_ICON, px, px, 0) as HICON;
    if resized.is_null() { return raw; }
    DestroyIcon(raw);
    resized
}

/// Makes `px` the desktop's icon size: a new list for the list view (`il`, 0: none, the system's own is in use), the old own one
/// destroyed, the icons asked for again.
pub(crate) unsafe fn adopt(il: isize, px: i32) {
    let (old, _) = LIST.replace((il, px));
    if old != 0 { ImageList_Destroy(old as _); }
    MAP.with_borrow_mut(HashMap::clear);
    SIZES.set([0; 4]); // the system's DPI may have changed
}

/// The image number in the desktop's list of the shell's icon `sys` (made at the first ask); `sys` itself when the list is the system's.
pub(crate) unsafe fn desk_icon(sys: i32) -> i32 {
    let (il, px) = LIST.get();
    if sys < 0 { return I_IMAGENONE; }
    if il == 0 { return sys; }
    if let Some(i) = MAP.with_borrow(|m| m.get(&sys).copied()) { return i; }
    let mut hicon = icon_at(sys, px);
    if hicon.is_null() { hicon = stretched(sys, px); }
    if hicon.is_null() { return I_IMAGENONE; }
    let i = ImageList_ReplaceIcon(il as _, -1, hicon);
    DestroyIcon(hicon);
    if i < 0 { return I_IMAGENONE; }
    MAP.with_borrow_mut(|m| m.insert(sys, i));
    i
}

/// The picture of an icon drag, as the shell takes it (a 32-bit bitmap with alpha, premultiplied: its owner afterwards): the icon of `sys`
/// on a faint rounded tile, and the number of icons when there are several. (bitmap, width, height); a null bitmap when it could not be made.
pub(crate) unsafe fn drag_picture(sys: i32, count: usize) -> (HBITMAP, i32, i32) {
    let px = LIST.get().1.max(gdi::sc(16));
    let (bw, bh) = (px + gdi::sc(28), px + gdi::sc(28));
    let dc = CreateCompatibleDC(ptr::null_mut());
    if dc.is_null() { return (ptr::null_mut(), 0, 0); }
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: bw, biHeight: -bh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
    let mut bits: *mut std::ffi::c_void = ptr::null_mut();
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    DeleteDC(dc);
    if bmp.is_null() || bits.is_null() { return (ptr::null_mut(), 0, 0); }
    std::slice::from_raw_parts_mut(bits as *mut u32, (bw * bh) as usize).fill(0);
    let mut canvas: *mut GpBitmap = ptr::null_mut();
    let mut g: *mut GpGraphics = ptr::null_mut();
    if GdipCreateBitmapFromScan0(bw, bh, bw * 4, PX_PARGB, bits as *mut u8, &mut canvas) == 0 && !canvas.is_null() && GdipGetImageGraphicsContext(canvas as *mut GpImage, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        tile(g, RECT { left: 2, top: 2, right: bw - 2, bottom: bh - 2 }, gdi::sc(6) as f32, 0x30FF_FFFF, 0x66FF_FFFF);
        let hicon = icon_at(sys, px);
        let mut pic: *mut GpBitmap = ptr::null_mut();
        if !hicon.is_null() {
            if GdipCreateBitmapFromHICON(hicon, &mut pic) == 0 && !pic.is_null() {
                GdipDrawImageRectI(g, pic as *mut GpImage, (bw - px) / 2, (bh - px) / 2, px, px);
                GdipDisposeImage(pic as *mut GpImage);
            }
            DestroyIcon(hicon);
        }
        if count > 1 { badge(g, count, bw, bh); }
    }
    if !g.is_null() { GdipDeleteGraphics(g); }
    if !canvas.is_null() { GdipDisposeImage(canvas as *mut GpImage); }
    (bmp, bw, bh)
}

/// A rounded rectangle, filled and outlined (ARGB colours).
unsafe fn tile(g: *mut GpGraphics, r: RECT, radius: f32, fill: u32, line: u32) {
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    if w <= 0.0 || h <= 0.0 { return; }
    let (x, y, d) = (r.left as f32, r.top as f32, (radius * 2.0).min(w).min(h));
    let mut path: *mut GpPath = ptr::null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    if path.is_null() { return; }
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut br: *mut GpSolidFill = ptr::null_mut();
    if GdipCreateSolidFill(fill, &mut br) == 0 && !br.is_null() { GdipFillPath(g, br as *mut GpBrush, path); GdipDeleteBrush(br as *mut GpBrush); }
    let mut pen: *mut GpPen = ptr::null_mut();
    if GdipCreatePen1(line, 1.0, UnitPixel, &mut pen) == 0 && !pen.is_null() { GdipDrawPath(g, pen, path); GdipDeletePen(pen); }
    GdipDeletePath(path);
}

/// The number of dragged icons in the corner of the picture.
unsafe fn badge(g: *mut GpGraphics, count: usize, bw: i32, bh: i32) {
    let text = count.to_string();
    let bp = gdi::sc(18).max(16);
    let wide = (gdi::sc(12) + text.len() as i32 * gdi::sc(7)).max(bp);
    let r = RECT { left: bw - wide - 2, top: bh - bp - 2, right: bw - 2, bottom: bh - 2 };
    let accent = gdi::pal().accent; // a COLORREF
    tile(g, r, (bp / 2) as f32, 0xEB00_0000 | (accent & 0xFF) << 16 | (accent & 0xFF00) | (accent >> 16 & 0xFF), 0xE6FF_FFFF);
    let (mut fam, mut font, mut fmt, mut brush) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
    if GdipCreateFontFamilyFromName(w(gdi::ui_face()).as_ptr(), ptr::null_mut(), &mut fam) == 0 && !fam.is_null() {
        if GdipCreateFont(fam, gdi::sc(11).max(9) as f32, FontStyleRegular, UnitPixel, &mut font) == 0 && !font.is_null() {
            if GdipCreateStringFormat(StringFormatFlagsNoWrap, 0, &mut fmt) == 0 && !fmt.is_null() {
                GdipSetStringFormatAlign(fmt, StringAlignmentCenter);
                GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
                if GdipCreateSolidFill(0xFFFF_FFFF, &mut brush) == 0 && !brush.is_null() {
                    let t = w(&text);
                    let rf = RectF { X: r.left as f32, Y: r.top as f32, Width: wide as f32, Height: bp as f32 };
                    GdipDrawString(g, t.as_ptr(), t.len() as i32 - 1, font, &rf, fmt, brush as *mut GpBrush);
                    GdipDeleteBrush(brush as *mut GpBrush);
                }
                GdipDeleteStringFormat(fmt);
            }
            GdipDeleteFont(font);
        }
        GdipDeleteFontFamily(fam);
    }
}

/// The shell's icon cache gives -1 to a thread that is the first to use it while another thread is too (as the tests are): the tests that
/// ask it for icons take turns.
#[cfg(test)]
pub(crate) static SHELL_ICONS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_come_from_the_smallest_list_that_is_big_enough_and_are_only_ever_scaled_down() {
        let at100 = [16, 32, 48, 256];
        assert_eq!([16, 32, 48].map(|px| pick_list(px, at100)), [0, 1, 2], "an exact fit is taken as it is");
        assert_eq!([24, 40, 50, 64, 96, 256].map(|px| pick_list(px, at100)), [1, 2, 3, 3, 3, 3]);
        // 150 %: the lists grow with the system's scale, and so does what the desktop asks for
        let at150 = [24, 48, 72, 256];
        assert_eq!([24, 48, 72].map(|px| pick_list(px, at150)), [0, 1, 2]);
        // a monitor of another scale than the system's: 200 % on a 100 % system gets a bigger list scaled down, not the 32 px one stretched
        assert_eq!(pick_list(64, at100), 3);
        assert_eq!(pick_list(400, at100), 3, "nothing bigger: the biggest");
    }

    #[test]
    fn a_big_slot_with_a_small_icon_in_its_corner_is_told_from_a_real_big_icon() {
        let mut buf = vec![0u32; 256 * 256];
        for y in 0..48 { for x in 0..48 { buf[y * 256 + x] = 0xFF33_6699; } }
        assert!(is_jumbo_corner_icon(256, 256, &buf));
        buf[200 * 256 + 200] = 0xFF33_6699;
        assert!(!is_jumbo_corner_icon(256, 256, &buf), "something drawn far from the corner: a real big icon");
        assert!(!is_jumbo_corner_icon(256, 256, &vec![0u32; 256 * 256]), "an empty slot is no small icon");
        assert!(!is_jumbo_corner_icon(32, 32, &[0xFF00_0000; 32 * 32]), "only the big slot can be told so");
    }

    /// The size of the icon in `hicon`.
    unsafe fn side(hicon: HICON) -> i32 {
        let (w, h, _) = pixels(hicon).expect("an icon with colour bits");
        assert_eq!(w, h);
        w
    }

    #[test]
    fn the_desktop_gets_a_sharp_icon_of_exactly_the_size_it_asks_for_at_any_scale() {
        let _turn = SHELL_ICONS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        gdi::gdiplus_start();
        unsafe {
            // the stock Recycle Bin icon: found without asking the shell about any file or folder
            let idx = bin_icon(true);
            assert!(idx >= 0);
            for px in [16, 20, 24, 32, 40, 48, 60, 64, 72, 96, 128] {
                let hicon = icon_at(idx, px);
                assert!(!hicon.is_null(), "{px}");
                assert_eq!(side(hicon), px);
                DestroyIcon(hicon);
            }
            assert!(icon_at(-1, 32).is_null());
        }
    }
}
