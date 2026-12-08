//! Validation of a texture sheet, either generated or brought ready-made.

use crate::image::Image;

#[derive(Debug, Clone, PartialEq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub severity: Severity,
    /// Index of the frame (0 = first, row by row), when the finding is about a frame.
    pub frame: Option<usize>,
    pub text: String,
    pub source: &'static str,
}

const SOURCE_GRID: &str = "doc ParticleEmitter.FlipbookIncompatible: size must be an exact multiple of the flipbook layout";
const SOURCE_SIZE: &str = "community; not confirmed in the official docs";
const SOURCE_MARGIN: &str = "study video 5: the texture's box shows";
const SOURCE_COLOR: &str = "study videos 1, 3 and 5: white texture tinted by the game";
const SOURCE_SHAPE: &str = "real project lesson: PNG moving";
const SOURCE_EMPTY: &str = "study video 4";
const SOURCE_MODERATION: &str = "study video 5: red gets moderated";

/// Alpha above this counts as a visible pixel.
const ALPHA_VISIBLE: u8 = 8;
/// Alpha above this counts as part of the shape (for the shape-change rule).
const ALPHA_SHAPE: u8 = 64;
const MARGIN_MIN: usize = 4;
const SHAPE_SIDE: usize = 32;
const SHAPE_LIMIT: f64 = 0.05;

/// Checks the sheet. A buffer that does not match w and h returns an empty list, with no finding:
/// there is no way to check pixels safely. Images from `new`, `from_alpha` and `open_png` always match.
pub fn validate(img: &Image, cols: u32, rows: u32, tinted: bool) -> Vec<Finding> {
    if !buffer_ok(img) {
        let t = format!("corrupted image: {} bytes do not match {}x{} RGBA", img.rgba.len(), img.w, img.h);
        return vec![finding(Severity::Error, None, t, "file integrity")];
    }
    let mut findings = Vec::new();

    // 1. Grid: size must be an exact multiple. Without a valid grid there are no frames to check.
    let size = frame_size(img, cols, rows);
    if size.is_none() {
        findings.push(finding(
            Severity::Error,
            None,
            format!("{}x{} does not divide into {cols}x{rows} whole frames", img.w, img.h),
            SOURCE_GRID,
        ));
    }

    // 2. Square, power of 2, from 8 to 1024 px.
    let size_ok = img.w == img.h && img.w.is_power_of_two() && (8..=1024).contains(&img.w);
    if !size_ok {
        findings.push(finding(
            Severity::Warning,
            None,
            format!("{}x{}: use square, power of 2, from 8 to 1024 px", img.w, img.h),
            SOURCE_SIZE,
        ));
    }

    // 4 and 7: color count over all visible pixels.
    let (mut visible, mut colored, mut reds) = (0u64, 0u64, 0u64);
    for p in img.rgba.chunks_exact(4).filter(|p| p[3] > ALPHA_VISIBLE) {
        visible += 1;
        let max = p[0].max(p[1]).max(p[2]);
        let min = p[0].min(p[1]).min(p[2]);
        if max - min > 24 {
            colored += 1;
        }
        if p[0] > 150 && p[1] < 90 && p[2] < 90 {
            reds += 1;
        }
    }
    // More than 2% of the visible ones colored.
    if tinted && colored * 50 > visible {
        findings.push(finding(
            Severity::Error,
            None,
            format!("{colored} of {visible} visible pixels are colored; tinted needs white or gray"),
            SOURCE_COLOR,
        ));
    }
    // More than 5% of the visible ones red.
    if reds * 20 > visible {
        findings.push(finding(
            Severity::Error,
            None,
            "red that looks like blood: Roblox may moderate".into(),
            SOURCE_MODERATION,
        ));
    }

    if let Some((fw, fh)) = size {
        let n = cols as usize * rows as usize;

        // 3. Margin: no visible pixel less than 4 px from the frame edge.
        for k in 0..n {
            let (x0, y0) = ((k % cols as usize) * fw, (k / cols as usize) * fh);
            let mut smallest: Option<usize> = None;
            for y in 0..fh {
                for x in 0..fw {
                    if img.alpha((x0 + x) as u32, (y0 + y) as u32) > ALPHA_VISIBLE {
                        let d = x.min(y).min(fw - 1 - x).min(fh - 1 - y);
                        if d < MARGIN_MIN && smallest.map_or(true, |m| d < m) {
                            smallest = Some(d);
                        }
                    }
                }
            }
            if let Some(d) = smallest {
                findings.push(finding(
                    Severity::Error,
                    Some(k),
                    format!("frame {} touches the edge ({d} px; minimum {MARGIN_MIN} px)", k + 1),
                    SOURCE_MARGIN,
                ));
            }
        }

        // 6. First frame must have something.
        if (0..fh).all(|y| (0..fw).all(|x| img.alpha(x as u32, y as u32) <= ALPHA_VISIBLE)) {
            findings.push(finding(Severity::Warning, Some(0), "first frame is empty".into(), SOURCE_EMPTY));
        }

        // 5. Frames must change shape, not just size or place. Only with a valid grid
        // and more than one frame; in those cases shape_change measures for real.
        if n > 1 {
            let change = shape_change(img, cols, rows);
            if change < SHAPE_LIMIT {
                findings.push(finding(
                    Severity::Error,
                    None,
                    format!(
                        "frames only change size or position, not shape (change {})",
                        format!("{change:.2}").replace('.', ",")
                    ),
                    SOURCE_SHAPE,
                ));
            }
        }
    }

    findings
}

