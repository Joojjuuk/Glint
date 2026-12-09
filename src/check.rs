//! Check layer 1 (what would not export to Roblox). Milestone 1: also timeline and palettes.
//! Milestone 2: Beam, Trail, Highlight, Part, SpecialMesh, Decal and screen effects.
//! F08: MeshPart (solid effect) and `mesh` declarations.

use crate::schema::{self, Limit, Type};
use crate::format::{self, Action, Effect, Object, Parent, Palette, RawProp};
use crate::value::{self, Value};

const ACCEPTED: [&str; 12] = [
    "ParticleEmitter",
    "Attachment",
    "PointLight",
    "Beam",
    "Trail",
    "Highlight",
    "Part",
    "MeshPart",
    "SpecialMesh",
    "Decal",
    "ColorCorrectionEffect",
    "BloomEffect",
];
const ANCHORS: [&str; 7] = ["root", "hand", "weapon.base", "weapon.tip", "target", "world", "camera"];
/// Object anchors: `camera` is only for screen effects.
const OBJECT_ANCHORS: &[&str] = &["root", "hand", "weapon.base", "weapon.tip", "target", "world"];

#[derive(Debug, Clone, PartialEq)]
pub enum Level {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Msg {
    pub level: Level,
    pub line: usize,
    pub text: String,
    pub fix: Option<String>,
}

/// Triangles per mesh above which a warning is shown (a Glint decision, not a Roblox limit).
const MESH_TRIANGLE_WARNING: usize = 10_000;

fn error(line: usize, text: impl Into<String>, fix: Option<String>) -> Msg {
    Msg { level: Level::Error, line, text: text.into(), fix }
}

fn warning(line: usize, text: &str) -> Msg {
    Msg { level: Level::Warning, line, text: text.into(), fix: None }
}

/// Checks the source of a .glint, with style warnings if Creation is on.
/// Empty = nothing to fix; sorted by line.
pub fn check(source: &str) -> Vec<Msg> {
    check_with(source, crate::creation::enabled())
}

/// Like `check`, with Creation on or off (style warnings only apply when it is on).
pub fn check_with(source: &str, creation: bool) -> Vec<Msg> {
    let effect = match format::parse(source) {
        Ok(e) => e,
        Err(errors) => return errors.into_iter().map(|e| error(e.line, e.msg, None)).collect(),
    };
    let mut msgs = Vec::new();
    if let Some((name, line)) = &effect.style {
        match name.as_str() {
            "anime" | "realistic" | "cartoon" | "pixel" | "free" => {}
            _ => {
                let fix = "use anime, realistic, cartoon, pixel or free".to_string();
                msgs.push(error(*line, format!("style `{name}` does not exist"), Some(fix)));
            }
        }
    }
    for d in &effect.meshes {
        // The shape builder names the unknown shape or parameter and lists the accepted ones.
        match crate::mesh::shape(&d.shape, &d.params) {
            Err(err) => msgs.push(error(d.line, err, None)),
            Ok(m) => {
                let n = crate::mesh::triangles(&m);
                if n > MESH_TRIANGLE_WARNING {
                    let text = format!(
                        "Glint decision: effect meshes stay light: mesh `{}` has {n} triangles, over {MESH_TRIANGLE_WARNING} (Glint's own limit, not Roblox's)",
                        d.name
                    );
                    msgs.push(warning(d.line, &text));
                }
            }
        }
    }
    for o in &effect.objects {
        if !ACCEPTED.contains(&o.class_name.as_str()) {
            msgs.push(rejected_class(o));
            continue;
        }
        check_parent(&effect, o, &mut msgs);
        check_props(&effect, o, creation, &mut msgs);
        check_required(o, &mut msgs);
    }
    check_highlights(&effect, &mut msgs);
    check_triggered(&effect, &mut msgs);
    check_timeline(&effect, &mut msgs);
    msgs.sort_by_key(|m| m.line);
    msgs
}

fn rejected_class(o: &Object) -> Msg {
    let c = o.class_name.as_str();
    if schema::class_exists(c) {
        let text = format!("class {c} is outside Glint's scope (milestone 2: {})", ACCEPTED.join(", "));
        error(o.line, text, None)
    } else {
        // Prefix before distance: plain Levenshtein alone can favor a shorter
        // name over the one that shares more leading letters with the typo.
        let suggestion = ACCEPTED
            .iter()
            .copied()
            .min_by_key(|x| (std::cmp::Reverse(common_prefix(c, x)), distance(c, x)))
            .map(|x| format!("did you mean `{x}`?"));
        error(o.line, format!("class {c} does not exist in Roblox"), suggestion)
    }
}

/// How many leading characters match, ignoring case.
fn common_prefix(a: &str, b: &str) -> usize {
    a.chars()
        .zip(b.chars())
        .take_while(|(x, y)| x.eq_ignore_ascii_case(y))
        .count()
}

/// Where the class can go: declared parents (`in`), anchors (`on`) and the rule's source.
struct Rule {
    parents: &'static [&'static str],
    anchors: &'static [&'static str],
    source: &'static str,
}

/// Parent rules for milestone 2. Sources cite data/doc_m2.md when the doc fixes the fact; the rest
/// is a Glint decision, and the source says so.
fn rule(class: &str) -> Option<Rule> {
    let (parents, anchors, source): (&[&str], &[&str], &str) = match class {
        "Attachment" => (
            &["Part"],
            OBJECT_ANCHORS,
            "data/doc_m2.md, Beam: Attachments descend from Workspace; camera only receives screen effects",
        ),
        "Part" => (
            &[],
            OBJECT_ANCHORS,
            "Glint decision; camera only receives screen effects (data/doc_m2.md, ColorCorrectionEffect)",
        ),
        // Same placement as Part (planning F08, B1): on an anchor, never `in` another object.
        "MeshPart" => (
            &[],
            OBJECT_ANCHORS,
            "Glint decision (F08 B1): MeshPart is placed exactly like Part",
        ),
        "PointLight" => (
            &["Attachment", "Part"],
            &[],
            "data/doc_m2.md, PointLight: only lights as a child of BasePart or Attachment (doc 2026-12-07)",
        ),
        "ParticleEmitter" => (&["Attachment", "Part"], &[], "Glint decision; data/doc_m2.md does not fix the parent"),
        "Beam" | "Trail" => (
            &["Attachment", "Part"],
            &[],
            "data/doc_m2.md, Beam and Trail: the effect links two Attachments that descend from Workspace",
        ),
        "Highlight" => (&["Part"], &["target", "root"], "data/doc_m2.md, Highlight: Adornee = target"),
        "SpecialMesh" => (&["Part"], &[], "data/doc_m2.md, SpecialMesh: MeshType is the mesh of the parent BasePart"),
        "Decal" => (&["Part"], &[], "data/doc_m2.md, Decal: image on a face of the parent BasePart"),
        "ColorCorrectionEffect" | "BloomEffect" => (
            &[],
            &["camera"],
            "data/doc_m2.md, ColorCorrectionEffect and BloomEffect: only work in Workspace.CurrentCamera",
        ),
        _ => return None,
    };
    Some(Rule { parents, anchors, source })
}

/// Parent fix: what the class accepts, and the rule's source.
fn fix_parent(c: &str, r: &Rule) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !r.anchors.is_empty() {
        parts.push(format!("on {}", r.anchors.join(", ")));
    }
    parts.extend(r.parents.iter().map(|p| format!("in {p}")));
    format!("{c} goes {}; source: {}", parts.join(" or "), r.source)
}

