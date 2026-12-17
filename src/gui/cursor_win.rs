//! The remote cursor shape as the real Windows cursor over the video. GPUI only offers its
//! fixed set of cursor styles, so the remote window is subclassed to answer WM_SETCURSOR
//! with a cursor built from the peer's image while the pointer is over the video.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use winapi::{
    shared::{
        minwindef::{FALSE, LPARAM, LRESULT, UINT, WPARAM},
        windef::{HCURSOR, HWND},
    },
    um::{
        commctrl::{DefSubclassProc, SetWindowSubclass},
        wingdi::{
            CreateBitmap, CreateDIBSection, DeleteObject, BITMAPV5HEADER, BI_BITFIELDS,
            DIB_RGB_COLORS,
        },
        winuser::{
            CreateIconIndirect, DestroyCursor, GetDC, ReleaseDC, SetCursor, HTCLIENT, ICONINFO,
            WM_SETCURSOR, WM_USER,
        },
    },
};

static CURSOR: AtomicIsize = AtomicIsize::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);
// GPUI posts this when its own cursor style changes and sets the arrow right away.
const WM_GPUI_CURSOR_STYLE_CHANGED: UINT = WM_USER + 1;

pub(super) fn attach(hwnd: HWND) {
    if unsafe { SetWindowSubclass(hwnd, Some(subclass_proc), 1, 0) } == FALSE {
        hbb_common::log::warn!("Could not subclass the remote window for its cursor");
    }
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let cursor = CURSOR.load(Ordering::Relaxed) as HCURSOR;
    let ours = ACTIVE.load(Ordering::Relaxed) && !cursor.is_null();
    if ours && msg == WM_SETCURSOR && (lparam & 0xFFFF) as isize == HTCLIENT as isize {
        SetCursor(cursor);
        return 1;
    }
    let result = DefSubclassProc(hwnd, msg, wparam, lparam);
    if ours && msg == WM_GPUI_CURSOR_STYLE_CHANGED {
        SetCursor(cursor);
    }
    result
}

/// Shows the remote shape while `active`; otherwise GPUI's arrow is back on the next move.
pub(super) fn set_active(active: bool) {
    if ACTIVE.swap(active, Ordering::Relaxed) != active && active {
        let cursor = CURSOR.load(Ordering::Relaxed) as HCURSOR;
        if !cursor.is_null() {
            unsafe { SetCursor(cursor) };
        }
    }
}

/// `rgba` is `w` x `h` straight-alpha RGBA, already at the size to show.
pub(super) fn set_shape(rgba: &[u8], w: u32, h: u32, hotx: u32, hoty: u32) {
    let cursor = unsafe { create_cursor(rgba, w, h, hotx, hoty) };
    if cursor.is_null() {
        return;
    }
    if ACTIVE.load(Ordering::Relaxed) {
        unsafe { SetCursor(cursor) };
    }
    let old = CURSOR.swap(cursor as isize, Ordering::Relaxed) as HCURSOR;
    if !old.is_null() {
        unsafe { DestroyCursor(old) };
    }
}

unsafe fn create_cursor(rgba: &[u8], w: u32, h: u32, hotx: u32, hoty: u32) -> HCURSOR {
    if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
        return std::ptr::null_mut();
    }
    let mut header: BITMAPV5HEADER = std::mem::zeroed();
    header.bV5Size = std::mem::size_of::<BITMAPV5HEADER>() as _;
    header.bV5Width = w as _;
    header.bV5Height = -(h as i32);
    header.bV5Planes = 1;
    header.bV5BitCount = 32;
    header.bV5Compression = BI_BITFIELDS;
    header.bV5RedMask = 0x00FF_0000;
    header.bV5GreenMask = 0x0000_FF00;
    header.bV5BlueMask = 0x0000_00FF;
    header.bV5AlphaMask = 0xFF00_0000;
    let mut bits = std::ptr::null_mut();
    let dc = GetDC(std::ptr::null_mut());
    let color = CreateDIBSection(
        dc,
        &header as *const _ as *const _,
        DIB_RGB_COLORS,
        &mut bits,
        std::ptr::null_mut(),
        0,
    );
    ReleaseDC(std::ptr::null_mut(), dc);
    if color.is_null() || bits.is_null() {
        return std::ptr::null_mut();
    }
    let out = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
    for (dst, src) in out.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
        dst.copy_from_slice(&[src[2], src[1], src[0], src[3]]);
    }
    // An all-zero AND mask lets the color bitmap's alpha decide what shows.
    let mask_bits = vec![0u8; (w.div_ceil(16) * 2 * h) as usize];
    let mask = CreateBitmap(w as _, h as _, 1, 1, mask_bits.as_ptr() as _);
    let mut info = ICONINFO {
        fIcon: FALSE,
        xHotspot: hotx.min(w - 1),
        yHotspot: hoty.min(h - 1),
        hbmMask: mask,
        hbmColor: color,
    };
    let cursor = CreateIconIndirect(&mut info);
    DeleteObject(color as _);
    DeleteObject(mask as _);
    cursor
}
