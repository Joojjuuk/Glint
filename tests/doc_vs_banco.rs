// Fonte das listas: create.roblox.com/docs/reference/engine/classes/ParticleEmitter
// e .../Attachment, last_updated 2026-12-07T22:12Z, via get_roblox_docs.
// Divergência conhecida: a doc diz Attachment.WorldRotation ReadWrite; o banco 0.741 diz Read/ReadOnly.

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

const OBSOLETAS_DOC: &[(&str, &str)] = &[
    ("ParticleEmitter", "VelocitySpread"),
    ("Attachment", "Rotation"),
    ("Attachment", "WorldRotation"),
];

#[test]
fn propriedades_da_doc_existem_no_banco() {
    let db = rbx_reflection_database::get_bundled();
    let mut faltam: Vec<String> = Vec::new();

    for (classe, lista) in [("ParticleEmitter", PARTICLE_DOC), ("Attachment", ATTACHMENT_DOC)] {
        let classe_db = match db.classes.get(classe) {
            Some(c) => c,
            None => {
                faltam.push(format!("classe {classe} inteira"));
                continue;
            }
        };
        for nome in lista {
            if !classe_db.properties.contains_key(*nome) {
                faltam.push(format!("{classe}.{nome}"));
            }
        }
    }

    assert!(
        faltam.is_empty(),
        "{} propriedade(s) da doc faltam no banco 0.741: {}",
        faltam.len(),
        faltam.join(", ")
    );
}

#[test]
fn obsoletas_da_doc_tem_tag_deprecated() {
    let db = rbx_reflection_database::get_bundled();
    let mut sem_tag: Vec<String> = Vec::new();

    for (classe, prop) in OBSOLETAS_DOC {
        let tem = db
            .classes
            .get(classe)
            .and_then(|c| c.properties.get(prop))
            .is_some_and(|p| p.tags.contains(&PropertyTag::Deprecated));
        if !tem {
            sem_tag.push(format!("{classe}.{prop}"));
        }
    }

    assert!(
        sem_tag.is_empty(),
        "sem tag Deprecated no banco 0.741: {}",
        sem_tag.join(", ")
    );
}

#[test]
fn versao_do_banco_e_741() {
    let db = rbx_reflection_database::get_bundled();
    assert_eq!(
        db.version[1], 741,
        "banco mudou para 0.{}; reconfira a doc (ParticleEmitter e Attachment) antes de trocar",
        db.version[1]
    );
}
