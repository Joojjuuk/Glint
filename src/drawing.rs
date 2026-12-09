//! Drawing of the textures: evaluates shapes and modifiers in each frame and builds one sheet
//! (flipbook) per `out`.

use std::f64::consts::PI;

use crate::image::{self, Image};
use crate::texture::{Arg, Call, Expr, Num, Shape, Tex};

/// One sheet per `out`, `size` x `size`. The alpha comes from each frame; in `color` the color
/// comes from the ramp over that alpha, and in the white outs the RGB is white.
pub fn draw(t: &Tex) -> Result<Vec<(String, Image)>, String> {
    for sh in &t.shapes {
        check(&sh.form)?;
        for m in &sh.mods {
            check(m)?;
        }
    }
    let n = t.columns * t.rows;
    let (cw, ch) = (t.size / t.columns, t.size / t.rows);
    let s = cw.min(ch);
    let mut sheets = Vec::new();
    for o in &t.outs {
        let (expr, ramp) = match &o.expr {
            Expr::Color { expr, ramp } => (&**expr, Some(ramp)),
            e => (e, None),
        };
        let total = (t.size * t.size) as usize;
        let mut alpha = vec![0f32; total];
        let mut colors = vec![[1f32; 3]; total];
        for i in 0..n {
            let life = life_of_frame(t, i, n);
            let q = frame_expr(t, expr, life, s);
            // Cell of frame i; if the cell is not square, center the s x s frame.
            let x0 = (i % t.columns) * cw + (cw - s) / 2;
            let y0 = (i / t.columns) * ch + (ch - s) / 2;
            for py in 0..s {
                for px in 0..s {
                    let a = q[(py * s + px) as usize];
                    let idx = ((y0 + py) * t.size + x0 + px) as usize;
                    alpha[idx] = a;
                    if let Some(r) = ramp {
                        colors[idx] = color_at(r, a);
                    }
                }
            }
        }
        let img = match ramp {
            None => image::from_alpha(t.size, t.size, &alpha),
            Some(_) => {
                let pixels: Vec<[f32; 4]> = colors.iter().zip(&alpha).map(|(c, a)| [c[0], c[1], c[2], *a]).collect();
                image::from_rgba(t.size, t.size, &pixels)
            }
        };
        sheets.push((o.name.clone(), img));
    }
    Ok(sheets)
}

/// Color (0..1 per channel) of the ramp at intensity `v`: linear interpolation between the stops;
/// before the first, its color; after the last, the color of the last.
fn color_at(ramp: &[(f64, [u8; 3])], v: f32) -> [f32; 3] {
    let v = v as f64;
    let full = |c: [u8; 3]| c.map(|x| f32::from(x) / 255.0);
    match ramp.iter().position(|(p, _)| *p >= v) {
        Some(0) => full(ramp[0].1),
        Some(i) => {
            let ((p0, c0), (p1, c1)) = (ramp[i - 1], ramp[i]);
            let t = ((v - p0) / (p1 - p0)) as f32;
            [0, 1, 2].map(|k| (f32::from(c0[k]) + (f32::from(c1[k]) - f32::from(c0[k])) * t) / 255.0)
        }
        None => full(ramp[ramp.len() - 1].1),
    }
}

/// Alpha of a shape in a frame of `s` x `s` px, with life `life`. Missing shape = empty.
/// Assumes the arguments were already checked by `draw`.
pub fn frame_alpha(t: &Tex, shape: &str, life: f64, s: u32) -> Vec<f32> {
    let Some(sh) = t.shapes.iter().find(|x| x.name == shape) else {
        return vec![0.0; (s * s) as usize];
    };
    let mut out = Vec::with_capacity((s * s) as usize);
    // The brush draws its strokes once per frame, not per pixel.
    let brush = (sh.form.name == "brush").then(|| build_brush(&sh.form, life));
    for py in 0..s {
        for px in 0..s {
            out.push(alpha_pixel(sh, brush.as_ref(), life, s, px, py));
        }
    }
    out
}

/// Alpha of an expression in a frame of `s` x `s` px. Add/max are evaluated recursively.
fn frame_expr(t: &Tex, e: &Expr, v: f64, s: u32) -> Vec<f32> {
    match e {
        Expr::Shape(name) => frame_alpha(t, name, v, s),
        Expr::Outline { shape, px } => {
            let a = frame_alpha(t, shape, v, s);
            let r = px.round() as usize;
            let e = window(&window(&a, s as usize, r, true, false), s as usize, r, false, false);
            a.iter().zip(&e).map(|(a, e)| (*a - *e).max(0.0)).collect()
        }
        Expr::Blur { shape, px, k } => {
            let mut b = frame_alpha(t, shape, v, s);
            let r = px.round() as usize;
            for _ in 0..3 {
                b = window(&window(&b, s as usize, r, true, true), s as usize, r, false, true);
            }
            let k = *k as f32;
            b.iter().map(|a| (a * k).clamp(0.0, 1.0)).collect()
        }
        Expr::Add(a, b) => combine(t, a, b, v, s, |x, y| (x + y).min(1.0)),
        Expr::Max(a, b) => combine(t, a, b, v, s, f32::max),
        // The color does not change the alpha: the alpha of the inner expression applies.
        Expr::Color { expr, .. } => frame_expr(t, expr, v, s),
    }
}

/// Joins the alphas of two operands in a frame, pair by pair, with `f` (capped sum or maximum).
fn combine(t: &Tex, a: &Expr, b: &Expr, v: f64, s: u32, f: impl Fn(f32, f32) -> f32) -> Vec<f32> {
    let (x, y) = (frame_expr(t, a, v, s), frame_expr(t, b, v, s));
    x.iter().zip(&y).map(|(p, q)| f(*p, *q)).collect()
}

fn life_of_frame(t: &Tex, i: u32, n: u32) -> f64 {
    let (a, b) = t.life;
    if n == 1 {
        a
    } else {
        a + (b - a) * i as f64 / (n - 1) as f64
    }
}

/// Alpha of a pixel. `brush` is `Some` for `brush` (built by `build_brush`), `None` for the others.
fn alpha_pixel(sh: &Shape, brush: Option<&Brush>, v: f64, s: u32, px: u32, py: u32) -> f32 {
    let sf = s as f64;
    let (mut x, mut y) = ((px as f64 + 0.5) / sf - 0.5, 0.5 - (py as f64 + 0.5) / sf);

    // 1. Coordinates: sweep and grow, in the order they appear.
    for m in &sh.mods {
        match m.name.as_str() {
            "sweep" => (x, y) = rotate(x, y, parse_num(m, v, "angle", 0.0)),
            "grow" => {
                let k = parse_num(m, v, "scale", 1.0);
                (x, y) = (x / k, y / k);
            }
            "mirror" => match text(m, "axis") {
                Some("x") => x = x.abs(),
                Some("y") => y = y.abs(),
                _ => {}
            },
            _ => {}
        }
    }

    // 2-4b. Shape intensity: the brush has its own; the others use a signed distance.
    let mut alpha = match brush {
        Some(p) => brush_intensity(p, x, y),
        None => shape_alpha(sh, v, x, y, sf),
    };

    // 5. Alpha modifiers, in order.
    for m in &sh.mods {
        match m.name.as_str() {
            "holes" => {
                let scale = parse_num(m, v, "scale", 8.0);
                let seed = parse_num(m, v, "seed", 0.0).round() as i64;
                let from = parse_num(m, v, "from", 0.0);
                let amount = parse_num(m, v, "amount", 0.0);
                if v >= from && noise(x * scale, y * scale, seed.wrapping_add(1)) < amount {
                    alpha = 0.0;
                }
            }
            "streaks" => {
                let radial = parse_num(m, v, "radial", 40.0);
                let along = parse_num(m, v, "along", 4.0);
                let amount = parse_num(m, v, "amount", 0.8);
                let speed = parse_num(m, v, "speed", 0.0);
                let seed = parse_num(m, v, "seed", 0.0).round() as i64;
                let rho = x.hypot(y);
                let u = (y.atan2(x).to_degrees() + 360.0) % 360.0 / 360.0;
                let n = noise3(rho * radial, (u - v * speed) * along, seed);
                alpha = (alpha * (1.0 + amount * (2.0 * n - 1.0)).clamp(0.0, 2.0)).clamp(0.0, 1.0);
            }
            "erode" => {
                let (lo, hi) = (parse_num(m, v, "lo", 0.2), parse_num(m, v, "hi", 0.5));
                let t = ((alpha - lo) / (hi - lo)).clamp(0.0, 1.0);
                alpha = t * t * (3.0 - 2.0 * t);
            }
            "fade" => alpha *= parse_num(m, v, "alpha", 1.0),
            "posterize" => {
                let levels = parse_num(m, v, "levels", 0.0);
                if levels >= 2.0 {
                    alpha = (alpha * (levels - 1.0)).round() / (levels - 1.0);
                }
            }
            _ => {}
        }
    }
    alpha as f32
}

