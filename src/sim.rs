//! Simulation of particles and the timeline, for the preview.
//!
//! Generic scene, not measured from Roblox: the anchors are preview numbers.
//! Points marked 🟡 are approximations to calibrate in Studio.

// The preview (next task) consumes this API; until then it is only used in tests.
#![allow(dead_code)]

use std::f64::consts::PI;

use crate::schema::{self, Type};
use crate::format::{Action, Effect, Event, Object, Parent, Palette};
use crate::track::Motion;
use crate::value::{self, Value};

/// Fixed seed: the same input always generates the same simulation.
const SEED: u64 = 1;

/// Object anchors: the ones a track can move (`camera` is not).
pub const ANCHORS: [&str; 6] = ["root", "hand", "weapon.base", "weapon.tip", "target", "world"];

/// A live particle. `env_size` and `env_transparency` have one envelope per point of the
/// Size, Transparency and Squash sequences, drawn at emission.
#[derive(Debug, Clone)]
pub struct Particle {
    pub emitter: String,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub age: f64,
    pub life: f64,
    pub rot0: f64,
    pub rotvel: f64,
    pub env_size: Vec<f64>,
    pub env_transparency: Vec<f64>,
    pub env_squash: Vec<f64>,
}

/// 3x3 matrix by rows. Rotation of Attachment and of emitter.
pub type M3 = [[f64; 3]; 3];

/// Matrix from `rot` (degrees) like `CFrame.fromOrientation`: Ry·Rx·Rz.
pub fn rotation_matrix(rot: [f64; 3]) -> M3 {
    let [rx, ry, rz] = rot.map(f64::to_radians);
    let rot_x = [[1.0, 0.0, 0.0], [0.0, rx.cos(), -rx.sin()], [0.0, rx.sin(), rx.cos()]];
    let rot_y = [[ry.cos(), 0.0, ry.sin()], [0.0, 1.0, 0.0], [-ry.sin(), 0.0, ry.cos()]];
    let rot_z = [[rz.cos(), -rz.sin(), 0.0], [rz.sin(), rz.cos(), 0.0], [0.0, 0.0, 1.0]];
    mul(rot_y, mul(rot_x, rot_z))
}

/// Matrix product.
pub fn mul(a: M3, b: M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

/// Vector rotated by `m`.
pub fn rotate(m: M3, v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| (0..3).map(|k| m[i][k] * v[k]).sum())
}

/// Angles in degrees (Z, X, Y as `rotation_matrix`) of an Ry·Rx·Rz matrix. Inverse of `rotation_matrix` outside gimbal lock.
pub fn angles(m: M3) -> [f64; 3] {
    let rx = (-m[1][2]).clamp(-1.0, 1.0).asin();
    let ry = m[0][2].atan2(m[2][2]);
    let rz = m[1][0].atan2(m[1][1]);
    [rx, ry, rz].map(f64::to_degrees)
}

/// Emitter already read. `size`, `transparency` and `squash` are [time, value, envelope].
#[derive(Debug, Clone)]
pub struct Emitter {
    pub name: String,
    /// Position and rotation at t = 0; the particles are born at the live frame of the parent.
    pub pos: [f64; 3],
    /// Rotation of the parent Attachment: rotates the emission direction and the SpreadAngle.
    pub rotation: M3,
    pub size: Vec<[f64; 3]>,
    pub transparency: Vec<[f64; 3]>,
    pub squash: Vec<[f64; 3]>,
    pub color: Vec<(f64, [u8; 3])>,
    pub light_emission: f64,
    pub brightness: f64,
    pub orientation: String,
    pub texture: Option<String>,
    pub grid: (u32, u32),
    pub flip_mode: String,
    pub flip_fps: (f64, f64),
    pub zoffset: f64,
}

/// Emission and motion props. Kept out of `Emitter` because the preview does not draw them.
struct Settings {
    rate: f64,
    active: bool,
    life: (f64, f64),
    speed: (f64, f64),
    direction: [f64; 3],
    spread: [f64; 2], // degrees, ±value 🟢 measured in Top and Front
    drag: f64,
    acceleration: [f64; 3],
    rot: (f64, f64),
    rotvel: (f64, f64),
    time_scale: f64,
}

struct Source {
    emitter: Emitter,
    settings: Settings,
    accum: f64,
    /// Object the emitter is `in` (Attachment or Part); empty when it has none. Its frame moves the emitter.
    parent: String,
}

struct Light {
    name: String,
    /// Object the light is `in`; its position follows that object (see `frame`).
    parent: String,
    color: [u8; 3],
    brightness: f64,
    range: f64,
}

/// Values of a tween: number (animatable field) or vector (Attachment.Position and Part.Size).
#[derive(Clone, Copy)]
enum Values {
    Num(f64, f64),
    Vector([f64; 3], [f64; 3]),
}

struct Tween {
    target: String,
    prop: String,
    values: Values,
    start: f64,
    dur: f64,
    style: String,
    direction: String,
}

/// Attachment with its current position (changes with `set` and `tween` of Position). Inside a Part (`part` is
/// set), `pos` is local to the Part; otherwise it is the world position.
struct Attachment {
    name: String,
    pos: [f64; 3],
    rotation: M3,
    part: Option<String>,
}

/// Position of an Attachment at an instant, given from outside (motion track). Works like a `set` of Position.
#[derive(Debug, Clone)]
pub struct Position {
    pub t: f64,
    pub att: String,
    pub pos: [f64; 3],
}

/// Beam already read. Links two Attachments; the preview draws the curve.
#[derive(Debug, Clone)]
pub struct BeamDraw {
    pub name: String,
    pub att0: String,
    pub att1: String,
    pub active: bool,
    pub segments: usize,
    /// CurveSize0 and CurveSize1.
    pub curve: [f64; 2],
    /// Width0 and Width1.
    pub width: [f64; 2],
    pub color: Vec<(f64, [u8; 3])>,
    pub transparency: Vec<[f64; 3]>,
    pub light_emission: f64,
    pub brightness: f64,
    pub texture: Option<String>,
    pub mode: String,
    /// TextureLength and TextureSpeed (cycles/s).
    pub texture_length: f64,
    pub texture_speed: f64,
}

/// Point recorded by a Trail: position of the two Attachments and age in seconds.
#[derive(Debug, Clone, Copy)]
pub struct Point {
    pub a0: [f64; 3],
    pub a1: [f64; 3],
    pub age: f64,
}

/// Trail already read, with the live points, from oldest to newest.
#[derive(Debug, Clone)]
pub struct TrailMark {
    pub name: String,
    pub att0: String,
    pub att1: String,
    pub color: Vec<(f64, [u8; 3])>,
    pub transparency: Vec<[f64; 3]>,
    /// WidthScale, by age / Lifetime.
    pub width_scale: Vec<[f64; 3]>,
    pub life: f64,
    pub min_length: f64,
    pub max_length: f64,
    pub points: Vec<Point>,
    /// Attachment positions at the last recorded point (what MinLength compares).
    last: ([f64; 3], [f64; 3]),
}

/// Shape of a Part in the preview: box, or sphere when the child SpecialMesh is Sphere.
#[derive(Clone, Copy)]
pub enum Shape {
    Box,
    Sphere,
}

/// Part already read. `transparency` and `orientation` are animatable (tween and set). `scale` is the Scale of the child SpecialMesh (1, 1, 1 without one).
#[derive(Clone)]
pub struct PartDraw {
    pub name: String,
    pub pos: [f64; 3],
    /// Orientation in degrees, as Roblox's Orientation (Y·X·Z). Without the prop, the `rot` of its anchor.
    pub orientation: [f64; 3],
    pub size: [f64; 3],
    pub transparency: f64,
    pub color: [u8; 3],
    /// Neon material: flat color, no shading (🟡).
    pub neon: bool,
    pub shape: Shape,
    pub scale: [f64; 3],
    /// Name of the declared `mesh` of a MeshPart (its `Mesh` prop). None for a Part.
    pub mesh: Option<String>,
}

/// Highlight already read. The preview has only one target (the scene's `target`), which is the Adornee.
#[derive(Debug, Clone)]
pub struct Highlighted {
    pub name: String,
    pub active: bool,
    pub fill_color: [u8; 3],
    pub fill_transparency: f64,
    pub outline_color: [u8; 3],
    pub outline_transparency: f64,
}

/// ColorCorrectionEffect already read. Brightness, Contrast and Saturation are animatable as numbers.
#[derive(Debug, Clone)]
pub struct ScreenColor {
    pub name: String,
    pub active: bool,
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub tint: [u8; 3],
}

