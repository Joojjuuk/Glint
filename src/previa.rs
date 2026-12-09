//! Prévia visual: roda a simulação numa cena genérica (chão, boneco de caixas, alvo) e
//! gera quadros, folha, GIF e números de cobertura.
//!
//! Cena genérica, não é medida do Roblox. Os pontos marcados 🟡 são aproximações a calibrar no Studio.

use std::collections::HashMap;
use std::path::Path;

use crate::format::{Effect, Object};
use crate::image::Image;
use crate::referencia;
use crate::render::{self, Camera, Quadro, V3, cross, dot, escala, len, norm, soma, sub};
use crate::sim::{self, Emitter, BeamDraw, Particle, Point, TrailMark, Sim};

/// Quadros da prévia: imagem, tempo de cada um (s) e fração da tela coberta por partículas.
/// `vivas` é a contagem de partículas vivas por quadro. `pico` é o índice do quadro de maior
/// cobertura, e `mascara_pico` são os pixels que ele altera em relação à cena base.
pub struct Saida {
    pub quadros: Vec<Image>,
    pub tempos: Vec<f64>,
    pub cobertura: Vec<f64>,
    pub vivas: Vec<usize>,
    pub pico: usize,
    pub mascara_pico: Vec<bool>,
    /// Cena sem efeito: a referência de "o que é efeito" para `medir`.
    pub base: Image,
}

/// Canal de um pixel conta como efeito se difere da cena base em mais de 24/255.
const LIMIAR_EFEITO: i16 = 24;
const FUNDO: [f32; 3] = [0.55, 0.62, 0.72];
const FUNDO_ESCURO: [f32; 3] = [0.06, 0.05, 0.06];
const CHAO_Y: f64 = -3.0;
/// Caixa do alvo da cena: é também o Adornee do Highlight.
const ALVO_CENTRO: V3 = [0.0, 0.0, -10.0];
const ALVO_TAM: V3 = [2.0, 5.0, 2.0];

/// Como a prévia enquadra a cena. `Default` é o enquadramento de sempre.
#[derive(Clone, Copy)]
pub struct Enquadre {
    pub pos: V3,
    pub alvo: V3,
    /// Campo de visão vertical, em graus.
    pub fov_y: f64,
    /// escuro: arena noturna dos vídeos de referência.
    pub escuro: bool,
}

impl Default for Enquadre {
    fn default() -> Self {
        Enquadre { pos: [2.5, 4.0, 6.0], alvo: [0.0, 1.5, -3.5], fov_y: 70.0, escuro: false }
    }
}

pub fn simular(e: &Effect, texturas: &HashMap<String, Image>, dur: f64, fps: f64, w: u32, h: u32, enq: Enquadre) -> Saida {
    let cam = Camera { pos: enq.pos, alvo: enq.alvo, fov_y: enq.fov_y, w, h };
    let (base, chao) = cena_base(&cam, enq.escuro);
    for aviso in nao_simulados(e) {
        println!("{aviso}");
    }
    let mut sim = Sim::new(e);
    // Direção de emissão base de cada emissor (a prop não fica no Emissor de sim.rs).
    // Girada pelo Attachment pai, como a velocidade das partículas em sim.rs.
    let dirs: HashMap<String, V3> = e
        .objects
        .iter()
        .filter(|o| o.class_name == "ParticleEmitter")
        .map(|o| (o.name.clone(), sim::rotate(sim.emitter(&o.name).rotation, direcao_base(o))))
        .collect();
    let dt = 1.0 / fps;
    let n = (dur * fps).round() as usize;
    let mut s = Saida {
        quadros: Vec::with_capacity(n),
        tempos: Vec::with_capacity(n),
        cobertura: Vec::with_capacity(n),
        vivas: Vec::with_capacity(n),
        pico: 0,
        mascara_pico: Vec::new(),
        base: base.para_imagem(),
    };
    let mut melhor = -1.0;
    for i in 0..n {
        if i > 0 {
            sim.step(dt);
        }
        s.vivas.push(sim.alive().len());
        let mut q = Quadro { w, h, cor: base.cor.clone(), prof: base.prof.clone() };
        luzes(&mut q, &chao, &sim.lights());
        // Cobertura igual à de antes das Parts: só luzes, fitas e partículas sobre a cena base.
        // Quadro à parte, para Part parada não contar como efeito. Custa refazer fitas e partículas.
        let mut so_efeitos = q.clone();
        efeitos(&mut so_efeitos, &cam, &sim, texturas, &dirs);
        let mascara = mascara(&base, &so_efeitos);
        let c = mascara.iter().filter(|m| **m).count() as f64 / mascara.len() as f64;
        s.cobertura.push(c);
        // Pico: o primeiro quadro de maior cobertura (mesmo critério de `numeros`).
        if c > melhor {
            melhor = c;
            s.pico = i;
            s.mascara_pico = mascara;
        }
        partes(&mut q, &cam, &sim);
        destaques(&mut q, &cam, &sim);
        efeitos(&mut q, &cam, &sim, texturas, &dirs);
        // Efeitos de tela por último: mexem em todos os pixels.
        telas(&mut q, &sim);
        s.quadros.push(q.para_imagem());
        s.tempos.push(i as f64 * dt);
    }
    s
}

