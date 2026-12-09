//! Return path: reads the .rbxmx that `export --rbxmx` writes and writes the .glint.
//! Only the props that differ from the database default come in. The timeline is not in the model: the
//! ModuleScript becomes a comment. An anchor is the Part `Anchor_<x>` that export writes; a Part without an
//! anchor comes out in `world` with the position it had in the model.
//!
//! An object whose parent did not come into the .glint is also left out, with a warning. As a safety net, the
//! final .glint goes through `check`: if it comes out with an Error, the import refuses (exit 1) instead of writing.
//!
//! `ACCEPTED` and `OBJECT_ANCHORS` are copies of the check's lists (private there).

use std::collections::{HashMap, HashSet};

use rbx_dom_weak::types::{Ref, Variant};
use rbx_dom_weak::{ustr, Instance, WeakDom};
use rbx_reflection_database::get_bundled;

use crate::check;
use crate::schema::Type;
use crate::export;
use crate::sim::{self, M3};

const ACCEPTED: [&str; 11] = [
    "ParticleEmitter",
    "Attachment",
    "PointLight",
    "Beam",
    "Trail",
    "Highlight",
    "Part",
    "SpecialMesh",
    "Decal",
    "ColorCorrectionEffect",
    "BloomEffect",
];

/// Object anchors of the check (`camera` is only for screen effects).
const OBJECT_ANCHORS: [&str; 6] = ["root", "hand", "weapon.base", "weapon.tip", "target", "world"];

/// Lines of an object: the support Attachment (only when an emitter has no Attachment as parent) and the
/// header, which receives the props.
struct Header {
    support: Option<String>,
    head: String,
}

/// Text of the .glint and the warnings (they go to stderr). `file` is the name that becomes `effect` when the
/// model has no root Folder. Err = a name that is not an identifier, or a .glint that would come out with an
/// Error from the check: the whole model is refused, because there is no valid file to write.
pub fn glint(dom: &WeakDom, file: &str) -> Result<(String, Vec<String>), String> {
    let mut warnings = Vec::new();
    let mut all: Vec<&Instance> = Vec::new();
    walk(dom, dom.root(), &mut all);

    let name = children(dom, dom.root())
        .into_iter()
        .find(|i| i.class.as_str() == "Folder")
        .map_or_else(|| file.to_string(), |i| i.name.clone());
    if !name_ok(&name) {
        return Err(format!("effect `{name}` is not an identifier (letters, digits and _)"));
    }

    let mut used: HashSet<String> = all.iter().map(|i| i.name.clone()).collect();
    let names: HashMap<Ref, &str> = all.iter().map(|&i| (i.referent(), i.name.as_str())).collect();
    let mut scripts: Vec<&str> = Vec::new();
    let mut objects: Vec<&Instance> = Vec::new();
    for &i in &all {
        match i.class.as_str() {
            "Folder" => {}
            "ModuleScript" => scripts.push(i.name.as_str()),
            // Parts `Anchor_<x>` are only the model's anchor point, not objects.
            "Part" if i.name.starts_with("Anchor_") => {
                let anchor = &i.name["Anchor_".len()..];
                if !OBJECT_ANCHORS.contains(&anchor) {
                    warnings.push(format!(
                        "{} is not a Glint anchor (root, hand, weapon.base, weapon.tip, target or world); what is in it was left out",
                        i.name
                    ));
                }
            }
            _ => objects.push(i),
        }
    }

    // `all` is in tree order (parent before child), so each parent has already been decided.
    let mut emitted: HashSet<Ref> = HashSet::new();
    let mut headers: Vec<(&Instance, Option<Header>)> = Vec::new();
    for i in objects {
        let header = header_of(dom, i, &emitted, &mut used, &mut warnings)?;
        if header.is_some() {
            emitted.insert(i.referent());
        }
        headers.push((i, header));
    }

    let mut s = format!("effect {name}\nstyle free\n");
    for n in &scripts {
        s += &format!("# timeline: see ModuleScript {} (not imported)\n", comment(n));
    }
    s.push('\n');
    for (i, header) in headers {
        match header {
            None => s += &format!("# skipped: {} {}\n", i.class.as_str(), comment(&i.name)),
            Some(h) => {
                if let Some(support) = &h.support {
                    s += &format!("{support}\n");
                }
                let parent = dom.get_by_ref(i.parent()).map_or("", |p| p.name.as_str());
                let props = props(i, parent, &names, &emitted, &mut warnings);
                if props.is_empty() {
                    s += &format!("{}\n", h.head);
                } else {
                    s += &format!("{} {{ {} }}\n", h.head, props.join(", "));
                }
            }
        }
    }

    let errors: Vec<check::Msg> = check::check_with(&s, false)
        .into_iter()
        .filter(|m| m.level == check::Level::Error)
        .collect();
    if !errors.is_empty() {
        return Err(check::format(&name, &errors).trim_end().to_string());
    }
    Ok((s, warnings))
}