/// Mean of (1 - IoU) between consecutive frames, in row order. Each frame is binarized
/// (alpha > 64), cropped to its bounding box and resampled by nearest neighbor to 32x32.
/// Does not discount rotation. Returns 0.0 when there is nothing to measure: invalid grid,
/// inconsistent buffer or fewer than 2 frames.
pub fn shape_change(img: &Image, cols: u32, rows: u32) -> f64 {
    let Some((fw, fh)) = frame_size(img, cols, rows) else {
        return 0.0;
    };
    let n = cols as usize * rows as usize;
    if n < 2 {
        return 0.0;
    }
    let shapes: Vec<Vec<bool>> = (0..n)
        .map(|k| {
            let (x0, y0) = ((k % cols as usize) * fw, (k / cols as usize) * fh);
            normalize(&mask(img, x0, y0, fw, fh), fw, fh)
        })
        .collect();
    let sum: f64 = shapes.windows(2).map(|pair| difference(&pair[0], &pair[1])).sum();
    sum / (n - 1) as f64
}

/// Size of a frame, if the grid divides the image into whole, non-empty frames.
fn frame_size(img: &Image, cols: u32, rows: u32) -> Option<(usize, usize)> {
    let grid_ok = cols > 0 && rows > 0 && img.w > 0 && img.h > 0 && img.w % cols == 0 && img.h % rows == 0;
    if !grid_ok || !buffer_ok(img) {
        return None;
    }
    Some(((img.w / cols) as usize, (img.h / rows) as usize))
}

/// RGBA buffer consistent with w and h, checked without overflowing.
fn buffer_ok(img: &Image) -> bool {
    (img.w as usize).checked_mul(img.h as usize).and_then(|p| p.checked_mul(4)) == Some(img.rgba.len())
}

/// Frame binarized (alpha > 64), row by row.
fn mask(img: &Image, x0: usize, y0: usize, fw: usize, fh: usize) -> Vec<bool> {
    let mut m = Vec::with_capacity(fw * fh);
    for y in 0..fh {
        for x in 0..fw {
            m.push(img.alpha((x0 + x) as u32, (y0 + y) as u32) > ALPHA_SHAPE);
        }
    }
    m
}

