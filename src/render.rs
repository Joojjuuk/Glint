//! Rasterizador de CPU mínimo para a prévia: chão, caixas, triângulos e quads com textura.

use std::f64::consts::PI;

use crate::imagem::Imagem;

pub type V3 = [f64; 3];

pub fn soma(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn escala(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

pub fn norm(a: V3) -> V3 {
    escala(a, 1.0 / len(a))
}

pub struct Camera {
    pub pos: V3,
    pub alvo: V3,
    /// Campo de visão vertical, em graus.
    pub fov_y: f64,
    pub w: u32,
    pub h: u32,
}

impl Camera {
    /// Base da câmera: (frente, direita, cima, distância focal em pixels).
    fn base(&self) -> (V3, V3, V3, f64) {
        let frente = norm(sub(self.alvo, self.pos));
        let direita = norm(cross(frente, [0.0, 1.0, 0.0]));
        let cima = cross(direita, frente);
        let f = (self.h as f64 / 2.0) / (self.fov_y.to_radians() / 2.0).tan();
        (frente, direita, cima, f)
    }

    /// Projeta um ponto: (x_px, y_px, profundidade), y crescendo para baixo. None se atrás da câmera.
    pub fn projetar(&self, p: V3) -> Option<(f64, f64, f64)> {
        let (frente, direita, cima, f) = self.base();
        let d = sub(p, self.pos);
        let z = dot(d, frente);
        if z <= 0.05 {
            return None;
        }
        let x = self.w as f64 / 2.0 + f * dot(d, direita) / z;
        let y = self.h as f64 / 2.0 - f * dot(d, cima) / z;
        Some((x, y, z))
    }
}

/// Quadro de cor linear (0..1) e profundidade por pixel.
#[derive(Clone)]
pub struct Quadro {
    pub w: u32,
    pub h: u32,
    pub cor: Vec<[f32; 3]>,
    pub prof: Vec<f32>,
}

impl Quadro {
    pub fn novo(w: u32, h: u32, fundo: [f32; 3]) -> Quadro {
        let n = w as usize * h as usize;
        Quadro { w, h, cor: vec![fundo; n], prof: vec![f32::INFINITY; n] }
    }

    pub fn para_imagem(&self) -> Imagem {
        let rgba = self
            .cor
            .iter()
            .flat_map(|c| {
                let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                [b(c[0]), b(c[1]), b(c[2]), 255]
            })
            .collect();
        Imagem { w: self.w, h: self.h, rgba }
    }
}

/// Chão no plano y = altura, com grade de 4 studs.
pub fn chao(q: &mut Quadro, cam: &Camera, altura: f64) {
    const CINZA: [f32; 3] = [0.32, 0.33, 0.35];
    const LINHA: [f32; 3] = [0.40, 0.41, 0.43];
    let (frente, direita, cima, f) = cam.base();
    for py in 0..q.h {
        for px in 0..q.w {
            let dx = (px as f64 + 0.5 - q.w as f64 / 2.0) / f;
            let dy = (q.h as f64 / 2.0 - (py as f64 + 0.5)) / f;
            let dir = soma(frente, soma(escala(direita, dx), escala(cima, dy)));
            // dir·frente == 1, então o parâmetro t é também a profundidade.
            let t = (altura - cam.pos[1]) / dir[1];
            if t <= 0.0 {
                continue;
            }
            let i = (py * q.w + px) as usize;
            if t as f32 >= q.prof[i] {
                continue;
            }
            let p = soma(cam.pos, escala(dir, t));
            let gx = p[0] / 4.0;
            let gz = p[2] / 4.0;
            let dist = ((gx - gx.round()).abs().min((gz - gz.round()).abs())) * 4.0;
            q.cor[i] = if dist < 0.06 { LINHA } else { CINZA };
            q.prof[i] = t as f32;
        }
    }
}

/// Caixa alinhada aos eixos, opaca e sombreada por face.
pub fn caixa(q: &mut Quadro, cam: &Camera, centro: V3, tam: V3, cor: [f32; 3]) {
    caixa_material(q, cam, centro, tam, cor, 1.0, true);
}

/// Caixa com material. `opacidade` < 1 a deixa translúcida (sem escrever profundidade).
/// `sombreado` falso é Neon: cor chapada (🟡).
pub fn caixa_material(q: &mut Quadro, cam: &Camera, centro: V3, tam: V3, cor: [f32; 3], opacidade: f32, sombreado: bool) {
    let meio = escala(tam, 0.5);
    for a in 0..3 {
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        for s in [-1.0, 1.0] {
            let mut n = [0.0; 3];
            n[a] = s;
            let canto = |sb: f64, sc: f64| {
                let mut p = centro;
                p[a] += s * meio[a];
                p[b] += sb * meio[b];
                p[c] += sc * meio[c];
                p
            };
            let cantos = [canto(-1.0, -1.0), canto(1.0, -1.0), canto(1.0, 1.0), canto(-1.0, 1.0)];
            face(q, cam, cantos, n, sombra(cor, n, sombreado), opacidade);
        }
    }
}

/// Esfera, ou elipsoide com raio por eixo, em quads de 16 meridianos x 12 paralelos.
/// 🟡 Malha grosseira: a prévia não tem a esfera exata do Roblox. Sombreada por quad.
pub fn esfera(q: &mut Quadro, cam: &Camera, centro: V3, raio: V3, cor: [f32; 3], opacidade: f32, sombreado: bool) {
    const MERIDIANOS: usize = 16;
    const PARALELOS: usize = 12;
    if raio.iter().any(|r| *r <= 0.0) {
        return;
    }
    let ponto = |i: usize, j: usize| -> V3 {
        let th = PI * i as f64 / PARALELOS as f64;
        let ph = 2.0 * PI * (j % MERIDIANOS) as f64 / MERIDIANOS as f64;
        soma(centro, [raio[0] * th.sin() * ph.cos(), raio[1] * th.cos(), raio[2] * th.sin() * ph.sin()])
    };
    for i in 0..PARALELOS {
        for j in 0..MERIDIANOS {
            let cantos = [ponto(i, j), ponto(i, j + 1), ponto(i + 1, j + 1), ponto(i + 1, j)];
            let meio = escala(cantos.iter().fold([0.0; 3], |s, p| soma(s, *p)), 0.25);
            let n = norm(sub(meio, centro));
            face(q, cam, cantos, n, sombra(cor, n, sombreado), opacidade);
        }
    }
}

/// Cor de uma face: sombreada pela luz (de 0.55 a 1), ou chapada se `sombreado` é falso.
fn sombra(cor: [f32; 3], n: V3, sombreado: bool) -> [f32; 3] {
    if !sombreado {
        return cor;
    }
    let luz = norm([0.4, 1.0, 0.3]);
    let k = 0.55 + 0.45 * dot(n, luz).max(0.0) as f32;
    cor.map(|c| c * k)
}

/// Face de quatro cantos com normal externa `n`. Opaca: dois triângulos com teste de profundidade.
/// Translúcida: quad com mistura, sem escrever profundidade, e só se a câmera vê a face
/// (🟡: sem isso o interior de uma caixa translúcida soma várias vezes).
fn face(q: &mut Quadro, cam: &Camera, cantos: [V3; 4], n: V3, cor: [f32; 3], opacidade: f32) {
    if opacidade >= 1.0 {
        triangulo(q, cam, cantos[0], cantos[1], cantos[2], cor);
        triangulo(q, cam, cantos[0], cantos[2], cantos[3], cor);
    } else if dot(n, sub(cam.pos, cantos[0])) > 0.0 {
        quad_texturizado(q, cam, cantos, [[0.0; 2]; 4], &|_, _| [1.0; 4], cor, opacidade, 0.0);
    }
}

/// ColorCorrectionEffect 🟡, por pixel: (cor + Brightness), contraste em torno de 0.5 com (1 + Contrast),
/// saturação como lerp entre o cinza (luma) e a cor com (1 + Saturation), vezes TintColor; clamp.
pub fn correcao_cor(q: &mut Quadro, brilho: f32, contraste: f32, saturacao: f32, tom: [f32; 3]) {
    for c in q.cor.iter_mut() {
        let v = c.map(|x| (x + brilho - 0.5) * (1.0 + contraste) + 0.5);
        let luma = 0.299 * v[0] + 0.587 * v[1] + 0.114 * v[2];
        for k in 0..3 {
            c[k] = ((luma + (v[k] - luma) * (1.0 + saturacao)) * tom[k]).clamp(0.0, 1.0);
        }
    }
}

/// BloomEffect 🟡: pixels com luma > `limiar` formam o brilho; o brilho passa por um blur de caixa de raio
/// `raio` px (separável) e soma `intensidade` ao quadro; clamp.
pub fn bloom(q: &mut Quadro, limiar: f32, raio: usize, intensidade: f32) {
    let (w, h) = (q.w as usize, q.h as usize);
    let brilho: Vec<[f32; 3]> = q
        .cor
        .iter()
        .map(|c| if 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] > limiar { *c } else { [0.0; 3] })
        .collect();
    let borrado = desfoque(&desfoque(&brilho, w, h, raio, true), w, h, raio, false);
    for (c, b) in q.cor.iter_mut().zip(&borrado) {
        for k in 0..3 {
            c[k] = (c[k] + b[k] * intensidade).clamp(0.0, 1.0);
        }
    }
}

/// Média de caixa de raio `r` ao longo das linhas (horizontal) ou das colunas. Na borda, média só dos pixels que existem.
fn desfoque(src: &[[f32; 3]], w: usize, h: usize, r: usize, horizontal: bool) -> Vec<[f32; 3]> {
    let (comp, n) = if horizontal { (w, h) } else { (h, w) };
    let idx = |linha: usize, k: usize| if horizontal { linha * w + k } else { k * w + linha };
    let mut out = vec![[0.0; 3]; src.len()];
    for linha in 0..n {
        for k in 0..comp {
            let (lo, hi) = (k.saturating_sub(r), (k + r).min(comp - 1));
            let mut soma = [0.0f32; 3];
            for j in lo..=hi {
                let c = src[idx(linha, j)];
                for t in 0..3 {
                    soma[t] += c[t];
                }
            }
            let cnt = (hi - lo + 1) as f32;
            out[idx(linha, k)] = soma.map(|s| s / cnt);
        }
    }
    out
}

/// Triângulo opaco com teste de profundidade. Triângulo com vértice atrás da câmera é descartado.
pub fn triangulo(q: &mut Quadro, cam: &Camera, a: V3, b: V3, c: V3, cor: [f32; 3]) {
    let Some(pv) = projetar_todos(cam, [a, b, c]) else { return };
    let (w, h) = (q.w, q.h);
    tri_pixels(pv, w, h, |i, l| {
        let z = 1.0 / (0..3).map(|k| l[k] / pv[k].2).sum::<f64>();
        if (z as f32) < q.prof[i] {
            q.cor[i] = cor;
            q.prof[i] = z as f32;
        }
    });
}

/// Quad com textura, sem escrever profundidade. `tex` dá o RGBA (0..1) em (u, v); o alfa do texel vezes
/// `opacidade` é a cobertura. A cor do pixel é `cor * texel` por canal (🟡 doc: Color se aplica à textura;
/// multiplicação a confirmar no Studio).
/// Mistura: normal = dst*(1-a) + c*a; aditiva = dst + c*a; resultado = normal*(1-e) + aditiva*e, com e = `emissao` em 0..1.
/// 🟡 Emissão negativa escurece e satura: res = normal - |e|*a*(dst*(1-c) + 0.12), cortado em 0..1, sem limite em |e|.
/// Medido no Studio (2026-12-08, sparkles_main, Color (255,80,20), parede (60,65,77)): LE 1 centro (221,135,98),
/// LE 0 centro (182,54,13), LE -1 centro (159,16,0), meio (105,4,0), halo (67,15,7). O G do fundo 65 vira 4.
// ponytail: a mistura do Roblox não é pública; esta fórmula é uma aproximação a calibrar contra o Studio.
pub fn quad_texturizado(
    q: &mut Quadro,
    cam: &Camera,
    cantos: [V3; 4],
    uv: [[f64; 2]; 4],
    tex: &dyn Fn(f64, f64) -> [f32; 4],
    cor: [f32; 3],
    opacidade: f32,
    emissao: f32,
) {
    let Some(pc) = projetar_todos(cam, cantos) else { return };
    let (w, h) = (q.w, q.h);
    // A diagonal 0-2 cai na borda dos dois triângulos. A máscara garante que cada pixel seja misturado
    // no máximo uma vez, sem depender de igualdade exata em ponto flutuante. Custa w*h bytes por quad: aceitável para a prévia.
    let mut tocado = vec![false; q.cor.len()];
    for t in [[0, 1, 2], [0, 2, 3]] {
        let pv = t.map(|k| pc[k]);
        let uvs = t.map(|k| uv[k]);
        tri_pixels(pv, w, h, |i, l| {
            if tocado[i] {
                return;
            }
            let inv = (0..3).map(|k| l[k] / pv[k].2).sum::<f64>();
            let z = 1.0 / inv;
            if (z as f32) >= q.prof[i] {
                return;
            }
            tocado[i] = true;
            // Correção de perspectiva: interpola uv/z e 1/z, depois divide.
            let u = (0..3).map(|k| l[k] * uvs[k][0] / pv[k].2).sum::<f64>() / inv;
            let v = (0..3).map(|k| l[k] * uvs[k][1] / pv[k].2).sum::<f64>() / inv;
            let t = tex(u, v);
            let a = (t[3] * opacidade).clamp(0.0, 1.0);
            // 🟡 doc: Color se aplica à textura; multiplicação a confirmar no Studio.
            let c = [cor[0] * t[0], cor[1] * t[1], cor[2] * t[2]];
            let dst = q.cor[i];
            let mut res = [0.0f32; 3];
            for k in 0..3 {
                let normal = dst[k] * (1.0 - a) + c[k] * a;
                res[k] = if emissao < 0.0 {
                    (normal - (-emissao) * a * (dst[k] * (1.0 - c[k]) + 0.12)).clamp(0.0, 1.0)
                } else {
                    let aditiva = dst[k] + c[k] * a;
                    normal * (1.0 - emissao) + aditiva * emissao
                };
            }
            q.cor[i] = res;
        });
    }
}

fn projetar_todos<const N: usize>(cam: &Camera, ps: [V3; N]) -> Option<[(f64, f64, f64); N]> {
    let mut out = [(0.0, 0.0, 0.0); N];
    for (o, p) in out.iter_mut().zip(ps) {
        *o = cam.projetar(p)?;
    }
    Some(out)
}

/// Percorre os pixels cujo centro está dentro do triângulo (coordenadas de tela), borda incluída
/// com tolerância fixa para que aresta compartilhada não deixe buraco. Chama `f(índice, pesos baricêntricos)`.
/// Quem precisa de "uma vez só" deve deduplicar por máscara, não por esta função.
fn tri_pixels(v: [(f64, f64, f64); 3], w: u32, h: u32, mut f: impl FnMut(usize, [f64; 3])) {
    const EPS_BORDA: f64 = 1e-9;
    let [(x0, y0, _), (x1, y1, _), (x2, y2, _)] = v;
    let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
    if area.abs() < 1e-12 {
        return;
    }
    let minx = x0.min(x1).min(x2).floor().max(0.0) as i64;
    let maxx = x0.max(x1).max(x2).ceil().min(w as f64 - 1.0) as i64;
    let miny = y0.min(y1).min(y2).floor().max(0.0) as i64;
    let maxy = y0.max(y1).max(y2).ceil().min(h as f64 - 1.0) as i64;
    for py in miny..=maxy {
        for px in minx..=maxx {
            let (cx, cy) = (px as f64 + 0.5, py as f64 + 0.5);
            let l1 = ((cx - x0) * (y2 - y0) - (x2 - x0) * (cy - y0)) / area;
            let l2 = ((x1 - x0) * (cy - y0) - (cx - x0) * (y1 - y0)) / area;
            let l0 = 1.0 - l1 - l2;
            let l = [l0, l1, l2];
            if l.iter().any(|&k| k < -EPS_BORDA) {
                continue;
            }
            f((py as u32 * w + px as u32) as usize, [l0, l1, l2]);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const FUNDO: [f32; 3] = [0.2, 0.2, 0.2];

    fn cam_frente() -> Camera {
        Camera { pos: [0.0, 0.0, 10.0], alvo: [0.0, 0.0, 0.0], fov_y: 60.0, w: 100, h: 100 }
    }

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn projetar_alvo_no_centro() {
        let (x, y, z) = cam_frente().projetar([0.0, 0.0, 0.0]).unwrap();
        assert!(perto(x, 50.0) && perto(y, 50.0) && perto(z, 10.0));
    }

    #[test]
    fn projetar_atras_da_camera_e_none() {
        assert!(cam_frente().projetar([0.0, 0.0, 20.0]).is_none());
    }

    #[test]
    fn chao_metade_de_baixo_cinza_e_topo_com_fundo() {
        let cam = Camera { pos: [0.0, 5.0, 12.0], alvo: [0.0, 1.0, -3.0], fov_y: 60.0, w: 100, h: 100 };
        let mut q = Quadro::novo(100, 100, FUNDO);
        chao(&mut q, &cam, 0.0);
        // O horizonte fica em y ≈ 26,9: as linhas 0 a 26 estão acima dele.
        for y in 0..27 {
            for x in 0..100 {
                assert_eq!(q.cor[y * 100 + x], FUNDO, "pixel {x},{y}");
            }
        }
        for y in 27..100 {
            for x in 0..100 {
                let c = q.cor[y * 100 + x];
                assert!(c == [0.32, 0.33, 0.35] || c == [0.40, 0.41, 0.43], "pixel {x},{y}: {c:?}");
            }
        }
    }

    #[test]
    fn caixa_na_frente_esconde_o_chao() {
        let cam = Camera { pos: [0.0, 5.0, 12.0], alvo: [0.0, 0.0, 0.0], fov_y: 60.0, w: 100, h: 100 };
        let mut q = Quadro::novo(100, 100, FUNDO);
        // Caixa primeiro: só o teste de profundidade impede o chão (desenhado depois) de sobrescrevê-la.
        caixa(&mut q, &cam, [0.0, 1.0, 0.0], [2.0, 2.0, 2.0], [1.0, 0.0, 0.0]);
        chao(&mut q, &cam, 0.0);
        // Raio do pixel (50,50) (centro em 50,5; 50,5) atinge a face da frente da caixa (z = 1).
        let (frente, direita, cima, f) = cam.base();
        let dir = soma(frente, soma(escala(direita, 0.5 / f), escala(cima, -0.5 / f)));
        let z_caixa = (1.0 - cam.pos[2]) / dir[2];
        let luz = norm([0.4, 1.0, 0.3]);
        let k = 0.55 + 0.45 * dot([0.0, 0.0, 1.0], luz).max(0.0) as f32;
        let c = q.cor[50 * 100 + 50];
        let p = q.prof[50 * 100 + 50];
        assert!((c[0] - k).abs() < 1e-5 && c[1] == 0.0 && c[2] == 0.0, "centro deveria ser a caixa, veio {c:?}");
        assert!((p as f64 - z_caixa).abs() < 1e-4, "profundidade {p} != caixa {z_caixa}");
    }

    #[test]
    fn quad_com_opacidade_na_diagonal_mistura_uma_vez() {
        let cantos = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Quadro::novo(100, 100, [0.0; 3]);
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| [1.0; 4], [1.0; 3], 0.5, 0.0);
        // Pixels (k, 99-k) estão sobre a diagonal 0-2 do quad: devem receber 0.5 uma única vez (não 0.75).
        for k in 42..58 {
            let c = q.cor[(99 - k) * 100 + k];
            assert!((c[0] - 0.5).abs() < 1e-6, "diagonal ({k},{}) tocada {c:?}", 99 - k);
        }
    }

    /// Ponto do mundo que cai na coordenada de tela (x, y) no plano z = 0, para `cam_frente`.
    fn tela_no_plano_z0(x: f64, y: f64) -> V3 {
        let f = 50.0 / 30f64.to_radians().tan();
        [(x - 50.0) * 10.0 / f, (50.0 - y) * 10.0 / f, 0.0]
    }

    #[test]
    fn quad_assimetrico_com_diagonal_em_centros_mistura_uma_vez() {
        // Quad assimétrico; a diagonal 0-2 é y = x e passa por todos os centros (k+0.5, k+0.5).
        let cantos = [(10.5, 10.5), (80.5, 20.5), (90.5, 90.5), (30.5, 70.5)].map(|(x, y)| tela_no_plano_z0(x, y));
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Quadro::novo(100, 100, [0.0; 3]);
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| [1.0; 4], [1.0; 3], 0.5, 0.0);
        // Mistura dupla daria 0.75.
        for c in &q.cor {
            assert!(c[0] == 0.0 || c[0] == 0.5, "mistura repetida: {c:?}");
        }
        for k in 15..85 {
            assert_eq!(q.cor[k * 100 + k][0], 0.5, "diagonal ({k},{k}) sem mistura");
        }
    }

    #[test]
    fn quad_nao_plano_em_perspectiva_mistura_uma_vez() {
        let cantos = [[-1.3, -0.7, 0.0], [1.1, -1.2, -2.0], [0.9, 1.4, -0.5], [-1.2, 0.8, 1.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Quadro::novo(100, 100, [0.0; 3]);
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| [1.0; 4], [1.0; 3], 0.5, 0.0);
        // Dupla mistura na diagonal daria 0.75.
        for c in &q.cor {
            assert!(c[0] == 0.0 || c[0] == 0.5, "mistura repetida: {c:?}");
        }
        assert!(q.cor.iter().any(|c| c[0] == 0.5), "quad não pintou nenhum pixel");
    }

    #[test]
    fn quad_texturizado_pinta_de_branco() {
        let cantos = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Quadro::novo(100, 100, FUNDO);
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| [1.0; 4], [1.0; 3], 1.0, 0.0);
        assert_eq!(q.cor[50 * 100 + 50], [1.0, 1.0, 1.0]);
        assert_eq!(q.cor[0], FUNDO);
        // Não escreve profundidade.
        assert!(q.prof[50 * 100 + 50].is_infinite());
    }

    #[test]
    fn quad_texturizado_respeita_profundidade_da_cena() {
        let cantos = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Quadro::novo(100, 100, FUNDO);
        q.prof[50 * 100 + 50] = 1.0; // algo mais perto já está ali
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| [1.0; 4], [1.0; 3], 1.0, 0.0);
        assert_eq!(q.cor[50 * 100 + 50], FUNDO);
    }

    #[test]
    fn caixa_translucida_nao_escreve_profundidade() {
        let mut q = Quadro::novo(100, 100, FUNDO);
        caixa_material(&mut q, &cam_frente(), [0.0; 3], [2.0; 3], [1.0, 0.0, 0.0], 0.5, true);
        assert!(q.prof.iter().all(|p| p.is_infinite()));
        // O centro é misturado com o fundo, não pintado.
        let c = q.cor[50 * 100 + 50];
        assert!(c[0] > FUNDO[0] && c[1] < FUNDO[1], "centro {c:?}");
    }

    #[test]
    fn bloom_aumenta_brilho_perto_de_pixel_branco() {
        let mut q = Quadro::novo(20, 20, [0.2; 3]);
        q.cor[10 * 20 + 10] = [1.0; 3];
        bloom(&mut q, 0.9, 3, 0.5);
        let perto = q.cor[10 * 20 + 12][0];
        assert!(perto > 0.2 + 1e-4, "perto do branco {perto}");
        // Longe do pixel branco (fora do raio), nada muda.
        assert_eq!(q.cor[0][0], 0.2);
    }

    #[test]
    fn quad_aditivo_soma_a_cor() {
        let cantos = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Quadro::novo(100, 100, [0.5, 0.5, 0.5]);
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| [1.0; 4], [0.5, 0.0, 0.0], 1.0, 1.0);
        assert_eq!(q.cor[50 * 100 + 50], [1.0, 0.5, 0.5]);
    }

    #[test]
    fn emissao_negativa_escurece_e_satura() {
        let cantos = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let fundo = [60.0 / 255.0, 65.0 / 255.0, 77.0 / 255.0];
        let cor = [1.0, 80.0 / 255.0, 20.0 / 255.0];
        let mut q = Quadro::novo(100, 100, fundo);
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| [1.0; 4], cor, 1.0, -1.0);
        let c = q.cor[50 * 100 + 50];
        assert!(c[1] < 0.1 && c[0] > 0.5, "LE -1 deveria escurecer e saturar, veio {c:?}");
    }

    #[test]
    fn emissao_zero_e_mistura_normal() {
        let cantos = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let fundo = [60.0 / 255.0, 65.0 / 255.0, 77.0 / 255.0];
        let cor = [1.0, 80.0 / 255.0, 20.0 / 255.0];
        let mut q = Quadro::novo(100, 100, fundo);
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| [1.0; 4], cor, 0.5, 0.0);
        let c = q.cor[50 * 100 + 50];
        for k in 0..3 {
            let esperado = fundo[k] * 0.5 + cor[k] * 0.5;
            assert!((c[k] - esperado).abs() < 1e-6, "canal {k}: {} != {esperado}", c[k]);
        }
    }

    #[test]
    fn quad_textura_vermelha_sai_vermelha() {
        let cantos = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Quadro::novo(100, 100, [0.5; 3]);
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| [1.0, 0.0, 0.0, 1.0], [1.0; 3], 1.0, 0.0);
        let c = q.cor[50 * 100 + 50];
        assert!((c[0] - 1.0).abs() <= 0.01 && c[1].abs() <= 0.01 && c[2].abs() <= 0.01, "centro {c:?}");
    }
}
