// Source of the lists: create.roblox.com/docs/reference/engine/classes/ParticleEmitter
// and .../Attachment, last_updated 2026-12-07T22:12Z, via get_roblox_docs.
// Known divergence: the doc says Attachment.WorldRotation ReadWrite; the 0.741 database says Read/ReadOnly.

use rbx_reflection::PropertyTag;

const PARTICLE_DOC: &[&str] = &[
    "Acceleration",
    "Brightness",
    "Color",
    "Drag",
    "EmissionDirection",
    "Enabled",
    "FlipbookBlendFrames",
    "FlipbookFramerate",
    "FlipbookIncompatible",
    "FlipbookLayout",
    "FlipbookMode",
    "FlipbookSizeX",
    "FlipbookSizeY",
    "FlipbookStartRandom",
    "Lifetime",
    "LightEmission",
    "LightInfluence",
    "LockedToPart",
    "Orientation",
    "Rate",
    "Rotation",
    "RotSpeed",
    "Shape",
    "ShapeInOut",
    "ShapePartial",
    "ShapeStyle",
    "Size",
    "Speed",
    "SpreadAngle",
    "Squash",
    "Texture",
    "TextureContent",
    "TimeScale",
    "Transparency",
    "VelocityInheritance",
    "WindAffectsDrag",
    "ZOffset",
    "VelocitySpread",
    "LocalTransparencyModifier",
];

const ATTACHMENT_DOC: &[&str] = &[
    "Axis",
    "CFrame",
    "SecondaryAxis",
    "Visible",
    "WorldAxis",
    "WorldCFrame",
    "WorldSecondaryAxis",
    "Orientation",
    "Position",
    "Rotation",
    "WorldOrientation",
    "WorldPosition",
    "WorldRotation",
];

const DEPRECATED_DOC: &[(&str, &str)] = &[
    ("ParticleEmitter", "VelocitySpread"),
    ("Attachment", "Rotation"),
    ("Attachment", "WorldRotation"),
];

#[test]
fn props_from_doc_exist_in_db() {
    let db = rbx_reflection_database::get_bundled();
    let mut missing: Vec<String> = Vec::new();

    for (class, list) in [("ParticleEmitter", PARTICLE_DOC), ("Attachment", ATTACHMENT_DOC)] {
        let class_db = match db.classes.get(class) {
            Some(c) => c,
            None => {
                missing.push(format!("whole class {class}"));
                continue;
            }
        };
        for name in list {
            if !class_db.properties.contains_key(*name) {
                missing.push(format!("{class}.{name}"));
            }
        }
    }

    assert!(
        missing.is_empty(),
        "{} doc property(ies) missing from the 0.741 database: {}",
        missing.len(),
        missing.join(", ")
    );
}

#[test]
fn deprecated_from_doc_have_deprecated_tag() {
    let db = rbx_reflection_database::get_bundled();
    let mut without_tag: Vec<String> = Vec::new();

    for (class, prop) in DEPRECATED_DOC {
        let has = db
            .classes
            .get(class)
            .and_then(|c| c.properties.get(prop))
            .is_some_and(|p| p.tags.contains(&PropertyTag::Deprecated));
        if !has {
            without_tag.push(format!("{class}.{prop}"));
        }
    }

    assert!(
        without_tag.is_empty(),
        "no Deprecated tag in the 0.741 database: {}",
        without_tag.join(", ")
    );
}

#[test]
fn database_version_is_741() {
    let db = rbx_reflection_database::get_bundled();
    assert_eq!(
        db.version[1], 741,
        "database changed to 0.{}; recheck the doc (ParticleEmitter and Attachment) before changing it",
        db.version[1]
    );
}