/// BloomEffect already read. Threshold, Size and Intensity are animatable as numbers.
#[derive(Debug, Clone)]
pub struct ScreenBloom {
    pub name: String,
    pub active: bool,
    pub threshold: f64,
    pub size: f64,
    pub intensity: f64,
}

/// xorshift64 (13, 7, 17). Own generator, no crate.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniform in [a, b).
    fn uniform(&mut self, a: f64, b: f64) -> f64 {
        let u = (self.next() >> 11) as f64 / (1u64 << 53) as f64;
        a + (b - a) * u
    }
}

pub struct Sim {
    now: f64,
    /// Read from the format: `per hit` (one hit at a time; marks are left for the export, m1-13).
    pub per_hit: bool,
    rng: Rng,
    palettes: Vec<Palette>,
    sources: Vec<Source>,
    lights: Vec<Light>,
    alive: Vec<Particle>,
    timeline: Vec<Event>,
    done: Vec<bool>,
    tweens: Vec<Tween>,
    attachments: Vec<Attachment>,
    beams: Vec<BeamDraw>,
    trails: Vec<TrailMark>,
    parts: Vec<PartDraw>,
    highlights: Vec<Highlighted>,
    colors: Vec<ScreenColor>,
    blooms: Vec<ScreenBloom>,
    track: Vec<Position>,
    track_done: Vec<bool>,
}

impl Sim {
    /// Creates the simulation at t = 0 and already fires the events with t <= 0.
    /// The timeline runs once from t = 0, with or without `per hit`.
    /// With `per hit` (`per_hit`), that is one hit; the marks (several hits) are left for the export (m1-13).
    pub fn new(e: &Effect) -> Sim {
        Sim::new_with_track(e, None)
    }

    /// Like `new`, with an optional track of Attachment positions per instant.
    pub fn new_with_track(e: &Effect, track: Option<&[Position]>) -> Sim {
        let pal = &e.palettes;
        let track = track.unwrap_or(&[]).to_vec();
        let mut sim = Sim {
            now: 0.0,
            per_hit: e.per_hit,
            rng: Rng(SEED),
            palettes: e.palettes.clone(),
            sources: Vec::new(),
            lights: Vec::new(),
            alive: Vec::new(),
            timeline: e.timeline.clone(),
            done: vec![false; e.timeline.len()],
            tweens: Vec::new(),
            attachments: Vec::new(),
            beams: Vec::new(),
            trails: Vec::new(),
            parts: Vec::new(),
            highlights: Vec::new(),
            colors: Vec::new(),
            blooms: Vec::new(),
            track_done: vec![false; track.len()],
            track,
        };
        for o in &e.objects {
            match o.class_name.as_str() {
                "Attachment" => sim.attachments.push(Attachment {
                    name: o.name.clone(),
                    pos: attachment_pos(o, pal),
                    rotation: attachment_rotation(o),
                    part: match &o.parent {
                        Parent::Object(part) => Some(part.clone()),
                        Parent::Anchor { .. } => None,
                    },
                }),
                "Beam" => sim.beams.push(beam(e, o)),
                "Trail" => sim.trails.push(trail(e, o)),
                // MeshPart is placed like Part (its frame is what Attachments in it read); the preview draws its mesh.
                "Part" | "MeshPart" => sim.parts.push(part(e, o)),
                "Highlight" => sim.highlights.push(highlight(e, o)),
                "ColorCorrectionEffect" => sim.colors.push(screen_color(e, o)),
                "BloomEffect" => sim.blooms.push(screen_bloom(e, o)),
                "ParticleEmitter" => sim.sources.push(source(e, o)),
                "PointLight" => sim.lights.push(Light {
                    name: o.name.clone(),
                    parent: parent_name(o),
                    color: color(read_prop(o, "Color", "#FFFFFF", pal)),
                    brightness: num(read_prop(o, "Brightness", "1", pal)),
                    range: num(read_prop(o, "Range", "8", pal)),
                }),
                _ => {}
            }
        }
        sim.events();
        sim.apply_track();
        sim.advance_tweens();
        // Emitters start where their parent is at t = 0 (after set and tween of t <= 0).
        let (attachments, parts) = (&sim.attachments, &sim.parts);
        for f in sim.sources.iter_mut() {
            (f.emitter.pos, f.emitter.rotation) = frame(attachments, parts, &f.parent);
        }
        // Trail starts at the point where the Attachments are at t = 0 (after set and tween of t <= 0).
        for r in sim.trails.iter_mut() {
            let (a0, a1) = (att_pos(attachments, parts, &r.att0), att_pos(attachments, parts, &r.att1));
            r.points.push(Point { a0, a1, age: 0.0 });
            r.last = (a0, a1);
        }
        sim
    }

    /// Advances `dt` seconds: events, continuous emission, particles, tweens.
    pub fn step(&mut self, dt: f64) {
        self.now += dt;
        self.events();
        for f in self.sources.iter_mut() {
            if !(f.settings.active && f.settings.rate > 0.0) {
                continue;
            }
            f.accum += f.settings.rate * dt;
            let n = f.accum.floor();
            f.accum -= n;
            // Born where the parent is now: an emitter in a swept Attachment leaves its particles along the arc.
            let (pos, rot) = frame(&self.attachments, &self.parts, &f.parent);
            for _ in 0..n as usize {
                self.alive.push(create(f, pos, rot, &mut self.rng));
            }
        }
        let sources = &self.sources;
        self.alive.retain_mut(|p| {
            let settings = &sources.iter().find(|f| f.emitter.name == p.emitter).expect("particle's emitter").settings;
            p.age += dt * settings.time_scale;
            if p.age >= p.life {
                return false;
            }
            // 🟡 approximation, to calibrate in Studio: explicit Euler (vel += a*dt, then pos += vel*dt).
            for k in 0..3 {
                p.vel[k] += settings.acceleration[k] * dt;
            }
            // 🟢 measured in Studio on 2026-12-08 (FIDELITY.md): v·2^(-Drag·t). doc: Drag is "rate, in seconds, at which the particle loses half its speed".
            // Read here as factor 2^(-Drag*dt) per step; to calibrate in Studio.
            let factor = 2f64.powf(-settings.drag * dt);
            for k in 0..3 {
                p.vel[k] *= factor;
                p.pos[k] += p.vel[k] * dt;
            }
            true
        });
        self.apply_track();
        self.advance_tweens();
        self.update_trails(dt);
    }

    pub fn now(&self) -> f64 {
        self.now
    }

    pub fn alive(&self) -> &[Particle] {
        &self.alive
    }

    /// (position, color, brightness, range) of each PointLight, in the current state.
    pub fn lights(&self) -> Vec<([f64; 3], [f32; 3], f64, f64)> {
        self.lights
            .iter()
            .map(|l| (frame(&self.attachments, &self.parts, &l.parent).0, l.color.map(|c| c as f32 / 255.0), l.brightness, l.range))
            .collect()
    }

    pub fn emitter(&self, name: &str) -> &Emitter {
        &self.sources.iter().find(|f| f.emitter.name == name).expect("emitter does not exist").emitter
    }

    pub fn beams(&self) -> &[BeamDraw] {
        &self.beams
    }

    pub fn trails(&self) -> &[TrailMark] {
        &self.trails
    }

    /// Every Part and MeshPart, in the order of the effect. Those with `mesh` set are MeshParts (none is destroyed by the sim).
    pub fn parts(&self) -> &[PartDraw] {
        &self.parts
    }

    pub fn highlights(&self) -> &[Highlighted] {
        &self.highlights
    }

    pub fn colors(&self) -> &[ScreenColor] {
        &self.colors
    }

    pub fn blooms(&self) -> &[ScreenBloom] {
        &self.blooms
    }

    /// Current world position of an Attachment or Part (zero if it does not exist).
    pub fn position(&self, name: &str) -> [f64; 3] {
        att_pos(&self.attachments, &self.parts, name)
    }

    /// X axis (RightVector) of Attachment `name`, already rotated. Without rot, it is +X.
    pub fn axis_x(&self, name: &str) -> [f64; 3] {
        rotate(frame(&self.attachments, &self.parts, name).1, [1.0, 0.0, 0.0])
    }

