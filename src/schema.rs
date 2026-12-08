//! Source of truth about Roblox: embedded reflection database and table of
//! limits/replacements from the official documentation.
//!
//! Always use `get_bundled()` (never `get()`) so the database version does not change.

use rbx_reflection::{DataType, PropertyTag, Scriptability};
use rbx_reflection_database::get_bundled;

/// Type of a property, simplified to what Glint needs.
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Number,
    Integer,
    Bool,
    Text,
    Content,
    Color3,
    Vector3,
    Vector2,
    NumberRange,
    NumberSequence,
    ColorSequence,
    Enum(String),
    Other(String),
}

/// Property of a class in the reflection database.
#[derive(Debug, Clone)]
pub struct Prop {
    pub ty: Type,
    pub writable: bool,
    pub deprecated: bool,
}

/// Numeric limit from the documentation, with the cited source.
pub struct Limit {
    pub class: &'static str,
    pub prop: &'static str,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub source: &'static str,
}

pub const LIMITS: &[Limit] = &[
    Limit {
        class: "ParticleEmitter",
        prop: "Rate",
        min: None,
        max: Some(400.0),
        source: "docs effects/particle-emitters: up to 400 particles per second (2026-12-07)",
    },
    Limit {
        class: "ParticleEmitter",
        prop: "Lifetime",
        min: None,
        max: Some(20.0),
        source: "docs effects/particle-emitters: maximum lifetime of 20 seconds (2026-12-07)",
    },
    Limit {
        class: "ParticleEmitter",
        prop: "Transparency",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs effects/particle-emitters: opacity can range from 0 to 1 (2026-12-07)",
    },
    Limit {
        class: "ParticleEmitter",
        prop: "FlipbookFramerate",
        min: None,
        max: Some(30.0),
        source: "docs ParticleEmitter.FlipbookFramerate: maximum of 30 frames per second (2026-12-07)",
    },
    Limit {
        class: "ParticleEmitter",
        prop: "LightInfluence",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs ParticleEmitter.LightInfluence: must be in the range of 0-1 (2026-12-07)",
    },
    Limit {
        class: "ParticleEmitter",
        prop: "TimeScale",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs ParticleEmitter.TimeScale: a value between 0 and 1 (2026-12-07)",
    },
    Limit {
        class: "Beam",
        prop: "LightInfluence",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs Beam.LightInfluence: clamped between 0 and 1 (data/doc_m2.md, 2026-12-07)",
    },
    Limit {
        class: "Beam",
        prop: "LightEmission",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs Beam.LightEmission: 0 to 1 (data/doc_m2.md, 2026-12-07)",
    },
    Limit {
        class: "Beam",
        prop: "Brightness",
        min: Some(0.0),
        max: Some(10000.0),
        source: "docs Beam.Brightness: 0 to 10000 (data/doc_m2.md, 2026-12-07)",
    },
    Limit {
        class: "Trail",
        prop: "Lifetime",
        min: Some(0.01),
        max: Some(20.0),
        source: "docs Trail.Lifetime: can be set anywhere between 0.01 and 20 (data/doc_m2.md, 2026-12-07)",
    },
    Limit {
        class: "Trail",
        prop: "LightInfluence",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs Trail.LightInfluence: 0 to 1 (data/doc_m2.md, 2026-12-07)",
    },
    Limit {
        class: "Trail",
        prop: "LightEmission",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs Trail.LightEmission: 0 to 1 (data/doc_m2.md, 2026-12-07)",
    },
    Limit {
        class: "Trail",
        prop: "Brightness",
        min: Some(0.0),
        max: Some(10000.0),
        source: "docs Trail.Brightness: 0 to 10000 (data/doc_m2.md, 2026-12-07)",
    },
    Limit {
        class: "Trail",
        prop: "WidthScale",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs Trail.WidthScale: NumberSequence 0 to 1 (data/doc_m2.md, 2026-12-07)",
    },
    Limit {
        class: "Highlight",
        prop: "FillTransparency",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs Highlight.FillTransparency: 0 to 1 (data/doc_m2.md, 2026-12-07)",
    },
    Limit {
        class: "Highlight",
        prop: "OutlineTransparency",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs Highlight.OutlineTransparency: 0 to 1 (data/doc_m2.md, 2026-12-07)",
    },
    Limit {
        class: "Decal",
        prop: "Transparency",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs Decal.Transparency: 0 to 1 (data/doc_m2.md, 2026-12-07)",
    },
    Limit {
        class: "BloomEffect",
        prop: "Threshold",
        min: Some(0.0),
        max: Some(1.0),
        source: "docs BloomEffect.Threshold: 0 to 1 (data/doc_m2.md, 2026-12-07)",
    },
];

