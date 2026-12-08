//! Prévia visual: roda a simulação numa cena genérica (chão, boneco de caixas, alvo) e
//! gera quadros, folha, GIF e números de cobertura.
//!
//! Cena genérica, não é medida do Roblox. Os pontos marcados 🟡 são aproximações a calibrar no Studio.

// A CLI ainda não chama esta API; ela só é usada pelos testes até a tarefa de comando.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::Path;

use crate::formato::{Efeito, Objeto};
use crate::imagem::Imagem;
use crate::render::{self, Camera, Quadro, V3, cross, dot, escala, len, norm, soma, sub};
use crate::sim::{self, Emissor, Particula, Sim};

/// Quadros da prévia: imagem, tempo de cada um (s) e fração da tela coberta por partículas.
pub struct Saida {
    pub quadros: Vec<Imagem>,
    pub tempos: Vec<f64>,
    pub cobertura: Vec<f64>,
}

const FUNDO: [f32; 3] = [0.55, 0.62, 0.72];
const CHAO_Y: f64 = -3.0;

pub fn simular(e: &Efeito, texturas: &HashMap<String, Imagem>, dur: f64, fps: f64, w: u32, h: u32) -> Saida {
    let cam = Camera { pos: [0.0, 5.0, 12.0], alvo: [0.0, 1.0, -3.0], fov_y: 70.0, w, h };
    let (base, chao) = cena_base(&cam);
    let mut sim = Sim::nova(e);
    // Direção de emissão base de cada emissor (a prop não fica no Emissor de sim.rs).
    let dirs: HashMap<String, V3> =
        e.objetos.iter().filter(|o| o.classe == "ParticleEmitter").map(|o| (o.nome.clone(), direcao_base(o))).collect();
    let dt = 1.0 / fps;
    let n = (dur * fps).round() as usize;
    let mut s = Saida { quadros: Vec::with_capacity(n), tempos: Vec::with_capacity(n), cobertura: Vec::with_capacity(n) };
    for i in 0..n {
        if i > 0 {
            sim.passo(dt);
        }
        let mut q = Quadro { w, h, cor: base.cor.clone(), prof: base.prof.clone() };
        luzes(&mut q, &chao, &sim.luzes());
        particulas(&mut q, &cam, &sim, texturas, &dirs);
        s.cobertura.push(cobertura(&base, &q));
        s.quadros.push(q.para_imagem());
        s.tempos.push(i as f64 * dt);
    }
    s
}

/// Cena sem partículas nem luzes, desenhada uma vez. Devolve também os pixels de chão visíveis
/// com o ponto do mundo de cada um (para as luzes).
fn cena_base(cam: &Camera) -> (Quadro, Vec<(usize, V3)>) {
    let mut q = Quadro::novo(cam.w, cam.h, FUNDO);
    render::chao(&mut q, cam, CHAO_Y);
    let prof_chao = q.prof.clone();

    // Boneco R6 de caixas: medidas aproximadas, não do Roblox.
    let cinza = [0.78, 0.78, 0.80];
    render::caixa(&mut q, cam, [0.0, 0.0, 0.0], [2.0, 2.0, 1.0], cinza); // tronco
    render::caixa(&mut q, cam, [0.0, 1.5, 0.0], [1.2, 1.0, 1.2], cinza); // cabeça
    for x in [-1.5, 1.5] {
        render::caixa(&mut q, cam, [x, 0.0, 0.0], [1.0, 2.0, 1.0], cinza); // braços
    }
    for x in [-0.5, 0.5] {
        render::caixa(&mut q, cam, [x, -2.0, 0.0], [1.0, 2.0, 1.0], cinza); // pernas
    }
    // Alvo.
    render::caixa(&mut q, cam, [0.0, 0.0, -10.0], [2.0, 5.0, 2.0], [0.45, 0.12, 0.12]);

    // Chão visível: o teste de profundidade do chão ainda vale (prof não mudou por caixa na frente).
    let mut chao = Vec::new();
    for i in 0..q.prof.len() {
        if !prof_chao[i].is_finite() || q.prof[i] != prof_chao[i] {
            continue;
        }
        let dir = raio(cam, (i % cam.w as usize) as u32, (i / cam.w as usize) as u32);
        let t = (CHAO_Y - cam.pos[1]) / dir[1];
        if t > 0.0 {
            chao.push((i, soma(cam.pos, escala(dir, t))));
        }
    }
    (q, chao)
}

