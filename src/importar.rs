//! Caminho de volta (PLANO §9): lê o .rbxmx que `export --rbxmx` grava e escreve o .glint.
//! Só entram as props que diferem do padrão do banco. A linha do tempo não vem no modelo: o
//! ModuleScript vira comentário. Âncora é a Part `Ancora_<x>` que o export grava; Part sem âncora
//! sai em `world` com a posição que tinha no modelo.
//!
//! Objeto cujo pai não entrou no .glint também fica de fora, com aviso. Como rede de segurança, o
//! .glint final passa pelo `check`: se sair Erro, o import recusa (exit 1) em vez de gravar.
//!
//! `ACEITAS` e `ANCORAS_OBJETO` são cópias das listas do check (privadas lá).

use std::collections::{HashMap, HashSet};

use rbx_dom_weak::types::{Ref, Variant};
use rbx_dom_weak::{ustr, Instance, WeakDom};
use rbx_reflection_database::get_bundled;

use crate::check;
use crate::schema::Type;
use crate::exportar;
use crate::sim::{self, M3};

const ACEITAS: [&str; 11] = [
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

/// Âncoras de objeto do check (`camera` é só para efeitos de tela).
const ANCORAS_OBJETO: [&str; 6] = ["root", "hand", "weapon.base", "weapon.tip", "target", "world"];

/// Linhas de um objeto: o Attachment de apoio (só quando um emissor não tem Attachment como pai)
/// e o cabeçalho, que recebe as props.
struct Cab {
    apoio: Option<String>,
    cabeca: String,
}

/// Texto do .glint e os avisos (vão para stderr). `arquivo` é o nome que vira `effect` quando o
/// modelo não tem Folder raiz. Err = nome que não é identificador, ou um .glint que sairia com Erro
/// do check: o modelo é recusado inteiro, porque não há arquivo válido a gravar.
pub fn glint(dom: &WeakDom, arquivo: &str) -> Result<(String, Vec<String>), String> {
    let mut avisos = Vec::new();
    let mut todos: Vec<&Instance> = Vec::new();
    percorre(dom, dom.root(), &mut todos);

    let nome = filhos(dom, dom.root())
        .into_iter()
        .find(|i| i.class.as_str() == "Folder")
        .map_or_else(|| arquivo.to_string(), |i| i.name.clone());
    if !nome_ok(&nome) {
        return Err(format!("efeito `{nome}` não é identificador (letras, dígitos e _)"));
    }

    let mut usados: HashSet<String> = todos.iter().map(|i| i.name.clone()).collect();
    let nomes: HashMap<Ref, &str> = todos.iter().map(|&i| (i.referent(), i.name.as_str())).collect();
    let mut scripts: Vec<&str> = Vec::new();
    let mut objetos: Vec<&Instance> = Vec::new();
    for &i in &todos {
        match i.class.as_str() {
            "Folder" => {}
            "ModuleScript" => scripts.push(i.name.as_str()),
            // Parts `Ancora_<x>` são só o ponto de ancoragem do modelo, não objetos.
            "Part" if i.name.starts_with("Ancora_") => {
                let ancora = &i.name["Ancora_".len()..];
                if !ANCORAS_OBJETO.contains(&ancora) {
                    avisos.push(format!(
                        "{} não é âncora do Glint (root, hand, weapon.base, weapon.tip, target ou world); o que está nela ficou de fora",
                        i.name
                    ));
                }
            }
            _ => objetos.push(i),
        }
    }

    // `todos` está em ordem de árvore (pai antes do filho), então cada pai já foi decidido.
    let mut emitidos: HashSet<Ref> = HashSet::new();
    let mut cabecas: Vec<(&Instance, Option<Cab>)> = Vec::new();
    for i in objetos {
        let cab = cabeca(dom, i, &emitidos, &mut usados, &mut avisos)?;
        if cab.is_some() {
            emitidos.insert(i.referent());
        }
        cabecas.push((i, cab));
    }

    let mut s = format!("effect {nome}\nstyle livre\n");
    for n in &scripts {
        s += &format!("# linha do tempo: veja o ModuleScript {} (não importada)\n", comentario(n));
    }
    s.push('\n');
    for (i, cab) in cabecas {
        match cab {
            None => s += &format!("# ignorado: {} {}\n", i.class.as_str(), comentario(&i.name)),
            Some(c) => {
                if let Some(apoio) = &c.apoio {
                    s += &format!("{apoio}\n");
                }
                let pai = dom.get_by_ref(i.parent()).map_or("", |p| p.name.as_str());
                let props = props(i, pai, &nomes, &emitidos, &mut avisos);
                if props.is_empty() {
                    s += &format!("{}\n", c.cabeca);
                } else {
                    s += &format!("{} {{ {} }}\n", c.cabeca, props.join(", "));
                }
            }
        }
    }

    let erros: Vec<check::Msg> = check::checar_com(&s, false)
        .into_iter()
        .filter(|m| m.nivel == check::Nivel::Erro)
        .collect();
    if !erros.is_empty() {
        return Err(check::formatar(&nome, &erros).trim_end().to_string());
    }
    Ok((s, avisos))
}

/// Identificador do .glint: letras, dígitos e `_` (o mesmo critério de valor.rs e texture.rs).
fn nome_ok(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Nome de comentário: quebra de linha vira espaço, senão o nome escreveria linhas no .glint.
fn comentario(s: &str) -> String {
    s.replace(['\r', '\n'], " ")
}

fn filhos<'a>(dom: &'a WeakDom, i: &Instance) -> Vec<&'a Instance> {
    i.children().iter().filter_map(|r| dom.get_by_ref(*r)).collect()
}

