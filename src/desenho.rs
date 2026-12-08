//! Desenho das texturas (PLANO.md §3.2): avalia formas e modificadores em cada quadro
//! e monta uma folha (flipbook) por `out`.

use std::f64::consts::PI;

use crate::imagem::{self, Imagem};
use crate::textura::{Arg, Chamada, Expr, Num, Shape, Tex};

/// Uma folha por `out`, de `tamanho` x `tamanho`, com alfa branco vindo de cada quadro.
pub fn desenhar(t: &Tex) -> Result<Vec<(String, Imagem)>, String> {
    for sh in &t.shapes {
        checar(&sh.forma)?;
        for m in &sh.mods {
            checar(m)?;
        }
    }
    let n = t.colunas * t.linhas;
    let (cw, ch) = (t.tamanho / t.colunas, t.tamanho / t.linhas);
    let s = cw.min(ch);
    let mut folhas = Vec::new();
    for o in &t.outs {
        let mut alfa = vec![0f32; (t.tamanho * t.tamanho) as usize];
        for i in 0..n {
            let v = vida_do_quadro(t, i, n);
            let q = match &o.expr {
                Expr::Shape(nome) => quadro_alfa(t, nome, v, s),
                Expr::Outline { shape, px } => {
                    let a = quadro_alfa(t, shape, v, s);
                    let r = px.round() as usize;
                    let e = janela(&janela(&a, s as usize, r, true, false), s as usize, r, false, false);
                    a.iter().zip(&e).map(|(a, e)| (*a - *e).max(0.0)).collect()
                }
                Expr::Blur { shape, px, k } => {
                    let mut b = quadro_alfa(t, shape, v, s);
                    let r = px.round() as usize;
                    for _ in 0..3 {
                        b = janela(&janela(&b, s as usize, r, true, true), s as usize, r, false, true);
                    }
                    let k = *k as f32;
                    b.iter().map(|a| (a * k).clamp(0.0, 1.0)).collect()
                }
            };
            // Célula do quadro i; se a célula não for quadrada, centraliza o quadro s x s.
            let x0 = (i % t.colunas) * cw + (cw - s) / 2;
            let y0 = (i / t.colunas) * ch + (ch - s) / 2;
            for py in 0..s {
                for px in 0..s {
                    alfa[((y0 + py) * t.tamanho + x0 + px) as usize] = q[(py * s + px) as usize];
                }
            }
        }
        folhas.push((o.nome.clone(), imagem::de_alfa(t.tamanho, t.tamanho, &alfa)));
    }
    Ok(folhas)
}

/// Alfa de uma shape num quadro de `s` x `s` px, com a vida `vida`. Shape inexistente = vazio.
/// Assume argumentos já validados por `desenhar`.
pub fn quadro_alfa(t: &Tex, shape: &str, vida: f64, s: u32) -> Vec<f32> {
    let Some(sh) = t.shapes.iter().find(|x| x.nome == shape) else {
        return vec![0.0; (s * s) as usize];
    };
    let mut out = Vec::with_capacity((s * s) as usize);
    for py in 0..s {
        for px in 0..s {
            out.push(alfa_pixel(sh, vida, s, px, py));
        }
    }
    out
}

fn vida_do_quadro(t: &Tex, i: u32, n: u32) -> f64 {
    let (a, b) = t.vida;
    if n == 1 {
        a
    } else {
        a + (b - a) * i as f64 / (n - 1) as f64
    }
}

