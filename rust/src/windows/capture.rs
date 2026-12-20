use super::*;
use anyhow::{Context, bail};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::time::{SystemTime, UNIX_EPOCH};

// The DIB and both DCs stay on the creating thread. Release everything on
// partial initialization, failed blits and encoder errors as well as success.
#[derive(Default)]
struct Surface {
    screen: HDC,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}
impl Drop for Surface {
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
            if !self.screen.is_null() {
                ReleaseDC(null_mut(), self.screen);
            }
        }
    }
}
impl Surface {
    fn capture(&mut self, source: [i32; 4], width: i32, height: i32) -> Result<&mut [u8]> {
        let [x, y, w, h] = source;
        ensure!(
            width > 0 && height > 0 && i64::from(width) * i64::from(height) <= 32_000_000,
            "Capture too large. Set maxHeight or select one display"
        );
        let mut info = BITMAPINFO::default();
        let header = &mut info.bmiHeader;
        header.biSize = size_of_val(header) as u32;
        header.biWidth = width;
        header.biHeight = -height; // top-down BGRA with no row padding
        header.biPlanes = 1;
        header.biBitCount = 32;
        let mut bits = null_mut();
        unsafe {
            self.screen = GetDC(null_mut());
            ensure!(!self.screen.is_null(), "No screen DC");
            self.dc = CreateCompatibleDC(self.screen);
            ensure!(!self.dc.is_null(), "No capture DC");
            self.bitmap =
                CreateDIBSection(self.screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            ensure!(
                !self.bitmap.is_null() && !bits.is_null(),
                "Could not allocate screenshot"
            );
            self.old = SelectObject(self.dc, self.bitmap);
            ensure!(!self.old.is_null(), "Could not select screenshot bitmap");
            let ok = if width == w && height == h {
                BitBlt(self.dc, 0, 0, w, h, self.screen, x, y, SRCCOPY | CAPTUREBLT)
            } else {
                SetStretchBltMode(self.dc, HALFTONE);
                SetBrushOrgEx(self.dc, 0, 0, null_mut());
                StretchBlt(
                    self.dc,
                    0,
                    0,
                    width,
                    height,
                    self.screen,
                    x,
                    y,
                    w,
                    h,
                    SRCCOPY | CAPTUREBLT,
                )
            };
            ensure!(ok != 0 && GdiFlush() != 0, "Desktop capture failed");
            // GDI has finished writing the entire 32bpp DIB. The borrow cannot
            // outlive this Surface and no more GDI calls touch it until drop.
            Ok(std::slice::from_raw_parts_mut(
                bits.cast(),
                (width * height * 4) as usize,
            ))
        }
    }
}
fn area(p: &V) -> Result<(V, V, String)> {
    if p["region"].is_object() {
        return Ok((p["region"].clone(), V::Null, "region".into()));
    }
    if let Some(id) = p["windowId"].as_str() {
        let h = id.parse::<isize>()? as HWND;
        let w = window(h, unsafe { GetForegroundWindow() });
        ensure!(
            w["isMinimized"] == false && unsafe { IsWindowVisible(h) } != 0,
            "Window unavailable"
        );
        ensure!(w["pid"] == p["pid"], "Window changed before capture");
        return Ok((w["bounds"].clone(), V::Null, format!("window {id}")));
    }
    if p["display"] == "all" {
        return Ok((desktop(), V::Null, "all displays".into()));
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
    Ok((
        m["bounds"].clone(),
        m["index"].clone(),
        format!("display {}", m["index"]),
    ))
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
    let (b, index, label) = area(p)?;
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
    let ratio = (p["maxWidth"].as_f64().unwrap_or(1280.0) / f64::from(w))
        .min(p["maxHeight"].as_f64().unwrap_or(65535.0) / f64::from(h))
        .min(1.0);
    let scaled = |n: i32| (f64::from(n) * ratio).round().max(1.0) as i32;
    let (iw, ih) = (scaled(w), scaled(h));
    let mut surface = Surface::default();
    let pixels = surface.capture([x, y, w, h], iw, ih)?;
    let pt = cursor()?;
    let mapping = json!({"originX":x,"originY":y,"sourceWidth":w,"sourceHeight":h,
        "imageWidth":iw,"imageHeight":ih,"scaleX":f64::from(w)/f64::from(iw),"scaleY":f64::from(h)/f64::from(ih),
        "displayIndex":index,"label":label,"capturedAt":SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis()});
    if p["showCursor"] != false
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
    let mut shot = json!({"mapping":mapping,"cursor":pt,"activeWindow":active(),"mimeType":mime});
    shot["base64"] = V::String(STANDARD.encode(out));
    Ok(shot)
}
