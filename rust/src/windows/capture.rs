use super::*;
use anyhow::{Context, bail};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Storage::Xps::PrintWindow;

const MAX_CAPTURE_PIXELS: i64 = 32_000_000;

fn top_down_dib_info(width: i32, height: i32) -> BITMAPINFO {
    let mut info = BITMAPINFO::default();
    let header = &mut info.bmiHeader;
    header.biSize = size_of_val(header) as u32;
    header.biWidth = width;
    header.biHeight = -height; // top-down BGRA with no row padding
    header.biPlanes = 1;
    header.biBitCount = 32;
    info
}

#[derive(Default)]
struct MemoryBitmap {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}
impl Drop for MemoryBitmap {
    fn drop(&mut self) {
        unsafe {
            if !self.old.is_null() {
                SelectObject(self.dc, self.old);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}
impl MemoryBitmap {
    unsafe fn alloc(screen: HDC, width: i32, height: i32) -> Result<(Self, *mut u8)> {
        ensure!(
            width > 0 && height > 0 && i64::from(width) * i64::from(height) <= MAX_CAPTURE_PIXELS,
            "Capture too large. Set maxHeight or select one display"
        );
        let info = top_down_dib_info(width, height);
        let mut bits = null_mut();
        let mut mem = Self::default();
        unsafe {
            mem.dc = CreateCompatibleDC(screen);
            ensure!(!mem.dc.is_null(), "No capture DC");
            mem.bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            ensure!(
                !mem.bitmap.is_null() && !bits.is_null(),
                "Could not allocate screenshot"
            );
            mem.old = SelectObject(mem.dc, mem.bitmap);
            ensure!(!mem.old.is_null(), "Could not select screenshot bitmap");
        }
        Ok((mem, bits.cast()))
    }
}

// The DIB and both DCs stay on the creating thread. Release everything on
// partial initialization, failed blits and encoder errors as well as success.
#[derive(Default)]
struct Surface {
    screen: HDC,
    output: MemoryBitmap,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.screen.is_null() {
                ReleaseDC(null_mut(), self.screen);
            }
        }
    }
}
impl Surface {
    fn blit_from(
        &mut self,
        src_dc: HDC,
        source: [i32; 4],
        width: i32,
        height: i32,
        rop: u32,
    ) -> Result<&mut [u8]> {
        let [x, y, w, h] = source;
        unsafe {
            let (output, bits) = MemoryBitmap::alloc(self.screen, width, height)?;
            self.output = output;
            let ok = if width == w && height == h {
                BitBlt(self.output.dc, 0, 0, w, h, src_dc, x, y, rop)
            } else {
                SetStretchBltMode(self.output.dc, HALFTONE);
                SetBrushOrgEx(self.output.dc, 0, 0, null_mut());
                StretchBlt(self.output.dc, 0, 0, width, height, src_dc, x, y, w, h, rop)
            };
            ensure!(ok != 0 && GdiFlush() != 0, "Desktop capture failed");
            // GDI has finished writing the entire 32bpp DIB. The borrow cannot
            // outlive this Surface and no more GDI calls touch it until drop.
            Ok(std::slice::from_raw_parts_mut(
                bits,
                (width * height * 4) as usize,
            ))
        }
    }

    fn capture_screen(&mut self, source: [i32; 4], width: i32, height: i32) -> Result<&mut [u8]> {
        unsafe {
            self.screen = GetDC(null_mut());
            ensure!(!self.screen.is_null(), "No screen DC");
        }
        self.blit_from(self.screen, source, width, height, SRCCOPY | CAPTUREBLT)
    }

