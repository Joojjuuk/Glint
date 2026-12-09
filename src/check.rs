//! Verificação Camada 1 (PLANO §5): o que não exportaria para o Roblox. Marco 1: também
//! timeline e paletas. Marco 2: Beam, Trail, Highlight, Part, SpecialMesh, Decal e efeitos de tela.

use crate::schema::{self, Limit, Type};
use crate::format::{self, Action, Effect, Object, Parent, Palette, RawProp};
use crate::value::{self, Value};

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
const ANCORAS: [&str; 7] = ["root", "hand", "weapon.base", "weapon.tip", "target", "world", "camera"];
/// Âncoras de objeto: `camera` é só para efeitos de tela.
const ANCORAS_OBJETO: &[&str] = &["root", "hand", "weapon.base", "weapon.tip", "target", "world"];

#[derive(Debug, Clone, PartialEq)]
pub enum Level {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Msg {
    pub level: Level,
    pub linha: usize,
    pub texto: String,
    pub conserto: Option<String>,
}

fn erro(linha: usize, texto: impl Into<String>, conserto: Option<String>) -> Msg {
    Msg { level: Level::Error, linha, texto: texto.into(), conserto }
}

fn aviso(linha: usize, texto: &str) -> Msg {
    Msg { level: Level::Warning, linha, texto: texto.into(), conserto: None }
}

/// Verifica a fonte de um .glint, com os avisos de estilo se a Criação estiver ligada.
/// Vazio = nada a corrigir; ordenado por linha.
pub fn check(fonte: &str) -> Vec<Msg> {
    check_with(fonte, crate::creation::enabled())
}

/// Como `check`, com a Criação ligada ou não (os avisos de estilo só valem ligada).
pub fn check_with(fonte: &str, criacao: bool) -> Vec<Msg> {
    let efeito = match format::parse(fonte) {
        Ok(e) => e,
        Err(erros) => return erros.into_iter().map(|e| erro(e.line, e.msg, None)).collect(),
    };
    let mut msgs = Vec::new();
    if let Some((nome, linha)) = &efeito.style {
        match nome.as_str() {
            "anime" | "realistic" | "cartoon" | "pixel" | "free" => {}
            _ => {
                let conserto = "use anime, realistic, cartoon, pixel ou free".to_string();
                msgs.push(erro(*linha, format!("estilo `{nome}` não existe"), Some(conserto)));
            }
        }
    }
    for o in &efeito.objects {
        if !ACEITAS.contains(&o.class_name.as_str()) {
            msgs.push(classe_recusada(o));
            continue;
        }
        checar_pai(&efeito, o, &mut msgs);
        checar_props(&efeito, o, criacao, &mut msgs);
        checar_obrigatorias(o, &mut msgs);
    }
    checar_highlights(&efeito, &mut msgs);
    checar_disparadas(&efeito, &mut msgs);
    checar_timeline(&efeito, &mut msgs);
    msgs.sort_by_key(|m| m.linha);
    msgs
}

fn classe_recusada(o: &Object) -> Msg {
    let c = o.class_name.as_str();
    if schema::class_exists(c) {
        let texto = format!("classe {c} fora do escopo do Glint (marco 2: {})", ACEITAS.join(", "));
        erro(o.line, texto, None)
    } else {
        // Prefixo antes da distância: com Levenshtein puro, `Particula` ficaria
        // mais perto de `PointLight` (8) que de `ParticleEmitter` (9).
        let sugestao = ACEITAS
            .iter()
            .copied()
            .min_by_key(|x| (std::cmp::Reverse(prefixo_comum(c, x)), distancia(c, x)))
            .map(|x| format!("quis dizer `{x}`?"));
        erro(o.line, format!("classe {c} não existe no Roblox"), sugestao)
    }
}

/// Quantos caracteres iniciais batem, sem diferenciar maiúsculas.
fn prefixo_comum(a: &str, b: &str) -> usize {
    a.chars()
        .zip(b.chars())
        .take_while(|(x, y)| x.eq_ignore_ascii_case(y))
        .count()
}

/// Onde a classe pode ficar: pais declarados (`in`), âncoras (`on`) e a fonte da regra.
struct Regra {
    pais: &'static [&'static str],
    ancoras: &'static [&'static str],
    fonte: &'static str,
}

/// Regras de pai do marco 2. As fontes citam data/doc_m2.md quando a doc fixa o fato; o resto
/// é decisão do Glint e a fonte diz isso.
fn regra(classe: &str) -> Option<Regra> {
    let (pais, ancoras, fonte): (&[&str], &[&str], &str) = match classe {
        "Attachment" => (
            &["Part"],
            ANCORAS_OBJETO,
            "data/doc_m2.md, Beam: Attachments descendem do Workspace; camera só recebe efeitos de tela",
        ),
        "Part" => (
            &[],
            ANCORAS_OBJETO,
            "decisão do Glint; camera só recebe efeitos de tela (data/doc_m2.md, ColorCorrectionEffect)",
        ),
        "PointLight" => (
            &["Attachment", "Part"],
            &[],
            "data/doc_m2.md, PointLight: só ilumina como filho de BasePart ou Attachment (doc 2026-12-07)",
        ),
        "ParticleEmitter" => (&["Attachment", "Part"], &[], "decisão do Glint; data/doc_m2.md não fixa o pai"),
        "Beam" | "Trail" => (
            &["Attachment", "Part"],
            &[],
            "data/doc_m2.md, Beam e Trail: o efeito liga dois Attachments descendentes do Workspace",
        ),
        "Highlight" => (&["Part"], &["target", "root"], "data/doc_m2.md, Highlight: Adornee = alvo"),
        "SpecialMesh" => (&["Part"], &[], "data/doc_m2.md, SpecialMesh: MeshType é malha da BasePart pai"),
        "Decal" => (&["Part"], &[], "data/doc_m2.md, Decal: imagem numa face da BasePart pai"),
        "ColorCorrectionEffect" | "BloomEffect" => (
            &[],
            &["camera"],
            "data/doc_m2.md, ColorCorrectionEffect e BloomEffect: só funcionam em Workspace.CurrentCamera",
        ),
        _ => return None,
    };
    Some(Regra { pais, ancoras, fonte })
}

/// Conserto de pai: o que a classe aceita e a fonte da regra.
fn conserto_pai(c: &str, r: &Regra) -> String {
    let mut partes: Vec<String> = Vec::new();
    if !r.ancoras.is_empty() {
        partes.push(format!("on {}", r.ancoras.join(", ")));
    }
    partes.extend(r.pais.iter().map(|p| format!("in {p}")));
    format!("{c} vai {}; fonte: {}", partes.join(" ou "), r.fonte)
}

