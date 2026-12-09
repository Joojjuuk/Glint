//! Fingerprint of a reference video (internal plan §8, steps 1 and 2). Computation only, no I/O:
//! ffmpeg reads the video, called from main.rs, and hands the ready RGB frames over here.

use std::f64::consts::PI;

use serde_json::{json, Value};

use crate::image::Image;
use crate::preview::PreviewOutput;

/// Frame size and rate. `FILTER` asks ffmpeg for exactly that.
pub const W: usize = 256;
pub const H: usize = 144;
pub const FPS: f64 = 30.0;
pub const FILTER: &str = "fps=30,scale=256:144:force_original_aspect_ratio=decrease,pad=256:144:(ow-iw)/2:(oh-ih)/2";

/// Neighbors on each side used in the median (i-15..=i+15, excluding i itself): 1 s at 30 frames/s.
/// ponytail: an effect that stays still in the same place for more than ~RADIUS frames (0.5 s) disappears, because
/// the median absorbs it; with 4 frames not even a 0.3 s flash shows up whole.
/// A moving camera gives false positives (internal plan limit 13.7).
const RADIUS: usize = 15;
/// How much the pixel's L must exceed the median of its neighbors.
const LIMIT_DIFF: f32 = 0.12;
/// Pixel above this is bright enough to count.
const LIMIT_BRIGHT: f32 = 0.45;
/// Pixel above this is colorful enough to count.
const LIMIT_SAT: f32 = 0.35;
/// Sheet: up to 16 frames in 4 columns, effect in magenta.
const MAX_SHEET: usize = 16;
const SHEET_COLUMNS: usize = 4;
const MAGENTA: [u8; 3] = [255, 0, 255];
/// Side of the normalized shape (comes from `validate::normalize`).
const SHAPE_CHARS: usize = SIDE * SIDE;

#[derive(Debug, Clone, PartialEq)]
pub struct RefFrame {
    pub t: f64,
    /// Fraction of effect pixels.
    pub coverage: f64,
    /// Sum of L over the effect pixels, divided by the total number of pixels.
    pub brightness: f64,
    /// RGB average of the effect pixels; [0,0,0] if there are none.
    pub color: [u8; 3],
    /// x0, y0, x1, y1 (inclusive) of the effect pixels; [0,0,0,0] if there are none.
    pub bbox: [u32; 4],
    /// Shape cut to the bbox and resampled to 32x32, row by row.
    pub shape: Vec<bool>,
}

/// Luminance of an RGB pixel, in 0..1.
fn luminance(rgb: &[u8]) -> f32 {
    (0.2126 * rgb[0] as f32 + 0.7152 * rgb[1] as f32 + 0.0722 * rgb[2] as f32) / 255.0
}

/// HSV saturation, in 0..1.
fn saturation(rgb: &[u8]) -> f32 {
    let max = rgb.iter().copied().max().unwrap_or(0) as f32;
    let min = rgb.iter().copied().min().unwrap_or(0) as f32;
    if max == 0.0 { 0.0 } else { (max - min) / max }
}

/// Median of a non-empty list (average of the two middle values when the count is even).
fn median(v: &mut [f32]) -> f32 {
    v.sort_by(f32::total_cmp);
    let m = v.len() / 2;
    if v.len() % 2 == 1 { v[m] } else { (v[m - 1] + v[m]) / 2.0 }
}

/// Effect mask of each frame, one `bool` per pixel, row by row.
/// Effect = pixel whose L is above the median L of the neighboring frames by more than 0.12, and bright (L > 0.45)
/// or colorful (saturation > 0.35). A frame with no neighbor marks nothing.
/// A moving camera gives false positives: the background changes from one frame to the next and gets into the difference.
pub fn masks(frames: &[Vec<u8>], w: usize, h: usize) -> Vec<Vec<bool>> {
    let n = frames.len();
    let lums: Vec<Vec<f32>> = frames.iter().map(|q| q.chunks_exact(3).map(luminance).collect()).collect();
    let mut out = vec![vec![false; w * h]; n];
    let mut nbrs = Vec::with_capacity(2 * RADIUS);
    for i in 0..n {
        let (start, end) = (i.saturating_sub(RADIUS), (i + RADIUS).min(n - 1));
        for p in 0..w * h {
            nbrs.clear();
            nbrs.extend((start..=end).filter(|&j| j != i).map(|j| lums[j][p]));
            if nbrs.is_empty() {
                continue;
            }
            let l = lums[i][p];
            let diff = l - median(&mut nbrs);
            let rgb = &frames[i][p * 3..p * 3 + 3];
            out[i][p] = diff > LIMIT_DIFF && (l > LIMIT_BRIGHT || saturation(rgb) > LIMIT_SAT);
        }
    }
    out
}

/// Fingerprint of each frame: coverage, brightness, color, bbox and effect shape.
/// `t` is `i / fps`, starting at 0.
pub fn measure(frames: &[Vec<u8>], w: usize, h: usize, fps: f64) -> Vec<RefFrame> {
    let found = masks(frames, w, h);
    frames
        .iter()
        .zip(&found)
        .enumerate()
        .map(|(i, (rgb, m))| ref_frame(rgb, m, w, h, i as f64 / fps))
        .collect()
}