    fn capture_window(
        &mut self,
        hwnd: HWND,
        win_size: [i32; 2],
        crop: [i32; 4],
        width: i32,
        height: i32,
    ) -> Result<&mut [u8]> {
        let [win_w, win_h] = win_size;
        unsafe {
            self.screen = GetDC(null_mut());
            ensure!(!self.screen.is_null(), "No screen DC");
            let (win_buf, _) = MemoryBitmap::alloc(self.screen, win_w, win_h)?;
            let rendered = PrintWindow(hwnd, win_buf.dc, PW_RENDERFULLCONTENT) != 0
                || PrintWindow(hwnd, win_buf.dc, 0) != 0;
            ensure!(
                rendered && GdiFlush() != 0,
                "Could not capture window directly (it may be protected, elevated, or closed)"
            );
            self.blit_from(win_buf.dc, crop, width, height, SRCCOPY)
        }
    }
}

enum Target {
    Screen {
        bounds: V,
        index: V,
        label: String,
    },
    Window {
        hwnd: HWND,
        bounds: V,
        region: Option<V>,
        label: String,
    },
}

fn target(p: &V) -> Result<Target> {
    if let Some(id) = p["windowId"].as_str() {
        let h = id.parse::<isize>()? as HWND;
        ensure!(
            unsafe { IsWindow(h) } != 0,
            "Window {id} no longer exists. List windows again."
        );
        let w = window(h, unsafe { GetForegroundWindow() });
        ensure!(
            w["pid"] == p["pid"],
            "Window {id} changed before capture. List windows again."
        );
        let title = w["title"].as_str().unwrap_or(id);
        ensure!(
            w["isMinimized"] == false,
            "Cannot capture minimized window '{title}'. Restore it first."
        );
        ensure!(
            unsafe { IsWindowVisible(h) } != 0,
            "Window '{title}' is not visible."
        );
        let region = p["region"].is_object().then(|| p["region"].clone());
        let label = if region.is_some() {
            format!("window {id} region")
        } else {
            format!("window {id}")
        };
        return Ok(Target::Window {
            hwnd: h,
            bounds: w["bounds"].clone(),
            region,
            label,
        });
    }
    if p["region"].is_object() {
        return Ok(Target::Screen {
            bounds: p["region"].clone(),
            index: V::Null,
            label: "region".into(),
        });
    }
    if p["display"] == "all" {
        return Ok(Target::Screen {
            bounds: desktop(),
            index: V::Null,
            label: "all displays".into(),
        });
    }
    let list = displays()?;
    let Some(m) = list.iter().find(|m| {
        if p["display"].is_null() {
            m["primary"] == true
        } else {
            m["index"] == p["display"]
        }
    }) else {
        bail!("No such display")
    };
    Ok(Target::Screen {
        bounds: m["bounds"].clone(),
        index: m["index"].clone(),
        label: format!("display {}", m["index"]),
    })
}

fn cursor_over_window(hwnd: HWND, pt: &V) -> bool {
    let (Some(x), Some(y)) = (pt["x"].as_i64(), pt["y"].as_i64()) else {
        return false;
    };
    unsafe {
        let under = WindowFromPoint(POINT {
            x: x as i32,
            y: y as i32,
        });
        !under.is_null() && (under == hwnd || GetAncestor(under, GA_ROOT) == hwnd)
    }
}

fn mark(pixels: &mut [u8], w: i32, h: i32, x: i32, y: i32) {
    if !(0..w).contains(&x) || !(0..h).contains(&y) {
        return;
    }
    for dy in -10i32..=10 {
        for dx in -10i32..=10 {
            if dx.abs().min(dy.abs()) > 1
                || !(0..w).contains(&(x + dx))
                || !(0..h).contains(&(y + dy))
            {
                continue;
            }
            let i = (((y + dy) * w + x + dx) * 4) as usize;
            pixels[i..i + 3].copy_from_slice(if dx * dy == 0 {
                &[20, 20, 255]
            } else {
                &[255, 255, 255]
            });
        }
    }
}

pub(super) fn screenshot(p: &V) -> Result<V> {
    let mut surface = Surface::default();
    let (x, y, w, h, iw, ih, index, label, target_hwnd, pixels) = match target(p)? {
        Target::Screen {
            bounds: b,
            index,
            label,
        } => {
            let d = desktop();
            let clip = |k: &str, size: &str| -> Result<(i32, i32)> {
                let a = b[k].as_i64().context("Missing bounds")?;
                let start = a.max(d[k].as_i64().unwrap());
                let end = (a + b[size].as_i64().unwrap_or(0))
                    .min(d[k].as_i64().unwrap() + d[size].as_i64().unwrap());
                ensure!(end > start, "Capture outside the desktop");
                Ok((start as i32, (end - start) as i32))
            };
            let (x, w) = clip("x", "width")?;
            let (y, h) = clip("y", "height")?;
            let (iw, ih) = scaled_size(w, h, p);
            let pixels = surface.capture_screen([x, y, w, h], iw, ih)?;
            (x, y, w, h, iw, ih, index, label, None, pixels)
        }
        Target::Window {
            hwnd,
            bounds: b,
            region,
            label,
        } => {
            let mut win_rect = RECT::default();
            ensure!(
                unsafe { GetWindowRect(hwnd, &mut win_rect) } != 0,
                "Could not read window bounds"
            );
            let win_w = win_rect.right.saturating_sub(win_rect.left);
            let win_h = win_rect.bottom.saturating_sub(win_rect.top);
            ensure!(win_w > 0 && win_h > 0, "Window has empty bounds");
            let frame_x = b["x"].as_i64().context("Missing bounds")? as i32;
            let frame_y = b["y"].as_i64().context("Missing bounds")? as i32;
            let frame_w = b["width"].as_i64().unwrap_or(0) as i32;
            let frame_h = b["height"].as_i64().unwrap_or(0) as i32;
            // PrintWindow renders relative to GetWindowRect; crop to DWM visible frame bounds.
            let left = frame_x.max(win_rect.left);
            let top = frame_y.max(win_rect.top);
            let right = frame_x.saturating_add(frame_w).min(win_rect.right);
            let bottom = frame_y.saturating_add(frame_h).min(win_rect.bottom);
            let (mut x, mut y, mut w, mut h) = if right > left && bottom > top {
                (left, top, right - left, bottom - top)
            } else {
                (win_rect.left, win_rect.top, win_w, win_h)
            };
            if let Some(r) = region {
                let rx = r["x"].as_i64().context("Missing region x")? as i32;
                let ry = r["y"].as_i64().context("Missing region y")? as i32;
                let rw = r["width"].as_i64().unwrap_or(0) as i32;
                let rh = r["height"].as_i64().unwrap_or(0) as i32;
                let zl = x.max(rx);
                let zt = y.max(ry);
                let zr = x.saturating_add(w).min(rx.saturating_add(rw));
                let zb = y.saturating_add(h).min(ry.saturating_add(rh));
                ensure!(
                    zr > zl && zb > zt,
                    "Zoom region is outside the target window"
                );
                x = zl;
                y = zt;
                w = zr - zl;
                h = zb - zt;
            }
            let crop = [x - win_rect.left, y - win_rect.top, w, h];
            let (iw, ih) = scaled_size(w, h, p);
            let pixels = surface.capture_window(hwnd, [win_w, win_h], crop, iw, ih)?;
            (x, y, w, h, iw, ih, V::Null, label, Some(hwnd), pixels)
        }
    };
    let pt = cursor()?;
    let mapping = json!({"originX":x,"originY":y,"sourceWidth":w,"sourceHeight":h,
        "imageWidth":iw,"imageHeight":ih,"scaleX":f64::from(w)/f64::from(iw),"scaleY":f64::from(h)/f64::from(ih),
        "displayIndex":index,"label":label,"capturedAt":SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis()});
    let cursor_over_target = target_hwnd.is_none_or(|hwnd| cursor_over_window(hwnd, &pt));
    if p["showCursor"] != false
        && cursor_over_target
        && let Some(at) = crate::geometry::image_point(&pt, &mapping)
    {
        mark(
            pixels,
            iw,
            ih,
            at["x"].as_i64().unwrap() as i32,
            at["y"].as_i64().unwrap() as i32,
        );
    }
    let mut out = Vec::new();
    let mime =
        if p["format"] == "png" {
            // Pack RGB into the same allocation. Each destination precedes its source.
            let count = pixels.len() / 4;
            for i in 0..count {
                let [b, g, r] = [pixels[i * 4], pixels[i * 4 + 1], pixels[i * 4 + 2]];
                pixels[i * 3..i * 3 + 3].copy_from_slice(&[r, g, b]);
            }
            let mut encoder = png::Encoder::new(&mut out, iw as u32, ih as u32);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_compression(png::Compression::Fast);
            encoder
                .write_header()?
                .write_image_data(&pixels[..count * 3])?;
            "image/png"
        } else {
            jpeg_encoder::Encoder::new(&mut out, p["quality"].as_u64().unwrap_or(85) as u8)
                .encode(pixels, iw as u16, ih as u16, jpeg_encoder::ColorType::Bgra)?;
            "image/jpeg"
        };
    let mut shot = json!({
        "mapping": mapping,
        "cursor": pt,
        "cursorOverTarget": cursor_over_target,
        "activeWindow": active(),
        "mimeType": mime
    });
    shot["base64"] = V::String(STANDARD.encode(out));
    Ok(shot)
}

fn scaled_size(w: i32, h: i32, p: &V) -> (i32, i32) {
    let ratio = (p["maxWidth"].as_f64().unwrap_or(1280.0) / f64::from(w))
        .min(p["maxHeight"].as_f64().unwrap_or(65535.0) / f64::from(h))
        .min(1.0);
    let scaled = |n: i32| (f64::from(n) * ratio).round().max(1.0) as i32;
    (scaled(w), scaled(h))
}
