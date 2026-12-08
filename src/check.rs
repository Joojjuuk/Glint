//! Verificação Camada 1 (PLANO §5) para ParticleEmitter e Attachment: o que
//! não exportaria para o Roblox. Só o marco 0.

use crate::esquema::{self, Limite, Tipo};
use crate::formato::{self, Efeito, Objeto, Pai, PropBruta};
use crate::valor::{self, Valor};

const ACEITAS: [&str; 2] = ["ParticleEmitter", "Attachment"];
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
    for o in &efeito.objetos {
        if !ACEITAS.contains(&o.classe.as_str()) {
            msgs.push(classe_recusada(o));
            continue;
        }
        checar_pai(&efeito, o, &mut msgs);
        checar_props(o, &mut msgs);
    }
    msgs.sort_by_key(|m| m.linha);
    msgs
}

fn classe_recusada(o: &Objeto) -> Msg {
    let c = o.classe.as_str();
    if esquema::existe_classe(c) {
        let texto = format!("classe {c} fora do escopo do Glint (marco 0: ParticleEmitter, Attachment)");
        erro(o.linha, texto, None)
    } else {
        let sugestao = mais_parecida(c, ACEITAS.iter().copied())
            .map(|(x, _)| format!("quis dizer `{x}`?"));
        erro(o.linha, format!("classe {c} não existe no Roblox"), sugestao)
    }
}

fn checar_pai(e: &Efeito, o: &Objeto, msgs: &mut Vec<Msg>) {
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
        ("ParticleEmitter", Pai::Objeto(pai)) => {
            let declarado = e.objetos.iter().any(|x| x.classe == "Attachment" && x.nome == *pai);
            if !declarado {
                let texto = format!("pai de ParticleEmitter tem de ser um Attachment declarado: `{pai}`");
                msgs.push(erro(o.linha, texto, None));
            }
        }
        _ => {}
    }
}

fn checar_props(o: &Objeto, msgs: &mut Vec<Msg>) {
    let c = o.classe.as_str();
    let mut vistas: Vec<&str> = Vec::new();
    let mut lidos: Vec<(&PropBruta, Valor)> = Vec::new();
    for p in &o.props {
        let nome = p.nome.as_str();
        let Some(info) = esquema::prop(c, nome) else {
            let todas = esquema::props(c);
            let sugestao = mais_parecida(nome, todas.iter().map(|(n, _)| n.as_str()))
                .filter(|(_, d)| *d <= 3)
                .map(|(z, _)| format!("quis dizer `{z}`?"));
            msgs.push(erro(p.linha, format!("{c}.{nome} não existe"), sugestao));
            continue;
        };
        if info.obsoleta {
            let conserto = esquema::substituto(c, nome).map(|s| format!("use `{s}`"));
            msgs.push(erro(p.linha, format!("{c}.{nome} está obsoleta"), conserto));
        }
        if !info.escrevivel {
            msgs.push(erro(p.linha, format!("{c}.{nome} não pode ser escrita por script"), None));
        }
        if vistas.contains(&nome) {
            msgs.push(erro(p.linha, format!("{nome} repetida"), None));
            continue;
        }
        vistas.push(nome);
        let v = match valor::ler(&info.tipo, &p.valor) {
            Ok(v) => v,
            Err(err) => {
                msgs.push(erro(p.linha, format!("{c}.{nome}: {err}"), None));
                continue;
            }
        };
        if let (Tipo::Enum(n), Valor::Enum(item)) = (&info.tipo, &v) {
            let itens = esquema::itens_enum(n);
            if !itens.contains(item) {
                let texto = format!("{c}.{nome}: `{item}` não é item de {n}");
                msgs.push(erro(p.linha, texto, Some(format!("itens: {}", itens.join(", ")))));
            }
        }
        if let Some(l) = esquema::limite(c, nome) {
            checar_limite(c, nome, l, &v, p.linha, msgs);
        }
        lidos.push((p, v));
    }
    avisos(c, &lidos, msgs);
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
        assert!(conserto_em(&m, 2, "não existe").unwrap().contains("ParticleEmitter"));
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
}