/// Fingerprint of one frame: `m` marks the effect pixels and `rgb` is the frame (w x h, RGB).
/// The reference uses the median mask; the preview, the difference to the base scene.
pub fn ref_frame(rgb: &[u8], m: &[bool], w: usize, h: usize, t: f64) -> RefFrame {
    let total = (w * h) as f64;
    let (mut n, mut sum_l, mut sum_rgb) = (0u64, 0f64, [0u64; 3]);
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for (p, &effect) in m.iter().enumerate() {
        if !effect {
            continue;
        }
        let px = &rgb[p * 3..p * 3 + 3];
        let (x, y) = ((p % w) as u32, (p / w) as u32);
        n += 1;
        sum_l += luminance(px) as f64;
        for c in 0..3 {
            sum_rgb[c] += px[c] as u64;
        }
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let (color, bbox) = if n == 0 {
        ([0; 3], [0; 4])
    } else {
        let color = sum_rgb.map(|s| ((s + n / 2) / n) as u8);
        (color, [x0, y0, x1, y1])
    };
    RefFrame {
        t,
        coverage: n as f64 / total,
        brightness: sum_l / total,
        color,
        bbox,
        shape: normalized_shape(m, w, h),
    }
}

/// Sheet of up to 16 evenly spaced frames, 4 columns, with the effect painted magenta.
pub fn sheet(frames: &[Vec<u8>], masks: &[Vec<bool>], w: usize, h: usize) -> Image {
    let n = frames.len();
    let k = n.min(MAX_SHEET);
    let rows = k.div_ceil(SHEET_COLUMNS);
    let (iw, ih) = (SHEET_COLUMNS * w, rows * h);
    let mut rgba = vec![255u8; iw * ih * 4];
    for j in 0..k {
        let i = j * n / k;
        let (x0, y0) = ((j % SHEET_COLUMNS) * w, (j / SHEET_COLUMNS) * h);
        for p in 0..w * h {
            let (x, y) = (p % w, p / w);
            let src = if masks[i][p] { &MAGENTA[..] } else { &frames[i][p * 3..p * 3 + 3] };
            let o = ((y0 + y) * iw + x0 + x) * 4;
            rgba[o..o + 3].copy_from_slice(src);
        }
    }
    Image { w: iw as u32, h: ih as u32, rgba }
}

/// `ref <name>: N frames, peak coverage X% at t=Y s`, with a decimal comma as in the rest of the CLI.
pub fn summary(name: &str, frames: &[RefFrame]) -> String {
    let mut peak: Option<&RefFrame> = None;
    for q in frames {
        if peak.map_or(true, |b| q.coverage > b.coverage) {
            peak = Some(q);
        }
    }
    match peak {
        None => format!("ref {name}: 0 frames"),
        Some(p) => format!(
            "ref {name}: {} frames, peak coverage {}% at t={} s",
            frames.len(),
            decimal_comma(p.coverage * 100.0, 1),
            decimal_comma(p.t, 2)
        ),
    }
}

pub fn decimal_comma(x: f64, decimals: usize) -> String {
    format!("{x:.decimals$}").replace('.', ",")
}

/// JSON of the fingerprint. `span` is the video interval in seconds, or null.
pub fn generate_json(name: &str, video: &str, span: Option<(f64, f64)>, fps: f64, frames: &[RefFrame]) -> String {
    let frames: Vec<Value> = frames
        .iter()
        .map(|q| {
            json!({
                "t": q.t,
                "coverage": q.coverage,
                "brightness": q.brightness,
                "color": q.color,
                "bbox": q.bbox,
                "shape": q.shape.iter().map(|&b| if b { '1' } else { '0' }).collect::<String>(),
            })
        })
        .collect();
    json!({
        "name": name,
        "video": video,
        "span": span.map(|(a, b)| json!([a, b])),
        "fps": fps,
        "w": W,
        "h": H,
        "frames": frames,
    })
    .to_string()
}

/// Reads the JSON of `generate_json`: (name, fps, frames).
pub fn read_json(text: &str) -> Result<(String, f64, Vec<RefFrame>), String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("unreadable JSON: {e}"))?;
    let name = v["name"].as_str().ok_or("field `name` missing")?.to_string();
    let fps = v["fps"].as_f64().ok_or("field `fps` missing")?;
    let list = v["frames"].as_array().ok_or("field `frames` missing")?;
    let frames = list.iter().map(read_frame).collect::<Result<Vec<_>, String>>()?;
    Ok((name, fps, frames))
}

fn read_frame(q: &Value) -> Result<RefFrame, String> {
    let real = |c: &str| q[c].as_f64().ok_or_else(|| format!("frame without `{c}`"));
    let integers = |c: &str, n: usize| -> Result<Vec<u64>, String> {
        let a = q[c].as_array().filter(|a| a.len() == n).ok_or_else(|| format!("`{c}` needs {n} numbers"))?;
        a.iter().map(|v| v.as_u64().ok_or_else(|| format!("`{c}` with invalid value"))).collect()
    };
    let color = integers("color", 3)?;
    let bbox = integers("bbox", 4)?;
    let shape = q["shape"]
        .as_str()
        .filter(|s| s.len() == SHAPE_CHARS && s.bytes().all(|b| b == b'0' || b == b'1'))
        .ok_or("`shape` needs 1024 characters 0/1")?;
    Ok(RefFrame {
        t: real("t")?,
        coverage: real("coverage")?,
        brightness: real("brightness")?,
        color: [color[0] as u8, color[1] as u8, color[2] as u8],
        bbox: [bbox[0] as u32, bbox[1] as u32, bbox[2] as u32, bbox[3] as u32],
        shape: shape.bytes().map(|b| b == b'1').collect(),
    })
}

/// Effect event on a brightness curve. Times in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub start: f64,
    pub peak: f64,
    pub end: f64,
    /// Time, after `end`, until the curve drops below 5% of the maximum.
    pub tail: f64,
}

/// Fraction of the maximum that defines the span of an event.
const THRESHOLD_EVENT: f64 = 0.20;
/// Fraction of the maximum below which the curve is over (for `tail`).
const THRESHOLD_TAIL: f64 = 0.05;
/// Spans separated by fewer frames below the threshold than this are joined.
const GAP_MAX: usize = 3;
/// Side of the shape used in `shape_change`. With 32, the thin wire of the rotated wind jagged (0.24 still).
const SIDE: usize = 64;
/// Rotations of 2° cover 0..358°. With 15° (24 rotations), the residue of up to 7.5° brought down the IoU of thin
/// rotated strokes: 0.45 on a star glint rotating 120°; with 2°, it drops to 0.16.
const ROTATIONS: usize = 180;

/// Events of a brightness curve, per frame. Without a positive maximum, there is no event.
pub fn events(curve: &[f64], fps: f64) -> Vec<Event> {
    let max = curve.iter().copied().fold(0.0, f64::max);
    if max <= 0.0 {
        return Vec::new();
    }
    let threshold = THRESHOLD_EVENT * max;
    // Spans (first, last frame) above the threshold; those with a short gap become one.
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (i, &v) in curve.iter().enumerate() {
        if v <= threshold {
            continue;
        }
        match spans.last_mut() {
            Some(last) if i - last.1 - 1 < GAP_MAX => last.1 = i,
            _ => spans.push((i, i)),
        }
    }
    let t = |i: usize| i as f64 / fps;
    let cut = THRESHOLD_TAIL * max;
    spans
        .into_iter()
        .map(|(start, end)| {
            let peak = (start..=end).max_by(|&a, &b| curve[a].total_cmp(&curve[b])).unwrap_or(start);
            // If the curve never drops below 5% until the end of the video, the tail goes to the last frame:
            // it is the only honest measure available (the request does not say what to do in that case).
            let until_drop = (end..curve.len()).find(|&j| curve[j] < cut).unwrap_or(curve.len() - 1);
            Event { start: t(start), peak: t(peak), end: t(end), tail: (until_drop - end) as f64 / fps }
        })
        .collect()
}

