//! Visual preview: runs the simulation in a generic scene (floor, box figure, target) and
//! generates frames, sheet, GIF and coverage numbers.
//!
//! Generic scene, not a measurement from Roblox. Points marked 🟡 are approximations to calibrate in Studio.

use std::collections::HashMap;
use std::path::Path;

use crate::format::{Effect, Object};
use crate::image::Image;
use crate::mesh;
use crate::reference;
use crate::render::{self, Camera, Frame, V3, add, cross, dot, len, norm, scale, sub};
use crate::sim::{self, Emitter, BeamDraw, Particle, Point, TrailMark, Sim};

/// Preview frames: image, time of each one (s) and fraction of the screen covered by particles.
/// `live` is the count of live particles per frame. `peak` is the index of the frame with the
/// highest coverage, and `peak_mask` are the pixels it changes relative to the base scene.
pub struct PreviewOutput {
    pub frames: Vec<Image>,
    pub times: Vec<f64>,
    pub coverage: Vec<f64>,
    pub live: Vec<usize>,
    pub peak: usize,
    pub peak_mask: Vec<bool>,
    /// Scene without the effect: the reference for what counts as an effect in `measure`.
    pub base: Image,
}

/// A pixel channel counts as effect if it differs from the base scene by more than 24/255.
const EFFECT_THRESHOLD: i16 = 24;
const BACKGROUND: [f32; 3] = [0.55, 0.62, 0.72];
const BACKGROUND_DARK: [f32; 3] = [0.06, 0.05, 0.06];
const FLOOR_Y: f64 = -3.0;
/// Box of the scene's target: it is also the Highlight's Adornee.
const TARGET_CENTER: V3 = [0.0, 0.0, -10.0];
const TARGET_SIZE: V3 = [2.0, 5.0, 2.0];

/// How the preview frames the scene. `Default` is the usual framing.
#[derive(Clone, Copy)]
pub struct Framing {
    pub pos: V3,
    pub target: V3,
    /// Vertical field of view, in degrees.
    pub fov_y: f64,
    /// dark: night arena, as in the reference videos.
    pub dark: bool,
}

impl Default for Framing {
    fn default() -> Self {
        Framing { pos: [2.5, 4.0, 6.0], target: [0.0, 1.5, -3.5], fov_y: 70.0, dark: false }
    }
}

pub fn simulate(e: &Effect, textures: &HashMap<String, Image>, dur: f64, fps: f64, w: u32, h: u32, framing: Framing) -> PreviewOutput {
    let cam = Camera { pos: framing.pos, target: framing.target, fov_y: framing.fov_y, w, h };
    let (base, floor) = base_scene(&cam, framing.dark);
    let shapes = mesh_shapes(e);
    for warning in not_simulated(e, &shapes) {
        println!("{warning}");
    }
    let mut sim = Sim::new(e);
    // Base emission direction of each emitter (the prop is not kept in sim.rs's Emitter).
    // Rotated by the parent Attachment, like the particle velocity in sim.rs.
    let dirs: HashMap<String, V3> = e
        .objects
        .iter()
        .filter(|o| o.class_name == "ParticleEmitter")
        .map(|o| (o.name.clone(), sim::rotate(sim.emitter(&o.name).rotation, base_direction(o))))
        .collect();
    let dt = 1.0 / fps;
    let n = (dur * fps).round() as usize;
    let mut s = PreviewOutput {
        frames: Vec::with_capacity(n),
        times: Vec::with_capacity(n),
        coverage: Vec::with_capacity(n),
        live: Vec::with_capacity(n),
        peak: 0,
        peak_mask: Vec::new(),
        base: base.to_image(),
    };
    let mut best = -1.0;
    for i in 0..n {
        if i > 0 {
            sim.step(dt);
        }
        s.live.push(sim.alive().len());
        let mut q = Frame { w, h, color: base.color.clone(), depth: base.depth.clone() };
        lights(&mut q, &floor, &sim.lights());
        // Coverage same as before the Parts: only lights, ribbons and particles over the base scene.
        // Separate frame, so a still Part does not count as effect. Costs redoing ribbons and particles.
        let mut only_effects = q.clone();
        effects(&mut only_effects, &cam, &sim, textures, &dirs);
        let mask = mask(&base, &only_effects);
        let c = mask.iter().filter(|m| **m).count() as f64 / mask.len() as f64;
        s.coverage.push(c);
        // Peak: the first frame of highest coverage (same rule as `numbers`).
        if c > best {
            best = c;
            s.peak = i;
            s.peak_mask = mask;
        }
        parts(&mut q, &cam, &sim, &shapes);
        highlights(&mut q, &cam, &sim);
        effects(&mut q, &cam, &sim, textures, &dirs);
        // Screen effects last: they touch every pixel.
        screens(&mut q, &sim);
        s.frames.push(q.to_image());
        s.times.push(i as f64 * dt);
    }
    s
}

/// Ribbons and particles: what coverage measures (and what goes over the Parts).
fn effects(q: &mut Frame, cam: &Camera, sim: &Sim, textures: &HashMap<String, Image>, dirs: &HashMap<String, V3>) {
    ribbons(q, cam, sim, textures);
    particles(q, cam, sim, textures, dirs);
}

/// 🔴 Decal and FileMesh are not simulated: the preview warns on stdout once per call and goes on.
fn not_simulated(e: &Effect, shapes: &HashMap<String, mesh::Mesh>) -> Vec<&'static str> {
    let mut warnings = Vec::new();
    if e.objects.iter().any(|o| o.class_name == "Decal") {
        warnings.push("🔴 Decal not simulated in the preview");
    }
    // A MeshPart whose `Mesh` has no built mesh (missing prop, undeclared name, or a shape that fails) is not drawn.
    let undrawn = e.objects.iter().filter(|o| o.class_name == "MeshPart").any(|o| {
        let name = o.props.iter().find(|x| x.name == "Mesh").map_or("", |x| x.value.trim());
        !shapes.contains_key(name)
    });
    if undrawn {
        warnings.push("🔴 MeshPart without a built mesh is not drawn in the preview");
    }
    // Same MeshType reading the Part uses in sim.rs: SpecialMesh child of the Part, with palette.
    let file = e.objects.iter().filter(|o| o.class_name == "Part").any(|o| sim::mesh_type(e, o).as_deref() == Some("FileMesh"));
    if file {
        warnings.push("🔴 FileMesh not simulated in the preview (drawn as a box)");
    }
    warnings
}