/// Fitas e partículas: o que a cobertura mede (e que vai por cima das Parts).
fn efeitos(q: &mut Quadro, cam: &Camera, sim: &Sim, texturas: &HashMap<String, Image>, dirs: &HashMap<String, V3>) {
    fitas(q, cam, sim, texturas);
    particulas(q, cam, sim, texturas, dirs);
}

/// 🔴 Decal e FileMesh não são simulados: a prévia avisa no stdout uma vez por chamada e segue.
fn nao_simulados(e: &Effect) -> Vec<&'static str> {
    let mut avisos = Vec::new();
    if e.objects.iter().any(|o| o.class_name == "Decal") {
        avisos.push("🔴 Decal não simulado na prévia");
    }
    // Mesma leitura de MeshType que a Part usa em sim.rs: SpecialMesh filho da Part, com paleta.
    let arquivo = e.objects.iter().filter(|o| o.class_name == "Part").any(|o| sim::mesh_type(e, o).as_deref() == Some("FileMesh"));
    if arquivo {
        avisos.push("🔴 FileMesh não simulado na prévia (desenhado como caixa)");
    }
    avisos
}

/// Parts: opacas primeiro (escrevem profundidade); translúcidas depois, de trás para frente.
/// Caixa, ou esfera com SpecialMesh Sphere. Material Neon fica sem sombra (🟡).
fn partes(q: &mut Quadro, cam: &Camera, sim: &Sim) {
    let (frente, _, _) = eixos(cam);
    let profundidade = |p: &sim::PartDraw| dot(sub(p.pos, cam.pos), frente);
    let mut lista: Vec<&sim::PartDraw> = sim.parts().iter().collect();
    lista.sort_by(|a, b| (a.transparency > 0.0).cmp(&(b.transparency > 0.0)).then(profundidade(b).total_cmp(&profundidade(a))));
    for p in lista {
        let cor = p.color.map(|c| c as f32 / 255.0);
        let opacidade = (1.0 - p.transparency).clamp(0.0, 1.0) as f32;
        match p.shape {
            sim::Shape::Box => render::caixa_material(q, cam, p.pos, p.size, cor, opacidade, !p.neon),
            sim::Shape::Sphere => {
                // Raio = menor lado do Size / 2, vezes a Scale do SpecialMesh (🟡).
                let raio = p.size.iter().fold(f64::INFINITY, |m, x| m.min(*x)) / 2.0;
                render::esfera(q, cam, p.pos, p.scale.map(|s| raio * s), cor, opacidade, !p.neon);
            }
        }
    }
}

/// Highlight 🟡: o alvo da cena é o único Adornee. Onde o alvo está mais perto que o já desenhado,
/// a silhueta leva FillColor com FillTransparency, e uma borda de 2 px leva OutlineColor.
/// DepthMode não é lido: vale sempre como AlwaysOnTop.
fn destaques(q: &mut Quadro, cam: &Camera, sim: &Sim) {
    let (w, h) = (q.w as i64, q.h as i64);
    for d in sim.highlights().iter().filter(|d| d.active) {
        // Silhueta do alvo sozinho: onde ele aparece na tela.
        let mut silhueta = Quadro::novo(q.w, q.h, [0.0; 3]);
        render::caixa_material(&mut silhueta, cam, ALVO_CENTRO, ALVO_TAM, [0.0; 3], 1.0, false);
        let dentro = |x: i64, y: i64| {
            x >= 0 && y >= 0 && x < w && y < h && silhueta.prof[(y * w + x) as usize].is_finite()
        };
        let cor_de = |c: [u8; 3]| c.map(|x| x as f32 / 255.0);
        let (fundo, a_fundo) = (cor_de(d.fill_color), (1.0 - d.fill_transparency).clamp(0.0, 1.0) as f32);
        let (contorno, a_contorno) = (cor_de(d.outline_color), (1.0 - d.outline_transparency).clamp(0.0, 1.0) as f32);
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                if !dentro(x, y) || silhueta.prof[i] > q.prof[i] + 1e-4 {
                    continue;
                }
                let borda = (-2..=2).any(|dy| (-2..=2).any(|dx| !dentro(x + dx, y + dy)));
                let (c, a) = if borda { (contorno, a_contorno) } else { (fundo, a_fundo) };
                for k in 0..3 {
                    q.cor[i][k] = q.cor[i][k] * (1.0 - a) + c[k] * a;
                }
            }
        }
    }
}