/// CIE76 color difference (Euclidean distance in L*a*b*, D65 white).
pub fn delta_e(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (lab(a), lab(b));
    ((la[0] - lb[0]).powi(2) + (la[1] - lb[1]).powi(2) + (la[2] - lb[2]).powi(2)).sqrt()
}

/// sRGB → linear → XYZ (D65) → L*a*b*.
fn lab(rgb: [u8; 3]) -> [f64; 3] {
    let linear = |c: u8| {
        let c = c as f64 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (linear(rgb[0]), linear(rgb[1]), linear(rgb[2]));
    let x = 0.4124564 * r + 0.3575761 * g + 0.1804375 * b;
    let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
    let z = 0.0193339 * r + 0.1191920 * g + 0.9503041 * b;
    let f = |t: f64| {
        const D: f64 = 6.0 / 29.0;
        if t > D * D * D { t.cbrt() } else { t / (3.0 * D * D) + 4.0 / 29.0 }
    };
    let (fx, fy, fz) = (f(x / 0.95047), f(y), f(z / 1.08883));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Average color of the frames, weighted by brightness. With no brightness at all, [0,0,0].
pub fn dominant_color(frames: &[RefFrame]) -> [u8; 3] {
    let weight: f64 = frames.iter().map(|q| q.brightness).sum();
    if weight <= 0.0 {
        return [0; 3];
    }
    let mut sum = [0f64; 3];
    for q in frames {
        for c in 0..3 {
            sum[c] += q.color[c] as f64 * q.brightness;
        }
    }
    sum.map(|s| (s / weight).round() as u8)
}

/// Threshold between still and animated, measured on the synthetic labeled set (m3-03): midpoint of max.
/// still 0.1854 (burst/Scale) and min animated 0.2877 (smoke). Values from `cargo test labeled -- --nocapture`.
pub const THRESHOLD_SHAPE: f64 = 0.2366;

/// Distances between frames compared by `shape_change`. Still does not change at any distance;
/// slow change (holes and ring width of the smoke, almost equal from one frame to the next) accumulates at larger
/// distances. Keeps the largest average: it is what separates smoke from still.
/// L = 8 catches the smoke, whose holes only show up after 40% of its life (with the alpha threshold relative to the
/// peak, the fade no longer erodes the wind thread and L = 8 no longer weighs on the still ones).
const LAGS: [usize; 4] = [1, 2, 4, 8];

/// For each distance L in `LAGS`: average, over pairs (i, i+L) of non-empty frames, of the smallest
/// (1 - IoU) between frame i in canonical form (`canonical`, not rotated) and frame i+L rotated by every multiple of 2°,
/// with 1 px tolerance (`dilate`). A 2 px tolerance was tested: it absorbs the discretization of thin arcs
/// (wind/Rotation drops to 0.15), but erases the 3 px ring in the disc x ring test.
/// Moving, scaling, rotating and lightening do not count. Returns the largest of these averages; with no valid pair, 0.
/// Accepts any SIDE x SIDE mask.
pub fn shape_change(shapes: &[Vec<bool>]) -> f64 {
    let empty = |f: &[bool]| !f.iter().any(|&b| b);
    // Each non-empty frame in all canonical rotations (index k = k·2°), already dilated.
    let rotated: Vec<Option<Vec<Vec<bool>>>> = shapes
        .iter()
        .map(|f| {
            (!empty(f)).then(|| {
                (0..ROTATIONS)
                    .map(|k| dilate(&canonical(f, k as f64 * 2.0 * PI / ROTATIONS as f64)))
                    .collect()
            })
        })
        .collect();
    LAGS.iter()
        .filter_map(|&lag| {
            let (mut sum, mut pairs) = (0.0, 0usize);
            for i in 0..shapes.len().saturating_sub(lag) {
                let (Some(a), Some(b)) = (&rotated[i], &rotated[i + lag]) else { continue };
                sum += b.iter().map(|rb| one_minus_iou(&a[0], rb)).fold(f64::INFINITY, f64::min);
                pairs += 1;
            }
            (pairs > 0).then(|| sum / pairs as f64)
        })
        .fold(0.0, f64::max)
}

/// Mask w x h resampled to SIDE x SIDE by the square whose side = the larger side of the bbox, centered on the bbox.
/// Equal scale on both axes. `normalize` does not work here: it stretches each axis up to SIDE, and a line at 8°
/// becomes a 45° diagonal; rotating the already stretched shape does not undo that (it was the 0.32 of a still rotating).
pub fn normalized_shape(m: &[bool], w: usize, h: usize) -> Vec<bool> {
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if m[y * w + x] {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    if x0 == usize::MAX {
        return vec![false; SIDE * SIDE];
    }
    let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
    let side = bw.max(bh) as f64;
    let ox = x0 as f64 + bw as f64 / 2.0 - side / 2.0;
    let oy = y0 as f64 + bh as f64 / 2.0 - side / 2.0;
    (0..SIDE * SIDE)
        .map(|p| {
            let sx = (ox + ((p % SIDE) as f64 + 0.5) * side / SIDE as f64).floor();
            let sy = (oy + ((p / SIDE) as f64 + 0.5) * side / SIDE as f64).floor();
            (0.0..w as f64).contains(&sx) && (0.0..h as f64).contains(&sy) && m[sy as usize * w + sx as usize]
        })
        .collect()
}

/// Shape in canonical coordinates: centroid in the middle, RMS radius = SIDE/5, rotated by `theta`. Inverse mapping:
/// each output pixel looks up its source pixel (no holes, even when the scale goes past 1).
/// No scale limit: a small shape also falls to the RMS radius, otherwise "scaling" would count.
fn canonical(m: &[bool], theta: f64) -> Vec<bool> {
    let pts: Vec<(f64, f64)> = (0..SIDE * SIDE)
        .filter(|&p| m[p])
        .map(|p| ((p % SIDE) as f64, (p / SIDE) as f64))
        .collect();
    let n = pts.len() as f64;
    let (cx, cy) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let (cx, cy) = (cx / n, cy / n);
    let rms = (pts.iter().map(|p| (p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sum::<f64>() / n).sqrt().max(0.5);
    let k = SIDE as f64 / 5.0 / rms;
    let (s, c) = theta.sin_cos();
    let middle = SIDE as f64 / 2.0;
    (0..SIDE * SIDE)
        .map(|p| {
            let (u, v) = ((p % SIDE) as f64 + 0.5 - middle, (p / SIDE) as f64 + 0.5 - middle);
            let (dx, dy) = ((c * u + s * v) / k, (-s * u + c * v) / k);
            let (x, y) = ((cx + dx).floor(), (cy + dy).floor());
            (0.0..SIDE as f64).contains(&x) && (0.0..SIDE as f64).contains(&y) && m[y as usize * SIDE + x as usize]
        })
        .collect()
}

/// SIDE x SIDE mask with each true pixel spread 1 px around it (3x3 neighborhood).
fn dilate(m: &[bool]) -> Vec<bool> {
    let n = SIDE as isize;
    (0..SIDE * SIDE)
        .map(|p| {
            let (x, y) = ((p % SIDE) as isize, (p / SIDE) as isize);
            (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    let (sx, sy) = (x + dx, y + dy);
                    (0..n).contains(&sx) && (0..n).contains(&sy) && m[sy as usize * SIDE + sx as usize]
                })
            })
        })
        .collect()
}

/// 1 - IoU between two masks of the same size. Two empty ones give 0.
fn one_minus_iou(a: &[bool], b: &[bool]) -> f64 {
    let (both, either) = a
        .iter()
        .zip(b)
        .fold((0u32, 0u32), |(i, u), (p, q)| (i + (*p && *q) as u32, u + (*p || *q) as u32));
    if either == 0 { 0.0 } else { 1.0 - both as f64 / either as f64 }
}

/// Columns of the side-by-side grid (internal plan §8: reference frames on top, preview below).
pub const SIDE_COLUMNS: usize = 8;

/// Events of the brightness curve of a series of frames.
pub fn events_of(frames: &[RefFrame], fps: f64) -> Vec<Event> {
    let curve: Vec<f64> = frames.iter().map(|q| q.brightness).collect();
    events(&curve, fps)
}

/// One table row: `diff` is preview minus reference; `ok` is whether it fits the tolerance.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub metric: String,
    pub reference: String,
    pub preview: String,
    pub diff: String,
    pub tolerance: String,
    pub ok: bool,
}

/// Number row with tolerance `max(abs, rel * |ref|)`. Without one of the sides, it does not pass.
fn line(metric: &str, r: Option<f64>, p: Option<f64>, abs: f64, rel: f64, tolerance: &str) -> Line {
    let fmt = |v: Option<f64>| v.map_or("–".to_string(), |x| decimal_comma(x, 2));
    let (diff, ok) = match (r, p) {
        (Some(r), Some(p)) => (format!("{:+.2}", p - r).replace('.', ","), (p - r).abs() <= abs.max(rel * r.abs())),
        _ => ("–".to_string(), false),
    };
    Line {
        metric: metric.into(),
        reference: fmt(r),
        preview: fmt(p),
        diff,
        tolerance: tolerance.into(),
        ok,
    }
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// Measures the reference and the preview with the same metrics (internal plan §8, step 4). The times must already be
/// aligned by the peak: only the count and the intervals between events do not depend on that.
pub fn compare(r: &[RefFrame], p: &[RefFrame], fps: f64) -> Vec<Line> {
    let (er, ep) = (events_of(r, fps), events_of(p, fps));
    let mut lines = vec![Line {
        metric: "number of events".into(),
        reference: er.len().to_string(),
        preview: ep.len().to_string(),
        diff: format!("{:+}", ep.len() as i64 - er.len() as i64),
        tolerance: "equal".into(),
        ok: er.len() == ep.len(),
    }];
    // Average interval between consecutive peaks: only exists with 2 or more events.
    let interval = |ev: &[Event]| (ev.len() >= 2).then(|| (ev[ev.len() - 1].peak - ev[0].peak) / (ev.len() - 1) as f64);
    if let Some(ir) = interval(&er) {
        lines.push(line("interval between peaks (s)", Some(ir), interval(&ep), 0.05, 0.0, "±0,05 s"));
    }
    // Duration of the 1st event.
    if let Some(a) = er.first() {
        let b = ep.first();
        lines.push(line("rise (s)", Some(a.peak - a.start), b.map(|e| e.peak - e.start), 0.0, 0.5, "±50%"));
        lines.push(line("fall (s)", Some(a.end - a.peak), b.map(|e| e.end - e.peak), 0.0, 0.5, "±50%"));
        lines.push(line("tail (s)", Some(a.tail), b.map(|e| e.tail), 0.1, 0.5, "±50% or ±0,1 s"));
    }
    let (cr, cp) = (dominant_color(r), dominant_color(p));
    let delta = delta_e(cr, cp);
    lines.push(Line {
        metric: "ΔE of dominant color".into(),
        reference: hex(cr),
        preview: hex(cp),
        diff: decimal_comma(delta, 1),
        tolerance: "< 20".into(),
        ok: delta < 20.0,
    });
    let shapes = |frames: &[RefFrame]| frames.iter().map(|q| q.shape.clone()).collect::<Vec<_>>();
    let (fr, fp) = (shape_change(&shapes(r)), shape_change(&shapes(p)));
    lines.push(line("shape change", Some(fr), Some(fp), 0.15, 0.0, "< 0,15"));
    let animates = |f: f64| if f > THRESHOLD_SHAPE { "yes" } else { "no" }.to_string();
    lines.push(Line {
        metric: "animates shape".into(),
        reference: animates(fr),
        preview: animates(fp),
        diff: "-".into(),
        tolerance: format!("> {}", decimal_comma(THRESHOLD_SHAPE, 2)),
        ok: (fr > THRESHOLD_SHAPE) == (fp > THRESHOLD_SHAPE),
    });
    lines
}

/// Table from `compare` as text, with the final line about shape and coverage.
pub fn format_table(lines: &[Line]) -> String {
    let mut s = format!(
        "{:<24} | {:>8} | {:>8} | {:>8} | {:<14} | ok/x\n",
        "metric", "ref", "preview", "diff", "tolerance"
    );
    for l in lines {
        let ok = if l.ok { "ok" } else { "x" };
        s += &format!(
            "{:<24} | {:>8} | {:>8} | {:>8} | {:<14} | {ok}\n",
            l.metric, l.reference, l.preview, l.diff, l.tolerance
        );
    }
    s += "shape and coverage not compared: different framing\n";
    s
}

/// `SIDE_COLUMNS` indices of reference frames, spaced between the start and the end of the tail of the 1st event
/// (the one aligned with the preview; with 0.1 s of margin before). Without an event, spaced across the whole
/// reference. Going up to the last event stretched the window and the preview fell out of the columns (atomic, 2 events).
pub fn instants(evs: &[Event], n: usize, fps: f64) -> Vec<usize> {
    if n == 0 {
        return Vec::new();
    }
    let (start, end) = match evs.first() {
        Some(a) => ((a.start - 0.1).max(0.0), a.end + a.tail),
        None => (0.0, (n - 1) as f64 / fps),
    };
    let i0 = ((start * fps).round() as usize).min(n - 1);
    let i1 = ((end * fps).round() as usize).min(n - 1).max(i0);
    (0..SIDE_COLUMNS).map(|k| i0 + k * (i1 - i0) / (SIDE_COLUMNS - 1)).collect()
}

/// Index of the frame whose time is closest to `t`.
fn nearest(times: &[f64], t: f64) -> usize {
    times
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - t).abs().total_cmp(&(b.1 - t).abs()))
        .map_or(0, |(i, _)| i)
}

