//! Minimal CPU rasterizer for the preview: floor, cuboids, triangles and textured quads.

use std::f64::consts::PI;

use crate::image::Image;

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

pub fn norm(a: V3) -> V3 {
    scale(a, 1.0 / len(a))
}

pub struct Camera {
    pub pos: V3,
    pub target: V3,
    /// Vertical field of view, in degrees.
    pub fov_y: f64,
    pub w: u32,
    pub h: u32,
}

impl Camera {
    /// Camera basis: (front, right, up, focal length in pixels).
    fn base(&self) -> (V3, V3, V3, f64) {
        let front = norm(sub(self.target, self.pos));
        let right = norm(cross(front, [0.0, 1.0, 0.0]));
        let up = cross(right, front);
        let f = (self.h as f64 / 2.0) / (self.fov_y.to_radians() / 2.0).tan();
        (front, right, up, f)
    }

    /// Projects a point: (x_px, y_px, depth), y growing downwards. None if behind the camera.
    pub fn project(&self, p: V3) -> Option<(f64, f64, f64)> {
        let (front, right, up, f) = self.base();
        let d = sub(p, self.pos);
        let z = dot(d, front);
        if z <= 0.05 {
            return None;
        }
        let x = self.w as f64 / 2.0 + f * dot(d, right) / z;
        let y = self.h as f64 / 2.0 - f * dot(d, up) / z;
        Some((x, y, z))
    }
}

/// Frame of linear color (0..1) and depth per pixel.
#[derive(Clone)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub color: Vec<[f32; 3]>,
    pub depth: Vec<f32>,
}

impl Frame {
    pub fn new(w: u32, h: u32, background: [f32; 3]) -> Frame {
        let n = w as usize * h as usize;
        Frame { w, h, color: vec![background; n], depth: vec![f32::INFINITY; n] }
    }

    pub fn to_image(&self) -> Image {
        let rgba = self
            .color
            .iter()
            .flat_map(|c| {
                let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                [b(c[0]), b(c[1]), b(c[2]), 255]
            })
            .collect();
        Image { w: self.w, h: self.h, rgba }
    }
}

/// Floor on the plane y = height, with a 4-stud grid.
pub fn floor(q: &mut Frame, cam: &Camera, height: f64) {
    const GRAY: [f32; 3] = [0.32, 0.33, 0.35];
    const LINE: [f32; 3] = [0.40, 0.41, 0.43];
    let (front, right, up, f) = cam.base();
    for py in 0..q.h {
        for px in 0..q.w {
            let dx = (px as f64 + 0.5 - q.w as f64 / 2.0) / f;
            let dy = (q.h as f64 / 2.0 - (py as f64 + 0.5)) / f;
            let dir = add(front, add(scale(right, dx), scale(up, dy)));
            // dir·front == 1, so the parameter t is also the depth.
            let t = (height - cam.pos[1]) / dir[1];
            if t <= 0.0 {
                continue;
            }
            let i = (py * q.w + px) as usize;
            if t as f32 >= q.depth[i] {
                continue;
            }
            let p = add(cam.pos, scale(dir, t));
            let gx = p[0] / 4.0;
            let gz = p[2] / 4.0;
            let dist = ((gx - gx.round()).abs().min((gz - gz.round()).abs())) * 4.0;
            q.color[i] = if dist < 0.06 { LINE } else { GRAY };
            q.depth[i] = t as f32;
        }
    }
}

/// Axis-aligned opaque cuboid, shaded per face.
pub fn cuboid(q: &mut Frame, cam: &Camera, center: V3, size: V3, color: [f32; 3]) {
    cuboid_material(q, cam, center, size, color, 1.0, true);
}

/// Cuboid with material. `opacity` < 1 makes it translucent (no depth write).
/// `shaded` false is Neon: flat color (🟡).
pub fn cuboid_material(q: &mut Frame, cam: &Camera, center: V3, size: V3, color: [f32; 3], opacity: f32, shaded: bool) {
    let half = scale(size, 0.5);
    for a in 0..3 {
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        for s in [-1.0, 1.0] {
            let mut n = [0.0; 3];
            n[a] = s;
            let corner = |sb: f64, sc: f64| {
                let mut p = center;
                p[a] += s * half[a];
                p[b] += sb * half[b];
                p[c] += sc * half[c];
                p
            };
            let corners = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
            face(q, cam, corners, n, shade(color, n, shaded), opacity);
        }
    }
}