/// Efeitos de tela 🟡, depois do quadro pronto. Só valem com Enabled.
/// ColorCorrection: cor + Brightness, contraste, saturação e TintColor. Bloom: raio = Size / 4 px.
fn telas(q: &mut Quadro, sim: &Sim) {
    for c in sim.colors().iter().filter(|c| c.active) {
        let tom = c.tint.map(|x| x as f32 / 255.0);
        render::correcao_cor(q, c.brightness as f32, c.contrast as f32, c.saturation as f32, tom);
    }
    for b in sim.blooms().iter().filter(|b| b.active) {
        let raio = (b.size / 4.0).round().max(0.0) as usize;
        render::bloom(q, b.threshold as f32, raio, b.intensity as f32);
    }
}

/// Cena sem partículas nem luzes, desenhada uma vez. Devolve também os pixels de chão visíveis
/// com o ponto do mundo de cada um (para as luzes).
fn cena_base(cam: &Camera, escuro: bool) -> (Quadro, Vec<(usize, V3)>) {
    let mut q = Quadro::novo(cam.w, cam.h, if escuro { FUNDO_ESCURO } else { FUNDO });
    render::chao(&mut q, cam, CHAO_Y);
    let prof_chao = q.prof.clone();
    if escuro {
        for i in (0..q.cor.len()).filter(|&i| prof_chao[i].is_finite()) {
            q.cor[i] = q.cor[i].map(|c| c * 0.25);
        }
    }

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
    render::caixa(&mut q, cam, ALVO_CENTRO, ALVO_TAM, [0.45, 0.12, 0.12]);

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

/// 🟡 Luz pontual: soma ao chão cor*brilho*0.06*max(0, 1 - dist/alcance).
/// 🟡 1 ponto medido: a prévia ficava ~2,6× mais forte.
fn luzes(q: &mut Quadro, chao: &[(usize, V3)], luzes: &[(V3, [f32; 3], f64, f64)]) {
    for &(pos, cor, brilho, alcance) in luzes {
        if alcance <= 0.0 {
            continue;
        }
        for &(i, p) in chao {
            let d = len(sub(p, pos));
            let k = (brilho.max(0.0) * 0.06 * (1.0 - d / alcance).max(0.0)) as f32;
            for c in 0..3 {
                q.cor[i][c] += cor[c] * k;
            }
        }
    }
}

/// Vetor unitário da prop `EmissionDirection` (padrão Top), como o match de `sim::fonte`.
fn direcao_base(o: &Object) -> V3 {
    let txt = o.props.iter().find(|p| p.name == "EmissionDirection").map_or("Top", |p| p.value.trim());
    match txt {
        "Bottom" => [0.0, -1.0, 0.0],
        "Front" => [0.0, 0.0, -1.0],
        "Back" => [0.0, 0.0, 1.0],
        "Right" => [1.0, 0.0, 0.0],
        "Left" => [-1.0, 0.0, 0.0],
        _ => [0.0, 1.0, 0.0], // Top
    }
}

/// Fitas: Beam (se Enabled) e Trail. Desenhadas antes das partículas.
fn fitas(q: &mut Quadro, cam: &Camera, sim: &Sim, texturas: &HashMap<String, Image>) {
    for f in sim.beams().iter().filter(|f| f.active) {
        desenhar_feixe(q, cam, sim, f, texturas);
    }
    for r in sim.trails() {
        desenhar_rastro(q, cam, r);
    }
}

/// 🟡 Bézier cúbica da doc: P0 = A0, P1 = A0 + X0*CurveSize0, P2 = A1 - X1*CurveSize1, P3 = A1.
/// X0 e X1 são os eixos X (RightVector) dos Attachments, já girados pela rot.
fn bezier(a0: V3, a1: V3, x0: V3, x1: V3, curva: [f64; 2], t: f64) -> V3 {
    let p1 = soma(a0, escala(x0, curva[0]));
    let p2 = sub(a1, escala(x1, curva[1]));
    let u = 1.0 - t;
    std::array::from_fn(|k| {
        u.powi(3) * a0[k] + 3.0 * u * u * t * p1[k] + 3.0 * u * t * t * p2[k] + t.powi(3) * a1[k]
    })
}

/// Beam: `segmentos` quads ao longo da bézier de A0 a A1, com largura de Width0 a Width1.
/// 🟡 O lado do quad é perpendicular à tangente e à direção da câmera (FaceCamera do banco).
/// 🟡 Cor e transparência são as do ponto médio de cada quad.
fn desenhar_feixe(q: &mut Quadro, cam: &Camera, sim: &Sim, f: &BeamDraw, texturas: &HashMap<String, Image>) {
    let (a0, a1) = (sim.position(&f.att0), sim.position(&f.att1));
    let (x0, x1) = (sim.axis_x(&f.att0), sim.axis_x(&f.att1));
    let n = f.segments;
    let pontos: Vec<V3> = (0..=n).map(|i| bezier(a0, a1, x0, x1, f.curve, i as f64 / n as f64)).collect();
    // Comprimento acumulado ao longo da curva, para o UV de Wrap e Static.
    let mut acumulado = vec![0.0; n + 1];
    for i in 0..n {
        acumulado[i + 1] = acumulado[i] + len(sub(pontos[i + 1], pontos[i]));
    }
    let comp_tex = f.texture_length.max(1e-9);
    // u ao longo do comprimento; Stretch leva t (0..1) a TextureLength. TextureSpeed vale em ciclos/s.
    let deslocamento = f.texture_speed * sim.now();
    let u_de = |i: usize| -> f64 {
        let base = if f.mode == "Stretch" { i as f64 / n as f64 * comp_tex } else { acumulado[i] / comp_tex };
        base + deslocamento
    };

    // Sem textura, branco opaco (linha sólida na cor da fita). Com textura, u e v repetem, como o atlas das partículas.
    let img = f.texture.as_ref().and_then(|k| texturas.get(k));
    let texel = |u: f64, v: f64| -> [f32; 4] {
        match img {
            Some(im) => {
                let x = ((u.rem_euclid(1.0) * im.w as f64) as u32).min(im.w - 1);
                let y = ((v.rem_euclid(1.0) * im.h as f64) as u32).min(im.h - 1);
                im.px(x, y).map(|c| c as f32 / 255.0)
            }
            None => [1.0; 4],
        }
    };

    for i in 0..n {
        let (p, s) = (pontos[i], pontos[i + 1]);
        let tang = sub(s, p);
        let lado = |ponto: V3| perp(tang, sub(cam.pos, ponto));
        let (lp, ls) = (lado(p), lado(s));
        let largura = |k: usize| f.width[0] + (f.width[1] - f.width[0]) * k as f64 / n as f64;
        let (wp, ws) = (largura(i) / 2.0, largura(i + 1) / 2.0);
        let cantos = [sub(p, escala(lp, wp)), soma(p, escala(lp, wp)), soma(s, escala(ls, ws)), sub(s, escala(ls, ws))];
        let (ua, ub) = (u_de(i), u_de(i + 1));
        let uv = [[ua, 0.0], [ua, 1.0], [ub, 1.0], [ub, 0.0]];
        let tm = (i as f64 + 0.5) / n as f64;
        let (cor, emissao) = mistura_luz(f.light_emission, f.brightness, sim::eval_color(&f.color, tm));
        let opacidade = (1.0 - sim::eval_seq(&f.transparency, &[], tm)).clamp(0.0, 1.0) as f32;
        render::quad_texturizado(q, cam, cantos, uv, &texel, cor, opacidade, emissao);
    }
}

/// Trail 🟡: um quad por par de pontos seguidos. Cada ponto é a fita entre A0 e A1,
/// centrada no meio, com largura |A1 - A0| * WidthScale (pela idade / Lifetime).
fn desenhar_rastro(q: &mut Quadro, cam: &Camera, r: &TrailMark) {
    let vida = r.life.max(1e-9);
    let t_de = |p: &Point| (p.age / vida).clamp(0.0, 1.0);
    let borda = |p: &Point| -> (V3, V3) {
        let meio = escala(soma(p.a0, p.a1), 0.5);
        let meia = escala(sub(p.a1, p.a0), sim::eval_seq(&r.width_scale, &[], t_de(p)) * 0.5);
        (sub(meio, meia), soma(meio, meia))
    };
    for par in r.points.windows(2) {
        let (p, s) = (&par[0], &par[1]);
        let (lp, rp) = borda(p);
        let (ls, rs) = borda(s);
        let tm = (t_de(p) + t_de(s)) / 2.0;
        let cor = sim::eval_color(&r.color, tm);
        let opacidade = (1.0 - sim::eval_seq(&r.transparency, &[], tm)).clamp(0.0, 1.0) as f32;
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        render::quad_texturizado(q, cam, [lp, rp, rs, ls], uv, &|_, _| [1.0; 4], cor, opacidade, 0.0);
    }
}

/// Desenha as partículas de trás para frente (maior profundidade primeiro).
fn particulas(q: &mut Quadro, cam: &Camera, sim: &Sim, texturas: &HashMap<String, Image>, dirs: &HashMap<String, V3>) {
    let (frente, _, _) = eixos(cam);
    let profundidade = |p: &Particle| dot(sub(p.pos, cam.pos), frente);
    let mut vivas: Vec<&Particle> = sim.alive().iter().collect();
    vivas.sort_by(|a, b| profundidade(b).total_cmp(&profundidade(a)));
    for p in vivas {
        let dir = dirs.get(&p.emitter).copied().expect("emissor da partícula");
        desenhar_particula(q, cam, sim.emitter(&p.emitter), p, texturas, dir);
    }
}

fn desenhar_particula(
    q: &mut Quadro,
    cam: &Camera,
    em: &Emitter,
    p: &Particle,
    texturas: &HashMap<String, Image>,
    dir_base: V3,
) {
    let t = (p.age / p.life).clamp(0.0, 1.0);
    let tamanho = sim::eval_seq(&em.size, &p.env_size, t);
    let opacidade = (1.0 - sim::eval_seq(&em.transparency, &p.env_transparency, t)).clamp(0.0, 1.0) as f32;
    let (cor, emissao) = mistura_luz(em.light_emission, em.brightness, sim::eval_color(&em.color, t));
    // 🟡 Squash ao longo da vida, com envelope como Size. s > 0 estreita a largura (×(1 - s)) e alonga a altura
    // (×(1 + 0.25 s)); s < 0 faz o contrário (largura ×(1 + 0.25|s|), altura ×(1 - |s|)). Medido: s = 0.5 deu largura
    // 0.44× e altura 1.12×. s é limitado a -1..1 para a altura não inverter.
    let s = sim::eval_seq(&em.squash, &p.env_squash, t).clamp(-1.0, 1.0);
    let (fw, fh) = if s >= 0.0 { (1.0 - s, 1.0 + 0.25 * s) } else { (1.0 + 0.25 * -s, 1.0 + s) };

    // Flipbook: grade (c, l), n quadros. OneShot para em t; Loop repete pela taxa mínima.
    let (c, l) = (em.grid.0.max(1), em.grid.1.max(1));
    let n = c * l;
    let quadro = if em.flip_mode == "OneShot" {
        ((t * n as f64).floor() as u32).min(n - 1)
    } else {
        ((p.age * em.flip_fps.0).floor() as i64).rem_euclid(n as i64) as u32
    };
    let (du, dv) = (1.0 / c as f64, 1.0 / l as f64);
    let (u0, v0) = ((quadro % c) as f64 * du, (quadro / c) as f64 * dv);
    // Ordem dos cantos: inferior-esq., inferior-dir., superior-dir., superior-esq.
    let uv = [[u0, v0 + dv], [u0 + du, v0 + dv], [u0 + du, v0], [u0, v0]];

    // Textura do emissor (atlas inteiro), RGBA; sem ela, círculo suave branco dentro da célula.
    let img = em.texture.as_ref().and_then(|k| texturas.get(k));
    let texel = |u: f64, v: f64| -> [f32; 4] {
        match img {
            Some(im) => {
                let x = ((u * im.w as f64).floor().max(0.0) as u32).min(im.w - 1);
                let y = ((v * im.h as f64).floor().max(0.0) as u32).min(im.h - 1);
                im.px(x, y).map(|c| c as f32 / 255.0)
            }
            None => {
                let d = ((u * c as f64).fract() - 0.5).hypot((v * l as f64).fract() - 0.5);
                [1.0, 1.0, 1.0, (1.0 - 2.0 * d).clamp(0.0, 1.0) as f32]
            }
        }
    };

    // Orientação. Parado, a velocidade cai para a direção de emissão base (EmissionDirection).
    let para_cam = norm(sub(cam.pos, p.pos));
    let centro = soma(p.pos, escala(para_cam, em.zoffset));
    let velocidade = len(p.vel);
    let dir_vel = if velocidade > 1e-9 { escala(p.vel, 1.0 / velocidade) } else { dir_base };
    // 🟢 medido: lado = 2·Size (Size 4 mediu 8 studs de lado).
    let meio = tamanho;
    let rot = (p.rot0 + p.rotvel * p.age).to_radians();
    let (_, direita, cima) = eixos(cam);
    // O squash age nos meios-lados antes da rotação: e1 é sempre a largura, e2 a altura.
    let (hw, hh) = (meio * fw, meio * fh);
    let cantos = match em.orientation.as_str() {
        "VelocityPerpendicular" => {
            let e1 = perp(dir_vel, [1.0, 0.0, 0.0]);
            quad(centro, e1, cross(dir_vel, e1), (hw, hh), rot)
        }
        // Lado voltado para a câmera; o comprimento vai ao longo da velocidade (fator 2, 🟡).
        "VelocityParallel" => quad(centro, perp(dir_vel, para_cam), dir_vel, (hw, 2.0 * hh), 0.0),
        "FacingCameraWorldUp" => quad(centro, direita, [0.0, 1.0, 0.0], (hw, hh), 0.0),
        _ => quad(centro, direita, cima, (hw, hh), rot), // FacingCamera
    };

    render::quad_texturizado(q, cam, cantos, uv, &texel, cor, opacidade, emissao);
}

/// Brightness multiplica a cor em espaço linear, com qualquer LightEmission, cortada em 1
/// (🟢 medido: cinza 0,5 com Brightness 3 e LightEmission 0 mediu 207/255 no Studio).
/// O peso da mistura aditiva é a própria emissão, cortada em 1 para cima. 🟡 Emissão negativa passa
/// sem corte e escurece em `quad_texturizado`.
fn mistura_luz(emissao: f64, brilho: f64, cor: [f32; 3]) -> ([f32; 3], f32) {
    let b = brilho.max(0.0) as f32;
    let cor = cor.map(|c| srgb(linear(c) * b).min(1.0));
    (cor, emissao.min(1.0) as f32)
}

/// sRGB → linear, fórmula IEC 61966-2-1.
fn linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Linear → sRGB, fórmula IEC 61966-2-1 (inversa de `linear`).
fn srgb(l: f32) -> f32 {
    if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }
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

/// Pixels cuja cor mudou mais de 0.08 (soma dos canais) em relação à cena base.
fn mascara(base: &Quadro, q: &Quadro) -> Vec<bool> {
    base.cor
        .iter()
        .zip(&q.cor)
        .map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f32>() > 0.08)
        .collect()
}