fn check_parent(e: &Effect, o: &Object, msgs: &mut Vec<Msg>) {
    let c = o.class_name.as_str();
    let Some(r) = rule(c) else {
        return;
    };
    let fix = fix_parent(c, &r);
    match &o.parent {
        Parent::Anchor { name, pos, rot } => {
            if !ANCHORS.contains(&name.as_str()) {
                msgs.push(error(o.line, format!("anchor `{name}` does not exist"), Some(fix.clone())));
            } else if !r.anchors.contains(&name.as_str()) {
                msgs.push(error(o.line, format!("{c} is not on `{name}`"), Some(fix)));
            }
            if let Some(p) = pos {
                if !matches!(c, "Attachment" | "Part" | "MeshPart") {
                    msgs.push(error(o.line, format!("{c} does not use `at (x, y, z)`"), None));
                } else if let Err(err) = value::parse(&Type::Vector3, p) {
                    msgs.push(error(o.line, format!("position of {}: {err}", o.name), None));
                }
            }
            if let Some(r) = rot {
                if !matches!(c, "Attachment" | "Part" | "MeshPart") {
                    msgs.push(error(o.line, format!("{c} does not use `rot (rx, ry, rz)`"), None));
                } else if let Err(err) = value::parse(&Type::Vector3, r) {
                    msgs.push(error(o.line, format!("rotation of {}: {err}", o.name), None));
                }
            }
        }
        Parent::Object(parent) => {
            if r.parents.is_empty() {
                msgs.push(error(o.line, format!("{c} is not `in` {parent}"), Some(fix)));
            } else {
                let ok = e
                    .objects
                    .iter()
                    .find(|x| x.name == *parent)
                    .is_some_and(|x| r.parents.contains(&x.class_name.as_str()));
                if !ok {
                    let text = format!("parent of {c} must be a declared {}: `{parent}`", r.parents.join(" or "));
                    msgs.push(error(o.line, text, Some(fix)));
                }
            }
        }
    }
}

/// Reference props (`Ref` type in the database): the class they point to, and the source.
fn ref_class(c: &str, prop: &str) -> Option<(&'static str, &'static str)> {
    match (c, prop) {
        ("Beam", "Attachment0" | "Attachment1") => {
            Some(("Attachment", "data/doc_m2.md, Beam: Attachment0 and Attachment1 are Attachments"))
        }
        ("Trail", "Attachment0" | "Attachment1") => {
            Some(("Attachment", "data/doc_m2.md, Trail: the positions come from the two attachments"))
        }
        ("Highlight", "Adornee") => Some(("Part", "data/doc_m2.md, Highlight: Adornee = target")),
        _ => None,
    }
}

/// MeshPart needs its `Mesh`; Beam and Trail need Attachment0 and Attachment1 set.
fn check_required(o: &Object, msgs: &mut Vec<Msg>) {
    if o.class_name == "MeshPart" && !o.props.iter().any(|x| x.name == "Mesh") {
        let fix = "set Mesh = <declared mesh>, e.g. `mesh wave = ring(radius = 1)`".to_string();
        msgs.push(error(o.line, format!("MeshPart {} without Mesh", o.name), Some(fix)));
    }
    for p in ["Attachment0", "Attachment1"] {
        let Some((expected, source)) = ref_class(&o.class_name, p) else {
            continue;
        };
        if !o.props.iter().any(|x| x.name == p) {
            let fix = format!("set {p} = <declared {expected}>; source: {source}");
            msgs.push(error(o.line, format!("{} {} without {p}", o.class_name, o.name), Some(fix)));
        }
    }
}

/// Reference prop: the text is the name of a declared object of the class it points to.
fn check_ref(e: &Effect, c: &str, name: &str, txt: &str, line: usize, msgs: &mut Vec<Msg>) {
    let Some((expected, source)) = ref_class(c, name) else {
        let text = format!("{c}.{name} is an object reference, and .glint does not accept this prop yet");
        msgs.push(error(line, text, None));
        return;
    };
    let obj = txt.trim();
    let fix = format!("point to a declared {expected}; source: {source}");
    match e.objects.iter().find(|x| x.name == obj) {
        None => msgs.push(error(line, format!("`{obj}` is not declared"), Some(fix))),
        Some(x) if x.class_name != expected => {
            let text = format!("{c}.{name} must be a declared {expected}: `{obj}` is {}", x.class_name);
            msgs.push(error(line, text, Some(fix)));
        }
        Some(_) => {}
    }
}

/// Studio shows 255 Highlights at once on the client; disabled ones also take a slot.
fn check_highlights(e: &Effect, msgs: &mut Vec<Msg>) {
    let hs: Vec<&Object> = e.objects.iter().filter(|o| o.class_name == "Highlight").collect();
    if let Some(o) = hs.get(255) {
        let text = format!("{} Highlight: more than 255 (doc Highlight)", hs.len());
        let fix = "source: data/doc_m2.md, Highlight: \"Studio only displays 255 simultaneous Highlight instances on the client\"";
        msgs.push(error(o.line, text, Some(fix.into())));
    }
}

fn check_props(e: &Effect, o: &Object, creation: bool, msgs: &mut Vec<Msg>) {
    let c = o.class_name.as_str();
    let mut seen: Vec<&str> = Vec::new();
    let mut read: Vec<(&RawProp, Value)> = Vec::new();
    for p in &o.props {
        let name = p.name.as_str();
        let v = check_prop(e, c, name, &p.value, p.line, msgs);
        if seen.contains(&name) {
            msgs.push(error(p.line, format!("{name} repeated"), None));
            continue;
        }
        seen.push(name);
        if let Some(v) = v {
            read.push((p, v));
        }
    }
    warnings(c, &read, msgs);
    if creation {
        style_warnings(e, o, &read, msgs);
    }
}

/// Checks a prop of `c` with text `txt`: it exists, is not deprecated, is writable, the value parses
/// as its type (with palette and texture), is an enum item and is within the limit.
/// Returns the parsed value, if it worked.
fn check_prop(e: &Effect, c: &str, name: &str, txt: &str, line: usize, msgs: &mut Vec<Msg>) -> Option<Value> {
    // `Mesh` is not a Roblox property: it names a declared `mesh` and Glint uploads that shape.
    if c == "MeshPart" && name == "Mesh" {
        let mesh = txt.trim();
        if e.meshes.iter().any(|m| m.name == mesh) {
            return Some(Value::Text(mesh.into()));
        }
        msgs.push(error(line, format!("mesh `{mesh}` is not declared"), None));
        return None;
    }
    let Some(info) = schema::prop(c, name) else {
        let all = schema::props(c);
        let suggestion = closest(name, all.iter().map(|(n, _)| n.as_str()))
            .filter(|(_, d)| *d <= 3)
            .map(|(z, _)| format!("did you mean `{z}`?"));
        msgs.push(error(line, format!("{c}.{name} does not exist"), suggestion));
        return None;
    };
    if info.deprecated {
        let fix = schema::replacement(c, name).map(|s| format!("use `{s}`"));
        msgs.push(error(line, format!("{c}.{name} is deprecated"), fix));
    }
    if !info.writable {
        msgs.push(error(line, format!("{c}.{name} cannot be written by script"), None));
    }
    if info.ty == Type::Other("Ref".into()) {
        check_ref(e, c, name, txt, line, msgs);
        return None;
    }
    let v = if info.ty == Type::Content && is_reference(txt) {
        // `name` or `name.layer` of a declared texture, not a path or rbxassetid.
        // The layer is only checked in `glint run`, which has the sheets.
        let tex = txt.trim().split('.').next().unwrap_or("");
        if e.textures.iter().any(|t| t.name == tex) {
            Value::Text(txt.trim().into())
        } else {
            msgs.push(error(line, format!("texture `{tex}` is not declared"), None));
            return None;
        }
    } else {
        match parse_with_palette(&info.ty, txt, &e.palettes) {
            Ok(v) => v,
            Err(err) => {
                msgs.push(error(line, format!("{c}.{name}: {err}"), None));
                return None;
            }
        }
    };
    if let (Type::Enum(n), Value::Enum(item)) = (&info.ty, &v) {
        if let Some(fix) = bad_item(n, item) {
            msgs.push(error(line, format!("{c}.{name}: `{item}` is not an item of {n}"), Some(fix)));
        }
    }
    if let Some(l) = schema::limit(c, name) {
        check_limit(c, name, l, &v, line, msgs);
    }
    Some(v)
}