/// Identifier in the .glint: letters, digits and `_` (the same rule as value.rs and texture.rs).
fn name_ok(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Comment name: a line break becomes a space, otherwise the name would write lines into the .glint.
fn comment(s: &str) -> String {
    s.replace(['\r', '\n'], " ")
}

fn children<'a>(dom: &'a WeakDom, i: &Instance) -> Vec<&'a Instance> {
    i.children().iter().filter_map(|r| dom.get_by_ref(*r)).collect()
}

fn walk<'a>(dom: &'a WeakDom, i: &Instance, out: &mut Vec<&'a Instance>) {
    for f in children(dom, i) {
        out.push(f);
        walk(dom, f, out);
    }
}

/// `base`, or `base_2`, `base_3`... the first name that no object in the model uses. Stores the chosen one.
fn free_name(base: String, used: &mut HashSet<String>) -> String {
    let mut name = base.clone();
    let mut k = 2;
    while used.contains(&name) {
        name = format!("{base}_{k}");
        k += 1;
    }
    used.insert(name.clone());
    name
}

/// Lines of the object. Ok(None) = left out (class not accepted, parent that did not come into the .glint, or
/// parent that does not fit the format); becomes a comment with a warning. Err = a name that is not an identifier.
fn header_of(
    dom: &WeakDom,
    i: &Instance,
    emitted: &HashSet<Ref>,
    used: &mut HashSet<String>,
    warnings: &mut Vec<String>,
) -> Result<Option<Header>, String> {
    let (class, name) = (i.class.as_str(), i.name.as_str());
    if !ACCEPTED.contains(&class) {
        warnings.push(format!("class {class} is not accepted by Glint; {name} was left out"));
        return Ok(None);
    }
    if !name_ok(name) {
        return Err(format!("{class} `{name}` is not an identifier (letters, digits and _)"));
    }
    let Some(parent) = dom.get_by_ref(i.parent()) else {
        return Ok(None);
    };
    let (parent_class, parent_name) = (parent.class.as_str(), parent.name.as_str());
    // Part `Anchor_<x>` with x from OBJECT_ANCHORS is a valid parent; Folder is the effect's container.
    let anchor = parent_name.strip_prefix("Anchor_").filter(|_| parent_class == "Part");
    let parent_ok = match anchor {
        Some(a) => OBJECT_ANCHORS.contains(&a),
        None => parent_class == "Folder" || emitted.contains(&parent.referent()),
    };
    if !parent_ok {
        warnings.push(format!("{class} {name}: parent {parent_name} is not in the .glint; left out"));
        return Ok(None);
    }
    let pos = position(i);
    // Only Part and Attachment have position and rotation in the .glint (`at (x, y, z) rot (rx, ry, rz)`).
    let pos_text = if matches!(class, "Part" | "Attachment") { format!("{}{}", at(pos), rot_text(rotation_of(i))) } else { String::new() };

    // An emitter needs an Attachment as parent. If the parent is another one, it gets a support Attachment in
    // place of the parent, with a free name.
    if class == "ParticleEmitter" {
        if parent_class == "Attachment" {
            let head = format!("layer {name}: ParticleEmitter in {parent_name}");
            return Ok(Some(Header { support: None, head }));
        }
        let support_name = free_name(format!("{name}_point"), used);
        let (place, p) = match (anchor, parent_class) {
            (Some(a), _) => (a, [0.0; 3]),
            (None, "Part") => ("world", position(parent)),
            _ if parent_name == "Camera" => ("camera", [0.0; 3]),
            _ => ("world", [0.0; 3]),
        };
        warnings.push(format!(
            "ParticleEmitter {name}: parent {parent_name} is not an Attachment; Attachment {support_name} created for it"
        ));
        return Ok(Some(Header {
            support: Some(format!("Attachment {support_name} on {place}{}", at(p))),
            head: format!("layer {name}: ParticleEmitter in {support_name}"),
        }));
    }

    // A Part `Anchor_<x>` is the model's anchor point: what fits in it is `on x`, as in the check's rule.
    if let Some(a) = anchor {
        let fits = match class {
            "Attachment" | "Part" => true,
            "Highlight" => matches!(a, "target" | "root"),
            _ => false,
        };
        if !fits {
            warnings.push(format!("{class} {name}: {parent_name} does not accept {class}; left out"));
            return Ok(None);
        }
        let head = format!("{class} {name} on {a}{pos_text}");
        return Ok(Some(Header { support: None, head }));
    }

    let head = match (parent_class, parent_name) {
        ("Folder", "Camera") => format!("{class} {name} on camera{pos_text}"),
        ("Folder", _) => format!("{class} {name} on world{pos_text}"),
        ("Part", _) if class == "Attachment" => {
            let p = position(parent);
            let sum = [p[0] + pos[0], p[1] + pos[1], p[2] + pos[2]];
            // The Attachment's rotation comes after the parent's, as in the world CFrame.
            let rot = sim::mul(rotation_of(parent), rotation_of(i));
            format!("{class} {name} on world{}{}", at(sum), rot_text(rot))
        }
        ("Part" | "Attachment", _) => format!("{class} {name} in {parent_name}"),
        (other, _) => {
            warnings.push(format!("{class} {name}: parent {other} does not fit in the .glint; left out"));
            return Ok(None);
        }
    };
    Ok(Some(Header { support: None, head }))
}