/// Quadros reduzidos (vizinho mais próximo, fator `escala`) numa grade, com 2 px pretos de separação.
pub fn folha(s: &Saida, colunas: u32, escala: f64) -> Image {
    let (w0, h0) = s.quadros.first().map_or((0, 0), |q| (q.w, q.h));
    let cw = ((w0 as f64 * escala).round() as u32).max(1);
    let ch = ((h0 as f64 * escala).round() as u32).max(1);
    let colunas = colunas.max(1);
    let linhas = (s.quadros.len() as u32).div_ceil(colunas).max(1);
    let (w, h) = (colunas * cw + (colunas - 1) * 2, linhas * ch + (linhas - 1) * 2);
    let mut out = Image { w, h, rgba: [0, 0, 0, 255].repeat((w * h) as usize) };
    for (i, q) in s.quadros.iter().enumerate() {
        let i = i as u32;
        let (x0, y0) = ((i % colunas) * (cw + 2), (i / colunas) * (ch + 2));
        for y in 0..ch {
            for x in 0..cw {
                let sx = (((x as f64 + 0.5) * w0 as f64 / cw as f64) as u32).min(w0 - 1);
                let sy = (((y as f64 + 0.5) * h0 as f64 / ch as f64) as u32).min(h0 - 1);
                out.put(x0 + x, y0 + y, q.px(sx, sy));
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

/// Impressão digital da prévia, com as mesmas métricas de `referencia::medir`. O efeito é o pixel
/// que difere da cena base (`s.base`) em mais de 24/255 em algum canal.
pub fn medir(s: &Saida, fps: f64) -> Vec<referencia::QuadroRef> {
    let (w, h) = (s.base.w as usize, s.base.h as usize);
    let base = rgb_de(&s.base);
    s.quadros
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let rgb = rgb_de(q);
            let m: Vec<bool> = base
                .chunks_exact(3)
                .zip(rgb.chunks_exact(3))
                .map(|(a, b)| (0..3).any(|k| (a[k] as i16 - b[k] as i16).abs() > LIMIAR_EFEITO))
                .collect();
            referencia::quadro_ref(&rgb, &m, w, h, i as f64 / fps)
        })
        .collect()
}

/// RGB de uma imagem RGBA (sem alfa).
fn rgb_de(img: &Image) -> Vec<u8> {
    img.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect()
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

    const SLASH: &str = include_str!("../examples/slash.glint");

    fn saida_slash() -> Saida {
        let e = crate::format::parse(SLASH).expect("slash.glint lê");
        simular(&e, &HashMap::new(), 0.6, 30.0, 160, 90, Enquadre::default())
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

    const FEIXE: &str = "effect t\nAttachment a on root at (0, 1.5, -3)\nAttachment b on root at (0, 1.5, -8)\nBeam f in a { Attachment0 = a, Attachment1 = b }\n";

    fn cobertura_max(fonte: &str) -> f64 {
        let e = crate::format::parse(fonte).expect("lê");
        simular(&e, &HashMap::new(), 0.1, 30.0, 160, 90, Enquadre::default()).cobertura.iter().copied().fold(0.0, f64::max)
    }

    #[test]
    fn beam_aparece_e_some_com_enabled_false() {
        assert!(cobertura_max(FEIXE) > 0.0);
        let desligado = format!("{FEIXE}timeline {{\n0.00 set f.Enabled = false\n}}\n");
        assert_eq!(cobertura_max(&desligado), 0.0);
    }

    fn quadros(fonte: &str) -> Saida {
        simular(&crate::format::parse(fonte).expect("lê"), &HashMap::new(), 0.1, 30.0, 160, 90, Enquadre::default())
    }

    fn pixels_iguais(s: &Saida, cor: [u8; 4]) -> usize {
        s.quadros[0].rgba.chunks(4).filter(|p| *p == cor).count()
    }

    #[test]
    fn part_esfera_neon_aparece() {
        let s = quadros("effect t\nPart p on root at (0, 5, -4) { Size = (2, 2, 2), Material = Neon, Color = #00FF00 }\nSpecialMesh m in p { MeshType = Sphere }\n");
        // Neon é cor chapada: o verde puro tem que aparecer sem sombra.
        assert!(pixels_iguais(&s, [0, 255, 0, 255]) > 0);
    }

    #[test]
    fn textura_vermelha_de_emissor_sai_vermelha() {
        let fonte = "effect t\nAttachment a on root at (0, 1.5, -3)\nParticleEmitter p in a { Texture = \"red\", Rate = 50, Lifetime = 1, Color = #FFFFFF, Size = 2 }\n";
        let mut texturas = HashMap::new();
        texturas.insert("red".to_string(), Image { w: 8, h: 8, rgba: [255, 0, 0, 255].repeat(64) });
        let s = simular(&crate::format::parse(fonte).expect("lê"), &texturas, 0.3, 30.0, 160, 90, Enquadre::default());
        let vermelho = s.quadros.iter().flat_map(|q| q.rgba.chunks(4)).any(|p| p[0] > 127 && p[1] < 51);
        assert!(vermelho, "nenhum pixel vermelho na prévia");
    }

    #[test]
    fn highlight_muda_cor_do_alvo() {
        let sem = quadros("effect t\nAttachment a on root\n");
        let com = quadros("effect t\nHighlight h on target { FillColor = #00FF00, FillTransparency = 0 }\n");
        assert_eq!(pixels_iguais(&sem, [0, 255, 0, 255]), 0);
        assert!(pixels_iguais(&com, [0, 255, 0, 255]) > 0, "alvo não ficou verde");
    }

    #[test]
    fn color_correction_saturacao_menos_um_deixa_cinza() {
        let s = quadros("effect t\nColorCorrectionEffect color on camera { Saturation = -1 }\n");
        for q in &s.quadros {
            for p in q.rgba.chunks(4) {
                assert!(p[0] == p[1] && p[1] == p[2], "pixel colorido {p:?}");
            }
        }
        // Sem o efeito, a cena tem cor (o alvo é avermelhado).
        let colorida = quadros("effect t\nAttachment a on root\n");
        assert!(colorida.quadros[0].rgba.chunks(4).any(|p| p[0] != p[1]));
    }

    fn avisos(fonte: &str) -> Vec<&'static str> {
        nao_simulados(&crate::format::parse(fonte).expect("lê"))
    }

    #[test]
    fn decal_e_filemesh_avisam_que_nao_sao_simulados() {
        let decal = avisos("effect t\nPart p on root\nDecal d in p { Transparency = 0.5 }\n");
        assert_eq!(decal, ["🔴 Decal não simulado na prévia"]);
        let arquivo = avisos("effect t\nPart p on root\nSpecialMesh m in p { MeshType = FileMesh }\n");
        assert_eq!(arquivo, ["🔴 FileMesh não simulado na prévia (desenhado como caixa)"]);
        // FileMesh solto (fora de Part) não é desenhado como Part, então não avisa.
        assert!(avisos("effect t\nAttachment a on root\nSpecialMesh m in a { MeshType = FileMesh }\n").is_empty());
        // Esfera e caixa são simuladas: sem aviso.
        assert!(avisos("effect t\nPart p on root\nSpecialMesh m in p { MeshType = Sphere }\n").is_empty());
    }

    #[test]
    fn part_parada_nao_conta_como_cobertura() {
        // Sem fitas nem partículas, a cobertura é zero em todo quadro, mesmo com a Part na tela.
        let s = quadros("effect t\nPart p on root at (0, 5, -4) { Size = (2, 2, 2), Material = Neon, Color = #00FF00 }\n");
        assert!(s.quadros[0].rgba.chunks(4).any(|p| p == [0, 255, 0, 255]), "Part não apareceu");
        assert!(s.cobertura.iter().all(|c| *c == 0.0), "cobertura {:?}", s.cobertura);
    }

    #[test]
    fn bezier_com_curva_zero_e_reta() {
        let (a0, a1) = ([0.0, 1.5, -3.0], [0.0, 1.5, -8.0]);
        let x = [1.0, 0.0, 0.0];
        for i in 0..=10 {
            let p = bezier(a0, a1, x, x, [0.0, 0.0], i as f64 / 10.0);
            assert!(len(cross(sub(p, a0), sub(a1, a0))) < 1e-9, "fora da reta em t={i}/10: {p:?}");
        }
        // Com curva, o ponto em t = 0.25 sai da reta (P1 empurra para +X e P2 para -X).
        let p = bezier(a0, a1, x, x, [2.0, 2.0], 0.25);
        assert!(len(cross(sub(p, a0), sub(a1, a0))) > 1.0, "curva reta em {p:?}");
    }

    #[test]
    fn bezier_segue_o_eixo_x_girado() {
        // Com X girado para +Y, P1 e P2 saem para cima: a curva passa acima da reta (y > 0).
        let (a0, a1) = ([0.0; 3], [0.0, 0.0, -5.0]);
        let y = [0.0, 1.0, 0.0];
        let p = bezier(a0, a1, y, y, [2.0, 2.0], 0.25);
        assert!(p[1] > 0.5, "não seguiu o eixo girado: {p:?}");
    }

    #[test]
    fn brilho_multiplica_em_linear_sem_emissao() {
        let (cor, peso) = mistura_luz(0.0, 3.0, [0.5; 3]);
        for c in cor {
            assert!((c - 0.83).abs() <= 0.01, "canal {c}");
        }
        assert_eq!(peso, 0.0);
        // Brilho 1 não muda a cor, com ou sem emissão.
        for emissao in [0.0, 1.0] {
            let (cor, _) = mistura_luz(emissao, 1.0, [0.2, 0.5, 0.9]);
            for (c, o) in cor.iter().zip([0.2, 0.5, 0.9]) {
                assert!((c - o).abs() < 1e-4, "{c} != {o}");
            }
        }
    }

    /// Quadro com mais pixels da cor dada (a partícula ainda não existe no quadro 0).
    fn quadro_de_pico(s: &Saida, cor: [u8; 4]) -> &Image {
        s.quadros.iter().max_by_key(|q| q.rgba.chunks(4).filter(|p| *p == cor).count()).expect("sem quadros")
    }

    /// Largura e altura, em pixels, da caixa que envolve os pixels da cor dada no quadro de pico.
    fn caixa_da_cor(s: &Saida, cor: [u8; 4]) -> (u32, u32) {
        let im = quadro_de_pico(s, cor);
        let pts: Vec<(u32, u32)> = im.rgba.chunks(4).enumerate().filter(|(_, p)| *p == cor).map(|(i, _)| (i as u32 % im.w, i as u32 / im.w)).collect();
        let x0 = pts.iter().map(|p| p.0).min().expect("cor ausente");
        let x1 = pts.iter().map(|p| p.0).max().expect("cor ausente");
        let y0 = pts.iter().map(|p| p.1).min().expect("cor ausente");
        let y1 = pts.iter().map(|p| p.1).max().expect("cor ausente");
        (x1 - x0 + 1, y1 - y0 + 1)
    }

    /// Um emissor de partículas paradas (Speed 0) com textura vermelha cheia, de Size 2 e o Squash dado.
    fn saida_de_emissor_com_squash(squash: &str) -> (Saida, u32, u32) {
        let extra = if squash.is_empty() { String::new() } else { format!(", Squash = {squash}") };
        // Na frente do boneco (que está na origem), para a oclusão não cortar a caixa.
        let fonte = format!("effect t\nAttachment a on root at (0, 1.5, 3)\nParticleEmitter p in a {{ Texture = \"red\", Rate = 50, Lifetime = 1, Speed = 0, Color = #FFFFFF, Size = 2{extra} }}\n");
        let mut texturas = HashMap::new();
        texturas.insert("red".to_string(), Image { w: 8, h: 8, rgba: [255, 0, 0, 255].repeat(64) });
        let s = simular(&crate::format::parse(&fonte).expect("lê"), &texturas, 0.1, 30.0, 160, 90, Enquadre::default());
        let (w, h) = caixa_da_cor(&s, [255, 0, 0, 255]);
        (s, w, h)
    }

    #[test]
    fn squash_positivo_estreita_a_particula() {
        let (_, w, h) = saida_de_emissor_com_squash("0.5");
        assert!((w as f64 / h as f64) < 0.7, "caixa {w}x{h}");
    }

    #[test]
    fn sem_squash_particula_e_quadrada_e_cheia() {
        let (s, w, h) = saida_de_emissor_com_squash("");
        let ratio = w as f64 / h as f64;
        assert!((0.8..=1.25).contains(&ratio), "caixa {w}x{h}");
        let cheios = quadro_de_pico(&s, [255, 0, 0, 255]).rgba.chunks(4).filter(|p| *p == [255, 0, 0, 255]).count() as u32;
        assert_eq!(cheios, w * h, "textura quadrada não cheia em {w}x{h}");
    }

    /// Luminância média da cena base (sem efeito), de 0 a 1.
    fn luminancia_base(enq: Enquadre) -> f64 {
        let s = simular(&crate::format::parse("effect t\n").expect("lê"), &HashMap::new(), 0.1, 30.0, 160, 90, enq);
        let soma: f64 = s.base.rgba.chunks(4).map(|p| 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64).sum();
        soma / (s.base.rgba.len() / 4) as f64 / 255.0
    }

    #[test]
    fn fundo_escuro_fica_escuro_e_claro_fica_claro() {
        let escuro = luminancia_base(Enquadre { escuro: true, ..Enquadre::default() });
        let claro = luminancia_base(Enquadre::default());
        assert!(escuro < 0.15, "escuro {escuro}");
        assert!(claro > 0.3, "claro {claro}");
    }

    #[test]
    fn camera_diferente_muda_a_cena_base() {
        let padrao = simular(&crate::format::parse("effect t\n").expect("lê"), &HashMap::new(), 0.1, 30.0, 160, 90, Enquadre::default());
        let outra = Enquadre { pos: [0.0, 3.0, 8.0], alvo: [0.0, 1.5, -3.0], fov_y: 60.0, ..Enquadre::default() };
        let s = simular(&crate::format::parse("effect t\n").expect("lê"), &HashMap::new(), 0.1, 30.0, 160, 90, outra);
        assert_ne!(padrao.base.rgba, s.base.rgba);
    }
}
