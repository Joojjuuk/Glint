//! Leitura do texto de um valor do formato .glint, conforme o tipo esperado.

use crate::esquema::Tipo;

#[derive(Debug, Clone, PartialEq)]
pub enum Valor {
    Num(f64),
    Bool(bool),
    Texto(String),
    Cor([u8; 3]),
    V3([f64; 3]),
    V2([f64; 2]),
    Faixa(f64, f64),
    /// Pontos [tempo, valor, envelope].
    SeqNum(Vec<[f64; 3]>),
    /// Pontos (tempo, cor).
    SeqCor(Vec<(f64, [u8; 3])>),
    Enum(String),
}

const ERR_NUM: &str = "esperado número, ex.: 3, -0.2 ou 0.001";
const ERR_COR: &str = "esperado cor #RRGGBB, ex.: #7fd4ff";
const ERR_SEQ_NUM: &str = "esperado [t:v, t:v~e, ...] ou um número, ex.: [0:3, 0.4:6~1, 1:7]";
const ERR_SEQ_COR: &str = "esperado [t:#RRGGBB, ...] ou uma cor, ex.: [0:#FFFFFF, 1:#B48CFF]";

/// Lê `s` (com possíveis espaços nas pontas) como um valor do tipo `tipo`.
pub fn ler(tipo: &Tipo, s: &str) -> Result<Valor, String> {
    let s = s.trim();
    match tipo {
        Tipo::Numero => num(s).map(Valor::Num).ok_or_else(|| ERR_NUM.into()),
        Tipo::Inteiro => s
            .parse::<i64>()
            .map(|n| Valor::Num(n as f64))
            .map_err(|_| "esperado inteiro, ex.: 4".into()),
        Tipo::Bool => match s {
            "true" => Ok(Valor::Bool(true)),
            "false" => Ok(Valor::Bool(false)),
            _ => Err("esperado true ou false".into()),
        },
        Tipo::Texto => aspas(s)
            .map(|t| Valor::Texto(t.into()))
            .ok_or_else(|| "esperado texto entre aspas duplas, ex.: \"abc\"".into()),
        Tipo::Conteudo => match aspas(s) {
            Some(t) => Ok(Valor::Texto(t.into())),
            None if s.starts_with("rbxassetid://") => Ok(Valor::Texto(s.into())),
            None => Err("esperado rbxassetid://ID ou texto entre aspas".into()),
        },
        Tipo::Color3 => cor(s).map(Valor::Cor).ok_or_else(|| ERR_COR.into()),
        Tipo::Vector3 => match tupla(s).as_deref() {
            Some(&[x, y, z]) => Ok(Valor::V3([x, y, z])),
            _ => Err("esperado (x, y, z), ex.: (0, 2.5, -4.5)".into()),
        },
        Tipo::Vector2 => match tupla(s).as_deref() {
            Some(&[x, y]) => Ok(Valor::V2([x, y])),
            _ => Err("esperado (x, y), ex.: (15, 120)".into()),
        },
        Tipo::NumberRange => faixa(s),
        Tipo::NumberSequence => seq_num(s),
        Tipo::ColorSequence => seq_cor(s),
        Tipo::Enum(_) => {
            if ident(s) {
                Ok(Valor::Enum(s.into()))
            } else {
                Err("esperado nome de item (letra seguida de letras ou dígitos), ex.: Grid4x4".into())
            }
        }
        Tipo::Outro(n) => Err(format!("tipo {n} ainda não é aceito no .glint")),
    }
}

fn num(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn aspas(s: &str) -> Option<&str> {
    s.strip_prefix('"')?.strip_suffix('"')
}

/// `#RRGGBB`, com 6 dígitos hexadecimais em qualquer caixa.
fn cor(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let canal = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([canal(0)?, canal(2)?, canal(4)?])
}

/// `(a, b, ...)` com números separados por vírgula.
fn tupla(s: &str) -> Option<Vec<f64>> {
    let inner = s.strip_prefix('(')?.strip_suffix(')')?;
    inner.split(',').map(num).collect()
}

fn ident(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|c| c.is_ascii_alphabetic()) && c.all(|c| c.is_ascii_alphanumeric())
}