    /// Fires each event with t <= now once, in file order.
    fn events(&mut self) {
        for i in 0..self.timeline.len() {
            if self.done[i] || self.timeline[i].t > self.now {
                continue;
            }
            self.done[i] = true;
            let t = self.timeline[i].t;
            match self.timeline[i].action.clone() {
                Action::Emit { obj, n } => {
                    if let Some(f) = self.sources.iter().find(|f| f.emitter.name == obj) {
                        let (pos, rot) = frame(&self.attachments, &self.parts, &f.parent);
                        for _ in 0..n.max(0) {
                            self.alive.push(create(f, pos, rot, &mut self.rng));
                        }
                    }
                }
                Action::Set { obj, prop, value: txt } => self.set(&obj, &prop, &txt),
                // The preview does not shake the camera: the shake exists only in the exported Luau.
                Action::Shake { .. } => {}
                Action::Tween { obj, prop, from: start, to: end, dur, style, direction } => {
                    // 🟡 only numbers (Brightness, Range, Rate, Transparency...) and vectors (Position, Size); color tween is ignored here.
                    let values = if self.prop_is_vector(&obj, &prop) {
                        let (Ok(Value::V3(a)), Ok(Value::V3(b))) =
                            (value::parse(&Type::Vector3, &start), value::parse(&Type::Vector3, &end))
                        else {
                            continue;
                        };
                        Values::Vector(a, b)
                    } else {
                        let (Ok(Value::Num(a)), Ok(Value::Num(b))) =
                            (value::parse(&Type::Number, &start), value::parse(&Type::Number, &end))
                        else {
                            continue;
                        };
                        Values::Num(a, b)
                    };
                    self.tweens.push(Tween {
                        target: obj,
                        prop,
                        values,
                        start: t,
                        dur,
                        style: style.unwrap_or_else(|| "Quad".into()),
                        direction: direction.unwrap_or_else(|| "Out".into()),
                    });
                }
            }
        }
    }

    fn set(&mut self, target: &str, prop: &str, txt: &str) {
        if prop == "Enabled" {
            let active = matches!(parse_value(&Type::Bool, txt, &[]), Value::Bool(true));
            if let Some(f) = self.sources.iter_mut().find(|f| f.emitter.name == target) {
                f.settings.active = active;
            }
            if let Some(f) = self.beams.iter_mut().find(|f| f.name == target) {
                f.active = active;
            }
            if let Some(d) = self.highlights.iter_mut().find(|d| d.name == target) {
                d.active = active;
            }
            if let Some(c) = self.colors.iter_mut().find(|c| c.name == target) {
                c.active = active;
            }
            if let Some(b) = self.blooms.iter_mut().find(|b| b.name == target) {
                b.active = active;
            }
        } else if self.prop_is_vector(target, prop) {
            let v = v3(parse_value(&Type::Vector3, txt, &self.palettes));
            self.set_vector(target, prop, v);
        } else if prop == "Color" {
            if let Some(l) = self.lights.iter_mut().find(|l| l.name == target) {
                l.color = color(parse_value(&Type::Color3, txt, &self.palettes));
            }
        } else if let Some(c) = self.field(target, prop) {
            *c = num(parse_value(&Type::Number, txt, &[]));
        }
    }

    /// Position (Attachment or Part) is a Vector3; so are Size and Orientation of a Part. The rest, including BloomEffect.Size, is a number.
    fn prop_is_vector(&self, target: &str, prop: &str) -> bool {
        prop == "Position" || (matches!(prop, "Size" | "Orientation") && self.parts.iter().any(|p| p.name == target))
    }

    /// Writes a Vector3 prop: Size and Orientation of a Part, Position of an Attachment or a Part.
    fn set_vector(&mut self, target: &str, prop: &str, v: [f64; 3]) {
        match prop {
            "Size" => {
                if let Some(p) = self.part_mut(target) {
                    p.size = v;
                }
            }
            "Orientation" => {
                if let Some(p) = self.part_mut(target) {
                    p.orientation = v;
                }
            }
            _ => {
                if let Some(pos) = self.pos_mut(target) {
                    *pos = v;
                }
            }
        }
    }

    /// Animatable numeric field: Brightness and Range of PointLight, Rate of ParticleEmitter,
    /// Transparency of Part, Brightness/Contrast/Saturation of ColorCorrection, Threshold/Size/Intensity of Bloom.
    fn field(&mut self, target: &str, prop: &str) -> Option<&mut f64> {
        if let Some(l) = self.lights.iter_mut().find(|l| l.name == target) {
            return match prop {
                "Brightness" => Some(&mut l.brightness),
                "Range" => Some(&mut l.range),
                _ => None,
            };
        }
        if let Some(p) = self.parts.iter_mut().find(|p| p.name == target) {
            return if prop == "Transparency" { Some(&mut p.transparency) } else { None };
        }
        if let Some(c) = self.colors.iter_mut().find(|c| c.name == target) {
            return match prop {
                "Brightness" => Some(&mut c.brightness),
                "Contrast" => Some(&mut c.contrast),
                "Saturation" => Some(&mut c.saturation),
                _ => None,
            };
        }
        if let Some(b) = self.blooms.iter_mut().find(|b| b.name == target) {
            return match prop {
                "Threshold" => Some(&mut b.threshold),
                "Size" => Some(&mut b.size),
                "Intensity" => Some(&mut b.intensity),
                _ => None,
            };
        }
        let f = self.sources.iter_mut().find(|f| f.emitter.name == target)?;
        match prop {
            "Rate" => Some(&mut f.settings.rate),
            _ => None,
        }
    }

    fn advance_tweens(&mut self) {
        let now = self.now;
        let mut tweens = std::mem::take(&mut self.tweens);
        tweens.retain(|tw| {
            let p = if tw.dur <= 0.0 { 1.0 } else { ((now - tw.start) / tw.dur).clamp(0.0, 1.0) };
            let k = easing(&tw.style, &tw.direction, p);
            match tw.values {
                Values::Num(a, b) => {
                    if let Some(c) = self.field(&tw.target, &tw.prop) {
                        *c = a + (b - a) * k;
                    }
                }
                Values::Vector(a, b) => {
                    let v: [f64; 3] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k);
                    self.set_vector(&tw.target, &tw.prop, v);
                }
            }
            p < 1.0
        });
        self.tweens = tweens;
    }

    /// Applies the track positions with t <= now that were not applied yet, in the given order.
    fn apply_track(&mut self) {
        for i in 0..self.track.len() {
            if self.track_done[i] || self.track[i].t > self.now {
                continue;
            }
            self.track_done[i] = true;
            let (att, pos) = (self.track[i].att.clone(), self.track[i].pos);
            if let Some(p) = self.pos_mut(&att) {
                *p = pos;
            }
        }
    }

    /// Position of an Attachment or a Part, for `set` and `tween` of Position.
    fn pos_mut(&mut self, name: &str) -> Option<&mut [f64; 3]> {
        if let Some(a) = self.attachments.iter_mut().find(|a| a.name == name) {
            return Some(&mut a.pos);
        }
        self.parts.iter_mut().find(|p| p.name == name).map(|p| &mut p.pos)
    }

    fn part_mut(&mut self, name: &str) -> Option<&mut PartDraw> {
        self.parts.iter_mut().find(|p| p.name == name)
    }

    /// Trail: records a point when some Attachment moved >= MinLength since the last recorded point.
    /// Ages the points, removes those past Lifetime and cuts the oldest by MaxLength.
    fn update_trails(&mut self, dt: f64) {
        let (attachments, parts) = (&self.attachments, &self.parts);
        for r in self.trails.iter_mut() {
            for p in r.points.iter_mut() {
                p.age += dt;
            }
            let (a0, a1) = (att_pos(attachments, parts, &r.att0), att_pos(attachments, parts, &r.att1));
            if dist(a0, r.last.0).max(dist(a1, r.last.1)) >= r.min_length {
                r.points.push(Point { a0, a1, age: 0.0 });
                r.last = (a0, a1);
            }
            let life = r.life;
            r.points.retain(|p| p.age < life);
            // 🟡 MaxLength in studs, measured along the A0 path; removes the oldest until it fits.
            if r.max_length > 0.0 {
                while r.points.len() > 1 && length(&r.points) > r.max_length {
                    r.points.remove(0);
                }
            }
        }
    }
}