/// Alpha of a shape that is not a brush, before the alpha modifiers: signed distance,
/// rip and, on the soft arc, gaussian and flame tongues.
fn shape_alpha(sh: &Shape, v: f64, x: f64, y: f64, sf: f64) -> f64 {
    // Signed distance of the shape. On the soft arc it is dr (positive outside) and the alpha comes from the gaussian.
    let geo = if sh.form.name == "arc" { arc_dr(&sh.form, v, x, y) } else { None };
    let soft = sh.form.name == "arc" && (has(&sh.form, "soft_out") || has(&sh.form, "soft_in"));
    let mut d = if soft { geo.map_or(0.0, |(dr, _, _)| dr) } else { distance(&sh.form, v, x, y) };

    // Rip of the edge by the noise.
    for m in sh.mods.iter().filter(|m| m.name == "rip") {
        let amount = parse_num(m, v, "amount", 0.0);
        let scale = parse_num(m, v, "scale", 6.0);
        let seed = parse_num(m, v, "seed", 0.0).round() as i64;
        d += amount * 0.06 * (2.0 * noise(x * scale, y * scale, seed) - 1.0);
    }

    // Distance in alpha; on the soft arc, asymmetric gaussian of dr times the taper.
    let mut alpha = if soft {
        let taper = geo.map_or(0.0, |(_, taper, _)| taper);
        let (so, si) = (parse_num(&sh.form, v, "soft_out", 0.012), parse_num(&sh.form, v, "soft_in", 0.10));
        gaussian(d, so, si) * taper
    } else {
        (0.5 - d * sf).clamp(0.0, 1.0)
    };

    // Flame tongues outside the arc, by maximum with the base alpha.
    if let Some((dr, taper, u)) = geo {
        let (tongues, tongue_len) = (parse_num(&sh.form, v, "tongues", 0.0), parse_num(&sh.form, v, "tongue_len", 0.06));
        if dr > 0.0 && dr < tongue_len {
            let seed = parse_num(&sh.form, v, "seed", 0.0).round() as i64;
            let n = noise3(x.hypot(y) * 25.0, u * 9.0 - v * 0.6, seed);
            let tongue = tongues * ((n - 0.55) * 5.0).clamp(0.0, 1.0) * (-(dr / (tongue_len * 0.6)).powi(2)).exp();
            alpha = alpha.max(tongue * taper);
        }
    }
    alpha
}

/// Brush of the `brush` in one life: evaluated parameters and strokes, tongues and tails already drawn.
struct Brush {
    r: f64,
    sweep: f64,
    start: f64,
    wave: f64,
    head: f64,
    tail: f64,
    head_soft: f64,
    tail_soft: f64,
    crescent: f64,
    strokes: Vec<Stroke>,
    tongues: Vec<Tongue>,
    tails: Vec<Tail>,
}

struct Stroke {
    r_center: f64,
    u0: f64,
    u1: f64,
    w: f64,
    k: f64,
    phase: f64,
    freq: f64,
}

struct Tongue {
    u_center: f64,
    length: f64,
    lean: f64,
    k: f64,
}

struct Tail {
    r_center0: f64,
    fall: f64,
    k: f64,
}

/// Deterministic splitmix64 generator, no crate.
struct Rng(u64);

impl Rng {
    fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.uniform()
    }

    /// N(0, 1) by Box-Muller; the 2nd normal of the pair is discarded.
    fn normal(&mut self) -> f64 {
        let (u1, u2) = (1.0 - self.uniform(), self.uniform());
        (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()
    }
}

/// Builds the brush in life `v`. The order of the draws does not depend on the life: between frames and
/// pixels only the values change, never the sequence.
fn build_brush(f: &Call, v: f64) -> Brush {
    let n = |key: &str, default: f64| parse_num(f, v, key, default);
    let count = |key: &str, default: f64| n(key, default).round().max(0.0) as usize;
    let mut g = Rng(n("seed", 0.0).round() as i64 as u64);
    let (r, offset, spread) = (n("r", 0.36), n("offset", -0.03), n("spread", 0.035));
    let (width, len, flow) = (n("width", 0.014), n("len", 0.6), n("flow", 0.0));
    // Negative would become env = sin^(-k), which blows up at the tips: negative means 0 (off).
    let crescent = n("crescent", 0.6).max(0.0);
    let strokes = (0..count("count", 100.0))
        .map(|_| {
            let r_center = r + offset + spread * g.normal();
            let u0 = g.between(if crescent > 0.0 { 0.0 } else { -0.1 }, 0.75) + flow * v;
            let span = len * g.between(0.33, 1.0);
            let u1 = if crescent > 0.0 { (u0 + span).min(1.0) } else { u0 + span };
            let w = width * g.between(0.2, 1.0);
            let k = g.between(0.4, 1.0);
            let phase = g.between(0.0, 2.0 * PI);
            let freq = g.between(6.0, 14.0);
            Stroke { r_center, u0, u1, w, k, phase, freq }
        })
        .collect();
    let (lick_len, lean) = (n("lick_len", 0.09), n("lean", 0.06));
    let tongues = (0..count("licks", 0.0))
        .map(|_| {
            let u_center = g.between(0.05, 0.95);
            let length = lick_len * g.between(0.5, 1.5);
            let lean = lean * g.between(0.5, 1.6);
            let k = g.between(0.5, 0.9);
            Tongue { u_center, length, lean, k }
        })
        .collect();
    let tail_drop = n("tail_drop", 0.1);
    let tails = (0..count("tails", 0.0))
        .map(|_| {
            let r_center0 = r + g.between(-0.05, 0.02);
            let fall = tail_drop * g.between(0.5, 1.5);
            let k = g.between(0.5, 0.9);
            Tail { r_center0, fall, k }
        })
        .collect();
    Brush {
        r,
        sweep: n("sweep", 170.0),
        start: n("start", 180.0),
        wave: n("wave", 0.008),
        head: n("head", 1.0),
        tail: n("tail", 0.0),
        head_soft: n("head_soft", 0.12),
        tail_soft: n("tail_soft", 0.25),
        crescent,
        strokes,
        tongues,
        tails,
    }
}

/// Edge step: 0 at `x` < 0 and 1 at `x` >= `soft`, linear in between. With `soft` < 1e-9 it is a straight cut.
fn step(x: f64, soft: f64) -> f64 {
    if soft < 1e-9 {
        if x >= 0.0 { 1.0 } else { 0.0 }
    } else {
        (x / soft).clamp(0.0, 1.0)
    }
}

