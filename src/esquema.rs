//! Fonte da verdade sobre o Roblox: banco de reflexão embutido e tabela de
//! limites/substituições da documentação oficial.
//!
//! Usa sempre `get_bundled()` (nunca `get()`) para a versão do banco não mudar.

use rbx_reflection::{DataType, PropertyTag, Scriptability};
use rbx_reflection_database::get_bundled;

/// Tipo de uma propriedade, simplificado para o que o Glint precisa.
#[derive(Debug, Clone, PartialEq)]
pub enum Tipo {
    Numero,
    Inteiro,
    Bool,
    Texto,
    Conteudo,
    Color3,
    Vector3,
    Vector2,
    NumberRange,
    NumberSequence,
    ColorSequence,
    Enum(String),
    Outro(String),
}

/// Propriedade de uma classe do banco de reflexão.
#[derive(Debug, Clone)]
pub struct Prop {
    pub tipo: Tipo,
    pub escrevivel: bool,
    pub obsoleta: bool,
}

/// Limite numérico da documentação, com a fonte citada.
pub struct Limite {
    pub classe: &'static str,
    pub prop: &'static str,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub fonte: &'static str,
}

pub const LIMITES: &[Limite] = &[
    Limite {
        classe: "ParticleEmitter",
        prop: "Rate",
        min: None,
        max: Some(400.0),
        fonte: "docs effects/particle-emitters: up to 400 particles per second (2026-12-07)",
    },
    Limite {
        classe: "ParticleEmitter",
        prop: "Lifetime",
        min: None,
        max: Some(20.0),
        fonte: "docs effects/particle-emitters: maximum lifetime of 20 seconds (2026-12-07)",
    },
    Limite {
        classe: "ParticleEmitter",
        prop: "Transparency",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs effects/particle-emitters: opacity can range from 0 to 1 (2026-12-07)",
    },
    Limite {
        classe: "ParticleEmitter",
        prop: "FlipbookFramerate",
        min: None,
        max: Some(30.0),
        fonte: "docs ParticleEmitter.FlipbookFramerate: maximum of 30 frames per second (2026-12-07)",
    },
    Limite {
        classe: "ParticleEmitter",
        prop: "LightInfluence",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs ParticleEmitter.LightInfluence: must be in the range of 0-1 (2026-12-07)",
    },
    Limite {
        classe: "ParticleEmitter",
        prop: "TimeScale",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs ParticleEmitter.TimeScale: a value between 0 and 1 (2026-12-07)",
    },
    Limite {
        classe: "Beam",
        prop: "LightInfluence",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs Beam.LightInfluence: clamped between 0 and 1 (dados/doc_m2.md, 2026-12-07)",
    },
    Limite {
        classe: "Beam",
        prop: "LightEmission",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs Beam.LightEmission: 0 to 1 (dados/doc_m2.md, 2026-12-07)",
    },
    Limite {
        classe: "Beam",
        prop: "Brightness",
        min: Some(0.0),
        max: Some(10000.0),
        fonte: "docs Beam.Brightness: 0 to 10000 (dados/doc_m2.md, 2026-12-07)",
    },
    Limite {
        classe: "Trail",
        prop: "Lifetime",
        min: Some(0.01),
        max: Some(20.0),
        fonte: "docs Trail.Lifetime: can be set anywhere between 0.01 and 20 (dados/doc_m2.md, 2026-12-07)",
    },
    Limite {
        classe: "Trail",
        prop: "LightInfluence",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs Trail.LightInfluence: 0 to 1 (dados/doc_m2.md, 2026-12-07)",
    },
    Limite {
        classe: "Trail",
        prop: "LightEmission",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs Trail.LightEmission: 0 to 1 (dados/doc_m2.md, 2026-12-07)",
    },
    Limite {
        classe: "Trail",
        prop: "Brightness",
        min: Some(0.0),
        max: Some(10000.0),
        fonte: "docs Trail.Brightness: 0 to 10000 (dados/doc_m2.md, 2026-12-07)",
    },
    Limite {
        classe: "Trail",
        prop: "WidthScale",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs Trail.WidthScale: NumberSequence 0 to 1 (dados/doc_m2.md, 2026-12-07)",
    },
    Limite {
        classe: "Highlight",
        prop: "FillTransparency",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs Highlight.FillTransparency: 0 to 1 (dados/doc_m2.md, 2026-12-07)",
    },
    Limite {
        classe: "Highlight",
        prop: "OutlineTransparency",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs Highlight.OutlineTransparency: 0 to 1 (dados/doc_m2.md, 2026-12-07)",
    },
    Limite {
        classe: "Decal",
        prop: "Transparency",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs Decal.Transparency: 0 to 1 (dados/doc_m2.md, 2026-12-07)",
    },
    Limite {
        classe: "BloomEffect",
        prop: "Threshold",
        min: Some(0.0),
        max: Some(1.0),
        fonte: "docs BloomEffect.Threshold: 0 to 1 (dados/doc_m2.md, 2026-12-07)",
    },
];