fn at(p: [f32; 3]) -> String {
    format!(" at ({}, {}, {})", p[0], p[1], p[2])
}

/// Position from the CFrame (Part and Attachment store the position in it; see export).
fn position(i: &Instance) -> [f32; 3] {
    match i.properties.get(&ustr("CFrame")) {
        Some(Variant::CFrame(c)) => [c.position.x, c.position.y, c.position.z],
        _ => [0.0; 3],
    }
}

/// Rotation matrix from the CFrame (Part and Attachment). Identity if there is no CFrame.
fn rotation_of(i: &Instance) -> M3 {
    match i.properties.get(&ustr("CFrame")) {
        Some(Variant::CFrame(c)) => {
            let line = |v: rbx_dom_weak::types::Vector3| [v.x as f64, v.y as f64, v.z as f64];
            [line(c.orientation.x), line(c.orientation.y), line(c.orientation.z)]
        }
        _ => sim::rotation_matrix([0.0; 3]),
    }
}

/// ` rot (rx, ry, rz)` in degrees, rounded to 0.01°; empty when the rotation is the identity.
fn rot_text(m: M3) -> String {
    let a = sim::angles(m).map(|x| (x * 100.0).round() / 100.0 + 0.0);
    if a.iter().all(|x| *x == 0.0) {
        String::new()
    } else {
        format!(" rot ({}, {}, {})", a[0], a[1], a[2])
    }
}

/// `Prop = value` for the props that differ from the default, and the references to objects of the effect.
fn props(
    i: &Instance,
    parent_name: &str,
    names: &HashMap<Ref, &str>,
    emitted: &HashSet<Ref>,
    warnings: &mut Vec<String>,
) -> Vec<String> {
    let (class, name) = (i.class.as_str(), i.name.as_str());
    let mut vals = Vec::new();
    for (prop, kind) in export::properties(class) {
        let Some(val) = i.properties.get(&ustr(&prop)) else {
            continue;
        };
        if default_of(class, &prop) == Some(val) {
            continue;
        }
        let Some(t) = text(val, &kind) else {
            warnings.push(format!("{name}.{prop}: value without a conversion to the .glint; left out"));
            continue;
        };
        if kind == Type::Content && t.starts_with("rbxassetid://") {
            let warning = format!("texture {t}: no file for the preview; link a texture with glint assets link");
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        // The database stores the Decal's texture as TextureContent; the .glint writes `Texture`.
        let glint_name = if class == "Decal" && prop == "TextureContent" { "Texture" } else { prop.as_str() };
        vals.push(format!("{glint_name} = {t}"));
    }
    for prop in ["Attachment0", "Attachment1", "Adornee"] {
        if !export::is_reference(class, prop) {
            continue;
        }
        let Some(Variant::Ref(r)) = i.properties.get(&ustr(prop)) else {
            continue;
        };
        let Some(target) = names.get(r) else {
            continue;
        };
        // Highlight without Adornee points to its own anchor: that is the export default, so it is not included.
        if *target == parent_name && target.starts_with("Anchor_") {
            continue;
        }
        if emitted.contains(r) {
            vals.push(format!("{prop} = {target}"));
        } else {
            warnings.push(format!("{name}.{prop} points to {target}, which is not in the .glint; left out"));
        }
    }
    vals
}

/// Database default for `prop` of `class`, going up the superclasses.
fn default_of(class: &str, prop: &str) -> Option<&'static Variant> {
    let db = get_bundled();
    let mut current = db.classes.get(class);
    while let Some(c) = current {
        if let Some(v) = c.default_properties.get(prop) {
            return Some(v);
        }
        current = c.superclass.and_then(|s| db.classes.get(s));
    }
    None
}