/// Anchor track (PLAN §7): each Attachment and Part hung on the anchor follows the track.
/// Adds to the timeline a `set` of Position at t = 0 (first position) and a linear `tween` between
/// each pair of lines. The `at (...)` of each child is added. Before the first line the first position
/// applies; after the last, the last one (the last tween ends on it).
pub fn with_track(e: &mut Effect, movs: &[Motion]) {
    let mut done: Vec<&str> = Vec::new();
    for m in movs {
        if done.contains(&m.anchor.as_str()) {
            continue;
        }
        done.push(&m.anchor);
        let lines: Vec<&Motion> = movs.iter().filter(|x| x.anchor == m.anchor).collect();
        let children: Vec<(String, [f64; 3])> = e
            .objects
            .iter()
            .filter(|o| matches!(o.class_name.as_str(), "Attachment" | "Part" | "MeshPart"))
            .filter(|o| matches!(&o.parent, Parent::Anchor { name, .. } if *name == m.anchor))
            .map(|o| (o.name.clone(), offset(o)))
            .collect();
        for (name, d) in children {
            let txt = |p: [f64; 3]| format!("({}, {}, {})", p[0] + d[0], p[1] + d[1], p[2] + d[2]);
            let mut new_events = vec![Event {
                line: 0,
                t: 0.0,
                action: Action::Set { obj: name.clone(), prop: "Position".into(), value: txt(lines[0].pos) },
            }];
            for w in lines.windows(2) {
                new_events.push(Event {
                    line: 0,
                    t: w[0].t,
                    action: Action::Tween {
                        obj: name.clone(),
                        prop: "Position".into(),
                        from: txt(w[0].pos),
                        to: txt(w[1].pos),
                        dur: w[1].t - w[0].t,
                        style: Some("Linear".into()),
                        direction: None,
                    },
                });
            }
            e.timeline.extend(new_events);
        }
    }
}

/// TweenService curve: `style` (Quad if absent) and `direction` (Out if absent).
/// 🟡 styles without a formula here (Bounce, Elastic, ...) fall back to Linear.
fn easing(style: &str, direction: &str, p: f64) -> f64 {
    let enter = |q: f64| -> f64 {
        match style {
            "Quad" => q * q,
            "Cubic" => q.powi(3),
            "Quart" => q.powi(4),
            "Quint" => q.powi(5),
            "Sine" => 1.0 - (q * PI / 2.0).cos(),
            "Circular" => 1.0 - (1.0 - q * q).max(0.0).sqrt(),
            "Exponential" if q == 0.0 => 0.0,
            "Exponential" => 2f64.powf(10.0 * (q - 1.0)),
            "Back" => 2.70158 * q.powi(3) - 1.70158 * q * q,
            _ => q, // Linear, and styles without a curve here (ponytail)
        }
    };
    match direction {
        "In" => enter(p),
        "InOut" if p < 0.5 => enter(2.0 * p) / 2.0,
        "InOut" => 1.0 - enter(2.0 - 2.0 * p) / 2.0,
        _ => 1.0 - enter(1.0 - p), // Out, default
    }
}

/// Camera shake amplitude `t` seconds after the shake starts: rises linearly from 0 to `amp` over
/// `fade_in`, falls linearly back to 0 over `fade_out`, and is 0 before and after.
pub fn shake_amp(t: f64, amp: f64, fade_in: f64, fade_out: f64) -> f64 {
    if t < 0. {
        0.
    } else if t < fade_in {
        amp * t / fade_in
    } else if t < fade_in + fade_out {
        amp * (fade_in + fade_out - t) / fade_out
    } else {
        0.
    }
}

/// Value of the number sequence at `t` (0..1). Each point is worth `value + drawn envelope`.
pub fn eval_seq(seq: &[[f64; 3]], env: &[f64], t: f64) -> f64 {
    let points: Vec<(f64, f64)> = seq
        .iter()
        .enumerate()
        .map(|(i, p)| (p[0], p[1] + env.get(i).copied().unwrap_or(0.0)))
        .collect();
    if points.is_empty() {
        return 0.0;
    }
    if t <= points[0].0 {
        return points[0].1;
    }
    for w in points.windows(2) {
        let ((t0, v0), (t1, v1)) = (w[0], w[1]);
        if t <= t1 {
            let k = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
            return v0 + (v1 - v0) * k;
        }
    }
    points[points.len() - 1].1
}

/// Color of the color sequence at `t` (0..1), interpolated channel by channel, in 0..1.
pub fn eval_color(seq: &[(f64, [u8; 3])], t: f64) -> [f32; 3] {
    let norm = |c: [u8; 3]| c.map(|x| x as f32 / 255.0);
    if seq.is_empty() {
        return [0.0; 3];
    }
    if t <= seq[0].0 {
        return norm(seq[0].1);
    }
    for w in seq.windows(2) {
        let ((t0, c0), (t1, c1)) = (w[0], w[1]);
        if t <= t1 {
            let k = (if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 }) as f32;
            let (a, b) = (norm(c0), norm(c1));
            return std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k);
        }
    }
    norm(seq[seq.len() - 1].1)
}

/// Creates a particle from `f`, drawing life, speed, spread, rotation and envelopes.
/// 🟡 Emission: approximation, to calibrate in Studio (uniform draws, spread at ±half the angle).
fn create(f: &Source, pos: [f64; 3], rot: M3, rng: &mut Rng) -> Particle {
    let settings = &f.settings;
    // 🟡 approximation, to calibrate in Studio: life, speed and direction drawn uniformly within the ranges.
    let life = rng.uniform(settings.life.0, settings.life.1);
    let speed = rng.uniform(settings.speed.0, settings.speed.1);
    // 🟢 measured: SpreadAngle in degrees is ±value, angles uniform in [-s, s] on each axis.
    let ax = rng.uniform(-settings.spread[0], settings.spread[0]).to_radians();
    let ay = rng.uniform(-settings.spread[1], settings.spread[1]).to_radians();
    let d = rotate(rot, deflect(settings.direction, ax, ay));
    // 🟡 initial rotation and rotation speed uniform within the ranges; the preview only keeps the value.
    let rot0 = rng.uniform(settings.rot.0, settings.rot.1);
    let rotvel = rng.uniform(settings.rotvel.0, settings.rotvel.1);
    Particle {
        emitter: f.emitter.name.clone(),
        pos,
        vel: d.map(|x| x * speed),
        age: 0.0,
        life,
        rot0,
        rotvel,
        // 🟡 envelope: uniform in [-e, e] per point of the sequence.
        env_size: f.emitter.size.iter().map(|p| rng.uniform(-p[2], p[2])).collect(),
        env_transparency: f.emitter.transparency.iter().map(|p| rng.uniform(-p[2], p[2])).collect(),
        env_squash: f.emitter.squash.iter().map(|p| rng.uniform(-p[2], p[2])).collect(),
    }
}

/// Deflects `d` like Studio, with world axes (the emitter does not rotate): the X component rotates around X,
/// and the Y component rotates around `d × X` normalized (🟢 measured for Top and Front).
/// If `d` is ±X, the X axis becomes Y in place of X (🟡 not measured).
fn deflect(d: [f64; 3], ax: f64, ay: f64) -> [f64; 3] {
    const X: [f64; 3] = [1.0, 0.0, 0.0];
    const Y: [f64; 3] = [0.0, 1.0, 0.0];
    let x_axis = if d[1].abs() + d[2].abs() < 1e-9 { Y } else { X };
    let c = cross(d, x_axis);
    let n = dot(c, c).sqrt();
    let k = c.map(|x| x / n);
    rodrigues(rodrigues(d, x_axis, ax), k, ay)
}