/// Replacements (class, old prop, new prop) according to the official
/// documentation of 2026-12-07.
const REPLACEMENTS: &[(&str, &str, &str)] = &[
    // docs ParticleEmitter (2026-12-07): VelocitySpread was replaced by SpreadAngle.
    ("ParticleEmitter", "VelocitySpread", "SpreadAngle"),
    // docs Attachment (2026-12-07): Rotation was replaced by Orientation.
    ("Attachment", "Rotation", "Orientation"),
    // docs Attachment (2026-12-07): WorldRotation was replaced by WorldOrientation.
    ("Attachment", "WorldRotation", "WorldOrientation"),
];

/// Converts the data type from the database to `Type`. `VariantType` is not
/// re-exported by rbx_reflection, so we compare the Debug text.
fn type_of(dt: &DataType) -> Type {
    match dt {
        DataType::Enum(name) => Type::Enum(name.to_string()),
        DataType::Value(vt) => match format!("{:?}", vt).as_str() {
            "Float32" | "Float64" => Type::Number,
            "Int32" | "Int64" => Type::Integer,
            "Bool" => Type::Bool,
            "String" => Type::Text,
            "ContentId" | "Content" => Type::Content,
            "Color3" => Type::Color3,
            "Vector3" => Type::Vector3,
            "Vector2" => Type::Vector2,
            "NumberRange" => Type::NumberRange,
            "NumberSequence" => Type::NumberSequence,
            "ColorSequence" => Type::ColorSequence,
            other => Type::Other(other.to_string()),
        },
        other => Type::Other(format!("{:?}", other)),
    }
}

/// Builds `Prop` from a `PropertyDescriptor` from the database.
fn prop_of(p: &rbx_reflection::PropertyDescriptor) -> Prop {
    let writable = matches!(
        p.scriptability,
        Scriptability::ReadWrite | Scriptability::Write
    ) && !p.tags.contains(&PropertyTag::ReadOnly)
        && !p.tags.contains(&PropertyTag::NotScriptable);
    Prop {
        ty: type_of(&p.data_type),
        writable,
        deprecated: p.tags.contains(&PropertyTag::Deprecated),
    }
}

pub fn class_exists(name: &str) -> bool {
    get_bundled().classes.contains_key(name)
}

/// Looks up the property in the class and walks up the superclasses.
pub fn prop(class: &str, name: &str) -> Option<Prop> {
    let db = get_bundled();
    let mut current = db.classes.get(class);
    while let Some(c) = current {
        if let Some(p) = c.properties.get(name) {
            return Some(prop_of(p));
        }
        current = c.superclass.and_then(|s| db.classes.get(s));
    }
    None
}

/// Own properties of the class (not inherited), writable and not deprecated,
/// sorted by name.
pub fn props(class: &str) -> Vec<(String, Prop)> {
    let Some(c) = get_bundled().classes.get(class) else {
        return Vec::new();
    };
    let mut list: Vec<(String, Prop)> = c
        .properties
        .iter()
        .map(|(name, p)| (name.to_string(), prop_of(p)))
        .filter(|(_, p)| p.writable && !p.deprecated)
        .collect();
    list.sort_by(|a, b| a.0.cmp(&b.0));
    list
}

