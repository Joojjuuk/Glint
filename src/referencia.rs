//! Impressão digital de vídeo de referência (PLANO.md §8, passos 1 e 2). Só cálculo, sem E/S:
//! quem lê o vídeo é o ffmpeg, chamado em main.rs, que entrega aqui os quadros RGB prontos.

use serde_json::{json, Value};

use crate::imagem::Imagem;
use crate::validar::normalizar;

/// Tamanho dos quadros e taxa. `FILTRO` pede exatamente isso ao ffmpeg.
pub const W: usize = 256;
pub const H: usize = 144;
pub const FPS: f64 = 30.0;
pub const FILTRO: &str = "fps=30,scale=256:144:force_original_aspect_ratio=decrease,pad=256:144:(ow-iw)/2:(oh-ih)/2";

/// Vizinhos de cada lado usados na mediana (i-15..=i+15, sem o próprio i): 1 s a 30 quadros/s.
/// ponytail: efeito parado no mesmo lugar por mais de ~RAIO quadros (0,5 s) some, porque a mediana
/// o absorve; com 4 quadros nem um flash de 0,3 s aparecia inteiro.
/// Câmera que anda gera falso positivo (limite 13,7 do PLANO).
const RAIO: usize = 15;
/// Quanto L do pixel precisa passar da mediana dos vizinhos.
const LIMITE_DIF: f32 = 0.12;
/// Pixel acima disso é claro o bastante para contar.
const LIMITE_CLARO: f32 = 0.45;
/// Pixel acima disso é colorido o bastante para contar.
const LIMITE_SAT: f32 = 0.35;
/// Folha: até 16 quadros em 4 colunas, efeito em magenta.
const MAX_FOLHA: usize = 16;
const COLUNAS_FOLHA: usize = 4;
const MAGENTA: [u8; 3] = [255, 0, 255];
/// Lado da forma normalizada (vem de `validar::normalizar`).
const CHARS_FORMA: usize = 32 * 32;

#[derive(Debug, Clone, PartialEq)]
pub struct QuadroRef {
    pub t: f64,
    /// Fração de pixels de efeito.
    pub cobertura: f64,
    /// Soma de L nos pixels de efeito, dividida pelo total de pixels.
    pub brilho: f64,
    /// Média RGB dos pixels de efeito; [0,0,0] se não há nenhum.
    pub cor: [u8; 3],
    /// x0, y0, x1, y1 (inclusivos) dos pixels de efeito; [0,0,0,0] se não há nenhum.
    pub caixa: [u32; 4],
    /// Forma recortada na caixa e reamostrada em 32x32, linha a linha.
    pub forma: Vec<bool>,
}

/// Luminância de um pixel RGB, em 0..1.
fn lum(rgb: &[u8]) -> f32 {
    (0.2126 * rgb[0] as f32 + 0.7152 * rgb[1] as f32 + 0.0722 * rgb[2] as f32) / 255.0
}

/// Saturação HSV, em 0..1.
fn saturacao(rgb: &[u8]) -> f32 {
    let max = rgb.iter().copied().max().unwrap_or(0) as f32;
    let min = rgb.iter().copied().min().unwrap_or(0) as f32;
    if max == 0.0 { 0.0 } else { (max - min) / max }
}

/// Mediana de uma lista não vazia (média dos dois do meio quando a quantidade é par).
fn mediana(v: &mut [f32]) -> f32 {
    v.sort_by(f32::total_cmp);
    let m = v.len() / 2;
    if v.len() % 2 == 1 { v[m] } else { (v[m - 1] + v[m]) / 2.0 }
}