/// Sphere, or ellipsoid with a radius per axis, in quads of 16 meridians x 12 parallels.
/// 🟡 Coarse mesh: the preview does not have Roblox's exact sphere. Shaded per quad.
pub fn sphere(q: &mut Frame, cam: &Camera, center: V3, radius: V3, color: [f32; 3], opacity: f32, shaded: bool) {
    const MERIDIANS: usize = 16;
    const PARALLELS: usize = 12;
    if radius.iter().any(|r| *r <= 0.0) {
        return;
    }
    let point = |i: usize, j: usize| -> V3 {
        let th = PI * i as f64 / PARALLELS as f64;
        let ph = 2.0 * PI * (j % MERIDIANS) as f64 / MERIDIANS as f64;
        add(center, [radius[0] * th.sin() * ph.cos(), radius[1] * th.cos(), radius[2] * th.sin() * ph.sin()])
    };
    for i in 0..PARALLELS {
        for j in 0..MERIDIANS {
            let corners = [point(i, j), point(i, j + 1), point(i + 1, j + 1), point(i + 1, j)];
            let mid = scale(corners.iter().fold([0.0; 3], |s, p| add(s, *p)), 0.25);
            let n = norm(sub(mid, center));
            face(q, cam, corners, n, shade(color, n, shaded), opacity);
        }
    }
}

/// Color of a face: shaded by the light (from 0.55 to 1), or flat if `shaded` is false.
fn shade(color: [f32; 3], n: V3, shaded: bool) -> [f32; 3] {
    if !shaded {
        return color;
    }
    let light = norm([0.4, 1.0, 0.3]);
    let k = 0.55 + 0.45 * dot(n, light).max(0.0) as f32;
    color.map(|c| c * k)
}

/// Four-corner face with outward normal `n`. Opaque: two triangles with depth test.
/// Translucent: blended quad, no depth write, and only if the camera sees the face
/// (🟡: without this the inside of a translucent box adds up several times).
fn face(q: &mut Frame, cam: &Camera, corners: [V3; 4], n: V3, color: [f32; 3], opacity: f32) {
    if opacity >= 1.0 {
        triangle(q, cam, corners[0], corners[1], corners[2], color);
        triangle(q, cam, corners[0], corners[2], corners[3], color);
    } else if dot(n, sub(cam.pos, corners[0])) > 0.0 {
        textured_quad(q, cam, corners, [[0.0; 2]; 4], &|_, _| [1.0; 4], color, opacity, 0.0);
    }
}

/// ColorCorrectionEffect 🟡, per pixel: (color + Brightness), contrast around 0.5 with (1 + Contrast),
/// saturation as a lerp between the gray (luma) and the color with (1 + Saturation), times TintColor; clamp.
pub fn color_correction(q: &mut Frame, brightness: f32, contrast: f32, saturation: f32, tint: [f32; 3]) {
    for c in q.color.iter_mut() {
        let v = c.map(|x| (x + brightness - 0.5) * (1.0 + contrast) + 0.5);
        let luma = 0.299 * v[0] + 0.587 * v[1] + 0.114 * v[2];
        for k in 0..3 {
            c[k] = ((luma + (v[k] - luma) * (1.0 + saturation)) * tint[k]).clamp(0.0, 1.0);
        }
    }
}

/// BloomEffect 🟡: pixels with luma > `threshold` form the glow; the glow goes through a box blur of radius
/// `radius` px (separable) and adds `intensity` to the frame; clamp.
pub fn bloom(q: &mut Frame, threshold: f32, radius: usize, intensity: f32) {
    let (w, h) = (q.w as usize, q.h as usize);
    let glow: Vec<[f32; 3]> = q
        .color
        .iter()
        .map(|c| if 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] > threshold { *c } else { [0.0; 3] })
        .collect();
    let blurred = blur(&blur(&glow, w, h, radius, true), w, h, radius, false);
    for (c, b) in q.color.iter_mut().zip(&blurred) {
        for k in 0..3 {
            c[k] = (c[k] + b[k] * intensity).clamp(0.0, 1.0);
        }
    }
}