fn checar_pai(e: &Effect, o: &Object, msgs: &mut Vec<Msg>) {
    let c = o.class_name.as_str();
    let Some(r) = regra(c) else {
        return;
    };
    let conserto = conserto_pai(c, &r);
    match &o.parent {
        Parent::Anchor { name: nome, pos, rot } => {
            if !ANCORAS.contains(&nome.as_str()) {
                msgs.push(erro(o.line, format!("âncora `{nome}` não existe"), Some(conserto.clone())));
            } else if !r.ancoras.contains(&nome.as_str()) {
                msgs.push(erro(o.line, format!("{c} não fica em `{nome}`"), Some(conserto)));
            }
            if let Some(p) = pos {
                if !matches!(c, "Attachment" | "Part") {
                    msgs.push(erro(o.line, format!("{c} não usa `at (x, y, z)`"), None));
                } else if let Err(err) = value::parse(&Type::Vector3, p) {
                    msgs.push(erro(o.line, format!("posição de {}: {err}", o.name), None));
                }
            }
            if let Some(r) = rot {
                if !matches!(c, "Attachment" | "Part") {
                    msgs.push(erro(o.line, format!("{c} não usa `rot (rx, ry, rz)`"), None));
                } else if let Err(err) = value::parse(&Type::Vector3, r) {
                    msgs.push(erro(o.line, format!("rotação de {}: {err}", o.name), None));
                }
            }
        }
        Parent::Object(pai) => {
            if r.pais.is_empty() {
                msgs.push(erro(o.line, format!("{c} não fica `in` {pai}"), Some(conserto)));
            } else {
                let ok = e
                    .objects
                    .iter()
                    .find(|x| x.name == *pai)
                    .is_some_and(|x| r.pais.contains(&x.class_name.as_str()));
                if !ok {
                    let texto = format!("pai de {c} tem de ser {} declarado: `{pai}`", r.pais.join(" ou "));
                    msgs.push(erro(o.line, texto, Some(conserto)));
                }
            }
        }
    }
}

/// Props de referência a objeto (tipo `Ref` do banco): a classe que apontam e a fonte.
fn classe_ref(c: &str, prop: &str) -> Option<(&'static str, &'static str)> {
    match (c, prop) {
        ("Beam", "Attachment0" | "Attachment1") => {
            Some(("Attachment", "data/doc_m2.md, Beam: Attachment0 e Attachment1 são Attachments"))
        }
        ("Trail", "Attachment0" | "Attachment1") => {
            Some(("Attachment", "data/doc_m2.md, Trail: as posições vêm dos dois attachments"))
        }
        ("Highlight", "Adornee") => Some(("Part", "data/doc_m2.md, Highlight: Adornee = alvo")),
        _ => None,
    }
}

/// Beam e Trail precisam de Attachment0 e Attachment1 setados.
fn checar_obrigatorias(o: &Object, msgs: &mut Vec<Msg>) {
    for p in ["Attachment0", "Attachment1"] {
        let Some((esperada, fonte)) = classe_ref(&o.class_name, p) else {
            continue;
        };
        if !o.props.iter().any(|x| x.name == p) {
            let conserto = format!("ponha {p} = <{esperada} declarado>; fonte: {fonte}");
            msgs.push(erro(o.line, format!("{} {} sem {p}", o.class_name, o.name), Some(conserto)));
        }
    }
}

/// Prop de referência: o texto é o nome de um objeto declarado da classe que ela aponta.
fn checar_ref(e: &Effect, c: &str, nome: &str, txt: &str, linha: usize, msgs: &mut Vec<Msg>) {
    let Some((esperada, fonte)) = classe_ref(c, nome) else {
        let texto = format!("{c}.{nome} é referência a objeto, e o .glint ainda não aceita essa prop");
        msgs.push(erro(linha, texto, None));
        return;
    };
    let obj = txt.trim();
    let conserto = format!("aponte para um {esperada} declarado; fonte: {fonte}");
    match e.objects.iter().find(|x| x.name == obj) {
        None => msgs.push(erro(linha, format!("`{obj}` não declarado"), Some(conserto))),
        Some(x) if x.class_name != esperada => {
            let texto = format!("{c}.{nome} tem de ser um {esperada} declarado: `{obj}` é {}", x.class_name);
            msgs.push(erro(linha, texto, Some(conserto)));
        }
        Some(_) => {}
    }
}

/// Studio mostra 255 Highlight ao mesmo tempo no cliente; os desligados também ocupam vaga.
fn checar_highlights(e: &Effect, msgs: &mut Vec<Msg>) {
    let hs: Vec<&Object> = e.objects.iter().filter(|o| o.class_name == "Highlight").collect();
    if let Some(o) = hs.get(255) {
        let texto = format!("{} Highlight: mais de 255 (doc Highlight)", hs.len());
        let conserto = "fonte: data/doc_m2.md, Highlight: \"Studio only displays 255 simultaneous Highlight instances on the client\"";
        msgs.push(erro(o.line, texto, Some(conserto.into())));
    }
}

fn checar_props(e: &Effect, o: &Object, criacao: bool, msgs: &mut Vec<Msg>) {
    let c = o.class_name.as_str();
    let mut vistas: Vec<&str> = Vec::new();
    let mut lidos: Vec<(&RawProp, Value)> = Vec::new();
    for p in &o.props {
        let nome = p.name.as_str();
        let v = checar_prop(e, c, nome, &p.value, p.line, msgs);
        if vistas.contains(&nome) {
            msgs.push(erro(p.line, format!("{nome} repetida"), None));
            continue;
        }
        vistas.push(nome);
        if let Some(v) = v {
            lidos.push((p, v));
        }
    }
    avisos(c, &lidos, msgs);
    if criacao {
        avisos_estilo(e, o, &lidos, msgs);
    }
}

/// Confere uma prop de `c` com o texto `txt`: existe, não é obsoleta, é escrevível,
/// o valor lê como o tipo dela (com paleta e textura), item de enum e dentro do limite.
/// Devolve o valor lido, se deu certo.
fn checar_prop(e: &Effect, c: &str, nome: &str, txt: &str, linha: usize, msgs: &mut Vec<Msg>) -> Option<Value> {
    let Some(info) = schema::prop(c, nome) else {
        let todas = schema::props(c);
        let sugestao = mais_parecida(nome, todas.iter().map(|(n, _)| n.as_str()))
            .filter(|(_, d)| *d <= 3)
            .map(|(z, _)| format!("quis dizer `{z}`?"));
        msgs.push(erro(linha, format!("{c}.{nome} não existe"), sugestao));
        return None;
    };
    if info.deprecated {
        let conserto = schema::replacement(c, nome).map(|s| format!("use `{s}`"));
        msgs.push(erro(linha, format!("{c}.{nome} está obsoleta"), conserto));
    }
    if !info.writable {
        msgs.push(erro(linha, format!("{c}.{nome} não pode ser escrita por script"), None));
    }
    if info.ty == Type::Other("Ref".into()) {
        checar_ref(e, c, nome, txt, linha, msgs);
        return None;
    }
    let v = if info.ty == Type::Content && eh_referencia(txt) {
        // `nome` ou `nome.camada` de textura declarada, não um caminho ou rbxassetid.
        // A camada só é conferida no `glint run`, que tem as folhas.
        let nome = txt.trim().split('.').next().unwrap_or("");
        if e.textures.iter().any(|t| t.name == nome) {
            Value::Text(txt.trim().into())
        } else {
            msgs.push(erro(linha, format!("textura `{nome}` não declarada"), None));
            return None;
        }
    } else {
        match ler_com_paleta(&info.ty, txt, &e.palettes) {
            Ok(v) => v,
            Err(err) => {
                msgs.push(erro(linha, format!("{c}.{nome}: {err}"), None));
                return None;
            }
        }
    };
    if let (Type::Enum(n), Value::Enum(item)) = (&info.ty, &v) {
        if let Some(conserto) = item_fora(n, item) {
            msgs.push(erro(linha, format!("{c}.{nome}: `{item}` não é item de {n}"), Some(conserto)));
        }
    }
    if let Some(l) = schema::limit(c, nome) {
        checar_limite(c, nome, l, &v, linha, msgs);
    }
    Some(v)
}