/// Items of an enum, sorted. Empty if the enum does not exist.
pub fn enum_items(name: &str) -> Vec<String> {
    let Some(e) = get_bundled().enums.get(name) else {
        return Vec::new();
    };
    let mut items: Vec<String> = e.items.keys().map(|k| k.to_string()).collect();
    items.sort();
    items
}

/// Roblox version covered by the embedded database.
pub fn version() -> String {
    let v = get_bundled().version;
    format!(
        "Roblox {}.{}.{} (reflection database rbx_reflection_database 3.0.1)",
        v[0], v[1], v[2]
    )
}

// docs TweenService (2026-12-07): number, boolean, CFrame, Rect, Color3, UDim, UDim2, Vector2, Vector2int16, Vector3, EnumItem
pub fn tweenable(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Number | Type::Integer | Type::Bool | Type::Color3 | Type::Vector3 | Type::Vector2 | Type::Enum(_)
    )
}

pub fn limit(class: &str, prop: &str) -> Option<&'static Limit> {
    LIMITS
        .iter()
        .find(|l| l.class == class && l.prop == prop)
}

pub fn replacement(class: &str, prop: &str) -> Option<&'static str> {
    REPLACEMENTS
        .iter()
        .find(|(c, p, _)| *c == class && *p == prop)
        .map(|(_, _, new)| *new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_property() {
        let p = prop("ParticleEmitter", "Rate").unwrap();
        assert_eq!(p.ty, Type::Number);
        assert!(p.writable);
        assert!(!p.deprecated);
    }

    #[test]
    fn enum_integer_content_types() {
        assert_eq!(
            prop("ParticleEmitter", "FlipbookLayout").unwrap().ty,
            Type::Enum("ParticleFlipbookLayout".to_string())
        );
        assert_eq!(
            prop("ParticleEmitter", "FlipbookSizeX").unwrap().ty,
            Type::Integer
        );
        assert_eq!(prop("ParticleEmitter", "Texture").unwrap().ty, Type::Content);
    }

    #[test]
    fn deprecated_and_inheritance() {
        assert!(prop("ParticleEmitter", "VelocitySpread").unwrap().deprecated);
        let name = prop("ParticleEmitter", "Name").unwrap();
        assert_eq!(name.ty, Type::Text);
        assert!(prop("ParticleEmitter", "DoesNotExist").is_none());
    }

    #[test]
    fn writable_and_hidden() {
        let wr = prop("Attachment", "WorldRotation").unwrap();
        assert!(!wr.writable);
        let pos = prop("Attachment", "Position").unwrap();
        assert_eq!(pos.ty, Type::Vector3);
        assert!(pos.writable);
    }

    #[test]
    fn class_props() {
        let rate = props("ParticleEmitter");
        assert!(rate.iter().any(|(n, _)| n == "Rate"));
        assert!(!rate.iter().any(|(n, _)| n == "VelocitySpread"));
        assert!(props("Attachment").iter().any(|(n, _)| n == "Position"));
        assert!(props("Particle").is_empty());
    }

    #[test]
    fn enums() {
        assert!(enum_items("ParticleFlipbookLayout").contains(&"Grid4x4".to_string()));
        assert!(enum_items("Nothing").is_empty());
    }

    #[test]
    fn classes_and_version() {
        assert!(class_exists("ParticleEmitter"));
        assert!(!class_exists("Particle"));
        assert!(version().starts_with("Roblox 0.741.19"));
    }

    #[test]
    fn tweenable_by_type() {
        assert!(tweenable(&Type::Number));
        assert!(tweenable(&Type::Color3));
        assert!(tweenable(&Type::Enum("EasingStyle".into())));
        assert!(!tweenable(&Type::NumberSequence));
        assert!(!tweenable(&Type::ColorSequence));
        assert!(!tweenable(&Type::Text));
    }

    #[test]
    fn limits_and_replacements() {
        assert_eq!(limit("ParticleEmitter", "Rate").unwrap().max, Some(400.0));
        assert!(limit("ParticleEmitter", "Speed").is_none());
        assert_eq!(
            replacement("ParticleEmitter", "VelocitySpread"),
            Some("SpreadAngle")
        );
    }
}
