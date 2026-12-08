//! Verificação Camada 1 (PLANO §5) para ParticleEmitter, Attachment e PointLight:
//! o que não exportaria para o Roblox. Marco 1: também timeline e paletas.

use crate::esquema::{self, Limite, Tipo};
use crate::formato::{self, Acao, Efeito, Objeto, Pai, Paleta, PropBruta};
use crate::valor::{self, Valor};

const ACEITAS: [&str; 3] = ["ParticleEmitter", "Attachment", "PointLight"];
const ANCORAS: [&str; 6] = ["root", "hand", "weapon.base", "weapon.tip", "target", "world"];

#[derive(Debug, Clone, PartialEq)]
pub enum Nivel {
    Erro,
    Aviso,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Msg {
    pub nivel: Nivel,
    pub linha: usize,
    pub texto: String,
    pub conserto: Option<String>,
}

fn erro(linha: usize, texto: impl Into<String>, conserto: Option<String>) -> Msg {
    Msg { nivel: Nivel::Erro, linha, texto: texto.into(), conserto }
}

fn aviso(linha: usize, texto: &str) -> Msg {
    Msg { nivel: Nivel::Aviso, linha, texto: texto.into(), conserto: None }
}

/// Verifica a fonte de um .glint. Vazio = nada a corrigir; ordenado por linha.
pub fn checar(fonte: &str) -> Vec<Msg> {
    let efeito = match formato::ler(fonte) {
        Ok(e) => e,
        Err(erros) => return erros.into_iter().map(|e| erro(e.linha, e.msg, None)).collect(),
    };
    let mut msgs = Vec::new();
    if let Some((nome, linha)) = &efeito.estilo {
        match nome.as_str() {
            "anime" | "realista" | "livre" => {}
            "cartoon" | "pixel" => {
                msgs.push(erro(*linha, format!("estilo `{nome}` chega no marco 4"), None));
            }
            _ => {
                let conserto = "use anime, realista ou livre".to_string();
                msgs.push(erro(*linha, format!("estilo `{nome}` não existe"), Some(conserto)));
            }
        }
    }
    for o in &efeito.objetos {
        if !ACEITAS.contains(&o.classe.as_str()) {
            msgs.push(classe_recusada(o));
            continue;
        }
        checar_pai(&efeito, o, &mut msgs);
        checar_props(&efeito, o, &mut msgs);
    }
    checar_disparadas(&efeito, &mut msgs);
    checar_timeline(&efeito, &mut msgs);
    msgs.sort_by_key(|m| m.linha);
    msgs
}

fn classe_recusada(o: &Objeto) -> Msg {
    let c = o.classe.as_str();
    if esquema::existe_classe(c) {
        let texto = format!("classe {c} fora do escopo do Glint (marco 1: ParticleEmitter, Attachment, PointLight)");
        erro(o.linha, texto, None)
    } else {
        // Prefixo antes da distância: com Levenshtein puro, `Particula` ficaria
        // mais perto de `PointLight` (8) que de `ParticleEmitter` (9).
        let sugestao = ACEITAS
            .iter()
            .copied()
            .min_by_key(|x| (std::cmp::Reverse(prefixo_comum(c, x)), distancia(c, x)))
            .map(|x| format!("quis dizer `{x}`?"));
        erro(o.linha, format!("classe {c} não existe no Roblox"), sugestao)
    }
}

/// Quantos caracteres iniciais batem, sem diferenciar maiúsculas.
fn prefixo_comum(a: &str, b: &str) -> usize {
    a.chars()
        .zip(b.chars())
        .take_while(|(x, y)| x.eq_ignore_ascii_case(y))
        .count()
}

fn checar_pai(e: &Efeito, o: &Objeto, msgs: &mut Vec<Msg>) {
    // PointLight só ilumina como filho direto de BasePart ou Attachment (doc PointLight, 2026-12-07);
    // aqui só o Attachment do Glint conta.
    match (o.classe.as_str(), &o.pai) {
        ("Attachment", Pai::Ancora { nome, pos }) => {
            if !ANCORAS.contains(&nome.as_str()) {
                let conserto = format!("use uma destas: {}", ANCORAS.join(", "));
                msgs.push(erro(o.linha, format!("âncora `{nome}` não existe"), Some(conserto)));
            }
            if let Some(p) = pos {
                if let Err(err) = valor::ler(&Tipo::Vector3, p) {
                    msgs.push(erro(o.linha, format!("posição de {}: {err}", o.nome), None));
                }
            }
        }
        ("ParticleEmitter" | "PointLight", Pai::Objeto(pai)) => {
            let declarado = e.objetos.iter().any(|x| x.classe == "Attachment" && x.nome == *pai);
            if !declarado {
                let texto = format!("pai de {} tem de ser um Attachment declarado: `{pai}`", o.classe);
                msgs.push(erro(o.linha, texto, None));
            }
        }
        _ => {}
    }
}

fn checar_props(e: &Efeito, o: &Objeto, msgs: &mut Vec<Msg>) {
    let c = o.classe.as_str();
    let mut vistas: Vec<&str> = Vec::new();
    let mut lidos: Vec<(&PropBruta, Valor)> = Vec::new();
    for p in &o.props {
        let nome = p.nome.as_str();
        let v = checar_prop(e, c, nome, &p.valor, p.linha, msgs);
        if vistas.contains(&nome) {
            msgs.push(erro(p.linha, format!("{nome} repetida"), None));
            continue;
        }
        vistas.push(nome);
        if let Some(v) = v {
            lidos.push((p, v));
        }
    }
    avisos(c, &lidos, msgs);
    avisos_estilo(e, o, &lidos, msgs);
}

/// Confere uma prop de `c` com o texto `txt`: existe, não é obsoleta, é escrevível,
/// o valor lê como o tipo dela (com paleta e textura), item de enum e dentro do limite.
/// Devolve o valor lido, se deu certo.
fn checar_prop(e: &Efeito, c: &str, nome: &str, txt: &str, linha: usize, msgs: &mut Vec<Msg>) -> Option<Valor> {
    let Some(info) = esquema::prop(c, nome) else {
        let todas = esquema::props(c);
        let sugestao = mais_parecida(nome, todas.iter().map(|(n, _)| n.as_str()))
            .filter(|(_, d)| *d <= 3)
            .map(|(z, _)| format!("quis dizer `{z}`?"));
        msgs.push(erro(linha, format!("{c}.{nome} não existe"), sugestao));
        return None;
    };
    if info.obsoleta {
        let conserto = esquema::substituto(c, nome).map(|s| format!("use `{s}`"));
        msgs.push(erro(linha, format!("{c}.{nome} está obsoleta"), conserto));
    }
    if !info.escrevivel {
        msgs.push(erro(linha, format!("{c}.{nome} não pode ser escrita por script"), None));
    }
    let v = if info.tipo == Tipo::Conteudo && eh_referencia(txt) {
        // `nome` ou `nome.camada` de textura declarada, não um caminho ou rbxassetid.
        // A camada só é conferida no `glint run`, que tem as folhas.
        let nome = txt.trim().split('.').next().unwrap_or("");
        if e.texturas.iter().any(|t| t.nome == nome) {
            Valor::Texto(txt.trim().into())
        } else {
            msgs.push(erro(linha, format!("textura `{nome}` não declarada"), None));
            return None;
        }
    } else {
        match ler_com_paleta(&info.tipo, txt, &e.paletas) {
            Ok(v) => v,
            Err(err) => {
                msgs.push(erro(linha, format!("{c}.{nome}: {err}"), None));
                return None;
            }
        }
    };
    if let (Tipo::Enum(n), Valor::Enum(item)) = (&info.tipo, &v) {
        if let Some(conserto) = item_fora(n, item) {
            msgs.push(erro(linha, format!("{c}.{nome}: `{item}` não é item de {n}"), Some(conserto)));
        }
    }
    if let Some(l) = esquema::limite(c, nome) {
        checar_limite(c, nome, l, &v, linha, msgs);
    }
    Some(v)
}

/// Lê `txt` como `tipo`; em cor, antes troca `paleta.n` pela cor.
fn ler_com_paleta(tipo: &Tipo, txt: &str, paletas: &[Paleta]) -> Result<Valor, String> {
    match tipo {
        Tipo::Color3 | Tipo::ColorSequence => valor::ler(tipo, &resolver_paletas(txt, paletas)?),
        _ => valor::ler(tipo, txt),
    }
}

/// Troca cada `paleta.n` (n a partir de 1) pela cor correspondente.
fn resolver_paletas(txt: &str, paletas: &[Paleta]) -> Result<String, String> {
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
fn trocar_palavra(p: &str, paletas: &[Paleta]) -> Result<String, String> {
    let Some((nome, n)) = p.split_once('.') else {
        return Ok(p.into());
    };
    let ident_nome = nome.starts_with(|c: char| c.is_ascii_alphabetic())
        && nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !ident_nome || n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(p.into());
    }
    let Some(pal) = paletas.iter().find(|x| x.nome == nome) else {
        return Err(format!("paleta `{nome}` não declarada"));
    };
    let indice = n.parse::<usize>().ok().and_then(|i| i.checked_sub(1));
    match indice.and_then(|i| pal.cores.get(i)) {
        Some(cor) => Ok(cor.clone()),
        None => Err(format!("cor `{p}` não existe (paleta {nome} tem {} cores)", pal.cores.len())),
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
    let itens = esquema::itens_enum(enum_nome);
    (!itens.iter().any(|i| i == item)).then(|| format!("itens: {}", itens.join(", ")))
}

/// Todo ParticleEmitter que aparece em algum `emit` tem de ter Rate = 0 (PLANO §5, Camada 2).
fn checar_disparadas(e: &Efeito, msgs: &mut Vec<Msg>) {
    let disparados: Vec<&str> = e
        .timeline
        .iter()
        .filter_map(|ev| match &ev.acao {
            Acao::Emit { obj, .. } => Some(obj.as_str()),
            _ => None,
        })
        .collect();
    for o in &e.objetos {
        if o.classe != "ParticleEmitter" || !disparados.contains(&o.nome.as_str()) {
            continue;
        }
        let rate_zero = o
            .props
            .iter()
            .find(|p| p.nome == "Rate")
            .is_some_and(|p| valor::ler(&Tipo::Numero, &p.valor) == Ok(Valor::Num(0.)));
        if !rate_zero {
            let texto = format!("`{}` é disparada por emit, mas Rate não é 0", o.nome);
            let conserto = "escreva Rate = 0 (o padrão do banco é 20)".to_string();
            msgs.push(erro(o.linha, texto, Some(conserto)));
        }
    }
}

/// Objeto declarado de classe aceita, ou erro se não for declarado.
fn alvo<'a>(e: &'a Efeito, obj: &str, linha: usize, msgs: &mut Vec<Msg>) -> Option<&'a Objeto> {
    let Some(o) = e.objetos.iter().find(|o| o.nome == obj) else {
        msgs.push(erro(linha, format!("`{obj}` não declarado"), None));
        return None;
    };
    // Classe recusada já tem erro próprio; não checa as props dela.
    ACEITAS.contains(&o.classe.as_str()).then_some(o)
}