/// Shape of each declared `mesh`, built once per effect. A mesh that does not build is left out (`check` reports it).
fn mesh_shapes(e: &Effect) -> HashMap<String, mesh::Mesh> {
    e.meshes.iter().filter_map(|d| mesh::shape(&d.shape, &d.params).ok().map(|m| (d.name.clone(), m))).collect()
}

/// Parts and MeshParts in one list: opaque first (they write depth); translucent after, back to front.
/// Box, or sphere with SpecialMesh Sphere, or the declared mesh of a MeshPart. Neon material has no shadow (🟡).
fn parts(q: &mut Frame, cam: &Camera, sim: &Sim, shapes: &HashMap<String, mesh::Mesh>) {
    let (front, _, _) = axes(cam);
    let depth = |p: &sim::PartDraw| dot(sub(p.pos, cam.pos), front);
    let mut list: Vec<&sim::PartDraw> = sim.parts().iter().collect();
    list.sort_by(|a, b| (a.transparency > 0.0).cmp(&(b.transparency > 0.0)).then(depth(b).total_cmp(&depth(a))));
    for p in list {
        if let Some(name) = &p.mesh {
            // A name with no built mesh is not drawn; `not_simulated` warns about it.
            if let Some(m) = shapes.get(name) {
                mesh_part(q, cam, p, m);
            }
            continue;
        }
        let color = p.color.map(|c| c as f32 / 255.0);
        let opacity = (1.0 - p.transparency).clamp(0.0, 1.0) as f32;
        match p.shape {
            sim::Shape::Box => render::cuboid_material(q, cam, p.pos, p.size, color, opacity, !p.neon),
            sim::Shape::Sphere => {
                // Radius = smallest side of Size / 2, times the SpecialMesh Scale (🟡).
                let radius = p.size.iter().fold(f64::INFINITY, |m, x| m.min(*x)) / 2.0;
                render::sphere(q, cam, p.pos, p.scale.map(|s| radius * s), color, opacity, !p.neon);
            }
        }
    }
}

/// One MeshPart: the declared mesh, stretched per axis so its box is Size, turned by Orientation, centred on the Part.
/// Transparency 1 draws nothing. 🟡 No texture here: only Color. Neon is additive (LightEmission 1).
fn mesh_part(q: &mut Frame, cam: &Camera, p: &sim::PartDraw, m: &mesh::Mesh) {
    let opacity = (1.0 - p.transparency).clamp(0.0, 1.0) as f32;
    if opacity <= 0.0 {
        return;
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for v in &m.pos {
        for a in 0..3 {
            lo[a] = lo[a].min(v[a] as f64);
            hi[a] = hi[a].max(v[a] as f64);
        }
    }
    // Natural box of the mesh -> Size, axis by axis (an axis with no extent is left as it is).
    let k: V3 = std::array::from_fn(|a| if hi[a] - lo[a] > 1e-9 { p.size[a] / (hi[a] - lo[a]) } else { 1.0 });
    let r = sim::rotation_matrix(p.orientation);
    let world: Vec<V3> = m
        .pos
        .iter()
        .map(|v| {
            let local: V3 = std::array::from_fn(|a| (v[a] as f64 - (lo[a] + hi[a]) / 2.0) * k[a]);
            add(p.pos, sim::rotate(r, local))
        })
        .collect();
    let tris: Vec<[V3; 3]> = m.tris.iter().map(|t| t.map(|i| world[i as usize])).collect();
    let color = p.color.map(|c| c as f32 / 255.0);
    render::mesh_triangles(q, cam, &tris, color, opacity, if p.neon { 1.0 } else { 0.0 }, !p.neon);
}

/// Highlight 🟡: the target of the scene is the only Adornee. Where the target is closer than what
/// was already drawn, the silhouette takes FillColor with FillTransparency, and a 2 px border takes
/// OutlineColor. DepthMode is not read: it always acts as AlwaysOnTop.
fn highlights(q: &mut Frame, cam: &Camera, sim: &Sim) {
    let (w, h) = (q.w as i64, q.h as i64);
    for d in sim.highlights().iter().filter(|d| d.active) {
        // Silhouette of the target alone: where it appears on screen.
        let mut silhouette = Frame::new(q.w, q.h, [0.0; 3]);
        render::cuboid_material(&mut silhouette, cam, TARGET_CENTER, TARGET_SIZE, [0.0; 3], 1.0, false);
        let inside = |x: i64, y: i64| {
            x >= 0 && y >= 0 && x < w && y < h && silhouette.depth[(y * w + x) as usize].is_finite()
        };
        let color_of = |c: [u8; 3]| c.map(|x| x as f32 / 255.0);
        let (fill, a_fill) = (color_of(d.fill_color), (1.0 - d.fill_transparency).clamp(0.0, 1.0) as f32);
        let (outline, a_outline) = (color_of(d.outline_color), (1.0 - d.outline_transparency).clamp(0.0, 1.0) as f32);
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                if !inside(x, y) || silhouette.depth[i] > q.depth[i] + 1e-4 {
                    continue;
                }
                let edge = (-2..=2).any(|dy| (-2..=2).any(|dx| !inside(x + dx, y + dy)));
                let (c, a) = if edge { (outline, a_outline) } else { (fill, a_fill) };
                for k in 0..3 {
                    q.color[i][k] = q.color[i][k] * (1.0 - a) + c[k] * a;
                }
            }
        }
    }
}

/// Screen effects 🟡, after the frame is ready. They only apply with Enabled.
/// ColorCorrection: color + Brightness, contrast, saturation and TintColor. Bloom: radius = Size / 4 px.
fn screens(q: &mut Frame, sim: &Sim) {
    for c in sim.colors().iter().filter(|c| c.active) {
        let tint = c.tint.map(|x| x as f32 / 255.0);
        render::color_correction(q, c.brightness as f32, c.contrast as f32, c.saturation as f32, tint);
    }
    for b in sim.blooms().iter().filter(|b| b.active) {
        let radius = (b.size / 4.0).round().max(0.0) as usize;
        render::bloom(q, b.threshold as f32, radius, b.intensity as f32);
    }
}