/// Intensity of the brush at (x, y): maximum of strokes, tongues and tails, multiplied by the gradient
/// clamp((head - u)/head_soft) * clamp((u - tail)/tail_soft), zero outside [tail, head] in u.
/// There is no signed distance nor rip; the alpha is this intensity, with no clamp here.
fn brush_intensity(p: &Brush, x: f64, y: f64) -> f64 {
    let rho = x.hypot(y);
    let theta = y.atan2(x).to_degrees();
    let delta = (theta - p.start + 180.0).rem_euclid(360.0) - 180.0;
    let u = delta / p.sweep + 0.5;
    if u < p.tail || u > p.head {
        return 0.0;
    }
    let edge = step(p.head - u, p.head_soft) * step(u - p.tail, p.tail_soft);
    // Crescent: env(u) = sin(pi u)^crescent, 0 at the tips and 1 in the middle. With crescent 0 it is 1.
    let envelope = |u: f64| (PI * u.clamp(0.0, 1.0)).sin().powf(p.crescent);
    let env = envelope(u);
    let mut i = 0.0f64;
    for t in &p.strokes {
        let f = (u - t.u0) / (t.u1 - t.u0);
        if !(0.0..=1.0).contains(&f) {
            continue;
        }
        let r_center = p.r + env * (t.r_center - p.r);
        let dr = rho - r_center;
        // Far from the stroke the gaussian is negligible: skip without computing exp.
        if dr.abs() > 4.0 * t.w + p.wave {
            continue;
        }
        let sine = (PI * f).sin();
        let width = if p.crescent > 0.0 { t.w * (0.25 + 0.75 * env) } else { t.w * (0.3 + 0.7 * sine) };
        let z = (dr - env * p.wave * (u * t.freq + t.phase).sin()) / width;
        i = i.max(t.k * sine.powf(0.7) * (-z * z).exp());
    }
    for tongue in &p.tongues {
        let s = (rho - p.r) / tongue.length;
        if rho > p.r - 0.01 && (0.0..1.0).contains(&s) {
            let e = (u - tongue.u_center - tongue.lean * s.powf(1.6)) / (0.025 * (1.0 - s).powf(1.5) + 1e-4);
            i = i.max(tongue.k * envelope(tongue.u_center) * (-e * e).exp() * (1.0 - s).powf(0.6));
        }
    }
    for c in &p.tails {
        let t = (u - 0.85) / 0.3;
        if (0.0..=1.0).contains(&t) {
            let r_center_u = c.r_center0 - c.fall * t * t;
            let e = (rho - r_center_u) / (0.006 * (1.0 - t) + 0.001);
            i = i.max(c.k * (-e * e).exp() * (1.0 - t).powf(0.8));
        }
    }
    (i * edge).clamp(0.0, 1.0)
}

/// Arc at the point (x, y): (dr, taper, u). dr = rho - r (positive outside), taper is the thinning from `taper`
/// and u the position along the arc, in [0, 1]. `None` outside the angular range.
fn arc_dr(f: &Call, v: f64, x: f64, y: f64) -> Option<(f64, f64, f64)> {
    let rho = x.hypot(y);
    let theta = y.atan2(x).to_degrees();
    let radius = parse_num(f, v, "r", 0.35);
    let sweep = parse_num(f, v, "sweep", 180.0);
    let start = parse_num(f, v, "start", 90.0);
    let delta = (theta - start + 180.0).rem_euclid(360.0) - 180.0;
    let u = delta / sweep + 0.5;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let taper = match text(f, "taper").unwrap_or("none") {
        "both" => (PI * u).sin(),
        "start" => u,
        "end" => 1.0 - u,
        _ => 1.0,
    };
    Some((rho - radius, taper, u))
}

/// Asymmetric gaussian in dr: `so` outside (dr > 0), `si` inside, with 1.2 inside.
fn gaussian(dr: f64, so: f64, si: f64) -> f64 {
    if dr > 0.0 {
        (-(dr / so).powi(2)).exp()
    } else {
        (-1.2 * (dr / si).powi(2)).exp()
    }
}

/// Signed distance (cell unit; negative inside) of the shape at the point (x, y).
fn distance(f: &Call, v: f64, x: f64, y: f64) -> f64 {
    let rho = x.hypot(y);
    let theta = y.atan2(x).to_degrees();
    match f.name.as_str() {
        "arc" => match arc_dr(f, v, x, y) {
            None => 1.0,
            Some((dr, taper, _)) => dr.abs() - parse_num(f, v, "width", 0.08) * taper / 2.0,
        },
        "ring" => (rho - parse_num(f, v, "r", 0.35)).abs() - parse_num(f, v, "width", 0.05) / 2.0,
        "circle" => rho - parse_num(f, v, "r", 0.3),
        "rays" => {
            let n = parse_num(f, v, "count", 8.0).round().max(1.0);
            let (r_in, r_out) = (parse_num(f, v, "r_in", 0.1), parse_num(f, v, "r_out", 0.45));
            let width = parse_num(f, v, "width", 0.03);
            let rot = parse_num(f, v, "rot", 0.0);
            // Nearest ray: angle from the point to the ray, in [-a/2, a/2).
            let a = 360.0 / n;
            let delta = ((theta - rot + a / 2.0).rem_euclid(a) - a / 2.0).to_radians();
            let (t, p) = (rho * delta.cos(), rho * delta.sin());
            let u = if r_out > r_in { ((t - r_in) / (r_out - r_in)).clamp(0.0, 1.0) } else { 0.0 };
            let outside = if t < r_in {
                r_in - t
            } else if t > r_out {
                t - r_out
            } else {
                0.0
            };
            outside.hypot(p) - width * (1.0 - 0.8 * u) / 2.0
        }
        "blob" => {
            let r = parse_num(f, v, "r", 0.3);
            let amount = parse_num(f, v, "amount", 0.5);
            let scale = parse_num(f, v, "scale", 3.0);
            let seed = parse_num(f, v, "seed", 0.0).round() as i64;
            let (sin, cos) = theta.to_radians().sin_cos();
            let waves = 2.0 * noise(cos * scale, sin * scale, seed) - 1.0;
            rho - r * (1.0 + amount * waves)
        }
        "star" => {
            let points = parse_num(f, v, "points", 5.0);
            let (r_out, r_in) = (parse_num(f, v, "r_out", 0.4), parse_num(f, v, "r_in", 0.15));
            let rot = parse_num(f, v, "rot", 90.0);
            let sharp = parse_num(f, v, "sharp", 1.0);
            let a = 360.0 / points;
            let phi = (theta - rot).rem_euclid(a) / a;
            let radius = r_in + (r_out - r_in) * (1.0 - 2.0 * phi).abs().powf(sharp);
            rho - radius
        }
        "spark" => {
            let len = parse_num(f, v, "len", 0.6);
            let w = parse_num(f, v, "width", 0.08);
            let (p, q) = rotate(x, y, parse_num(f, v, "angle", 0.0));
            (p.abs() / (len / 2.0) + q.abs() / (w / 2.0) - 1.0) * w / 2.0
        }
        _ => 1.0,
    }
}

/// Rotates the point by -degrees.
fn rotate(x: f64, y: f64, degrees: f64) -> (f64, f64) {
    let (s, c) = degrees.to_radians().sin_cos();
    (x * c + y * s, -x * s + y * c)
}

/// Minimum (erosion) or mean (blur) in a window of 2r+1 px, in one direction only.
/// Outside the frame it is 0, so nothing leaks into the neighboring frame.
fn window(a: &[f32], s: usize, r: usize, horizontal: bool, mean: bool) -> Vec<f32> {
    let si = s as isize;
    let ri = r as isize;
    let sample = |x: isize, y: isize| {
        if (0..si).contains(&x) && (0..si).contains(&y) {
            a[(y * si + x) as usize]
        } else {
            0.0
        }
    };
    let mut out = vec![0f32; s * s];
    for y in 0..si {
        for x in 0..si {
            let vals = (-ri..=ri).map(|k| if horizontal { sample(x + k, y) } else { sample(x, y + k) });
            out[(y * si + x) as usize] = if mean {
                vals.sum::<f32>() / (2 * r + 1) as f32
            } else {
                vals.fold(f32::MAX, f32::min)
            };
        }
    }
    out
}