/// Grid of `SIDE_COLUMNS` columns (W x H each, 2 px apart): `refs` (time, RGB) on top and, below,
/// the preview at time `t - offset`, which is when it matches the reference at `t`.
/// The preview is resampled by nearest neighbor. `s` must not be without frames.
pub fn side_by_side(refs: &[(f64, &[u8])], s: &PreviewOutput, offset: f64) -> Image {
    let (cw, ch) = (W, H);
    let k = refs.len();
    let (w, h) = (k * cw + k.saturating_sub(1) * 2, 2 * ch + 2);
    let mut out = Image { w: w as u32, h: h as u32, rgba: [0, 0, 0, 255].repeat(w * h) };
    for (c, (t, rgb)) in refs.iter().enumerate() {
        let x0 = c * (cw + 2);
        let frame = &s.frames[nearest(&s.times, t - offset)];
        for p in 0..cw * ch {
            let (x, y) = (p % cw, p / cw);
            let (xo, yo) = ((x0 + x) as u32, y as u32);
            out.put(xo, yo, [rgb[p * 3], rgb[p * 3 + 1], rgb[p * 3 + 2], 255]);
            let sx = (((x as f64 + 0.5) * frame.w as f64 / cw as f64) as u32).min(frame.w - 1);
            let sy = (((y as f64 + 0.5) * frame.h as f64 / ch as f64) as u32).min(frame.h - 1);
            out.put(xo, (ch + 2 + y) as u32, frame.px(sx, sy));
        }
    }
    out
}