/// Scene with no particles or lights, drawn once. Also returns the visible floor pixels
/// with the world point of each one (for the lights).
fn base_scene(cam: &Camera, dark: bool) -> (Frame, Vec<(usize, V3)>) {
    let mut q = Frame::new(cam.w, cam.h, if dark { BACKGROUND_DARK } else { BACKGROUND });
    render::floor(&mut q, cam, FLOOR_Y);
    let floor_depth = q.depth.clone();
    if dark {
        for i in (0..q.color.len()).filter(|&i| floor_depth[i].is_finite()) {
            q.color[i] = q.color[i].map(|c| c * 0.25);
        }
    }

    // R6 figure made of boxes: approximate measures, not from Roblox.
    let gray = [0.78, 0.78, 0.80];
    render::cuboid(&mut q, cam, [0.0, 0.0, 0.0], [2.0, 2.0, 1.0], gray); // torso
    render::cuboid(&mut q, cam, [0.0, 1.5, 0.0], [1.2, 1.0, 1.2], gray); // head
    for x in [-1.5, 1.5] {
        render::cuboid(&mut q, cam, [x, 0.0, 0.0], [1.0, 2.0, 1.0], gray); // arms
    }
    for x in [-0.5, 0.5] {
        render::cuboid(&mut q, cam, [x, -2.0, 0.0], [1.0, 2.0, 1.0], gray); // legs
    }
    // Target.
    render::cuboid(&mut q, cam, TARGET_CENTER, TARGET_SIZE, [0.45, 0.12, 0.12]);

    // Visible floor: the floor depth test still holds (depth did not change from a box in front).
    let mut visible_floor = Vec::new();
    for i in 0..q.depth.len() {
        if !floor_depth[i].is_finite() || q.depth[i] != floor_depth[i] {
            continue;
        }
        let dir = ray(cam, (i % cam.w as usize) as u32, (i / cam.w as usize) as u32);
        let t = (FLOOR_Y - cam.pos[1]) / dir[1];
        if t > 0.0 {
            visible_floor.push((i, add(cam.pos, scale(dir, t))));
        }
    }
    (q, visible_floor)
}

/// Camera basis: (front, right, up). Same convention as `render::Camera`.
fn axes(cam: &Camera) -> (V3, V3, V3) {
    let front = norm(sub(cam.target, cam.pos));
    let right = norm(cross(front, [0.0, 1.0, 0.0]));
    (front, right, cross(right, front))
}

/// Ray through the center of pixel (px, py). Has a component of 1 in front.
fn ray(cam: &Camera, px: u32, py: u32) -> V3 {
    let (front, right, up) = axes(cam);
    let f = (cam.h as f64 / 2.0) / (cam.fov_y.to_radians() / 2.0).tan();
    let dx = (px as f64 + 0.5 - cam.w as f64 / 2.0) / f;
    let dy = (cam.h as f64 / 2.0 - (py as f64 + 0.5)) / f;
    add(front, add(scale(right, dx), scale(up, dy)))
}

/// 🟡 Point light: adds color*brightness*0.06*max(0, 1 - dist/range) to the floor.
/// 🟡 1 measured point: the preview was ~2.6× brighter.
fn lights(q: &mut Frame, floor: &[(usize, V3)], light_list: &[(V3, [f32; 3], f64, f64)]) {
    for &(pos, color, brightness, range) in light_list {
        if range <= 0.0 {
            continue;
        }
        for &(i, p) in floor {
            let d = len(sub(p, pos));
            let k = (brightness.max(0.0) * 0.06 * (1.0 - d / range).max(0.0)) as f32;
            for c in 0..3 {
                q.color[i][c] += color[c] * k;
            }
        }
    }
}

/// Unit vector of the `EmissionDirection` prop (default Top), like the match in sim.rs.
fn base_direction(o: &Object) -> V3 {
    let text = o.props.iter().find(|p| p.name == "EmissionDirection").map_or("Top", |p| p.value.trim());
    match text {
        "Bottom" => [0.0, -1.0, 0.0],
        "Front" => [0.0, 0.0, -1.0],
        "Back" => [0.0, 0.0, 1.0],
        "Right" => [1.0, 0.0, 0.0],
        "Left" => [-1.0, 0.0, 0.0],
        _ => [0.0, 1.0, 0.0], // Top
    }
}

/// Ribbons: Beam (if Enabled) and Trail. Drawn before the particles.
fn ribbons(q: &mut Frame, cam: &Camera, sim: &Sim, textures: &HashMap<String, Image>) {
    for f in sim.beams().iter().filter(|f| f.active) {
        draw_beam(q, cam, sim, f, textures);
    }
    for r in sim.trails() {
        draw_trail(q, cam, r);
    }
}

/// 🟡 Cubic Bezier from the docs: P0 = A0, P1 = A0 + X0*CurveSize0, P2 = A1 - X1*CurveSize1, P3 = A1.
/// X0 and X1 are the X axes (RightVector) of the Attachments, already rotated by rot.
fn bezier(a0: V3, a1: V3, x0: V3, x1: V3, curve: [f64; 2], t: f64) -> V3 {
    let p1 = add(a0, scale(x0, curve[0]));
    let p2 = sub(a1, scale(x1, curve[1]));
    let u = 1.0 - t;
    std::array::from_fn(|k| {
        u.powi(3) * a0[k] + 3.0 * u * u * t * p1[k] + 3.0 * u * t * t * p2[k] + t.powi(3) * a1[k]
    })
}