/// Máscara de efeito de cada quadro, um `bool` por pixel, linha a linha.
/// Efeito = pixel com L acima da mediana de L nos quadros vizinhos em mais de 0,12, e claro (L > 0,45)
/// ou colorido (saturação > 0,35). Quadro sem vizinho não marca nada.
/// Câmera que anda gera falso positivo: o fundo muda de um quadro para o outro e entra na diferença.
pub fn mascaras(quadros: &[Vec<u8>], w: usize, h: usize) -> Vec<Vec<bool>> {
    let n = quadros.len();
    let lums: Vec<Vec<f32>> = quadros.iter().map(|q| q.chunks_exact(3).map(lum).collect()).collect();
    let mut saida = vec![vec![false; w * h]; n];
    let mut viz = Vec::with_capacity(2 * RAIO);
    for i in 0..n {
        let (ini, fim) = (i.saturating_sub(RAIO), (i + RAIO).min(n - 1));
        for p in 0..w * h {
            viz.clear();
            viz.extend((ini..=fim).filter(|&j| j != i).map(|j| lums[j][p]));
            if viz.is_empty() {
                continue;
            }
            let l = lums[i][p];
            let dif = l - mediana(&mut viz);
            let rgb = &quadros[i][p * 3..p * 3 + 3];
            saida[i][p] = dif > LIMITE_DIF && (l > LIMITE_CLARO || saturacao(rgb) > LIMITE_SAT);
        }
    }
    saida
}