/// Substituições (classe, prop antiga, prop nova) segundo a documentação
/// oficial de 2026-12-07.
const SUBSTITUTOS: &[(&str, &str, &str)] = &[
    // docs ParticleEmitter (2026-12-07): VelocitySpread foi trocada por SpreadAngle.
    ("ParticleEmitter", "VelocitySpread", "SpreadAngle"),
    // docs Attachment (2026-12-07): Rotation foi trocada por Orientation.
    ("Attachment", "Rotation", "Orientation"),
    // docs Attachment (2026-12-07): WorldRotation foi trocada por WorldOrientation.
    ("Attachment", "WorldRotation", "WorldOrientation"),
];

/// Converte o tipo de dado do banco para `Tipo`. `VariantType` não é
/// re-exportado por rbx_reflection, então comparamos o texto do Debug.
fn tipo_de(dt: &DataType) -> Tipo {
    match dt {
        DataType::Enum(nome) => Tipo::Enum(nome.to_string()),
        DataType::Value(vt) => match format!("{:?}", vt).as_str() {
            "Float32" | "Float64" => Tipo::Numero,
            "Int32" | "Int64" => Tipo::Inteiro,
            "Bool" => Tipo::Bool,
            "String" => Tipo::Texto,
            "ContentId" | "Content" => Tipo::Conteudo,
            "Color3" => Tipo::Color3,
            "Vector3" => Tipo::Vector3,
            "Vector2" => Tipo::Vector2,
            "NumberRange" => Tipo::NumberRange,
            "NumberSequence" => Tipo::NumberSequence,
            "ColorSequence" => Tipo::ColorSequence,
            outro => Tipo::Outro(outro.to_string()),
        },
        outro => Tipo::Outro(format!("{:?}", outro)),
    }
}

/// Monta `Prop` a partir de um `PropertyDescriptor` do banco.
fn prop_de(p: &rbx_reflection::PropertyDescriptor) -> Prop {
    let escrevivel = matches!(
        p.scriptability,
        Scriptability::ReadWrite | Scriptability::Write
    ) && !p.tags.contains(&PropertyTag::ReadOnly)
        && !p.tags.contains(&PropertyTag::NotScriptable);
    Prop {
        tipo: tipo_de(&p.data_type),
        escrevivel,
        obsoleta: p.tags.contains(&PropertyTag::Deprecated),
    }
}

pub fn existe_classe(nome: &str) -> bool {
    get_bundled().classes.contains_key(nome)
}

/// Procura a propriedade na classe e sobe pelas superclasses.
pub fn prop(classe: &str, nome: &str) -> Option<Prop> {
    let db = get_bundled();
    let mut atual = db.classes.get(classe);
    while let Some(c) = atual {
        if let Some(p) = c.properties.get(nome) {
            return Some(prop_de(p));
        }
        atual = c.superclass.and_then(|s| db.classes.get(s));
    }
    None
}

/// Propriedades próprias da classe (sem herdadas), escrevíveis e não
/// obsoletas, ordenadas por nome.
pub fn props(classe: &str) -> Vec<(String, Prop)> {
    let Some(c) = get_bundled().classes.get(classe) else {
        return Vec::new();
    };
    let mut lista: Vec<(String, Prop)> = c
        .properties
        .iter()
        .map(|(nome, p)| (nome.to_string(), prop_de(p)))
        .filter(|(_, p)| p.escrevivel && !p.obsoleta)
        .collect();
    lista.sort_by(|a, b| a.0.cmp(&b.0));
    lista
}

/// Itens de um enum, ordenados. Vazio se o enum não existe.
pub fn itens_enum(nome: &str) -> Vec<String> {
    let Some(e) = get_bundled().enums.get(nome) else {
        return Vec::new();
    };
    let mut itens: Vec<String> = e.items.keys().map(|k| k.to_string()).collect();
    itens.sort();
    itens
}