/// Beam: `segments` quads along the Bezier from A0 to A1, with width from Width0 to Width1.
/// 🟡 The side of the quad is perpendicular to the tangent and to the camera direction (FaceCamera from the database).
/// 🟡 Color and transparency are those of the midpoint of each quad.
fn draw_beam(q: &mut Frame, cam: &Camera, sim: &Sim, f: &BeamDraw, textures: &HashMap<String, Image>) {
    let (a0, a1) = (sim.position(&f.att0), sim.position(&f.att1));
    let (x0, x1) = (sim.axis_x(&f.att0), sim.axis_x(&f.att1));
    let n = f.segments;
    let points: Vec<V3> = (0..=n).map(|i| bezier(a0, a1, x0, x1, f.curve, i as f64 / n as f64)).collect();
    // Length accumulated along the curve, for the UV of Wrap and Static.
    let mut accumulated = vec![0.0; n + 1];
    for i in 0..n {
        accumulated[i + 1] = accumulated[i] + len(sub(points[i + 1], points[i]));
    }
    let tex_len = f.texture_length.max(1e-9);
    // u along the length; Stretch maps t (0..1) to TextureLength. TextureSpeed is in cycles/s.
    let offset = f.texture_speed * sim.now();
    let u_at = |i: usize| -> f64 {
        let base = if f.mode == "Stretch" { i as f64 / n as f64 * tex_len } else { accumulated[i] / tex_len };
        base + offset
    };

    // Without texture, opaque white (solid line in the ribbon color). With texture, u and v repeat, like the particle atlas.
    let img = f.texture.as_ref().and_then(|k| textures.get(k));
    let texel = |u: f64, v: f64| -> [f32; 4] {
        match img {
            Some(im) => {
                let x = ((u.rem_euclid(1.0) * im.w as f64) as u32).min(im.w - 1);
                let y = ((v.rem_euclid(1.0) * im.h as f64) as u32).min(im.h - 1);
                im.px(x, y).map(|c| c as f32 / 255.0)
            }
            None => [1.0; 4],
        }
    };

    for i in 0..n {
        let (p, s) = (points[i], points[i + 1]);
        let tang = sub(s, p);
        let side = |point: V3| perp(tang, sub(cam.pos, point));
        let (lp, ls) = (side(p), side(s));
        let width_at = |k: usize| f.width[0] + (f.width[1] - f.width[0]) * k as f64 / n as f64;
        let (wp, ws) = (width_at(i) / 2.0, width_at(i + 1) / 2.0);
        let corners = [sub(p, scale(lp, wp)), add(p, scale(lp, wp)), add(s, scale(ls, ws)), sub(s, scale(ls, ws))];
        let (ua, ub) = (u_at(i), u_at(i + 1));
        let uv = [[ua, 0.0], [ua, 1.0], [ub, 1.0], [ub, 0.0]];
        let tm = (i as f64 + 0.5) / n as f64;
        let (color, emission) = mix_light(f.light_emission, f.brightness, sim::eval_color(&f.color, tm));
        let opacity = (1.0 - sim::eval_seq(&f.transparency, &[], tm)).clamp(0.0, 1.0) as f32;
        render::textured_quad(q, cam, corners, uv, &texel, color, opacity, emission);
    }
}

/// Trail 🟡: one quad per pair of consecutive points. Each point is the ribbon between A0 and A1,
/// centered on the middle, with width |A1 - A0| * WidthScale (by age / Lifetime).
fn draw_trail(q: &mut Frame, cam: &Camera, r: &TrailMark) {
    let life = r.life.max(1e-9);
    let t_of = |p: &Point| (p.age / life).clamp(0.0, 1.0);
    let edge = |p: &Point| -> (V3, V3) {
        let mid = scale(add(p.a0, p.a1), 0.5);
        let half = scale(sub(p.a1, p.a0), sim::eval_seq(&r.width_scale, &[], t_of(p)) * 0.5);
        (sub(mid, half), add(mid, half))
    };
    for pair in r.points.windows(2) {
        let (p, s) = (&pair[0], &pair[1]);
        let (lp, rp) = edge(p);
        let (ls, rs) = edge(s);
        let tm = (t_of(p) + t_of(s)) / 2.0;
        let color = sim::eval_color(&r.color, tm);
        let opacity = (1.0 - sim::eval_seq(&r.transparency, &[], tm)).clamp(0.0, 1.0) as f32;
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        render::textured_quad(q, cam, [lp, rp, rs, ls], uv, &|_, _| [1.0; 4], color, opacity, 0.0);
    }
}

/// Draws the particles back to front (greatest depth first).
fn particles(q: &mut Frame, cam: &Camera, sim: &Sim, textures: &HashMap<String, Image>, dirs: &HashMap<String, V3>) {
    let (front, _, _) = axes(cam);
    let depth = |p: &Particle| dot(sub(p.pos, cam.pos), front);
    let mut live: Vec<&Particle> = sim.alive().iter().collect();
    live.sort_by(|a, b| depth(b).total_cmp(&depth(a)));
    for p in live {
        let dir = dirs.get(&p.emitter).copied().expect("particle emitter");
        draw_particle(q, cam, sim.emitter(&p.emitter), p, textures, dir);
    }
}