/// `video` and `span` of the JSON of `generate_json`: what is needed to read the frames again.
pub fn origin(text: &str) -> Result<(String, Option<(f64, f64)>), String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("unreadable JSON: {e}"))?;
    let video = v["video"].as_str().ok_or("field `video` missing")?.to_string();
    let span = v["span"].as_array().and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?)));
    Ok((video, span))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instants_stay_in_first_event() {
        let ev = |i: f64, f: f64| Event { start: i, peak: i, end: f, tail: 0.1 };
        // 2nd event at 3 s: the columns cannot go past 1.0 + 0.1 s = frame 33.
        let idx = instants(&[ev(0.5, 1.0), ev(3.0, 3.5)], 150, 30.0);
        assert_eq!(idx.len(), SIDE_COLUMNS);
        assert_eq!(idx[0], 12);
        assert_eq!(*idx.last().unwrap(), 33);
    }

    /// `n` frames of w x h; `paint(i, p)` gives the RGB color of pixel `p` of frame `i`.
    fn scene(n: usize, w: usize, h: usize, paint: impl Fn(usize, usize) -> [u8; 3]) -> Vec<Vec<u8>> {
        (0..n).map(|i| (0..w * h).flat_map(|p| paint(i, p)).collect()).collect()
    }

    #[test]
    fn mask_catches_flash_and_ignores_fixed_background() {
        // Pixel 5 flashes white only on frame 4. Pixel 0 is white all the time: it is not an effect.
        let frames = scene(9, 4, 4, |i, p| {
            if p == 0 || (i == 4 && p == 5) { [255, 255, 255] } else { [40, 40, 40] }
        });
        let m = masks(&frames, 4, 4);
        assert!(m[4][5]);
        assert!(!m[4][0]);
        assert!(!m[3][5]);
        assert_eq!(m[4].iter().filter(|&&b| b).count(), 1);
    }

    #[test]
    fn mask_catches_4_frame_effect_in_middle_of_40() {
        // Pixel 0 is white on frames 15 to 18; pixel 1 is a fixed gray and never counts.
        let frames = scene(40, 2, 1, |i, p| {
            if p == 0 && (15..=18).contains(&i) { [255, 255, 255] } else { [40, 40, 40] }
        });
        let m = masks(&frames, 2, 1);
        for i in 15..=18 {
            assert!(m[i][0], "frame {i} should have the effect");
        }
        assert!(!m[14][0] && !m[19][0]);
        assert!(m.iter().all(|q| !q[1]));
    }

    #[test]
    fn mask_catches_10_frame_effect_whole_and_loses_the_40() {
        // ±15 window: a 10-frame effect shows up whole; still for 40 frames, the middle vanishes (limit).
        let short = scene(60, 2, 1, |i, p| if p == 0 && (25..=34).contains(&i) { [255; 3] } else { [40; 3] });
        let m = masks(&short, 2, 1);
        assert!((25..=34).all(|i| m[i][0]), "10-frame effect should show up whole");
        let long = scene(90, 2, 1, |i, p| if p == 0 && (20..=59).contains(&i) { [255; 3] } else { [40; 3] });
        let m = masks(&long, 2, 1);
        assert!(!m[40][0], "middle of an effect still for 40 frames should vanish");
    }

    #[test]
    fn mask_accepts_bright_or_colorful_and_rejects_dark_gray() {
        // Pixel 0: pure red over black (colorful, L 0.17). Pixel 1: gray 100 (L 0.39, no color).
        let frames = scene(9, 2, 1, |i, p| match (i == 4, p) {
            (true, 0) => [200, 0, 0],
            (true, 1) => [100, 100, 100],
            _ => [0, 0, 0],
        });
        assert_eq!(masks(&frames, 2, 1)[4], vec![true, false]);
    }

    #[test]
    fn mask_without_neighbor_marks_nothing() {
        let frames = scene(1, 2, 2, |_, _| [255, 255, 255]);
        assert_eq!(masks(&frames, 2, 2), vec![vec![false; 4]]);
    }

    #[test]
    fn measure_counts_coverage_brightness_color_bbox_and_shape() {
        // Frame 4: 2x2 white square in the corner (1,1)-(2,2) of a 4x4.
        let frames = scene(9, 4, 4, |i, p| {
            if i == 4 && [5, 6, 9, 10].contains(&p) { [255, 255, 255] } else { [0, 0, 0] }
        });
        let measured = measure(&frames, 4, 4, 30.0);
        assert_eq!(measured.len(), 9);

        let q = &measured[4];
        assert!((q.t - 4.0 / 30.0).abs() < 1e-12);
        assert!((q.coverage - 0.25).abs() < 1e-12);
        assert!((q.brightness - 0.25).abs() < 1e-12);
        assert_eq!(q.color, [255, 255, 255]);
        assert_eq!(q.bbox, [1, 1, 2, 2]);
        assert_eq!(q.shape.len(), SHAPE_CHARS);
        assert!(q.shape.iter().all(|&b| b));

        let empty = &measured[0];
        assert_eq!((empty.coverage, empty.brightness), (0.0, 0.0));
        assert_eq!(empty.color, [0, 0, 0]);
        assert_eq!(empty.bbox, [0, 0, 0, 0]);
        assert!(empty.shape.iter().all(|&b| !b));
    }

    #[test]
    fn sheet_paints_effect_magenta() {
        // Frame 1 has a (1,1) flash pixel; frame 0 is black. Sheet of 2 frames: 16x4.
        let frames = scene(2, 4, 4, |i, p| if i == 1 && p == 5 { [255, 255, 255] } else { [0, 0, 0] });
        let masks = masks(&frames, 4, 4);
        let img = sheet(&frames, &masks, 4, 4);
        assert_eq!((img.w, img.h), (16, 4));
        assert_eq!(img.px(5, 1), [255, 0, 255, 255]);
        assert_eq!(img.px(1, 1), [0, 0, 0, 255]);
    }

    #[test]
    fn json_round_trips() {
        let frames = scene(9, 4, 4, |i, p| {
            if i == 4 && [5, 6, 9, 10].contains(&p) { [200, 30, 90] } else { [0, 0, 0] }
        });
        let measured = measure(&frames, 4, 4, 30.0);
        let text = generate_json("box", "v.mp4", Some((0.5, 2.0)), 30.0, &measured);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["span"], json!([0.5, 2.0]));
        assert_eq!(v["frames"][4]["shape"].as_str().unwrap().len(), SHAPE_CHARS);

        let (name, fps, read) = read_json(&text).unwrap();
        assert_eq!(name, "box");
        assert_eq!(fps, 30.0);
        assert_eq!(read.len(), measured.len());
        // serde_json without the float_roundtrip feature reads floats with up to 1 ULP of error: I compare with tolerance.
        for (l, o) in read.iter().zip(&measured) {
            let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
            assert!(
                near(l.t, o.t) && near(l.coverage, o.coverage) && near(l.brightness, o.brightness),
                "{l:?} vs {o:?}"
            );
            assert_eq!((l.color, l.bbox, &l.shape), (o.color, o.bbox, &o.shape));
        }
    }

    #[test]
    fn json_without_span_writes_null() {
        let text = generate_json("x", "v.mp4", None, 30.0, &[]);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(v["span"].is_null());
    }

    #[test]
    fn read_json_rejects_garbage() {
        assert!(read_json("not json").is_err());
        assert!(read_json("{}").is_err());
        let no_shape = r#"{"name":"x","fps":30,"frames":[{"t":0,"coverage":0,"brightness":0,"color":[0,0,0],"bbox":[0,0,0,0],"shape":"01"}]}"#;
        assert!(read_json(no_shape).is_err());
    }

    #[test]
    fn summary_points_to_peak() {
        let q = |t: f64, c: f64| RefFrame {
            t,
            coverage: c,
            brightness: 0.0,
            color: [0; 3],
            bbox: [0; 4],
            shape: vec![false; SHAPE_CHARS],
        };
        let frames = [q(0.0, 0.01), q(0.5, 0.2), q(1.0, 0.05)];
        assert_eq!(summary("x", &frames), "ref x: 3 frames, peak coverage 20,0% at t=0,50 s");
        assert_eq!(summary("x", &[]), "ref x: 0 frames");
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn events_two_peaks_become_two_events_with_right_times() {
        // fps 10: peak 1 in frames 4..=6, peak 2 in frames 24..=26.
        let mut curve = vec![0.0; 40];
        curve[4..=6].copy_from_slice(&[0.5, 1.0, 0.5]);
        curve[24..=26].copy_from_slice(&[0.5, 0.8, 0.5]);
        let ev = events(&curve, 10.0);
        assert_eq!(ev.len(), 2, "{ev:?}");
        assert!(near(ev[0].start, 0.4) && near(ev[0].peak, 0.5) && near(ev[0].end, 0.6), "{ev:?}");
        assert!(near(ev[1].start, 2.4) && near(ev[1].peak, 2.5) && near(ev[1].end, 2.6), "{ev:?}");
        // Tail: the curve drops below 5% one frame after the end (0.1 s).
        assert!(near(ev[0].tail, 0.1) && near(ev[1].tail, 0.1), "{ev:?}");
    }

    #[test]
    fn events_gap_of_2_frames_joins_and_3_separates() {
        // Peaks with 2 frames below the threshold between them: only one event.
        let mut joined = vec![0.0; 12];
        joined[4..=5].copy_from_slice(&[0.5, 1.0]);
        joined[8..=9].copy_from_slice(&[0.9, 0.5]);
        let ev = events(&joined, 10.0);
        assert_eq!(ev.len(), 1, "{ev:?}");
        // The peak is the largest value of the whole span: frame 5 (1.0), not 8 (0.9).
        assert!(near(ev[0].start, 0.4) && near(ev[0].end, 0.9) && near(ev[0].peak, 0.5), "{ev:?}");

        // With 3 frames below the threshold, there are two.
        let mut apart = vec![0.0; 13];
        apart[4..=5].copy_from_slice(&[0.5, 1.0]);
        apart[9..=10].copy_from_slice(&[1.0, 0.5]);
        assert_eq!(events(&apart, 10.0).len(), 2);
    }

    #[test]
    fn events_tail_stops_when_curve_drops_below_5_percent() {
        // Max 1; end at 0.3 (frame 2); drops below 0.05 at frame 4 -> tail 0.2 s.
        let ev = events(&[1.0, 0.5, 0.3, 0.1, 0.0], 10.0);
        assert_eq!(ev.len(), 1);
        assert!(near(ev[0].end, 0.2) && near(ev[0].tail, 0.2), "{ev:?}");
    }

    #[test]
    fn events_tail_goes_to_end_if_curve_never_drops() {
        // End at 0.1 (frame 1); the curve stays between 5% and 20% up to the last frame (0.4 s):
        // tail = (4 - 1) / 10 = 0.3 s, neither infinite nor zero.
        let ev = events(&[1.0, 0.5, 0.1, 0.1, 0.1], 10.0);
        assert_eq!(ev.len(), 1);
        assert!(near(ev[0].end, 0.1) && near(ev[0].tail, 0.3), "{ev:?}");
    }

    #[test]
    fn events_zero_curve_has_no_event() {
        assert!(events(&[0.0; 10], 30.0).is_empty());
        assert!(events(&[], 30.0).is_empty());
    }

    #[test]
    fn delta_e_black_white_and_equal() {
        assert!((delta_e([0, 0, 0], [255, 255, 255]) - 100.0).abs() < 0.5);
        assert_eq!(delta_e([10, 200, 30], [10, 200, 30]), 0.0);
    }

    #[test]
    fn dominant_color_weighs_by_brightness() {
        let q = |brightness: f64, color: [u8; 3]| RefFrame {
            t: 0.0,
            coverage: 0.0,
            brightness,
            color,
            bbox: [0; 4],
            shape: Vec::new(),
        };
        // Weights 1 and 3: (0 * 1 + 100 * 3) / 4 = 75.
        assert_eq!(dominant_color(&[q(1.0, [0; 3]), q(3.0, [100; 3])]), [75; 3]);
        assert_eq!(dominant_color(&[q(0.0, [9; 3])]), [0; 3]);
    }

    /// SIDE x SIDE mask with the rectangle x0..=x1, y0..=y1.
    fn rectangle(x0: usize, x1: usize, y0: usize, y1: usize) -> Vec<bool> {
        (0..SIDE * SIDE).map(|p| (x0..=x1).contains(&(p % SIDE)) && (y0..=y1).contains(&(p / SIDE))).collect()
    }

    /// Disc of radius `r` centered in the middle of the mask.
    fn disc(r: f64) -> Vec<bool> {
        let c = (SIDE as f64 - 1.0) / 2.0;
        (0..SIDE * SIDE)
            .map(|p| {
                let (dx, dy) = ((p % SIDE) as f64 - c, (p / SIDE) as f64 - c);
                dx * dx + dy * dy <= r * r
            })
            .collect()
    }

    #[test]
    fn shape_change_ignores_move_scale_rotate() {
        // A 20x8 rectangle and the same one rotated 90°. Both go through `normalized_shape` (equal scale on the
        // axes): the rotated one becomes the same 20x8 rectangle, and shape A cannot be stretched by `normalize`.
        let a = normalized_shape(&rectangle(6, 25, 12, 19), SIDE, SIDE);
        let rotated = normalized_shape(&rectangle(12, 19, 6, 25), SIDE, SIDE);
        let v = shape_change(&[a.clone(), rotated]);
        assert!(v < 0.1, "{v}");

        // 4x4 square in the corner and 20x20 in the middle: same shape, other size and place.
        let small = normalized_shape(&rectangle(2, 5, 2, 5), SIDE, SIDE);
        let big = normalized_shape(&rectangle(10, 29, 10, 29), SIDE, SIDE);
        assert!(shape_change(&[small, big]) < 1e-9);
    }

    #[test]
    fn shape_change_disc_x_ring_is_large() {
        // Rectangle x circle would give only ~0.21: normalized by the bbox, the rectangle becomes a full square
        // and the disc covers π/4 of it. Disc x ring are truly different shapes.
        let full_disc = normalized_shape(&disc(10.0), SIDE, SIDE);
        let ring: Vec<bool> = disc(10.0).iter().zip(disc(7.0)).map(|(&a, b)| a && !b).collect();
        let m = shape_change(&[full_disc, normalized_shape(&ring, SIDE, SIDE)]);
        assert!(m > 0.3, "change {m}");
    }

    #[test]
    fn shape_change_ignores_pairs_with_empty_shape() {
        let a = rectangle(2, 5, 2, 5);
        let empty = vec![false; SIDE * SIDE];
        assert_eq!(shape_change(&[a.clone()]), 0.0);
        assert_eq!(shape_change(&[a.clone(), empty.clone()]), 0.0);
        assert_eq!(shape_change(&[empty, a]), 0.0);
    }
}