/// Base da câmera: (frente, direita, cima). Mesma convenção de `render::Camera`.
fn eixos(cam: &Camera) -> (V3, V3, V3) {
    let frente = norm(sub(cam.alvo, cam.pos));
    let direita = norm(cross(frente, [0.0, 1.0, 0.0]));
    (frente, direita, cross(direita, frente))
}

/// Raio que passa pelo centro do pixel (px, py). Tem componente 1 na frente.
fn raio(cam: &Camera, px: u32, py: u32) -> V3 {
    let (frente, direita, cima) = eixos(cam);
    let f = (cam.h as f64 / 2.0) / (cam.fov_y.to_radians() / 2.0).tan();
    let dx = (px as f64 + 0.5 - cam.w as f64 / 2.0) / f;
    let dy = (cam.h as f64 / 2.0 - (py as f64 + 0.5)) / f;
    soma(frente, soma(escala(direita, dx), escala(cima, dy)))
}

/// 🟡 Luz pontual: soma ao chão cor*brilho*0.15*max(0, 1 - dist/alcance).
fn luzes(q: &mut Quadro, chao: &[(usize, V3)], luzes: &[(V3, [f32; 3], f64, f64)]) {
    for &(pos, cor, brilho, alcance) in luzes {
        if alcance <= 0.0 {
            continue;
        }
        for &(i, p) in chao {
            let d = len(sub(p, pos));
            let k = (brilho.max(0.0) * 0.15 * (1.0 - d / alcance).max(0.0)) as f32;
            for c in 0..3 {
                q.cor[i][c] += cor[c] * k;
            }
        }
    }
}

/// Vetor unitário da prop `EmissionDirection` (padrão Top), como o match de `sim::fonte`.
fn direcao_base(o: &Objeto) -> V3 {
    let txt = o.props.iter().find(|p| p.nome == "EmissionDirection").map_or("Top", |p| p.valor.trim());
    match txt {
        "Bottom" => [0.0, -1.0, 0.0],
        "Front" => [0.0, 0.0, -1.0],
        "Back" => [0.0, 0.0, 1.0],
        "Right" => [1.0, 0.0, 0.0],
        "Left" => [-1.0, 0.0, 0.0],
        _ => [0.0, 1.0, 0.0], // Top
    }
}

/// Desenha as partículas de trás para frente (maior profundidade primeiro).
fn particulas(q: &mut Quadro, cam: &Camera, sim: &Sim, texturas: &HashMap<String, Imagem>, dirs: &HashMap<String, V3>) {
    let (frente, _, _) = eixos(cam);
    let profundidade = |p: &Particula| dot(sub(p.pos, cam.pos), frente);
    let mut vivas: Vec<&Particula> = sim.vivas().iter().collect();
    vivas.sort_by(|a, b| profundidade(b).total_cmp(&profundidade(a)));
    for p in vivas {
        let dir = dirs.get(&p.emissor).copied().expect("emissor da partícula");
        desenhar_particula(q, cam, sim.emissor(&p.emissor), p, texturas, dir);
    }
}

