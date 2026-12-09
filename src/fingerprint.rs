//! Uniqueness and cost warnings (project plan §4 and §5, layer 3: warnings, never block).
//!
//! Each effect and each texture sheet leaves a fingerprint: silhouette (binary 32x18 grid),
//! palette (up to 4 colors) and motion (coverage curve at 16 points). The store lives in
//! `.glint/fingerprints.json`, written and read by hand, without a crate.
//! The cost limits are from the default profile (taste and cost), adjustable later.

use std::path::Path;

use crate::format::Effect;
use crate::image::Image;
use crate::preview::PreviewOutput;
use crate::validate;

pub const FILE: &str = ".glint/fingerprints.json";
const COLUMNS_GRID: usize = 32;
const ROWS_GRID: usize = 18;
/// Minimum fraction of a grid cell that must be covered for it to count.
/// 🟡 Number chosen by me, with no source in the plan nor measurement: it is a guess, adjustable later.
const MIN_CELL: f64 = 0.1;
const COLORS: usize = 4;
const ITERATIONS: usize = 6;
const CURVE_POINTS: usize = 16;
/// Above this, uniqueness warning.
const UNIQUENESS_LIMIT: f64 = 0.9;
// Cost limits of the default profile.
const MAX_LIVE: usize = 500;
const MAX_LIGHTS: usize = 4;
const MAX_HIGHLIGHT: usize = 30;
const TEXTURE_PREFIX: &str = "texture:";

/// Fingerprint of an effect (with palette and curve) or of a texture sheet (with `shape`).
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub silhouette: String,
    pub palette: Vec<[u8; 3]>,
    pub motion: Vec<f64>,
    /// Shape change of the sheet (texture only).
    pub shape: Option<f64>,
    /// Path of the `.glint` source file of the texture (texture only). Two sheets from the same
    /// file are reuse, not copy.
    pub origin: Option<String>,
}

/// Fingerprint of the effect, taken from the peak frame of the preview.
pub fn from_effect(s: &PreviewOutput) -> Entry {
    let (w, h, palette) = match s.frames.get(s.peak) {
        Some(q) => (q.w as usize, q.h as usize, palette(q, &s.peak_mask)),
        None => (0, 0, Vec::new()),
    };
    let coverage: Vec<f64> = s.peak_mask.iter().map(|&m| f64::from(u8::from(m))).collect();
    Entry { silhouette: grid(&coverage, w, h), palette, motion: curve(&s.coverage), shape: None, origin: None }
}

/// Fingerprint of a texture sheet from `origin`: average silhouette of the frames and shape change.
pub fn from_texture(img: &Image, columns: u32, rows: u32, origin: &str) -> Entry {
    let (c, r) = (columns as usize, rows as usize);
    let (fw, fh) = (img.w as usize / c, img.h as usize / r);
    let mut average = vec![0.0; fw * fh];
    for k in 0..c * r {
        let (x0, y0) = ((k % c) * fw, (k / c) * fh);
        for y in 0..fh {
            for x in 0..fw {
                if img.alpha((x0 + x) as u32, (y0 + y) as u32) >= 128 {
                    average[y * fw + x] += 1.0 / (c * r) as f64;
                }
            }
        }
    }
    Entry {
        silhouette: grid(&average, fw, fh),
        palette: Vec::new(),
        motion: Vec::new(),
        shape: Some(round(validate::shape_change(img, columns, rows))),
        origin: Some(origin.to_string()),
    }
}

/// Store key of a texture sheet (`name.out`).
pub fn texture_key(name: &str) -> String {
    format!("{TEXTURE_PREFIX}{name}")
}

/// Similarity from 0 to 1. None if one fingerprint is of an effect and the other of a texture.
pub fn similarity(a: &Entry, b: &Entry) -> Option<f64> {
    match (a.shape, b.shape) {
        // Texture: 🟡 half silhouette, half shape change (no weight defined in the spec).
        (Some(fa), Some(fb)) => Some(0.5 * iou(&a.silhouette, &b.silhouette) + 0.5 * (1.0 - (fa - fb).abs())),
        // Effect: 0.5 silhouette + 0.25 palette + 0.25 motion.
        (None, None) => Some(
            0.5 * iou(&a.silhouette, &b.silhouette)
                + 0.25 * (1.0 - palette_distance(&a.palette, &b.palette))
                + 0.25 * (1.0 - curve_distance(&a.motion, &b.motion)),
        ),
        _ => None,
    }
}