fn checar_timeline(e: &Efeito, msgs: &mut Vec<Msg>) {
    for ev in &e.timeline {
        if ev.t < 0. {
            msgs.push(erro(ev.linha, "tempo negativo", None));
        }
        match &ev.acao {
            Acao::Emit { obj, n } => {
                match e.objetos.iter().find(|o| o.nome == *obj) {
                    None => msgs.push(erro(ev.linha, format!("`{obj}` não declarado"), None)),
                    Some(o) if o.classe != "ParticleEmitter" => {
                        msgs.push(erro(ev.linha, "emit só vale para ParticleEmitter", None));
                    }
                    Some(_) => {}
                }
                if *n < 1 {
                    msgs.push(erro(ev.linha, format!("emit precisa de n >= 1 (veio {n})"), None));
                }
            }
            Acao::Set { obj, prop, valor } => {
                if let Some(o) = alvo(e, obj, ev.linha, msgs) {
                    checar_prop(e, &o.classe, prop, valor, ev.linha, msgs);
                }
            }
            Acao::Tween { .. } => checar_tween(e, ev.linha, &ev.acao, msgs),
        }
    }
}

fn checar_tween(e: &Efeito, linha: usize, acao: &Acao, msgs: &mut Vec<Msg>) {
    let Acao::Tween { obj, prop, de, para, dur, estilo, direcao } = acao else {
        return;
    };
    let Some(o) = alvo(e, obj, linha, msgs) else {
        return;
    };
    let c = o.classe.as_str();
    let Some(info) = esquema::prop(c, prop) else {
        msgs.push(erro(linha, format!("{c}.{prop} não existe"), None));
        return;
    };
    if !info.escrevivel {
        msgs.push(erro(linha, format!("{c}.{prop} não pode ser escrita por script"), None));
        return;
    }
    if !esquema::tweenavel(&info.tipo) {
        let texto = format!("tween {obj}.{prop} → é {:?}; o TweenService não anima", info.tipo);
        let conserto = format!("mude {prop} na camada (pela vida da partícula) ou anime Brightness");
        msgs.push(erro(linha, texto, Some(conserto)));
        return;
    }
    for txt in [de, para] {
        if let Err(err) = ler_com_paleta(&info.tipo, txt, &e.paletas) {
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
fn checar_limite(c: &str, nome: &str, l: &Limite, v: &Valor, linha: usize, msgs: &mut Vec<Msg>) {
    let valores = match v {
        Valor::Num(n) => vec![*n],
        Valor::Faixa(a, b) => vec![*a, *b],
        Valor::SeqNum(pontos) => pontos.iter().map(|p| p[1]).collect(),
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
        msgs.push(erro(linha, texto, Some(format!("fonte: {}", l.fonte))));
    }
}

/// Avisos da doc (2026-12-07) sobre valores que são válidos mas não funcionam direito.
fn avisos(c: &str, lidos: &[(&PropBruta, Valor)], msgs: &mut Vec<Msg>) {
    if c != "ParticleEmitter" {
        return;
    }
    let lido = |nome: &str| lidos.iter().find(|(p, _)| p.nome == nome);
    if let Some((p, Valor::Num(n))) = lido("Rate") {
        if *n > 100. {
            msgs.push(aviso(p.linha, "Rate acima de 100/s: no celular o limite é 100/s"));
        }
    }
    if let Some((p, Valor::Faixa(_, max))) = lido("Lifetime") {
        if *max == 0. {
            msgs.push(aviso(p.linha, "Lifetime 0 não emite nada"));
        }
    }
    if let (Some((_, Valor::Enum(modo))), Some((f, _))) = (lido("FlipbookMode"), lido("FlipbookFramerate")) {
        if modo == "OneShot" {
            let texto = "FlipbookFramerate é ignorada em OneShot; a velocidade vem do Lifetime";
            msgs.push(aviso(f.linha, texto));
        }
    }
}

/// Avisos do estilo do efeito (PLANO §5, Camada 3): anime pede troca seca de quadro,
/// realista pede quadros misturados (criacao/estilos/*.md). Nunca viram erro.
fn avisos_estilo(e: &Efeito, o: &Objeto, lidos: &[(&PropBruta, Valor)], msgs: &mut Vec<Msg>) {
    if o.classe != "ParticleEmitter" {
        return;
    }
    let lido = |nome: &str| lidos.iter().find(|(p, _)| p.nome == nome);
    match e.estilo.as_ref().map(|(nome, _)| nome.as_str()) {
        Some("anime") => {
            if let Some((p, Valor::Bool(true))) = lido("FlipbookBlendFrames") {
                let texto = "estilo anime: FlipbookBlendFrames = true mistura os quadros (anime pede troca seca)";
                msgs.push(aviso(p.linha, texto));
            }
        }
        Some("realista") => {
            let com_flipbook = matches!(lido("FlipbookLayout"), Some((_, Valor::Enum(l))) if l != "None");
            let mistura = matches!(lido("FlipbookBlendFrames"), Some((_, Valor::Bool(true))));
            if com_flipbook && !mistura {
                let texto = "estilo realista: flipbook sem FlipbookBlendFrames = true (realista pede quadros misturados)";
                msgs.push(aviso(o.linha, texto));
            }
        }
        _ => {}
    }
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

pub fn formatar(arquivo: &str, msgs: &[Msg]) -> String {
    let mut s = String::new();
    for m in msgs {
        let rotulo = match m.nivel {
            Nivel::Erro => "ERRO ",
            Nivel::Aviso => "AVISO",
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

    const SLASH: &str = include_str!("../exemplos/slash_m0.glint");
    const ERROS: &str = include_str!("../exemplos/erros_m0.glint");
    const CAB: &str = "effect x\nAttachment a on root\n";

    /// Props numa única linha (linha 3) de um ParticleEmitter `c` no Attachment `a`.
    fn com_props(props: &str) -> Vec<Msg> {
        checar(&format!("{CAB}layer c: ParticleEmitter in a {{ {props} }}"))
    }

    fn tem(msgs: &[Msg], nivel: Nivel, linha: usize, texto: &str) -> bool {
        msgs.iter()
            .any(|m| m.nivel == nivel && m.linha == linha && m.texto.contains(texto))
    }

    fn conserto_em(msgs: &[Msg], linha: usize, texto: &str) -> Option<String> {
        msgs.iter()
            .find(|m| m.linha == linha && m.texto.contains(texto))
            .and_then(|m| m.conserto.clone())
    }

    #[test]
    fn slash_m0_sem_nada() {
        assert!(checar(SLASH).is_empty(), "{:?}", checar(SLASH));
    }

    #[test]
    fn erros_m0_aponta_cada_tipo() {
        let m = checar(ERROS);
        assert!(tem(&m, Nivel::Erro, 5, "âncora `mao` não existe"));
        assert!(conserto_em(&m, 8, "não existe").unwrap().contains("SpreadAngle"));
        assert!(tem(&m, Nivel::Erro, 9, "está obsoleta"));
        assert!(conserto_em(&m, 9, "obsoleta").unwrap().contains("SpreadAngle"));
        assert!(conserto_em(&m, 10, "não é item").unwrap().contains("Grid4x4"));
        assert!(tem(&m, Nivel::Erro, 11, "LightInfluence = 2 fora de"));
        assert!(tem(&m, Nivel::Erro, 12, "primeiro tempo"));
        assert!(tem(&m, Nivel::Erro, 13, "Rate = 500 fora de"));
        assert!(tem(&m, Nivel::Erro, 14, "mínimo maior que o máximo"));
        assert!(tem(&m, Nivel::Erro, 16, "`nada`"));
        assert!(tem(&m, Nivel::Erro, 17, "fora do escopo"));
    }

    #[test]
    fn erro_de_sintaxe_para_ali() {
        let m = checar("Attachment a on root");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].nivel, Nivel::Erro);
        assert!(m[0].texto.contains("falta `effect <nome>`"));
    }

    #[test]
    fn classe_fora_do_escopo() {
        let m = checar("effect x\nFire f in a");
        assert!(tem(&m, Nivel::Erro, 2, "fora do escopo do Glint"));
    }

    #[test]
    fn classe_inexistente_sugere_aceita() {
        let m = checar("effect x\nParticula p in a");
        assert!(tem(&m, Nivel::Erro, 2, "classe Particula não existe no Roblox"));
        assert_eq!(conserto_em(&m, 2, "não existe").as_deref(), Some("quis dizer `ParticleEmitter`?"));
        let m = checar("effect x\nPointlite f in a");
        assert_eq!(conserto_em(&m, 2, "não existe").as_deref(), Some("quis dizer `PointLight`?"));
    }

    #[test]
    fn classe_ruim_nao_checa_props() {
        let m = checar("effect x\nParticula p in a { Naoexiste = 1 }");
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn ancora_inexistente_lista_as_certas() {
        let m = checar("effect x\nAttachment a on mao");
        assert!(tem(&m, Nivel::Erro, 2, "âncora `mao` não existe"));
        assert!(conserto_em(&m, 2, "âncora").unwrap().contains("root"));
    }

    #[test]
    fn posicao_invalida() {
        let m = checar("effect x\nAttachment a on root at (1, 2)");
        assert!(tem(&m, Nivel::Erro, 2, "posição de a"));
    }

    #[test]
    fn pai_que_nao_e_attachment() {
        let m = checar("effect x\nAttachment a on root\nlayer c: ParticleEmitter in nada");
        assert!(tem(&m, Nivel::Erro, 3, "`nada`"));
    }

    #[test]
    fn pai_que_e_layer_nao_serve() {
        let m = checar(&format!("{CAB}layer c: ParticleEmitter in a\nlayer d: ParticleEmitter in c"));
        assert!(tem(&m, Nivel::Erro, 4, "`c`"));
    }

    #[test]
    fn prop_inexistente_sugere_perto() {
        let m = com_props("SpreadAngel = (15, 120)");
        assert!(tem(&m, Nivel::Erro, 3, "ParticleEmitter.SpreadAngel não existe"));
        assert!(conserto_em(&m, 3, "não existe").unwrap().contains("SpreadAngle"));
    }

    #[test]
    fn prop_inexistente_longe_sem_sugestao() {
        let m = com_props("Zzzzzzzz = 1");
        assert!(tem(&m, Nivel::Erro, 3, "não existe"));
        assert_eq!(conserto_em(&m, 3, "não existe"), None);
    }

    #[test]
    fn prop_obsoleta_com_substituto() {
        let m = com_props("VelocitySpread = 30");
        assert!(tem(&m, Nivel::Erro, 3, "está obsoleta"));
        assert!(conserto_em(&m, 3, "obsoleta").unwrap().contains("SpreadAngle"));
    }

    #[test]
    fn prop_nao_escrevivel() {
        let m = checar("effect x\nAttachment a on root { WorldRotation = (0,0,0) }");
        assert!(tem(&m, Nivel::Erro, 2, "não pode ser escrita por script"));
    }

    #[test]
    fn prop_repetida() {
        let m = com_props("Rate = 1, Rate = 2");
        assert!(tem(&m, Nivel::Erro, 3, "Rate repetida"));
    }

    #[test]
    fn valor_invalido() {
        let m = com_props("Size = [0.1:6, 1:8]");
        assert!(tem(&m, Nivel::Erro, 3, "primeiro tempo"));
    }

    #[test]
    fn item_de_enum_invalido() {
        let m = com_props("FlipbookLayout = Grid5x5");
        assert!(tem(&m, Nivel::Erro, 3, "`Grid5x5` não é item de ParticleFlipbookLayout"));
        assert!(conserto_em(&m, 3, "não é item").unwrap().contains("Grid4x4"));
    }

    #[test]
    fn limite_de_numero() {
        let m = com_props("LightInfluence = 2");
        assert!(tem(&m, Nivel::Erro, 3, "LightInfluence = 2 fora de [0, 1]"));
        assert!(conserto_em(&m, 3, "fora de").unwrap().starts_with("fonte: "));
    }

    #[test]
    fn limite_de_faixa_so_com_max() {
        let m = com_props("Lifetime = 1..25");
        assert!(tem(&m, Nivel::Erro, 3, "Lifetime = 25 fora de (-∞, 20]"));
    }

    #[test]
    fn limite_de_sequencia_olha_valor_nao_envelope() {
        assert!(com_props("Transparency = [0:0~5, 1:0.5]").is_empty());
        let m = com_props("Transparency = [0:0, 1:2]");
        assert!(tem(&m, Nivel::Erro, 3, "Transparency = 2 fora de [0, 1]"));
    }

    #[test]
    fn aviso_rate_acima_de_100() {
        let m = com_props("Rate = 500");
        assert!(tem(&m, Nivel::Erro, 3, "Rate = 500 fora de"));
        assert!(tem(&m, Nivel::Aviso, 3, "Rate acima de 100/s"));
        assert!(com_props("Rate = 100").is_empty());
    }

    #[test]
    fn aviso_lifetime_zero() {
        let m = com_props("Lifetime = 0");
        assert!(tem(&m, Nivel::Aviso, 3, "Lifetime 0 não emite nada"));
    }

    #[test]
    fn aviso_framerate_em_oneshot() {
        let m = com_props("FlipbookMode = OneShot, FlipbookFramerate = 20");
        assert!(tem(&m, Nivel::Aviso, 3, "FlipbookFramerate é ignorada em OneShot"));
        assert!(com_props("FlipbookFramerate = 20").is_empty());
    }

    /// Efeito com `style estilo` numa linha 2, âncora na 3 e um ParticleEmitter `c` na 4 com `props`.
    fn com_estilo(estilo: &str, props: &str) -> Vec<Msg> {
        checar(&format!("effect x\n  style {estilo}\nAttachment a on root\nlayer c: ParticleEmitter in a {{ {props} }}"))
    }

    #[test]
    fn aviso_estilo_anime_com_blend_na_linha_da_prop() {
        let m = com_estilo("anime", "FlipbookBlendFrames = true");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(tem(&m, Nivel::Aviso, 4, "estilo anime: FlipbookBlendFrames = true mistura os quadros"));
        assert!(com_estilo("anime", "FlipbookBlendFrames = false").is_empty());
    }

    #[test]
    fn aviso_estilo_realista_flipbook_sem_blend_na_linha_do_objeto() {
        let m = com_estilo("realista", "FlipbookLayout = Grid4x4");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(tem(&m, Nivel::Aviso, 4, "estilo realista: flipbook sem FlipbookBlendFrames = true"));
        assert!(com_estilo("realista", "FlipbookLayout = Grid4x4, FlipbookBlendFrames = true").is_empty());
        assert!(com_estilo("realista", "FlipbookLayout = None").is_empty());
        assert!(com_estilo("realista", "Rate = 5").is_empty());
    }

    #[test]
    fn estilo_so_avisa_no_proprio_estilo() {
        assert!(com_props("FlipbookBlendFrames = true").is_empty());
        assert!(com_estilo("livre", "FlipbookBlendFrames = true").is_empty());
        assert!(com_estilo("livre", "FlipbookLayout = Grid4x4").is_empty());
    }

    #[test]
    fn formatar_texto() {
        let msgs = vec![erro(8, "x", Some("y".into())), aviso(9, "z")];
        assert_eq!(
            formatar("a.glint", &msgs),
            "ERRO  a.glint:8  x\n      Conserto: y\nAVISO a.glint:9  z\n"
        );
    }

    #[test]
    fn levenshtein() {
        assert_eq!(distancia("Particula", "ParticleEmitter"), 9);
        assert_eq!(distancia("", "abc"), 3);
        assert_eq!(distancia("kitten", "sitting"), 3);
    }

    const ERROS_M1: &str = include_str!("../exemplos/erros_m1.glint");
    const SLASH_M1: &str = include_str!("../exemplos/slash.glint");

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
        assert!(checar(SLASH_M1).is_empty(), "{:?}", checar(SLASH_M1));
    }

    #[test]
    fn erros_m1_sintaxe_para_na_linha_15() {
        let m = checar(ERROS_M1);
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!(m[0].linha, 15);
        assert_eq!(m[0].nivel, Nivel::Erro);
    }

    #[test]
    fn erros_m1_aponta_cada_tipo() {
        let m = checar(&sem_linha(ERROS_M1, 15));
        assert!(tem(&m, Nivel::Erro, 3, "estilo `gotico` não existe"));
        assert!(conserto_em(&m, 3, "estilo").unwrap().contains("anime, realista ou livre"));
        assert!(tem(&m, Nivel::Erro, 12, "cor `azul.5` não existe (paleta azul tem 2 cores)"));
        assert!(tem(&m, Nivel::Erro, 14, "textura `nada` não declarada"));
        assert!(tem(&m, Nivel::Erro, 14, "`fumaca` é disparada por emit, mas Rate não é 0"));
        assert!(conserto_em(&m, 14, "disparada").unwrap().contains("Rate = 0"));
        assert!(tem(&m, Nivel::Erro, 16, "pai de PointLight"));
        assert!(tem(&m, Nivel::Erro, 20, "emit só vale para ParticleEmitter"));
        assert!(tem(&m, Nivel::Erro, 21, "tween core.Transparency → é NumberSequence; o TweenService não anima"));
        assert!(conserto_em(&m, 21, "não anima").unwrap().contains("anime Brightness"));
        assert!(tem(&m, Nivel::Erro, 22, "`Wobbly` não é item de EasingStyle"));
        assert!(tem(&m, Nivel::Erro, 23, "tempo negativo"));
        assert!(tem(&m, Nivel::Erro, 23, "emit precisa de n >= 1"));
    }

    #[test]
    fn estilos_do_marco_1() {
        assert!(checar("effect x\n  style anime").is_empty());
        assert!(checar("effect x\n  style realista").is_empty());
        assert!(checar("effect x\n  style livre").is_empty());
        let m = checar("effect x\n  style cartoon");
        assert!(tem(&m, Nivel::Erro, 2, "estilo `cartoon` chega no marco 4"));
        let m = checar("effect x\n  style pixel");
        assert!(tem(&m, Nivel::Erro, 2, "estilo `pixel` chega no marco 4"));
    }

    #[test]
    fn point_light_so_com_attachment() {
        assert!(checar(&com_corpo("PointLight f in a { Brightness = 1 }")).is_empty());
        let m = checar(&com_corpo("layer c: ParticleEmitter in a { Rate = 0 }\nPointLight f in c"));
        assert!(tem(&m, Nivel::Erro, 4, "pai de PointLight tem de ser um Attachment declarado: `c`"));
    }

    #[test]
    fn paleta_resolve_e_erra() {
        let base = "effect x\npalette azul = #FFFFFF, #7FD4FF\nAttachment a on root\n";
        assert!(checar(&format!("{base}layer c: ParticleEmitter in a {{ Color = azul.2 }}")).is_empty());
        let m = checar(&format!("{base}layer c: ParticleEmitter in a {{ Color = [0:azul.1, 1:azul.9] }}"));
        assert!(tem(&m, Nivel::Erro, 4, "cor `azul.9` não existe"));
        let m = checar(&com_corpo("layer c: ParticleEmitter in a { Color = foo.1 }"));
        assert!(tem(&m, Nivel::Erro, 3, "paleta `foo` não declarada"));
    }

    #[test]
    fn textura_declarada_ok() {
        let base = "effect x\ntexture corte = tex/corte.glint\nAttachment a on root\n";
        assert!(checar(&format!("{base}layer c: ParticleEmitter in a {{ Texture = corte }}")).is_empty());
        let m = checar(&format!("{base}layer c: ParticleEmitter in a {{ Texture = outra }}"));
        assert!(tem(&m, Nivel::Erro, 4, "textura `outra` não declarada"));
    }

    #[test]
    fn textura_com_camada_so_confere_o_nome() {
        let base = "effect x\ntexture corte = tex/corte.glint\nAttachment a on root\n";
        // A camada `glow` só é conferida no run; aqui vale o nome `corte`.
        assert!(checar(&format!("{base}layer c: ParticleEmitter in a {{ Texture = corte.glow }}")).is_empty());
        let m = checar(&format!("{base}layer c: ParticleEmitter in a {{ Texture = nada.glow }}"));
        assert!(tem(&m, Nivel::Erro, 4, "textura `nada` não declarada"));
        let m = checar(&format!("{base}layer c: ParticleEmitter in a {{ Texture = corte.glow.x }}"));
        assert!(tem(&m, Nivel::Erro, 4, "Texture"), "{m:?}");
    }

    #[test]
    fn rate_ausente_em_disparada() {
        let m = checar(&com_corpo(
            "layer c: ParticleEmitter in a { Lifetime = 1 }\nper hit {\n  timeline {\n    0 emit c 1\n  }\n}",
        ));
        assert!(tem(&m, Nivel::Erro, 3, "`c` é disparada por emit, mas Rate não é 0"));
    }

    #[test]
    fn set_na_timeline_checa_como_prop() {
        let base = com_corpo("PointLight f in a { Brightness = 0 }\nper hit {\n  timeline {\n");
        assert!(checar(&format!("{base}    0.1 set f.Brightness = 2\n  }}\n}}")).is_empty());
        let m = checar(&format!("{base}    0.1 set f.Nada = 2\n    0.2 set g.Brightness = 2\n  }}\n}}"));
        assert!(tem(&m, Nivel::Erro, 6, "PointLight.Nada não existe"));
        assert!(tem(&m, Nivel::Erro, 7, "`g` não declarado"));
    }

    #[test]
    fn tween_de_cor_passa_pela_paleta() {
        let base = "effect x\npalette azul = #FFFFFF, #7FD4FF\nAttachment a on root\nPointLight f in a { Color = azul.1 }\nper hit {\n  timeline {\n";
        assert!(checar(&format!("{base}    0 tween f.Color azul.1 -> azul.2 0.1\n  }}\n}}")).is_empty());
        let m = checar(&format!("{base}    0 tween f.Color azul.1 -> azul.7 0.1\n  }}\n}}"));
        assert!(tem(&m, Nivel::Erro, 7, "cor `azul.7` não existe"));
    }

    #[test]
    fn tween_dur_e_estilo_invalidos() {
        let base = com_corpo("PointLight f in a { Brightness = 0 }\nper hit {\n  timeline {\n");
        // Linhas: 1 effect, 2 Attachment, 3 PointLight, 4 per hit, 5 timeline, 6 tween.
        let m = checar(&format!("{base}    0 tween f.Brightness 0 -> 1 0\n  }}\n}}"));
        assert!(tem(&m, Nivel::Erro, 6, "duração tem de ser maior que 0"));
        let m = checar(&format!("{base}    0 tween f.Brightness 0 -> 1 0.1 Quad Sideways\n  }}\n}}"));
        assert!(tem(&m, Nivel::Erro, 6, "`Sideways` não é item de EasingDirection"));
        assert!(conserto_em(&m, 6, "Sideways").unwrap().contains("InOut"));
    }

    #[test]
    fn tweenavel_so_com_props_animaveis() {
        let base = com_corpo("PointLight f in a { Brightness = 0 }\nper hit {\n  timeline {\n");
        let m = checar(&format!("{base}    0 tween f.Nada 0 -> 1 0.1\n  }}\n}}"));
        assert!(tem(&m, Nivel::Erro, 6, "PointLight.Nada não existe"));
    }

    #[test]
    fn tempo_e_emit_em_objeto_nao_emissor() {
        let m = checar(&com_corpo("PointLight f in a\nper hit {\n  timeline {\n    0 emit f 0\n  }\n}"));
        assert!(tem(&m, Nivel::Erro, 6, "emit só vale para ParticleEmitter"));
        assert!(tem(&m, Nivel::Erro, 6, "emit precisa de n >= 1 (veio 0)"));
    }
}