/// Lê `txt` como `tipo`; em cor, antes troca `paleta.n` pela cor.
fn ler_com_paleta(tipo: &Type, txt: &str, paletas: &[Palette]) -> Result<Value, String> {
    match tipo {
        Type::Color3 | Type::ColorSequence => value::parse(tipo, &resolver_paletas(txt, paletas)?),
        _ => value::parse(tipo, txt),
    }
}

/// Troca cada `paleta.n` (n a partir de 1) pela cor correspondente.
fn resolver_paletas(txt: &str, paletas: &[Palette]) -> Result<String, String> {
    let mut out = String::new();
    let mut palavra = String::new();
    for ch in txt.chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '.' {
            palavra.push(ch);
        } else {
            out.push_str(&trocar_palavra(&palavra, paletas)?);
            palavra.clear();
            out.push(ch);
        }
    }
    out.push_str(&trocar_palavra(&palavra, paletas)?);
    Ok(out)
}

/// `nome.n` com nome de identificador e n dígitos vira a cor; outra palavra fica como está.
fn trocar_palavra(p: &str, paletas: &[Palette]) -> Result<String, String> {
    let Some((nome, n)) = p.split_once('.') else {
        return Ok(p.into());
    };
    let ident_nome = nome.starts_with(|c: char| c.is_ascii_alphabetic())
        && nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !ident_nome || n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(p.into());
    }
    let Some(pal) = paletas.iter().find(|x| x.name == nome) else {
        return Err(format!("paleta `{nome}` não declarada"));
    };
    let indice = n.parse::<usize>().ok().and_then(|i| i.checked_sub(1));
    match indice.and_then(|i| pal.colors.get(i)) {
        Some(cor) => Ok(cor.clone()),
        None => Err(format!("cor `{p}` não existe (paleta {nome} tem {} cores)", pal.colors.len())),
    }
}

/// `nome` ou `nome.camada`, com só letras, dígitos e `_` em cada parte: sem `://` e sem aspas,
/// então é referência de textura.
fn eh_referencia(txt: &str) -> bool {
    let ident = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    match txt.trim().split_once('.') {
        Some((nome, camada)) => ident(nome) && ident(camada),
        None => ident(txt.trim()),
    }
}

/// Conserto com os itens do enum, se `item` não for um deles.
fn item_fora(enum_nome: &str, item: &str) -> Option<String> {
    let itens = schema::enum_items(enum_nome);
    (!itens.iter().any(|i| i == item)).then(|| format!("itens: {}", itens.join(", ")))
}

/// Todo ParticleEmitter que aparece em algum `emit` tem de ter Rate = 0 (PLANO §5, Camada 2).
fn checar_disparadas(e: &Effect, msgs: &mut Vec<Msg>) {
    let disparados: Vec<&str> = e
        .timeline
        .iter()
        .filter_map(|ev| match &ev.action {
            Action::Emit { obj, .. } => Some(obj.as_str()),
            _ => None,
        })
        .collect();
    for o in &e.objects {
        if o.class_name != "ParticleEmitter" || !disparados.contains(&o.name.as_str()) {
            continue;
        }
        let rate_zero = o
            .props
            .iter()
            .find(|p| p.name == "Rate")
            .is_some_and(|p| value::parse(&Type::Number, &p.value) == Ok(Value::Num(0.)));
        if !rate_zero {
            let texto = format!("`{}` é disparada por emit, mas Rate não é 0", o.name);
            let conserto = "escreva Rate = 0 (o padrão do banco é 20)".to_string();
            msgs.push(erro(o.line, texto, Some(conserto)));
        }
    }
}

/// Objeto declarado de classe aceita, ou erro se não for declarado.
fn alvo<'a>(e: &'a Effect, obj: &str, linha: usize, msgs: &mut Vec<Msg>) -> Option<&'a Object> {
    let Some(o) = e.objects.iter().find(|o| o.name == obj) else {
        msgs.push(erro(linha, format!("`{obj}` não declarado"), None));
        return None;
    };
    // Classe recusada já tem erro próprio; não checa as props dela.
    ACEITAS.contains(&o.class_name.as_str()).then_some(o)
}

fn checar_timeline(e: &Effect, msgs: &mut Vec<Msg>) {
    for ev in &e.timeline {
        if ev.t < 0. {
            msgs.push(erro(ev.line, "tempo negativo", None));
        }
        match &ev.action {
            Action::Emit { obj, n } => {
                match e.objects.iter().find(|o| o.name == *obj) {
                    None => msgs.push(erro(ev.line, format!("`{obj}` não declarado"), None)),
                    Some(o) if o.class_name != "ParticleEmitter" => {
                        msgs.push(erro(ev.line, "emit só vale para ParticleEmitter", None));
                    }
                    Some(_) => {}
                }
                if *n < 1 {
                    msgs.push(erro(ev.line, format!("emit precisa de n >= 1 (veio {n})"), None));
                }
            }
            Action::Set { obj, prop, value: valor } => {
                if let Some(o) = alvo(e, obj, ev.line, msgs) {
                    checar_prop(e, &o.class_name, prop, valor, ev.line, msgs);
                }
            }
            Action::Tween { .. } => checar_tween(e, ev.line, &ev.action, msgs),
        }
    }
}

fn checar_tween(e: &Effect, linha: usize, acao: &Action, msgs: &mut Vec<Msg>) {
    let Action::Tween { obj, prop, from: de, to: para, dur, style: estilo, direction: direcao } = acao else {
        return;
    };
    let Some(o) = alvo(e, obj, linha, msgs) else {
        return;
    };
    let c = o.class_name.as_str();
    let Some(info) = schema::prop(c, prop) else {
        msgs.push(erro(linha, format!("{c}.{prop} não existe"), None));
        return;
    };
    if !info.writable {
        msgs.push(erro(linha, format!("{c}.{prop} não pode ser escrita por script"), None));
        return;
    }
    if !schema::tweenable(&info.ty) {
        let texto = format!("tween {obj}.{prop} → é {:?}; o TweenService não anima", info.ty);
        let conserto = format!("mude {prop} na camada (pela vida da partícula) ou anime Brightness");
        msgs.push(erro(linha, texto, Some(conserto)));
        return;
    }
    for txt in [de, para] {
        if let Err(err) = ler_com_paleta(&info.ty, txt, &e.palettes) {
            msgs.push(erro(linha, format!("tween {obj}.{prop}: {err}"), None));
        }
    }
    if !(*dur > 0.) {
        msgs.push(erro(linha, format!("tween {obj}.{prop}: duração tem de ser maior que 0"), None));
    }
    // Sem estilo/direção, vale o padrão do TweenInfo.new: Quad, Out
    // (doc TweenInfo, 2026-12-07).
    if let Some(s) = estilo {
        if let Some(conserto) = item_fora("EasingStyle", s) {
            msgs.push(erro(linha, format!("tween {obj}.{prop}: `{s}` não é item de EasingStyle"), Some(conserto)));
        }
    }
    if let Some(d) = direcao {
        if let Some(conserto) = item_fora("EasingDirection", d) {
            let texto = format!("tween {obj}.{prop}: `{d}` não é item de EasingDirection");
            msgs.push(erro(linha, texto, Some(conserto)));
        }
    }
}