/// Rotation of `x` around the unit axis `k`, angle `th` in radians (Rodrigues).
fn rodrigues(x: [f64; 3], k: [f64; 3], th: f64) -> [f64; 3] {
    let (c, s) = (th.cos(), th.sin());
    let kx = cross(k, x);
    let kd = dot(k, x);
    std::array::from_fn(|i| x[i] * c + kx[i] * s + k[i] * kd * (1.0 - c))
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Position and rotation of the Attachment or Part `name` now. An Attachment inside a Part is in the Part's
/// CFrame: its Position is local to the Part. Unknown name: origin and identity.
fn frame(attachments: &[Attachment], parts: &[PartDraw], name: &str) -> ([f64; 3], M3) {
    if let Some(a) = attachments.iter().find(|a| a.name == name) {
        let Some(part) = &a.part else {
            return (a.pos, a.rotation);
        };
        return match parts.iter().find(|p| p.name == *part) {
            Some(p) => {
                let r = rotation_matrix(p.orientation);
                let local = rotate(r, a.pos);
                (std::array::from_fn(|i| p.pos[i] + local[i]), r)
            }
            None => ([0.0; 3], rotation_matrix([0.0; 3])),
        };
    }
    match parts.iter().find(|p| p.name == name) {
        Some(p) => (p.pos, rotation_matrix(p.orientation)),
        None => ([0.0; 3], rotation_matrix([0.0; 3])),
    }
}

/// Name of the object an emitter or light is `in`; empty when it is on an anchor.
fn parent_name(o: &Object) -> String {
    match &o.parent {
        Parent::Object(name) => name.clone(),
        Parent::Anchor { .. } => String::new(),
    }
}

/// Position of an Attachment: anchor + offset (world). Inside a Part, its Position prop (local to the Part).
fn attachment_pos(a: &Object, pal: &[Palette]) -> [f64; 3] {
    match &a.parent {
        Parent::Anchor { name, .. } => {
            let base = anchor(name);
            let d = offset(a);
            std::array::from_fn(|i| base[i] + d[i])
        }
        Parent::Object(_) => v3(read_prop(a, "Position", "(0, 0, 0)", pal)),
    }
}

/// Rotation degrees of an anchored object (`rot`); zero if it has none.
fn anchor_rot(a: &Object) -> [f64; 3] {
    match &a.parent {
        Parent::Anchor { rot: Some(t), .. } => v3(parse_value(&Type::Vector3, t, &[])),
        _ => [0.0; 3],
    }
}

/// Rotation of Attachment `a` (`rot`); identity if it has none.
fn attachment_rotation(a: &Object) -> M3 {
    rotation_matrix(anchor_rot(a))
}

/// `at (x,y,z)` offset of an anchor child; zero if it has none.
fn offset(a: &Object) -> [f64; 3] {
    match &a.parent {
        Parent::Anchor { pos: Some(t), .. } => v3(parse_value(&Type::Vector3, t, &[])),
        _ => [0.0; 3],
    }
}

fn att_pos(attachments: &[Attachment], parts: &[PartDraw], name: &str) -> [f64; 3] {
    frame(attachments, parts, name).0
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// Trail length: sum of distances between consecutive A0 points.
fn length(points: &[Point]) -> f64 {
    points.windows(2).map(|w| dist(w[0].a0, w[1].a0)).sum()
}

/// Beam with the bank defaults when the prop is missing. Attachment0 and Attachment1 come from the raw text.
fn beam(e: &Effect, o: &Object) -> BeamDraw {
    let pal = &e.palettes;
    let p = |name: &str, default: &str| read_prop(o, name, default, pal);
    BeamDraw {
        name: o.name.clone(),
        att0: att_prop(o, "Attachment0"),
        att1: att_prop(o, "Attachment1"),
        active: matches!(p("Enabled", "true"), Value::Bool(true)),
        segments: num(p("Segments", "10")).max(1.0) as usize,
        curve: [num(p("CurveSize0", "0")), num(p("CurveSize1", "0"))],
        width: [num(p("Width0", "1")), num(p("Width1", "1"))],
        color: seq_color(p("Color", "#FFFFFF")),
        transparency: seq_num(p("Transparency", "[0:0, 1:0]")),
        light_emission: num(p("LightEmission", "0")),
        brightness: num(p("Brightness", "1")),
        texture: texture(e, o),
        mode: text(p("TextureMode", "Wrap")),
        texture_length: num(p("TextureLength", "1")),
        texture_speed: num(p("TextureSpeed", "0")),
    }
}

/// Trail with the bank defaults (Lifetime 2 and MinLength 0.1 are the preview's).
fn trail(e: &Effect, o: &Object) -> TrailMark {
    let pal = &e.palettes;
    let p = |name: &str, default: &str| read_prop(o, name, default, pal);
    TrailMark {
        name: o.name.clone(),
        att0: att_prop(o, "Attachment0"),
        att1: att_prop(o, "Attachment1"),
        color: seq_color(p("Color", "#FFFFFF")),
        transparency: seq_num(p("Transparency", "[0:0, 1:0]")),
        width_scale: seq_num(p("WidthScale", "[0:1, 1:1]")),
        life: num(p("Lifetime", "2")),
        min_length: num(p("MinLength", "0.1")),
        max_length: num(p("MaxLength", "0")),
        points: Vec::new(),
        last: ([0.0; 3], [0.0; 3]),
    }
}

/// Part with the bank defaults (Roblox 741): Size (4, 1.2, 2), Color #A3A2A5, Transparency 0, Material Plastic.
/// The child SpecialMesh decides the shape: Sphere is a sphere; the rest (Brick, Cylinder, FileMesh, ...) becomes a box (🟡).
fn part(e: &Effect, o: &Object) -> PartDraw {
    let pal = &e.palettes;
    let p = |name: &str, default: &str| read_prop(o, name, default, pal);
    let shape = match mesh_type(e, o).as_deref() {
        Some("Sphere") => Shape::Sphere,
        _ => Shape::Box,
    };
    let scale = mesh_of(e, o).map_or([1.0; 3], |m| v3(read_prop(m, "Scale", "(1, 1, 1)", pal)));
    // An Orientation prop is absolute (as Roblox's); without it, the Part keeps the `rot` of its anchor.
    let orientation = if o.props.iter().any(|x| x.name == "Orientation") { v3(p("Orientation", "(0, 0, 0)")) } else { anchor_rot(o) };
    PartDraw {
        name: o.name.clone(),
        pos: attachment_pos(o, pal),
        orientation,
        size: v3(p("Size", "(4, 1.2, 2)")),
        transparency: num(p("Transparency", "0")),
        color: color(p("Color", "#A3A2A5")),
        neon: text(p("Material", "Plastic")) == "Neon",
        shape,
        scale,
        // `Mesh` is not a Roblox property (the bank does not have it): the raw name, as export reads it.
        mesh: (o.class_name == "MeshPart").then(|| o.props.iter().find(|x| x.name == "Mesh").map_or(String::new(), |x| x.value.trim().to_string())),
    }
}

/// Direct SpecialMesh child of the Part, if any.
fn mesh_of<'a>(e: &'a Effect, part: &Object) -> Option<&'a Object> {
    e.objects.iter().find(|m| m.class_name == "SpecialMesh" && m.parent == Parent::Object(part.name.clone()))
}

/// MeshType of the Part's child SpecialMesh, read with palette (default Head). None if the Part has no SpecialMesh.
/// Single source for the shape in the preview and for the FileMesh warning.
pub fn mesh_type(e: &Effect, part: &Object) -> Option<String> {
    mesh_of(e, part).map(|m| text(read_prop(m, "MeshType", "Head", &e.palettes)))
}

/// Highlight with the bank defaults: FillColor red, FillTransparency 0.5, OutlineColor white, OutlineTransparency 0.
fn highlight(e: &Effect, o: &Object) -> Highlighted {
    let pal = &e.palettes;
    let p = |name: &str, default: &str| read_prop(o, name, default, pal);
    Highlighted {
        name: o.name.clone(),
        active: matches!(p("Enabled", "true"), Value::Bool(true)),
        fill_color: color(p("FillColor", "#FF0000")),
        fill_transparency: num(p("FillTransparency", "0.5")),
        outline_color: color(p("OutlineColor", "#FFFFFF")),
        outline_transparency: num(p("OutlineTransparency", "0")),
    }
}

/// ColorCorrectionEffect with the bank defaults: Brightness, Contrast and Saturation 0, TintColor white.
fn screen_color(e: &Effect, o: &Object) -> ScreenColor {
    let pal = &e.palettes;
    let p = |name: &str, default: &str| read_prop(o, name, default, pal);
    ScreenColor {
        name: o.name.clone(),
        active: matches!(p("Enabled", "true"), Value::Bool(true)),
        brightness: num(p("Brightness", "0")),
        contrast: num(p("Contrast", "0")),
        saturation: num(p("Saturation", "0")),
        tint: color(p("TintColor", "#FFFFFF")),
    }
}

/// BloomEffect with the bank defaults: Intensity 0.4, Size 24, Threshold 0.95.
fn screen_bloom(e: &Effect, o: &Object) -> ScreenBloom {
    let pal = &e.palettes;
    let p = |name: &str, default: &str| read_prop(o, name, default, pal);
    ScreenBloom {
        name: o.name.clone(),
        active: matches!(p("Enabled", "true"), Value::Bool(true)),
        threshold: num(p("Threshold", "0.95")),
        size: num(p("Size", "24")),
        intensity: num(p("Intensity", "0.4")),
    }
}

/// Name of the Attachment linked by `prop` (Attachment0 or Attachment1).
fn att_prop(o: &Object, prop: &str) -> String {
    o.props.iter().find(|p| p.name == prop).map_or(String::new(), |p| p.value.trim().to_string())
}

/// Anchors of the preview scene (generic, not measured from Roblox).
fn anchor(name: &str) -> [f64; 3] {
    match name {
        "hand" | "weapon.base" => [1.5, 0.0, -1.0],
        "weapon.tip" => [1.5, 0.0, -5.0],
        "target" => [0.0, 0.0, -10.0],
        _ => [0.0; 3], // root and world
    }
}

