//! Impressão digital de vídeo de referência (PLANO.md §8, passos 1 e 2). Só cálculo, sem E/S:
//! quem lê o vídeo é o ffmpeg, chamado em main.rs, que entrega aqui os quadros RGB prontos.

use std::f64::consts::PI;

use serde_json::{json, Value};

use crate::imagem::Imagem;
use crate::previa::Saida;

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
const CHARS_FORMA: usize = LADO * LADO;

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
    quadros
        .iter()
        .zip(&masc)
        .enumerate()
        .map(|(i, (rgb, m))| quadro_ref(rgb, m, w, h, i as f64 / fps))
        .collect()
}

/// Impressão digital de um quadro: `m` marca os pixels de efeito e `rgb` é o quadro (w x h, RGB).
/// A referência usa a máscara da mediana; a prévia, a diferença para a cena base.
pub fn quadro_ref(rgb: &[u8], m: &[bool], w: usize, h: usize, t: f64) -> QuadroRef {
    let total = (w * h) as f64;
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
        t,
        cobertura: n as f64 / total,
        brilho: soma_l / total,
        cor,
        caixa,
        forma: forma_normalizada(m, w, h),
    }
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

pub fn virgula(x: f64, casas: usize) -> String {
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

/// Evento de efeito numa curva de brilho. Tempos em segundos.
#[derive(Debug, Clone, PartialEq)]
pub struct Evento {
    pub inicio: f64,
    pub pico: f64,
    pub fim: f64,
    /// Tempo, depois de `fim`, até a curva cair abaixo de 5% do máximo.
    pub sobra: f64,
}

/// Fração do máximo que define o trecho de um evento.
const LIMIAR_EVENTO: f64 = 0.20;
/// Fração do máximo abaixo da qual a curva já acabou (para `sobra`).
const LIMIAR_SOBRA: f64 = 0.05;
/// Trechos separados por menos quadros abaixo do limiar que isso se juntam.
const LACUNA_MAX: usize = 3;
/// Lado da forma usada em `mudanca_forma`. Com 32, o fio fino do vento girado serrilhava (0,24 parado).
const LADO: usize = 64;
/// Giros de 2° cobrem 0..358°. Com 15° (24 giros), o resíduo de até 7,5° derrubava o IoU de traços
/// finos girados: 0,45 num brilho de estrela girando 120°; com 2°, cai para 0,16.
const GIROS: usize = 180;

/// Eventos de uma curva de brilho por quadro. Sem máximo positivo, não há evento.
pub fn eventos(curva: &[f64], fps: f64) -> Vec<Evento> {
    let max = curva.iter().copied().fold(0.0, f64::max);
    if max <= 0.0 {
        return Vec::new();
    }
    let limiar = LIMIAR_EVENTO * max;
    // Trechos (primeiro, último quadro) acima do limiar; os de lacuna curta viram um só.
    let mut trechos: Vec<(usize, usize)> = Vec::new();
    for (i, &v) in curva.iter().enumerate() {
        if v <= limiar {
            continue;
        }
        match trechos.last_mut() {
            Some(ult) if i - ult.1 - 1 < LACUNA_MAX => ult.1 = i,
            _ => trechos.push((i, i)),
        }
    }
    let t = |i: usize| i as f64 / fps;
    let corte = LIMIAR_SOBRA * max;
    trechos
        .into_iter()
        .map(|(ini, fim)| {
            let pico = (ini..=fim).max_by(|&a, &b| curva[a].total_cmp(&curva[b])).unwrap_or(ini);
            // Se a curva nunca cai abaixo de 5% até o fim do vídeo, a sobra vai até o último quadro:
            // é a única medida honesta disponível (o pedido não diz o que fazer nesse caso).
            let ate_cair = (fim..curva.len()).find(|&j| curva[j] < corte).unwrap_or(curva.len() - 1);
            Evento { inicio: t(ini), pico: t(pico), fim: t(fim), sobra: (ate_cair - fim) as f64 / fps }
        })
        .collect()
}

/// Diferença de cor CIE76 (distância euclidiana em L*a*b*, branco D65).
pub fn delta_e(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (lab(a), lab(b));
    ((la[0] - lb[0]).powi(2) + (la[1] - lb[1]).powi(2) + (la[2] - lb[2]).powi(2)).sqrt()
}

/// sRGB → linear → XYZ (D65) → L*a*b*.
fn lab(rgb: [u8; 3]) -> [f64; 3] {
    let linear = |c: u8| {
        let c = c as f64 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (linear(rgb[0]), linear(rgb[1]), linear(rgb[2]));
    let x = 0.4124564 * r + 0.3575761 * g + 0.1804375 * b;
    let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
    let z = 0.0193339 * r + 0.1191920 * g + 0.9503041 * b;
    let f = |t: f64| {
        const D: f64 = 6.0 / 29.0;
        if t > D * D * D { t.cbrt() } else { t / (3.0 * D * D) + 4.0 / 29.0 }
    };
    let (fx, fy, fz) = (f(x / 0.95047), f(y), f(z / 1.08883));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Cor média dos quadros, ponderada pelo brilho. Sem brilho nenhum, [0,0,0].
pub fn cor_dominante(qs: &[QuadroRef]) -> [u8; 3] {
    let peso: f64 = qs.iter().map(|q| q.brilho).sum();
    if peso <= 0.0 {
        return [0; 3];
    }
    let mut soma = [0f64; 3];
    for q in qs {
        for c in 0..3 {
            soma[c] += q.cor[c] as f64 * q.brilho;
        }
    }
    soma.map(|s| (s / peso).round() as u8)
}

/// Limiar entre parado e animado, medido no conjunto rotulado sintético (m3-03): ponto médio de máx.
/// parado 0,1854 (estouro/Escala) e mín. animado 0,2877 (fumaca). Valores de `cargo test rotulado -- --nocapture`.
pub const LIMIAR_FORMA: f64 = 0.2366;

/// Distâncias entre quadros comparadas por `mudanca_forma`. Parado não muda em nenhuma distância;
/// mudança lenta (furos e largura do anel da fumaça, quase iguais de um quadro para o seguinte) se
/// acumula em distâncias maiores. Fica com a maior média: é o que separa a fumaça do parado.
/// L = 8 pega a fumaça, cujos furos só aparecem depois de 40% da vida (com o limiar de alfa relativo
/// ao pico, o fade deixa de erodir o fio do vento e L = 8 não pesa mais nos parados).
const LAGS: [usize; 4] = [1, 2, 4, 8];

/// Para cada distância L em `LAGS`: média, sobre pares (i, i+L) de quadros não vazios, da menor
/// (1 - IoU) entre o quadro i na forma canônica (`canonica`, sem girar) e o quadro i+L girado em todos
/// os múltiplos de 2°, com tolerância de 1 px (`dilatar`). Tolerância de 2 px testada: absorve a
/// discretização de arco fino (vento/Rotacao cai a 0,15), mas apaga o anel de 3 px no teste disco x anel.
/// Mover, escalar, girar e clarear não contam. Devolve a maior dessas médias; sem nenhum par válido, 0.
/// Aceita qualquer máscara LADO x LADO.
pub fn mudanca_forma(formas: &[Vec<bool>]) -> f64 {
    let vazia = |f: &[bool]| !f.iter().any(|&b| b);
    // Cada quadro não vazio em todas as rotações canônicas (índice k = k·2°), já dilatadas.
    let giradas: Vec<Option<Vec<Vec<bool>>>> = formas
        .iter()
        .map(|f| {
            (!vazia(f)).then(|| {
                (0..GIROS)
                    .map(|k| dilatar(&canonica(f, k as f64 * 2.0 * PI / GIROS as f64)))
                    .collect()
            })
        })
        .collect();
    LAGS.iter()
        .filter_map(|&lag| {
            let (mut soma, mut pares) = (0.0, 0usize);
            for i in 0..formas.len().saturating_sub(lag) {
                let (Some(a), Some(b)) = (&giradas[i], &giradas[i + lag]) else { continue };
                soma += b.iter().map(|rb| um_menos_iou(&a[0], rb)).fold(f64::INFINITY, f64::min);
                pares += 1;
            }
            (pares > 0).then(|| soma / pares as f64)
        })
        .fold(0.0, f64::max)
}

/// Máscara w x h reamostrada para LADO x LADO pelo quadrado de lado = maior lado da caixa, centrado
/// na caixa. Escala igual nos dois eixos. O `normalizar` não serve aqui: ele estica cada eixo até
/// LADO, e uma linha a 8° vira diagonal de 45°; girar a forma já esticada não desfaz isso (era o
/// 0,32 de parado girando).
pub fn forma_normalizada(m: &[bool], w: usize, h: usize) -> Vec<bool> {
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if m[y * w + x] {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    if x0 == usize::MAX {
        return vec![false; LADO * LADO];
    }
    let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
    let lado = bw.max(bh) as f64;
    let ox = x0 as f64 + bw as f64 / 2.0 - lado / 2.0;
    let oy = y0 as f64 + bh as f64 / 2.0 - lado / 2.0;
    (0..LADO * LADO)
        .map(|p| {
            let sx = (ox + ((p % LADO) as f64 + 0.5) * lado / LADO as f64).floor();
            let sy = (oy + ((p / LADO) as f64 + 0.5) * lado / LADO as f64).floor();
            (0.0..w as f64).contains(&sx) && (0.0..h as f64).contains(&sy) && m[sy as usize * w + sx as usize]
        })
        .collect()
}

/// Forma em coordenadas canônicas: centroide no meio, raio RMS = LADO/5, girada por `theta`. Mapeamento
/// inverso: cada pixel de saída procura o pixel de origem (sem furos, mesmo quando a escala passa de 1).
/// Sem limite de escala: forma pequena também cai no raio RMS, senão "escalar" contaria.
fn canonica(m: &[bool], theta: f64) -> Vec<bool> {
    let pts: Vec<(f64, f64)> = (0..LADO * LADO)
        .filter(|&p| m[p])
        .map(|p| ((p % LADO) as f64, (p / LADO) as f64))
        .collect();
    let n = pts.len() as f64;
    let (cx, cy) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let (cx, cy) = (cx / n, cy / n);
    let rms = (pts.iter().map(|p| (p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sum::<f64>() / n).sqrt().max(0.5);
    let k = LADO as f64 / 5.0 / rms;
    let (s, c) = theta.sin_cos();
    let meio = LADO as f64 / 2.0;
    (0..LADO * LADO)
        .map(|p| {
            let (u, v) = ((p % LADO) as f64 + 0.5 - meio, (p / LADO) as f64 + 0.5 - meio);
            let (dx, dy) = ((c * u + s * v) / k, (-s * u + c * v) / k);
            let (x, y) = ((cx + dx).floor(), (cy + dy).floor());
            (0.0..LADO as f64).contains(&x) && (0.0..LADO as f64).contains(&y) && m[y as usize * LADO + x as usize]
        })
        .collect()
}

/// Máscara LADO x LADO com cada pixel verdadeiro espalhado 1 px em volta (vizinhança 3x3).
fn dilatar(m: &[bool]) -> Vec<bool> {
    let n = LADO as isize;
    (0..LADO * LADO)
        .map(|p| {
            let (x, y) = ((p % LADO) as isize, (p / LADO) as isize);
            (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    let (sx, sy) = (x + dx, y + dy);
                    (0..n).contains(&sx) && (0..n).contains(&sy) && m[sy as usize * LADO + sx as usize]
                })
            })
        })
        .collect()
}

/// 1 - IoU entre duas máscaras de mesmo tamanho. Duas vazias dão 0.
fn um_menos_iou(a: &[bool], b: &[bool]) -> f64 {
    let (inter, uniao) = a
        .iter()
        .zip(b)
        .fold((0u32, 0u32), |(i, u), (p, q)| (i + (*p && *q) as u32, u + (*p || *q) as u32));
    if uniao == 0 { 0.0 } else { 1.0 - inter as f64 / uniao as f64 }
}

/// Colunas da folha lado a lado (PLANO §8: quadros da referência em cima, da prévia embaixo).
pub const COLUNAS_LADO: usize = 8;

/// Eventos da curva de brilho de uma série de quadros.
pub fn eventos_de(qs: &[QuadroRef], fps: f64) -> Vec<Evento> {
    let curva: Vec<f64> = qs.iter().map(|q| q.brilho).collect();
    eventos(&curva, fps)
}

/// Uma linha da tabela: `dif` é prévia menos referência; `ok` é se cabe na tolerância.
#[derive(Debug, Clone, PartialEq)]
pub struct Linha {
    pub metrica: String,
    pub r: String,
    pub p: String,
    pub dif: String,
    pub tol: String,
    pub ok: bool,
}

/// Linha de número com tolerância `max(abs, rel * |ref|)`. Sem um dos lados, não passa.
fn linha(metrica: &str, r: Option<f64>, p: Option<f64>, abs: f64, rel: f64, tol: &str) -> Linha {
    let fmt = |v: Option<f64>| v.map_or("–".to_string(), |x| virgula(x, 2));
    let (dif, ok) = match (r, p) {
        (Some(r), Some(p)) => (format!("{:+.2}", p - r).replace('.', ","), (p - r).abs() <= abs.max(rel * r.abs())),
        _ => ("–".to_string(), false),
    };
    Linha { metrica: metrica.into(), r: fmt(r), p: fmt(p), dif, tol: tol.into(), ok }
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// Mede a referência e a prévia com as mesmas métricas (PLANO §8, passo 4). Os tempos já devem
/// estar alinhados pelo pico: só a contagem e os intervalos entre eventos não dependem disso.
pub fn comparar(r: &[QuadroRef], p: &[QuadroRef], fps: f64) -> Vec<Linha> {
    let (er, ep) = (eventos_de(r, fps), eventos_de(p, fps));
    let mut linhas = vec![Linha {
        metrica: "nº de eventos".into(),
        r: er.len().to_string(),
        p: ep.len().to_string(),
        dif: format!("{:+}", ep.len() as i64 - er.len() as i64),
        tol: "igual".into(),
        ok: er.len() == ep.len(),
    }];
    // Intervalo médio entre picos seguidos: só existe com 2 ou mais eventos.
    let intervalo = |ev: &[Evento]| (ev.len() >= 2).then(|| (ev[ev.len() - 1].pico - ev[0].pico) / (ev.len() - 1) as f64);
    if let Some(ir) = intervalo(&er) {
        linhas.push(linha("intervalo entre picos (s)", Some(ir), intervalo(&ep), 0.05, 0.0, "±0,05 s"));
    }
    // Duração do 1º evento.
    if let Some(a) = er.first() {
        let b = ep.first();
        linhas.push(linha("subida (s)", Some(a.pico - a.inicio), b.map(|e| e.pico - e.inicio), 0.0, 0.5, "±50%"));
        linhas.push(linha("queda (s)", Some(a.fim - a.pico), b.map(|e| e.fim - e.pico), 0.0, 0.5, "±50%"));
        linhas.push(linha("sobra (s)", Some(a.sobra), b.map(|e| e.sobra), 0.1, 0.5, "±50% ou ±0,1 s"));
    }
    let (cr, cp) = (cor_dominante(r), cor_dominante(p));
    let de = delta_e(cr, cp);
    linhas.push(Linha {
        metrica: "ΔE da cor dominante".into(),
        r: hex(cr),
        p: hex(cp),
        dif: virgula(de, 1),
        tol: "< 20".into(),
        ok: de < 20.0,
    });
    let formas = |qs: &[QuadroRef]| qs.iter().map(|q| q.forma.clone()).collect::<Vec<_>>();
    let (fr, fp) = (mudanca_forma(&formas(r)), mudanca_forma(&formas(p)));
    linhas.push(linha("mudança de forma", Some(fr), Some(fp), 0.15, 0.0, "< 0,15"));
    let anima = |f: f64| if f > LIMIAR_FORMA { "sim" } else { "não" }.to_string();
    linhas.push(Linha {
        metrica: "anima a forma".into(),
        r: anima(fr),
        p: anima(fp),
        dif: "-".into(),
        tol: format!("> {}", virgula(LIMIAR_FORMA, 2)),
        ok: (fr > LIMIAR_FORMA) == (fp > LIMIAR_FORMA),
    });
    linhas
}

/// Tabela de `comparar` em texto, com a linha final sobre forma e cobertura.
pub fn formatar(linhas: &[Linha]) -> String {
    let mut s = format!("{:<24} | {:>8} | {:>8} | {:>8} | {:<14} | ok/x\n", "métrica", "ref", "prévia", "dif", "tolerância");
    for l in linhas {
        let ok = if l.ok { "ok" } else { "x" };
        s += &format!("{:<24} | {:>8} | {:>8} | {:>8} | {:<14} | {ok}\n", l.metrica, l.r, l.p, l.dif, l.tol);
    }
    s += "forma e cobertura não comparadas: enquadramento diferente\n";
    s
}

/// `COLUNAS_LADO` índices de quadros da referência, espaçados entre o início e o fim da sobra do 1º
/// evento (o alinhado com a prévia; com 0,1 s de folga antes). Sem evento, espaçados na referência
/// inteira. Ir até o último evento esticava a janela e a prévia saía das colunas (atomic, 2 eventos).
pub fn instantes(evs: &[Evento], n: usize, fps: f64) -> Vec<usize> {
    if n == 0 {
        return Vec::new();
    }
    let (ini, fim) = match evs.first() {
        Some(a) => ((a.inicio - 0.1).max(0.0), a.fim + a.sobra),
        None => (0.0, (n - 1) as f64 / fps),
    };
    let i0 = ((ini * fps).round() as usize).min(n - 1);
    let i1 = ((fim * fps).round() as usize).min(n - 1).max(i0);
    (0..COLUNAS_LADO).map(|k| i0 + k * (i1 - i0) / (COLUNAS_LADO - 1)).collect()
}

/// Índice do quadro cujo tempo está mais perto de `t`.
fn mais_perto(tempos: &[f64], t: f64) -> usize {
    tempos.iter().enumerate().min_by(|a, b| (a.1 - t).abs().total_cmp(&(b.1 - t).abs())).map_or(0, |(i, _)| i)
}

/// Grade de `COLUNAS_LADO` colunas (W x H cada, 2 px de separação): `refs` (tempo, RGB) em cima e,
/// embaixo, a prévia no tempo `t - desloc`, que é quando ela casa com a referência em `t`.
/// A prévia é reamostrada por vizinho mais próximo. `s` não pode estar sem quadros.
pub fn lado_a_lado(refs: &[(f64, &[u8])], s: &Saida, desloc: f64) -> Imagem {
    let (cw, ch) = (W, H);
    let k = refs.len();
    let (w, h) = (k * cw + k.saturating_sub(1) * 2, 2 * ch + 2);
    let mut out = Imagem { w: w as u32, h: h as u32, rgba: [0, 0, 0, 255].repeat(w * h) };
    for (c, (t, rgb)) in refs.iter().enumerate() {
        let x0 = c * (cw + 2);
        let quadro = &s.quadros[mais_perto(&s.tempos, t - desloc)];
        for p in 0..cw * ch {
            let (x, y) = (p % cw, p / cw);
            let (xo, yo) = ((x0 + x) as u32, y as u32);
            out.por(xo, yo, [rgb[p * 3], rgb[p * 3 + 1], rgb[p * 3 + 2], 255]);
            let sx = (((x as f64 + 0.5) * quadro.w as f64 / cw as f64) as u32).min(quadro.w - 1);
            let sy = (((y as f64 + 0.5) * quadro.h as f64 / ch as f64) as u32).min(quadro.h - 1);
            out.por(xo, (ch + 2 + y) as u32, quadro.px(sx, sy));
        }
    }
    out
}

/// `video` e `trecho` do JSON de `gerar_json`: o que é preciso para ler de novo os quadros.
pub fn origem(texto: &str) -> Result<(String, Option<(f64, f64)>), String> {
    let v: Value = serde_json::from_str(texto).map_err(|e| format!("JSON ilegível: {e}"))?;
    let video = v["video"].as_str().ok_or("campo `video` ausente")?.to_string();
    let trecho = v["trecho"].as_array().and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?)));
    Ok((video, trecho))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn instantes_ficam_no_primeiro_evento() {
        let ev = |i: f64, f: f64| Evento { inicio: i, pico: i, fim: f, sobra: 0.1 };
        // 2º evento em 3 s: as colunas não podem passar de 1,0 + 0,1 s = quadro 33.
        let idx = instantes(&[ev(0.5, 1.0), ev(3.0, 3.5)], 150, 30.0);
        assert_eq!(idx.len(), COLUNAS_LADO);
        assert_eq!(idx[0], 12);
        assert_eq!(*idx.last().unwrap(), 33);
    }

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

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn eventos_dois_picos_viram_dois_eventos_com_tempos_certos() {
        // fps 10: pico 1 nos quadros 4..=6, pico 2 nos quadros 24..=26.
        let mut curva = vec![0.0; 40];
        curva[4..=6].copy_from_slice(&[0.5, 1.0, 0.5]);
        curva[24..=26].copy_from_slice(&[0.5, 0.8, 0.5]);
        let ev = eventos(&curva, 10.0);
        assert_eq!(ev.len(), 2, "{ev:?}");
        assert!(perto(ev[0].inicio, 0.4) && perto(ev[0].pico, 0.5) && perto(ev[0].fim, 0.6), "{ev:?}");
        assert!(perto(ev[1].inicio, 2.4) && perto(ev[1].pico, 2.5) && perto(ev[1].fim, 2.6), "{ev:?}");
        // Sobra: a curva cai abaixo de 5% um quadro depois do fim (0,1 s).
        assert!(perto(ev[0].sobra, 0.1) && perto(ev[1].sobra, 0.1), "{ev:?}");
    }

    #[test]
    fn eventos_lacuna_de_2_quadros_junta_e_de_3_separa() {
        // Picos com 2 quadros abaixo do limiar entre eles: um evento só.
        let mut juntos = vec![0.0; 12];
        juntos[4..=5].copy_from_slice(&[0.5, 1.0]);
        juntos[8..=9].copy_from_slice(&[0.9, 0.5]);
        let ev = eventos(&juntos, 10.0);
        assert_eq!(ev.len(), 1, "{ev:?}");
        // Pico é o maior valor do trecho inteiro: o quadro 5 (1,0), não o 8 (0,9).
        assert!(perto(ev[0].inicio, 0.4) && perto(ev[0].fim, 0.9) && perto(ev[0].pico, 0.5), "{ev:?}");

        // Com 3 quadros abaixo do limiar, são dois.
        let mut longe = vec![0.0; 13];
        longe[4..=5].copy_from_slice(&[0.5, 1.0]);
        longe[9..=10].copy_from_slice(&[1.0, 0.5]);
        assert_eq!(eventos(&longe, 10.0).len(), 2);
    }

    #[test]
    fn eventos_sobra_para_quando_a_curva_cai_abaixo_de_5_por_cento() {
        // Máximo 1; fim em 0,3 (quadro 2); cai abaixo de 0,05 no quadro 4 -> sobra 0,2 s.
        let ev = eventos(&[1.0, 0.5, 0.3, 0.1, 0.0], 10.0);
        assert_eq!(ev.len(), 1);
        assert!(perto(ev[0].fim, 0.2) && perto(ev[0].sobra, 0.2), "{ev:?}");
    }

    #[test]
    fn eventos_sobra_vai_ate_o_fim_se_a_curva_nunca_cai() {
        // Fim em 0,1 (quadro 1); a curva fica entre 5% e 20% até o último quadro (0,4 s):
        // sobra = (4 - 1) / 10 = 0,3 s, não infinita nem nula.
        let ev = eventos(&[1.0, 0.5, 0.1, 0.1, 0.1], 10.0);
        assert_eq!(ev.len(), 1);
        assert!(perto(ev[0].fim, 0.1) && perto(ev[0].sobra, 0.3), "{ev:?}");
    }

    #[test]
    fn eventos_curva_zerada_nao_tem_evento() {
        assert!(eventos(&[0.0; 10], 30.0).is_empty());
        assert!(eventos(&[], 30.0).is_empty());
    }

    #[test]
    fn delta_e_preto_branco_e_igual() {
        assert!((delta_e([0, 0, 0], [255, 255, 255]) - 100.0).abs() < 0.5);
        assert_eq!(delta_e([10, 200, 30], [10, 200, 30]), 0.0);
    }

    #[test]
    fn cor_dominante_pondera_pelo_brilho() {
        let q = |brilho: f64, cor: [u8; 3]| QuadroRef {
            t: 0.0,
            cobertura: 0.0,
            brilho,
            cor,
            caixa: [0; 4],
            forma: Vec::new(),
        };
        // Pesos 1 e 3: (0 * 1 + 100 * 3) / 4 = 75.
        assert_eq!(cor_dominante(&[q(1.0, [0; 3]), q(3.0, [100; 3])]), [75; 3]);
        assert_eq!(cor_dominante(&[q(0.0, [9; 3])]), [0; 3]);
    }

    /// Máscara LADO x LADO com retângulo x0..=x1, y0..=y1.
    fn retangulo(x0: usize, x1: usize, y0: usize, y1: usize) -> Vec<bool> {
        (0..LADO * LADO).map(|p| (x0..=x1).contains(&(p % LADO)) && (y0..=y1).contains(&(p / LADO))).collect()
    }

    /// Disco de raio `r` centrado no meio da máscara.
    fn disco(r: f64) -> Vec<bool> {
        let c = (LADO as f64 - 1.0) / 2.0;
        (0..LADO * LADO)
            .map(|p| {
                let (dx, dy) = ((p % LADO) as f64 - c, (p / LADO) as f64 - c);
                dx * dx + dy * dy <= r * r
            })
            .collect()
    }

    #[test]
    fn mudanca_forma_desconta_mover_escalar_girar() {
        // Retângulo 20x8 e o mesmo girado 90°. Os dois passam por `forma_normalizada` (escala igual nos
        // eixos): o girado vira o mesmo retângulo 20x8, e a forma A não pode ser esticada por `normalizar`.
        let a = forma_normalizada(&retangulo(6, 25, 12, 19), LADO, LADO);
        let girado = forma_normalizada(&retangulo(12, 19, 6, 25), LADO, LADO);
        let v = mudanca_forma(&[a.clone(), girado]);
        assert!(v < 0.1, "{v}");

        // Quadrado 4x4 no canto e 20x20 no meio: mesma forma, outro tamanho e lugar.
        let pequeno = forma_normalizada(&retangulo(2, 5, 2, 5), LADO, LADO);
        let grande = forma_normalizada(&retangulo(10, 29, 10, 29), LADO, LADO);
        assert!(mudanca_forma(&[pequeno, grande]) < 1e-9);
    }

    #[test]
    fn mudanca_forma_disco_x_anel_e_grande() {
        // Retângulo x círculo daria só ~0,21: normalizado pela caixa, o retângulo vira quadrado cheio
        // e o disco cobre π/4 dele. Disco x anel são formas diferentes de verdade.
        let disco_cheio = forma_normalizada(&disco(10.0), LADO, LADO);
        let anel: Vec<bool> = disco(10.0).iter().zip(disco(7.0)).map(|(&a, b)| a && !b).collect();
        let m = mudanca_forma(&[disco_cheio, forma_normalizada(&anel, LADO, LADO)]);
        assert!(m > 0.3, "mudança {m}");
    }

    #[test]
    fn mudanca_forma_ignora_pares_com_forma_vazia() {
        let a = retangulo(2, 5, 2, 5);
        let vazia = vec![false; LADO * LADO];
        assert_eq!(mudanca_forma(&[a.clone()]), 0.0);
        assert_eq!(mudanca_forma(&[a.clone(), vazia.clone()]), 0.0);
        assert_eq!(mudanca_forma(&[vazia, a]), 0.0);
    }
}

/// Conjunto rotulado sintético (m3-03): parados = transformação de imagem de um quadro fixo;
/// animados = quadros reais de `quadro_alfa` em vida k/15, só de shapes que mudam de forma.
#[cfg(test)]
mod rotulado {
    use super::*;
    use crate::desenho::quadro_alfa;
    use crate::textura::{ler, Tex};

    /// Lado do quadro de alfa, em px (128: o fio do vento fica com 2 px ou mais).
    const N: usize = 128;
    /// Quadros por caso.
    const QUADROS: usize = 16;

    const ANEL: &str = include_str!("../criacao/texturas/anel.glint");
    const CORTE: &str = include_str!("../criacao/texturas/corte.glint");
    const CORTE_REALISTA: &str = include_str!("../criacao/texturas/corte_realista.glint");
    const ESTOURO: &str = include_str!("../criacao/texturas/estouro.glint");
    const FUMACA: &str = include_str!("../criacao/texturas/fumaca.glint");
    const VENTO: &str = include_str!("../criacao/texturas/vento.glint");
    const BRILHO_ESTRELA: &str = include_str!("../criacao/texturas/brilho_estrela.glint");

    #[derive(Debug, Clone, Copy)]
    enum Parado {
        Translacao,
        Escala,
        Rotacao,
        Fade,
    }

    /// Alfa NxN -> máscara (alfa > 0,25 do pico do quadro: fade não muda a forma) -> forma LADO x LADO. Usa `forma_normalizada` (quadrado da caixa),
    /// não `normalizar`: `normalizar` estica cada eixo, e uma rotação virava outra forma antes da métrica.
    fn forma_de(alfa: &[f32]) -> Vec<bool> {
        let pico = alfa.iter().cloned().fold(0.0f32, f32::max);
        let m: Vec<bool> = alfa.iter().map(|&a| a > 0.25 * pico).collect();
        forma_normalizada(&m, N, N)
    }

    /// Interpolação bilinear (como uma rotação antialiasada de verdade); fora do quadro vale 0.
    fn amostra(alfa: &[f32], x: f64, y: f64) -> f32 {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = ((x - x0) as f32, (y - y0) as f32);
        let at = |px: f64, py: f64| {
            if (0.0..N as f64).contains(&px) && (0.0..N as f64).contains(&py) {
                alfa[py as usize * N + px as usize]
            } else {
                0.0
            }
        };
        let topo = at(x0, y0) * (1.0 - fx) + at(x0 + 1.0, y0) * fx;
        let base = at(x0, y0 + 1.0) * (1.0 - fx) + at(x0 + 1.0, y0 + 1.0) * fx;
        topo * (1.0 - fy) + base * fy
    }

    /// Quadro `k` (de 0 a 15) da transformação parada: o caminho vai de 0 a 1 em 15 passos.
    fn aplica(alfa: &[f32], tr: Parado, k: usize) -> Vec<f32> {
        let f = k as f64 / (QUADROS - 1) as f64;
        let c = (N as f64 - 1.0) / 2.0;
        if let Parado::Fade = tr {
            let g = (1.0 - 0.7 * f) as f32;
            return alfa.iter().map(|a| a * g).collect();
        }
        (0..N * N)
            .map(|p| {
                let (x, y) = ((p % N) as f64, (p / N) as f64);
                let (sx, sy) = match tr {
                    // Desloca em círculo de raio 20 px (10 px na escala de 64).
                    Parado::Translacao => {
                        let a = 2.0 * std::f64::consts::PI * f;
                        (x - 20.0 * a.sin(), y - 20.0 * a.cos())
                    }
                    // Escala 0,6 -> 1,2 em torno do centro.
                    Parado::Escala => {
                        let s = 0.6 + 0.6 * f;
                        (c + (x - c) / s, c + (y - c) / s)
                    }
                    // Gira 0 -> 120° em torno do centro.
                    Parado::Rotacao => {
                        let (s, co) = (120.0 * f).to_radians().sin_cos();
                        let (dx, dy) = (x - c, y - c);
                        (c + co * dx + s * dy, c - s * dx + co * dy)
                    }
                    Parado::Fade => unreachable!(),
                };
                amostra(alfa, sx, sy)
            })
            .collect()
    }

    /// Um caso parado por transformação: 2 transformações por textura, 6 texturas = 12 casos.
    fn casos_parados() -> Vec<(String, Vec<Vec<bool>>)> {
        use Parado::*;
        let fontes = [
            ("corte", CORTE, "arco", [Translacao, Escala]),
            ("vento", VENTO, "fio", [Rotacao, Fade]),
            ("brilho_estrela", BRILHO_ESTRELA, "estrela", [Escala, Rotacao]),
            ("fumaca", FUMACA, "nuvem", [Translacao, Fade]),
            ("corte_realista", CORTE_REALISTA, "arco", [Rotacao, Translacao]),
            ("estouro", ESTOURO, "raio", [Escala, Fade]),
        ];
        let mut casos = Vec::new();
        for (nome, fonte, shape, trs) in fontes {
            let t = ler(fonte).unwrap();
            let a0 = quadro_alfa(&t, shape, 0.0, N as u32);
            for tr in trs {
                let quadros = (0..QUADROS).map(|k| forma_de(&aplica(&a0, tr, k))).collect();
                casos.push((format!("{nome}/{tr:?}"), quadros));
            }
        }
        casos
    }

    /// Os 16 quadros de `shape` em vida k/15.
    fn animado(fonte: &str, shape: &str) -> Vec<Vec<bool>> {
        let t: Tex = ler(fonte).unwrap();
        (0..QUADROS)
            .map(|k| forma_de(&quadro_alfa(&t, shape, k as f64 / (QUADROS - 1) as f64, N as u32)))
            .collect()
    }

    /// Soma `delta` a cada `seed = N` do texto.
    fn reseed(fonte: &str, delta: u32) -> String {
        const CHAVE: &str = "seed = ";
        let mut saida = String::new();
        let mut resto = fonte;
        while let Some(i) = resto.find(CHAVE) {
            let (antes, depois) = resto.split_at(i + CHAVE.len());
            saida.push_str(antes);
            let digitos = depois.bytes().take_while(u8::is_ascii_digit).count();
            let n: u32 = depois[..digitos].parse().unwrap();
            saida.push_str(&(n + delta).to_string());
            resto = &depois[digitos..];
        }
        saida.push_str(resto);
        saida
    }

    /// Só shapes que mudam de forma por rip/holes/sweep/grow. `circulo_magico` e `brilho_estrela`
    /// ficam de fora: só giram e escalam, e a métrica ignora isso de propósito.
    const ANIMADOS: [(&str, &str, &str); 6] = [
        ("anel", ANEL, "onda"),
        ("corte", CORTE, "arco"),
        ("corte_realista", CORTE_REALISTA, "arco"),
        ("estouro", ESTOURO, "raio"),
        ("fumaca", FUMACA, "nuvem"),
        ("vento", VENTO, "fio"),
    ];

    /// 6 shapes + as mesmas 6 com seed + 100 = 12 casos.
    fn casos_animados() -> Vec<(String, Vec<Vec<bool>>)> {
        let mut casos: Vec<(String, Vec<Vec<bool>>)> =
            ANIMADOS.iter().map(|&(nome, fonte, shape)| (nome.to_string(), animado(fonte, shape))).collect();
        for &(nome, fonte, shape) in &ANIMADOS {
            let outra = reseed(fonte, 100);
            casos.push((format!("{nome}/seed+100"), animado(&outra, shape)));
        }
        casos
    }

    #[test]
    fn metrica_separa_parado_de_animado() {
        let parados: Vec<(String, f64)> =
            casos_parados().into_iter().map(|(n, q)| (n, mudanca_forma(&q))).collect();
        let animados: Vec<(String, f64)> =
            casos_animados().into_iter().map(|(n, q)| (n, mudanca_forma(&q))).collect();
        assert_eq!(parados.len(), 12);
        assert_eq!(animados.len(), 12);
        for (n, v) in &parados {
            eprintln!("parado   {n:<26} {v:.4}");
        }
        for (n, v) in &animados {
            eprintln!("animado  {n:<26} {v:.4}");
        }
        let max_parado = parados.iter().map(|x| x.1).fold(f64::MIN, f64::max);
        let min_animado = animados.iter().map(|x| x.1).fold(f64::MAX, f64::min);
        let limiar = (max_parado + min_animado) / 2.0;
        eprintln!("max parado {max_parado:.4} | min animado {min_animado:.4} | limiar {limiar:.4}");
        assert!(
            max_parado < min_animado,
            "sem separação: max parado {max_parado:.4} >= min animado {min_animado:.4}"
        );
    }
}