fn percorre<'a>(dom: &'a WeakDom, i: &Instance, saida: &mut Vec<&'a Instance>) {
    for f in filhos(dom, i) {
        saida.push(f);
        percorre(dom, f, saida);
    }
}

/// `base`, ou `base_2`, `base_3`... o primeiro nome que nenhum objeto do modelo usa. Guarda o escolhido.
fn nome_livre(base: String, usados: &mut HashSet<String>) -> String {
    let mut nome = base.clone();
    let mut k = 2;
    while usados.contains(&nome) {
        nome = format!("{base}_{k}");
        k += 1;
    }
    usados.insert(nome.clone());
    nome
}

/// Linhas do objeto. Ok(None) = fica de fora (classe não aceita, pai que não entrou no .glint, ou
/// pai que não cabe no formato); vira comentário com aviso. Err = nome que não é identificador.
fn cabeca(
    dom: &WeakDom,
    i: &Instance,
    emitidos: &HashSet<Ref>,
    usados: &mut HashSet<String>,
    avisos: &mut Vec<String>,
) -> Result<Option<Cab>, String> {
    let (classe, nome) = (i.class.as_str(), i.name.as_str());
    if !ACEITAS.contains(&classe) {
        avisos.push(format!("classe {classe} não é aceita pelo Glint; {nome} ficou de fora"));
        return Ok(None);
    }
    if !nome_ok(nome) {
        return Err(format!("{classe} `{nome}` não é identificador (letras, dígitos e _)"));
    }
    let Some(pai) = dom.get_by_ref(i.parent()) else {
        return Ok(None);
    };
    let (pai_classe, pai_nome) = (pai.class.as_str(), pai.name.as_str());
    // Part `Ancora_<x>` com x de ANCORAS_OBJETO é pai válido; Folder é o contêiner do efeito.
    let ancora = pai_nome.strip_prefix("Ancora_").filter(|_| pai_classe == "Part");
    let pai_ok = match ancora {
        Some(a) => ANCORAS_OBJETO.contains(&a),
        None => pai_classe == "Folder" || emitidos.contains(&pai.referent()),
    };
    if !pai_ok {
        avisos.push(format!("{classe} {nome}: pai {pai_nome} não entrou no .glint; ficou de fora"));
        return Ok(None);
    }
    let pos = posicao(i);
    // Só Part e Attachment têm posição e rotação no .glint (`at (x, y, z) rot (rx, ry, rz)`).
    let pos_txt = if matches!(classe, "Part" | "Attachment") { format!("{}{}", at(pos), rot_txt(giro_de(i))) } else { String::new() };

    // Emissor precisa de Attachment como pai. Se o pai é outro, ganha um Attachment de apoio no
    // lugar do pai, com nome livre.
    if classe == "ParticleEmitter" {
        if pai_classe == "Attachment" {
            let cabeca = format!("layer {nome}: ParticleEmitter in {pai_nome}");
            return Ok(Some(Cab { apoio: None, cabeca }));
        }
        let ap = nome_livre(format!("{nome}_ponto"), usados);
        let (lugar, p) = match (ancora, pai_classe) {
            (Some(a), _) => (a, [0.0; 3]),
            (None, "Part") => ("world", posicao(pai)),
            _ if pai_nome == "Camera" => ("camera", [0.0; 3]),
            _ => ("world", [0.0; 3]),
        };
        avisos.push(format!("ParticleEmitter {nome}: pai {pai_nome} não é Attachment; Attachment {ap} criado para ele"));
        return Ok(Some(Cab {
            apoio: Some(format!("Attachment {ap} on {lugar}{}", at(p))),
            cabeca: format!("layer {nome}: ParticleEmitter in {ap}"),
        }));
    }

    // Part `Ancora_<x>` é o ponto de ancoragem do modelo: o que cabe nela é `on x`, como em `regra` do check.
    if let Some(a) = ancora {
        let cabe = match classe {
            "Attachment" | "Part" => true,
            "Highlight" => matches!(a, "target" | "root"),
            _ => false,
        };
        if !cabe {
            avisos.push(format!("{classe} {nome}: {pai_nome} não aceita {classe}; ficou de fora"));
            return Ok(None);
        }
        let cabeca = format!("{classe} {nome} on {a}{pos_txt}");
        return Ok(Some(Cab { apoio: None, cabeca }));
    }

    let cabeca = match (pai_classe, pai_nome) {
        ("Folder", "Camera") => format!("{classe} {nome} on camera{pos_txt}"),
        ("Folder", _) => format!("{classe} {nome} on world{pos_txt}"),
        ("Part", _) if classe == "Attachment" => {
            let p = posicao(pai);
            let soma = [p[0] + pos[0], p[1] + pos[1], p[2] + pos[2]];
            // A rotação do Attachment vem depois da do pai, como no CFrame do mundo.
            let giro = sim::mul(giro_de(pai), giro_de(i));
            format!("{classe} {nome} on world{}{}", at(soma), rot_txt(giro))
        }
        ("Part" | "Attachment", _) => format!("{classe} {nome} in {pai_nome}"),
        (outra, _) => {
            avisos.push(format!("{classe} {nome}: pai {outra} não cabe no .glint; ficou de fora"));
            return Ok(None);
        }
    };
    Ok(Some(Cab { apoio: None, cabeca }))
}