/// 2D value noise in [0, 1], deterministic for (x, y, seed).
fn noise(x: f64, y: f64, seed: i64) -> f64 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (ix, iy) = (x0 as i64, y0 as i64);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let top = corner(ix, iy, seed) + (corner(ix + 1, iy, seed) - corner(ix, iy, seed)) * sx;
    let base = corner(ix, iy + 1, seed) + (corner(ix + 1, iy + 1, seed) - corner(ix, iy + 1, seed)) * sx;
    top + (base - top) * sy
}

fn corner(ix: i64, iy: i64, seed: i64) -> f64 {
    let mut h = (ix as u64)
        .wrapping_mul(374761393)
        .wrapping_add((iy as u64).wrapping_mul(668265263))
        .wrapping_add((seed as u64).wrapping_mul(2147483647));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (h & 0xFFFF) as f64 / 65535.0
}

/// Three octaves of `noise` (weights 1, 0.5, 0.25; the frequency doubles each octave), in [0, 1].
fn noise3(x: f64, y: f64, seed: i64) -> f64 {
    let mut n = 0.0;
    let mut weight = 1.0;
    for o in 0..3u32 {
        let f = 2f64.powi(o as i32);
        n += weight * noise(x * f, y * f, seed + o as i64);
        weight *= 0.5;
    }
    n / 1.75
}

/// Whether the argument `key` was written in the call.
fn has(c: &Call, key: &str) -> bool {
    c.args.iter().any(|(k, _)| arg_name(c, k) == key)
}

/// Numeric value of an argument, evaluated in life `v`; `default` if missing.
fn parse_num(c: &Call, v: f64, key: &str, default: f64) -> f64 {
    c.args
        .iter()
        .find(|(k, _)| arg_name(c, k) == key)
        .and_then(|(_, a)| match a {
            Arg::N(n) => Some(value_at(n, v)),
            Arg::Word(_) => None,
        })
        .unwrap_or(default)
}

/// Text of an argument (only `taper`), if any.
fn text<'a>(c: &'a Call, key: &str) -> Option<&'a str> {
    c.args
        .iter()
        .find(|(k, _)| arg_name(c, k) == key)
        .and_then(|(_, a)| match a {
            Arg::Word(p) => Some(p.as_str()),
            Arg::N(_) => None,
        })
}

fn value_at(n: &Num, v: f64) -> f64 {
    match *n {
        Num::Fixed(c) => c,
        Num::Ramp { from, to } => from + (to - from) * v,
        Num::Life => v,
    }
}

/// Name of the argument; without a key (positional, only the 1st), it is the first parameter of the call.
fn arg_name<'a>(c: &Call, k: &'a str) -> &'a str {
    if !k.is_empty() {
        return k;
    }
    params(&c.name).and_then(|p| p.first().copied()).unwrap_or("")
}

/// Accepted parameters of each shape and modifier; the 1st is the positional one.
/// arc: `soft_out` and `soft_in` (cells; defaults 0.012 and 0.10) replace the hard edge with a gaussian
/// gradient in dr = rho - r, when either of them appears. `tongues` (0..1, default 0) puts flame tongues
/// outward, with length `tongue_len` (default 0.06) and noise from `seed`.
/// brush: draws in brushstrokes, dozens of thin strokes along an arc (`count`, spread around the radius
/// `r` by `offset`/`spread`, with width `width` and length `len`), plus `licks` pointed tongues outward
/// and `tails` whip-like tails. No `rip`; the alpha is the direct intensity.
/// `head` and `tail` cut in u (default 0 to 1) and `flow` shifts the strokes per life, to animate.
/// `head_soft` (default 0.12) and `tail_soft` (default 0.25) are the width of the gradient in u next to
/// `head` and `tail`: the alpha is multiplied by clamp((head - u)/head_soft, 0, 1) * clamp((u - tail)/tail_soft, 0, 1).
/// With either of them below 1e-9 (or 0) the edge on that side becomes a straight cut again.
/// `crescent` (default 0.6; 0 turns it off, negative means 0) gives a crescent shape: with crescent > 0 the strokes
/// start inside the arc (u0 in 0..0.75, u1 at most 1) and the radial offset (r_center - r), the waviness and the width
/// are multiplied by env(u) = sin(pi u)^crescent, thick in the middle and thinning at the tips; the tongues are
/// multiplied by env(u_center). The tails do not change.
/// The tails sit at u from 0.85 to 1.15: with `head` 1 (default), the part with u > 1 disappears.
/// Example: `shape flame = brush(r = 0.36, sweep = 170deg, start = 180deg, count = 130, licks = 34, tails = 7, head = 0.2 -> 1, tail = 0 -> 0.7, crescent = 0.6, head_soft = 0.12, tail_soft = 0.25, seed = 4)`.
fn params(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "arc" => &["r", "sweep", "width", "taper", "start", "soft_out", "soft_in", "tongues", "tongue_len", "seed"],
        "ring" => &["r", "width"],
        "star" => &["points", "r_out", "r_in", "rot", "sharp"],
        "spark" => &["len", "width", "angle"],
        "circle" => &["r"],
        "rays" => &["count", "r_in", "r_out", "width", "rot"],
        "blob" => &["r", "amount", "scale", "seed"],
        "brush" => &[
            "r", "sweep", "start", "count", "offset", "spread", "width", "len", "wave", "head", "tail", "flow",
            "crescent", "licks", "lick_len", "lean", "tails", "tail_drop", "seed", "head_soft", "tail_soft",
        ],
        "rip" => &["amount", "scale", "seed"],
        "holes" => &["from", "amount", "scale", "seed"],
        "sweep" => &["angle"],
        "grow" => &["scale"],
        "fade" => &["alpha"],
        "posterize" => &["levels"],
        "mirror" => &["axis"],
        "streaks" => &["radial", "along", "amount", "speed", "seed"],
        "erode" => &["lo", "hi"],
        _ => return None,
    })
}

