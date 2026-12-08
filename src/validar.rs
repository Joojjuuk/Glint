//! Validação de folha de textura, gerada ou trazida pronta (PLANO.md §3.3).

use crate::imagem::Imagem;

#[derive(Debug, Clone, PartialEq)]
pub enum Gravidade {
    Erro,
    Aviso,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Achado {
    pub gravidade: Gravidade,
    /// Índice do quadro (0 = primeiro, por linha), quando o achado é de um quadro.
    pub quadro: Option<usize>,
    pub texto: String,
    pub fonte: &'static str,
}

const FONTE_GRADE: &str = "doc ParticleEmitter.FlipbookIncompatible: size must be an exact multiple of the flipbook layout";
const FONTE_TAMANHO: &str = "comunidade; não confirmado na doc oficial";
const FONTE_MARGEM: &str = "vídeo 5 do estudo: a caixa da textura aparece";
const FONTE_COR: &str = "vídeos 1, 3 e 5 do estudo: textura branca tingida pelo jogo";
const FONTE_FORMA: &str = "lição de projeto real: PNG mexendo";
const FONTE_VAZIO: &str = "vídeo 4 do estudo";
const FONTE_MODERACAO: &str = "vídeo 5 do estudo: vermelho modera";

/// Alfa acima disso conta como pixel visível.
const ALFA_VISIVEL: u8 = 8;
/// Alfa acima disso conta como parte da forma (para a regra de mudança de forma).
const ALFA_FORMA: u8 = 64;
const MARGEM_MIN: usize = 4;
const LADO_FORMA: usize = 32;
const LIMITE_FORMA: f64 = 0.05;

/// Confere a folha. Buffer que não bate com w e h devolve lista vazia, sem achado: não há como
/// checar pixel com segurança. Imagens de `nova`, `de_alfa` e `abrir_png` sempre batem.
pub fn validar(img: &Imagem, colunas: u32, linhas: u32, tingida: bool) -> Vec<Achado> {
    if !buffer_ok(img) {
        let t = format!("imagem corrompida: {} bytes não batem com {}x{} RGBA", img.rgba.len(), img.w, img.h);
        return vec![achado(Gravidade::Erro, None, t, "integridade do arquivo")];
    }
    let mut achados = Vec::new();

    // 1. Grade: tamanho tem de ser múltiplo exato. Sem grade válida não há quadros para checar.
    let tamanho = quadro(img, colunas, linhas);
    if tamanho.is_none() {
        achados.push(achado(
            Gravidade::Erro,
            None,
            format!("{}x{} não divide em {colunas}x{linhas} quadros inteiros", img.w, img.h),
            FONTE_GRADE,
        ));
    }

    // 2. Quadrada, potência de 2, de 8 a 1024 px.
    let tamanho_ok = img.w == img.h && img.w.is_power_of_two() && (8..=1024).contains(&img.w);
    if !tamanho_ok {
        achados.push(achado(
            Gravidade::Aviso,
            None,
            format!("{}x{}: use quadrada, potência de 2, de 8 a 1024 px", img.w, img.h),
            FONTE_TAMANHO,
        ));
    }

    // 4 e 7: contagem de cor sobre todos os pixels visíveis.
    let (mut visiveis, mut coloridos, mut vermelhos) = (0u64, 0u64, 0u64);
    for p in img.rgba.chunks_exact(4).filter(|p| p[3] > ALFA_VISIVEL) {
        visiveis += 1;
        let max = p[0].max(p[1]).max(p[2]);
        let min = p[0].min(p[1]).min(p[2]);
        if max - min > 24 {
            coloridos += 1;
        }
        if p[0] > 150 && p[1] < 90 && p[2] < 90 {
            vermelhos += 1;
        }
    }
    // Mais de 2% dos visíveis coloridos.
    if tingida && coloridos * 50 > visiveis {
        achados.push(achado(
            Gravidade::Erro,
            None,
            format!("{coloridos} de {visiveis} pixels visíveis são coloridos; tingida pede branco ou cinza"),
            FONTE_COR,
        ));
    }
    // Mais de 5% dos visíveis vermelhos.
    if vermelhos * 20 > visiveis {
        achados.push(achado(
            Gravidade::Erro,
            None,
            "vermelho com cara de sangue: o Roblox pode moderar".into(),
            FONTE_MODERACAO,
        ));
    }

    if let Some((fw, fh)) = tamanho {
        let n = colunas as usize * linhas as usize;

        // 3. Margem: nenhum pixel visível a menos de 4 px da borda do quadro.
        for k in 0..n {
            let (x0, y0) = ((k % colunas as usize) * fw, (k / colunas as usize) * fh);
            let mut menor: Option<usize> = None;
            for y in 0..fh {
                for x in 0..fw {
                    if img.alfa((x0 + x) as u32, (y0 + y) as u32) > ALFA_VISIVEL {
                        let d = x.min(y).min(fw - 1 - x).min(fh - 1 - y);
                        if d < MARGEM_MIN && menor.map_or(true, |m| d < m) {
                            menor = Some(d);
                        }
                    }
                }
            }
            if let Some(d) = menor {
                achados.push(achado(
                    Gravidade::Erro,
                    Some(k),
                    format!("quadro {} encosta na borda ({d} px; mínimo {MARGEM_MIN} px)", k + 1),
                    FONTE_MARGEM,
                ));
            }
        }

        // 6. Primeiro quadro tem de ter algo.
        if (0..fh).all(|y| (0..fw).all(|x| img.alfa(x as u32, y as u32) <= ALFA_VISIVEL)) {
            achados.push(achado(Gravidade::Aviso, Some(0), "primeiro quadro vazio".into(), FONTE_VAZIO));
        }

        // 5. Os quadros têm de mudar de forma, não só de tamanho ou lugar. Só com grade válida
        // e mais de um quadro; nesses casos mudanca_forma mede de verdade.
        if n > 1 {
            let mudanca = mudanca_forma(img, colunas, linhas);
            if mudanca < LIMITE_FORMA {
                achados.push(achado(
                    Gravidade::Erro,
                    None,
                    format!(
                        "os quadros só mudam de tamanho ou lugar, não de forma (mudança {})",
                        format!("{mudanca:.2}").replace('.', ",")
                    ),
                    FONTE_FORMA,
                ));
            }
        }
    }

    achados
}

/// Média de (1 - IoU) entre quadros seguidos, em ordem de linha. Cada quadro é binarizado
/// (alfa > 64), recortado à caixa envolvente e reamostrado por vizinho mais próximo para 32x32.
/// Não desconta rotação. Devolve 0.0 quando não há o que medir: grade inválida, buffer
/// incoerente ou menos de 2 quadros.
pub fn mudanca_forma(img: &Imagem, colunas: u32, linhas: u32) -> f64 {
    let Some((fw, fh)) = quadro(img, colunas, linhas) else {
        return 0.0;
    };
    let n = colunas as usize * linhas as usize;
    if n < 2 {
        return 0.0;
    }
    let formas: Vec<Vec<bool>> = (0..n)
        .map(|k| {
            let (x0, y0) = ((k % colunas as usize) * fw, (k / colunas as usize) * fh);
            normalizar(&mascara(img, x0, y0, fw, fh), fw, fh)
        })
        .collect();
    let soma: f64 = formas.windows(2).map(|par| diferenca(&par[0], &par[1])).sum();
    soma / (n - 1) as f64
}

/// Tamanho de um quadro, se a grade divide a imagem em quadros inteiros e não vazios.
fn quadro(img: &Imagem, colunas: u32, linhas: u32) -> Option<(usize, usize)> {
    let grade_ok = colunas > 0 && linhas > 0 && img.w > 0 && img.h > 0 && img.w % colunas == 0 && img.h % linhas == 0;
    if !grade_ok || !buffer_ok(img) {
        return None;
    }
    Some(((img.w / colunas) as usize, (img.h / linhas) as usize))
}

/// Buffer RGBA coerente com w e h, checado sem estourar.
fn buffer_ok(img: &Imagem) -> bool {
    (img.w as usize).checked_mul(img.h as usize).and_then(|p| p.checked_mul(4)) == Some(img.rgba.len())
}

/// Quadro binarizado (alfa > 64), linha a linha.
fn mascara(img: &Imagem, x0: usize, y0: usize, fw: usize, fh: usize) -> Vec<bool> {
    let mut m = Vec::with_capacity(fw * fh);
    for y in 0..fh {
        for x in 0..fw {
            m.push(img.alfa((x0 + x) as u32, (y0 + y) as u32) > ALFA_FORMA);
        }
    }
    m
}

/// Recorta a caixa envolvente dos pixels ligados e reamostra por vizinho mais próximo para 32x32,
/// amostrando o centro de cada célula. Quadro vazio vira 32x32 de falso.
pub(crate) fn normalizar(m: &[bool], fw: usize, fh: usize) -> Vec<bool> {
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for y in 0..fh {
        for x in 0..fw {
            if m[y * fw + x] {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    if x0 == usize::MAX {
        return vec![false; LADO_FORMA * LADO_FORMA];
    }
    let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut saida = Vec::with_capacity(LADO_FORMA * LADO_FORMA);
    for v in 0..LADO_FORMA {
        let sy = y0 + (((v as f64 + 0.5) * bh as f64 / LADO_FORMA as f64) as usize).min(bh - 1);
        for u in 0..LADO_FORMA {
            let sx = x0 + (((u as f64 + 0.5) * bw as f64 / LADO_FORMA as f64) as usize).min(bw - 1);
            saida.push(m[sy * fw + sx]);
        }
    }
    saida
}

/// 1 - IoU booleano entre duas formas 32x32. Dois vazios dão 0.
fn diferenca(a: &[bool], b: &[bool]) -> f64 {
    let (inter, uniao) = a
        .iter()
        .zip(b)
        .fold((0u32, 0u32), |(i, u), (p, q)| (i + (*p && *q) as u32, u + (*p || *q) as u32));
    if uniao == 0 {
        0.0
    } else {
        1.0 - inter as f64 / uniao as f64
    }
}

fn achado(gravidade: Gravidade, quadro: Option<usize>, texto: String, fonte: &'static str) -> Achado {
    Achado { gravidade, quadro, texto, fonte }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::imagem::nova;

    /// Imagem branca opaca onde `pinta(x, y)` é verdadeiro, transparente no resto.
    fn branca(w: u32, h: u32, pinta: impl Fn(u32, u32) -> bool) -> Imagem {
        let mut img = nova(w, h);
        for y in 0..h {
            for x in 0..w {
                if pinta(x, y) {
                    img.por(x, y, [255, 255, 255, 255]);
                }
            }
        }
        img
    }

    fn com_fonte(achados: &[Achado], fonte: &str) -> Vec<Achado> {
        achados.iter().filter(|a| a.fonte == fonte).cloned().collect()
    }

    fn erros_de(achados: &[Achado], fonte: &str) -> usize {
        achados.iter().filter(|a| a.fonte == fonte && a.gravidade == Gravidade::Erro).count()
    }

    /// Folha 2x2 de círculos de raios diferentes, cada um no centro do seu quadro (32x32).
    fn circulos_de_escala(raios: [f64; 4]) -> Imagem {
        branca(64, 64, |x, y| {
            let (lx, ly) = ((x % 32) as f64 - 15.5, (y % 32) as f64 - 15.5);
            let r = raios[((y / 32) * 2 + x / 32) as usize];
            lx * lx + ly * ly <= r * r
        })
    }

    #[test]
    fn escala_sem_mudar_forma_e_erro_de_forma() {
        // Raios meio-inteiros: com raios inteiros o círculo ganha pontas de 1 px que o vizinho
        // mais próximo estica de jeito diferente em cada escala (medido com a métrica exata:
        // 0,064 para 6, 8, 10, 12). Com meio-inteiro a mudança fica em 0,047.
        let img = circulos_de_escala([6.5, 8.5, 10.5, 12.5]);
        let m = mudanca_forma(&img, 2, 2);
        assert!(m < 0.05, "mudança {m}");
        assert_eq!(erros_de(&validar(&img, 2, 2, false), FONTE_FORMA), 1);
    }

    #[test]
    fn formas_diferentes_nao_dao_erro_de_forma() {
        let img = branca(64, 64, |x, y| {
            let (lx, ly) = (x % 32, y % 32);
            let dentro = (4..=27).contains(&lx) && (4..=27).contains(&ly);
            match (y / 32) * 2 + x / 32 {
                // círculo
                0 => {
                    let (dx, dy) = (lx as f64 - 15.5, ly as f64 - 15.5);
                    dx * dx + dy * dy <= 81.0
                }
                // barra horizontal
                1 => dentro && (14..=17).contains(&ly),
                // barra vertical
                2 => dentro && (14..=17).contains(&lx),
                // xis
                _ => dentro && ((lx as i32 - ly as i32).abs() <= 1 || ((lx + ly) as i32 - 31).abs() <= 1),
            }
        });
        assert!(mudanca_forma(&img, 2, 2) > 0.05);
        assert_eq!(erros_de(&validar(&img, 2, 2, false), FONTE_FORMA), 0);
    }

    #[test]
    fn mover_e_escalar_nao_conta_como_mudanca() {
        // Quadro 0: quadrado 4x4 no canto. Quadro 1: quadrado 20x20 no meio. Mesma forma.
        let img = branca(64, 32, |x, y| {
            if x < 32 {
                (2..6).contains(&x) && (2..6).contains(&y)
            } else {
                (42..62).contains(&x) && (10..30).contains(&y)
            }
        });
        assert!(mudanca_forma(&img, 2, 1) < 1e-9);
    }

    #[test]
    fn mudanca_forma_zero_para_entrada_invalida() {
        assert_eq!(mudanca_forma(&nova(30, 30), 4, 4), 0.0);
        assert_eq!(mudanca_forma(&nova(30, 30), 0, 1), 0.0);
        // Um quadro só: nada para comparar.
        assert_eq!(mudanca_forma(&nova(8, 8), 1, 1), 0.0);
        // Buffer que não bate com w e h.
        let torta = Imagem { w: 8, h: 8, rgba: vec![0; 10] };
        assert_eq!(mudanca_forma(&torta, 2, 2), 0.0);
    }

    #[test]
    fn buffer_errado_da_erro_sem_panic() {
        let img = Imagem { w: 8, h: 8, rgba: vec![0; 10] };
        let a = validar(&img, 2, 2, true);
        assert!(a.len() == 1 && a[0].gravidade == Gravidade::Erro, "{a:?}");
    }

    #[test]
    fn pixel_a_1_px_da_borda_e_erro_de_margem() {
        // Quadro 2 (inferior esquerdo), pixel local (1, 5): 1 px da borda.
        // Quadro 0 tem pixel local (4, 4): está no limite permitido.
        let img = branca(64, 64, |x, y| (x, y) == (4, 4) || (x, y) == (1, 37));
        let achados = validar(&img, 2, 2, false);
        let margem = com_fonte(&achados, FONTE_MARGEM);
        assert_eq!(margem.len(), 1, "{margem:?}");
        assert_eq!(margem[0].gravidade, Gravidade::Erro);
        assert_eq!(margem[0].quadro, Some(2));
        assert!(margem[0].texto.contains("1 px"), "{}", margem[0].texto);
    }

    #[test]
    fn tamanho_100_e_aviso_de_potencia_de_2() {
        let img = nova(100, 100);
        let achados = validar(&img, 1, 1, false);
        let tam = com_fonte(&achados, FONTE_TAMANHO);
        assert_eq!(tam.len(), 1);
        assert_eq!(tam[0].gravidade, Gravidade::Aviso);
    }

    #[test]
    fn grade_que_nao_divide_e_erro() {
        let img = nova(30, 30);
        let achados = validar(&img, 4, 4, false);
        let grade = com_fonte(&achados, FONTE_GRADE);
        assert_eq!(grade.len(), 1);
        assert_eq!(grade[0].gravidade, Gravidade::Erro);
        assert_eq!(grade[0].quadro, None);
        // Grade zero também é erro de grade, não divisão por zero.
        assert_eq!(erros_de(&validar(&img, 0, 4, false), FONTE_GRADE), 1);
    }

    #[test]
    fn azul_puro_em_tingida_e_erro_de_cor() {
        let mut img = nova(8, 8);
        img.por(3, 3, [0, 0, 255, 255]);
        assert_eq!(erros_de(&validar(&img, 1, 1, true), FONTE_COR), 1);
        // Sem tingir, a mesma cor não é problema.
        assert_eq!(erros_de(&validar(&img, 1, 1, false), FONTE_COR), 0);
    }

    #[test]
    fn folha_vermelha_e_erro_de_moderacao() {
        let mut img = nova(8, 8);
        for y in 0..8 {
            for x in 0..8 {
                img.por(x, y, [200, 30, 30, 255]);
            }
        }
        assert_eq!(erros_de(&validar(&img, 1, 1, false), FONTE_MODERACAO), 1);
    }

    #[test]
    fn primeiro_quadro_vazio_e_aviso() {
        // Quadro 0 vazio, quadro 1 com um círculo.
        let img = branca(64, 32, |x, y| {
            let (dx, dy) = (x as f64 - 47.5, y as f64 - 15.5);
            x >= 32 && dx * dx + dy * dy <= 100.0
        });
        let achados = validar(&img, 2, 1, false);
        let vazio = com_fonte(&achados, FONTE_VAZIO);
        assert_eq!(vazio.len(), 1);
        assert_eq!(vazio[0].gravidade, Gravidade::Aviso);
        assert_eq!(vazio[0].quadro, Some(0));
    }
}
