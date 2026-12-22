use anyhow::{Context, Result, ensure};
use serde_json::{Value as V, json};

fn n(v: &V, k: &str) -> Result<f64> {
    v[k].as_f64().with_context(|| format!("Missing {k}"))
}
fn round(x: f64) -> i32 {
    (x + 0.5).floor() as i32
}

/// Fit within maxWidth and maxHeight without ever upscaling.
pub fn scaled_size(w: i32, h: i32, p: &V) -> (i32, i32) {
    let ratio = (p["maxWidth"].as_f64().unwrap_or(1280.0) / f64::from(w))
        .min(p["maxHeight"].as_f64().unwrap_or(65535.0) / f64::from(h))
        .min(1.0);
    let scaled = |n: i32| (f64::from(n) * ratio).round().max(1.0) as i32;
    (scaled(w), scaled(h))
}

pub fn point(x: f64, y: f64, screen: bool, c: &V, b: &V) -> Result<V> {
    let axis =
        |v: f64, k: &str, size: &str, origin: &str, pixels: &str, scale: &str| -> Result<i32> {
            let min = n(b, k)?;
            let max = min + n(b, size)?;
            let value = if !screen && !c.is_null() {
                let limit = n(c, pixels)?;
                ensure!(v >= 0.0 && v <= limit, "Image coordinate out of bounds");
                n(c, origin)? + v.min(limit - 1.0) * n(c, scale)?
            } else {
                v
            };
            let result = round(value);
            ensure!(
                f64::from(result) >= min && f64::from(result) < max,
                "Point outside desktop bounds"
            );
            Ok(result)
        };
    Ok(
        json!({"x":axis(x,"x","width","originX","imageWidth","scaleX")?,
        "y":axis(y,"y","height","originY","imageHeight","scaleY")?}),
    )
}

pub fn image_point(pt: &V, c: &V) -> Option<V> {
    if c.is_null() {
        return None;
    }
    let axis = |k: &str, origin: &str, scale: &str, size: &str| {
        let offset = (pt[k].as_f64()? - c[origin].as_f64()?) / c[scale].as_f64()?;
        let limit = c[size].as_f64()?;
        (0.0..limit)
            .contains(&offset)
            .then(|| round(offset.min(limit - 1.0)))
    };
    Some(json!({
        "x":axis("x","originX","scaleX","imageWidth")?,
        "y":axis("y","originY","scaleY","imageHeight")?
    }))
}

pub fn zoom(args: &V, c: &V, b: &V) -> Result<V> {
    let axis = |first: &str,
                last: &str,
                k: &str,
                size: &str,
                origin: &str,
                pixels: &str,
                scale: &str|
     -> Result<(i32, i32)> {
        let (a, z) = (n(args, first)?, n(args, last)?);
        let (mut lo, mut hi) = (a.min(z), a.max(z));
        ensure!(hi - lo >= 4.0, "Zoom needs at least four pixels per axis");
        if args["coordSpace"] != "screen" && !c.is_null() {
            lo = n(c, origin)? + lo.max(0.0) * n(c, scale)?;
            hi = n(c, origin)? + hi.min(n(c, pixels)?) * n(c, scale)?;
        }
        lo = lo.floor().max(n(b, k)?);
        hi = hi.ceil().min(n(b, k)? + n(b, size)?);
        ensure!(hi > lo, "Zoom outside capture");
        Ok((lo as i32, (hi - lo) as i32))
    };
    let (x, w) = axis("x1", "x2", "x", "width", "originX", "imageWidth", "scaleX")?;
    let (y, h) = axis(
        "y1",
        "y2",
        "y",
        "height",
        "originY",
        "imageHeight",
        "scaleY",
    )?;
    Ok(json!({"x":x,"y":y,"width":w,"height":h}))
}