fn at(p: [f32; 3]) -> String {
    format!(" at ({}, {}, {})", p[0], p[1], p[2])
}

/// Posição do CFrame (Part e Attachment gravam a posição nele; ver exportar).
fn posicao(i: &Instance) -> [f32; 3] {
    match i.properties.get(&ustr("CFrame")) {
        Some(Variant::CFrame(c)) => [c.position.x, c.position.y, c.position.z],
        _ => [0.0; 3],
    }
}

/// Matriz de rotação do CFrame (Part e Attachment). Identidade se não tem CFrame.
fn giro_de(i: &Instance) -> M3 {
    match i.properties.get(&ustr("CFrame")) {
        Some(Variant::CFrame(c)) => {
            let linha = |v: rbx_dom_weak::types::Vector3| [v.x as f64, v.y as f64, v.z as f64];
            [linha(c.orientation.x), linha(c.orientation.y), linha(c.orientation.z)]
        }
        _ => sim::rotation_matrix([0.0; 3]),
    }
}

/// ` rot (rx, ry, rz)` em graus, arredondado a 0.01°; vazio quando a rotação é identidade.
fn rot_txt(m: M3) -> String {
    let a = sim::angles(m).map(|x| (x * 100.0).round() / 100.0 + 0.0);
    if a.iter().all(|x| *x == 0.0) {
        String::new()
    } else {
        format!(" rot ({}, {}, {})", a[0], a[1], a[2])
    }
}

/// `Prop = valor` das props fora do padrão, e as referências a objetos do efeito.
fn props(
    i: &Instance,
    pai_nome: &str,
    nomes: &HashMap<Ref, &str>,
    emitidos: &HashSet<Ref>,
    avisos: &mut Vec<String>,
) -> Vec<String> {
    let (classe, nome) = (i.class.as_str(), i.name.as_str());
    let mut v = Vec::new();
    for (prop, tipo) in exportar::propriedades(classe) {
        let Some(val) = i.properties.get(&ustr(&prop)) else {
            continue;
        };
        if padrao(classe, &prop) == Some(val) {
            continue;
        }
        let Some(t) = texto(val, &tipo) else {
            avisos.push(format!("{nome}.{prop}: valor sem conversão para o .glint; ficou de fora"));
            continue;
        };
        if tipo == Type::Content && t.starts_with("rbxassetid://") {
            let aviso = format!("textura {t}: sem arquivo para a prévia; ligue uma textura com glint assets ligar");
            if !avisos.contains(&aviso) {
                avisos.push(aviso);
            }
        }
        // O banco grava a textura do Decal como TextureContent; o .glint escreve `Texture`.
        let nome_glint = if classe == "Decal" && prop == "TextureContent" { "Texture" } else { prop.as_str() };
        v.push(format!("{nome_glint} = {t}"));
    }
    for prop in ["Attachment0", "Attachment1", "Adornee"] {
        if !exportar::e_referencia(classe, prop) {
            continue;
        }
        let Some(Variant::Ref(r)) = i.properties.get(&ustr(prop)) else {
            continue;
        };
        let Some(alvo) = nomes.get(r) else {
            continue;
        };
        // Highlight sem Adornee aponta para a própria âncora: é o padrão do export, não entra.
        if *alvo == pai_nome && alvo.starts_with("Ancora_") {
            continue;
        }
        if emitidos.contains(r) {
            v.push(format!("{prop} = {alvo}"));
        } else {
            avisos.push(format!("{nome}.{prop} aponta para {alvo}, que não ficou no .glint; ficou de fora"));
        }
    }
    v
}