/// Uniqueness warnings of `new` against the store entries with another key.
/// Texture from the same origin file (e.g. `examples/tex/star_glint.glint` used by two
/// effects) is reuse, not copy: it does not warn. The content does not enter that decision;
/// an identical texture from a different file warns like any other above 0.9.
pub fn uniqueness(key: &str, new: &Entry, store: &[(String, Entry)]) -> Vec<String> {
    store
        .iter()
        .filter(|(k, _)| k.as_str() != key)
        .filter_map(|(k, old)| {
            if new.origin.is_some() && new.origin == old.origin {
                return None;
            }
            let s = similarity(new, old)?;
            (s > UNIQUENESS_LIMIT).then(|| {
                format!("WARNING uniqueness: looks {:.0}% like \"{}\" from the same project", s * 100.0, without_prefix(k))
            })
        })
        .collect()
}

/// Compares the new fingerprints with the store, saves the store and returns the uniqueness warnings.
pub fn register(
    path: &Path,
    name: &str,
    effect: Entry,
    textures: Vec<(String, Entry)>,
) -> Result<Vec<String>, String> {
    let mut store = read_store(path)?;
    let news: Vec<(String, Entry)> = textures.into_iter().chain([(name.to_string(), effect)]).collect();
    // Everything against the store from before: the sheets of the same effect do not flag each other.
    let warnings = news.iter().flat_map(|(k, e)| uniqueness(k, e, &store)).collect();
    for (k, e) in news {
        save(&mut store, k, e);
    }
    write_store(path, &store)?;
    Ok(warnings)
}

/// Cost warnings of the default profile: peak of live particles, PointLight and Highlight.
pub fn cost(e: &Effect, peak_live: usize) -> Vec<String> {
    let count = |class: &str| e.objects.iter().filter(|o| o.class_name == class).count();
    let mut warnings = Vec::new();
    if peak_live > MAX_LIVE {
        warnings.push(format!("WARNING cost: peak of {peak_live} live particles (limit {MAX_LIVE})"));
    }
    let lights = count("PointLight");
    if lights > MAX_LIGHTS {
        warnings.push(format!("WARNING cost: {lights} PointLight (limit {MAX_LIGHTS})"));
    }
    let highlights = count("Highlight");
    if highlights > MAX_HIGHLIGHT {
        warnings.push(format!("WARNING cost: {highlights} Highlight (limit {MAX_HIGHLIGHT})"));
    }
    warnings
}

/// Reduces a per-pixel coverage (w x h, row by row) to the 32x18 grid of '0'/'1'.
/// A cell counts if at least `MIN_CELL` of it is covered.
fn grid(coverage: &[f64], w: usize, h: usize) -> String {
    let mut s = String::with_capacity(COLUMNS_GRID * ROWS_GRID);
    for gy in 0..ROWS_GRID {
        for gx in 0..COLUMNS_GRID {
            let (x0, x1) = (gx * w / COLUMNS_GRID, (gx + 1) * w / COLUMNS_GRID);
            let (y0, y1) = (gy * h / ROWS_GRID, (gy + 1) * h / ROWS_GRID);
            let cell = (y0..y1).flat_map(|y| (x0..x1).map(move |x| coverage[y * w + x]));
            let (sum, total) = cell.fold((0.0, 0usize), |(s, n), v| (s + v, n + 1));
            s.push(if total > 0 && sum >= MIN_CELL * total as f64 { '1' } else { '0' });
        }
    }
    s
}

/// Up to 4 average colors of the changed pixels.
fn palette(q: &Image, mask: &[bool]) -> Vec<[u8; 3]> {
    let points: Vec<[f64; 3]> = mask
        .iter()
        .enumerate()
        .filter(|(_, m)| **m)
        .map(|(i, _)| [0, 1, 2].map(|c| f64::from(q.rgba[i * 4 + c])))
        .collect();
    kmeans(&points, COLORS, ITERATIONS)
}

