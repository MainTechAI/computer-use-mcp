//! Pictures on top of the desktop that ignore clicks and never take focus.
use super::*;
use capture::MemoryBitmap;

/// Null if there is no desktop to show it on. A tool window is left out of the
/// taskbar and of our own window lists.
pub(super) fn create(title: &str, at: POINT) -> HWND {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            wide("STATIC").as_ptr(),
            wide(title).as_ptr(),
            WS_POPUP,
            at.x,
            at.y,
            1,
            1,
            null_mut(),
            null_mut(),
            null_mut(),
            std::ptr::null(),
        )
    }
}

/// Answer the messages of this thread's windows.
pub(super) fn pump() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&msg);
        }
    }
}

/// Replace the picture with premultiplied BGRA pixels and take on its size.
pub(super) fn paint(overlay: HWND, width: usize, height: usize, pixels: &[u8]) -> Result<()> {
    ensure!(pixels.len() == width * height * 4, "Wrong picture size");
    let size = SIZE {
        cx: width as i32,
        cy: height as i32,
    };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    unsafe {
        let (memory, bits) = MemoryBitmap::alloc(null_mut(), size.cx, size.cy)?;
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits, pixels.len());
        let ok = UpdateLayeredWindow(
            overlay,
            null_mut(),
            std::ptr::null(),
            &size,
            memory.dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        );
        ensure!(ok != 0, "Could not draw on the desktop");
    }
    Ok(())
}
