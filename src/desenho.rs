//! Desenho das texturas (PLANO.md §3.2): avalia formas e modificadores em cada quadro
//! e monta uma folha (flipbook) por `out`.

use std::f64::consts::PI;

use crate::imagem::{self, Imagem};
use crate::textura::{Arg, Chamada, Expr, Num, Shape, Tex};

/// Uma folha por `out`, de `tamanho` x `tamanho`. A alfa vem de cada quadro; em `color` a cor
/// vem da rampa em cima dessa alfa, e nos outs brancos o RGB é branco.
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
        let (expr, rampa) = match &o.expr {
            Expr::Color { expr, rampa } => (&**expr, Some(rampa)),
            e => (e, None),
        };
        let total = (t.tamanho * t.tamanho) as usize;
        let mut alfa = vec![0f32; total];
        let mut cores = vec![[1f32; 3]; total];
        for i in 0..n {
            let v = vida_do_quadro(t, i, n);
            let q = quadro_expr(t, expr, v, s);
            // Célula do quadro i; se a célula não for quadrada, centraliza o quadro s x s.
            let x0 = (i % t.colunas) * cw + (cw - s) / 2;
            let y0 = (i / t.colunas) * ch + (ch - s) / 2;
            for py in 0..s {
                for px in 0..s {
                    let a = q[(py * s + px) as usize];
                    let idx = ((y0 + py) * t.tamanho + x0 + px) as usize;
                    alfa[idx] = a;
                    if let Some(r) = rampa {
                        cores[idx] = cor_em(r, a);
                    }
                }
            }
        }
        let img = match rampa {
            None => imagem::de_alfa(t.tamanho, t.tamanho, &alfa),
            Some(_) => {
                let px: Vec<[f32; 4]> = cores.iter().zip(&alfa).map(|(c, a)| [c[0], c[1], c[2], *a]).collect();
                imagem::de_rgba(t.tamanho, t.tamanho, &px)
            }
        };
        folhas.push((o.nome.clone(), img));
    }
    Ok(folhas)
}