/// Simple k-means, with initial centers spread across the list (no random draw, so it is deterministic).
/// Returns only the centers that got some point.
fn kmeans(points: &[[f64; 3]], k: usize, iterations: usize) -> Vec<[u8; 3]> {
    if points.is_empty() {
        return Vec::new();
    }
    let k = k.min(points.len());
    let mut centers: Vec<[f64; 3]> =
        (0..k).map(|c| points[c * (points.len() - 1) / (k - 1).max(1)]).collect();
    for _ in 0..iterations {
        let mut sum = vec![([0.0; 3], 0usize); k];
        for p in points {
            let j = nearest(p, &centers);
            for c in 0..3 {
                sum[j].0[c] += p[c];
            }
            sum[j].1 += 1;
        }
        for (center, (s, n)) in centers.iter_mut().zip(&sum) {
            if *n > 0 {
                *center = s.map(|v| v / *n as f64);
            }
        }
    }
    let mut n = vec![0usize; k];
    for p in points {
        n[nearest(p, &centers)] += 1;
    }
    centers.iter().zip(&n).filter(|(_, n)| **n > 0).map(|(c, _)| c.map(|v| v.round() as u8)).collect()
}

fn nearest(p: &[f64; 3], centers: &[[f64; 3]]) -> usize {
    centers
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| dist(*p, **a).total_cmp(&dist(*p, **b)))
        .map_or(0, |(j, _)| j)
}

/// Coverage curve resampled to 16 points (linear interpolation) and normalized by the maximum.
fn curve(coverage: &[f64]) -> Vec<f64> {
    let n = coverage.len();
    if n == 0 {
        return vec![0.0; CURVE_POINTS];
    }
    let points: Vec<f64> = (0..CURVE_POINTS)
        .map(|k| {
            let pos = k as f64 * (n - 1) as f64 / (CURVE_POINTS - 1) as f64;
            let i = pos.floor() as usize;
            let j = (i + 1).min(n - 1);
            let f = pos - i as f64;
            coverage[i] * (1.0 - f) + coverage[j] * f
        })
        .collect();
    let max = points.iter().copied().fold(0.0, f64::max);
    points.iter().map(|v| round(if max > 0.0 { v / max } else { *v })).collect()
}

/// Intersection over union of the two silhouettes. With no cell marked, 0.
fn iou(a: &str, b: &str) -> f64 {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let inter = a.iter().zip(b).filter(|(x, y)| **x == b'1' && **y == b'1').count();
    let union = a.iter().zip(b).filter(|(x, y)| **x == b'1' || **y == b'1').count();
    if union == 0 { 0.0 } else { inter as f64 / union as f64 }
}

/// 🟡 Average distance between palettes, from 0 to 1. Each color is paired with the nearest one
/// of the other palette, in both directions. The distance is Euclidean RGB / 441 (≈ square root of
/// 3 × 255²), an approximation of ΔE/100; it is not CIEDE2000.
fn palette_distance(a: &[[u8; 3]], b: &[[u8; 3]]) -> f64 {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => 0.0,
        (true, false) | (false, true) => 1.0,
        _ => {
            let mean = |x: &[[u8; 3]], y: &[[u8; 3]]| -> f64 {
                let total: f64 = x
                    .iter()
                    .map(|c| y.iter().map(|d| dist(color(c), color(d))).fold(f64::MAX, f64::min))
                    .sum();
                total / x.len() as f64
            };
            ((mean(a, b) + mean(b, a)) / 2.0 / 441.0).min(1.0)
        }
    }
}

/// Average difference between two already normalized curves (0 to 1).
fn curve_distance(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f64>() / CURVE_POINTS as f64
}

fn color(c: &[u8; 3]) -> [f64; 3] {
    c.map(f64::from)
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f64>().sqrt()
}