fn draw_particle(
    q: &mut Frame,
    cam: &Camera,
    em: &Emitter,
    p: &Particle,
    textures: &HashMap<String, Image>,
    base_dir: V3,
) {
    let t = (p.age / p.life).clamp(0.0, 1.0);
    let size = sim::eval_seq(&em.size, &p.env_size, t);
    let opacity = (1.0 - sim::eval_seq(&em.transparency, &p.env_transparency, t)).clamp(0.0, 1.0) as f32;
    let (color, emission) = mix_light(em.light_emission, em.brightness, sim::eval_color(&em.color, t));
    // 🟡 Squash over life, with envelope like Size. s > 0 narrows the width (×(1 - s)) and stretches the height
    // (×(1 + 0.25 s)); s < 0 does the opposite (width ×(1 + 0.25|s|), height ×(1 - |s|)). Measured: s = 0.5 gave
    // width 0.44× and height 1.12×. s is limited to -1..1 so the height does not invert.
    let s = sim::eval_seq(&em.squash, &p.env_squash, t).clamp(-1.0, 1.0);
    let (fw, fh) = if s >= 0.0 { (1.0 - s, 1.0 + 0.25 * s) } else { (1.0 + 0.25 * -s, 1.0 + s) };

    // Flipbook: grid (c, l), n frames. OneShot stops at t; Loop repeats at the minimum rate.
    let (c, l) = (em.grid.0.max(1), em.grid.1.max(1));
    let n = c * l;
    let frame_idx = if em.flip_mode == "OneShot" {
        ((t * n as f64).floor() as u32).min(n - 1)
    } else {
        ((p.age * em.flip_fps.0).floor() as i64).rem_euclid(n as i64) as u32
    };
    let (du, dv) = (1.0 / c as f64, 1.0 / l as f64);
    let (u0, v0) = ((frame_idx % c) as f64 * du, (frame_idx / c) as f64 * dv);
    // Corner order: bottom-left, bottom-right, top-right, top-left.
    let uv = [[u0, v0 + dv], [u0 + du, v0 + dv], [u0 + du, v0], [u0, v0]];

    // Texture of the emitter (whole atlas), RGBA; without it, a soft white circle inside the cell.
    let img = em.texture.as_ref().and_then(|k| textures.get(k));
    let texel = |u: f64, v: f64| -> [f32; 4] {
        match img {
            Some(im) => {
                let x = ((u * im.w as f64).floor().max(0.0) as u32).min(im.w - 1);
                let y = ((v * im.h as f64).floor().max(0.0) as u32).min(im.h - 1);
                im.px(x, y).map(|c| c as f32 / 255.0)
            }
            None => {
                let d = ((u * c as f64).fract() - 0.5).hypot((v * l as f64).fract() - 0.5);
                [1.0, 1.0, 1.0, (1.0 - 2.0 * d).clamp(0.0, 1.0) as f32]
            }
        }
    };

    // Orientation. When still, the velocity falls back to the base emission direction (EmissionDirection).
    let to_cam = norm(sub(cam.pos, p.pos));
    let center = add(p.pos, scale(to_cam, em.zoffset));
    let speed = len(p.vel);
    let vel_dir = if speed > 1e-9 { scale(p.vel, 1.0 / speed) } else { base_dir };
    // 🟢 measured: side = 2·Size (Size 4 measured 8 studs on a side).
    let mid = size;
    let rot = (p.rot0 + p.rotvel * p.age).to_radians();
    let (_, right, up) = axes(cam);
    // The squash acts on the half-sides before rotation: e1 is always the width, e2 the height.
    let (hw, hh) = (mid * fw, mid * fh);
    let corners = match em.orientation.as_str() {
        "VelocityPerpendicular" => {
            let e1 = perp(vel_dir, [1.0, 0.0, 0.0]);
            quad(center, e1, cross(vel_dir, e1), (hw, hh), rot)
        }
        // Side facing the camera; the length goes along the velocity (factor 2, 🟡).
        "VelocityParallel" => quad(center, perp(vel_dir, to_cam), vel_dir, (hw, 2.0 * hh), 0.0),
        "FacingCameraWorldUp" => quad(center, right, [0.0, 1.0, 0.0], (hw, hh), 0.0),
        _ => quad(center, right, up, (hw, hh), rot), // FacingCamera
    };

    render::textured_quad(q, cam, corners, uv, &texel, color, opacity, emission);
}

/// Brightness multiplies the color in linear space, with any LightEmission, clipped at 1
/// (🟢 measured: gray 0.5 with Brightness 3 and LightEmission 0 measured 207/255 in Studio).
/// The weight of the additive mix is the emission itself, clipped at 1 from above. 🟡 Negative emission
/// passes without clipping and darkens in `textured_quad`.
fn mix_light(emission: f64, brightness: f64, color: [f32; 3]) -> ([f32; 3], f32) {
    let b = brightness.max(0.0) as f32;
    let color = color.map(|c| srgb(linear(c) * b).min(1.0));
    (color, emission.min(1.0) as f32)
}

/// sRGB → linear, IEC 61966-2-1 formula.
fn linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Linear → sRGB, IEC 61966-2-1 formula (inverse of `linear`).
fn srgb(l: f32) -> f32 {
    if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }
}

/// Quad centered at `c` with half-sides (hw, hh) along e1 and e2, rotated by `angle` (rad) in the plane.
fn quad(c: V3, e1: V3, e2: V3, (hw, hh): (f64, f64), angle: f64) -> [V3; 4] {
    let (s, co) = angle.sin_cos();
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| {
        let (x, y) = (x * hw, y * hh);
        let (a, b) = (x * co - y * s, x * s + y * co);
        add(c, add(scale(e1, a), scale(e2, b)))
    })
}

/// Unit vector perpendicular to `a`, from the cross product with `b`. If `b` is parallel, tries other axes.
fn perp(a: V3, b: V3) -> V3 {
    for r in [b, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]] {
        let c = cross(a, r);
        if len(c) > 1e-9 {
            return norm(c);
        }
    }
    [0.0; 3]
}

/// Pixels whose color changed by more than 0.08 (sum of channels) relative to the base scene.
fn mask(base: &Frame, q: &Frame) -> Vec<bool> {
    base.color
        .iter()
        .zip(&q.color)
        .map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f32>() > 0.08)
        .collect()
}

/// Reduced frames (nearest neighbor, scaled by `factor`) in a grid, with 2 px black separation.
pub fn sheet(s: &PreviewOutput, columns: u32, factor: f64) -> Image {
    let (w0, h0) = s.frames.first().map_or((0, 0), |q| (q.w, q.h));
    let cell_w = ((w0 as f64 * factor).round() as u32).max(1);
    let cell_h = ((h0 as f64 * factor).round() as u32).max(1);
    let columns = columns.max(1);
    let rows = (s.frames.len() as u32).div_ceil(columns).max(1);
    let (w, h) = (columns * cell_w + (columns - 1) * 2, rows * cell_h + (rows - 1) * 2);
    let mut out = Image { w, h, rgba: [0, 0, 0, 255].repeat((w * h) as usize) };
    for (i, q) in s.frames.iter().enumerate() {
        let i = i as u32;
        let (x0, y0) = ((i % columns) * (cell_w + 2), (i / columns) * (cell_h + 2));
        for y in 0..cell_h {
            for x in 0..cell_w {
                let sx = (((x as f64 + 0.5) * w0 as f64 / cell_w as f64) as u32).min(w0 - 1);
                let sy = (((y as f64 + 0.5) * h0 as f64 / cell_h as f64) as u32).min(h0 - 1);
                out.put(x0 + x, y0 + y, q.px(sx, sy));
            }
        }
    }
    out
}