/// Confere Num, as duas pontas de Faixa e o valor (não o envelope) de SeqNum.
fn checar_limite(c: &str, nome: &str, l: &Limit, v: &Value, linha: usize, msgs: &mut Vec<Msg>) {
    let valores = match v {
        Value::Num(n) => vec![*n],
        Value::Range(a, b) => vec![*a, *b],
        Value::SeqNum(pontos) => pontos.iter().map(|p| p[1]).collect(),
        _ => return,
    };
    let fora = |x: f64| l.min.is_some_and(|m| x < m) || l.max.is_some_and(|m| x > m);
    if let Some(x) = valores.into_iter().find(|x| fora(*x)) {
        let intervalo = match (l.min, l.max) {
            (Some(a), Some(b)) => format!("[{a}, {b}]"),
            (Some(a), None) => format!("[{a}, ∞)"),
            (None, Some(b)) => format!("(-∞, {b}]"),
            (None, None) => "(-∞, ∞)".into(),
        };
        let texto = format!("{c}.{nome} = {x} fora de {intervalo}");
        msgs.push(erro(linha, texto, Some(format!("fonte: {}", l.source))));
    }
}

/// Avisos da doc (2026-12-07) sobre valores que são válidos mas não funcionam direito.
fn avisos(c: &str, lidos: &[(&RawProp, Value)], msgs: &mut Vec<Msg>) {
    if c == "Beam" {
        return aviso_segmentos(lidos, msgs);
    }
    if c != "ParticleEmitter" {
        return;
    }
    let lido = |nome: &str| lidos.iter().find(|(p, _)| p.name == nome);
    if let Some((p, Value::Num(n))) = lido("Rate") {
        if *n > 100. {
            msgs.push(aviso(p.line, "Rate acima de 100/s: no celular o limite é 100/s"));
        }
    }
    if let Some((p, Value::Range(_, max))) = lido("Lifetime") {
        if *max == 0. {
            msgs.push(aviso(p.line, "Lifetime 0 não emite nada"));
        }
    }
    if let (Some((_, Value::Enum(modo))), Some((f, _))) = (lido("FlipbookMode"), lido("FlipbookFramerate")) {
        if modo == "OneShot" {
            let texto = "FlipbookFramerate é ignorada em OneShot; a velocidade vem do Lifetime";
            msgs.push(aviso(f.line, texto));
        }
    }
}

/// Beam precisa de n-1 segmentos, com n = pontos de Color ou Transparency (doc Beam, 2026-12-07).
fn aviso_segmentos(lidos: &[(&RawProp, Value)], msgs: &mut Vec<Msg>) {
    let lido = |nome: &str| lidos.iter().find(|(p, _)| p.name == nome);
    let Some((p, Value::Num(seg))) = lido("Segments") else {
        return;
    };
    let pontos = |nome: &str| match lido(nome) {
        Some((_, Value::SeqColor(pt))) => pt.len(),
        Some((_, Value::SeqNum(pt))) => pt.len(),
        _ => 0,
    };
    let n = pontos("Color").max(pontos("Transparency"));
    if n >= 2 && *seg < (n - 1) as f64 {
        let texto = format!(
            "Beam.Segments = {seg} < {} (pontos de Color/Transparency - 1); doc Beam: precisa de n-1 segmentos",
            n - 1
        );
        msgs.push(aviso(p.line, &texto));
    }
}

/// Avisos do estilo do efeito (PLANO §5, Camada 3): anime pede troca seca de quadro,
/// realistic pede quadros misturados, cartoon pede Size que cresce e volta, pixel pede
/// passos inteiros (creation/styles/*.md). Nunca viram erro.
fn avisos_estilo(e: &Effect, o: &Object, lidos: &[(&RawProp, Value)], msgs: &mut Vec<Msg>) {
    let lido = |nome: &str| lidos.iter().find(|(p, _)| p.name == nome);
    match e.style.as_ref().map(|(nome, _)| nome.as_str()) {
        Some("anime") if o.class_name == "ParticleEmitter" => {
            if let Some((p, Value::Bool(true))) = lido("FlipbookBlendFrames") {
                let texto = "estilo anime: FlipbookBlendFrames = true mistura os quadros (anime pede troca seca)";
                msgs.push(aviso(p.line, texto));
            }
        }
        Some("realistic") if o.class_name == "ParticleEmitter" => {
            let com_flipbook = matches!(lido("FlipbookLayout"), Some((_, Value::Enum(l))) if l != "None");
            let mistura = matches!(lido("FlipbookBlendFrames"), Some((_, Value::Bool(true))));
            if com_flipbook && !mistura {
                let texto = "estilo realistic: flipbook sem FlipbookBlendFrames = true (realistic pede quadros misturados)";
                msgs.push(aviso(o.line, texto));
            }
        }
        Some("cartoon") if o.role.as_deref() == Some("core") => {
            if let Some((p, Value::SeqNum(pts))) = lido("Size") {
                if sem_overshoot(pts) {
                    let texto = "estilo cartoon: Size do core sem passar do tamanho final (cartoon pede crescer além e voltar)";
                    msgs.push(aviso(p.line, texto));
                }
            }
        }
        Some("pixel") if o.class_name == "ParticleEmitter" => {
            if let Some((p, Value::Bool(true))) = lido("FlipbookBlendFrames") {
                let texto = "estilo pixel: FlipbookBlendFrames = true mistura os quadros (pixel pede passos inteiros)";
                msgs.push(aviso(p.line, texto));
            }
        }
        _ => {}
    }
}

/// Sequência de Size sem ponto intermediário maior que o último, e não constante.
fn sem_overshoot(pts: &[[f64; 3]]) -> bool {
    let Some(ultimo) = pts.last() else { return false };
    let constante = pts.iter().all(|p| p[1] == ultimo[1]);
    let passa = pts.len() > 2 && pts[1..pts.len() - 1].iter().any(|p| p[1] > ultimo[1]);
    !constante && !passa
}

/// Candidato de menor distância de edição (o primeiro, em caso de empate).
fn mais_parecida<'a>(alvo: &str, cands: impl Iterator<Item = &'a str>) -> Option<(&'a str, usize)> {
    cands.map(|c| (c, distancia(alvo, c))).min_by_key(|(_, d)| *d)
}

/// Distância de Levenshtein, com uma linha só da tabela.
fn distancia(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut linha: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut ant = linha[0];
        linha[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let antes_da_troca = linha[j + 1];
            linha[j + 1] = if ca == *cb {
                ant
            } else {
                1 + ant.min(linha[j]).min(antes_da_troca)
            };
            ant = antes_da_troca;
        }
    }
    linha[b.len()]
}