/// Box average of radius `r` along the rows (horizontal) or the columns. At the edge, average only the pixels that exist.
fn blur(src: &[[f32; 3]], w: usize, h: usize, r: usize, horizontal: bool) -> Vec<[f32; 3]> {
    let (length, n) = if horizontal { (w, h) } else { (h, w) };
    let idx = |line: usize, k: usize| if horizontal { line * w + k } else { k * w + line };
    let mut out = vec![[0.0; 3]; src.len()];
    for line in 0..n {
        for k in 0..length {
            let (lo, hi) = (k.saturating_sub(r), (k + r).min(length - 1));
            let mut sum = [0.0f32; 3];
            for j in lo..=hi {
                let c = src[idx(line, j)];
                for t in 0..3 {
                    sum[t] += c[t];
                }
            }
            let count = (hi - lo + 1) as f32;
            out[idx(line, k)] = sum.map(|s| s / count);
        }
    }
    out
}

/// Opaque triangle with depth test. A triangle with a vertex behind the camera is discarded.
pub fn triangle(q: &mut Frame, cam: &Camera, a: V3, b: V3, c: V3, color: [f32; 3]) {
    let Some(pv) = project_all(cam, [a, b, c]) else { return };
    let (w, h) = (q.w, q.h);
    tri_pixels(pv, w, h, |i, l| {
        let z = 1.0 / (0..3).map(|k| l[k] / pv[k].2).sum::<f64>();
        if (z as f32) < q.depth[i] {
            q.color[i] = color;
            q.depth[i] = z as f32;
        }
    });
}

/// Textured quad, no depth write. `tex` gives the RGBA (0..1) at (u, v); the texel alpha times `opacity` is the coverage.
/// The pixel color is `color * texel` per channel (🟡 doc: Color applies to the texture; multiplication to be confirmed in Studio).
/// Blend: see `blend`. Measured in Studio (2026-12-08, sparkles_main, Color (255,80,20), wall (60,65,77)): LightEmission 1 center (221,135,98),
/// LightEmission 0 center (182,54,13), LightEmission -1 center (159,16,0), middle (105,4,0), halo (67,15,7). The G of the background 65 becomes 4.
// ponytail: Roblox's blend is not public; this formula is an approximation to calibrate against Studio.
pub fn textured_quad(
    q: &mut Frame,
    cam: &Camera,
    corners: [V3; 4],
    uv: [[f64; 2]; 4],
    tex: &dyn Fn(f64, f64) -> [f32; 4],
    color: [f32; 3],
    opacity: f32,
    emission: f32,
) {
    let Some(pc) = project_all(cam, corners) else { return };
    let (w, h) = (q.w, q.h);
    // The diagonal 0-2 falls on the edge of both triangles. The mask guarantees that each pixel is blended at most once,
    // without relying on exact floating-point equality. Costs w*h bytes per quad: acceptable for the preview.
    let mut touched = vec![false; q.color.len()];
    for t in [[0, 1, 2], [0, 2, 3]] {
        let pv = t.map(|k| pc[k]);
        let uvs = t.map(|k| uv[k]);
        tri_pixels(pv, w, h, |i, l| {
            if touched[i] {
                return;
            }
            let inv = (0..3).map(|k| l[k] / pv[k].2).sum::<f64>();
            let z = 1.0 / inv;
            if (z as f32) >= q.depth[i] {
                return;
            }
            touched[i] = true;
            // Perspective correction: interpolates uv/z and 1/z, then divides.
            let u = (0..3).map(|k| l[k] * uvs[k][0] / pv[k].2).sum::<f64>() / inv;
            let v = (0..3).map(|k| l[k] * uvs[k][1] / pv[k].2).sum::<f64>() / inv;
            let t = tex(u, v);
            let a = (t[3] * opacity).clamp(0.0, 1.0);
            // 🟡 doc: Color applies to the texture; multiplication to be confirmed in Studio.
            let c = [color[0] * t[0], color[1] * t[1], color[2] * t[2]];
            q.color[i] = blend(q.color[i], c, a, emission);
        });
    }
}

/// Triangles of a mesh (world space), one color, flat per face (`shaded` false: no shading, as Neon).
/// Opaque (opacity 1, no emission): depth test and write, like `triangle`. Otherwise only the faces the camera sees,
/// blended with `blend`, no depth write and one blend per pixel (🟡 the faces are not sorted).
pub fn mesh_triangles(q: &mut Frame, cam: &Camera, tris: &[[V3; 3]], color: [f32; 3], opacity: f32, emission: f32, shaded: bool) {
    let opaque = opacity >= 1.0 && emission == 0.0;
    let mut touched = vec![false; if opaque { 0 } else { q.color.len() }];
    let (w, h) = (q.w, q.h);
    for t in tris {
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        if len(n) < 1e-12 {
            continue;
        }
        let n = norm(n);
        let c = shade(color, n, shaded);
        if opaque {
            triangle(q, cam, t[0], t[1], t[2], c);
            continue;
        }
        if dot(n, sub(cam.pos, t[0])) <= 0.0 {
            continue;
        }
        let Some(pv) = project_all(cam, *t) else { continue };
        tri_pixels(pv, w, h, |i, l| {
            if touched[i] {
                return;
            }
            let z = 1.0 / (0..3).map(|k| l[k] / pv[k].2).sum::<f64>();
            if (z as f32) >= q.depth[i] {
                return;
            }
            touched[i] = true;
            q.color[i] = blend(q.color[i], c, opacity.clamp(0.0, 1.0), emission);
        });
    }
}