fn alfa_pixel(sh: &Shape, v: f64, s: u32, px: u32, py: u32) -> f32 {
    let sf = s as f64;
    let (mut x, mut y) = ((px as f64 + 0.5) / sf - 0.5, 0.5 - (py as f64 + 0.5) / sf);

    // 1. Coordenadas: sweep e grow, na ordem em que aparecem.
    for m in &sh.mods {
        match m.nome.as_str() {
            "sweep" => (x, y) = girar(x, y, ler(m, v, "angle", 0.0)),
            "grow" => {
                let k = ler(m, v, "scale", 1.0);
                (x, y) = (x / k, y / k);
            }
            _ => {}
        }
    }

    // 2. Distância com sinal da forma.
    let mut d = distancia(&sh.forma, v, x, y);

    // 3. Rasgo da borda pelo ruído.
    for m in sh.mods.iter().filter(|m| m.nome == "rip") {
        let amount = ler(m, v, "amount", 0.0);
        let scale = ler(m, v, "scale", 6.0);
        let seed = ler(m, v, "seed", 0.0).round() as i64;
        d += amount * 0.06 * (2.0 * ruido(x * scale, y * scale, seed) - 1.0);
    }

    // 4. Distância em alfa.
    let mut alfa = (0.5 - d * sf).clamp(0.0, 1.0);

    // 5. Modificadores de alfa, na ordem.
    for m in &sh.mods {
        match m.nome.as_str() {
            "holes" => {
                let scale = ler(m, v, "scale", 8.0);
                let seed = ler(m, v, "seed", 0.0).round() as i64;
                let de = ler(m, v, "from", 0.0);
                let quantia = ler(m, v, "amount", 0.0);
                if v >= de && ruido(x * scale, y * scale, seed.wrapping_add(1)) < quantia {
                    alfa = 0.0;
                }
            }
            "fade" => alfa *= ler(m, v, "alpha", 1.0),
            "posterize" => {
                let niveis = ler(m, v, "levels", 0.0);
                if niveis >= 2.0 {
                    alfa = (alfa * (niveis - 1.0)).round() / (niveis - 1.0);
                }
            }
            _ => {}
        }
    }
    alfa as f32
}

/// Distância com sinal (unidade de célula; negativa dentro) da forma no ponto (x, y).
fn distancia(f: &Chamada, v: f64, x: f64, y: f64) -> f64 {
    let rho = x.hypot(y);
    let theta = y.atan2(x).to_degrees();
    match f.nome.as_str() {
        "arc" => {
            let raio = ler(f, v, "r", 0.35);
            let sweep = ler(f, v, "sweep", 180.0);
            let largura = ler(f, v, "width", 0.08);
            let start = ler(f, v, "start", 90.0);
            let delta = (theta - start + 180.0).rem_euclid(360.0) - 180.0;
            let u = delta / sweep + 0.5;
            if !(0.0..=1.0).contains(&u) {
                return 1.0;
            }
            let fu = match texto(f, "taper").unwrap_or("none") {
                "both" => (PI * u).sin(),
                "start" => u,
                "end" => 1.0 - u,
                _ => 1.0,
            };
            (rho - raio).abs() - largura * fu / 2.0
        }
        "ring" => (rho - ler(f, v, "r", 0.35)).abs() - ler(f, v, "width", 0.05) / 2.0,
        "star" => {
            let pontas = ler(f, v, "points", 5.0);
            let (r_out, r_in) = (ler(f, v, "r_out", 0.4), ler(f, v, "r_in", 0.15));
            let rot = ler(f, v, "rot", 90.0);
            let sharp = ler(f, v, "sharp", 1.0);
            let a = 360.0 / pontas;
            let phi = (theta - rot).rem_euclid(a) / a;
            let raio = r_in + (r_out - r_in) * (1.0 - 2.0 * phi).abs().powf(sharp);
            rho - raio
        }
        "spark" => {
            let len = ler(f, v, "len", 0.6);
            let w = ler(f, v, "width", 0.08);
            let (p, q) = girar(x, y, ler(f, v, "angle", 0.0));
            (p.abs() / (len / 2.0) + q.abs() / (w / 2.0) - 1.0) * w / 2.0
        }
        _ => 1.0,
    }
}

/// Gira o ponto em -graus.
fn girar(x: f64, y: f64, graus: f64) -> (f64, f64) {
    let (s, c) = graus.to_radians().sin_cos();
    (x * c + y * s, -x * s + y * c)
}