fn round(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

fn without_prefix(key: &str) -> &str {
    key.strip_prefix(TEXTURE_PREFIX).unwrap_or(key)
}

fn save(store: &mut Vec<(String, Entry)>, key: String, e: Entry) {
    match store.iter_mut().find(|(k, _)| *k == key) {
        Some(pair) => pair.1 = e,
        None => store.push((key, e)),
    }
}

/// Reads the store. A file that does not exist is an empty store; an unreadable file is an error (it is not overwritten).
fn read_store(path: &Path) -> Result<Vec<(String, Entry)>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("could not read {}: {e}", path.display())),
    };
    let fail = |msg: String| format!("{} invalid, {msg} (delete the file to start over)", path.display());
    let mut p = Reader { s: text.as_bytes(), i: 0 };
    let root = p.value().map_err(fail)?;
    p.space();
    if p.i != p.s.len() {
        return Err(fail(p.error("extra text after the JSON")));
    }
    let Json::Obj(pairs) = root else {
        return Err(fail("the root is not an object".into()));
    };
    pairs.into_iter().map(|(k, v)| Ok((k, parse_entry(&v).map_err(fail)?))).collect()
}

fn write_store(path: &Path, store: &[(String, Entry)]) -> Result<(), String> {
    let mut s = String::from("{\n");
    for (i, (key, e)) in store.iter().enumerate() {
        let palette: Vec<String> = e.palette.iter().map(|c| format!("[{}, {}, {}]", c[0], c[1], c[2])).collect();
        let motion: Vec<String> = e.motion.iter().map(f64::to_string).collect();
        let shape = e.shape.map_or(String::new(), |f| format!(", \"shape\": {f}"));
        let origin = e.origin.as_ref().map_or(String::new(), |o| format!(", \"origin\": \"{}\"", escape(o)));
        let comma = if i + 1 < store.len() { "," } else { "" };
        s += &format!(
            "  \"{}\": {{\"silhouette\": \"{}\", \"palette\": [{}], \"motion\": [{}]{shape}{origin}}}{comma}\n",
            escape(key),
            e.silhouette,
            palette.join(", "),
            motion.join(", ")
        );
    }
    s.push_str("}\n");
    if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    }
    std::fs::write(path, s).map_err(|e| format!("could not write {}: {e}", path.display()))
}

fn parse_entry(v: &Json) -> Result<Entry, String> {
    let Json::Obj(pairs) = v else {
        return Err("fingerprint is not an object".into());
    };
    let field = |name: &str| -> Result<&Json, String> {
        pairs.iter().find(|(k, _)| k.as_str() == name).map(|(_, v)| v).ok_or(format!("missing `{name}`"))
    };
    let Json::Str(silhouette) = field("silhouette")? else {
        return Err("silhouette is not text".into());
    };
    let palette = arr(field("palette")?)?
        .iter()
        .map(|c| -> Result<[u8; 3], String> {
            match arr(c)? {
                [r, g, b] => Ok([num(r)?, num(g)?, num(b)?].map(|x| x as u8)),
                _ => Err("color with wrong number of channels".into()),
            }
        })
        .collect::<Result<_, _>>()?;
    let motion = arr(field("motion")?)?.iter().map(num).collect::<Result<_, _>>()?;
    let shape = match pairs.iter().find(|(k, _)| k.as_str() == "shape") {
        Some((_, v)) => Some(num(v)?),
        None => None,
    };
    let origin = match pairs.iter().find(|(k, _)| k.as_str() == "origin") {
        Some((_, Json::Str(o))) => Some(o.clone()),
        Some(_) => return Err("origin is not text".into()),
        None => None,
    };
    Ok(Entry { silhouette: silhouette.clone(), palette, motion, shape, origin })
}

/// Escapes `\` and `"` to fit in JSON text (the reader accepts only those escapes).
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn arr(v: &Json) -> Result<&[Json], String> {
    match v {
        Json::Arr(a) => Ok(a),
        _ => Err("expected list".into()),
    }
}

fn num(v: &Json) -> Result<f64, String> {
    match v {
        Json::Num(n) => Ok(*n),
        _ => Err("expected number".into()),
    }
}

/// The subset of JSON the store uses: object, list, text and number.
enum Json {
    Obj(Vec<(String, Json)>),
    Arr(Vec<Json>),
    Str(String),
    Num(f64),
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn space(&mut self) {
        while self.s.get(self.i).is_some_and(u8::is_ascii_whitespace) {
            self.i += 1;
        }
    }