/// Synthetic labeled set (m3-03): still = image transformation of a fixed frame;
/// animated = real `frame_alpha` frames at life k/15, only for shapes that change shape.
#[cfg(test)]
mod labeled {
    use super::*;
    use crate::drawing::frame_alpha;
    use crate::texture::{parse, Tex};

    /// Side of the alpha frame, in px (128: the wind thread ends up with 2 px or more).
    const N: usize = 128;
    /// Frames per case.
    const FRAMES: usize = 16;

    const RING: &str = include_str!("../creation/textures/ring.glint");
    const CUT: &str = include_str!("../creation/textures/cut.glint");
    const CUT_REALISTIC: &str = include_str!("../creation/textures/cut_realistic.glint");
    const BURST: &str = include_str!("../creation/textures/burst.glint");
    const SMOKE: &str = include_str!("../creation/textures/smoke.glint");
    const WIND: &str = include_str!("../creation/textures/wind.glint");
    const STAR_GLINT: &str = include_str!("../creation/textures/star_glint.glint");

    #[derive(Debug, Clone, Copy)]
    enum Still {
        Translation,
        Scale,
        Rotation,
        Fade,
    }

    /// Alpha NxN -> mask (alpha > 0.25 of the frame's peak: fade does not change the shape) -> SIDE x SIDE shape.
    /// Uses `normalized_shape` (the bbox square), not `normalize`: `normalize` stretches each axis, and a rotation
    /// became another shape before the metric.
    fn shape_of(alpha: &[f32]) -> Vec<bool> {
        let peak = alpha.iter().cloned().fold(0.0f32, f32::max);
        let m: Vec<bool> = alpha.iter().map(|&a| a > 0.25 * peak).collect();
        normalized_shape(&m, N, N)
    }