/// Impressão digital de cada quadro: cobertura, brilho, cor, caixa e forma do efeito.
/// `t` é `i / fps`, a partir de 0.
pub fn medir(quadros: &[Vec<u8>], w: usize, h: usize, fps: f64) -> Vec<QuadroRef> {
    let masc = mascaras(quadros, w, h);
    let total = (w * h) as f64;
    quadros
        .iter()
        .zip(&masc)
        .enumerate()
        .map(|(i, (rgb, m))| {
            let (mut n, mut soma_l, mut soma_rgb) = (0u64, 0f64, [0u64; 3]);
            let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
            for (p, &efeito) in m.iter().enumerate() {
                if !efeito {
                    continue;
                }
                let px = &rgb[p * 3..p * 3 + 3];
                let (x, y) = ((p % w) as u32, (p / w) as u32);
                n += 1;
                soma_l += lum(px) as f64;
                for c in 0..3 {
                    soma_rgb[c] += px[c] as u64;
                }
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
            let (cor, caixa) = if n == 0 {
                ([0; 3], [0; 4])
            } else {
                let cor = soma_rgb.map(|s| ((s + n / 2) / n) as u8);
                (cor, [x0, y0, x1, y1])
            };
            QuadroRef {
                t: i as f64 / fps,
                cobertura: n as f64 / total,
                brilho: soma_l / total,
                cor,
                caixa,
                forma: normalizar(m, w, h),
            }
        })
        .collect()
}

/// Folha de até 16 quadros igualmente espaçados, 4 colunas, com o efeito pintado de magenta.
pub fn folha(quadros: &[Vec<u8>], masc: &[Vec<bool>], w: usize, h: usize) -> Imagem {
    let n = quadros.len();
    let k = n.min(MAX_FOLHA);
    let linhas = k.div_ceil(COLUNAS_FOLHA);
    let (iw, ih) = (COLUNAS_FOLHA * w, linhas * h);
    let mut rgba = vec![255u8; iw * ih * 4];
    for j in 0..k {
        let i = j * n / k;
        let (x0, y0) = ((j % COLUNAS_FOLHA) * w, (j / COLUNAS_FOLHA) * h);
        for p in 0..w * h {
            let (x, y) = (p % w, p / w);
            let src = if masc[i][p] { &MAGENTA[..] } else { &quadros[i][p * 3..p * 3 + 3] };
            let o = ((y0 + y) * iw + x0 + x) * 4;
            rgba[o..o + 3].copy_from_slice(src);
        }
    }
    Imagem { w: iw as u32, h: ih as u32, rgba }
}

/// `ref <nome>: N quadros, pico de cobertura X% em t=Y s`, com vírgula decimal como no resto do CLI.
pub fn resumo(nome: &str, quadros: &[QuadroRef]) -> String {
    let mut pico: Option<&QuadroRef> = None;
    for q in quadros {
        if pico.map_or(true, |b| q.cobertura > b.cobertura) {
            pico = Some(q);
        }
    }
    match pico {
        None => format!("ref {nome}: 0 quadros"),
        Some(p) => format!(
            "ref {nome}: {} quadros, pico de cobertura {}% em t={} s",
            quadros.len(),
            virgula(p.cobertura * 100.0, 1),
            virgula(p.t, 2)
        ),
    }
}

fn virgula(x: f64, casas: usize) -> String {
    format!("{x:.casas$}").replace('.', ",")
}

/// JSON da impressão digital. `trecho` é o intervalo do vídeo em segundos, ou null.
pub fn gerar_json(nome: &str, video: &str, trecho: Option<(f64, f64)>, fps: f64, quadros: &[QuadroRef]) -> String {
    let quadros: Vec<Value> = quadros
        .iter()
        .map(|q| {
            json!({
                "t": q.t,
                "cobertura": q.cobertura,
                "brilho": q.brilho,
                "cor": q.cor,
                "caixa": q.caixa,
                "forma": q.forma.iter().map(|&b| if b { '1' } else { '0' }).collect::<String>(),
            })
        })
        .collect();
    json!({
        "nome": nome,
        "video": video,
        "trecho": trecho.map(|(a, b)| json!([a, b])),
        "fps": fps,
        "w": W,
        "h": H,
        "quadros": quadros,
    })
    .to_string()
}

/// Lê o JSON de `gerar_json`: (nome, fps, quadros).
pub fn ler_json(texto: &str) -> Result<(String, f64, Vec<QuadroRef>), String> {
    let v: Value = serde_json::from_str(texto).map_err(|e| format!("JSON ilegível: {e}"))?;
    let nome = v["nome"].as_str().ok_or("campo `nome` ausente")?.to_string();
    let fps = v["fps"].as_f64().ok_or("campo `fps` ausente")?;
    let lista = v["quadros"].as_array().ok_or("campo `quadros` ausente")?;
    let quadros = lista.iter().map(ler_quadro).collect::<Result<Vec<_>, String>>()?;
    Ok((nome, fps, quadros))
}

fn ler_quadro(q: &Value) -> Result<QuadroRef, String> {
    let real = |c: &str| q[c].as_f64().ok_or_else(|| format!("quadro sem `{c}`"));
    let inteiros = |c: &str, n: usize| -> Result<Vec<u64>, String> {
        let a = q[c].as_array().filter(|a| a.len() == n).ok_or_else(|| format!("`{c}` precisa de {n} números"))?;
        a.iter().map(|v| v.as_u64().ok_or_else(|| format!("`{c}` com valor inválido"))).collect()
    };
    let cor = inteiros("cor", 3)?;
    let caixa = inteiros("caixa", 4)?;
    let forma = q["forma"]
        .as_str()
        .filter(|s| s.len() == CHARS_FORMA && s.bytes().all(|b| b == b'0' || b == b'1'))
        .ok_or("`forma` precisa de 1024 caracteres 0/1")?;
    Ok(QuadroRef {
        t: real("t")?,
        cobertura: real("cobertura")?,
        brilho: real("brilho")?,
        cor: [cor[0] as u8, cor[1] as u8, cor[2] as u8],
        caixa: [caixa[0] as u32, caixa[1] as u32, caixa[2] as u32, caixa[3] as u32],
        forma: forma.bytes().map(|b| b == b'1').collect(),
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    /// `n` quadros w x h; `pinta(i, p)` dá a cor RGB do pixel `p` do quadro `i`.
    fn cena(n: usize, w: usize, h: usize, pinta: impl Fn(usize, usize) -> [u8; 3]) -> Vec<Vec<u8>> {
        (0..n).map(|i| (0..w * h).flat_map(|p| pinta(i, p)).collect()).collect()
    }

    #[test]
    fn mascara_pega_flash_e_ignora_fundo_fixo() {
        // Pixel 5 pisca branco só no quadro 4. Pixel 0 é branco o tempo todo: não é efeito.
        let quadros = cena(9, 4, 4, |i, p| {
            if p == 0 || (i == 4 && p == 5) { [255, 255, 255] } else { [40, 40, 40] }
        });
        let m = mascaras(&quadros, 4, 4);
        assert!(m[4][5]);
        assert!(!m[4][0]);
        assert!(!m[3][5]);
        assert_eq!(m[4].iter().filter(|&&b| b).count(), 1);
    }

    #[test]
    fn mascara_pega_efeito_de_4_quadros_no_meio_de_40() {
        // Pixel 0 fica branco nos quadros 15 a 18; pixel 1 é cinza fixo e nunca conta.
        let quadros = cena(40, 2, 1, |i, p| {
            if p == 0 && (15..=18).contains(&i) { [255, 255, 255] } else { [40, 40, 40] }
        });
        let m = mascaras(&quadros, 2, 1);
        for i in 15..=18 {
            assert!(m[i][0], "quadro {i} deveria ter efeito");
        }
        assert!(!m[14][0] && !m[19][0]);
        assert!(m.iter().all(|q| !q[1]));
    }

    #[test]
    fn mascara_pega_efeito_de_10_quadros_inteiro_e_perde_o_de_40() {
        // Janela ±15: efeito de 10 quadros aparece inteiro; parado por 40 quadros, o meio some (limite).
        let curto = cena(60, 2, 1, |i, p| if p == 0 && (25..=34).contains(&i) { [255; 3] } else { [40; 3] });
        let m = mascaras(&curto, 2, 1);
        assert!((25..=34).all(|i| m[i][0]), "efeito de 10 quadros deveria aparecer inteiro");
        let longo = cena(90, 2, 1, |i, p| if p == 0 && (20..=59).contains(&i) { [255; 3] } else { [40; 3] });
        let m = mascaras(&longo, 2, 1);
        assert!(!m[40][0], "meio de efeito parado por 40 quadros deveria sumir");
    }

    #[test]
    fn mascara_aceita_claro_ou_colorido_e_recusa_cinza_escuro() {
        // Pixel 0: vermelho puro sobre preto (colorido, L 0,17). Pixel 1: cinza 100 (L 0,39, sem cor).
        let quadros = cena(9, 2, 1, |i, p| match (i == 4, p) {
            (true, 0) => [200, 0, 0],
            (true, 1) => [100, 100, 100],
            _ => [0, 0, 0],
        });
        assert_eq!(mascaras(&quadros, 2, 1)[4], vec![true, false]);
    }

    #[test]
    fn mascara_sem_vizinho_nao_marca() {
        let quadros = cena(1, 2, 2, |_, _| [255, 255, 255]);
        assert_eq!(mascaras(&quadros, 2, 2), vec![vec![false; 4]]);
    }

    #[test]
    fn medir_conta_cobertura_brilho_cor_caixa_e_forma() {
        // Quadro 4: quadrado branco 2x2 no canto (1,1)-(2,2) de um 4x4.
        let quadros = cena(9, 4, 4, |i, p| {
            if i == 4 && [5, 6, 9, 10].contains(&p) { [255, 255, 255] } else { [0, 0, 0] }
        });
        let qs = medir(&quadros, 4, 4, 30.0);
        assert_eq!(qs.len(), 9);

        let q = &qs[4];
        assert!((q.t - 4.0 / 30.0).abs() < 1e-12);
        assert!((q.cobertura - 0.25).abs() < 1e-12);
        assert!((q.brilho - 0.25).abs() < 1e-12);
        assert_eq!(q.cor, [255, 255, 255]);
        assert_eq!(q.caixa, [1, 1, 2, 2]);
        assert_eq!(q.forma.len(), CHARS_FORMA);
        assert!(q.forma.iter().all(|&b| b));

        let vazio = &qs[0];
        assert_eq!((vazio.cobertura, vazio.brilho), (0.0, 0.0));
        assert_eq!(vazio.cor, [0, 0, 0]);
        assert_eq!(vazio.caixa, [0, 0, 0, 0]);
        assert!(vazio.forma.iter().all(|&b| !b));
    }

    #[test]
    fn folha_pinta_efeito_de_magenta() {
        // Quadro 1 tem um pixel (1,1) de flash; quadro 0 é preto. Folha de 2 quadros: 16x4.
        let quadros = cena(2, 4, 4, |i, p| if i == 1 && p == 5 { [255, 255, 255] } else { [0, 0, 0] });
        let masc = mascaras(&quadros, 4, 4);
        let img = folha(&quadros, &masc, 4, 4);
        assert_eq!((img.w, img.h), (16, 4));
        assert_eq!(img.px(5, 1), [255, 0, 255, 255]);
        assert_eq!(img.px(1, 1), [0, 0, 0, 255]);
    }

    #[test]
    fn json_faz_ida_e_volta() {
        let quadros = cena(9, 4, 4, |i, p| {
            if i == 4 && [5, 6, 9, 10].contains(&p) { [200, 30, 90] } else { [0, 0, 0] }
        });
        let qs = medir(&quadros, 4, 4, 30.0);
        let texto = gerar_json("caixa", "v.mp4", Some((0.5, 2.0)), 30.0, &qs);
        let v: Value = serde_json::from_str(&texto).unwrap();
        assert_eq!(v["trecho"], json!([0.5, 2.0]));
        assert_eq!(v["quadros"][4]["forma"].as_str().unwrap().len(), CHARS_FORMA);

        let (nome, fps, lidos) = ler_json(&texto).unwrap();
        assert_eq!(nome, "caixa");
        assert_eq!(fps, 30.0);
        assert_eq!(lidos.len(), qs.len());
        // serde_json sem a feature float_roundtrip lê float com até 1 ULP de erro: comparo com tolerância.
        for (l, o) in lidos.iter().zip(&qs) {
            let perto = |a: f64, b: f64| (a - b).abs() < 1e-12;
            assert!(perto(l.t, o.t) && perto(l.cobertura, o.cobertura) && perto(l.brilho, o.brilho), "{l:?} vs {o:?}");
            assert_eq!((l.cor, l.caixa, &l.forma), (o.cor, o.caixa, &o.forma));
        }
    }

    #[test]
    fn json_sem_trecho_grava_null() {
        let texto = gerar_json("x", "v.mp4", None, 30.0, &[]);
        let v: Value = serde_json::from_str(&texto).unwrap();
        assert!(v["trecho"].is_null());
    }

    #[test]
    fn ler_json_recusa_lixo() {
        assert!(ler_json("não é json").is_err());
        assert!(ler_json("{}").is_err());
        let sem_forma = r#"{"nome":"x","fps":30,"quadros":[{"t":0,"cobertura":0,"brilho":0,"cor":[0,0,0],"caixa":[0,0,0,0],"forma":"01"}]}"#;
        assert!(ler_json(sem_forma).is_err());
    }

    #[test]
    fn resumo_aponta_o_pico() {
        let q = |t: f64, c: f64| QuadroRef {
            t,
            cobertura: c,
            brilho: 0.0,
            cor: [0; 3],
            caixa: [0; 4],
            forma: vec![false; CHARS_FORMA],
        };
        let qs = [q(0.0, 0.01), q(0.5, 0.2), q(1.0, 0.05)];
        assert_eq!(resumo("x", &qs), "ref x: 3 quadros, pico de cobertura 20,0% em t=0,50 s");
        assert_eq!(resumo("x", &[]), "ref x: 0 quadros");
    }
}
