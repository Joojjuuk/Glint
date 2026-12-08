//! Trilha de âncora (PLANO §7): lê o CSV `t,ancora,x,y,z` de `glint run --trilha`.

use std::collections::HashMap;

use crate::sim::ANCORAS;

/// Uma linha da trilha: a âncora está em `pos` (x, y, z) no instante `t` (s).
#[derive(Debug, Clone, PartialEq)]
pub struct Mov {
    pub ancora: String,
    pub t: f64,
    pub pos: [f64; 3],
}

const CABECALHO: &str = "t,ancora,x,y,z";

/// Lê a trilha. Erro = (linha, mensagem); linha 0 quer dizer o arquivo inteiro.
pub fn ler(fonte: &str) -> Result<Vec<Mov>, (usize, String)> {
    let mut linhas = fonte.lines().enumerate().map(|(i, l)| (i + 1, l.trim()));
    match linhas.next() {
        Some((_, CABECALHO)) => {}
        Some((n, l)) => return Err((n, format!("cabeçalho deve ser `{CABECALHO}`, veio `{l}`"))),
        None => return Err((0, format!("arquivo vazio; o cabeçalho é `{CABECALHO}`"))),
    }
    let mut movs: Vec<Mov> = Vec::new();
    let mut ultimo_t: HashMap<String, f64> = HashMap::new();
    for (n, l) in linhas {
        if l.is_empty() {
            continue;
        }
        let campos: Vec<&str> = l.split(',').map(str::trim).collect();
        let [t, ancora, x, y, z] = campos[..] else {
            return Err((n, format!("esperava 5 campos (t,ancora,x,y,z), veio {}", campos.len())));
        };
        let num = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite());
        let (Some(t), Some(x), Some(y), Some(z)) = (num(t), num(x), num(y), num(z)) else {
            return Err((n, "t, x, y e z devem ser números".into()));
        };
        if t < 0.0 {
            return Err((n, format!("t negativo ({t})")));
        }
        if !ANCORAS.contains(&ancora) {
            return Err((n, format!("âncora `{ancora}` desconhecida")));
        }
        if let Some(&ant) = ultimo_t.get(ancora) {
            if t < ant {
                return Err((n, format!("t {t} fora de ordem: a âncora `{ancora}` já está em {ant}")));
            }
        }
        ultimo_t.insert(ancora.to_string(), t);
        movs.push(Mov { ancora: ancora.to_string(), t, pos: [x, y, z] });
    }
    Ok(movs)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn erro(fonte: &str) -> (usize, String) {
        ler(fonte).expect_err("devia falhar")
    }

    #[test]
    fn le_linhas_na_ordem() {
        let movs = ler("t,ancora,x,y,z\n0,hand,1,2,3\n0.5,hand,4,5,6\n").expect("lê");
        assert_eq!(movs.len(), 2);
        assert_eq!(movs[1], Mov { ancora: "hand".into(), t: 0.5, pos: [4.0, 5.0, 6.0] });
    }

    #[test]
    fn cabecalho_errado_aponta_a_linha_1() {
        assert_eq!(erro("tempo,ancora,x,y,z\n").0, 1);
    }

    #[test]
    fn ancora_desconhecida_aponta_a_linha() {
        let (n, msg) = erro("t,ancora,x,y,z\n0,hand,0,0,0\n0.1,mao,0,0,0\n");
        assert_eq!(n, 3);
        assert!(msg.contains("`mao` desconhecida"), "{msg}");
    }

    #[test]
    fn t_fora_de_ordem_aponta_a_linha() {
        let (n, msg) = erro("t,ancora,x,y,z\n0.2,hand,0,0,0\n0.1,hand,0,0,0\n");
        assert_eq!(n, 3);
        assert!(msg.contains("fora de ordem"), "{msg}");
    }

    #[test]
    fn ordem_e_por_ancora() {
        assert!(ler("t,ancora,x,y,z\n0.2,hand,0,0,0\n0.1,root,0,0,0\n").is_ok());
    }

    #[test]
    fn campo_que_nao_e_numero_aponta_a_linha() {
        assert_eq!(erro("t,ancora,x,y,z\n0,hand,a,0,0\n").0, 2);
        assert_eq!(erro("t,ancora,x,y,z\n0,hand,0,0\n").0, 2);
    }
}