/// Parses `txt` as `ty`; for colors, first replaces `palette.n` with the color.
fn parse_with_palette(ty: &Type, txt: &str, palettes: &[Palette]) -> Result<Value, String> {
    match ty {
        Type::Color3 | Type::ColorSequence => value::parse(ty, &resolve_palettes(txt, palettes)?),
        _ => value::parse(ty, txt),
    }
}

/// Replaces each `palette.n` (n from 1) with the matching color.
fn resolve_palettes(txt: &str, palettes: &[Palette]) -> Result<String, String> {
    let mut out = String::new();
    let mut word = String::new();
    for ch in txt.chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '.' {
            word.push(ch);
        } else {
            out.push_str(&swap_word(&word, palettes)?);
            word.clear();
            out.push(ch);
        }
    }
    out.push_str(&swap_word(&word, palettes)?);
    Ok(out)
}

/// `name.n` with an identifier name and n digits becomes the color; any other word stays as it is.
fn swap_word(p: &str, palettes: &[Palette]) -> Result<String, String> {
    let Some((name, n)) = p.split_once('.') else {
        return Ok(p.into());
    };
    let ident_name = name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !ident_name || n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(p.into());
    }
    let Some(pal) = palettes.iter().find(|x| x.name == name) else {
        return Err(format!("palette `{name}` is not declared"));
    };
    let index = n.parse::<usize>().ok().and_then(|i| i.checked_sub(1));
    match index.and_then(|i| pal.colors.get(i)) {
        Some(color) => Ok(color.clone()),
        None => Err(format!("color `{p}` does not exist (palette {name} has {} colors)", pal.colors.len())),
    }
}

/// `name` or `name.layer`, with only letters, digits and `_` in each part: no `://` and no quotes,
/// so it is a texture reference.
fn is_reference(txt: &str) -> bool {
    let ident = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    match txt.trim().split_once('.') {
        Some((name, layer)) => ident(name) && ident(layer),
        None => ident(txt.trim()),
    }
}

/// Fix listing the enum items, if `item` is not one of them.
fn bad_item(enum_name: &str, item: &str) -> Option<String> {
    let items = schema::enum_items(enum_name);
    (!items.iter().any(|i| i == item)).then(|| format!("items: {}", items.join(", ")))
}

/// Every ParticleEmitter that shows up in some `emit` must have Rate = 0 (check layer 2).
fn check_triggered(e: &Effect, msgs: &mut Vec<Msg>) {
    let triggered: Vec<&str> = e
        .timeline
        .iter()
        .filter_map(|ev| match &ev.action {
            Action::Emit { obj, .. } => Some(obj.as_str()),
            _ => None,
        })
        .collect();
    for o in &e.objects {
        if o.class_name != "ParticleEmitter" || !triggered.contains(&o.name.as_str()) {
            continue;
        }
        let rate_zero = o
            .props
            .iter()
            .find(|p| p.name == "Rate")
            .is_some_and(|p| value::parse(&Type::Number, &p.value) == Ok(Value::Num(0.)));
        if !rate_zero {
            let text = format!("`{}` is triggered by emit, but Rate is not 0", o.name);
            let fix = "write Rate = 0 (the database default is 20)".to_string();
            msgs.push(error(o.line, text, Some(fix)));
        }
    }
}

/// Declared object of an accepted class, or an error if it is not declared.
fn target<'a>(e: &'a Effect, obj: &str, line: usize, msgs: &mut Vec<Msg>) -> Option<&'a Object> {
    let Some(o) = e.objects.iter().find(|o| o.name == obj) else {
        msgs.push(error(line, format!("`{obj}` is not declared"), None));
        return None;
    };
    // A rejected class already has its own error; its props are not checked.
    ACCEPTED.contains(&o.class_name.as_str()).then_some(o)
}

fn check_timeline(e: &Effect, msgs: &mut Vec<Msg>) {
    for ev in &e.timeline {
        if ev.t < 0. {
            msgs.push(error(ev.line, "negative time", None));
        }
        match &ev.action {
            Action::Emit { obj, n } => {
                match e.objects.iter().find(|o| o.name == *obj) {
                    None => msgs.push(error(ev.line, format!("`{obj}` is not declared"), None)),
                    Some(o) if o.class_name != "ParticleEmitter" => {
                        msgs.push(error(ev.line, "emit only applies to ParticleEmitter", None));
                    }
                    Some(_) => {}
                }
                if *n < 1 {
                    msgs.push(error(ev.line, format!("emit needs n >= 1 (got {n})"), None));
                }
            }
            Action::Set { obj, prop, value: val } => {
                if let Some(o) = target(e, obj, ev.line, msgs) {
                    check_prop(e, &o.class_name, prop, val, ev.line, msgs);
                }
            }
            Action::Tween { .. } => check_tween(e, ev.line, &ev.action, msgs),
            Action::Shake { amp, fade_in, fade_out } => {
                if !amp.is_finite() || *amp <= 0. {
                    msgs.push(error(ev.line, format!("shake needs a finite amplitude > 0 (got {amp})"), None));
                }
                for (name, v) in [("fade_in", fade_in), ("fade_out", fade_out)] {
                    if !v.is_finite() || *v < 0. {
                        msgs.push(error(ev.line, format!("shake {name} needs a finite value >= 0 (got {v})"), None));
                    }
                }
            }
        }
    }
}

fn check_tween(e: &Effect, line: usize, action: &Action, msgs: &mut Vec<Msg>) {
    let Action::Tween { obj, prop, from, to, dur, style, direction } = action else {
        return;
    };
    let Some(o) = target(e, obj, line, msgs) else {
        return;
    };
    let c = o.class_name.as_str();
    let Some(info) = schema::prop(c, prop) else {
        msgs.push(error(line, format!("{c}.{prop} does not exist"), None));
        return;
    };
    if !info.writable {
        msgs.push(error(line, format!("{c}.{prop} cannot be written by script"), None));
        return;
    }
    if !schema::tweenable(&info.ty) {
        let text = format!("tween {obj}.{prop} → type {:?}; TweenService does not animate it", info.ty);
        let fix = format!("change {prop} in the layer (over the particle's lifetime) or animate Brightness");
        msgs.push(error(line, text, Some(fix)));
        return;
    }
    for txt in [from, to] {
        if let Err(err) = parse_with_palette(&info.ty, txt, &e.palettes) {
            msgs.push(error(line, format!("tween {obj}.{prop}: {err}"), None));
        }
    }
    if !(*dur > 0.) {
        msgs.push(error(line, format!("tween {obj}.{prop}: duration must be greater than 0"), None));
    }
    // Without style/direction, the TweenInfo.new default applies: Quad, Out
    // (doc TweenInfo, 2026-12-07).
    if let Some(s) = style {
        if let Some(fix) = bad_item("EasingStyle", s) {
            msgs.push(error(line, format!("tween {obj}.{prop}: `{s}` is not an item of EasingStyle"), Some(fix)));
        }
    }
    if let Some(d) = direction {
        if let Some(fix) = bad_item("EasingDirection", d) {
            let text = format!("tween {obj}.{prop}: `{d}` is not an item of EasingDirection");
            msgs.push(error(line, text, Some(fix)));
        }
    }
}