/// Mínimo (erosão) ou média (blur) numa janela de 2r+1 px, só numa direção.
/// Fora do quadro vale 0, então nada vaza para o quadro vizinho.
fn janela(a: &[f32], s: usize, r: usize, horizontal: bool, media: bool) -> Vec<f32> {
    let si = s as isize;
    let ri = r as isize;
    let amostra = |x: isize, y: isize| {
        if (0..si).contains(&x) && (0..si).contains(&y) {
            a[(y * si + x) as usize]
        } else {
            0.0
        }
    };
    let mut out = vec![0f32; s * s];
    for y in 0..si {
        for x in 0..si {
            let vals = (-ri..=ri).map(|k| if horizontal { amostra(x + k, y) } else { amostra(x, y + k) });
            out[(y * si + x) as usize] = if media {
                vals.sum::<f32>() / (2 * r + 1) as f32
            } else {
                vals.fold(f32::MAX, f32::min)
            };
        }
    }
    out
}

/// Ruído de valor 2D em [0, 1], determinístico para (x, y, seed).
fn ruido(x: f64, y: f64, seed: i64) -> f64 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (ix, iy) = (x0 as i64, y0 as i64);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let topo = canto(ix, iy, seed) + (canto(ix + 1, iy, seed) - canto(ix, iy, seed)) * sx;
    let base = canto(ix, iy + 1, seed) + (canto(ix + 1, iy + 1, seed) - canto(ix, iy + 1, seed)) * sx;
    topo + (base - topo) * sy
}

fn canto(ix: i64, iy: i64, seed: i64) -> f64 {
    let mut h = (ix as u64)
        .wrapping_mul(374761393)
        .wrapping_add((iy as u64).wrapping_mul(668265263))
        .wrapping_add((seed as u64).wrapping_mul(2147483647));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (h & 0xFFFF) as f64 / 65535.0
}

/// Valor de um argumento numérico, avaliado na vida `v`; `padrao` se ausente.
fn ler(c: &Chamada, v: f64, chave: &str, padrao: f64) -> f64 {
    c.args
        .iter()
        .find(|(k, _)| nome_arg(c, k) == chave)
        .and_then(|(_, a)| match a {
            Arg::N(n) => Some(valor_em(n, v)),
            Arg::Palavra(_) => None,
        })
        .unwrap_or(padrao)
}

/// Texto de um argumento (só `taper`), se houver.
fn texto<'a>(c: &'a Chamada, chave: &str) -> Option<&'a str> {
    c.args
        .iter()
        .find(|(k, _)| nome_arg(c, k) == chave)
        .and_then(|(_, a)| match a {
            Arg::Palavra(p) => Some(p.as_str()),
            Arg::N(_) => None,
        })
}

fn valor_em(n: &Num, v: f64) -> f64 {
    match *n {
        Num::Fixo(c) => c,
        Num::Vida { de, para } => de + (para - de) * v,
        Num::Life => v,
    }
}

/// Nome do argumento; sem chave (posicional, só o 1º), vale o primeiro parâmetro da chamada.
fn nome_arg<'a>(c: &Chamada, k: &'a str) -> &'a str {
    if !k.is_empty() {
        return k;
    }
    params(&c.nome).and_then(|p| p.first().copied()).unwrap_or("")
}

/// Parâmetros aceitos de cada forma e modificador; o 1º é o posicional.
fn params(nome: &str) -> Option<&'static [&'static str]> {
    Some(match nome {
        "arc" => &["r", "sweep", "width", "taper", "start"],
        "ring" => &["r", "width"],
        "star" => &["points", "r_out", "r_in", "rot", "sharp"],
        "spark" => &["len", "width", "angle"],
        "rip" => &["amount", "scale", "seed"],
        "holes" => &["from", "amount", "scale", "seed"],
        "sweep" => &["angle"],
        "grow" => &["scale"],
        "fade" => &["alpha"],
        "posterize" => &["levels"],
        _ => return None,
    })
}