fn desenhar_particula(
    q: &mut Quadro,
    cam: &Camera,
    em: &Emissor,
    p: &Particula,
    texturas: &HashMap<String, Imagem>,
    dir_base: V3,
) {
    let t = (p.idade / p.vida).clamp(0.0, 1.0);
    let tamanho = sim::avaliar_seq(&em.tamanho, &p.env_size, t);
    let opacidade = (1.0 - sim::avaliar_seq(&em.transp, &p.env_transp, t)).clamp(0.0, 1.0) as f32;
    let mut cor = sim::avaliar_cor(&em.cor, t);
    if em.emissao_luz > 0.0 {
        let brilho = em.brilho.max(1.0) as f32;
        cor = cor.map(|c| c * brilho);
    }
    // LightEmission (0..1) é o peso da mistura aditiva.
    let aditivo = em.emissao_luz.clamp(0.0, 1.0) as f32;

    // Flipbook: grade (c, l), n quadros. OneShot para em t; Loop repete pela taxa mínima.
    let (c, l) = (em.grade.0.max(1), em.grade.1.max(1));
    let n = c * l;
    let quadro = if em.modo_flip == "OneShot" {
        ((t * n as f64).floor() as u32).min(n - 1)
    } else {
        ((p.idade * em.fps_flip.0).floor() as i64).rem_euclid(n as i64) as u32
    };
    let (du, dv) = (1.0 / c as f64, 1.0 / l as f64);
    let (u0, v0) = ((quadro % c) as f64 * du, (quadro / c) as f64 * dv);
    // Ordem dos cantos: inferior-esq., inferior-dir., superior-dir., superior-esq.
    let uv = [[u0, v0 + dv], [u0 + du, v0 + dv], [u0 + du, v0], [u0, v0]];

    // Alfa: a textura do emissor (atlas inteiro); sem ela, círculo suave dentro da célula.
    let img = em.textura.as_ref().and_then(|k| texturas.get(k));
    let alfa = |u: f64, v: f64| -> f32 {
        match img {
            Some(im) => {
                let x = ((u * im.w as f64).floor().max(0.0) as u32).min(im.w - 1);
                let y = ((v * im.h as f64).floor().max(0.0) as u32).min(im.h - 1);
                im.alfa(x, y) as f32 / 255.0
            }
            None => {
                let d = ((u * c as f64).fract() - 0.5).hypot((v * l as f64).fract() - 0.5);
                (1.0 - 2.0 * d).clamp(0.0, 1.0) as f32
            }
        }
    };

    // Orientação. Parado, a velocidade cai para a direção de emissão base (EmissionDirection).
    let para_cam = norm(sub(cam.pos, p.pos));
    let centro = soma(p.pos, escala(para_cam, em.zoffset));
    let velocidade = len(p.vel);
    let dir_vel = if velocidade > 1e-9 { escala(p.vel, 1.0 / velocidade) } else { dir_base };
    let meio = tamanho / 2.0;
    let rot = (p.rot0 + p.rotvel * p.idade).to_radians();
    let (_, direita, cima) = eixos(cam);
    let cantos = match em.orientacao.as_str() {
        "VelocityPerpendicular" => {
            let e1 = perp(dir_vel, [1.0, 0.0, 0.0]);
            quad(centro, e1, cross(dir_vel, e1), (meio, meio), rot)
        }
        // Lado voltado para a câmera; o comprimento vai ao longo da velocidade (fator 2, 🟡).
        "VelocityParallel" => quad(centro, perp(dir_vel, para_cam), dir_vel, (meio, 2.0 * meio), 0.0),
        "FacingCameraWorldUp" => quad(centro, direita, [0.0, 1.0, 0.0], (meio, meio), 0.0),
        _ => quad(centro, direita, cima, (meio, meio), rot), // FacingCamera
    };

    render::quad_texturizado(q, cam, cantos, uv, &alfa, cor, opacidade, aditivo);
}

/// Quad centrado em `c` com meios-lados (hw, hh) ao longo de e1 e e2, girado por `ang` (rad) no plano.
fn quad(c: V3, e1: V3, e2: V3, (hw, hh): (f64, f64), ang: f64) -> [V3; 4] {
    let (s, co) = ang.sin_cos();
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| {
        let (x, y) = (x * hw, y * hh);
        let (a, b) = (x * co - y * s, x * s + y * co);
        soma(c, soma(escala(e1, a), escala(e2, b)))
    })
}

/// Unitário perpendicular a `a`, tirado do produto vetorial com `b`. Se `b` é paralelo, tenta outros eixos.
fn perp(a: V3, b: V3) -> V3 {
    for r in [b, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]] {
        let c = cross(a, r);
        if len(c) > 1e-9 {
            return norm(c);
        }
    }
    [0.0; 3]
}