/// Checks Num, both ends of Range, and the value (not the envelope) of SeqNum.
fn check_limit(c: &str, name: &str, l: &Limit, v: &Value, line: usize, msgs: &mut Vec<Msg>) {
    let values = match v {
        Value::Num(n) => vec![*n],
        Value::Range(a, b) => vec![*a, *b],
        Value::SeqNum(points) => points.iter().map(|p| p[1]).collect(),
        _ => return,
    };
    let out = |x: f64| l.min.is_some_and(|m| x < m) || l.max.is_some_and(|m| x > m);
    if let Some(x) = values.into_iter().find(|x| out(*x)) {
        let range = match (l.min, l.max) {
            (Some(a), Some(b)) => format!("[{a}, {b}]"),
            (Some(a), None) => format!("[{a}, ∞)"),
            (None, Some(b)) => format!("(-∞, {b}]"),
            (None, None) => "(-∞, ∞)".into(),
        };
        let text = format!("{c}.{name} = {x} out of {range}");
        msgs.push(error(line, text, Some(format!("source: {}", l.source))));
    }
}

/// Warnings from the doc (2026-12-07) about values that are valid but do not work well.
fn warnings(c: &str, read: &[(&RawProp, Value)], msgs: &mut Vec<Msg>) {
    if c == "Beam" {
        return segments_warning(read, msgs);
    }
    if c != "ParticleEmitter" {
        return;
    }
    let get = |name: &str| read.iter().find(|(p, _)| p.name == name);
    if let Some((p, Value::Num(n))) = get("Rate") {
        if *n > 100. {
            msgs.push(warning(p.line, "Rate above 100/s: on mobile the limit is 100/s"));
        }
    }
    if let Some((p, Value::Range(_, max))) = get("Lifetime") {
        if *max == 0. {
            msgs.push(warning(p.line, "Lifetime 0 emits nothing"));
        }
    }
    if let (Some((_, Value::Enum(mode))), Some((f, _))) = (get("FlipbookMode"), get("FlipbookFramerate")) {
        if mode == "OneShot" {
            let text = "FlipbookFramerate is ignored in OneShot; the speed comes from Lifetime";
            msgs.push(warning(f.line, text));
        }
    }
}

/// Beam needs n-1 segments, with n = points of Color or Transparency (doc Beam, 2026-12-07).
fn segments_warning(read: &[(&RawProp, Value)], msgs: &mut Vec<Msg>) {
    let get = |name: &str| read.iter().find(|(p, _)| p.name == name);
    let Some((p, Value::Num(seg))) = get("Segments") else {
        return;
    };
    let points = |name: &str| match get(name) {
        Some((_, Value::SeqColor(pt))) => pt.len(),
        Some((_, Value::SeqNum(pt))) => pt.len(),
        _ => 0,
    };
    let n = points("Color").max(points("Transparency"));
    if n >= 2 && *seg < (n - 1) as f64 {
        let text = format!(
            "Beam.Segments = {seg} < {} (Color/Transparency points - 1); doc Beam: needs n-1 segments",
            n - 1
        );
        msgs.push(warning(p.line, &text));
    }
}

/// Style warnings for the effect (check layer 3): anime wants hard frame cuts, realistic wants
/// blended frames, cartoon wants Size that grows past and comes back, pixel wants whole steps
/// (creation/styles/*.md). They never become errors.
fn style_warnings(e: &Effect, o: &Object, read: &[(&RawProp, Value)], msgs: &mut Vec<Msg>) {
    let get = |name: &str| read.iter().find(|(p, _)| p.name == name);
    match e.style.as_ref().map(|(name, _)| name.as_str()) {
        Some("anime") if o.class_name == "ParticleEmitter" => {
            if let Some((p, Value::Bool(true))) = get("FlipbookBlendFrames") {
                let text = "style anime: FlipbookBlendFrames = true blends the frames (anime wants hard cuts)";
                msgs.push(warning(p.line, text));
            }
        }
        Some("realistic") if o.class_name == "ParticleEmitter" => {
            let with_flipbook = matches!(get("FlipbookLayout"), Some((_, Value::Enum(l))) if l != "None");
            let blend = matches!(get("FlipbookBlendFrames"), Some((_, Value::Bool(true))));
            if with_flipbook && !blend {
                let text = "style realistic: flipbook without FlipbookBlendFrames = true (realistic wants blended frames)";
                msgs.push(warning(o.line, text));
            }
        }
        Some("cartoon") if o.role.as_deref() == Some("core") => {
            if let Some((p, Value::SeqNum(pts))) = get("Size") {
                if no_overshoot(pts) {
                    let text = "style cartoon: core Size does not go past its final size (cartoon wants it to grow past and come back)";
                    msgs.push(warning(p.line, text));
                }
            }
        }
        Some("pixel") if o.class_name == "ParticleEmitter" => {
            if let Some((p, Value::Bool(true))) = get("FlipbookBlendFrames") {
                let text = "style pixel: FlipbookBlendFrames = true blends the frames (pixel wants whole steps)";
                msgs.push(warning(p.line, text));
            }
        }
        _ => {}
    }
}

/// Size sequence with no middle point above the last one, and not constant.
fn no_overshoot(pts: &[[f64; 3]]) -> bool {
    let Some(last) = pts.last() else { return false };
    let constant = pts.iter().all(|p| p[1] == last[1]);
    let overshoots = pts.len() > 2 && pts[1..pts.len() - 1].iter().any(|p| p[1] > last[1]);
    !constant && !overshoots
}

/// Candidate with the smallest edit distance (the first one, on a tie).
fn closest<'a>(name: &str, cands: impl Iterator<Item = &'a str>) -> Option<(&'a str, usize)> {
    cands.map(|c| (c, distance(name, c))).min_by_key(|(_, d)| *d)
}

/// Levenshtein distance, with a single row of the table.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let before_swap = row[j + 1];
            row[j + 1] = if ca == *cb {
                prev
            } else {
                1 + prev.min(row[j]).min(before_swap)
            };
            prev = before_swap;
        }
    }
    row[b.len()]
}