/// Confere nomes, repetições e tipos dos argumentos de uma forma ou modificador.
fn checar(c: &Chamada) -> Result<(), String> {
    let aceitos = params(&c.nome).ok_or_else(|| format!("`{}` não é forma nem modificador", c.nome))?;
    for (i, (k, a)) in c.args.iter().enumerate() {
        if k.is_empty() && i > 0 {
            return Err(format!("`{}`: argumento {} sem nome; use nome = valor", c.nome, i + 1));
        }
        let nk = nome_arg(c, k);
        if !aceitos.contains(&nk) {
            return Err(format!(
                "`{}`: argumento desconhecido `{nk}`; conhecidos: {}",
                c.nome,
                aceitos.join(", ")
            ));
        }
        if c.args.iter().filter(|(k2, _)| nome_arg(c, k2) == nk).count() > 1 {
            return Err(format!("`{}`: `{nk}` repetido", c.nome));
        }
        match (nk, a) {
            ("taper", Arg::Palavra(p)) if ["none", "both", "start", "end"].contains(&p.as_str()) => {}
            ("taper", _) => return Err("`taper` deve ser none, both, start ou end".into()),
            (_, Arg::N(_)) => {}
            (_, Arg::Palavra(_)) => return Err(format!("`{}`: `{nk}` espera um número", c.nome)),
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    const PLANO: &str = "\
tex corte 256 grid 2x2 style anime
  life 0..1
  shape arco = arc(r = 0.36, sweep = 200deg, width = 0.11 -> 0.015, taper = both)
               | rip(amount = 0.25, scale = 6, seed = 4)
               | holes(from = 0.55, amount = life)
               | sweep(0deg -> 40deg)
  out body = arco
  out rim  = outline(arco, 3px)
  out glow = blur(arco, 22px) * 0.6
";

    fn tex(fonte: &str) -> Tex {
        crate::textura::ler(fonte).unwrap_or_else(|e| panic!("{e:?}"))
    }

    /// Alfa do pixel que cobre o ponto (x, y) da célula (y para cima).
    fn alfa_em(a: &[f32], s: u32, x: f64, y: f64) -> f32 {
        let sf = s as f64;
        let px = ((x + 0.5) * sf - 0.5).round().clamp(0.0, sf - 1.0) as usize;
        let py = ((0.5 - y) * sf - 0.5).round().clamp(0.0, sf - 1.0) as usize;
        a[py * s as usize + px]
    }

    fn celula(img: &Imagem, col: u32, lin: u32, cs: u32) -> Vec<u8> {
        (0..cs).flat_map(|y| (0..cs).map(move |x| img.alfa(col * cs + x, lin * cs + y))).collect()
    }

    #[test]
    fn ring_marca_o_anel_e_nao_o_centro() {
        let t = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1)\nout c = x\n");
        let a = quadro_alfa(&t, "x", 0.0, 64);
        assert!(alfa_em(&a, 64, 0.3, 0.0) > 0.99);
        assert_eq!(alfa_em(&a, 64, 0.0, 0.0), 0.0);
    }

    #[test]
    fn arc_tem_alfa_no_topo_e_nao_embaixo() {
        let t = tex("tex a 64 grid 1x1\nshape x = arc(r = 0.35, sweep = 180, width = 0.08, taper = none, start = 90)\nout c = x\n");
        let a = quadro_alfa(&t, "x", 0.0, 64);
        assert!(alfa_em(&a, 64, 0.0, 0.35) > 0.99);
        assert_eq!(alfa_em(&a, 64, 0.0, -0.35), 0.0);
    }

    #[test]
    fn star_tem_alfa_na_ponta_e_nao_no_vale() {
        let t = tex("tex a 64 grid 1x1\nshape x = star()\nout c = x\n");
        let a = quadro_alfa(&t, "x", 0.0, 64);
        assert!(alfa_em(&a, 64, 0.0, 0.38) > 0.5);
        let (x, y) = (0.3 * 126f64.to_radians().cos(), 0.3 * 126f64.to_radians().sin());
        assert_eq!(alfa_em(&a, 64, x, y), 0.0);
    }

    #[test]
    fn star_sharp_1_e_o_padrao_e_sharp_3_afina_a_ponta() {
        let (padrao, s1, s3) = (
            tex("tex a 64 grid 1x1\nshape x = star()\nout c = x\n"),
            tex("tex a 64 grid 1x1\nshape x = star(sharp = 1)\nout c = x\n"),
            tex("tex a 64 grid 1x1\nshape x = star(sharp = 3)\nout c = x\n"),
        );
        assert_eq!(quadro_alfa(&padrao, "x", 0.0, 64), quadro_alfa(&s1, "x", 0.0, 64));
        // Ponto a 1/4 do caminho da ponta (90°) ao vale (126°): theta = 108°, phi = 0.25.
        // Raio do contorno: sharp 1 -> 0.275; sharp 3 -> 0.15 + 0.25 * 0.5^3 = 0.18125.
        let (x, y) = (0.25 * 108f64.to_radians().cos(), 0.25 * 108f64.to_radians().sin());
        assert!(alfa_em(&quadro_alfa(&s1, "x", 0.0, 64), 64, x, y) > 0.99);
        assert_eq!(alfa_em(&quadro_alfa(&s3, "x", 0.0, 64), 64, x, y), 0.0);
        // A ponta continua alcançando perto de r_out com sharp 3 (0.33 < raio ~0.37 na ponta).
        assert!(alfa_em(&quadro_alfa(&s3, "x", 0.0, 64), 64, 0.0, 0.33) > 0.99);
    }

    #[test]
    fn spark_tem_alfa_no_eixo_x_e_nao_no_y() {
        let t = tex("tex a 64 grid 1x1\nshape x = spark(len = 0.6, width = 0.08, angle = 0)\nout c = x\n");
        let a = quadro_alfa(&t, "x", 0.0, 64);
        assert!(alfa_em(&a, 64, 0.2, 0.0) > 0.5);
        assert_eq!(alfa_em(&a, 64, 0.0, 0.2), 0.0);
    }

    #[test]
    fn holes_com_amount_1_zera_tudo() {
        let t = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1) | holes(from = 0, amount = 1)\nout c = x\n");
        assert!(quadro_alfa(&t, "x", 0.5, 64).iter().all(|&a| a == 0.0));
    }

    #[test]
    fn ruido_e_determinista_e_fica_em_0_1() {
        for (x, y) in [(0.3, 0.7), (-4.2, 9.9), (100.5, -3.1)] {
            let r = ruido(x, y, 4);
            assert!((0.0..=1.0).contains(&r));
            assert_eq!(r, ruido(x, y, 4));
        }
    }

    #[test]
    fn exemplo_do_plano_gera_uma_folha_por_out() {
        let t = tex(PLANO);
        let folhas = desenhar(&t).unwrap();
        let nomes: Vec<&str> = folhas.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(nomes, ["body", "rim", "glow"]);
        for (_, img) in &folhas {
            assert_eq!((img.w, img.h), (256, 256));
        }
        let body = &folhas[0].1;
        // Quadro 0 (célula 0,0) e quadro 3 (célula 1,1): a forma muda de verdade.
        assert_ne!(celula(body, 0, 0, 128), celula(body, 1, 1, 128));
    }

    #[test]
    fn desenhar_e_determinista() {
        let t = tex(PLANO);
        assert_eq!(desenhar(&t).unwrap(), desenhar(&t).unwrap());
    }

    #[test]
    fn argumento_desconhecido_da_erro_nomeando_o_arg() {
        let t = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, cor = 2)\nout c = x\n");
        let e = desenhar(&t).unwrap_err();
        assert!(e.contains("cor"), "{e}");
    }
}