/// Builds the emitter and its settings, with the bank defaults when the prop is missing.
/// Squash (bank default `[0:0, 1:0]`, no deformation) is read as a sequence, like Size.
fn source(e: &Effect, o: &Object) -> Source {
    let pal = &e.palettes;
    let p = |name: &str, default: &str| read_prop(o, name, default, pal);
    let direction = match text(p("EmissionDirection", "Top")).as_str() {
        "Bottom" => [0.0, -1.0, 0.0],
        "Front" => [0.0, 0.0, -1.0],
        "Back" => [0.0, 0.0, 1.0],
        "Right" => [1.0, 0.0, 0.0],
        "Left" => [-1.0, 0.0, 0.0],
        _ => [0.0, 1.0, 0.0], // Top
    };
    let spread = v2(p("SpreadAngle", "(0, 0)"));
    Source {
        emitter: Emitter {
            name: o.name.clone(),
            // Position and rotation come from the parent in `new_with_track` (t = 0) and then at each emission.
            pos: [0.0; 3],
            rotation: rotation_matrix([0.0; 3]),
            size: seq_num(p("Size", "[0:1, 1:1]")),
            transparency: seq_num(p("Transparency", "[0:0, 1:0]")),
            squash: seq_num(p("Squash", "[0:0, 1:0]")),
            color: seq_color(p("Color", "#FFFFFF")),
            light_emission: num(p("LightEmission", "0")),
            brightness: num(p("Brightness", "1")),
            orientation: text(p("Orientation", "FacingCamera")),
            texture: texture(e, o),
            grid: grid(&text(p("FlipbookLayout", "None"))),
            flip_mode: text(p("FlipbookMode", "Loop")),
            flip_fps: range(p("FlipbookFramerate", "1..1")),
            zoffset: num(p("ZOffset", "0")),
        },
        settings: Settings {
            rate: num(p("Rate", "20")),
            active: matches!(p("Enabled", "true"), Value::Bool(true)), // bank default 0.741: true
            life: range(p("Lifetime", "5..10")),
            speed: range(p("Speed", "5..5")),
            direction,
            spread: [spread[0], spread[1]],
            drag: num(p("Drag", "0")),
            acceleration: v3(p("Acceleration", "(0, 0, 0)")),
            rot: range(p("Rotation", "0..0")),
            rotvel: range(p("RotSpeed", "0..0")),
            time_scale: num(p("TimeScale", "1")),
        },
        accum: 0.0,
        parent: parent_name(o),
    }
}

/// Prop text, or the default, read as the bank type (with palette).
fn read_prop(o: &Object, name: &str, default: &str, pal: &[Palette]) -> Value {
    let txt = o.props.iter().find(|p| p.name == name).map_or(default, |p| p.value.as_str());
    let ty = schema::prop(&o.class_name, name).expect("prop checked by check").ty;
    parse_value(&ty, txt, pal)
}

fn parse_value(ty: &Type, txt: &str, pal: &[Palette]) -> Value {
    value::parse(ty, &with_palette(txt, pal)).expect("value checked by check")
}

/// Replaces `palette.n` with the color. Same rule as the palette resolver in check.rs (private there).
fn with_palette(txt: &str, pal: &[Palette]) -> String {
    let mut out = String::new();
    let mut word = String::new();
    for ch in txt.chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '.' {
            word.push(ch);
        } else {
            out.push_str(&swap(&word, pal));
            word.clear();
            out.push(ch);
        }
    }
    out.push_str(&swap(&word, pal));
    out
}

fn swap(p: &str, pal: &[Palette]) -> String {
    let found = p.split_once('.').and_then(|(name, n)| {
        let palette = pal.iter().find(|x| x.name == name)?;
        let i = n.parse::<usize>().ok()?.checked_sub(1)?;
        palette.colors.get(i)
    });
    found.cloned().unwrap_or_else(|| p.to_string())
}

/// Texture: declared name (`texture x = ...`) or text in quotes / rbxassetid.
fn texture(e: &Effect, o: &Object) -> Option<String> {
    let txt = o.props.iter().find(|p| p.name == "Texture")?.value.trim();
    if let Some(t) = e.textures.iter().find(|t| t.name == txt) {
        return Some(t.path.clone());
    }
    match value::parse(&Type::Content, txt) {
        Ok(Value::Text(s)) => Some(s),
        _ => None,
    }
}

/// 🟡 `GridAxB` becomes (A, B); the other layouts (None, ...) count as 1x1.
fn grid(layout: &str) -> (u32, u32) {
    layout
        .strip_prefix("Grid")
        .and_then(|r| r.split_once('x'))
        .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)))
        .unwrap_or((1, 1))
}

fn num(v: Value) -> f64 {
    match v {
        Value::Num(n) => n,
        _ => unreachable!("type checked by schema"),
    }
}

fn range(v: Value) -> (f64, f64) {
    match v {
        Value::Range(a, b) => (a, b),
        _ => unreachable!("type checked by schema"),
    }
}

fn v2(v: Value) -> [f64; 2] {
    match v {
        Value::V2(p) => p,
        _ => unreachable!("type checked by schema"),
    }
}

fn v3(v: Value) -> [f64; 3] {
    match v {
        Value::V3(p) => p,
        _ => unreachable!("type checked by schema"),
    }
}

fn seq_num(v: Value) -> Vec<[f64; 3]> {
    match v {
        Value::SeqNum(p) => p,
        _ => unreachable!("type checked by schema"),
    }
}

fn seq_color(v: Value) -> Vec<(f64, [u8; 3])> {
    match v {
        Value::SeqColor(p) => p,
        _ => unreachable!("type checked by schema"),
    }
}

fn color(v: Value) -> [u8; 3] {
    match v {
        Value::Color(c) => c,
        _ => unreachable!("type checked by schema"),
    }
}

