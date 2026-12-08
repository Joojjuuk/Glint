//! Rasterizador de CPU mínimo para a prévia: chão, caixas, triângulos e quads com textura.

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

/// Caixa alinhada aos eixos, sombreada por face.
pub fn caixa(q: &mut Quadro, cam: &Camera, centro: V3, tam: V3, cor: [f32; 3]) {
    let meio = escala(tam, 0.5);
    let luz = norm([0.4, 1.0, 0.3]);
    for a in 0..3 {
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        for s in [-1.0, 1.0] {
            let mut n = [0.0; 3];
            n[a] = s;
            let k = 0.55 + 0.45 * dot(n, luz).max(0.0) as f32;
            let sombra = [cor[0] * k, cor[1] * k, cor[2] * k];
            let canto = |sb: f64, sc: f64| {
                let mut p = centro;
                p[a] += s * meio[a];
                p[b] += sb * meio[b];
                p[c] += sc * meio[c];
                p
            };
            let (p0, p1, p2, p3) = (canto(-1.0, -1.0), canto(1.0, -1.0), canto(1.0, 1.0), canto(-1.0, 1.0));
            triangulo(q, cam, p0, p1, p2, sombra);
            triangulo(q, cam, p0, p2, p3, sombra);
        }
    }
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

/// Quad com textura de alfa, sem escrever profundidade. `tex` dá o alfa em (u, v).
/// Mistura: normal = dst*(1-a) + cor*a; aditiva = dst + cor*a; resultado = normal*(1-aditivo) + aditiva*aditivo.
// ponytail: a mistura do Roblox não é pública; esta fórmula é uma aproximação a calibrar contra o Studio.
pub fn quad_texturizado(
    q: &mut Quadro,
    cam: &Camera,
    cantos: [V3; 4],
    uv: [[f64; 2]; 4],
    tex: &dyn Fn(f64, f64) -> f32,
    cor: [f32; 3],
    opacidade: f32,
    aditivo: f32,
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
            let a = (tex(u, v) as f32 * opacidade).clamp(0.0, 1.0);
            let dst = q.cor[i];
            let mut res = [0.0f32; 3];
            for k in 0..3 {
                let normal = dst[k] * (1.0 - a) + cor[k] * a;
                let aditiva = dst[k] + cor[k] * a;
                res[k] = normal * (1.0 - aditivo) + aditiva * aditivo;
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
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| 1.0, [1.0; 3], 0.5, 0.0);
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
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| 1.0, [1.0; 3], 0.5, 0.0);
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
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| 1.0, [1.0; 3], 0.5, 0.0);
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
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| 1.0, [1.0; 3], 1.0, 0.0);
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
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| 1.0, [1.0; 3], 1.0, 0.0);
        assert_eq!(q.cor[50 * 100 + 50], FUNDO);
    }

    #[test]
    fn quad_aditivo_soma_a_cor() {
        let cantos = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut q = Quadro::novo(100, 100, [0.5, 0.5, 0.5]);
        quad_texturizado(&mut q, &cam_frente(), cantos, uv, &|_, _| 1.0, [0.5, 0.0, 0.0], 1.0, 1.0);
        assert_eq!(q.cor[50 * 100 + 50], [1.0, 0.5, 0.5]);
    }
}