/// Writes an animated GIF in loop, with a palette per frame. Delay = 100/fps centiseconds.
pub fn gif(s: &PreviewOutput, path: &Path, fps: f64) -> Result<(), String> {
    if s.frames.is_empty() {
        return Err("no frames for the GIF".into());
    }
    if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    }
    let file = std::fs::File::create(path).map_err(|e| format!("could not create {}: {e}", path.display()))?;
    let (w, h) = (s.frames[0].w as u16, s.frames[0].h as u16);
    let mut enc = ::gif::Encoder::new(file, w, h, &[]).map_err(|e| e.to_string())?;
    enc.set_repeat(::gif::Repeat::Infinite).map_err(|e| e.to_string())?;
    for q in &s.frames {
        let mut rgba = q.rgba.clone();
        let mut frame = ::gif::Frame::from_rgba_speed(w, h, &mut rgba, 10);
        frame.delay = (100.0 / fps).round() as u16;
        enc.write_frame(&frame).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Fingerprint of the preview, with the same metrics as the reference module. The effect is the pixel
/// that differs from the base scene (`s.base`) by more than 24/255 in some channel.
pub fn measure(s: &PreviewOutput, fps: f64) -> Vec<reference::RefFrame> {
    let (w, h) = (s.base.w as usize, s.base.h as usize);
    let base = rgb_of(&s.base);
    s.frames
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let rgb = rgb_of(q);
            let m: Vec<bool> = base
                .chunks_exact(3)
                .zip(rgb.chunks_exact(3))
                .map(|(a, b)| (0..3).any(|k| (a[k] as i16 - b[k] as i16).abs() > EFFECT_THRESHOLD))
                .collect();
            reference::ref_frame(&rgb, &m, w, h, i as f64 / fps)
        })
        .collect()
}

/// RGB of an RGBA image (no alpha).
fn rgb_of(img: &Image) -> Vec<u8> {
    img.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect()
}