fn text(v: Value) -> String {
    match v {
        Value::Enum(s) | Value::Text(s) => s,
        _ => unreachable!("type checked by schema"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format;

    #[test]
    fn shake_amp_curve_points() {
        // amp 0.2, fade_in 0.2, fade_out 0.5: peak at 0.2 s, back to 0 at 0.7 s.
        let at = |t| shake_amp(t, 0.2, 0.2, 0.5);
        assert_eq!(at(0.0), 0.0);
        assert!((at(0.1) - 0.1).abs() < 1e-12, "middle of the rise");
        assert!((at(0.2) - 0.2).abs() < 1e-12, "peak");
        assert!((at(0.45) - 0.1).abs() < 1e-12, "middle of the fall");
        assert!(at(0.7).abs() < 1e-12, "end");
        assert_eq!(at(0.8), 0.0, "after");
        assert_eq!(at(-0.1), 0.0, "before the shake");
    }

    #[test]
    fn shake_amp_without_fades_is_a_step_and_never_divides_by_zero() {
        assert_eq!(shake_amp(0.0, 0.3, 0.0, 0.5), 0.3, "no fade in: full amplitude at once");
        assert_eq!(shake_amp(0.0, 0.3, 0.0, 0.0), 0.0, "no time at all");
        assert_eq!(shake_amp(0.49, 0.3, 0.5, 0.0), 0.3 * 0.49 / 0.5, "no fade out: still rising");
        assert_eq!(shake_amp(0.5, 0.3, 0.5, 0.0), 0.0, "no fade out: it cuts off at the peak");
    }

    const SLASH: &str = include_str!("../examples/slash.glint");

    fn slash() -> Sim {
        Sim::new(&format::parse(SLASH).expect("slash.glint reads"))
    }

    #[test]
    fn per_hit_comes_from_format() {
        assert!(slash().per_hit);
    }

    fn until(s: &mut Sim, t: f64) {
        while s.now() < t {
            s.step(1.0 / 60.0);
        }
    }

    #[test]
    fn alive_count_over_time() {
        let mut s = slash();
        until(&mut s, 0.1);
        let count = |n: &str| s.alive().iter().filter(|p| p.emitter == n).count();
        assert_eq!((count("core"), count("shadow"), count("wind"), count("sparks")), (1, 1, 4, 30));
        until(&mut s, 1.0);
        assert!(s.alive().is_empty());
    }

    #[test]
    fn core_almost_still() {
        let mut s = slash();
        until(&mut s, 0.1);
        let c = s.emitter("core").pos;
        let p = s.alive().iter().find(|p| p.emitter == "core").expect("core alive");
        let d: f64 = (0..3).map(|i| (p.pos[i] - c[i]).powi(2)).sum::<f64>().sqrt();
        assert!(d < 0.01, "core moved {d}");
    }

    #[test]
    fn drag_keeps_sparks_nearer_origin() {
        let with = sum_sparks(SLASH);
        let without = sum_sparks(&SLASH.replace("Drag = 4.5", "Drag = 0"));
        assert!(with < without, "with drag {with}, without {without}");
    }

    fn sum_sparks(source: &str) -> f64 {
        let mut s = Sim::new(&format::parse(source).expect("reads"));
        until(&mut s, 0.3);
        s.alive()
            .iter()
            .filter(|p| p.emitter == "sparks")
            .map(|p| p.pos.iter().map(|x| x * x).sum::<f64>().sqrt())
            .sum()
    }

    /// Advances to exactly `t`: steps of 1/60 and the last one with the remainder, without passing `t`.
    fn until_exact(s: &mut Sim, t: f64) {
        while s.now() + 1e-9 < t {
            s.step((t - s.now()).min(1.0 / 60.0));
        }
    }

    #[test]
    fn flash_rises_and_falls() {
        let mut s = slash();
        until_exact(&mut s, 0.04);
        assert!((s.lights()[0].2 - 5.0).abs() < 0.1, "brightness {}", s.lights()[0].2);
        until_exact(&mut s, 0.25);
        assert!(s.lights()[0].2.abs() < 1e-9, "brightness {}", s.lights()[0].2);
    }

    const BASE: &str = "effect t\nAttachment a on root\nPointLight f in a { Brightness = 1 }\nlayer c: ParticleEmitter in a { Rate = 20 }\n";

    #[test]
    fn set_changes_brightness_and_color_on_time() {
        let source = format!("{BASE}timeline {{\n0.10 set f.Brightness = 3\n0.20 set f.Color = #FF0000\n}}\n");
        let mut s = Sim::new(&format::parse(&source).expect("reads"));
        until_exact(&mut s, 0.09);
        assert_eq!(s.lights()[0].2, 1.0);
        until_exact(&mut s, 0.11);
        assert_eq!(s.lights()[0].2, 3.0);
        until_exact(&mut s, 0.21);
        assert_eq!(s.lights()[0].1, [1.0, 0.0, 0.0]);
    }

    #[test]
    fn set_enabled_and_rate_cut_emission() {
        let alive_in_half_second = |line: &str| {
            let source = format!("{BASE}timeline {{\n{line}\n}}\n");
            let mut s = Sim::new(&format::parse(&source).expect("reads"));
            until_exact(&mut s, 0.5);
            s.alive().len()
        };
        let free = alive_in_half_second("0.10 set c.Enabled = true");
        assert!(alive_in_half_second("0.10 set c.Enabled = false") < free);
        assert!(alive_in_half_second("0.10 set c.Rate = 0") < free);
    }

    #[test]
    fn eval_seq_interpolates_with_zero_envelope() {
        let seq = [[0.0, 6.0, 0.0], [0.3, 8.0, 0.0], [1.0, 8.5, 0.0]];
        assert!((eval_seq(&seq, &[0.0, 0.0, 0.0], 0.15) - 7.0).abs() < 1e-9);
    }

    #[test]
    fn drawn_lifetime_falls_in_range() {
        let source = "effect t\nAttachment a on root\nlayer c: ParticleEmitter in a { Rate = 0, Lifetime = 0.25..0.3 }\ntimeline {\n0.00 emit c 50\n}\n";
        let s = Sim::new(&format::parse(source).expect("reads"));
        assert_eq!(s.alive().len(), 50);
        assert!(s.alive().iter().all(|p| (0.25..=0.3).contains(&p.life)));
        assert!(s.alive().iter().any(|p| p.life != s.alive()[0].life));
    }

    /// Unit velocities of 500 particles emitted with `SpreadAngle = spread`, direction Top.
    fn draws(spread: &str) -> Vec<[f64; 3]> {
        let source = format!("effect t\nAttachment a on root\nlayer c: ParticleEmitter in a {{ Rate = 0, EmissionDirection = Top, SpreadAngle = {spread}, Speed = 10..10 }}\ntimeline {{\n0.00 emit c 500\n}}\n");
        let s = Sim::new(&format::parse(&source).expect("reads"));
        assert_eq!(s.alive().len(), 500);
        s.alive().iter().map(|p| p.vel.map(|x| x / 10.0)).collect()
    }

    #[test]
    fn spread_is_plus_minus_value_on_world_axes() {
        // Top with (30, 0): X rotates around X, so x stays 0 and the angle with +Y reaches 30°.
        let v = draws("(30, 0)");
        assert!(v.iter().all(|p| p[0].abs() < 1e-9));
        let angles: Vec<f64> = v.iter().map(|p| p[1].clamp(-1.0, 1.0).acos().to_degrees()).collect();
        assert!(angles.iter().all(|a| *a <= 30.0 + 1e-6), "exceeds 30°");
        assert!(angles.iter().any(|a| *a > 25.0), "does not get near 30°");
        // With (0, 30): Y rotates around Z (d × X), so z stays 0.
        let v = draws("(0, 30)");
        assert!(v.iter().all(|p| p[2].abs() < 1e-9));
    }

    #[test]
    fn emission_follows_attachment() {
        // Rz of +90° takes +Y to -X, and the Attachment's X axis to +Y.
        let source = "effect t
Attachment a on root at (0, 0, 0) rot (0, 0, 90)
layer c: ParticleEmitter in a { Rate = 0, EmissionDirection = Top, SpreadAngle = (0, 0), Speed = 10..10 }
timeline {
0.00 emit c 5
}
";
        let s = Sim::new(&format::parse(source).expect("reads"));
        assert_eq!(s.alive().len(), 5);
        for p in s.alive() {
            let v = p.vel.map(|x| x / 10.0);
            assert!((v[0] + 1.0).abs() < 1e-6 && v[1].abs() < 1e-6 && v[2].abs() < 1e-6, "{v:?}");
        }
        let x = s.axis_x("a");
        assert!(x[0].abs() < 1e-6 && (x[1] - 1.0).abs() < 1e-6 && x[2].abs() < 1e-6, "{x:?}");
        assert_eq!(s.axis_x("nonexistent"), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn same_seed_same_simulation() {
        let (mut a, mut b) = (slash(), slash());
        until(&mut a, 0.2);
        until(&mut b, 0.2);
        assert_eq!(a.alive().len(), b.alive().len());
        for (p, q) in a.alive().iter().zip(b.alive()) {
            assert_eq!(p.pos, q.pos);
            assert_eq!(p.life, q.life);
        }
    }

    const ATT: &str = "effect t\nAttachment a on root\nAttachment b on root at (0, 0, -5)\n";

    #[test]
    fn set_position_move_attachment() {
        let source = format!("{ATT}timeline {{\n0.00 set a.Position = (1, 2, 3)\n}}\n");
        let s = Sim::new(&format::parse(&source).expect("reads"));
        assert_eq!(s.position("a"), [1.0, 2.0, 3.0]);
        assert_eq!(s.position("b"), [0.0, 0.0, -5.0]);
    }

    #[test]
    fn tween_position_move_attachment() {
        let source = format!("{ATT}timeline {{\n0.10 tween a.Position (0, 0, 0) -> (2, 0, 0) 0.2\n}}\n");
        let mut s = Sim::new(&format::parse(&source).expect("reads"));
        until_exact(&mut s, 0.05);
        assert_eq!(s.position("a")[0], 0.0);
        until_exact(&mut s, 0.2);
        let x = s.position("a")[0];
        assert!(x > 0.0 && x < 2.0, "x {x}");
        until_exact(&mut s, 0.5);
        assert!((s.position("a")[0] - 2.0).abs() < 1e-9);
    }

    const TRAIL_MOVED: &str = "\ntimeline {\n0.10 tween a.Position (0, 0, 0) -> (2, 0, 0) 0.2\n}\n";

    #[test]
    fn trail_creates_points_and_expires_after_life() {
        let source = format!("{ATT}Trail r in a {{ Attachment0 = a, Attachment1 = b, Lifetime = 0.5 }}{TRAIL_MOVED}");
        let mut s = Sim::new(&format::parse(&source).expect("reads"));
        until_exact(&mut s, 0.25);
        let points = &s.trails()[0].points;
        assert!(points.len() > 1, "points {}", points.len());
        assert!(points.iter().all(|p| p.age < 0.5));
        until_exact(&mut s, 0.9);
        assert!(s.trails()[0].points.is_empty());
    }

    #[test]
    fn trail_min_length_skips_small_moves() {
        let source = format!("{ATT}Trail r in a {{ Attachment0 = a, Attachment1 = b, MinLength = 100 }}{TRAIL_MOVED}");
        let mut s = Sim::new(&format::parse(&source).expect("reads"));
        until_exact(&mut s, 0.3);
        assert_eq!(s.trails()[0].points.len(), 1);
    }

    #[test]
    fn track_moves_attachment_and_trail_reacts() {
        let source = format!("{ATT}Trail r in a {{ Attachment0 = a, Attachment1 = b, Lifetime = 0.5 }}\n");
        let track = [Position { t: 0.1, att: "a".into(), pos: [2.0, 0.0, 0.0] }];
        let mut s = Sim::new_with_track(&format::parse(&source).expect("reads"), Some(&track));
        until_exact(&mut s, 0.05);
        assert_eq!(s.position("a"), [0.0; 3]);
        until_exact(&mut s, 0.2);
        assert_eq!(s.position("a"), [2.0, 0.0, 0.0]);
        assert!(s.trails()[0].points.len() > 1, "points {}", s.trails()[0].points.len());
        until_exact(&mut s, 0.9);
        assert!(s.trails()[0].points.is_empty());
    }

    #[test]
    fn tween_size_and_transparency_of_part() {
        let source = "effect t\nAttachment a on root\nPart p on root { Size = (2, 2, 2), Transparency = 0 }\ntimeline {\n0.10 tween p.Size (2, 2, 2) -> (4, 4, 4) 0.2\n0.10 tween p.Transparency 0 -> 0.5 0.2\n}\n";
        let mut s = Sim::new(&format::parse(source).expect("reads"));
        until_exact(&mut s, 0.2);
        let middle = &s.parts()[0];
        assert!(middle.size[0] > 2.0 && middle.size[0] < 4.0 && middle.transparency > 0.0 && middle.transparency < 0.5);
        until_exact(&mut s, 0.5);
        let end = &s.parts()[0];
        assert!(end.size.iter().all(|x| (x - 4.0).abs() < 1e-9), "size {:?}", end.size);
        assert!((end.transparency - 0.5).abs() < 1e-9, "transparency {}", end.transparency);
    }

    #[test]
    fn trail_max_length_cuts_oldest() {
        let source = format!("{ATT}Trail r in a {{ Attachment0 = a, Attachment1 = b, MaxLength = 0.5 }}{TRAIL_MOVED}");
        let mut s = Sim::new(&format::parse(&source).expect("reads"));
        until_exact(&mut s, 0.3);
        let points = &s.trails()[0].points;
        assert!(length(points) <= 0.5 + 1e-9, "length {}", length(points));
        assert!(points.len() >= 2);
    }

    const BLOOM: &str = "effect t\nBloomEffect b on camera { Size = 24 }\n";

    #[test]
    fn set_size_of_bloom_changes_radius() {
        let source = format!("{BLOOM}timeline {{\n0.00 set b.Size = 10\n}}\n");
        let s = Sim::new(&format::parse(&source).expect("reads"));
        assert_eq!(s.blooms()[0].size, 10.0);
    }

    #[test]
    fn anchor_track_moves_attachment_and_part_by_interpolation() {
        let mut e = format::parse("effect t\nAttachment a on hand at (0, 0, -1)\nPart p on hand\n").expect("reads");
        let movs = crate::track::parse("t,anchor,x,y,z\n0.1,hand,0,0,0\n0.3,hand,2,0,0\n").expect("track reads");
        with_track(&mut e, &movs);
        let mut s = Sim::new(&e);
        // Before the first line: first position (plus the child's offset).
        until_exact(&mut s, 0.05);
        assert_eq!(s.position("a"), [0.0, 0.0, -1.0]);
        // In the middle of the segment: linear interpolation.
        until_exact(&mut s, 0.2);
        assert!((s.position("a")[0] - 1.0).abs() < 1e-6, "a {:?}", s.position("a"));
        assert!((s.position("a")[2] + 1.0).abs() < 1e-6, "a {:?}", s.position("a"));
        assert!((s.parts()[0].pos[0] - 1.0).abs() < 1e-6, "p {:?}", s.parts()[0].pos);
        // After the last line: stays on it.
        until_exact(&mut s, 0.5);
        assert!((s.position("a")[0] - 2.0).abs() < 1e-6, "a {:?}", s.position("a"));
        assert!((s.parts()[0].pos[0] - 2.0).abs() < 1e-6, "p {:?}", s.parts()[0].pos);
    }

    #[test]
    fn tween_size_of_bloom_reaches_end() {
        let source = format!("{BLOOM}timeline {{\n0.10 tween b.Size 24 -> 40 0.5\n}}\n");
        let mut s = Sim::new(&format::parse(&source).expect("reads"));
        until_exact(&mut s, 0.2);
        let middle = s.blooms()[0].size;
        assert!(middle > 24.0 && middle < 40.0, "middle {middle}");
        until_exact(&mut s, 0.7);
        assert!((s.blooms()[0].size - 40.0).abs() < 1e-9, "end {}", s.blooms()[0].size);
    }

    /// Invisible pivot Part at (0, 2, 0) with an Attachment 13.5 studs out in it (Position is local to the Part).
    const SWEEP: &str = "effect t\nPart pivot on root at (0, 2, 0) { Transparency = 1 }\nAttachment a in pivot { Position = (0, 0, -13.5) }\n";

    /// The task's line as written (no style: Quad Out, the default of the .glint).
    const TURN: &str = "timeline {\n0.00 tween pivot.Orientation (0, -90, 0) -> (0, 90, 0) 0.2\n}\n";

    #[test]
    fn attachment_in_part_turns_around_the_pivot() {
        let mut s = Sim::new(&format::parse(&format!("{SWEEP}{TURN}")).expect("reads"));
        until_exact(&mut s, 0.0);
        assert!((dist(s.position("a"), [0.0, 2.0, 0.0]) - 13.5).abs() < 1e-6, "t 0 {:?}", s.position("a"));
        // Quad Out at half the time is 3/4 of the turn: -90 + 135 = 45 degrees.
        until_exact(&mut s, 0.1);
        let r = 13.5 * std::f64::consts::FRAC_1_SQRT_2;
        let middle = s.position("a");
        assert!((dist(middle, [0.0, 2.0, 0.0]) - 13.5).abs() < 1e-6, "t 0.1 {middle:?}");
        assert!((middle[0] + r).abs() < 1e-6 && (middle[1] - 2.0).abs() < 1e-9 && (middle[2] + r).abs() < 1e-6, "t 0.1 {middle:?}");
        until_exact(&mut s, 0.2);
        assert!((dist(s.position("a"), [0.0, 2.0, 0.0]) - 13.5).abs() < 1e-6, "t 0.2 {:?}", s.position("a"));
    }

    #[test]
    fn attachment_in_part_turns_linearly_through_the_front() {
        // Linear: at t = 0.1 the turn is half way, at 0 degrees, so the Attachment is straight out in -Z.
        let source = format!("{SWEEP}timeline {{\n0.00 tween pivot.Orientation (0, -90, 0) -> (0, 90, 0) 0.2 Linear\n}}\n");
        let mut s = Sim::new(&format::parse(&source).expect("reads"));
        until_exact(&mut s, 0.1);
        let middle = s.position("a");
        assert!((0..3).all(|i| (middle[i] - [0.0, 2.0, -13.5][i]).abs() < 1e-6), "t 0.1 {middle:?}");
    }

    #[test]
    fn set_orientation_turns_attachment_in_part() {
        let source = format!("{SWEEP}timeline {{\n0.00 set pivot.Orientation = (0, 90, 0)\n}}\n");
        let s = Sim::new(&format::parse(&source).expect("reads"));
        // Ry(90°) takes (0, 0, -13.5) to (-13.5, 0, 0).
        let p = s.position("a");
        assert!((p[0] + 13.5).abs() < 1e-6 && (p[1] - 2.0).abs() < 1e-9 && p[2].abs() < 1e-6, "{p:?}");
    }

    #[test]
    fn particles_of_swept_attachment_lie_on_the_arc() {
        let source = format!("{SWEEP}layer s: ParticleEmitter in a {{ Rate = 300, Speed = 0..0, Lifetime = 1..1 }}\n{TURN}");
        let mut s = Sim::new(&format::parse(&source).expect("reads"));
        until_exact(&mut s, 0.2);
        let alive = s.alive();
        assert!(alive.len() > 50, "alive {}", alive.len());
        for p in alive {
            assert!((dist(p.pos, [0.0, 2.0, 0.0]) - 13.5).abs() < 1e-6, "{:?}", p.pos);
        }
        // Born all along the turn: from one end of the arc (x = +13.5) to the other (x = -13.5).
        let (lo, hi) = alive.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.pos[0]), hi.max(p.pos[0])));
        assert!(hi - lo > 20.0, "spread {}", hi - lo);
    }
}