/// Checks names, repetitions and types of the arguments of a shape or modifier.
fn check(c: &Call) -> Result<(), String> {
    let accepted = params(&c.name).ok_or_else(|| format!("`{}` is not a shape or modifier", c.name))?;
    for (i, (k, a)) in c.args.iter().enumerate() {
        if k.is_empty() && i > 0 {
            return Err(format!("`{}`: argument {} has no name; use name = value", c.name, i + 1));
        }
        let nk = arg_name(c, k);
        if !accepted.contains(&nk) {
            return Err(format!("`{}`: unknown argument `{nk}`; known: {}", c.name, accepted.join(", ")));
        }
        if c.args.iter().filter(|(k2, _)| arg_name(c, k2) == nk).count() > 1 {
            return Err(format!("`{}`: `{nk}` repeated", c.name));
        }
        match (nk, a) {
            ("taper", Arg::Word(p)) if ["none", "both", "start", "end"].contains(&p.as_str()) => {}
            ("taper", _) => return Err("`taper` must be none, both, start or end".into()),
            ("axis", Arg::Word(p)) if p == "x" || p == "y" => {}
            ("axis", _) => return Err("`axis` must be x or y".into()),
            (_, Arg::N(_)) => {}
            (_, Arg::Word(_)) => return Err(format!("`{}`: `{nk}` expects a number", c.name)),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = "\
tex cut 256 grid 2x2 style anime
  life 0..1
  shape arc = arc(r = 0.36, sweep = 200deg, width = 0.11 -> 0.015, taper = both)
               | rip(amount = 0.25, scale = 6, seed = 4)
               | holes(from = 0.55, amount = life)
               | sweep(0deg -> 40deg)
  out body = arc
  out rim  = outline(arc, 3px)
  out glow = blur(arc, 22px) * 0.6
";

    fn tex(source: &str) -> Tex {
        crate::texture::parse(source).unwrap_or_else(|e| panic!("{e:?}"))
    }

    /// Alpha of the pixel covering the point (x, y) of the cell (y up).
    fn alpha_at(a: &[f32], s: u32, x: f64, y: f64) -> f32 {
        let sf = s as f64;
        let px = ((x + 0.5) * sf - 0.5).round().clamp(0.0, sf - 1.0) as usize;
        let py = ((0.5 - y) * sf - 0.5).round().clamp(0.0, sf - 1.0) as usize;
        a[py * s as usize + px]
    }

    fn cell(img: &Image, col: u32, row: u32, cs: u32) -> Vec<u8> {
        (0..cs).flat_map(|y| (0..cs).map(move |x| img.alpha(col * cs + x, row * cs + y))).collect()
    }

    #[test]
    fn ring_marks_the_ring_not_the_center() {
        let t = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1)\nout c = x\n");
        let a = frame_alpha(&t, "x", 0.0, 64);
        assert!(alpha_at(&a, 64, 0.3, 0.0) > 0.99);
        assert_eq!(alpha_at(&a, 64, 0.0, 0.0), 0.0);
    }

    #[test]
    fn arc_has_alpha_on_top_not_below() {
        let t = tex("tex a 64 grid 1x1\nshape x = arc(r = 0.35, sweep = 180, width = 0.08, taper = none, start = 90)\nout c = x\n");
        let a = frame_alpha(&t, "x", 0.0, 64);
        assert!(alpha_at(&a, 64, 0.0, 0.35) > 0.99);
        assert_eq!(alpha_at(&a, 64, 0.0, -0.35), 0.0);
    }

    #[test]
    fn star_has_alpha_at_the_tip_not_in_the_valley() {
        let t = tex("tex a 64 grid 1x1\nshape x = star()\nout c = x\n");
        let a = frame_alpha(&t, "x", 0.0, 64);
        assert!(alpha_at(&a, 64, 0.0, 0.38) > 0.5);
        let (x, y) = (0.3 * 126f64.to_radians().cos(), 0.3 * 126f64.to_radians().sin());
        assert_eq!(alpha_at(&a, 64, x, y), 0.0);
    }

    #[test]
    fn star_sharp_1_is_the_default_and_sharp_3_thins_the_tip() {
        let (plain, s1, s3) = (
            tex("tex a 64 grid 1x1\nshape x = star()\nout c = x\n"),
            tex("tex a 64 grid 1x1\nshape x = star(sharp = 1)\nout c = x\n"),
            tex("tex a 64 grid 1x1\nshape x = star(sharp = 3)\nout c = x\n"),
        );
        assert_eq!(frame_alpha(&plain, "x", 0.0, 64), frame_alpha(&s1, "x", 0.0, 64));
        // Point at 1/4 of the path from the tip (90°) to the valley (126°): theta = 108°, phi = 0.25.
        // Outline radius: sharp 1 -> 0.275; sharp 3 -> 0.15 + 0.25 * 0.5^3 = 0.18125.
        let (x, y) = (0.25 * 108f64.to_radians().cos(), 0.25 * 108f64.to_radians().sin());
        assert!(alpha_at(&frame_alpha(&s1, "x", 0.0, 64), 64, x, y) > 0.99);
        assert_eq!(alpha_at(&frame_alpha(&s3, "x", 0.0, 64), 64, x, y), 0.0);
        // The tip still reaches near r_out with sharp 3 (0.33 < radius ~0.37 at the tip).
        assert!(alpha_at(&frame_alpha(&s3, "x", 0.0, 64), 64, 0.0, 0.33) > 0.99);
    }

    #[test]
    fn spark_has_alpha_on_x_axis_not_y() {
        let t = tex("tex a 64 grid 1x1\nshape x = spark(len = 0.6, width = 0.08, angle = 0)\nout c = x\n");
        let a = frame_alpha(&t, "x", 0.0, 64);
        assert!(alpha_at(&a, 64, 0.2, 0.0) > 0.5);
        assert_eq!(alpha_at(&a, 64, 0.0, 0.2), 0.0);
    }

    #[test]
    fn holes_with_amount_1_clears_everything() {
        let t = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1) | holes(from = 0, amount = 1)\nout c = x\n");
        assert!(frame_alpha(&t, "x", 0.5, 64).iter().all(|&a| a == 0.0));
    }

    #[test]
    fn noise_is_deterministic_and_stays_in_0_1() {
        for (x, y) in [(0.3, 0.7), (-4.2, 9.9), (100.5, -3.1)] {
            let r = noise(x, y, 4);
            assert!((0.0..=1.0).contains(&r));
            assert_eq!(r, noise(x, y, 4));
        }
    }

    #[test]
    fn plan_example_makes_one_sheet_per_out() {
        let t = tex(PLAN);
        let sheets = draw(&t).unwrap();
        let names: Vec<&str> = sheets.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["body", "rim", "glow"]);
        for (_, img) in &sheets {
            assert_eq!((img.w, img.h), (256, 256));
        }
        let body = &sheets[0].1;
        // Frame 0 (cell 0,0) and frame 3 (cell 1,1): the shape really changes.
        assert_ne!(cell(body, 0, 0, 128), cell(body, 1, 1, 128));
    }

    #[test]
    fn draw_is_deterministic() {
        let t = tex(PLAN);
        assert_eq!(draw(&t).unwrap(), draw(&t).unwrap());
    }

    #[test]
    fn streaks_with_amount_0_changes_nothing() {
        let plain = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1)\nout c = x\n");
        let with = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1) | streaks(amount = 0)\nout c = x\n");
        assert_eq!(frame_alpha(&plain, "x", 0.0, 64), frame_alpha(&with, "x", 0.0, 64));
    }

    #[test]
    fn streaks_stretch_along_the_angle_when_along_is_less_than_radial() {
        let variance = |v: &[f32]| {
            let m = v.iter().sum::<f32>() / v.len() as f32;
            v.iter().map(|p| (p - m) * (p - m)).sum::<f32>() / v.len() as f32
        };
        let t = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.6) | streaks(radial = 60, along = 3, amount = 1)\nout c = x\n");
        let sh = t.shapes.iter().find(|s| s.name == "x").unwrap();
        // High resolution: at 64 px, radial 60 goes past Nyquist and the sampled circle becomes radial
        // noise. With 4096 px the rounding to the pixel is negligible.
        let s = 4096u32;
        let at = |x: f64, y: f64| {
            let sf = s as f64;
            let px = ((x + 0.5) * sf - 0.5).round() as u32;
            let py = ((0.5 - y) * sf - 0.5).round() as u32;
            alpha_pixel(sh, None, 0.0, s, px, py)
        };
        // Circle of radius 0.3 (sweeps the angle) and a ray at 0° (sweeps rho).
        let circle_vals: Vec<f32> = (0..360)
            .map(|k| {
                let th = k as f64 * 2.0 * PI / 360.0;
                at(0.3 * th.cos(), 0.3 * th.sin())
            })
            .collect();
        let ray_vals: Vec<f32> = (0..360).map(|k| at(0.1 + 0.4 * k as f64 / 360.0, 0.0)).collect();
        let (vc, vr) = (variance(&circle_vals), variance(&ray_vals));
        assert!(vc < vr, "circle {vc} >= ray {vr}");
    }

    #[test]
    fn streaks_with_speed_1_animate_and_with_speed_0_do_not() {
        let animated = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1) | streaks(amount = 1, speed = 1)\nout c = x\n");
        let fixed = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1) | streaks(amount = 1, speed = 0)\nout c = x\n");
        assert_ne!(frame_alpha(&animated, "x", 0.0, 64), frame_alpha(&animated, "x", 0.5, 64));
        assert_eq!(frame_alpha(&fixed, "x", 0.0, 64), frame_alpha(&fixed, "x", 0.5, 64));
    }

    #[test]
    fn erode_is_smoothstep_of_alpha() {
        // Center of the circle has alpha 1; the fade before the erode gives the input alpha.
        let with_fade = |fade: f64| {
            tex(&format!("tex a 64 grid 1x1\nshape x = circle(r = 0.3) | fade(alpha = {fade}) | erode(lo = 0.2, hi = 0.5)\nout c = x\n"))
        };
        let at_center = |fade: f64| alpha_at(&frame_alpha(&with_fade(fade), "x", 0.0, 64), 64, 0.0, 0.0);
        assert!(at_center(0.1).abs() < 0.01, "{}", at_center(0.1));
        assert!((at_center(0.6) - 1.0).abs() < 0.01, "{}", at_center(0.6));
        assert!((at_center(0.35) - 0.5).abs() < 0.01, "{}", at_center(0.35));
    }

    #[test]
    fn unknown_argument_errors_naming_the_arg() {
        let t = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, color = 2)\nout c = x\n");
        let e = draw(&t).unwrap_err();
        assert!(e.contains("color"), "{e}");
    }

    /// Signed distance (no modifiers) of the 1st shape, at life 0.
    fn dist(source: &str, x: f64, y: f64) -> f64 {
        distance(&tex(source).shapes[0].form, 0.0, x, y)
    }

    #[test]
    fn circle_is_rho_minus_r() {
        let f = "tex a 64 grid 1x1\nshape x = circle(r = 0.3)\nout c = x\n";
        assert!((dist(f, 0.0, 0.0) + 0.3).abs() < 1e-9);
        assert!((dist(f, 0.5, 0.0) - 0.2).abs() < 1e-9);
        assert!((dist(f, 0.3, 0.4) - 0.2).abs() < 1e-9); // rho = 0.5
    }

    #[test]
    fn rays_inside_radius_outside_segment_and_between_rays() {
        let f = "tex a 64 grid 1x1\nshape x = rays(count = 8, r_in = 0.1, r_out = 0.45, width = 0.03, rot = 0)\nout c = x\n";
        // On the 0° ray, at the middle of the segment: the width there is 0.03 * (1 - 0.8 * u), u = 0.2/0.35.
        let half = 0.03 * (1.0 - 0.8 * (0.2 / 0.35)) / 2.0;
        assert!((dist(f, 0.3, 0.0) + half).abs() < 1e-9, "{}", dist(f, 0.3, 0.0));
        // On the 45° ray.
        assert!(dist(f, 0.3 * 45f64.to_radians().cos(), 0.3 * 45f64.to_radians().sin()) < 0.0);
        // Between two rays (22.5°): far from the segment.
        assert!(dist(f, 0.3 * 22.5f64.to_radians().cos(), 0.3 * 22.5f64.to_radians().sin()) > 0.09);
        // Center: inside the inner radius, r_in away.
        assert!((dist(f, 0.0, 0.0) - (0.1 - 0.015)).abs() < 1e-9);
        // Beyond r_out: distance to the tip.
        assert!((dist(f, 0.6, 0.0) - (0.15 - 0.003)).abs() < 1e-9);
    }

    #[test]
    fn rays_thin_the_width_from_inner_to_outer() {
        let f = "tex a 64 grid 1x1\nshape x = rays(count = 8, r_in = 0.1, r_out = 0.45, width = 0.03, rot = 0)\nout c = x\n";
        // Near r_in the half width is 0.015; near r_out, 0.003. A point 0.012 off the axis
        // is inside at the base and outside at the tip.
        assert!(dist(f, 0.1, 0.012) < 0.0);
        assert!(dist(f, 0.44, 0.012) > 0.0);
    }

    #[test]
    fn blob_with_amount_0_is_a_circle_and_with_amount_stays_within_half_r() {
        let circle = "tex a 64 grid 1x1\nshape x = blob(r = 0.3, amount = 0)\nout c = x\n";
        assert!((dist(circle, 0.5, 0.0) - 0.2).abs() < 1e-9);

        let f = "tex a 64 grid 1x1\nshape x = blob(r = 0.3, amount = 0.5, scale = 3, seed = 7)\nout c = x\n";
        for k in 0..16 {
            let th = (k as f64 * 22.5).to_radians();
            let (sin, cos) = th.sin_cos();
            let d = dist(f, 0.3 * cos, 0.3 * sin);
            let expected = 0.3 - 0.3 * (1.0 + 0.5 * (2.0 * noise(cos * 3.0, sin * 3.0, 7) - 1.0));
            assert!((d - expected).abs() < 1e-9, "angle {k}: {d} != {expected}");
            // waves in [-1, 1]: r * (1 + amount * waves) stays between 0.5r and 1.5r.
            assert!((-0.15 - 1e-9..=0.15 + 1e-9).contains(&d), "{d}");
        }
    }

    #[test]
    fn mirror_x_mirrors_the_point_before_the_shape() {
        // Arc in the 1st quadrant (45° ± 45°). With mirror(axis = x), it also holds in the 2nd.
        let plain = "tex a 64 grid 1x1\nshape x = arc(r = 0.3, sweep = 90, width = 0.1, taper = none, start = 45)\nout c = x\n";
        let with = "tex a 64 grid 1x1\nshape x = arc(r = 0.3, sweep = 90, width = 0.1, taper = none, start = 45) | mirror(axis = x)\nout c = x\n";
        let (x, y) = (-0.3 * 45f64.to_radians().cos(), 0.3 * 45f64.to_radians().sin());
        let (a_plain, a_with) = (tex(plain), tex(with));
        assert_eq!(alpha_at(&frame_alpha(&a_plain, "x", 0.0, 64), 64, x, y), 0.0);
        assert!(alpha_at(&frame_alpha(&a_with, "x", 0.0, 64), 64, x, y) > 0.99);
    }

    #[test]
    fn mirror_y_mirrors_the_point_before_the_shape() {
        // Arc in the 1st quadrant (0° to 90°). With mirror(axis = y), it also holds in the 4th (-45°).
        let plain = "tex a 64 grid 1x1\nshape x = arc(r = 0.3, sweep = 90, width = 0.1, taper = none, start = 45)\nout c = x\n";
        let with = "tex a 64 grid 1x1\nshape x = arc(r = 0.3, sweep = 90, width = 0.1, taper = none, start = 45) | mirror(axis = y)\nout c = x\n";
        let (x, y) = (0.3 * 45f64.to_radians().cos(), -0.3 * 45f64.to_radians().sin());
        let (a_plain, a_with) = (tex(plain), tex(with));
        assert_eq!(alpha_at(&frame_alpha(&a_plain, "x", 0.0, 64), 64, x, y), 0.0);
        assert!(alpha_at(&frame_alpha(&a_with, "x", 0.0, 64), 64, x, y) > 0.99);
    }

    #[test]
    fn add_saturates_at_1_and_max_takes_the_larger() {
        let t = tex(
            "tex a 64 grid 1x1\nshape a = circle(r = 0.3) | fade(alpha = 0.3)\nshape b = circle(r = 0.3) | fade(alpha = 0.9)\nshape c = circle(r = 0.3) | fade(alpha = 0.4)\nout sum_ab = add(a, b)\nout sum_ac = add(a, c)\nout max_bc = max(b, c)\nout max_ac = max(a, c)\n",
        );
        let center = 32 * 64 + 32;
        let alpha = |i: usize| frame_expr(&t, &t.outs[i].expr, 0.0, 64)[center];
        assert!((alpha(0) - 1.0).abs() < 1e-6);
        assert!((alpha(1) - 0.7).abs() < 1e-6);
        assert!((alpha(2) - 0.9).abs() < 1e-6);
        assert!((alpha(3) - 0.4).abs() < 1e-6);
    }

    #[test]
    fn nested_add_and_max_evaluate_inside_out() {
        // a = 0.3, b = 0.9, c = 0.4 at the center. max(add(a, b), c) = min(1.2, 1) = 1;
        // max(add(a, c), b) = max(0.7, 0.9) = 0.9.
        let t = tex(
            "tex a 64 grid 1x1\nshape a = circle(r = 0.3) | fade(alpha = 0.3)\nshape b = circle(r = 0.3) | fade(alpha = 0.9)\nshape c = circle(r = 0.3) | fade(alpha = 0.4)\nout p = max(add(a, b), c)\nout q = max(add(a, c), b)\n",
        );
        let center = 32 * 64 + 32;
        let alpha = |i: usize| frame_expr(&t, &t.outs[i].expr, 0.0, 64)[center];
        assert!((alpha(0) - 1.0).abs() < 1e-6);
        assert!((alpha(1) - 0.9).abs() < 1e-6);
    }

    #[test]
    fn soft_arc_has_a_gradient_on_both_sides_of_the_edge() {
        let t = tex("tex a 64 grid 1x1\nshape x = arc(r = 0.3, sweep = 360, width = 0.1, taper = none, soft_out = 0.012, soft_in = 0.1)\nout c = x\n");
        let sh = &t.shapes[0];
        // Pixels of 1/4096: the rounding error on the radius stays well below the gradient.
        let s = 4096u32;
        let at = |rho: f64| {
            let sf = s as f64;
            let px = ((0.5) * sf - 0.5).round() as u32;
            let py = ((0.5 - rho) * sf - 0.5).round() as u32;
            alpha_pixel(sh, None, 0.0, s, px, py)
        };
        assert!(at(0.3) > 0.97, "on the radius: {}", at(0.3));
        assert!((0.6..0.95).contains(&at(0.25)), "inward: {}", at(0.25));
        assert!(at(0.35) < 0.01, "outward: {}", at(0.35));
    }

    #[test]
    fn arc_with_tongues_0_equals_without_the_parameter() {
        let plain = tex("tex a 64 grid 1x1\nshape x = arc(r = 0.3, sweep = 270, width = 0.1, taper = both, start = 45)\nout c = x\n");
        let with = tex("tex a 64 grid 1x1\nshape x = arc(r = 0.3, sweep = 270, width = 0.1, taper = both, start = 45, tongues = 0)\nout c = x\n");
        assert_eq!(frame_alpha(&plain, "x", 0.0, 64), frame_alpha(&with, "x", 0.0, 64));
    }

    #[test]
    fn tongues_1_has_more_pixels_outside_the_radius_than_tongues_0() {
        let count_px = |t: u32| {
            let source = format!("tex a 128 grid 1x1\nshape x = arc(r = 0.3, sweep = 360, width = 0.04, taper = none, tongues = {t}, tongue_len = 0.1, seed = 3)\nout c = x\n");
            let a = frame_alpha(&tex(&source), "x", 0.0, 128);
            (0..128 * 128)
                .filter(|i| {
                    let (px, py) = ((i % 128) as f64, (i / 128) as f64);
                    let (x, y) = ((px + 0.5) / 128.0 - 0.5, 0.5 - (py + 0.5) / 128.0);
                    x.hypot(y) > 0.33 && a[*i] > 0.2
                })
                .count()
        };
        let (c0, c1) = (count_px(0), count_px(1));
        assert_eq!(c0, 0);
        assert!(c1 > c0, "tongues 1: {c1}, tongues 0: {c0}");
    }

    #[test]
    fn new_arc_params_pass_draw_and_wrong_name_errors() {
        let ok = tex("tex a 64 grid 1x1\nshape x = arc(r = 0.3, soft_out = 0.02 -> 0.05, soft_in = 0.1, tongues = 0.5, tongue_len = 0.06, seed = 2)\nout c = x\n");
        assert!(draw(&ok).is_ok());
        let wrong = tex("tex a 64 grid 1x1\nshape x = arc(r = 0.3, soft_outt = 0.02)\nout c = x\n");
        let e = draw(&wrong).unwrap_err();
        assert!(e.contains("soft_outt"), "{e}");
    }

    /// Center (x, y) of pixel `i` of an `s` x `s` grid (y up).
    fn point(i: usize, s: usize) -> (f64, f64) {
        let (px, py) = ((i % s) as f64, (i / s) as f64);
        let sf = s as f64;
        ((px + 0.5) / sf - 0.5, 0.5 - (py + 0.5) / sf)
    }

    /// `u` of the arc with start 180 and sweep 170 (the brush defaults) at the point (x, y).
    fn u_of_point(x: f64, y: f64) -> f64 {
        let delta = (y.atan2(x).to_degrees() - 180.0 + 180.0).rem_euclid(360.0) - 180.0;
        delta / 170.0 + 0.5
    }

    fn brush(args: &str) -> Tex {
        tex(&format!("tex a 128 grid 1x1\nshape x = brush({args})\nout c = x\n"))
    }

    #[test]
    fn brush_same_source_gives_same_frame_and_seed_changes_frame() {
        let a = brush("r = 0.36, count = 100, licks = 20, tails = 3, seed = 4");
        let same = brush("r = 0.36, count = 100, licks = 20, tails = 3, seed = 4");
        let other = brush("r = 0.36, count = 100, licks = 20, tails = 3, seed = 5");
        assert_eq!(frame_alpha(&a, "x", 0.3, 128), frame_alpha(&same, "x", 0.3, 128));
        assert_ne!(frame_alpha(&a, "x", 0.3, 128), frame_alpha(&other, "x", 0.3, 128));
    }

    #[test]
    fn brush_without_strokes_tongues_or_tails_gives_zero_alpha() {
        let t = brush("count = 0, licks = 0, tails = 0");
        assert!(frame_alpha(&t, "x", 0.0, 128).iter().all(|&a| a == 0.0));
    }

    #[test]
    fn brush_has_alpha_on_the_arc_and_nothing_far_from_it() {
        let t = brush("r = 0.36, count = 100, seed = 4");
        let s = 128;
        let a = frame_alpha(&t, "x", 0.0, s);
        let near_strong = (0..s * s).any(|i| {
            let (x, y) = point(i as usize, s as usize);
            (x.hypot(y) - 0.36).abs() < 0.03 && a[i as usize] > 0.5
        });
        assert!(near_strong, "no strong pixel near r");
        let far = (0..s * s).any(|i| {
            let (x, y) = point(i as usize, s as usize);
            x.hypot(y) < 0.36 - 0.25 && a[i as usize] > 0.05
        });
        assert!(!far, "pixel with alpha far from the arc");
    }

    #[test]
    fn brush_with_licks_has_more_pixels_outside_the_radius_than_without() {
        let s = 128;
        let count_px = |licks: u32| {
            let a = frame_alpha(&brush(&format!("count = 100, licks = {licks}, seed = 4")), "x", 0.0, s);
            (0..s * s)
                .filter(|&i| {
                    let (x, y) = point(i as usize, s as usize);
                    let rho = x.hypot(y);
                    rho > 0.36 + 0.02 && rho < 0.36 + 0.1 && a[i as usize] > 0.2
                })
                .count()
        };
        let (with, without) = (count_px(30), count_px(0));
        assert!(with > without, "licks 30: {with}, licks 0: {without}");
    }

    #[test]
    fn brush_head_zeroes_alpha_after_u() {
        let s = 128;
        let cut = frame_alpha(&brush("count = 100, head = 0.3, seed = 4"), "x", 0.0, s);
        let whole = frame_alpha(&brush("count = 100, seed = 4"), "x", 0.0, s);
        let (mut zeroed, mut had) = (true, false);
        for i in 0..(s * s) as usize {
            let (x, y) = point(i, s as usize);
            if u_of_point(x, y) > 0.35 {
                zeroed &= cut[i] == 0.0;
                had |= whole[i] > 0.0;
            }
        }
        assert!(zeroed, "alpha > 0 where u > 0.35");
        assert!(had, "the test has no pixels with u > 0.35 to check");
    }

    #[test]
    fn brush_head_and_tail_soft_0_give_straight_cut_at_0_6() {
        let s = 128;
        let cut = frame_alpha(&brush("count = 100, head = 0.6, head_soft = 0, tail_soft = 0, seed = 4"), "x", 0.0, s);
        let whole = frame_alpha(&brush("count = 100, head_soft = 0, tail_soft = 0, seed = 4"), "x", 0.0, s);
        let (mut exact, mut had) = (true, false);
        for i in 0..(s * s) as usize {
            let (x, y) = point(i, s as usize);
            let u = u_of_point(x, y);
            if u > 0.6 {
                exact &= cut[i] == 0.0;
            } else {
                exact &= cut[i] == whole[i];
                had |= whole[i] > 0.0;
            }
        }
        assert!(exact, "straight cut at u 0.6 differs from expected");
        assert!(had, "the test has no pixels with alpha for u <= 0.6");
    }

    #[test]
    fn brush_head_soft_leaves_the_edge_as_a_gradient() {
        let s = 128;
        let a = frame_alpha(&brush("count = 100, head = 0.6, head_soft = 0.2, tail_soft = 0, seed = 4"), "x", 0.0, s);
        let max_in = |lo: f64, hi: f64| {
            (0..(s * s) as usize)
                .filter(|&i| {
                    let (x, y) = point(i, s as usize);
                    let u = u_of_point(x, y);
                    u > lo && u < hi
                })
                .map(|i| a[i])
                .fold(0.0f32, f32::max)
        };
        let (edge, middle) = (max_in(0.5, 0.58), max_in(0.2, 0.35));
        assert!(edge > 0.0, "no alpha at u (0.5, 0.58)");
        assert!(edge < middle, "max alpha at the edge {edge}, in the middle {middle}");
    }

    #[test]
    fn brush_head_soft_with_wrong_name_errors() {
        let t = tex("tex a 64 grid 1x1
shape x = brush(r = 0.36, head_sofft = 0.2)
out c = x
");
        let e = draw(&t).unwrap_err();
        assert!(e.contains("head_sofft"), "{e}");
    }

    #[test]
    fn brush_accepts_all_params_and_animates_with_flow() {
        let t = tex("tex a 64 grid 1x1\nshape x = brush(r = 0.36, sweep = 170deg, start = 180deg, count = 130, offset = -0.03, spread = 0.035, width = 0.014, len = 0.6, wave = 0.008, head = 0.2 -> 1, tail = 0 -> 0.7, flow = 0.3, licks = 34, lick_len = 0.09, lean = 0.06, tails = 7, tail_drop = 0.1, seed = 4)\nout c = x\n");
        assert!(draw(&t).is_ok());
        assert_ne!(frame_alpha(&t, "x", 0.0, 64), frame_alpha(&t, "x", 1.0, 64));
    }

    /// `crescent = 0` must give the frame from before the crescent: sum of the alpha and pixels with alpha > 0
    /// (values measured on the brush without the parameter, in m6-11).
    #[test]
    fn brush_crescent_0_gives_the_same_frame_as_before() {
        let t = brush("r = 0.36, count = 100, licks = 20, tails = 3, seed = 4, crescent = 0, head_soft = 0, tail_soft = 0");
        let a = frame_alpha(&t, "x", 0.0, 128);
        let sum: f64 = a.iter().map(|&x| x as f64).sum();
        let nz = a.iter().filter(|&&x| x > 0.0).count();
        assert!((sum - 1389.235835067126).abs() < 1e-6, "sum {sum}");
        assert_eq!(nz, 3869);
    }

    #[test]
    fn brush_negative_crescent_is_0_and_does_not_explode() {
        let s = 128;
        let zero = frame_alpha(&brush("r = 0.36, count = 100, licks = 20, tails = 3, seed = 4, crescent = 0"), "x", 0.0, s);
        let neg = frame_alpha(&brush("r = 0.36, count = 100, licks = 20, tails = 3, seed = 4, crescent = -1"), "x", 0.0, s);
        assert_eq!(zero, neg);
    }

    /// Radial width (in rho, between 0.2 and 0.7) with alpha > 0.3 along the ray at angle `degrees`.
    fn radial_width(a: &[f32], s: u32, degrees: f64) -> f64 {
        let (c, sn) = (degrees.to_radians().cos(), degrees.to_radians().sin());
        let pitch = 0.001;
        let n = (200..=700)
            .filter(|&k| {
                let rho = k as f64 * pitch;
                alpha_at(a, s, rho * c, rho * sn) > 0.3
            })
            .count();
        n as f64 * pitch
    }

    #[test]
    fn brush_crescent_thins_the_width_at_the_tips() {
        let s = 512;
        let t = tex("tex a 512 grid 1x1\nshape x = brush(r = 0.36, count = 100, seed = 4)\nout c = x\n");
        let a = frame_alpha(&t, "x", 0.0, s);
        // u = 0.05 and u = 0.5 on the arc with start 180 and sweep 170: angle = 180 + (u - 0.5) * 170.
        let (tip, middle) = (radial_width(&a, s, 103.5), radial_width(&a, s, 180.0));
        assert!(middle > 0.0, "no alpha > 0.3 in the middle of the arc");
        assert!(tip < middle / 2.0, "width at the tip {tip}, in the middle {middle}");
    }

    #[test]
    fn brush_crescent_stays_inside_the_arc_without_tails() {
        let s = 256;
        let a = frame_alpha(&brush("r = 0.36, count = 100, tails = 0, seed = 4"), "x", 0.0, s);
        // 3 degrees of slack = 3 / 170 in u, the sweep of the arc.
        let slack = 3.0 / 170.0;
        let (mut outside, mut had) = (false, false);
        for i in 0..(s * s) as usize {
            let (x, y) = point(i, s as usize);
            let u = u_of_point(x, y);
            if a[i] > 0.05 {
                had = true;
                outside |= u < -slack || u > 1.0 + slack;
            }
        }
        assert!(had, "the test has no pixels with alpha to check");
        assert!(!outside, "alpha outside the arc's angular range");
    }

    #[test]
    fn brush_with_wrong_param_errors_naming_the_arg() {
        let t = tex("tex a 64 grid 1x1\nshape x = brush(r = 0.36, cnt = 3)\nout c = x\n");
        let e = draw(&t).unwrap_err();
        assert!(e.contains("cnt"), "{e}");
    }

    #[test]
    fn color_paints_the_ramp_by_blur_intensity() {
        let t = tex("tex a 64 grid 1x1\nshape x = circle(r = 0.3)\nout c = color(blur(x, 8px), #FF0000@0, #FFFF00@1)\n");
        let sheet = &draw(&t).unwrap()[0].1;
        // Center: full alpha, so the color is the last stop (yellow).
        let center = sheet.px(32, 32);
        assert!(center[1] > 200 && center[3] as f64 / 255.0 > 0.8, "{center:?}");
        // Edge of the blur: first pixel leaving the center with alpha <= 0.3. There the color stays
        // near the first stop (red) and the alpha is low, but not zero.
        let edge = (33..64).map(|x| sheet.px(x, 32)).find(|p| p[3] as f64 / 255.0 <= 0.3).expect("no edge");
        let a = edge[3] as f64 / 255.0;
        assert!(edge[1] < 120 && a > 0.05 && a < 0.6, "{edge:?}");
    }

    #[test]
    fn color_at_interpolates_and_saturates_at_the_ends() {
        let ramp = [(0.2, [0, 0, 0]), (0.6, [255, 255, 255])];
        assert_eq!(color_at(&ramp, 0.0), [0.0; 3]);
        assert_eq!(color_at(&ramp, 0.9), [1.0; 3]);
        let middle = color_at(&ramp, 0.4);
        assert!(middle.iter().all(|c| (c - 0.5).abs() < 1e-6), "{middle:?}");
    }
}