pub fn format(file: &str, msgs: &[Msg]) -> String {
    let mut s = String::new();
    for m in msgs {
        let label = match m.level {
            Level::Error => "ERROR",
            Level::Warning => "WARN ",
        };
        s.push_str(&format!("{label} {file}:{}  {}\n", m.line, m.text));
        if let Some(c) = &m.fix {
            s.push_str(&format!("      Fix: {c}\n"));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLASH: &str = include_str!("../examples/slash_m0.glint");
    const ERRORS: &str = include_str!("../examples/errors_m0.glint");
    const HEAD: &str = "effect x\nAttachment a on root\n";

    /// Props on one line (line 3) of a ParticleEmitter `c` on Attachment `a`.
    fn with_props(props: &str) -> Vec<Msg> {
        check(&format!("{HEAD}layer c: ParticleEmitter in a {{ {props} }}"))
    }

    fn has(msgs: &[Msg], level: Level, line: usize, text: &str) -> bool {
        msgs.iter()
            .any(|m| m.level == level && m.line == line && m.text.contains(text))
    }

    fn fix_in(msgs: &[Msg], line: usize, text: &str) -> Option<String> {
        msgs.iter()
            .find(|m| m.line == line && m.text.contains(text))
            .and_then(|m| m.fix.clone())
    }

    #[test]
    fn slash_m0_is_clean() {
        assert!(check(SLASH).is_empty(), "{:?}", check(SLASH));
    }

    #[test]
    fn errors_m0_points_at_each_kind() {
        let m = check(ERRORS);
        assert!(has(&m, Level::Error, 5, "anchor `palm` does not exist"));
        assert!(fix_in(&m, 8, "does not exist").unwrap().contains("SpreadAngle"));
        assert!(has(&m, Level::Error, 9, "is deprecated"));
        assert!(fix_in(&m, 9, "deprecated").unwrap().contains("SpreadAngle"));
        assert!(fix_in(&m, 10, "is not an item").unwrap().contains("Grid4x4"));
        assert!(has(&m, Level::Error, 11, "LightInfluence = 2 out of"));
        assert!(has(&m, Level::Error, 12, "first time"));
        assert!(has(&m, Level::Error, 13, "Rate = 500 out of"));
        assert!(has(&m, Level::Error, 14, "minimum greater than maximum"));
        assert!(has(&m, Level::Error, 16, "`nothing`"));
        assert!(has(&m, Level::Error, 17, "outside Glint's scope"));
    }

    #[test]
    fn syntax_error_stops_there() {
        let m = check("Attachment a on root");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].level, Level::Error);
        assert!(m[0].text.contains("missing `effect <name>`"));
    }

    #[test]
    fn class_outside_scope() {
        let m = check("effect x\nFire f in a");
        assert!(has(&m, Level::Error, 2, "outside Glint's scope"));
    }

    #[test]
    fn unknown_class_suggests_accepted() {
        let m = check("effect x\nParticel p in a");
        assert!(has(&m, Level::Error, 2, "class Particel does not exist in Roblox"));
        assert_eq!(fix_in(&m, 2, "does not exist").as_deref(), Some("did you mean `ParticleEmitter`?"));
        let m = check("effect x\nPointlite f in a");
        assert_eq!(fix_in(&m, 2, "does not exist").as_deref(), Some("did you mean `PointLight`?"));
    }

    #[test]
    fn rejected_class_skips_props() {
        let m = check("effect x\nParticel p in a { NotThere = 1 }");
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn unknown_anchor_lists_the_right_ones() {
        let m = check("effect x\nAttachment a on palm");
        assert!(has(&m, Level::Error, 2, "anchor `palm` does not exist"));
        assert!(fix_in(&m, 2, "anchor").unwrap().contains("root"));
    }

    #[test]
    fn invalid_position() {
        let m = check("effect x\nAttachment a on root at (1, 2)");
        assert!(has(&m, Level::Error, 2, "position of a"));
    }

    #[test]
    fn invalid_rotation() {
        let m = check("effect x
Attachment a on root at (1, 2, 3) rot (0, 90)");
        assert!(has(&m, Level::Error, 2, "rotation of a"));
        let m = check("effect x
Attachment a on root at (1, 2, 3) rot (0, 0, 90)");
        assert!(!m.iter().any(|x| x.text.contains("rotation")));
    }

    #[test]
    fn rot_only_on_attachment_and_part() {
        let m = check("effect x
Highlight h on root at (0, 1, 0) rot (0, 0, 90)");
        assert!(has(&m, Level::Error, 2, "Highlight does not use `rot (rx, ry, rz)`"));
    }

    #[test]
    fn parent_that_is_not_attachment() {
        let m = check("effect x\nAttachment a on root\nlayer c: ParticleEmitter in none");
        assert!(has(&m, Level::Error, 3, "`none`"));
    }

    #[test]
    fn variant_in_checks_the_attachment() {
        let m = check(&format!("{HEAD}layer c: ParticleEmitter in a\nlayer d: variant c in none"));
        assert!(has(&m, Level::Error, 4, "parent of ParticleEmitter must be a declared Attachment or Part: `none`"));
    }

    #[test]
    fn variant_in_existing_attachment_passes() {
        let m = check(&format!("{HEAD}layer c: ParticleEmitter in a\nlayer d: variant c in a"));
        assert!(!m.iter().any(|x| x.line == 4), "{m:?}");
    }

    #[test]
    fn parent_that_is_a_layer_does_not_work() {
        let m = check(&format!("{HEAD}layer c: ParticleEmitter in a\nlayer d: ParticleEmitter in c"));
        assert!(has(&m, Level::Error, 4, "`c`"));
    }

    #[test]
    fn unknown_prop_suggests_close() {
        let m = with_props("SpreadAngel = (15, 120)");
        assert!(has(&m, Level::Error, 3, "ParticleEmitter.SpreadAngel does not exist"));
        assert!(fix_in(&m, 3, "does not exist").unwrap().contains("SpreadAngle"));
    }

    #[test]
    fn unknown_prop_far_has_no_suggestion() {
        let m = with_props("Zzzzzzzz = 1");
        assert!(has(&m, Level::Error, 3, "does not exist"));
        assert_eq!(fix_in(&m, 3, "does not exist"), None);
    }

    #[test]
    fn deprecated_prop_with_replacement() {
        let m = with_props("VelocitySpread = 30");
        assert!(has(&m, Level::Error, 3, "is deprecated"));
        assert!(fix_in(&m, 3, "deprecated").unwrap().contains("SpreadAngle"));
    }

    #[test]
    fn prop_not_writable() {
        let m = check("effect x\nAttachment a on root { WorldRotation = (0,0,0) }");
        assert!(has(&m, Level::Error, 2, "cannot be written by script"));
    }

    #[test]
    fn prop_repeated() {
        let m = with_props("Rate = 1, Rate = 2");
        assert!(has(&m, Level::Error, 3, "Rate repeated"));
    }

    #[test]
    fn invalid_value() {
        let m = with_props("Size = [0.1:6, 1:8]");
        assert!(has(&m, Level::Error, 3, "first time"));
    }

    #[test]
    fn invalid_enum_item() {
        let m = with_props("FlipbookLayout = Grid5x5");
        assert!(has(&m, Level::Error, 3, "`Grid5x5` is not an item of ParticleFlipbookLayout"));
        assert!(fix_in(&m, 3, "is not an item").unwrap().contains("Grid4x4"));
    }

    #[test]
    fn number_limit() {
        let m = with_props("LightInfluence = 2");
        assert!(has(&m, Level::Error, 3, "LightInfluence = 2 out of [0, 1]"));
        assert!(fix_in(&m, 3, "out of").unwrap().starts_with("source: "));
    }

    #[test]
    fn range_limit_with_max_only() {
        let m = with_props("Lifetime = 1..25");
        assert!(has(&m, Level::Error, 3, "Lifetime = 25 out of (-∞, 20]"));
    }

    #[test]
    fn sequence_limit_checks_value_not_envelope() {
        assert!(with_props("Transparency = [0:0~5, 1:0.5]").is_empty());
        let m = with_props("Transparency = [0:0, 1:2]");
        assert!(has(&m, Level::Error, 3, "Transparency = 2 out of [0, 1]"));
    }

    #[test]
    fn warning_rate_above_100() {
        let m = with_props("Rate = 500");
        assert!(has(&m, Level::Error, 3, "Rate = 500 out of"));
        assert!(has(&m, Level::Warning, 3, "Rate above 100/s"));
        assert!(with_props("Rate = 100").is_empty());
    }

    #[test]
    fn warning_lifetime_zero() {
        let m = with_props("Lifetime = 0");
        assert!(has(&m, Level::Warning, 3, "Lifetime 0 emits nothing"));
    }

    #[test]
    fn warning_framerate_in_oneshot() {
        let m = with_props("FlipbookMode = OneShot, FlipbookFramerate = 20");
        assert!(has(&m, Level::Warning, 3, "FlipbookFramerate is ignored in OneShot"));
        assert!(with_props("FlipbookFramerate = 20").is_empty());
    }

    /// Effect with `style {style}` on line 2, an anchor on line 3 and a ParticleEmitter `c` on line 4 with `props`.
    fn with_style(style: &str, props: &str) -> Vec<Msg> {
        // `check_with(.., true)`: the test does not depend on `.glint/config` in the working directory.
        check_with(&format!("effect x\n  style {style}\nAttachment a on root\nlayer c: ParticleEmitter in a {{ {props} }}"), true)
    }

    #[test]
    fn style_anime_blend_on_prop_line() {
        let m = with_style("anime", "FlipbookBlendFrames = true");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(has(&m, Level::Warning, 4, "style anime: FlipbookBlendFrames = true blends the frames"));
        assert!(with_style("anime", "FlipbookBlendFrames = false").is_empty());
    }

    #[test]
    fn style_realistic_flipbook_without_blend_on_object_line() {
        let m = with_style("realistic", "FlipbookLayout = Grid4x4");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(has(&m, Level::Warning, 4, "style realistic: flipbook without FlipbookBlendFrames = true"));
        assert!(with_style("realistic", "FlipbookLayout = Grid4x4, FlipbookBlendFrames = true").is_empty());
        assert!(with_style("realistic", "FlipbookLayout = None").is_empty());
        assert!(with_style("realistic", "Rate = 5").is_empty());
    }

    #[test]
    fn style_warns_only_for_its_style() {
        assert!(with_props("FlipbookBlendFrames = true").is_empty());
        assert!(with_style("free", "FlipbookBlendFrames = true").is_empty());
        assert!(with_style("free", "FlipbookLayout = Grid4x4").is_empty());
    }

    #[test]
    fn format_text() {
        let msgs = vec![error(8, "x", Some("y".into())), warning(9, "z")];
        assert_eq!(
            format("a.glint", &msgs),
            "ERROR a.glint:8  x\n      Fix: y\nWARN  a.glint:9  z\n"
        );
    }

    #[test]
    fn levenshtein() {
        assert_eq!(distance("Particle", "ParticleEmitter"), 7);
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("kitten", "sitting"), 3);
    }

    const ERRORS_M1: &str = include_str!("../examples/errors_m1.glint");
    const SLASH_M1: &str = include_str!("../examples/slash.glint");

    /// Replaces line `n` (1-based) with an empty one, so the other lines keep their number.
    fn without_line(source: &str, n: usize) -> String {
        source
            .lines()
            .enumerate()
            .map(|(i, l)| if i + 1 == n { "" } else { l })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Source with an effect, an anchor `a` and the given body.
    fn with_body(body: &str) -> String {
        format!("effect x\nAttachment a on root\n{body}")
    }

    #[test]
    fn slash_m1_is_clean() {
        assert!(check(SLASH_M1).is_empty(), "{:?}", check(SLASH_M1));
    }

    #[test]
    fn errors_m1_syntax_stops_at_line_15() {
        let m = check(ERRORS_M1);
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!(m[0].line, 15);
        assert_eq!(m[0].level, Level::Error);
    }

    #[test]
    fn errors_m1_points_at_each_kind() {
        let m = check(&without_line(ERRORS_M1, 15));
        assert!(has(&m, Level::Error, 3, "style `gothic` does not exist"));
        assert!(fix_in(&m, 3, "style").unwrap().contains("anime, realistic, cartoon, pixel or free"));
        assert!(has(&m, Level::Error, 12, "color `blue.5` does not exist (palette blue has 2 colors)"));
        assert!(has(&m, Level::Error, 14, "texture `nothing` is not declared"));
        assert!(has(&m, Level::Error, 14, "`smoke` is triggered by emit, but Rate is not 0"));
        assert!(fix_in(&m, 14, "triggered").unwrap().contains("Rate = 0"));
        assert!(has(&m, Level::Error, 16, "parent of PointLight"));
        assert!(has(&m, Level::Error, 20, "emit only applies to ParticleEmitter"));
        assert!(has(&m, Level::Error, 21, "tween core.Transparency → type NumberSequence; TweenService does not animate it"));
        assert!(fix_in(&m, 21, "does not animate").unwrap().contains("animate Brightness"));
        assert!(has(&m, Level::Error, 22, "`Wobbly` is not an item of EasingStyle"));
        assert!(has(&m, Level::Error, 23, "negative time"));
        assert!(has(&m, Level::Error, 23, "emit needs n >= 1"));
    }

    #[test]
    fn shake_checks_amplitude_and_fades() {
        let base = with_body("PointLight f in a { Brightness = 0 }
per hit {
  timeline {
");
        assert!(check(&format!("{base}    0.05 shake 0.2 0.2 0.5
  }}
}}")).is_empty());
        // Lines: 1 effect, 2 Attachment, 3 PointLight, 4 per hit, 5 timeline, 6 shake.
        let m = check(&format!("{base}    0.05 shake -0.2 0.2 0.5
  }}
}}"));
        assert!(has(&m, Level::Error, 6, "shake needs a finite amplitude > 0 (got -0.2)"));
        let m = check(&format!("{base}    0.05 shake 0 0.2 0.5
  }}
}}"));
        assert!(has(&m, Level::Error, 6, "amplitude > 0 (got 0)"));
        let m = check(&format!("{base}    0.05 shake 0.2 -0.1 0.5
  }}
}}"));
        assert!(has(&m, Level::Error, 6, "shake fade_in needs a finite value >= 0 (got -0.1)"));
        let m = check(&format!("{base}    0.05 shake 0.2 0.2 inf
  }}
}}"));
        assert!(has(&m, Level::Error, 6, "shake fade_out needs a finite value >= 0"));
    }

    #[test]
    fn styles_accepted() {
        for style in ["anime", "realistic", "cartoon", "pixel", "free"] {
            assert!(check(&format!("effect x\n  style {style}")).is_empty(), "{style}");
        }
        let m = check("effect x\n  style gotico");
        assert!(has(&m, Level::Error, 2, "style `gotico` does not exist"));
    }

    /// Effect with `style` on line 2, an anchor on line 3 and a ParticleEmitter `core` on line 4 with `props`.
    fn with_core(style: &str, props: &str) -> Vec<Msg> {
        check(&format!("effect x\n  style {style}\nAttachment a on root\nlayer core: ParticleEmitter in a {{ {props} }}"))
    }

    #[test]
    fn style_cartoon_size_without_overshoot_on_prop_line() {
        let m = with_core("cartoon", "Size = [0:1, 1:3]");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(has(&m, Level::Warning, 4, "style cartoon: core Size does not go past its final size"));
        assert!(with_core("cartoon", "Size = [0:1, 0.3:5, 1:3]").is_empty());
        assert!(with_core("cartoon", "Size = 3").is_empty());
        assert!(with_core("cartoon", "Size = [0:2, 1:2]").is_empty());
    }

    #[test]
    fn style_cartoon_warns_only_on_core() {
        assert!(with_style("cartoon", "Size = [0:1, 1:3]").is_empty());
        assert!(with_style("pixel", "Size = [0:1, 1:3]").is_empty());
    }

    #[test]
    fn style_pixel_blend_on_prop_line() {
        let m = with_style("pixel", "FlipbookBlendFrames = true");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(has(&m, Level::Warning, 4, "style pixel: FlipbookBlendFrames = true blends the frames"));
        assert!(with_style("pixel", "FlipbookBlendFrames = false").is_empty());
        assert!(with_style("pixel", "FlipbookLayout = Grid4x4").is_empty());
    }

    #[test]
    fn point_light_only_with_attachment() {
        assert!(check(&with_body("PointLight f in a { Brightness = 1 }")).is_empty());
        let m = check(&with_body("layer c: ParticleEmitter in a { Rate = 0 }\nPointLight f in c"));
        assert!(has(&m, Level::Error, 4, "parent of PointLight must be a declared Attachment or Part: `c`"));
    }

    #[test]
    fn palette_resolves_and_fails() {
        let base = "effect x\npalette blue = #FFFFFF, #7FD4FF\nAttachment a on root\n";
        assert!(check(&format!("{base}layer c: ParticleEmitter in a {{ Color = blue.2 }}")).is_empty());
        let m = check(&format!("{base}layer c: ParticleEmitter in a {{ Color = [0:blue.1, 1:blue.9] }}"));
        assert!(has(&m, Level::Error, 4, "color `blue.9` does not exist"));
        let m = check(&with_body("layer c: ParticleEmitter in a { Color = foo.1 }"));
        assert!(has(&m, Level::Error, 3, "palette `foo` is not declared"));
    }

    #[test]
    fn declared_texture_ok() {
        let base = "effect x\ntexture cut = tex/cut.glint\nAttachment a on root\n";
        assert!(check(&format!("{base}layer c: ParticleEmitter in a {{ Texture = cut }}")).is_empty());
        let m = check(&format!("{base}layer c: ParticleEmitter in a {{ Texture = other }}"));
        assert!(has(&m, Level::Error, 4, "texture `other` is not declared"));
    }

    #[test]
    fn texture_layer_checks_only_the_name() {
        let base = "effect x\ntexture cut = tex/cut.glint\nAttachment a on root\n";
        // The layer `glow` is only checked in run; here the name `cut` is what matters.
        assert!(check(&format!("{base}layer c: ParticleEmitter in a {{ Texture = cut.glow }}")).is_empty());
        let m = check(&format!("{base}layer c: ParticleEmitter in a {{ Texture = none.glow }}"));
        assert!(has(&m, Level::Error, 4, "texture `none` is not declared"));
        let m = check(&format!("{base}layer c: ParticleEmitter in a {{ Texture = cut.glow.x }}"));
        assert!(has(&m, Level::Error, 4, "Texture"), "{m:?}");
    }

    #[test]
    fn rate_missing_on_triggered() {
        let m = check(&with_body(
            "layer c: ParticleEmitter in a { Lifetime = 1 }\nper hit {\n  timeline {\n    0 emit c 1\n  }\n}",
        ));
        assert!(has(&m, Level::Error, 3, "`c` is triggered by emit, but Rate is not 0"));
    }

    #[test]
    fn set_in_timeline_checks_as_prop() {
        let base = with_body("PointLight f in a { Brightness = 0 }\nper hit {\n  timeline {\n");
        assert!(check(&format!("{base}    0.1 set f.Brightness = 2\n  }}\n}}")).is_empty());
        let m = check(&format!("{base}    0.1 set f.Missing = 2\n    0.2 set g.Brightness = 2\n  }}\n}}"));
        assert!(has(&m, Level::Error, 6, "PointLight.Missing does not exist"));
        assert!(has(&m, Level::Error, 7, "`g` is not declared"));
    }

    #[test]
    fn tween_color_goes_through_palette() {
        let base = "effect x\npalette blue = #FFFFFF, #7FD4FF\nAttachment a on root\nPointLight f in a { Color = blue.1 }\nper hit {\n  timeline {\n";
        assert!(check(&format!("{base}    0 tween f.Color blue.1 -> blue.2 0.1\n  }}\n}}")).is_empty());
        let m = check(&format!("{base}    0 tween f.Color blue.1 -> blue.7 0.1\n  }}\n}}"));
        assert!(has(&m, Level::Error, 7, "color `blue.7` does not exist"));
    }

    #[test]
    fn tween_invalid_duration_and_style() {
        let base = with_body("PointLight f in a { Brightness = 0 }\nper hit {\n  timeline {\n");
        // Lines: 1 effect, 2 Attachment, 3 PointLight, 4 per hit, 5 timeline, 6 tween.
        let m = check(&format!("{base}    0 tween f.Brightness 0 -> 1 0\n  }}\n}}"));
        assert!(has(&m, Level::Error, 6, "duration must be greater than 0"));
        let m = check(&format!("{base}    0 tween f.Brightness 0 -> 1 0.1 Quad Sideways\n  }}\n}}"));
        assert!(has(&m, Level::Error, 6, "`Sideways` is not an item of EasingDirection"));
        assert!(fix_in(&m, 6, "Sideways").unwrap().contains("InOut"));
    }

    #[test]
    fn tweenable_only_for_animatable_props() {
        let base = with_body("PointLight f in a { Brightness = 0 }\nper hit {\n  timeline {\n");
        let m = check(&format!("{base}    0 tween f.Missing 0 -> 1 0.1\n  }}\n}}"));
        assert!(has(&m, Level::Error, 6, "PointLight.Missing does not exist"));
    }

    #[test]
    fn time_and_emit_on_non_emitter() {
        let m = check(&with_body("PointLight f in a\nper hit {\n  timeline {\n    0 emit f 0\n  }\n}"));
        assert!(has(&m, Level::Error, 6, "emit only applies to ParticleEmitter"));
        assert!(has(&m, Level::Error, 6, "emit needs n >= 1 (got 0)"));
    }

    const MILESTONE2: &str = include_str!("../examples/milestone2.glint");

    /// Beam `b` on line 3, on top of Attachment `a` (line 2), with extra `props`.
    fn with_beam(props: &str) -> Vec<Msg> {
        check(&format!("effect x\nAttachment a on root\nBeam b in a {{ Attachment0 = a, Attachment1 = a, {props} }}"))
    }

    /// Trail `t` on line 3, on top of Attachment `a` (line 2), with extra `props`.
    fn with_trail(props: &str) -> Vec<Msg> {
        check(&format!("effect x\nAttachment a on root\nTrail t in a {{ Attachment0 = a, Attachment1 = a, {props} }}"))
    }

    #[test]
    fn milestone2_is_clean() {
        assert!(check(MILESTONE2).is_empty(), "{:?}", check(MILESTONE2));
    }

    #[test]
    fn milestone2_classes_have_right_parents() {
        let source = "effect x\nAttachment a on root\nPart p on root\nParticleEmitter e in a\nPointLight l in p\n\
            Beam b in a { Attachment0 = a, Attachment1 = a }\nTrail t in p { Attachment0 = a, Attachment1 = a }\n\
            Highlight h on target\nSpecialMesh m in p\nDecal d in p\n\
            ColorCorrectionEffect c on camera\nBloomEffect g on camera";
        let m = check(source);
        assert!(m.is_empty(), "{m:?}");
    }

    #[test]
    fn parent_of_each_milestone2_class() {
        assert!(check("effect x\nPart p in a").iter().any(|m| m.line == 2 && m.text == "Part is not `in` a"));
        let m = check("effect x\nPart p in a");
        assert!(fix_in(&m, 2, "is not").unwrap().contains("on root"));
        let m = check("effect x\nAttachment a on camera");
        assert!(has(&m, Level::Error, 2, "Attachment is not on `camera`"));
        assert!(check("effect x\nPart p on root\nAttachment a in p").is_empty());
        assert!(check("effect x\nHighlight h on root").is_empty());
        let m = check("effect x\nHighlight h on camera");
        assert!(has(&m, Level::Error, 2, "Highlight is not on `camera`"));
        let m = check("effect x\nBloomEffect g on root");
        assert!(has(&m, Level::Error, 2, "BloomEffect is not on `root`"));
        assert!(fix_in(&m, 2, "is not").unwrap().contains("on camera"));
        let m = check("effect x\nColorCorrectionEffect c in a");
        assert!(has(&m, Level::Error, 2, "ColorCorrectionEffect is not `in` a"));
        let m = check("effect x\nAttachment a on root\nSpecialMesh m in a");
        assert!(has(&m, Level::Error, 3, "parent of SpecialMesh must be a declared Part: `a`"));
        assert!(fix_in(&m, 3, "parent of").unwrap().contains("in Part"));
        let m = check("effect x\nBeam b on root");
        assert!(has(&m, Level::Error, 2, "Beam is not on `root`"));
        let m = check("effect x\nHighlight h on root at (0, 1, 0)");
        assert!(has(&m, Level::Error, 2, "Highlight does not use `at (x, y, z)`"));
    }

    #[test]
    fn beam_and_trail_need_attachment0_and_1() {
        let m = check("effect x\nAttachment a on root\nBeam b in a { Attachment0 = a }");
        assert!(has(&m, Level::Error, 3, "Beam b without Attachment1"));
        assert!(fix_in(&m, 3, "without Attachment1").unwrap().contains("data/doc_m2.md"));
        let m = check("effect x\nAttachment a on root\nTrail t in a");
        assert!(has(&m, Level::Error, 3, "Trail t without Attachment0"));
        assert!(has(&m, Level::Error, 3, "Trail t without Attachment1"));
    }

    #[test]
    fn beam_attachment_and_adornee_point_to_right_class() {
        let base = "effect x\nAttachment a on root\nPart p on root\n";
        let m = check(&format!("{base}Beam b in a {{ Attachment0 = a, Attachment1 = p }}"));
        assert!(has(&m, Level::Error, 4, "Beam.Attachment1 must be a declared Attachment: `p` is Part"));
        let m = check("effect x\nAttachment a on root\nBeam b in a { Attachment0 = a, Attachment1 = none }");
        assert!(has(&m, Level::Error, 3, "`none` is not declared"));
        assert!(check(&format!("{base}Highlight h on target {{ Adornee = p }}")).is_empty());
        let m = check(&format!("{base}Highlight h on target {{ Adornee = a }}"));
        assert!(has(&m, Level::Error, 4, "Highlight.Adornee must be a declared Part: `a` is Attachment"));
    }

    #[test]
    fn milestone2_limits_with_source() {
        let m = with_beam("LightInfluence = 2");
        assert!(has(&m, Level::Error, 3, "Beam.LightInfluence = 2 out of [0, 1]"));
        assert!(fix_in(&m, 3, "out of").unwrap().contains("data/doc_m2.md"));
        assert!(has(&with_beam("Brightness = 10001"), Level::Error, 3, "Beam.Brightness = 10001 out of [0, 10000]"));
        assert!(has(&with_trail("Lifetime = 0.005"), Level::Error, 3, "Trail.Lifetime = 0.005 out of [0.01, 20]"));
        assert!(has(&with_trail("Lifetime = 25"), Level::Error, 3, "Trail.Lifetime = 25 out of [0.01, 20]"));
        assert!(has(&with_trail("WidthScale = [0:1, 1:2]"), Level::Error, 3, "Trail.WidthScale = 2 out of [0, 1]"));
        let m = check("effect x\nHighlight h on target { FillTransparency = 1.5 }");
        assert!(has(&m, Level::Error, 2, "Highlight.FillTransparency = 1.5 out of [0, 1]"));
        let m = check("effect x\nBloomEffect g on camera { Threshold = 2 }");
        assert!(has(&m, Level::Error, 2, "BloomEffect.Threshold = 2 out of [0, 1]"));
        let m = check("effect x\nAttachment a on root\nPart p on root\nDecal d in p { Transparency = 2 }");
        assert!(has(&m, Level::Error, 4, "Decal.Transparency = 2 out of [0, 1]"));
    }

    #[test]
    fn beam_segments_below_points_minus_one_warns() {
        let colors = "Color = [0:#FFFFFF, 0.5:#FFFFFF, 1:#FFFFFF]";
        let m = with_beam(&format!("Segments = 1, {colors}"));
        assert!(has(&m, Level::Warning, 3, "Beam.Segments = 1 < 2"));
        assert!(with_beam(&format!("Segments = 2, {colors}")).is_empty());
    }

    #[test]
    fn more_than_255_highlights_error() {
        let source = |n: usize| {
            let hs: String = (1..=n).map(|i| format!("Highlight h{i} on target\n")).collect();
            format!("effect x\n{hs}")
        };
        assert!(check(&source(255)).is_empty());
        let m = check(&source(256));
        assert!(has(&m, Level::Error, 257, "256 Highlight: more than 255"));
    }

    #[test]
    fn set_enabled_on_any_class() {
        let base = "effect x\nAttachment a on root\nBeam b in a { Attachment0 = a, Attachment1 = a }\nHighlight h on target\nper hit {\n  timeline {\n";
        assert!(check(&format!("{base}    0 set b.Enabled = false, set h.Enabled = false\n  }}\n}}")).is_empty());
        let m = check(&format!("{base}    0 set b.Enabled = 2\n  }}\n}}"));
        assert!(has(&m, Level::Error, 7, "Beam.Enabled: expected true or false"));
        let m = check(&format!("{base}    0 set a.Enabled = false\n  }}\n}}"));
        assert!(has(&m, Level::Error, 7, "Attachment.Enabled does not exist"));
    }

    #[test]
    fn scope_says_milestone2() {
        let m = check("effect x\nFire f in a");
        assert!(has(&m, Level::Error, 2, "(milestone 2: ParticleEmitter, Attachment, PointLight, Beam"));
    }

    const SOLID: &str = "effect x\nmesh wave = ring(radius = 1, thickness = 0.2)\n\
        MeshPart w on root at (0, 2, -5) { Mesh = wave, Material = Neon, Color = #7FD4FF, Size = (4, 0.8, 4), Transparency = 0 }";

    #[test]
    fn solid_mesh_example_is_clean() {
        assert!(check(SOLID).is_empty(), "{:?}", check(SOLID));
    }

    #[test]
    fn meshpart_in_follows_part_rule() {
        let m = check("effect x\nmesh wave = ring()\nPart p on root\nMeshPart w in p { Mesh = wave }");
        assert!(has(&m, Level::Error, 4, "MeshPart is not `in` p"), "{m:?}");
        let p = check("effect x\nPart q on root\nPart r in q");
        assert!(has(&p, Level::Error, 3, "Part is not `in` q"), "{p:?}");
    }

    #[test]
    fn mesh_shape_and_parameter_checked_on_its_line() {
        let m = check("effect x\nmesh cube = box(radius = 1)");
        assert!(has(&m, Level::Error, 2, "unknown shape 'box'"), "{m:?}");
        let m = check("effect x\nmesh wave = ring(depth = 1)");
        assert!(has(&m, Level::Error, 2, "unknown parameter 'depth' for ring"), "{m:?}");
    }

    #[test]
    fn meshpart_mesh_must_be_declared_and_present() {
        let m = check(&SOLID.replace("Mesh = wave", "Mesh = nope"));
        assert!(has(&m, Level::Error, 3, "mesh `nope` is not declared"), "{m:?}");
        let m = check(&SOLID.replace("Mesh = wave, ", ""));
        assert!(has(&m, Level::Error, 3, "MeshPart w without Mesh"), "{m:?}");
    }

    #[test]
    fn heavy_mesh_warns_with_glint_decision_source() {
        let m = check("effect x\nmesh big = sphere(segments = 200, rings = 100)");
        assert!(
            has(&m, Level::Warning, 2, "Glint decision: effect meshes stay light: mesh `big` has"),
            "{m:?}"
        );
        assert!(!m.iter().any(|x| x.level == Level::Error), "{m:?}");
    }

    #[test]
    fn default_ring_does_not_warn_about_triangles() {
        let m = check("effect x\nmesh wave = ring()");
        assert!(m.is_empty(), "{m:?}");
    }

    #[test]
    fn meshpart_unknown_property_errors() {
        let m = check(&SOLID.replace("Transparency = 0", "Foo = 1"));
        assert!(has(&m, Level::Error, 3, "MeshPart.Foo does not exist"), "{m:?}");
    }

    #[test]
    fn meshpart_anchors_match_part() {
        let m = check("effect x\nmesh wave = ring()\nMeshPart w on camera { Mesh = wave }");
        assert!(has(&m, Level::Error, 3, "MeshPart is not on `camera`"), "{m:?}");
        let m = check("effect x\nmesh wave = ring()\nMeshPart w on root { Mesh = wave }");
        assert!(m.is_empty(), "{m:?}");
    }
}
