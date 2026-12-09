//! Mesh shapes for the solid effect (F08): ring, blade, cone, sphere, spiral.
//! Units are studs (1 m = 1 stud). Centred on the origin, main plane XZ, Y up.
//! UV: u runs along the length of the shape, v across its width or thickness.
//! Triangles face outward; open shapes (blade, cone, spiral) get both faces because MeshPart draws one side.

// The upload and export tasks (C2, D1) will consume this API; until then it is only used in tests.
#![allow(dead_code)]

use std::f64::consts::PI;

use sculta_core::math::Vec3;
use sculta_core::mesh::PolyMesh;

#[derive(Default)]
pub struct Mesh {
    pub pos: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub tris: Vec<[u32; 3]>,
}

const SHAPES: &str = "ring, blade, cone, sphere, spiral";

/// Parameter name, default, and whether it must be a whole number of at least 3.
type Param = (&'static str, f64, bool);

const RING: &[Param] = &[
    ("radius", 1.0, false),
    ("thickness", 0.15, false),
    ("segments", 48.0, true),
    ("sides", 8.0, true),
];
const BLADE: &[Param] = &[
    ("radius", 1.0, false),
    ("width", 0.3, false),
    ("arc", 180.0, false),
    ("segments", 32.0, true),
];
const CONE: &[Param] = &[
    ("radius", 1.0, false),
    ("top", 0.3, false),
    ("height", 1.0, false),
    ("segments", 32.0, true),
];
const SPHERE: &[Param] = &[
    ("radius", 1.0, false),
    ("segments", 24.0, true),
    ("rings", 12.0, true),
];
const SPIRAL: &[Param] = &[
    ("radius", 1.0, false),
    ("height", 2.0, false),
    ("turns", 2.0, false),
    ("width", 0.3, false),
    ("segments", 64.0, true),
];

/// Largest count allowed for whole-number parameters (segments, sides, rings).
const MAX_STEPS: f64 = 1024.0;
/// Largest number of turns allowed for a spiral.
const MAX_TURNS: f64 = 100.0;
/// Largest triangle count a single shape may produce, checked before anything is allocated.
const MAX_TRIANGLES: f64 = 200_000.0;

/// Builds the named shape. Omitted parameters take their defaults.
pub fn shape(name: &str, params: &[(String, f64)]) -> Result<Mesh, String> {
    match name {
        "ring" => {
            let p = values(name, params, RING)?;
            budget(name, 2.0 * p[2] * p[3])?;
            Ok(ring(p[0], p[1], p[2] as usize, p[3] as usize))
        }
        "blade" => {
            let p = values(name, params, BLADE)?;
            budget(name, 4.0 * p[3])?;
            Ok(blade(p[0], p[1], p[2], p[3] as usize))
        }
        "cone" => {
            let p = values(name, params, CONE)?;
            budget(name, 4.0 * p[3])?;
            Ok(cone(p[0], p[1], p[2], p[3] as usize))
        }
        "sphere" => {
            let p = values(name, params, SPHERE)?;
            budget(name, 2.0 * p[1] * p[2])?;
            Ok(sphere(p[0], p[1] as usize, p[2] as usize))
        }
        "spiral" => {
            let p = values(name, params, SPIRAL)?;
            budget(name, 4.0 * p[4])?;
            Ok(spiral(p[0], p[1], p[2], p[3], p[4] as usize))
        }
        _ => Err(format!("unknown shape '{name}'; shapes: {SHAPES}")),
    }
}

/// Refuses a shape whose triangle count would exceed `MAX_TRIANGLES`.
fn budget(shape: &str, triangles: f64) -> Result<(), String> {
    if triangles > MAX_TRIANGLES {
        Err(format!(
            "{shape} would have {triangles} triangles; the limit is {MAX_TRIANGLES}"
        ))
    } else {
        Ok(())
    }
}

/// Checks the given parameters against `spec` and fills the omitted ones with their defaults.
fn values(shape: &str, given: &[(String, f64)], spec: &[Param]) -> Result<Vec<f64>, String> {
    let accepted: Vec<&str> = spec.iter().map(|p| p.0).collect();
    if let Some((name, _)) = given.iter().find(|(n, _)| !accepted.contains(&n.as_str())) {
        return Err(format!(
            "unknown parameter '{name}' for {shape}; accepted: {}",
            accepted.join(", ")
        ));
    }
    spec.iter()
        .map(|&(name, default, whole)| {
            let v = given.iter().find(|(n, _)| n == name).map_or(default, |(_, v)| *v);
            if !v.is_finite() || v <= 0.0 {
                Err(format!("{shape} parameter '{name}' must be a positive number, got {v}"))
            } else if whole && (v.fract() != 0.0 || v < 3.0) {
                Err(format!("{shape} parameter '{name}' must be a whole number of at least 3, got {v}"))
            } else if whole && v > MAX_STEPS {
                Err(format!("{shape} parameter '{name}' must be at most {MAX_STEPS}, got {v}"))
            } else if name == "turns" && v > MAX_TURNS {
                Err(format!("{shape} parameter '{name}' must be at most {MAX_TURNS}, got {v}"))
            } else {
                Ok(v)
            }
        })
        .collect()
}

/// Torus in the XZ plane. `thickness` is the full width of the tube.
fn ring(radius: f64, thickness: f64, segments: usize, sides: usize) -> Mesh {
    let r = thickness / 2.0;
    let mut m = Mesh::default();
    for i in 0..=segments {
        let u = i as f64 / segments as f64;
        let th = 2.0 * PI * u;
        for j in 0..=sides {
            let v = j as f64 / sides as f64;
            let ph = 2.0 * PI * v;
            let d = radius + r * ph.cos();
            m.pos.push(p(d * th.cos(), r * ph.sin(), d * th.sin()));
            m.uv.push(uv(u, v));
        }
    }
    m.tris = grid(segments, sides);
    m
}

/// Flat curved band in the XZ plane, from -arc/2 to +arc/2 degrees. Its radial width is
/// `width * sin(pi * s)`, so it tapers to nothing at both ends.
fn blade(radius: f64, width: f64, arc: f64, segments: usize) -> Mesh {
    let arc = arc.to_radians();
    let mut m = Mesh::default();
    for i in 0..=segments {
        let s = i as f64 / segments as f64;
        let w = width * (PI * s).sin();
        station(&mut m, s, radius, w, -arc / 2.0 + arc * s, 0.0);
    }
    m.tris = both_sides(strip(segments));
    m
}

/// Open cone wall (shock wave): radius `radius` at y = 0, `radius * top` at y = `height`. No caps.
fn cone(radius: f64, top: f64, height: f64, segments: usize) -> Mesh {
    let mut m = Mesh::default();
    for i in 0..=segments {
        let u = i as f64 / segments as f64;
        let th = 2.0 * PI * u;
        for j in 0..=1 {
            let v = j as f64;
            let rho = radius * (1.0 + (top - 1.0) * v);
            m.pos.push(p(rho * th.cos(), height * v, rho * th.sin()));
            m.uv.push(uv(u, v));
        }
    }
    m.tris = both_sides(grid(segments, 1));
    m
}

/// Sphere with poles on the Y axis. Pole rows give zero-area triangles.
fn sphere(radius: f64, segments: usize, rings: usize) -> Mesh {
    let mut m = Mesh::default();
    for i in 0..=segments {
        let u = i as f64 / segments as f64;
        let th = 2.0 * PI * u;
        for j in 0..=rings {
            let v = j as f64 / rings as f64;
            let ph = PI * v;
            let rs = radius * ph.sin();
            m.pos.push(p(rs * th.cos(), radius * ph.cos(), rs * th.sin()));
            m.uv.push(uv(u, v));
        }
    }
    // The grid winding points inward for a sphere, so flip every triangle.
    m.tris = grid(segments, rings).into_iter().map(|[a, b, c]| [a, c, b]).collect();
    m
}

/// Flat ribbon wound as a helix around the Y axis, centred on y = 0.
/// Its radial width is `width`, and it makes `turns` full turns over `height`.
fn spiral(radius: f64, height: f64, turns: f64, width: f64, segments: usize) -> Mesh {
    let mut m = Mesh::default();
    for i in 0..=segments {
        let t = i as f64 / segments as f64;
        station(&mut m, t, radius, width, 2.0 * PI * turns * t, height * (t - 0.5));
    }
    m.tris = both_sides(strip(segments));
    m
}

/// Number of triangles in a mesh.
pub fn triangles(m: &Mesh) -> usize {
    m.tris.len()
}

/// Binary glTF (.glb) bytes with positions and TEXCOORD_0.
pub fn to_glb(m: &Mesh) -> Result<Vec<u8>, String> {
    let mut poly = PolyMesh::new();
    let ids: Vec<usize> = m
        .pos
        .iter()
        .map(|q| poly.add_vert(Vec3 { x: q[0] as f64, y: q[1] as f64, z: q[2] as f64 }))
        .collect();
    for t in &m.tris {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        let f = poly.add_face(vec![ids[a], ids[b], ids[c]], 0, None);
        poly.faces[f].uvs = vec![m.uv[a], m.uv[b], m.uv[c]];
    }
    // `false`: our shapes are already Y-up like glTF; `true` would map (x, y, z) to (x, z, -y).
    sculta_core::export::write_glb_bytes(&poly, false)
}

fn p(x: f64, y: f64, z: f64) -> [f32; 3] {
    [x as f32, y as f32, z as f32]
}

fn uv(u: f64, v: f64) -> [f32; 2] {
    [u as f32, v as f32]
}

/// Two vertices across a band at angle `a` and height `y`: inner at v = 0 and outer at v = 1.
fn station(m: &mut Mesh, u: f64, r: f64, w: f64, a: f64, y: f64) {
    let (c, s) = (a.cos(), a.sin());
    for (d, v) in [(-w / 2.0, 0.0), (w / 2.0, 1.0)] {
        m.pos.push(p((r + d) * c, y, (r + d) * s));
        m.uv.push(uv(u, v));
    }
}

/// Triangles over (nu + 1) x (nv + 1) vertices with index `i * (nv + 1) + j`.
/// The winding points outward for the ring and cone.
fn grid(nu: usize, nv: usize) -> Vec<[u32; 3]> {
    let idx = |i: usize, j: usize| (i * (nv + 1) + j) as u32;
    let mut t = Vec::with_capacity(nu * nv * 2);
    for i in 0..nu {
        for j in 0..nv {
            let (a, b, c, d) = (idx(i, j), idx(i + 1, j), idx(i + 1, j + 1), idx(i, j + 1));
            t.push([a, d, b]);
            t.push([d, c, b]);
        }
    }
    t
}

/// Triangles for a strip of `segments` steps, vertices 2k (inner) and 2k + 1 (outer).
fn strip(segments: usize) -> Vec<[u32; 3]> {
    let mut t = Vec::with_capacity(segments * 2);
    for k in 0..segments {
        let a = (2 * k) as u32;
        let (b, c, d) = (a + 1, a + 2, a + 3);
        t.push([a, b, d]);
        t.push([a, d, c]);
    }
    t
}

/// Adds each triangle again with its order reversed, so the surface is visible from both sides.
fn both_sides(mut tris: Vec<[u32; 3]>) -> Vec<[u32; 3]> {
    let back: Vec<[u32; 3]> = tris.iter().map(|&[a, b, c]| [c, b, a]).collect();
    tris.extend(back);
    tris
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn no_params() -> Vec<(String, f64)> {
        Vec::new()
    }

    fn all_shapes() -> Vec<Mesh> {
        ["ring", "blade", "cone", "sphere", "spiral"]
            .iter()
            .map(|n| shape(n, &no_params()).unwrap())
            .collect()
    }

    #[test]
    fn default_triangle_counts() {
        // ring: 2 * segments * sides; blade and cone: 4 * segments (both faces);
        // sphere: 2 * segments * rings; spiral: 4 * segments (both faces)
        let expected = [2 * 48 * 8, 4 * 32, 4 * 32, 2 * 24 * 12, 4 * 64];
        for (m, want) in all_shapes().iter().zip(expected) {
            assert_eq!(triangles(m), want);
        }
    }

    #[test]
    fn every_uv_is_in_unit_square() {
        for m in all_shapes() {
            assert_eq!(m.uv.len(), m.pos.len());
            for [u, v] in &m.uv {
                assert!((0.0..=1.0).contains(u) && (0.0..=1.0).contains(v), "uv {u},{v}");
            }
        }
    }

    #[test]
    fn blade_u_runs_along_the_arc() {
        // default arc is 180 degrees: -90 gives u = 0, +90 gives u = 1
        let m = shape("blade", &no_params()).unwrap();
        for (pos, uv) in m.pos.iter().zip(&m.uv) {
            let angle = (pos[2] as f64).atan2(pos[0] as f64).to_degrees();
            let want = (angle + 90.0) / 180.0;
            assert!((uv[0] as f64 - want).abs() < 1e-4, "angle {angle} u {}", uv[0]);
        }
    }

    #[test]
    fn blade_v_runs_across_the_width() {
        // at the middle (u = 0.5) the width is full: inner edge at radius 1 - 0.15, outer at 1 + 0.15
        let m = shape("blade", &no_params()).unwrap();
        let mut mid: Vec<(f32, f32)> = m
            .pos
            .iter()
            .zip(&m.uv)
            .filter(|(_, uv)| (uv[0] - 0.5).abs() < 1e-6)
            .map(|(pos, uv)| ((pos[0].powi(2) + pos[2].powi(2)).sqrt(), uv[1]))
            .collect();
        mid.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!(mid.len(), 2);
        assert!((mid[0].0 - 0.85).abs() < 1e-4 && mid[0].1 == 0.0, "{mid:?}");
        assert!((mid[1].0 - 1.15).abs() < 1e-4 && mid[1].1 == 1.0, "{mid:?}");
    }

    #[test]
    fn open_shapes_have_both_faces() {
        for name in ["blade", "cone", "spiral"] {
            let m = shape(name, &no_params()).unwrap();
            let set: HashSet<[u32; 3]> = m.tris.iter().copied().collect();
            for &[a, b, c] in &m.tris {
                assert!(set.contains(&[c, b, a]), "{name}: no reversed copy of [{a}, {b}, {c}]");
            }
        }
    }

    #[test]
    fn unknown_shape_lists_the_shapes() {
        let err = shape("cube", &no_params()).err().unwrap();
        assert!(err.contains("cube") && err.contains("ring, blade, cone, sphere, spiral"), "{err}");
    }

    #[test]
    fn unknown_parameter_names_it_and_lists_the_accepted() {
        let err = shape("ring", &[("radious".to_string(), 2.0)]).err().unwrap();
        assert!(err.contains("radious") && err.contains("radius, thickness, segments, sides"), "{err}");
    }

    #[test]
    fn bad_values_are_refused() {
        let bad = [
            ("radius", 0.0),
            ("radius", -1.0),
            ("radius", f64::NAN),
            ("segments", 2.0),
            ("segments", 2.5),
        ];
        for (name, v) in bad {
            assert!(shape("ring", &[(name.to_string(), v)]).is_err(), "{name} = {v} accepted");
        }
        // turns only has to be positive, so a fraction is fine
        assert!(shape("spiral", &[("turns".to_string(), 1.5)]).is_ok());
    }

    #[test]
    fn closed_shapes_face_outward() {
        // a triangle faces outward when its normal (counter-clockwise from outside) points away from the surface core
        let ring = shape("ring", &no_params()).unwrap();
        assert_outward("ring", &ring, |c| {
            let l = (c[0] * c[0] + c[2] * c[2]).sqrt();
            [c[0] / l, 0.0, c[2] / l] // the ring's core circle has radius 1
        });
        let sphere = shape("sphere", &no_params()).unwrap();
        assert_outward("sphere", &sphere, |_| [0.0, 0.0, 0.0]);
    }

    fn assert_outward(name: &str, m: &Mesh, core: impl Fn([f64; 3]) -> [f64; 3]) {
        let v = |i: u32| m.pos[i as usize].map(f64::from);
        for &[a, b, c] in &m.tris {
            let (p, q, r) = (v(a), v(b), v(c));
            let n = cross(sub(q, p), sub(r, p));
            if dot(n, n).sqrt() < 1e-9 {
                continue; // zero-area sphere pole triangles
            }
            let centre = [0, 1, 2].map(|k| (p[k] + q[k] + r[k]) / 3.0);
            let out = sub(centre, core(centre));
            assert!(dot(n, out) > 0.0, "{name}: triangle [{a}, {b}, {c}] faces inward");
        }
    }

    fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    }

    fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    #[test]
    fn huge_values_are_refused_before_allocating() {
        let err = shape("ring", &[("segments".to_string(), 1e12)]).err().unwrap();
        assert!(err.contains("at most"), "{err}");
        let err = shape("spiral", &[("turns".to_string(), 1e12)]).err().unwrap();
        assert!(err.contains("at most"), "{err}");
        // each count is within its own cap, but 1024 x 1024 rings is over the triangle budget
        let err = shape("ring", &[("segments".to_string(), 1024.0), ("sides".to_string(), 1024.0)])
            .err()
            .unwrap();
        assert!(err.contains("triangles"), "{err}");
    }

    #[test]
    fn to_glb_has_texcoord() {
        let glb = to_glb(&shape("ring", &no_params()).unwrap()).unwrap();
        assert!(glb.starts_with(b"glTF"));
        assert!(glb.windows(10).any(|w| w == b"TEXCOORD_0"));
    }

    #[test]
    fn to_glb_of_empty_mesh_is_an_error() {
        assert!(to_glb(&Mesh::default()).is_err());
    }
}