/// `a..b` (negativos aceitos) ou um número sozinho, que vira `a..a`.
fn faixa(s: &str) -> Result<Valor, String> {
    let (a, b) = match s.split_once("..") {
        Some((a, b)) => (num(a), num(b)),
        None => (num(s), num(s)),
    };
    match (a, b) {
        (Some(a), Some(b)) if a <= b => Ok(Valor::Faixa(a, b)),
        (Some(_), Some(_)) => Err("mínimo maior que o máximo (use a..b com a <= b)".into()),
        _ => Err("esperado a..b ou um número, ex.: -250..-100".into()),
    }
}

fn seq_num(s: &str) -> Result<Valor, String> {
    let pontos: Vec<[f64; 3]> = match s.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        Some(inner) => inner.split(',').map(ponto_num).collect::<Result<_, _>>()?,
        None => {
            let v = num(s).ok_or(ERR_SEQ_NUM)?;
            vec![[0., v, 0.], [1., v, 0.]]
        }
    };
    let tempos: Vec<f64> = pontos.iter().map(|p| p[0]).collect();
    valida_tempos(&tempos)?;
    if pontos.iter().any(|p| p[2] < 0.) {
        return Err("envelope não pode ser negativo".into());
    }
    Ok(Valor::SeqNum(pontos))
}

fn ponto_num(item: &str) -> Result<[f64; 3], String> {
    let (t, resto) = item.split_once(':').ok_or(ERR_SEQ_NUM)?;
    let (v, e) = match resto.split_once('~') {
        Some((v, e)) => (v, num(e).ok_or(ERR_SEQ_NUM)?),
        None => (resto, 0.),
    };
    Ok([num(t).ok_or(ERR_SEQ_NUM)?, num(v).ok_or(ERR_SEQ_NUM)?, e])
}

fn seq_cor(s: &str) -> Result<Valor, String> {
    let pontos: Vec<(f64, [u8; 3])> = match s.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        Some(inner) => inner.split(',').map(ponto_cor).collect::<Result<_, _>>()?,
        None => {
            let c = cor(s).ok_or(ERR_SEQ_COR)?;
            vec![(0., c), (1., c)]
        }
    };
    let tempos: Vec<f64> = pontos.iter().map(|p| p.0).collect();
    valida_tempos(&tempos)?;
    Ok(Valor::SeqCor(pontos))
}

fn ponto_cor(item: &str) -> Result<(f64, [u8; 3]), String> {
    let (t, c) = item.split_once(':').ok_or(ERR_SEQ_COR)?;
    Ok((num(t).ok_or(ERR_SEQ_COR)?, cor(c).ok_or(ERR_SEQ_COR)?))
}