/// Fração dos pixels cuja cor mudou mais de 0.08 (soma dos canais) em relação à cena base.
fn cobertura(base: &Quadro, q: &Quadro) -> f64 {
    let n = base
        .cor
        .iter()
        .zip(&q.cor)
        .filter(|(a, b)| (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f32>() > 0.08)
        .count();
    n as f64 / base.cor.len() as f64
}

/// Quadros reduzidos (vizinho mais próximo, fator `escala`) numa grade, com 2 px pretos de separação.
pub fn folha(s: &Saida, colunas: u32, escala: f64) -> Imagem {
    let (w0, h0) = s.quadros.first().map_or((0, 0), |q| (q.w, q.h));
    let cw = ((w0 as f64 * escala).round() as u32).max(1);
    let ch = ((h0 as f64 * escala).round() as u32).max(1);
    let colunas = colunas.max(1);
    let linhas = (s.quadros.len() as u32).div_ceil(colunas).max(1);
    let (w, h) = (colunas * cw + (colunas - 1) * 2, linhas * ch + (linhas - 1) * 2);
    let mut out = Imagem { w, h, rgba: [0, 0, 0, 255].repeat((w * h) as usize) };
    for (i, q) in s.quadros.iter().enumerate() {
        let i = i as u32;
        let (x0, y0) = ((i % colunas) * (cw + 2), (i / colunas) * (ch + 2));
        for y in 0..ch {
            for x in 0..cw {
                let sx = (((x as f64 + 0.5) * w0 as f64 / cw as f64) as u32).min(w0 - 1);
                let sy = (((y as f64 + 0.5) * h0 as f64 / ch as f64) as u32).min(h0 - 1);
                out.por(x0 + x, y0 + y, q.px(sx, sy));
            }
        }
    }
    out
}

/// Grava GIF animado em loop, com paleta por quadro. Delay = 100/fps centésimos.
pub fn gif(s: &Saida, caminho: &Path, fps: f64) -> Result<(), String> {
    if s.quadros.is_empty() {
        return Err("sem quadros para o GIF".into());
    }
    if let Some(pasta) = caminho.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(pasta).map_err(|e| format!("não consegui criar {}: {e}", pasta.display()))?;
    }
    let arq = std::fs::File::create(caminho).map_err(|e| format!("não consegui criar {}: {e}", caminho.display()))?;
    let (w, h) = (s.quadros[0].w as u16, s.quadros[0].h as u16);
    let mut enc = ::gif::Encoder::new(arq, w, h, &[]).map_err(|e| e.to_string())?;
    enc.set_repeat(::gif::Repeat::Infinite).map_err(|e| e.to_string())?;
    for q in &s.quadros {
        let mut rgba = q.rgba.clone();
        let mut frame = ::gif::Frame::from_rgba_speed(w, h, &mut rgba, 10);
        frame.delay = (100.0 / fps).round() as u16;
        enc.write_frame(&frame).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Resumo de uma linha: pico de cobertura, quando ocorre e quanto sobra no último quadro.
pub fn numeros(s: &Saida) -> String {
    if s.cobertura.is_empty() {
        return "sem quadros".into();
    }
    let (i, pico) = s
        .cobertura
        .iter()
        .copied()
        .enumerate()
        .fold((0, f64::MIN), |acc, (i, c)| if c > acc.1 { (i, c) } else { acc });
    let t = s.tempos[i];
    let dt = if s.tempos.len() > 1 { s.tempos[1] - s.tempos[0] } else { 0.0 };
    let dur = s.tempos.len() as f64 * dt;
    let marca = if t <= 0.25 * dur && pico > 0.005 { ", 1º quarto ✓" } else { ", fora do 1º quarto" };
    let fim = s.cobertura[s.cobertura.len() - 1];
    format!("pico {:.0}% da tela (t={t:.2} s{marca}) · sobra no fim {:.1}%", pico * 100.0, fim * 100.0)
}

#[cfg(test)]
mod testes {
    use super::*;

    const SLASH: &str = include_str!("../exemplos/slash.glint");

    fn saida_slash() -> Saida {
        let e = crate::formato::ler(SLASH).expect("slash.glint lê");
        simular(&e, &HashMap::new(), 0.6, 30.0, 160, 90)
    }

    #[test]
    fn simula_18_quadros_com_cobertura() {
        let s = saida_slash();
        assert_eq!(s.quadros.len(), 18);
        assert_eq!(s.tempos.len(), 18);
        assert_eq!(s.cobertura.len(), 18);
        let maxima = s.cobertura.iter().copied().fold(0.0, f64::max);
        assert!(maxima > 0.0);
        assert!(s.cobertura[17] < maxima, "último {} máximo {maxima}", s.cobertura[17]);
    }

    #[test]
    fn folha_seis_colunas_com_separacao() {
        let f = folha(&saida_slash(), 6, 1.0);
        assert_eq!(f.w, 6 * 160 + 5 * 2);
    }

    #[test]
    fn gif_grava_cabecalho() {
        let pasta = std::env::temp_dir().join(format!("glint-previa-{}", std::process::id()));
        let caminho = pasta.join("slash.gif");
        gif(&saida_slash(), &caminho, 30.0).expect("grava");
        let bytes = std::fs::read(&caminho).expect("existe");
        assert!(bytes.starts_with(b"GIF8"));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn numeros_tem_pico() {
        assert!(numeros(&saida_slash()).contains("pico"));
    }
}