    /// Bilinear interpolation (like a real antialiased rotation); outside the frame it is 0.
    fn sample(alpha: &[f32], x: f64, y: f64) -> f32 {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = ((x - x0) as f32, (y - y0) as f32);
        let at = |px: f64, py: f64| {
            if (0.0..N as f64).contains(&px) && (0.0..N as f64).contains(&py) {
                alpha[py as usize * N + px as usize]
            } else {
                0.0
            }
        };
        let top = at(x0, y0) * (1.0 - fx) + at(x0 + 1.0, y0) * fx;
        let bottom = at(x0, y0 + 1.0) * (1.0 - fx) + at(x0 + 1.0, y0 + 1.0) * fx;
        top * (1.0 - fy) + bottom * fy
    }

    /// Frame `k` (0 to 15) of the still transformation: the path goes from 0 to 1 in 15 steps.
    fn apply(alpha: &[f32], tr: Still, k: usize) -> Vec<f32> {
        let f = k as f64 / (FRAMES - 1) as f64;
        let c = (N as f64 - 1.0) / 2.0;
        if let Still::Fade = tr {
            let g = (1.0 - 0.7 * f) as f32;
            return alpha.iter().map(|a| a * g).collect();
        }
        (0..N * N)
            .map(|p| {
                let (x, y) = ((p % N) as f64, (p / N) as f64);
                let (sx, sy) = match tr {
                    // Shifts in a circle of radius 20 px (10 px at the 64 scale).
                    Still::Translation => {
                        let a = 2.0 * std::f64::consts::PI * f;
                        (x - 20.0 * a.sin(), y - 20.0 * a.cos())
                    }
                    // Scale 0.6 -> 1.2 around the center.
                    Still::Scale => {
                        let s = 0.6 + 0.6 * f;
                        (c + (x - c) / s, c + (y - c) / s)
                    }
                    // Rotates 0 -> 120° around the center.
                    Still::Rotation => {
                        let (s, co) = (120.0 * f).to_radians().sin_cos();
                        let (dx, dy) = (x - c, y - c);
                        (c + co * dx + s * dy, c - s * dx + co * dy)
                    }
                    Still::Fade => unreachable!(),
                };
                sample(alpha, sx, sy)
            })
            .collect()
    }