/// Versão do Roblox coberta pelo banco embutido.
pub fn versao() -> String {
    let v = get_bundled().version;
    format!(
        "Roblox {}.{}.{} (banco de reflexão rbx_reflection_database 3.0.1)",
        v[0], v[1], v[2]
    )
}

// docs TweenService (2026-12-07): number, boolean, CFrame, Rect, Color3, UDim, UDim2, Vector2, Vector2int16, Vector3, EnumItem
pub fn tweenavel(t: &Tipo) -> bool {
    matches!(
        t,
        Tipo::Numero | Tipo::Inteiro | Tipo::Bool | Tipo::Color3 | Tipo::Vector3 | Tipo::Vector2 | Tipo::Enum(_)
    )
}

pub fn limite(classe: &str, prop: &str) -> Option<&'static Limite> {
    LIMITES
        .iter()
        .find(|l| l.classe == classe && l.prop == prop)
}

pub fn substituto(classe: &str, prop: &str) -> Option<&'static str> {
    SUBSTITUTOS
        .iter()
        .find(|(c, p, _)| *c == classe && *p == prop)
        .map(|(_, _, novo)| *novo)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn propriedade_basica() {
        let p = prop("ParticleEmitter", "Rate").unwrap();
        assert_eq!(p.tipo, Tipo::Numero);
        assert!(p.escrevivel);
        assert!(!p.obsoleta);
    }

    #[test]
    fn tipos_de_enum_inteiro_conteudo() {
        assert_eq!(
            prop("ParticleEmitter", "FlipbookLayout").unwrap().tipo,
            Tipo::Enum("ParticleFlipbookLayout".to_string())
        );
        assert_eq!(
            prop("ParticleEmitter", "FlipbookSizeX").unwrap().tipo,
            Tipo::Inteiro
        );
        assert_eq!(prop("ParticleEmitter", "Texture").unwrap().tipo, Tipo::Conteudo);
    }

    #[test]
    fn obsoleta_e_heranca() {
        assert!(prop("ParticleEmitter", "VelocitySpread").unwrap().obsoleta);
        let name = prop("ParticleEmitter", "Name").unwrap();
        assert_eq!(name.tipo, Tipo::Texto);
        assert!(prop("ParticleEmitter", "Naoexiste").is_none());
    }

    #[test]
    fn escrevivel_e_hidden() {
        let wr = prop("Attachment", "WorldRotation").unwrap();
        assert!(!wr.escrevivel);
        let pos = prop("Attachment", "Position").unwrap();
        assert_eq!(pos.tipo, Tipo::Vector3);
        assert!(pos.escrevivel);
    }

    #[test]
    fn props_da_classe() {
        let rate = props("ParticleEmitter");
        assert!(rate.iter().any(|(n, _)| n == "Rate"));
        assert!(!rate.iter().any(|(n, _)| n == "VelocitySpread"));
        assert!(props("Attachment").iter().any(|(n, _)| n == "Position"));
        assert!(props("Particula").is_empty());
    }

    #[test]
    fn enums() {
        assert!(itens_enum("ParticleFlipbookLayout").contains(&"Grid4x4".to_string()));
        assert!(itens_enum("Nada").is_empty());
    }

    #[test]
    fn classes_e_versao() {
        assert!(existe_classe("ParticleEmitter"));
        assert!(!existe_classe("Particula"));
        assert!(versao().starts_with("Roblox 0.741.19"));
    }

    #[test]
    fn tweenavel_por_tipo() {
        assert!(tweenavel(&Tipo::Numero));
        assert!(tweenavel(&Tipo::Color3));
        assert!(tweenavel(&Tipo::Enum("EasingStyle".into())));
        assert!(!tweenavel(&Tipo::NumberSequence));
        assert!(!tweenavel(&Tipo::ColorSequence));
        assert!(!tweenavel(&Tipo::Texto));
    }

    #[test]
    fn limites_e_substitutos() {
        assert_eq!(limite("ParticleEmitter", "Rate").unwrap().max, Some(400.0));
        assert!(limite("ParticleEmitter", "Speed").is_none());
        assert_eq!(
            substituto("ParticleEmitter", "VelocitySpread"),
            Some("SpreadAngle")
        );
    }
}