/// Text of `v` in the .glint value format (what `value.rs` reads for `kind`). None = no conversion.
fn text(v: &Variant, kind: &Type) -> Option<String> {
    Some(match (kind, v) {
        (Type::Number, Variant::Float32(x)) => x.to_string(),
        (Type::Number, Variant::Float64(x)) => x.to_string(),
        (Type::Integer, Variant::Int32(n)) => n.to_string(),
        (Type::Integer, Variant::Int64(n)) => n.to_string(),
        (Type::Bool, Variant::Bool(b)) => b.to_string(),
        (Type::Text, Variant::String(s)) if !s.contains('"') => format!("\"{s}\""),
        (Type::Content, Variant::ContentId(c)) => content(c.as_str())?,
        (Type::Content, Variant::Content(c)) => content(c.as_uri()?)?,
        (Type::Color3, Variant::Color3(c)) => {
            format!("#{:02X}{:02X}{:02X}", channel(c.r), channel(c.g), channel(c.b))
        }
        (Type::Vector3, Variant::Vector3(p)) => format!("({}, {}, {})", p.x, p.y, p.z),
        (Type::Vector2, Variant::Vector2(p)) => format!("({}, {})", p.x, p.y),
        (Type::NumberRange, Variant::NumberRange(r)) => format!("{}..{}", r.min, r.max),
        (Type::NumberSequence, Variant::NumberSequence(s)) => {
            let points: Vec<String> = s
                .keypoints
                .iter()
                .map(|k| match k.envelope {
                    e if e == 0.0 => format!("{}:{}", k.time, k.value),
                    e => format!("{}:{}~{}", k.time, k.value, e),
                })
                .collect();
            format!("[{}]", points.join(", "))
        }
        (Type::ColorSequence, Variant::ColorSequence(s)) => {
            let points: Vec<String> = s
                .keypoints
                .iter()
                .map(|k| format!("{}:#{:02X}{:02X}{:02X}", k.time, channel(k.color.r), channel(k.color.g), channel(k.color.b)))
                .collect();
            format!("[{}]", points.join(", "))
        }
        (Type::Enum(name), Variant::Enum(e)) => {
            let item = get_bundled().enums.get(name.as_str())?.items.iter().find(|(_, n)| **n == e.to_u32())?;
            item.0.to_string()
        }
        _ => return None,
    })
}

/// Texture by rbxassetid goes straight through; other content goes in quotes.
fn content(s: &str) -> Option<String> {
    if s.starts_with("rbxassetid://") {
        Some(s.to_string())
    } else if s.is_empty() || s.contains('"') {
        None
    } else {
        Some(format!("\"{s}\""))
    }
}

/// Channel 0..1 from the database to 0..255 (the inverse of the export's `rgb`).
fn channel(x: f32) -> u8 {
    (x * 255.0).round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Effect with a rotated Attachment goes to the .rbxmx and back: the rot has to come out the same.
    #[test]
    fn rot_round_trip() {
        let source = "effect x
Attachment a on root at (1, 2, 3) rot (10, 20, 90)
Attachment b on root at (0, 0, 0)
";
        let e = crate::format::parse(source).expect("parse");
        let bytes = export::generate_rbxmx(&e, &HashMap::new(), "x.glint").expect("generate");
        let dom = rbx_xml::from_reader_default(bytes.as_slice()).expect("read rbxmx");
        let (glint, _) = glint(&dom, "x").expect("import");
        assert!(glint.contains("Attachment a on root at (1, 2, 3) rot (10, 20, 90)"), "{glint}");
        assert!(glint.contains("Attachment b on root at (0, 0, 0)
"), "{glint}");
        assert!(!glint.contains("rot (0, 0, 0)"), "{glint}");
    }
}