/// Crops the bounding box of the lit pixels and resamples by nearest neighbor to 32x32,
/// sampling the center of each cell. An empty frame becomes 32x32 of false.
pub(crate) fn normalize(m: &[bool], fw: usize, fh: usize) -> Vec<bool> {
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for y in 0..fh {
        for x in 0..fw {
            if m[y * fw + x] {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    if x0 == usize::MAX {
        return vec![false; SHAPE_SIDE * SHAPE_SIDE];
    }
    let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut out = Vec::with_capacity(SHAPE_SIDE * SHAPE_SIDE);
    for v in 0..SHAPE_SIDE {
        let sy = y0 + (((v as f64 + 0.5) * bh as f64 / SHAPE_SIDE as f64) as usize).min(bh - 1);
        for u in 0..SHAPE_SIDE {
            let sx = x0 + (((u as f64 + 0.5) * bw as f64 / SHAPE_SIDE as f64) as usize).min(bw - 1);
            out.push(m[sy * fw + sx]);
        }
    }
    out
}

/// 1 - boolean IoU between two 32x32 shapes. Two empty ones give 0.
fn difference(a: &[bool], b: &[bool]) -> f64 {
    let (inter, union) = a
        .iter()
        .zip(b)
        .fold((0u32, 0u32), |(i, u), (p, q)| (i + (*p && *q) as u32, u + (*p || *q) as u32));
    if union == 0 {
        0.0
    } else {
        1.0 - inter as f64 / union as f64
    }
}

fn finding(severity: Severity, frame: Option<usize>, text: String, source: &'static str) -> Finding {
    Finding { severity, frame, text, source }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::new;

    /// White opaque image where `paints(x, y)` is true, transparent elsewhere.
    fn white(w: u32, h: u32, paints: impl Fn(u32, u32) -> bool) -> Image {
        let mut img = new(w, h);
        for y in 0..h {
            for x in 0..w {
                if paints(x, y) {
                    img.put(x, y, [255, 255, 255, 255]);
                }
            }
        }
        img
    }

    fn with_source(findings: &[Finding], source: &str) -> Vec<Finding> {
        findings.iter().filter(|a| a.source == source).cloned().collect()
    }

    fn errors_from(findings: &[Finding], source: &str) -> usize {
        findings.iter().filter(|a| a.source == source && a.severity == Severity::Error).count()
    }

    /// 2x2 sheet of circles with different radii, each at the center of its frame (32x32).
    fn scale_circles(radii: [f64; 4]) -> Image {
        white(64, 64, |x, y| {
            let (lx, ly) = ((x % 32) as f64 - 15.5, (y % 32) as f64 - 15.5);
            let r = radii[((y / 32) * 2 + x / 32) as usize];
            lx * lx + ly * ly <= r * r
        })
    }

    #[test]
    fn scale_without_shape_change_is_shape_error() {
        // Half-integer radii: with integer radii the circle gets 1 px tips that nearest neighbor
        // stretches differently at each scale (measured with the exact metric:
        // 0.064 for 6, 8, 10, 12). With half-integers the change is 0.047.
        let img = scale_circles([6.5, 8.5, 10.5, 12.5]);
        let m = shape_change(&img, 2, 2);
        assert!(m < 0.05, "change {m}");
        assert_eq!(errors_from(&validate(&img, 2, 2, false), SOURCE_SHAPE), 1);
    }

    #[test]
    fn different_shapes_give_no_shape_error() {
        let img = white(64, 64, |x, y| {
            let (lx, ly) = (x % 32, y % 32);
            let inside = (4..=27).contains(&lx) && (4..=27).contains(&ly);
            match (y / 32) * 2 + x / 32 {
                // circle
                0 => {
                    let (dx, dy) = (lx as f64 - 15.5, ly as f64 - 15.5);
                    dx * dx + dy * dy <= 81.0
                }
                // horizontal bar
                1 => inside && (14..=17).contains(&ly),
                // vertical bar
                2 => inside && (14..=17).contains(&lx),
                // cross
                _ => inside && ((lx as i32 - ly as i32).abs() <= 1 || ((lx + ly) as i32 - 31).abs() <= 1),
            }
        });
        assert!(shape_change(&img, 2, 2) > 0.05);
        assert_eq!(errors_from(&validate(&img, 2, 2, false), SOURCE_SHAPE), 0);
    }

    #[test]
    fn moving_and_scaling_is_not_a_change() {
        // Frame 0: 4x4 square in the corner. Frame 1: 20x20 square in the middle. Same shape.
        let img = white(64, 32, |x, y| {
            if x < 32 {
                (2..6).contains(&x) && (2..6).contains(&y)
            } else {
                (42..62).contains(&x) && (10..30).contains(&y)
            }
        });
        assert!(shape_change(&img, 2, 1) < 1e-9);
    }

    #[test]
    fn shape_change_is_zero_for_invalid_input() {
        assert_eq!(shape_change(&new(30, 30), 4, 4), 0.0);
        assert_eq!(shape_change(&new(30, 30), 0, 1), 0.0);
        // One frame only: nothing to compare.
        assert_eq!(shape_change(&new(8, 8), 1, 1), 0.0);
        // Buffer that does not match w and h.
        let broken = Image { w: 8, h: 8, rgba: vec![0; 10] };
        assert_eq!(shape_change(&broken, 2, 2), 0.0);
    }

    #[test]
    fn wrong_buffer_is_error_without_panic() {
        let img = Image { w: 8, h: 8, rgba: vec![0; 10] };
        let a = validate(&img, 2, 2, true);
        assert!(a.len() == 1 && a[0].severity == Severity::Error, "{a:?}");
    }

    #[test]
    fn pixel_1_px_from_edge_is_margin_error() {
        // Frame 2 (bottom left), local pixel (1, 5): 1 px from the edge.
        // Frame 0 has local pixel (4, 4): it is at the allowed limit.
        let img = white(64, 64, |x, y| (x, y) == (4, 4) || (x, y) == (1, 37));
        let findings = validate(&img, 2, 2, false);
        let margin = with_source(&findings, SOURCE_MARGIN);
        assert_eq!(margin.len(), 1, "{margin:?}");
        assert_eq!(margin[0].severity, Severity::Error);
        assert_eq!(margin[0].frame, Some(2));
        assert!(margin[0].text.contains("1 px"), "{}", margin[0].text);
    }

    #[test]
    fn size_100_is_power_of_2_warning() {
        let img = new(100, 100);
        let findings = validate(&img, 1, 1, false);
        let sizes = with_source(&findings, SOURCE_SIZE);
        assert_eq!(sizes.len(), 1);
        assert_eq!(sizes[0].severity, Severity::Warning);
    }

    #[test]
    fn grid_that_does_not_divide_is_error() {
        let img = new(30, 30);
        let findings = validate(&img, 4, 4, false);
        let grid = with_source(&findings, SOURCE_GRID);
        assert_eq!(grid.len(), 1);
        assert_eq!(grid[0].severity, Severity::Error);
        assert_eq!(grid[0].frame, None);
        // Zero grid is also a grid error, not division by zero.
        assert_eq!(errors_from(&validate(&img, 0, 4, false), SOURCE_GRID), 1);
    }

    #[test]
    fn pure_blue_in_tinted_is_color_error() {
        let mut img = new(8, 8);
        img.put(3, 3, [0, 0, 255, 255]);
        assert_eq!(errors_from(&validate(&img, 1, 1, true), SOURCE_COLOR), 1);
        // Without tinting, the same color is not a problem.
        assert_eq!(errors_from(&validate(&img, 1, 1, false), SOURCE_COLOR), 0);
    }

    #[test]
    fn red_sheet_is_moderation_error() {
        let mut img = new(8, 8);
        for y in 0..8 {
            for x in 0..8 {
                img.put(x, y, [200, 30, 30, 255]);
            }
        }
        assert_eq!(errors_from(&validate(&img, 1, 1, false), SOURCE_MODERATION), 1);
    }

    #[test]
    fn empty_first_frame_is_warning() {
        // Frame 0 empty, frame 1 with a circle.
        let img = white(64, 32, |x, y| {
            let (dx, dy) = (x as f64 - 47.5, y as f64 - 15.5);
            x >= 32 && dx * dx + dy * dy <= 100.0
        });
        let findings = validate(&img, 2, 1, false);
        let empty = with_source(&findings, SOURCE_EMPTY);
        assert_eq!(empty.len(), 1);
        assert_eq!(empty[0].severity, Severity::Warning);
        assert_eq!(empty[0].frame, Some(0));
    }
}