pub fn format(arquivo: &str, msgs: &[Msg]) -> String {
    let mut s = String::new();
    for m in msgs {
        let rotulo = match m.level {
            Level::Error => "ERRO ",
            Level::Warning => "AVISO",
        };
        s.push_str(&format!("{rotulo} {arquivo}:{}  {}\n", m.linha, m.texto));
        if let Some(c) = &m.conserto {
            s.push_str(&format!("      Conserto: {c}\n"));
        }
    }
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    const SLASH: &str = include_str!("../examples/slash_m0.glint");
    const ERROS: &str = include_str!("../examples/errors_m0.glint");
    const CAB: &str = "effect x\nAttachment a on root\n";

    /// Props numa única linha (linha 3) de um ParticleEmitter `c` no Attachment `a`.
    fn com_props(props: &str) -> Vec<Msg> {
        check(&format!("{CAB}layer c: ParticleEmitter in a {{ {props} }}"))
    }

    fn tem(msgs: &[Msg], level: Level, linha: usize, texto: &str) -> bool {
        msgs.iter()
            .any(|m| m.level == level && m.linha == linha && m.texto.contains(texto))
    }

    fn conserto_em(msgs: &[Msg], linha: usize, texto: &str) -> Option<String> {
        msgs.iter()
            .find(|m| m.linha == linha && m.texto.contains(texto))
            .and_then(|m| m.conserto.clone())
    }

    #[test]
    fn slash_m0_sem_nada() {
        assert!(check(SLASH).is_empty(), "{:?}", check(SLASH));
    }

    #[test]
    fn erros_m0_aponta_cada_tipo() {
        let m = check(ERROS);
        assert!(tem(&m, Level::Error, 5, "âncora `palm` não existe"));
        assert!(conserto_em(&m, 8, "não existe").unwrap().contains("SpreadAngle"));
        assert!(tem(&m, Level::Error, 9, "está obsoleta"));
        assert!(conserto_em(&m, 9, "obsoleta").unwrap().contains("SpreadAngle"));
        assert!(conserto_em(&m, 10, "não é item").unwrap().contains("Grid4x4"));
        assert!(tem(&m, Level::Error, 11, "LightInfluence = 2 fora de"));
        assert!(tem(&m, Level::Error, 12, "first time"));
        assert!(tem(&m, Level::Error, 13, "Rate = 500 fora de"));
        assert!(tem(&m, Level::Error, 14, "minimum greater than maximum"));
        assert!(tem(&m, Level::Error, 16, "`nothing`"));
        assert!(tem(&m, Level::Error, 17, "fora do escopo"));
    }

    #[test]
    fn erro_de_sintaxe_para_ali() {
        let m = check("Attachment a on root");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].level, Level::Error);
        assert!(m[0].texto.contains("missing `effect <name>`"));
    }

    #[test]
    fn classe_fora_do_escopo() {
        let m = check("effect x\nFire f in a");
        assert!(tem(&m, Level::Error, 2, "fora do escopo do Glint"));
    }

    #[test]
    fn classe_inexistente_sugere_aceita() {
        let m = check("effect x\nParticula p in a");
        assert!(tem(&m, Level::Error, 2, "classe Particula não existe no Roblox"));
        assert_eq!(conserto_em(&m, 2, "não existe").as_deref(), Some("quis dizer `ParticleEmitter`?"));
        let m = check("effect x\nPointlite f in a");
        assert_eq!(conserto_em(&m, 2, "não existe").as_deref(), Some("quis dizer `PointLight`?"));
    }

    #[test]
    fn classe_ruim_nao_checa_props() {
        let m = check("effect x\nParticula p in a { Naoexiste = 1 }");
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn ancora_inexistente_lista_as_certas() {
        let m = check("effect x\nAttachment a on palm");
        assert!(tem(&m, Level::Error, 2, "âncora `palm` não existe"));
        assert!(conserto_em(&m, 2, "âncora").unwrap().contains("root"));
    }

    #[test]
    fn posicao_invalida() {
        let m = check("effect x\nAttachment a on root at (1, 2)");
        assert!(tem(&m, Level::Error, 2, "posição de a"));
    }

    #[test]
    fn rotacao_invalida() {
        let m = check("effect x
Attachment a on root at (1, 2, 3) rot (0, 90)");
        assert!(tem(&m, Level::Error, 2, "rotação de a"));
        let m = check("effect x
Attachment a on root at (1, 2, 3) rot (0, 0, 90)");
        assert!(!m.iter().any(|x| x.texto.contains("rotação")));
    }

    #[test]
    fn rot_so_em_attachment_e_part() {
        let m = check("effect x
Highlight h on root at (0, 1, 0) rot (0, 0, 90)");
        assert!(tem(&m, Level::Error, 2, "Highlight não usa `rot (rx, ry, rz)`"));
    }

    #[test]
    fn pai_que_nao_e_attachment() {
        let m = check("effect x\nAttachment a on root\nlayer c: ParticleEmitter in nada");
        assert!(tem(&m, Level::Error, 3, "`nada`"));
    }

    #[test]
    fn variant_in_confere_o_attachment() {
        let m = check(&format!("{CAB}layer c: ParticleEmitter in a\nlayer d: variant c in nada"));
        assert!(tem(&m, Level::Error, 4, "pai de ParticleEmitter tem de ser Attachment ou Part declarado: `nada`"));
    }

    #[test]
    fn variant_in_attachment_existente_passa() {
        let m = check(&format!("{CAB}layer c: ParticleEmitter in a\nlayer d: variant c in a"));
        assert!(!m.iter().any(|x| x.linha == 4), "{m:?}");
    }

    #[test]
    fn pai_que_e_layer_nao_serve() {
        let m = check(&format!("{CAB}layer c: ParticleEmitter in a\nlayer d: ParticleEmitter in c"));
        assert!(tem(&m, Level::Error, 4, "`c`"));
    }

    #[test]
    fn prop_inexistente_sugere_perto() {
        let m = com_props("SpreadAngel = (15, 120)");
        assert!(tem(&m, Level::Error, 3, "ParticleEmitter.SpreadAngel não existe"));
        assert!(conserto_em(&m, 3, "não existe").unwrap().contains("SpreadAngle"));
    }

    #[test]
    fn prop_inexistente_longe_sem_sugestao() {
        let m = com_props("Zzzzzzzz = 1");
        assert!(tem(&m, Level::Error, 3, "não existe"));
        assert_eq!(conserto_em(&m, 3, "não existe"), None);
    }

    #[test]
    fn prop_obsoleta_com_substituto() {
        let m = com_props("VelocitySpread = 30");
        assert!(tem(&m, Level::Error, 3, "está obsoleta"));
        assert!(conserto_em(&m, 3, "obsoleta").unwrap().contains("SpreadAngle"));
    }

    #[test]
    fn prop_nao_escrevivel() {
        let m = check("effect x\nAttachment a on root { WorldRotation = (0,0,0) }");
        assert!(tem(&m, Level::Error, 2, "não pode ser escrita por script"));
    }

    #[test]
    fn prop_repetida() {
        let m = com_props("Rate = 1, Rate = 2");
        assert!(tem(&m, Level::Error, 3, "Rate repetida"));
    }

    #[test]
    fn valor_invalido() {
        let m = com_props("Size = [0.1:6, 1:8]");
        assert!(tem(&m, Level::Error, 3, "first time"));
    }

    #[test]
    fn item_de_enum_invalido() {
        let m = com_props("FlipbookLayout = Grid5x5");
        assert!(tem(&m, Level::Error, 3, "`Grid5x5` não é item de ParticleFlipbookLayout"));
        assert!(conserto_em(&m, 3, "não é item").unwrap().contains("Grid4x4"));
    }

    #[test]
    fn limite_de_numero() {
        let m = com_props("LightInfluence = 2");
        assert!(tem(&m, Level::Error, 3, "LightInfluence = 2 fora de [0, 1]"));
        assert!(conserto_em(&m, 3, "fora de").unwrap().starts_with("fonte: "));
    }

    #[test]
    fn limite_de_faixa_so_com_max() {
        let m = com_props("Lifetime = 1..25");
        assert!(tem(&m, Level::Error, 3, "Lifetime = 25 fora de (-∞, 20]"));
    }

    #[test]
    fn limite_de_sequencia_olha_valor_nao_envelope() {
        assert!(com_props("Transparency = [0:0~5, 1:0.5]").is_empty());
        let m = com_props("Transparency = [0:0, 1:2]");
        assert!(tem(&m, Level::Error, 3, "Transparency = 2 fora de [0, 1]"));
    }

    #[test]
    fn aviso_rate_acima_de_100() {
        let m = com_props("Rate = 500");
        assert!(tem(&m, Level::Error, 3, "Rate = 500 fora de"));
        assert!(tem(&m, Level::Warning, 3, "Rate acima de 100/s"));
        assert!(com_props("Rate = 100").is_empty());
    }

    #[test]
    fn aviso_lifetime_zero() {
        let m = com_props("Lifetime = 0");
        assert!(tem(&m, Level::Warning, 3, "Lifetime 0 não emite nada"));
    }

    #[test]
    fn aviso_framerate_em_oneshot() {
        let m = com_props("FlipbookMode = OneShot, FlipbookFramerate = 20");
        assert!(tem(&m, Level::Warning, 3, "FlipbookFramerate é ignorada em OneShot"));
        assert!(com_props("FlipbookFramerate = 20").is_empty());
    }

    /// Efeito com `style estilo` numa linha 2, âncora na 3 e um ParticleEmitter `c` na 4 com `props`.
    fn com_estilo(estilo: &str, props: &str) -> Vec<Msg> {
        // `check_with(.., true)`: o teste não depende de `.glint/config` no diretório de trabalho.
        check_with(&format!("effect x\n  style {estilo}\nAttachment a on root\nlayer c: ParticleEmitter in a {{ {props} }}"), true)
    }

    #[test]
    fn aviso_estilo_anime_com_blend_na_linha_da_prop() {
        let m = com_estilo("anime", "FlipbookBlendFrames = true");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(tem(&m, Level::Warning, 4, "estilo anime: FlipbookBlendFrames = true mistura os quadros"));
        assert!(com_estilo("anime", "FlipbookBlendFrames = false").is_empty());
    }

    #[test]
    fn aviso_estilo_realistic_flipbook_sem_blend_na_linha_do_objeto() {
        let m = com_estilo("realistic", "FlipbookLayout = Grid4x4");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(tem(&m, Level::Warning, 4, "estilo realistic: flipbook sem FlipbookBlendFrames = true"));
        assert!(com_estilo("realistic", "FlipbookLayout = Grid4x4, FlipbookBlendFrames = true").is_empty());
        assert!(com_estilo("realistic", "FlipbookLayout = None").is_empty());
        assert!(com_estilo("realistic", "Rate = 5").is_empty());
    }

    #[test]
    fn estilo_so_avisa_no_proprio_estilo() {
        assert!(com_props("FlipbookBlendFrames = true").is_empty());
        assert!(com_estilo("free", "FlipbookBlendFrames = true").is_empty());
        assert!(com_estilo("free", "FlipbookLayout = Grid4x4").is_empty());
    }

    #[test]
    fn formatar_texto() {
        let msgs = vec![erro(8, "x", Some("y".into())), aviso(9, "z")];
        assert_eq!(
            format("a.glint", &msgs),
            "ERRO  a.glint:8  x\n      Conserto: y\nAVISO a.glint:9  z\n"
        );
    }

    #[test]
    fn levenshtein() {
        assert_eq!(distancia("Particula", "ParticleEmitter"), 9);
        assert_eq!(distancia("", "abc"), 3);
        assert_eq!(distancia("kitten", "sitting"), 3);
    }

    const ERROS_M1: &str = include_str!("../examples/errors_m1.glint");
    const SLASH_M1: &str = include_str!("../examples/slash.glint");

    /// Troca a linha `n` (1-based) por uma vazia, para as outras manterem o número.
    fn sem_linha(fonte: &str, n: usize) -> String {
        fonte
            .lines()
            .enumerate()
            .map(|(i, l)| if i + 1 == n { "" } else { l })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Fonte com um efeito, uma âncora `a` e o corpo dado.
    fn com_corpo(corpo: &str) -> String {
        format!("effect x\nAttachment a on root\n{corpo}")
    }

    #[test]
    fn slash_m1_sem_nada() {
        assert!(check(SLASH_M1).is_empty(), "{:?}", check(SLASH_M1));
    }

    #[test]
    fn erros_m1_sintaxe_para_na_linha_15() {
        let m = check(ERROS_M1);
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!(m[0].linha, 15);
        assert_eq!(m[0].level, Level::Error);
    }

    #[test]
    fn erros_m1_aponta_cada_tipo() {
        let m = check(&sem_linha(ERROS_M1, 15));
        assert!(tem(&m, Level::Error, 3, "estilo `gothic` não existe"));
        assert!(conserto_em(&m, 3, "estilo").unwrap().contains("anime, realistic, cartoon, pixel ou free"));
        assert!(tem(&m, Level::Error, 12, "cor `blue.5` não existe (paleta blue tem 2 cores)"));
        assert!(tem(&m, Level::Error, 14, "textura `nothing` não declarada"));
        assert!(tem(&m, Level::Error, 14, "`smoke` é disparada por emit, mas Rate não é 0"));
        assert!(conserto_em(&m, 14, "disparada").unwrap().contains("Rate = 0"));
        assert!(tem(&m, Level::Error, 16, "pai de PointLight"));
        assert!(tem(&m, Level::Error, 20, "emit só vale para ParticleEmitter"));
        assert!(tem(&m, Level::Error, 21, "tween core.Transparency → é NumberSequence; o TweenService não anima"));
        assert!(conserto_em(&m, 21, "não anima").unwrap().contains("anime Brightness"));
        assert!(tem(&m, Level::Error, 22, "`Wobbly` não é item de EasingStyle"));
        assert!(tem(&m, Level::Error, 23, "tempo negativo"));
        assert!(tem(&m, Level::Error, 23, "emit precisa de n >= 1"));
    }

    #[test]
    fn estilos_aceitos() {
        for estilo in ["anime", "realistic", "cartoon", "pixel", "free"] {
            assert!(check(&format!("effect x\n  style {estilo}")).is_empty(), "{estilo}");
        }
        let m = check("effect x\n  style gotico");
        assert!(tem(&m, Level::Error, 2, "estilo `gotico` não existe"));
    }

    /// Efeito com `style estilo` na linha 2, âncora na 3 e um ParticleEmitter `core` na 4 com `props`.
    fn com_core(estilo: &str, props: &str) -> Vec<Msg> {
        check(&format!("effect x\n  style {estilo}\nAttachment a on root\nlayer core: ParticleEmitter in a {{ {props} }}"))
    }

    #[test]
    fn aviso_estilo_cartoon_size_sem_overshoot_na_linha_da_prop() {
        let m = com_core("cartoon", "Size = [0:1, 1:3]");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(tem(&m, Level::Warning, 4, "estilo cartoon: Size do core sem passar do tamanho final"));
        assert!(com_core("cartoon", "Size = [0:1, 0.3:5, 1:3]").is_empty());
        assert!(com_core("cartoon", "Size = 3").is_empty());
        assert!(com_core("cartoon", "Size = [0:2, 1:2]").is_empty());
    }

    #[test]
    fn estilo_cartoon_so_avisa_no_core() {
        assert!(com_estilo("cartoon", "Size = [0:1, 1:3]").is_empty());
        assert!(com_estilo("pixel", "Size = [0:1, 1:3]").is_empty());
    }

    #[test]
    fn aviso_estilo_pixel_blend_na_linha_da_prop() {
        let m = com_estilo("pixel", "FlipbookBlendFrames = true");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(tem(&m, Level::Warning, 4, "estilo pixel: FlipbookBlendFrames = true mistura os quadros"));
        assert!(com_estilo("pixel", "FlipbookBlendFrames = false").is_empty());
        assert!(com_estilo("pixel", "FlipbookLayout = Grid4x4").is_empty());
    }

    #[test]
    fn point_light_so_com_attachment() {
        assert!(check(&com_corpo("PointLight f in a { Brightness = 1 }")).is_empty());
        let m = check(&com_corpo("layer c: ParticleEmitter in a { Rate = 0 }\nPointLight f in c"));
        assert!(tem(&m, Level::Error, 4, "pai de PointLight tem de ser Attachment ou Part declarado: `c`"));
    }

    #[test]
    fn paleta_resolve_e_erra() {
        let base = "effect x\npalette blue = #FFFFFF, #7FD4FF\nAttachment a on root\n";
        assert!(check(&format!("{base}layer c: ParticleEmitter in a {{ Color = blue.2 }}")).is_empty());
        let m = check(&format!("{base}layer c: ParticleEmitter in a {{ Color = [0:blue.1, 1:blue.9] }}"));
        assert!(tem(&m, Level::Error, 4, "cor `blue.9` não existe"));
        let m = check(&com_corpo("layer c: ParticleEmitter in a { Color = foo.1 }"));
        assert!(tem(&m, Level::Error, 3, "paleta `foo` não declarada"));
    }

    #[test]
    fn textura_declarada_ok() {
        let base = "effect x\ntexture cut = tex/cut.glint\nAttachment a on root\n";
        assert!(check(&format!("{base}layer c: ParticleEmitter in a {{ Texture = cut }}")).is_empty());
        let m = check(&format!("{base}layer c: ParticleEmitter in a {{ Texture = outra }}"));
        assert!(tem(&m, Level::Error, 4, "textura `outra` não declarada"));
    }

    #[test]
    fn textura_com_camada_so_confere_o_nome() {
        let base = "effect x\ntexture cut = tex/cut.glint\nAttachment a on root\n";
        // A camada `glow` só é conferida no run; aqui vale o nome `cut`.
        assert!(check(&format!("{base}layer c: ParticleEmitter in a {{ Texture = cut.glow }}")).is_empty());
        let m = check(&format!("{base}layer c: ParticleEmitter in a {{ Texture = nada.glow }}"));
        assert!(tem(&m, Level::Error, 4, "textura `nada` não declarada"));
        let m = check(&format!("{base}layer c: ParticleEmitter in a {{ Texture = cut.glow.x }}"));
        assert!(tem(&m, Level::Error, 4, "Texture"), "{m:?}");
    }

    #[test]
    fn rate_ausente_em_disparada() {
        let m = check(&com_corpo(
            "layer c: ParticleEmitter in a { Lifetime = 1 }\nper hit {\n  timeline {\n    0 emit c 1\n  }\n}",
        ));
        assert!(tem(&m, Level::Error, 3, "`c` é disparada por emit, mas Rate não é 0"));
    }

    #[test]
    fn set_na_timeline_checa_como_prop() {
        let base = com_corpo("PointLight f in a { Brightness = 0 }\nper hit {\n  timeline {\n");
        assert!(check(&format!("{base}    0.1 set f.Brightness = 2\n  }}\n}}")).is_empty());
        let m = check(&format!("{base}    0.1 set f.Nada = 2\n    0.2 set g.Brightness = 2\n  }}\n}}"));
        assert!(tem(&m, Level::Error, 6, "PointLight.Nada não existe"));
        assert!(tem(&m, Level::Error, 7, "`g` não declarado"));
    }

    #[test]
    fn tween_de_cor_passa_pela_paleta() {
        let base = "effect x\npalette blue = #FFFFFF, #7FD4FF\nAttachment a on root\nPointLight f in a { Color = blue.1 }\nper hit {\n  timeline {\n";
        assert!(check(&format!("{base}    0 tween f.Color blue.1 -> blue.2 0.1\n  }}\n}}")).is_empty());
        let m = check(&format!("{base}    0 tween f.Color blue.1 -> blue.7 0.1\n  }}\n}}"));
        assert!(tem(&m, Level::Error, 7, "cor `blue.7` não existe"));
    }

    #[test]
    fn tween_dur_e_estilo_invalidos() {
        let base = com_corpo("PointLight f in a { Brightness = 0 }\nper hit {\n  timeline {\n");
        // Linhas: 1 effect, 2 Attachment, 3 PointLight, 4 per hit, 5 timeline, 6 tween.
        let m = check(&format!("{base}    0 tween f.Brightness 0 -> 1 0\n  }}\n}}"));
        assert!(tem(&m, Level::Error, 6, "duração tem de ser maior que 0"));
        let m = check(&format!("{base}    0 tween f.Brightness 0 -> 1 0.1 Quad Sideways\n  }}\n}}"));
        assert!(tem(&m, Level::Error, 6, "`Sideways` não é item de EasingDirection"));
        assert!(conserto_em(&m, 6, "Sideways").unwrap().contains("InOut"));
    }

    #[test]
    fn tweenavel_so_com_props_animaveis() {
        let base = com_corpo("PointLight f in a { Brightness = 0 }\nper hit {\n  timeline {\n");
        let m = check(&format!("{base}    0 tween f.Nada 0 -> 1 0.1\n  }}\n}}"));
        assert!(tem(&m, Level::Error, 6, "PointLight.Nada não existe"));
    }

    #[test]
    fn tempo_e_emit_em_objeto_nao_emissor() {
        let m = check(&com_corpo("PointLight f in a\nper hit {\n  timeline {\n    0 emit f 0\n  }\n}"));
        assert!(tem(&m, Level::Error, 6, "emit só vale para ParticleEmitter"));
        assert!(tem(&m, Level::Error, 6, "emit precisa de n >= 1 (veio 0)"));
    }

    const MARCO2: &str = include_str!("../examples/milestone2.glint");

    /// Beam `b` na linha 3, em cima do Attachment `a` (linha 2), com `props` extras.
    fn com_beam(props: &str) -> Vec<Msg> {
        check(&format!("effect x\nAttachment a on root\nBeam b in a {{ Attachment0 = a, Attachment1 = a, {props} }}"))
    }

    /// Trail `t` na linha 3, em cima do Attachment `a` (linha 2), com `props` extras.
    fn com_trail(props: &str) -> Vec<Msg> {
        check(&format!("effect x\nAttachment a on root\nTrail t in a {{ Attachment0 = a, Attachment1 = a, {props} }}"))
    }

    #[test]
    fn marco2_sem_nada() {
        assert!(check(MARCO2).is_empty(), "{:?}", check(MARCO2));
    }

    #[test]
    fn classes_do_marco_2_nos_pais_certos() {
        let fonte = "effect x\nAttachment a on root\nPart p on root\nParticleEmitter e in a\nPointLight l in p\n\
            Beam b in a { Attachment0 = a, Attachment1 = a }\nTrail t in p { Attachment0 = a, Attachment1 = a }\n\
            Highlight h on target\nSpecialMesh m in p\nDecal d in p\n\
            ColorCorrectionEffect c on camera\nBloomEffect g on camera";
        let m = check(fonte);
        assert!(m.is_empty(), "{m:?}");
    }

    #[test]
    fn pai_de_cada_classe_do_marco_2() {
        assert!(check("effect x\nPart p in a").iter().any(|m| m.linha == 2 && m.texto == "Part não fica `in` a"));
        let m = check("effect x\nPart p in a");
        assert!(conserto_em(&m, 2, "não fica").unwrap().contains("on root"));
        let m = check("effect x\nAttachment a on camera");
        assert!(tem(&m, Level::Error, 2, "Attachment não fica em `camera`"));
        assert!(check("effect x\nPart p on root\nAttachment a in p").is_empty());
        assert!(check("effect x\nHighlight h on root").is_empty());
        let m = check("effect x\nHighlight h on camera");
        assert!(tem(&m, Level::Error, 2, "Highlight não fica em `camera`"));
        let m = check("effect x\nBloomEffect g on root");
        assert!(tem(&m, Level::Error, 2, "BloomEffect não fica em `root`"));
        assert!(conserto_em(&m, 2, "não fica").unwrap().contains("on camera"));
        let m = check("effect x\nColorCorrectionEffect c in a");
        assert!(tem(&m, Level::Error, 2, "ColorCorrectionEffect não fica `in` a"));
        let m = check("effect x\nAttachment a on root\nSpecialMesh m in a");
        assert!(tem(&m, Level::Error, 3, "pai de SpecialMesh tem de ser Part declarado: `a`"));
        assert!(conserto_em(&m, 3, "pai de").unwrap().contains("in Part"));
        let m = check("effect x\nBeam b on root");
        assert!(tem(&m, Level::Error, 2, "Beam não fica em `root`"));
        let m = check("effect x\nHighlight h on root at (0, 1, 0)");
        assert!(tem(&m, Level::Error, 2, "Highlight não usa `at (x, y, z)`"));
    }

    #[test]
    fn beam_e_trail_precisam_de_attachment0_e_1() {
        let m = check("effect x\nAttachment a on root\nBeam b in a { Attachment0 = a }");
        assert!(tem(&m, Level::Error, 3, "Beam b sem Attachment1"));
        assert!(conserto_em(&m, 3, "sem Attachment1").unwrap().contains("data/doc_m2.md"));
        let m = check("effect x\nAttachment a on root\nTrail t in a");
        assert!(tem(&m, Level::Error, 3, "Trail t sem Attachment0"));
        assert!(tem(&m, Level::Error, 3, "Trail t sem Attachment1"));
    }

    #[test]
    fn attachment_de_beam_e_adornee_apontam_para_classe_certa() {
        let base = "effect x\nAttachment a on root\nPart p on root\n";
        let m = check(&format!("{base}Beam b in a {{ Attachment0 = a, Attachment1 = p }}"));
        assert!(tem(&m, Level::Error, 4, "Beam.Attachment1 tem de ser um Attachment declarado: `p` é Part"));
        let m = check("effect x\nAttachment a on root\nBeam b in a { Attachment0 = a, Attachment1 = nada }");
        assert!(tem(&m, Level::Error, 3, "`nada` não declarado"));
        assert!(check(&format!("{base}Highlight h on target {{ Adornee = p }}")).is_empty());
        let m = check(&format!("{base}Highlight h on target {{ Adornee = a }}"));
        assert!(tem(&m, Level::Error, 4, "Highlight.Adornee tem de ser um Part declarado: `a` é Attachment"));
    }

    #[test]
    fn limites_do_marco_2_com_fonte() {
        let m = com_beam("LightInfluence = 2");
        assert!(tem(&m, Level::Error, 3, "Beam.LightInfluence = 2 fora de [0, 1]"));
        assert!(conserto_em(&m, 3, "fora de").unwrap().contains("data/doc_m2.md"));
        assert!(tem(&com_beam("Brightness = 10001"), Level::Error, 3, "Beam.Brightness = 10001 fora de [0, 10000]"));
        assert!(tem(&com_trail("Lifetime = 0.005"), Level::Error, 3, "Trail.Lifetime = 0.005 fora de [0.01, 20]"));
        assert!(tem(&com_trail("Lifetime = 25"), Level::Error, 3, "Trail.Lifetime = 25 fora de [0.01, 20]"));
        assert!(tem(&com_trail("WidthScale = [0:1, 1:2]"), Level::Error, 3, "Trail.WidthScale = 2 fora de [0, 1]"));
        let m = check("effect x\nHighlight h on target { FillTransparency = 1.5 }");
        assert!(tem(&m, Level::Error, 2, "Highlight.FillTransparency = 1.5 fora de [0, 1]"));
        let m = check("effect x\nBloomEffect g on camera { Threshold = 2 }");
        assert!(tem(&m, Level::Error, 2, "BloomEffect.Threshold = 2 fora de [0, 1]"));
        let m = check("effect x\nAttachment a on root\nPart p on root\nDecal d in p { Transparency = 2 }");
        assert!(tem(&m, Level::Error, 4, "Decal.Transparency = 2 fora de [0, 1]"));
    }

    #[test]
    fn beam_segmentos_menor_que_pontos_menos_um_avisa() {
        let cores = "Color = [0:#FFFFFF, 0.5:#FFFFFF, 1:#FFFFFF]";
        let m = com_beam(&format!("Segments = 1, {cores}"));
        assert!(tem(&m, Level::Warning, 3, "Beam.Segments = 1 < 2"));
        assert!(com_beam(&format!("Segments = 2, {cores}")).is_empty());
    }

    #[test]
    fn mais_de_255_highlight_erra() {
        let fonte = |n: usize| {
            let hs: String = (1..=n).map(|i| format!("Highlight h{i} on target\n")).collect();
            format!("effect x\n{hs}")
        };
        assert!(check(&fonte(255)).is_empty());
        let m = check(&fonte(256));
        assert!(tem(&m, Level::Error, 257, "256 Highlight: mais de 255"));
    }

    #[test]
    fn set_enabled_em_qualquer_classe() {
        let base = "effect x\nAttachment a on root\nBeam b in a { Attachment0 = a, Attachment1 = a }\nHighlight h on target\nper hit {\n  timeline {\n";
        assert!(check(&format!("{base}    0 set b.Enabled = false, set h.Enabled = false\n  }}\n}}")).is_empty());
        let m = check(&format!("{base}    0 set b.Enabled = 2\n  }}\n}}"));
        assert!(tem(&m, Level::Error, 7, "Beam.Enabled: expected true or false"));
        let m = check(&format!("{base}    0 set a.Enabled = false\n  }}\n}}"));
        assert!(tem(&m, Level::Error, 7, "Attachment.Enabled não existe"));
    }

    #[test]
    fn escopo_diz_marco_2() {
        let m = check("effect x\nFire f in a");
        assert!(tem(&m, Level::Error, 2, "(marco 2: ParticleEmitter, Attachment, PointLight, Beam"));
    }
}