/// Cor (0..1 por canal) da rampa na intensidade `v`: interpolação linear entre as paradas;
/// antes da primeira, a cor dela; depois da última, a cor da última.
fn cor_em(rampa: &[(f64, [u8; 3])], v: f32) -> [f32; 3] {
    let v = v as f64;
    let cheia = |c: [u8; 3]| c.map(|x| f32::from(x) / 255.0);
    match rampa.iter().position(|(p, _)| *p >= v) {
        Some(0) => cheia(rampa[0].1),
        Some(i) => {
            let ((p0, c0), (p1, c1)) = (rampa[i - 1], rampa[i]);
            let t = ((v - p0) / (p1 - p0)) as f32;
            [0, 1, 2].map(|k| (f32::from(c0[k]) + (f32::from(c1[k]) - f32::from(c0[k])) * t) / 255.0)
        }
        None => cheia(rampa[rampa.len() - 1].1),
    }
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

/// Alfa de uma expressão num quadro de `s` x `s` px. Add/max são avaliados recursivamente.
fn quadro_expr(t: &Tex, e: &Expr, v: f64, s: u32) -> Vec<f32> {
    match e {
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
        Expr::Add(a, b) => combina(t, a, b, v, s, |x, y| (x + y).min(1.0)),
        Expr::Max(a, b) => combina(t, a, b, v, s, f32::max),
        // A cor não mexe na alfa: vale a alfa da expressão de dentro.
        Expr::Color { expr, .. } => quadro_expr(t, expr, v, s),
    }
}

/// Junta as alfas de dois operandos num quadro, par a par, com `f` (soma limitada ou máximo).
fn combina(t: &Tex, a: &Expr, b: &Expr, v: f64, s: u32, f: impl Fn(f32, f32) -> f32) -> Vec<f32> {
    let (x, y) = (quadro_expr(t, a, v, s), quadro_expr(t, b, v, s));
    x.iter().zip(&y).map(|(p, q)| f(*p, *q)).collect()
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
            "mirror" => match texto(m, "axis") {
                Some("x") => x = x.abs(),
                Some("y") => y = y.abs(),
                _ => {}
            },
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
            "streaks" => {
                let radial = ler(m, v, "radial", 40.0);
                let along = ler(m, v, "along", 4.0);
                let quantia = ler(m, v, "amount", 0.8);
                let speed = ler(m, v, "speed", 0.0);
                let seed = ler(m, v, "seed", 0.0).round() as i64;
                let rho = x.hypot(y);
                let u = (y.atan2(x).to_degrees() + 360.0) % 360.0 / 360.0;
                // Três oitavas (pesos 1, 0.5, 0.25) normalizadas pela soma 1.75.
                let mut n = 0.0;
                let mut peso = 1.0;
                for o in 0..3u32 {
                    let f = 2f64.powi(o as i32);
                    n += peso * ruido(rho * radial * f, (u - v * speed) * along * f, seed + o as i64);
                    peso *= 0.5;
                }
                n /= 1.75;
                alfa = (alfa * (1.0 + quantia * (2.0 * n - 1.0)).clamp(0.0, 2.0)).clamp(0.0, 1.0);
            }
            "erode" => {
                let (lo, hi) = (ler(m, v, "lo", 0.2), ler(m, v, "hi", 0.5));
                let t = ((alfa - lo) / (hi - lo)).clamp(0.0, 1.0);
                alfa = t * t * (3.0 - 2.0 * t);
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
        "circle" => rho - ler(f, v, "r", 0.3),
        "rays" => {
            let n = ler(f, v, "count", 8.0).round().max(1.0);
            let (r_in, r_out) = (ler(f, v, "r_in", 0.1), ler(f, v, "r_out", 0.45));
            let largura = ler(f, v, "width", 0.03);
            let rot = ler(f, v, "rot", 0.0);
            // Raio mais próximo: ângulo do ponto até o raio, em [-a/2, a/2).
            let a = 360.0 / n;
            let delta = ((theta - rot + a / 2.0).rem_euclid(a) - a / 2.0).to_radians();
            let (t, p) = (rho * delta.cos(), rho * delta.sin());
            let u = if r_out > r_in { ((t - r_in) / (r_out - r_in)).clamp(0.0, 1.0) } else { 0.0 };
            let fora = if t < r_in { r_in - t } else if t > r_out { t - r_out } else { 0.0 };
            fora.hypot(p) - largura * (1.0 - 0.8 * u) / 2.0
        }
        "blob" => {
            let r = ler(f, v, "r", 0.3);
            let amount = ler(f, v, "amount", 0.5);
            let scale = ler(f, v, "scale", 3.0);
            let seed = ler(f, v, "seed", 0.0).round() as i64;
            let (sen, cos) = theta.to_radians().sin_cos();
            let ondas = 2.0 * ruido(cos * scale, sen * scale, seed) - 1.0;
            rho - r * (1.0 + amount * ondas)
        }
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
        "circle" => &["r"],
        "rays" => &["count", "r_in", "r_out", "width", "rot"],
        "blob" => &["r", "amount", "scale", "seed"],
        "rip" => &["amount", "scale", "seed"],
        "holes" => &["from", "amount", "scale", "seed"],
        "sweep" => &["angle"],
        "grow" => &["scale"],
        "fade" => &["alpha"],
        "posterize" => &["levels"],
        "mirror" => &["axis"],
        "streaks" => &["radial", "along", "amount", "speed", "seed"],
        "erode" => &["lo", "hi"],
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
            ("axis", Arg::Palavra(p)) if p == "x" || p == "y" => {}
            ("axis", _) => return Err("`axis` deve ser x ou y".into()),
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
    fn streaks_com_amount_0_nao_muda_nada() {
        let sem = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1)\nout c = x\n");
        let com = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1) | streaks(amount = 0)\nout c = x\n");
        assert_eq!(quadro_alfa(&sem, "x", 0.0, 64), quadro_alfa(&com, "x", 0.0, 64));
    }

    #[test]
    fn streaks_estica_no_angulo_quando_along_e_menor_que_radial() {
        let variancia = |v: &[f32]| {
            let m = v.iter().sum::<f32>() / v.len() as f32;
            v.iter().map(|p| (p - m) * (p - m)).sum::<f32>() / v.len() as f32
        };
        let t = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.6) | streaks(radial = 60, along = 3, amount = 1)\nout c = x\n");
        let sh = t.shapes.iter().find(|s| s.nome == "x").unwrap();
        // Resolução alta: a 64 px, radial 60 passa de Nyquist e o círculo amostrado vira
        // ruído radial. Com 4096 px o arredondamento para o pixel fica desprezível.
        let s = 4096u32;
        let em = |x: f64, y: f64| {
            let sf = s as f64;
            let px = ((x + 0.5) * sf - 0.5).round() as u32;
            let py = ((0.5 - y) * sf - 0.5).round() as u32;
            alfa_pixel(sh, 0.0, s, px, py)
        };
        // Círculo de raio 0.3 (varre o ângulo) e raio de 0° (varre rho).
        let circulo: Vec<f32> = (0..360)
            .map(|k| {
                let th = k as f64 * 2.0 * PI / 360.0;
                em(0.3 * th.cos(), 0.3 * th.sin())
            })
            .collect();
        let raio: Vec<f32> = (0..360).map(|k| em(0.1 + 0.4 * k as f64 / 360.0, 0.0)).collect();
        let (vc, vr) = (variancia(&circulo), variancia(&raio));
        assert!(vc < vr, "círculo {vc} >= raio {vr}");
    }

    #[test]
    fn streaks_com_speed_1_anima_e_com_speed_0_nao() {
        let anima = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1) | streaks(amount = 1, speed = 1)\nout c = x\n");
        let fixa = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, width = 0.1) | streaks(amount = 1, speed = 0)\nout c = x\n");
        assert_ne!(quadro_alfa(&anima, "x", 0.0, 64), quadro_alfa(&anima, "x", 0.5, 64));
        assert_eq!(quadro_alfa(&fixa, "x", 0.0, 64), quadro_alfa(&fixa, "x", 0.5, 64));
    }

    #[test]
    fn erode_e_smoothstep_do_alfa() {
        // Centro do círculo tem alfa 1; o fade antes do erode dá o alfa de entrada.
        let com_fade = |fade: f64| {
            tex(&format!("tex a 64 grid 1x1\nshape x = circle(r = 0.3) | fade(alpha = {fade}) | erode(lo = 0.2, hi = 0.5)\nout c = x\n"))
        };
        let no_centro = |fade: f64| alfa_em(&quadro_alfa(&com_fade(fade), "x", 0.0, 64), 64, 0.0, 0.0);
        assert!(no_centro(0.1).abs() < 0.01, "{}", no_centro(0.1));
        assert!((no_centro(0.6) - 1.0).abs() < 0.01, "{}", no_centro(0.6));
        assert!((no_centro(0.35) - 0.5).abs() < 0.01, "{}", no_centro(0.35));
    }

    #[test]
    fn argumento_desconhecido_da_erro_nomeando_o_arg() {
        let t = tex("tex a 64 grid 1x1\nshape x = ring(r = 0.3, cor = 2)\nout c = x\n");
        let e = desenhar(&t).unwrap_err();
        assert!(e.contains("cor"), "{e}");
    }

    /// Distância com sinal da forma (sem modificadores) da 1ª shape, na vida 0.
    fn dist(fonte: &str, x: f64, y: f64) -> f64 {
        distancia(&tex(fonte).shapes[0].forma, 0.0, x, y)
    }

    #[test]
    fn circle_e_rho_menos_r() {
        let f = "tex a 64 grid 1x1\nshape x = circle(r = 0.3)\nout c = x\n";
        assert!((dist(f, 0.0, 0.0) + 0.3).abs() < 1e-9);
        assert!((dist(f, 0.5, 0.0) - 0.2).abs() < 1e-9);
        assert!((dist(f, 0.3, 0.4) - 0.2).abs() < 1e-9); // rho = 0.5
    }

    #[test]
    fn rays_dentro_do_raio_e_fora_do_segmento_e_entre_raios() {
        let f = "tex a 64 grid 1x1\nshape x = rays(count = 8, r_in = 0.1, r_out = 0.45, width = 0.03, rot = 0)\nout c = x\n";
        // Sobre o raio de 0°, no meio do segmento: largura nesse ponto é 0.03 * (1 - 0.8 * u), u = 0.2/0.35.
        let meia = 0.03 * (1.0 - 0.8 * (0.2 / 0.35)) / 2.0;
        assert!((dist(f, 0.3, 0.0) + meia).abs() < 1e-9, "{}", dist(f, 0.3, 0.0));
        // Sobre o raio de 45°.
        assert!(dist(f, 0.3 * 45f64.to_radians().cos(), 0.3 * 45f64.to_radians().sin()) < 0.0);
        // Entre dois raios (22.5°): longe do segmento.
        assert!(dist(f, 0.3 * 22.5f64.to_radians().cos(), 0.3 * 22.5f64.to_radians().sin()) > 0.09);
        // Centro: dentro do raio interno, a r_in de distância.
        assert!((dist(f, 0.0, 0.0) - (0.1 - 0.015)).abs() < 1e-9);
        // Além de r_out: distância até a ponta.
        assert!((dist(f, 0.6, 0.0) - (0.15 - 0.003)).abs() < 1e-9);
    }

    #[test]
    fn rays_afina_a_largura_do_interno_ao_externo() {
        let f = "tex a 64 grid 1x1\nshape x = rays(count = 8, r_in = 0.1, r_out = 0.45, width = 0.03, rot = 0)\nout c = x\n";
        // Perto de r_in a meia largura é 0.015; perto de r_out, 0.003. Um ponto a 0.012 do eixo
        // fica dentro na base e fora na ponta.
        assert!(dist(f, 0.1, 0.012) < 0.0);
        assert!(dist(f, 0.44, 0.012) > 0.0);
    }

    #[test]
    fn blob_com_amount_0_e_circulo_e_com_amount_fica_em_r_mais_ou_menos_metade() {
        let circulo = "tex a 64 grid 1x1\nshape x = blob(r = 0.3, amount = 0)\nout c = x\n";
        assert!((dist(circulo, 0.5, 0.0) - 0.2).abs() < 1e-9);

        let f = "tex a 64 grid 1x1\nshape x = blob(r = 0.3, amount = 0.5, scale = 3, seed = 7)\nout c = x\n";
        for k in 0..16 {
            let th = (k as f64 * 22.5).to_radians();
            let (sen, cos) = th.sin_cos();
            let d = dist(f, 0.3 * cos, 0.3 * sen);
            let esperado = 0.3 - 0.3 * (1.0 + 0.5 * (2.0 * ruido(cos * 3.0, sen * 3.0, 7) - 1.0));
            assert!((d - esperado).abs() < 1e-9, "ângulo {k}: {d} != {esperado}");
            // ondas em [-1, 1]: r * (1 + amount * ondas) fica entre 0.5r e 1.5r.
            assert!((-0.15 - 1e-9..=0.15 + 1e-9).contains(&d), "{d}");
        }
    }

    #[test]
    fn mirror_x_espelha_o_ponto_antes_da_forma() {
        // Arco no 1º quadrante (45° ± 45°). Com mirror(axis = x), também vale no 2º.
        let sem = "tex a 64 grid 1x1\nshape x = arc(r = 0.3, sweep = 90, width = 0.1, taper = none, start = 45)\nout c = x\n";
        let com = "tex a 64 grid 1x1\nshape x = arc(r = 0.3, sweep = 90, width = 0.1, taper = none, start = 45) | mirror(axis = x)\nout c = x\n";
        let (x, y) = (-0.3 * 45f64.to_radians().cos(), 0.3 * 45f64.to_radians().sin());
        let (a_sem, a_com) = (tex(sem), tex(com));
        assert_eq!(alfa_em(&quadro_alfa(&a_sem, "x", 0.0, 64), 64, x, y), 0.0);
        assert!(alfa_em(&quadro_alfa(&a_com, "x", 0.0, 64), 64, x, y) > 0.99);
    }

    #[test]
    fn mirror_y_espelha_o_ponto_antes_da_forma() {
        // Arco no 1º quadrante (0° a 90°). Com mirror(axis = y), também vale no 4º (-45°).
        let sem = "tex a 64 grid 1x1\nshape x = arc(r = 0.3, sweep = 90, width = 0.1, taper = none, start = 45)\nout c = x\n";
        let com = "tex a 64 grid 1x1\nshape x = arc(r = 0.3, sweep = 90, width = 0.1, taper = none, start = 45) | mirror(axis = y)\nout c = x\n";
        let (x, y) = (0.3 * 45f64.to_radians().cos(), -0.3 * 45f64.to_radians().sin());
        let (a_sem, a_com) = (tex(sem), tex(com));
        assert_eq!(alfa_em(&quadro_alfa(&a_sem, "x", 0.0, 64), 64, x, y), 0.0);
        assert!(alfa_em(&quadro_alfa(&a_com, "x", 0.0, 64), 64, x, y) > 0.99);
    }

    #[test]
    fn add_satura_em_1_e_max_pega_o_maior() {
        let t = tex(
            "tex a 64 grid 1x1\nshape a = circle(r = 0.3) | fade(alpha = 0.3)\nshape b = circle(r = 0.3) | fade(alpha = 0.9)\nshape c = circle(r = 0.3) | fade(alpha = 0.4)\nout soma_ab = add(a, b)\nout soma_ac = add(a, c)\nout max_bc = max(b, c)\nout max_ac = max(a, c)\n",
        );
        let centro = 32 * 64 + 32;
        let alfa = |i: usize| quadro_expr(&t, &t.outs[i].expr, 0.0, 64)[centro];
        assert!((alfa(0) - 1.0).abs() < 1e-6);
        assert!((alfa(1) - 0.7).abs() < 1e-6);
        assert!((alfa(2) - 0.9).abs() < 1e-6);
        assert!((alfa(3) - 0.4).abs() < 1e-6);
    }

    #[test]
    fn add_e_max_aninhados_avaliam_de_dentro_para_fora() {
        // a = 0.3, b = 0.9, c = 0.4 no centro. max(add(a, b), c) = min(1.2, 1) = 1;
        // max(add(a, c), b) = max(0.7, 0.9) = 0.9.
        let t = tex(
            "tex a 64 grid 1x1\nshape a = circle(r = 0.3) | fade(alpha = 0.3)\nshape b = circle(r = 0.3) | fade(alpha = 0.9)\nshape c = circle(r = 0.3) | fade(alpha = 0.4)\nout p = max(add(a, b), c)\nout q = max(add(a, c), b)\n",
        );
        let centro = 32 * 64 + 32;
        let alfa = |i: usize| quadro_expr(&t, &t.outs[i].expr, 0.0, 64)[centro];
        assert!((alfa(0) - 1.0).abs() < 1e-6);
        assert!((alfa(1) - 0.9).abs() < 1e-6);
    }

    #[test]
    fn color_pinta_a_rampa_pela_intensidade_do_desfoque() {
        let t = tex("tex a 64 grid 1x1\nshape x = circle(r = 0.3)\nout c = color(blur(x, 8px), #FF0000@0, #FFFF00@1)\n");
        let folha = &desenhar(&t).unwrap()[0].1;
        // Centro: alfa cheia, então a cor é a última parada (amarelo).
        let centro = folha.px(32, 32);
        assert!(centro[1] > 200 && centro[3] as f64 / 255.0 > 0.8, "{centro:?}");
        // Borda do desfoque: primeiro pixel saindo do centro com alfa <= 0.3. Lá a cor fica
        // perto da primeira parada (vermelho) e a alfa é baixa, mas não zero.
        let borda = (33..64).map(|x| folha.px(x, 32)).find(|p| p[3] as f64 / 255.0 <= 0.3).expect("sem borda");
        let a = borda[3] as f64 / 255.0;
        assert!(borda[1] < 120 && a > 0.05 && a < 0.6, "{borda:?}");
    }

    #[test]
    fn cor_em_interpola_e_satura_nas_pontas() {
        let rampa = [(0.2, [0, 0, 0]), (0.6, [255, 255, 255])];
        assert_eq!(cor_em(&rampa, 0.0), [0.0; 3]);
        assert_eq!(cor_em(&rampa, 0.9), [1.0; 3]);
        let meio = cor_em(&rampa, 0.4);
        assert!(meio.iter().all(|c| (c - 0.5).abs() < 1e-6), "{meio:?}");
    }
}