/// Padrão do banco para `prop` de `classe`, subindo pelas superclasses.
fn padrao(classe: &str, prop: &str) -> Option<&'static Variant> {
    let db = get_bundled();
    let mut atual = db.classes.get(classe);
    while let Some(c) = atual {
        if let Some(v) = c.default_properties.get(prop) {
            return Some(v);
        }
        atual = c.superclass.and_then(|s| db.classes.get(s));
    }
    None
}

/// Texto de `v` no formato de valor do .glint (o que `valor.rs` lê para `tipo`). None = sem conversão.
fn texto(v: &Variant, tipo: &Type) -> Option<String> {
    Some(match (tipo, v) {
        (Type::Number, Variant::Float32(x)) => x.to_string(),
        (Type::Number, Variant::Float64(x)) => x.to_string(),
        (Type::Integer, Variant::Int32(n)) => n.to_string(),
        (Type::Integer, Variant::Int64(n)) => n.to_string(),
        (Type::Bool, Variant::Bool(b)) => b.to_string(),
        (Type::Text, Variant::String(s)) if !s.contains('"') => format!("\"{s}\""),
        (Type::Content, Variant::ContentId(c)) => conteudo(c.as_str())?,
        (Type::Content, Variant::Content(c)) => conteudo(c.as_uri()?)?,
        (Type::Color3, Variant::Color3(c)) => {
            format!("#{:02X}{:02X}{:02X}", canal(c.r), canal(c.g), canal(c.b))
        }
        (Type::Vector3, Variant::Vector3(p)) => format!("({}, {}, {})", p.x, p.y, p.z),
        (Type::Vector2, Variant::Vector2(p)) => format!("({}, {})", p.x, p.y),
        (Type::NumberRange, Variant::NumberRange(r)) => format!("{}..{}", r.min, r.max),
        (Type::NumberSequence, Variant::NumberSequence(s)) => {
            let pontos: Vec<String> = s
                .keypoints
                .iter()
                .map(|k| match k.envelope {
                    e if e == 0.0 => format!("{}:{}", k.time, k.value),
                    e => format!("{}:{}~{}", k.time, k.value, e),
                })
                .collect();
            format!("[{}]", pontos.join(", "))
        }
        (Type::ColorSequence, Variant::ColorSequence(s)) => {
            let pontos: Vec<String> = s
                .keypoints
                .iter()
                .map(|k| format!("{}:#{:02X}{:02X}{:02X}", k.time, canal(k.color.r), canal(k.color.g), canal(k.color.b)))
                .collect();
            format!("[{}]", pontos.join(", "))
        }
        (Type::Enum(nome), Variant::Enum(e)) => {
            let item = get_bundled().enums.get(nome.as_str())?.items.iter().find(|(_, n)| **n == e.to_u32())?;
            item.0.to_string()
        }
        _ => return None,
    })
}

/// Textura por rbxassetid vai direto; outro conteúdo vai entre aspas.
fn conteudo(s: &str) -> Option<String> {
    if s.starts_with("rbxassetid://") {
        Some(s.to_string())
    } else if s.is_empty() || s.contains('"') {
        None
    } else {
        Some(format!("\"{s}\""))
    }
}

/// Canal 0..1 do banco para 0..255 (o inverso do `rgb` do export).
fn canal(x: f32) -> u8 {
    (x * 255.0).round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Efeito com Attachment girado vai ao .rbxmx e volta: o rot tem que sair igual.
    #[test]
    fn rot_ida_e_volta() {
        let fonte = "effect x
Attachment a on root at (1, 2, 3) rot (10, 20, 90)
Attachment b on root at (0, 0, 0)
";
        let e = crate::format::parse(fonte).expect("lê");
        let bytes = exportar::gerar_rbxmx(&e, &HashMap::new(), "x.glint").expect("gera");
        let dom = rbx_xml::from_reader_default(bytes.as_slice()).expect("lê rbxmx");
        let (glint, _) = glint(&dom, "x").expect("importa");
        assert!(glint.contains("Attachment a on root at (1, 2, 3) rot (10, 20, 90)"), "{glint}");
        assert!(glint.contains("Attachment b on root at (0, 0, 0)
"), "{glint}");
        assert!(!glint.contains("rot (0, 0, 0)"), "{glint}");
    }
}