    /// One still case per transformation: 2 transformations per texture, 6 textures = 12 cases.
    fn still_cases() -> Vec<(String, Vec<Vec<bool>>)> {
        use Still::*;
        let sources = [
            ("cut", CUT, "bow", [Translation, Scale]),
            ("wind", WIND, "thread", [Rotation, Fade]),
            ("star_glint", STAR_GLINT, "star_shape", [Scale, Rotation]),
            ("smoke", SMOKE, "puff", [Translation, Fade]),
            ("cut_realistic", CUT_REALISTIC, "bow", [Rotation, Translation]),
            ("burst", BURST, "ray", [Scale, Fade]),
        ];
        let mut cases = Vec::new();
        for (name, source, shape, transforms) in sources {
            let t = parse(source).unwrap();
            let a0 = frame_alpha(&t, shape, 0.0, N as u32);
            for tr in transforms {
                let frames = (0..FRAMES).map(|k| shape_of(&apply(&a0, tr, k))).collect();
                cases.push((format!("{name}/{tr:?}"), frames));
            }
        }
        cases
    }

    /// The 16 frames of `shape` at life k/15.
    fn animated(source: &str, shape: &str) -> Vec<Vec<bool>> {
        let t: Tex = parse(source).unwrap();
        (0..FRAMES)
            .map(|k| shape_of(&frame_alpha(&t, shape, k as f64 / (FRAMES - 1) as f64, N as u32)))
            .collect()
    }

    /// Adds `delta` to each `seed = N` in the text.
    fn reseed(source: &str, delta: u32) -> String {
        const KEY: &str = "seed = ";
        let mut out = String::new();
        let mut rest = source;
        while let Some(i) = rest.find(KEY) {
            let (before, after) = rest.split_at(i + KEY.len());
            out.push_str(before);
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            let n: u32 = after[..digits].parse().unwrap();
            out.push_str(&(n + delta).to_string());
            rest = &after[digits..];
        }
        out.push_str(rest);
        out
    }

    /// Only shapes that change shape through rip/holes/sweep/grow. `magic_circle` and `star_glint`
    /// are left out: they only rotate and scale, and the metric ignores that on purpose.
    const ANIMATED: [(&str, &str, &str); 6] = [
        ("ring", RING, "wave"),
        ("cut", CUT, "bow"),
        ("cut_realistic", CUT_REALISTIC, "bow"),
        ("burst", BURST, "ray"),
        ("smoke", SMOKE, "puff"),
        ("wind", WIND, "thread"),
    ];

    /// 6 shapes + the same 6 with seed + 100 = 12 cases.
    fn animated_cases() -> Vec<(String, Vec<Vec<bool>>)> {
        let mut cases: Vec<(String, Vec<Vec<bool>>)> =
            ANIMATED.iter().map(|&(name, source, shape)| (name.to_string(), animated(source, shape))).collect();
        for &(name, source, shape) in &ANIMATED {
            let other = reseed(source, 100);
            cases.push((format!("{name}/seed+100"), animated(&other, shape)));
        }
        cases
    }

    #[test]
    fn metric_separates_still_from_animated() {
        let stills: Vec<(String, f64)> =
            still_cases().into_iter().map(|(n, q)| (n, shape_change(&q))).collect();
        let anims: Vec<(String, f64)> =
            animated_cases().into_iter().map(|(n, q)| (n, shape_change(&q))).collect();
        assert_eq!(stills.len(), 12);
        assert_eq!(anims.len(), 12);
        for (n, v) in &stills {
            eprintln!("still    {n:<26} {v:.4}");
        }
        for (n, v) in &anims {
            eprintln!("animated {n:<26} {v:.4}");
        }
        let max_still = stills.iter().map(|x| x.1).fold(f64::MIN, f64::max);
        let min_anim = anims.iter().map(|x| x.1).fold(f64::MAX, f64::min);
        let threshold = (max_still + min_anim) / 2.0;
        eprintln!("max still {max_still:.4} | min animated {min_anim:.4} | threshold {threshold:.4}");
        assert!(
            max_still < min_anim,
            "no separation: max still {max_still:.4} >= min animated {min_anim:.4}"
        );
    }
}