/// Mix of `c` over `dst` with coverage `a`: normal = dst*(1-a) + c*a; additive = dst + c*a;
/// result = normal*(1-e) + additive*e, with e = `emission` in 0..1. 🟡 Negative emission darkens (formula in the code).
fn blend(dst: [f32; 3], c: [f32; 3], a: f32, emission: f32) -> [f32; 3] {
    let mut res = [0.0f32; 3];
    for k in 0..3 {
        let normal = dst[k] * (1.0 - a) + c[k] * a;
        res[k] = if emission < 0.0 {
            (normal - (-emission) * a * (dst[k] * (1.0 - c[k]) + 0.12)).clamp(0.0, 1.0)
        } else {
            let additive = dst[k] + c[k] * a;
            normal * (1.0 - emission) + additive * emission
        };
    }
    res
}

fn project_all<const N: usize>(cam: &Camera, ps: [V3; N]) -> Option<[(f64, f64, f64); N]> {
    let mut out = [(0.0, 0.0, 0.0); N];
    for (o, p) in out.iter_mut().zip(ps) {
        *o = cam.project(p)?;
    }
    Some(out)
}

/// Walks the pixels whose center is inside the triangle (screen coordinates), edge included with a fixed tolerance
/// so that a shared edge leaves no hole. Calls `f(index, barycentric weights)`.
/// Whoever needs "only once" must deduplicate with a mask, not with this function.
fn tri_pixels(v: [(f64, f64, f64); 3], w: u32, h: u32, mut f: impl FnMut(usize, [f64; 3])) {
    const EPS_EDGE: f64 = 1e-9;
    let [(x0, y0, _), (x1, y1, _), (x2, y2, _)] = v;
    let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
    if area.abs() < 1e-12 {
        return;
    }
    let minx = x0.min(x1).min(x2).floor().max(0.0) as i64;
    let maxx = x0.max(x1).max(x2).ceil().min(w as f64 - 1.0) as i64;
    let miny = y0.min(y1).min(y2).floor().max(0.0) as i64;
    let maxy = y0.max(y1).max(y2).ceil().min(h as f64 - 1.0) as i64;
    for py in miny..=maxy {
        for px in minx..=maxx {
            let (cx, cy) = (px as f64 + 0.5, py as f64 + 0.5);
            let l1 = ((cx - x0) * (y2 - y0) - (x2 - x0) * (cy - y0)) / area;
            let l2 = ((x1 - x0) * (cy - y0) - (cx - x0) * (y1 - y0)) / area;
            let l0 = 1.0 - l1 - l2;
            let l = [l0, l1, l2];
            if l.iter().any(|&k| k < -EPS_EDGE) {
                continue;
            }
            f((py as u32 * w + px as u32) as usize, [l0, l1, l2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACKGROUND: [f32; 3] = [0.2, 0.2, 0.2];

    fn cam_front() -> Camera {
        Camera { pos: [0.0, 0.0, 10.0], target: [0.0, 0.0, 0.0], fov_y: 60.0, w: 100, h: 100 }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn project_target_at_center() {
        let (x, y, z) = cam_front().project([0.0, 0.0, 0.0]).unwrap();
        assert!(near(x, 50.0) && near(y, 50.0) && near(z, 10.0));
    }

    #[test]
    fn project_behind_camera_is_none() {
        assert!(cam_front().project([0.0, 0.0, 20.0]).is_none());
    }

    #[test]
    fn floor_bottom_half_gray_and_top_with_background() {
        let cam = Camera { pos: [0.0, 5.0, 12.0], target: [0.0, 1.0, -3.0], fov_y: 60.0, w: 100, h: 100 };
        let mut q = Frame::new(100, 100, BACKGROUND);
        floor(&mut q, &cam, 0.0);
        // The horizon is at y ≈ 26.9: rows 0 to 26 are above it.
        for y in 0..27 {
            for x in 0..100 {
                assert_eq!(q.color[y * 100 + x], BACKGROUND, "pixel {x},{y}");
            }
        }
        for y in 27..100 {
            for x in 0..100 {
                let c = q.color[y * 100 + x];
                assert!(c == [0.32, 0.33, 0.35] || c == [0.40, 0.41, 0.43], "pixel {x},{y}: {c:?}");
            }
        }
    }

    #[test]
    fn box_in_front_hides_floor() {
        let cam = Camera { pos: [0.0, 5.0, 12.0], target: [0.0, 0.0, 0.0], fov_y: 60.0, w: 100, h: 100 };
        let mut q = Frame::new(100, 100, BACKGROUND);
        // Box first: only the depth test stops the floor (drawn later) from overwriting it.
        cuboid(&mut q, &cam, [0.0, 1.0, 0.0], [2.0, 2.0, 2.0], [1.0, 0.0, 0.0]);
        floor(&mut q, &cam, 0.0);
        // Ray of pixel (50,50) (center at 50.5, 50.5) hits the front face of the box (z = 1).
        let (front, right, up, f) = cam.base();
        let dir = add(front, add(scale(right, 0.5 / f), scale(up, -0.5 / f)));
        let z_box = (1.0 - cam.pos[2]) / dir[2];
        let light = norm([0.4, 1.0, 0.3]);
        let k = 0.55 + 0.45 * dot([0.0, 0.0, 1.0], light).max(0.0) as f32;
        let c = q.color[50 * 100 + 50];
        let p = q.depth[50 * 100 + 50];
        assert!((c[0] - k).abs() < 1e-5 && c[1] == 0.0 && c[2] == 0.0, "center should be the box, got {c:?}");
        assert!((p as f64 - z_box).abs() < 1e-4, "depth {p} != box {z_box}");
    }

    #[test]
    fn quad_with_opacity_on_diagonal_blends_once() {
        let corners = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Frame::new(100, 100, [0.0; 3]);
        textured_quad(&mut q, &cam_front(), corners, uv, &|_, _| [1.0; 4], [1.0; 3], 0.5, 0.0);
        // Pixels (k, 99-k) lie on the quad's diagonal 0-2: they must receive 0.5 only once (not 0.75).
        for k in 42..58 {
            let c = q.color[(99 - k) * 100 + k];
            assert!((c[0] - 0.5).abs() < 1e-6, "diagonal ({k},{}) touched {c:?}", 99 - k);
        }
    }

    /// World point that falls on the screen coordinate (x, y) on the plane z = 0, for `cam_front`.
    fn screen_on_plane_z0(x: f64, y: f64) -> V3 {
        let f = 50.0 / 30f64.to_radians().tan();
        [(x - 50.0) * 10.0 / f, (50.0 - y) * 10.0 / f, 0.0]
    }

    #[test]
    fn asymmetric_quad_with_diagonal_on_centers_blends_once() {
        // Asymmetric quad; diagonal 0-2 is y = x and passes through all centers (k+0.5, k+0.5).
        let corners = [(10.5, 10.5), (80.5, 20.5), (90.5, 90.5), (30.5, 70.5)].map(|(x, y)| screen_on_plane_z0(x, y));
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Frame::new(100, 100, [0.0; 3]);
        textured_quad(&mut q, &cam_front(), corners, uv, &|_, _| [1.0; 4], [1.0; 3], 0.5, 0.0);
        // A double blend would give 0.75.
        for c in &q.color {
            assert!(c[0] == 0.0 || c[0] == 0.5, "blend repeated: {c:?}");
        }
        for k in 15..85 {
            assert_eq!(q.color[k * 100 + k][0], 0.5, "diagonal ({k},{k}) without blend");
        }
    }

    #[test]
    fn non_planar_perspective_quad_blends_once() {
        let corners = [[-1.3, -0.7, 0.0], [1.1, -1.2, -2.0], [0.9, 1.4, -0.5], [-1.2, 0.8, 1.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Frame::new(100, 100, [0.0; 3]);
        textured_quad(&mut q, &cam_front(), corners, uv, &|_, _| [1.0; 4], [1.0; 3], 0.5, 0.0);
        // A double blend on the diagonal would give 0.75.
        for c in &q.color {
            assert!(c[0] == 0.0 || c[0] == 0.5, "blend repeated: {c:?}");
        }
        assert!(q.color.iter().any(|c| c[0] == 0.5), "quad painted no pixel");
    }

    #[test]
    fn textured_quad_paints_white() {
        let corners = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Frame::new(100, 100, BACKGROUND);
        textured_quad(&mut q, &cam_front(), corners, uv, &|_, _| [1.0; 4], [1.0; 3], 1.0, 0.0);
        assert_eq!(q.color[50 * 100 + 50], [1.0, 1.0, 1.0]);
        assert_eq!(q.color[0], BACKGROUND);
        // Does not write depth.
        assert!(q.depth[50 * 100 + 50].is_infinite());
    }

    #[test]
    fn textured_quad_respects_scene_depth() {
        let corners = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Frame::new(100, 100, BACKGROUND);
        q.depth[50 * 100 + 50] = 1.0; // something closer is already there
        textured_quad(&mut q, &cam_front(), corners, uv, &|_, _| [1.0; 4], [1.0; 3], 1.0, 0.0);
        assert_eq!(q.color[50 * 100 + 50], BACKGROUND);
    }

    #[test]
    fn translucent_box_writes_no_depth() {
        let mut q = Frame::new(100, 100, BACKGROUND);
        cuboid_material(&mut q, &cam_front(), [0.0; 3], [2.0; 3], [1.0, 0.0, 0.0], 0.5, true);
        assert!(q.depth.iter().all(|p| p.is_infinite()));
        // The center is blended with the background, not painted.
        let c = q.color[50 * 100 + 50];
        assert!(c[0] > BACKGROUND[0] && c[1] < BACKGROUND[1], "center {c:?}");
    }

    #[test]
    fn bloom_increases_glow_near_white_pixel() {
        let mut q = Frame::new(20, 20, [0.2; 3]);
        q.color[10 * 20 + 10] = [1.0; 3];
        bloom(&mut q, 0.9, 3, 0.5);
        let near_value = q.color[10 * 20 + 12][0];
        assert!(near_value > 0.2 + 1e-4, "near white {near_value}");
        // Far from the white pixel (outside the radius), nothing changes.
        assert_eq!(q.color[0][0], 0.2);
    }

    #[test]
    fn additive_quad_adds_color() {
        let corners = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Frame::new(100, 100, [0.5, 0.5, 0.5]);
        textured_quad(&mut q, &cam_front(), corners, uv, &|_, _| [1.0; 4], [0.5, 0.0, 0.0], 1.0, 1.0);
        assert_eq!(q.color[50 * 100 + 50], [1.0, 0.5, 0.5]);
    }

    #[test]
    fn negative_emission_darkens_and_saturates() {
        let corners = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let background = [60.0 / 255.0, 65.0 / 255.0, 77.0 / 255.0];
        let color = [1.0, 80.0 / 255.0, 20.0 / 255.0];
        let mut q = Frame::new(100, 100, background);
        textured_quad(&mut q, &cam_front(), corners, uv, &|_, _| [1.0; 4], color, 1.0, -1.0);
        let c = q.color[50 * 100 + 50];
        assert!(c[1] < 0.1 && c[0] > 0.5, "LightEmission -1 should darken and saturate, got {c:?}");
    }

    #[test]
    fn zero_emission_is_normal_blend() {
        let corners = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let background = [60.0 / 255.0, 65.0 / 255.0, 77.0 / 255.0];
        let color = [1.0, 80.0 / 255.0, 20.0 / 255.0];
        let mut q = Frame::new(100, 100, background);
        textured_quad(&mut q, &cam_front(), corners, uv, &|_, _| [1.0; 4], color, 0.5, 0.0);
        let c = q.color[50 * 100 + 50];
        for k in 0..3 {
            let expected = background[k] * 0.5 + color[k] * 0.5;
            assert!((c[k] - expected).abs() < 1e-6, "channel {k}: {} != {expected}", c[k]);
        }
    }

    #[test]
    fn red_texture_quad_comes_out_red() {
        let corners = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Frame::new(100, 100, [0.5; 3]);
        textured_quad(&mut q, &cam_front(), corners, uv, &|_, _| [1.0, 0.0, 0.0, 1.0], [1.0; 3], 1.0, 0.0);
        let c = q.color[50 * 100 + 50];
        assert!((c[0] - 1.0).abs() <= 0.01 && c[1].abs() <= 0.01 && c[2].abs() <= 0.01, "center {c:?}");
    }
}