/// Regras de sequência (doc NumberSequence.new, ColorSequence.new e
/// NumberSequenceKeypoint.new, 2026-12-07): de 2 a 20 pontos, primeiro tempo 0,
/// último tempo 1 e tempos em ordem não decrescente.
fn valida_tempos(tempos: &[f64]) -> Result<(), String> {
    if !(2..=20).contains(&tempos.len()) {
        return Err(format!("sequência precisa de 2 a 20 pontos, veio {}", tempos.len()));
    }
    if tempos[0] != 0. {
        return Err("o primeiro tempo da sequência deve ser 0".into());
    }
    if tempos[tempos.len() - 1] != 1. {
        return Err("o último tempo da sequência deve ser 1".into());
    }
    if tempos.windows(2).any(|w| w[1] < w[0]) {
        return Err("tempos da sequência fora de ordem (devem ser não decrescentes)".into());
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::esquema::Tipo;

    fn ok(tipo: Tipo, s: &str) -> Valor {
        ler(&tipo, s).unwrap_or_else(|e| panic!("{s:?} deveria ser válido: {e}"))
    }

    fn erro(tipo: Tipo, s: &str) {
        assert!(ler(&tipo, s).is_err(), "{s:?} deveria ser erro");
    }

    #[test]
    fn numero_e_inteiro() {
        assert_eq!(ok(Tipo::Numero, " -0.2 "), Valor::Num(-0.2));
        assert_eq!(ok(Tipo::Numero, "3"), Valor::Num(3.));
        erro(Tipo::Numero, "abc");
        assert_eq!(ok(Tipo::Inteiro, "4"), Valor::Num(4.));
        erro(Tipo::Inteiro, "1.5");
    }

    #[test]
    fn bool_texto_conteudo() {
        assert_eq!(ok(Tipo::Bool, "true"), Valor::Bool(true));
        erro(Tipo::Bool, "yes");
        assert_eq!(ok(Tipo::Texto, "\"oi\""), Valor::Texto("oi".into()));
        erro(Tipo::Texto, "oi");
        assert_eq!(ok(Tipo::Conteudo, "rbxassetid://0"), Valor::Texto("rbxassetid://0".into()));
        assert_eq!(ok(Tipo::Conteudo, "\"x\""), Valor::Texto("x".into()));
        erro(Tipo::Conteudo, "qualquer");
    }

    #[test]
    fn cor() {
        assert_eq!(ok(Tipo::Color3, "#7fd4ff"), Valor::Cor([0x7f, 0xd4, 0xff]));
        assert_eq!(ok(Tipo::Color3, "#FFFFFF"), Valor::Cor([255, 255, 255]));
        erro(Tipo::Color3, "#GG0000");
        erro(Tipo::Color3, "#FFF");
        erro(Tipo::Color3, "FFFFFF");
    }

    #[test]
    fn vetores() {
        assert_eq!(ok(Tipo::Vector3, "(0, 2.5, -4.5)"), Valor::V3([0., 2.5, -4.5]));
        erro(Tipo::Vector3, "(1,2)");
        erro(Tipo::Vector3, "(1,2,3,4)");
        assert_eq!(ok(Tipo::Vector2, "(15, 120)"), Valor::V2([15., 120.]));
        erro(Tipo::Vector2, "(1,2,3)");
    }

    #[test]
    fn faixa() {
        assert_eq!(ok(Tipo::NumberRange, "-250..-100"), Valor::Faixa(-250., -100.));
        assert_eq!(ok(Tipo::NumberRange, "-360..360"), Valor::Faixa(-360., 360.));
        assert_eq!(ok(Tipo::NumberRange, "0.3"), Valor::Faixa(0.3, 0.3));
        erro(Tipo::NumberRange, "5..2");
    }

    #[test]
    fn enum_e_outro() {
        assert_eq!(ok(Tipo::Enum("X".into()), "Grid4x4"), Valor::Enum("Grid4x4".into()));
        erro(Tipo::Enum("X".into()), "4Grid");
        erro(Tipo::Enum("X".into()), "Grid-4");
        assert_eq!(
            ler(&Tipo::Outro("CFrame".into()), "x"),
            Err("tipo CFrame ainda não é aceito no .glint".into())
        );
    }

    #[test]
    fn number_sequence() {
        assert_eq!(
            ok(Tipo::NumberSequence, "[0:3, 0.4:6~1, 1:7]"),
            Valor::SeqNum(vec![[0., 3., 0.], [0.4, 6., 1.], [1., 7., 0.]])
        );
        assert_eq!(
            ok(Tipo::NumberSequence, "6"),
            Valor::SeqNum(vec![[0., 6., 0.], [1., 6., 0.]])
        );
        erro(Tipo::NumberSequence, "[0.1:1, 1:2]");
        erro(Tipo::NumberSequence, "[0:1, 0.5:2, 0.4:3, 1:1]");
        erro(Tipo::NumberSequence, "[0:1~-1, 1:1]");
        erro(Tipo::NumberSequence, "[0:1]");
        erro(Tipo::NumberSequence, "[0:1, 0.1:1, 0.2:1, 0.3:1, 0.4:1, 0.5:1, 0.6:1, 0.7:1, 0.8:1, 0.9:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1, 1:1]");
        erro(Tipo::NumberSequence, "[0:1, 0.5:2");
    }

    #[test]
    fn color_sequence() {
        assert_eq!(
            ok(Tipo::ColorSequence, "[0:#FFFFFF, 1:#B48CFF]"),
            Valor::SeqCor(vec![(0., [255, 255, 255]), (1., [0xb4, 0x8c, 0xff])])
        );
        match ok(Tipo::ColorSequence, "#FFFFFF") {
            Valor::SeqCor(p) => assert_eq!(p, vec![(0., [255, 255, 255]), (1., [255, 255, 255])]),
            v => panic!("veio {v:?}"),
        }
        erro(Tipo::ColorSequence, "[0.5:#FFFFFF, 1:#000000]");
        erro(Tipo::ColorSequence, "[0:#FFFFFF, 1:#GG0000]");
        erro(Tipo::ColorSequence, "[0:#FFFFFF]");
    }
}