/// One-line summary: peak coverage, when it occurs and how much is left in the last frame.
pub fn numbers(s: &PreviewOutput) -> String {
    if s.coverage.is_empty() {
        return "no frames".into();
    }
    let (i, peak) = s
        .coverage
        .iter()
        .copied()
        .enumerate()
        .fold((0, f64::MIN), |acc, (i, c)| if c > acc.1 { (i, c) } else { acc });
    let t = s.times[i];
    let dt = if s.times.len() > 1 { s.times[1] - s.times[0] } else { 0.0 };
    let dur = s.times.len() as f64 * dt;
    let mark = if t <= 0.25 * dur && peak > 0.005 { ", 1st quarter ✓" } else { ", outside the 1st quarter" };
    let end = s.coverage[s.coverage.len() - 1];
    format!("peak {:.0}% of screen (t={t:.2} s{mark}) · remaining at end {:.1}%", peak * 100.0, end * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLASH: &str = include_str!("../examples/slash.glint");

    fn slash_output() -> PreviewOutput {
        let e = crate::format::parse(SLASH).expect("slash.glint parses");
        simulate(&e, &HashMap::new(), 0.6, 30.0, 160, 90, Framing::default())
    }

    #[test]
    fn simulates_18_frames_with_coverage() {
        let s = slash_output();
        assert_eq!(s.frames.len(), 18);
        assert_eq!(s.times.len(), 18);
        assert_eq!(s.coverage.len(), 18);
        let max = s.coverage.iter().copied().fold(0.0, f64::max);
        assert!(max > 0.0);
        assert!(s.coverage[17] < max, "last {} max {max}", s.coverage[17]);
    }

    #[test]
    fn sheet_six_columns_with_gap() {
        let f = sheet(&slash_output(), 6, 1.0);
        assert_eq!(f.w, 6 * 160 + 5 * 2);
    }

    #[test]
    fn gif_writes_header() {
        let dir = std::env::temp_dir().join(format!("glint-preview-{}", std::process::id()));
        let path = dir.join("slash.gif");
        gif(&slash_output(), &path, 30.0).expect("writes");
        let bytes = std::fs::read(&path).expect("exists");
        assert!(bytes.starts_with(b"GIF8"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn numbers_have_peak() {
        assert!(numbers(&slash_output()).contains("peak"));
    }

    const BEAM: &str = "effect t\nAttachment a on root at (0, 1.5, -3)\nAttachment b on root at (0, 1.5, -8)\nBeam f in a { Attachment0 = a, Attachment1 = b }\n";

    fn max_coverage(src: &str) -> f64 {
        let e = crate::format::parse(src).expect("parses");
        simulate(&e, &HashMap::new(), 0.1, 30.0, 160, 90, Framing::default()).coverage.iter().copied().fold(0.0, f64::max)
    }

    #[test]
    fn beam_appears_and_disappears_with_enabled_false() {
        assert!(max_coverage(BEAM) > 0.0);
        let disabled = format!("{BEAM}timeline {{\n0.00 set f.Enabled = false\n}}\n");
        assert_eq!(max_coverage(&disabled), 0.0);
    }

    fn frames(src: &str) -> PreviewOutput {
        simulate(&crate::format::parse(src).expect("parses"), &HashMap::new(), 0.1, 30.0, 160, 90, Framing::default())
    }

    fn equal_pixels(s: &PreviewOutput, color: [u8; 4]) -> usize {
        s.frames[0].rgba.chunks(4).filter(|p| *p == color).count()
    }

    #[test]
    fn neon_sphere_part_appears() {
        let s = frames("effect t\nPart p on root at (0, 5, -4) { Size = (2, 2, 2), Material = Neon, Color = #00FF00 }\nSpecialMesh m in p { MeshType = Sphere }\n");
        // Neon is a flat color: pure green must show without shadow.
        assert!(equal_pixels(&s, [0, 255, 0, 255]) > 0);
    }

    #[test]
    fn emitter_red_texture_comes_out_red() {
        let src = "effect t\nAttachment a on root at (0, 1.5, -3)\nParticleEmitter p in a { Texture = \"red\", Rate = 50, Lifetime = 1, Color = #FFFFFF, Size = 2 }\n";
        let mut textures = HashMap::new();
        textures.insert("red".to_string(), Image { w: 8, h: 8, rgba: [255, 0, 0, 255].repeat(64) });
        let s = simulate(&crate::format::parse(src).expect("parses"), &textures, 0.3, 30.0, 160, 90, Framing::default());
        let red = s.frames.iter().flat_map(|q| q.rgba.chunks(4)).any(|p| p[0] > 127 && p[1] < 51);
        assert!(red, "no red pixel in the preview");
    }

    #[test]
    fn highlight_changes_target_color() {
        let without = frames("effect t\nAttachment a on root\n");
        let with = frames("effect t\nHighlight h on target { FillColor = #00FF00, FillTransparency = 0 }\n");
        assert_eq!(equal_pixels(&without, [0, 255, 0, 255]), 0);
        assert!(equal_pixels(&with, [0, 255, 0, 255]) > 0, "target did not turn green");
    }

    #[test]
    fn color_correction_saturation_minus_one_leaves_gray() {
        let s = frames("effect t\nColorCorrectionEffect color on camera { Saturation = -1 }\n");
        for q in &s.frames {
            for p in q.rgba.chunks(4) {
                assert!(p[0] == p[1] && p[1] == p[2], "colored pixel {p:?}");
            }
        }
        // Without the effect, the scene has color (the target is reddish).
        let colored = frames("effect t\nAttachment a on root\n");
        assert!(colored.frames[0].rgba.chunks(4).any(|p| p[0] != p[1]));
    }

    fn warnings(src: &str) -> Vec<&'static str> {
        let e = crate::format::parse(src).expect("parses");
        not_simulated(&e, &mesh_shapes(&e))
    }

    #[test]
    fn decal_and_filemesh_warn_they_are_not_simulated() {
        let decal = warnings("effect t\nPart p on root\nDecal d in p { Transparency = 0.5 }\n");
        assert_eq!(decal, ["🔴 Decal not simulated in the preview"]);
        let file = warnings("effect t\nPart p on root\nSpecialMesh m in p { MeshType = FileMesh }\n");
        assert_eq!(file, ["🔴 FileMesh not simulated in the preview (drawn as a box)"]);
        // Loose FileMesh (outside a Part) is not drawn as a Part, so it does not warn.
        assert!(warnings("effect t\nAttachment a on root\nSpecialMesh m in a { MeshType = FileMesh }\n").is_empty());
        // Sphere and box are simulated: no warning.
        assert!(warnings("effect t\nPart p on root\nSpecialMesh m in p { MeshType = Sphere }\n").is_empty());
    }

    #[test]
    fn still_part_does_not_count_as_coverage() {
        // Without ribbons or particles, coverage is zero in every frame, even with the Part on screen.
        let s = frames("effect t\nPart p on root at (0, 5, -4) { Size = (2, 2, 2), Material = Neon, Color = #00FF00 }\n");
        assert!(s.frames[0].rgba.chunks(4).any(|p| p == [0, 255, 0, 255]), "Part did not appear");
        assert!(s.coverage.iter().all(|c| *c == 0.0), "coverage {:?}", s.coverage);
    }

    const RING_BG: [f32; 3] = [0.2; 3];

    /// Draws the Parts and MeshParts of `src` on a 200 px frame, camera at the origin looking down -Z.
    fn draw(src: &str) -> Frame {
        let e = crate::format::parse(src).expect("parses");
        let sim = Sim::new(&e);
        let cam = Camera { pos: [0.0; 3], target: [0.0, 0.0, -1.0], fov_y: 70.0, w: 200, h: 200 };
        let mut q = Frame::new(200, 200, RING_BG);
        parts(&mut q, &cam, &sim, &mesh_shapes(&e));
        q
    }

    /// A red ring of Size (20, 2, 20), turned upright to face the camera at the origin, 30 studs away.
    fn ring_frame(transparency: &str) -> Frame {
        draw(&format!(
            "effect x\nmesh ring1 = ring()\nMeshPart w on root at (0, 0, -30) {{ Mesh = ring1, Size = (20, 2, 20), Orientation = (90, 0, 0), Color = #FF0000, {transparency} }}"
        ))
    }

    /// Distance from the centre of the 200 px frame.
    fn dist(i: usize) -> f64 {
        ((i % 200) as f64 - 100.0).hypot((i / 200) as f64 - 100.0)
    }

    /// First pixel of the ring band (about 44 to 51 px from the centre at 30 studs) that the ring painted.
    fn ring_pixel(q: &Frame) -> usize {
        (0..q.color.len()).find(|&i| (40.0..55.0).contains(&dist(i)) && q.color[i] != RING_BG).expect("ring pixel")
    }

    #[test]
    fn ring_mesh_is_drawn_on_the_ring_and_leaves_the_hole_empty() {
        let q = ring_frame("Transparency = 0");
        let on_ring = (0..q.color.len()).filter(|&i| (40.0..55.0).contains(&dist(i)) && q.color[i] != RING_BG).count();
        assert!(on_ring > 100, "ring pixels: {on_ring}");
        assert!((0..q.color.len()).all(|i| dist(i) >= 38.0 || q.color[i] == RING_BG), "something drawn in the hole");
        assert_eq!(q.color[100 * 200 + 100], RING_BG);
    }

    #[test]
    fn mesh_with_transparency_one_draws_nothing() {
        let q = ring_frame("Transparency = 1");
        assert!(q.color.iter().all(|c| *c == RING_BG));
    }

    #[test]
    fn translucent_part_in_front_of_opaque_mesh_part_shows_through() {
        // Same order as the sim: the opaque ring is drawn first, then the translucent green Part over it.
        let ring = "mesh ring1 = ring()\nMeshPart w on root at (0, 0, -30) { Mesh = ring1, Size = (20, 2, 20), Orientation = (90, 0, 0), Color = #FF0000, Transparency = 0 }";
        let alone = draw(&format!("effect x\n{ring}\n"));
        let with_part = draw(&format!("effect x\n{ring}\nPart p on root at (0, 0, -20) {{ Size = (60, 60, 1), Color = #00FF00, Transparency = 0.5 }}\n"));
        let i = ring_pixel(&alone);
        assert!(with_part.color[i][1] > alone.color[i][1] + 0.2, "green Part missing: {:?} vs {:?}", with_part.color[i], alone.color[i]);
    }

    #[test]
    fn translucent_mesh_part_behind_translucent_part_is_under_it() {
        // Both translucent: the MeshPart (red, farther) goes first, the green Part goes over it, so green wins.
        let q = draw("effect x\nmesh ring1 = ring()\nMeshPart w on root at (0, 0, -30) { Mesh = ring1, Size = (20, 2, 20), Orientation = (90, 0, 0), Color = #FF0000, Transparency = 0.5 }\nPart p on root at (0, 0, -20) { Size = (60, 60, 1), Color = #00FF00, Transparency = 0.5 }\n");
        let i = ring_pixel(&q);
        assert!(q.color[i][1] > q.color[i][0], "red mesh over the green Part: {:?}", q.color[i]);
    }

    #[test]
    fn mesh_part_without_a_built_mesh_warns() {
        assert!(warnings("effect t\nmesh ring1 = ring()\nMeshPart w on root { Mesh = ring1 }").is_empty());
        let want = ["🔴 MeshPart without a built mesh is not drawn in the preview"];
        assert_eq!(warnings("effect t\nMeshPart w on root"), want);
        assert_eq!(warnings("effect t\nMeshPart w on root { Mesh = nope }"), want);
    }

    #[test]
    fn bezier_with_zero_curve_is_straight() {
        let (a0, a1) = ([0.0, 1.5, -3.0], [0.0, 1.5, -8.0]);
        let x = [1.0, 0.0, 0.0];
        for i in 0..=10 {
            let p = bezier(a0, a1, x, x, [0.0, 0.0], i as f64 / 10.0);
            assert!(len(cross(sub(p, a0), sub(a1, a0))) < 1e-9, "off the line at t={i}/10: {p:?}");
        }
        // With curve, the point at t = 0.25 leaves the line (P1 pushes toward +X and P2 toward -X).
        let p = bezier(a0, a1, x, x, [2.0, 2.0], 0.25);
        assert!(len(cross(sub(p, a0), sub(a1, a0))) > 1.0, "curve is straight at {p:?}");
    }

    #[test]
    fn bezier_follows_rotated_x_axis() {
        // With X rotated to +Y, P1 and P2 point up: the curve passes above the line (y > 0).
        let (a0, a1) = ([0.0; 3], [0.0, 0.0, -5.0]);
        let y = [0.0, 1.0, 0.0];
        let p = bezier(a0, a1, y, y, [2.0, 2.0], 0.25);
        assert!(p[1] > 0.5, "did not follow the rotated axis: {p:?}");
    }

    #[test]
    fn brightness_multiplies_in_linear_without_emission() {
        let (color, weight) = mix_light(0.0, 3.0, [0.5; 3]);
        for c in color {
            assert!((c - 0.83).abs() <= 0.01, "channel {c}");
        }
        assert_eq!(weight, 0.0);
        // Brightness 1 does not change the color, with or without emission.
        for emission in [0.0, 1.0] {
            let (color, _) = mix_light(emission, 1.0, [0.2, 0.5, 0.9]);
            for (c, o) in color.iter().zip([0.2, 0.5, 0.9]) {
                assert!((c - o).abs() < 1e-4, "{c} != {o}");
            }
        }
    }

    /// Frame with the most pixels of the given color (the particle does not exist yet in frame 0).
    fn peak_frame(s: &PreviewOutput, color: [u8; 4]) -> &Image {
        s.frames.iter().max_by_key(|q| q.rgba.chunks(4).filter(|p| *p == color).count()).expect("no frames")
    }

    /// Width and height, in pixels, of the box that wraps the pixels of the given color in the peak frame.
    fn box_of_color(s: &PreviewOutput, color: [u8; 4]) -> (u32, u32) {
        let im = peak_frame(s, color);
        let pts: Vec<(u32, u32)> = im.rgba.chunks(4).enumerate().filter(|(_, p)| *p == color).map(|(i, _)| (i as u32 % im.w, i as u32 / im.w)).collect();
        let x0 = pts.iter().map(|p| p.0).min().expect("color missing");
        let x1 = pts.iter().map(|p| p.0).max().expect("color missing");
        let y0 = pts.iter().map(|p| p.1).min().expect("color missing");
        let y1 = pts.iter().map(|p| p.1).max().expect("color missing");
        (x1 - x0 + 1, y1 - y0 + 1)
    }

    /// An emitter of still particles (Speed 0) with a full red texture, Size 2 and the given Squash.
    fn emitter_output_with_squash(squash: &str) -> (PreviewOutput, u32, u32) {
        let extra = if squash.is_empty() { String::new() } else { format!(", Squash = {squash}") };
        // In front of the figure (which is at the origin), so occlusion does not cut the box.
        let src = format!("effect t\nAttachment a on root at (0, 1.5, 3)\nParticleEmitter p in a {{ Texture = \"red\", Rate = 50, Lifetime = 1, Speed = 0, Color = #FFFFFF, Size = 2{extra} }}\n");
        let mut textures = HashMap::new();
        textures.insert("red".to_string(), Image { w: 8, h: 8, rgba: [255, 0, 0, 255].repeat(64) });
        let s = simulate(&crate::format::parse(&src).expect("parses"), &textures, 0.1, 30.0, 160, 90, Framing::default());
        let (w, h) = box_of_color(&s, [255, 0, 0, 255]);
        (s, w, h)
    }

    #[test]
    fn positive_squash_narrows_particle() {
        let (_, w, h) = emitter_output_with_squash("0.5");
        assert!((w as f64 / h as f64) < 0.7, "box {w}x{h}");
    }

    #[test]
    fn no_squash_particle_is_square_and_full() {
        let (s, w, h) = emitter_output_with_squash("");
        let ratio = w as f64 / h as f64;
        assert!((0.8..=1.25).contains(&ratio), "box {w}x{h}");
        let full = peak_frame(&s, [255, 0, 0, 255]).rgba.chunks(4).filter(|p| *p == [255, 0, 0, 255]).count() as u32;
        assert_eq!(full, w * h, "square texture not full at {w}x{h}");
    }

    /// Average luminance of the base scene (no effect), from 0 to 1.
    fn base_luminance(framing: Framing) -> f64 {
        let s = simulate(&crate::format::parse("effect t\n").expect("parses"), &HashMap::new(), 0.1, 30.0, 160, 90, framing);
        let sum: f64 = s.base.rgba.chunks(4).map(|p| 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64).sum();
        sum / (s.base.rgba.len() / 4) as f64 / 255.0
    }

    #[test]
    fn dark_background_is_dark_and_light_is_light() {
        let dark = base_luminance(Framing { dark: true, ..Framing::default() });
        let light = base_luminance(Framing::default());
        assert!(dark < 0.15, "dark {dark}");
        assert!(light > 0.3, "light {light}");
    }

    #[test]
    fn different_camera_changes_base_scene() {
        let default = simulate(&crate::format::parse("effect t\n").expect("parses"), &HashMap::new(), 0.1, 30.0, 160, 90, Framing::default());
        let other = Framing { pos: [0.0, 3.0, 8.0], target: [0.0, 1.5, -3.0], fov_y: 60.0, ..Framing::default() };
        let s = simulate(&crate::format::parse("effect t\n").expect("parses"), &HashMap::new(), 0.1, 30.0, 160, 90, other);
        assert_ne!(default.base.rgba, s.base.rgba);
    }
}