    fn error(&self, msg: &str) -> String {
        format!("byte {}: {msg}", self.i)
    }

    fn current(&mut self) -> Option<u8> {
        self.space();
        self.s.get(self.i).copied()
    }

    fn expect(&mut self, c: u8) -> Result<(), String> {
        if self.current() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(self.error(&format!("expected '{}'", c as char)))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        match self.current() {
            Some(b'{') => {
                self.i += 1;
                let pairs = self.list(b'}', |p| {
                    let k = p.text()?;
                    p.expect(b':')?;
                    Ok((k, p.value()?))
                })?;
                Ok(Json::Obj(pairs))
            }
            Some(b'[') => {
                self.i += 1;
                Ok(Json::Arr(self.list(b']', |p| p.value())?))
            }
            Some(b'"') => Ok(Json::Str(self.text()?)),
            Some(c) if c == b'-' || c.is_ascii_digit() => {
                let ini = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || b"+-.eE".contains(c)) {
                    self.i += 1;
                }
                let n = std::str::from_utf8(&self.s[ini..self.i]).ok().and_then(|t| t.parse::<f64>().ok());
                n.map(Json::Num).ok_or_else(|| self.error("invalid number"))
            }
            _ => Err(self.error("unexpected value")),
        }
    }

    fn list<T>(&mut self, end: u8, item: impl Fn(&mut Self) -> Result<T, String>) -> Result<Vec<T>, String> {
        let mut v = Vec::new();
        if self.current() == Some(end) {
            self.i += 1;
            return Ok(v);
        }
        loop {
            v.push(item(self)?);
            match self.current() {
                Some(b',') => self.i += 1,
                Some(c) if c == end => {
                    self.i += 1;
                    return Ok(v);
                }
                _ => return Err(self.error("expected ',' or closing")),
            }
        }
    }

    fn text(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = Vec::new();
        loop {
            let c = self.s.get(self.i).copied().ok_or_else(|| self.error("unterminated text"))?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).map_err(|_| self.error("text is not UTF-8")),
                b'\\' => {
                    let e = self.s.get(self.i).copied().ok_or_else(|| self.error("unterminated escape"))?;
                    self.i += 1;
                    match e {
                        b'"' | b'\\' | b'/' => out.push(e),
                        _ => return Err(self.error("escape not accepted")),
                    }
                }
                _ => out.push(c),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format;

    fn filled(w: usize, h: usize, v: f64) -> Vec<f64> {
        vec![v; w * h]
    }

    fn effect(silhouette: char, color: [u8; 3], motion: f64) -> Entry {
        Entry {
            silhouette: silhouette.to_string().repeat(COLUMNS_GRID * ROWS_GRID),
            palette: vec![color],
            motion: vec![motion; CURVE_POINTS],
            shape: None,
            origin: None,
        }
    }

    fn texture(origin: &str, shape: f64) -> Entry {
        Entry { palette: vec![], motion: vec![], shape: Some(shape), origin: Some(origin.to_string()), ..effect('1', [0, 0, 0], 0.0) }
    }

    #[test]
    fn grid_full_and_empty() {
        assert_eq!(grid(&filled(64, 36, 1.0), 64, 36), "1".repeat(576));
        assert_eq!(grid(&filled(64, 36, 0.0), 64, 36), "0".repeat(576));
        assert_eq!(grid(&[], 0, 0), "0".repeat(576));
    }

    #[test]
    fn grid_marks_only_covered_cell() {
        // Each cell of 64x36 is 2x2 px: only the top-left one is covered.
        let mut cov = filled(64, 36, 0.0);
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            cov[y * 64 + x] = 1.0;
        }
        let g = grid(&cov, 64, 36);
        assert!(g.starts_with('1') && g[1..].chars().all(|c| c == '0'), "{g}");
    }

    #[test]
    fn kmeans_separates_two_groups() {
        let mut points = vec![[0.0, 0.0, 0.0]; 10];
        points.extend(vec![[255.0, 255.0, 255.0]; 10]);
        let mut colors = kmeans(&points, COLORS, ITERATIONS);
        colors.sort();
        assert_eq!(colors, vec![[0, 0, 0], [255, 255, 255]]);
        assert!(kmeans(&[], COLORS, ITERATIONS).is_empty());
    }

    #[test]
    fn curve_has_16_points_with_max_one() {
        let c = curve(&[0.0, 2.0, 4.0, 2.0, 0.0]);
        assert_eq!(c.len(), CURVE_POINTS);
        assert_eq!(c.iter().copied().fold(0.0, f64::max), 1.0);
        assert_eq!(curve(&[]), vec![0.0; CURVE_POINTS]);
    }

    #[test]
    fn similarity_of_equal_is_1_and_of_different_stays_below() {
        let a = effect('1', [10, 20, 30], 0.5);
        assert!((similarity(&a, &a).unwrap() - 1.0).abs() < 1e-9);
        let b = effect('0', [255, 0, 0], 0.0);
        assert!(similarity(&a, &b).unwrap() < 0.5);
    }

    #[test]
    fn effect_and_texture_do_not_compare() {
        let e = effect('1', [0, 0, 0], 0.0);
        let t = Entry { palette: vec![], motion: vec![], shape: Some(0.3), ..e.clone() };
        assert_eq!(similarity(&e, &t), None);
    }

    #[test]
    fn uniqueness_ignores_own_key_and_warns_other() {
        let a = effect('1', [10, 20, 30], 0.5);
        let store = vec![("slash_blue".to_string(), a.clone())];
        assert!(uniqueness("slash_blue", &a, &store).is_empty());
        let warnings = uniqueness("slash_copy", &a, &store);
        assert_eq!(warnings, ["WARNING uniqueness: looks 100% like \"slash_blue\" from the same project"]);
    }

    #[test]
    fn texture_from_same_file_is_reuse_and_does_not_warn() {
        let t = texture("C:/tex/star_glint.glint", 0.3);
        let store = vec![(texture_key("cut.body"), t.clone())];
        assert!(uniqueness(&texture_key("wind.body"), &t, &store).is_empty());
    }

    #[test]
    fn identical_texture_from_other_file_warns() {
        // Same content, different origin file: not reuse, so it passes the limit.
        let store = vec![(texture_key("cut.body"), texture("C:/a/cut.glint", 0.3))];
        let warnings = uniqueness(&texture_key("wind.body"), &texture("C:/b/wind.glint", 0.3), &store);
        assert_eq!(warnings, ["WARNING uniqueness: looks 100% like \"cut.body\" from the same project"]);
    }

    #[test]
    fn store_round_trip() {
        let dir = std::env::temp_dir().join(format!("glint-fingerprint-{}", std::process::id()));
        let path = dir.join("fingerprints.json");
        let store = vec![
            ("slash_blue".to_string(), effect('1', [7, 8, 9], 0.25)),
            (texture_key("cut.body"), Entry { shape: Some(0.41), origin: Some("C:\\tex\\cut.glint".into()), ..effect('0', [0, 0, 0], 0.0) }),
        ];
        write_store(&path, &store).unwrap();
        assert_eq!(read_store(&path).unwrap(), store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_file_is_refused_without_being_overwritten() {
        let dir = std::env::temp_dir().join(format!("glint-fingerprint-bad-{}", std::process::id()));
        let path = dir.join("fingerprints.json");
        for bad in ["{\"a\": [1,}", "{\"a\" 1}", "[1]", "{} junk", "{\"a\": {\"silhouette\": 1}}"] {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, bad).unwrap();
            assert!(read_store(&path).is_err(), "accepted {bad:?}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cost_warns_only_above_limits() {
        let with_lights = |n: usize| {
            let mut f = String::from("effect t\nAttachment a on root\n");
            for k in 0..n {
                f.push_str(&format!("PointLight l{k} in a {{ Brightness = 1 }}\n"));
            }
            format::parse(&f).expect("parse")
        };
        assert!(cost(&with_lights(4), 500).is_empty());
        assert_eq!(cost(&with_lights(5), 501).len(), 2);
        assert_eq!(cost(&with_lights(5), 501)[0], "WARNING cost: peak of 501 live particles (limit 500)");
    }
}
