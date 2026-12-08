use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

/// Imagem RGBA 8 bits, linha a linha, 4 bytes por pixel.
#[derive(Debug, Clone, PartialEq)]
pub struct Imagem {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// Imagem transparente (tudo zero).
pub fn nova(w: u32, h: u32) -> Imagem {
    Imagem { w, h, rgba: vec![0; (w as usize) * (h as usize) * 4] }
}

/// Imagem de `[r, g, b, a]` por pixel, linha a linha (0.0..1.0, fora de faixa é cortado).
pub fn de_rgba(w: u32, h: u32, px: &[[f32; 4]]) -> Imagem {
    let mut img = nova(w, h);
    for (i, c) in px.iter().take((w as usize) * (h as usize)).enumerate() {
        let c = c.map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
        img.rgba[i * 4..i * 4 + 4].copy_from_slice(&c);
    }
    img
}

/// Imagem branca cujo alfa vem de `alfa` (0.0..1.0, fora de faixa é cortado).
pub fn de_alfa(w: u32, h: u32, alfa: &[f32]) -> Imagem {
    let px: Vec<[f32; 4]> = alfa.iter().map(|&a| [1.0, 1.0, 1.0, a]).collect();
    de_rgba(w, h, &px)
}

/// Redimensiona por vizinho mais próximo (amostra o centro de cada pixel de destino).
pub fn redimensionar(img: &Imagem, w: u32, h: u32) -> Imagem {
    let mut out = nova(w, h);
    for y in 0..h {
        let sy = (2 * y as u64 + 1) * img.h as u64 / (2 * h as u64);
        for x in 0..w {
            let sx = (2 * x as u64 + 1) * img.w as u64 / (2 * w as u64);
            out.por(x, y, img.px(sx as u32, sy as u32));
        }
    }
    out
}

/// Recupera cor e alfa de um quadro desenhado sobre preto (`preto`) e sobre branco (`branco`),
/// de mesmo tamanho. Alfa = 1 - média de (B - P) nos canais; cor = P / alfa (0 se alfa <= 0.004).
pub fn de_preto_branco(preto: &Imagem, branco: &Imagem) -> Imagem {
    let mut img = nova(preto.w, preto.h);
    let pares = preto.rgba.chunks_exact(4).zip(branco.rgba.chunks_exact(4));
    for (i, (p, b)) in pares.enumerate() {
        let diferenca: f32 = (0..3).map(|c| (b[c] as f32 - p[c] as f32) / 255.0).sum::<f32>() / 3.0;
        let alfa = (1.0 - diferenca).clamp(0.0, 1.0);
        let mut out = [0, 0, 0, (alfa * 255.0).round() as u8];
        for c in 0..3 {
            let cor = if alfa > 0.004 { (p[c] as f32 / 255.0 / alfa).min(1.0) } else { 0.0 };
            out[c] = (cor * 255.0).round() as u8;
        }
        img.rgba[i * 4..i * 4 + 4].copy_from_slice(&out);
    }
    img
}

impl Imagem {
    fn indice(&self, x: u32, y: u32) -> usize {
        ((y as usize) * (self.w as usize) + (x as usize)) * 4
    }

    pub fn px(&self, x: u32, y: u32) -> [u8; 4] {
        let i = self.indice(x, y);
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }

    pub fn por(&mut self, x: u32, y: u32, c: [u8; 4]) {
        let i = self.indice(x, y);
        self.rgba[i..i + 4].copy_from_slice(&c);
    }

    pub fn alfa(&self, x: u32, y: u32) -> u8 {
        self.rgba[self.indice(x, y) + 3]
    }
}

pub fn salvar_png(img: &Imagem, caminho: &Path) -> Result<(), String> {
    if img.rgba.len() != (img.w as usize) * (img.h as usize) * 4 {
        return Err(format!("buffer de {} bytes não bate com {}x{}", img.rgba.len(), img.w, img.h));
    }
    if let Some(pasta) = caminho.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(pasta).map_err(|e| format!("não consegui criar {}: {e}", pasta.display()))?;
    }
    let arq = File::create(caminho).map_err(|e| format!("não consegui criar {}: {e}", caminho.display()))?;
    let mut enc = png::Encoder::new(BufWriter::new(arq), img.w, img.h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut escritor = enc.write_header().map_err(|e| e.to_string())?;
    escritor.write_image_data(&img.rgba).map_err(|e| e.to_string())
}

pub fn abrir_png(caminho: &Path) -> Result<Imagem, String> {
    let arq = File::open(caminho).map_err(|e| format!("não consegui abrir {}: {e}", caminho.display()))?;
    // EXPAND: paleta vira RGB(A) (tRNS vira alfa) e cinza de 1, 2 e 4 bits vira 8 bits. STRIP_16: 16 bits viram 8.
    let mut decoder = png::Decoder::new(BufReader::new(arq));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut leitor = decoder.read_info().map_err(|e| e.to_string())?;
    let tamanho = leitor.output_buffer_size().ok_or("imagem grande demais")?;
    let mut buf = vec![0; tamanho];
    let info = leitor.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let buf = &buf[..info.buffer_size()];
    if info.bit_depth != png::BitDepth::Eight {
        return Err(format!("formato não suportado: {:?} {:?}", info.color_type, info.bit_depth));
    }
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf.to_vec(),
        png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        outro => return Err(format!("formato não suportado: {outro:?} {:?}", info.bit_depth)),
    };
    Ok(Imagem { w: info.width, h: info.height, rgba })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn caminho_temp(nome: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("glint-imagem-{}-{nome}", std::process::id())).join("img.png")
    }

    #[test]
    fn imagem_ida_e_volta() {
        let caminho = caminho_temp("ida-volta");
        let mut img = nova(3, 2);
        img.por(0, 0, [1, 2, 3, 4]);
        img.por(2, 1, [250, 128, 0, 255]);
        salvar_png(&img, &caminho).unwrap();
        let lida = abrir_png(&caminho).unwrap();
        assert_eq!(lida, img);
        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }

    #[test]
    fn imagem_de_alfa() {
        let img = de_alfa(2, 1, &[0.0, 1.0]);
        assert_eq!(img.alfa(0, 0), 0);
        assert_eq!(img.alfa(1, 0), 255);
        assert_eq!(img.px(1, 0), [255, 255, 255, 255]);
    }

    #[test]
    fn imagem_abre_rgb_e_grayalpha() {
        let caminho = caminho_temp("formatos");
        std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        let escrever = |cor: png::ColorType, dados: &[u8]| {
            let arq = File::create(&caminho).unwrap();
            let mut enc = png::Encoder::new(BufWriter::new(arq), 2, 1);
            enc.set_color(cor);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(dados).unwrap();
        };

        escrever(png::ColorType::Rgb, &[10, 20, 30, 40, 50, 60]);
        let rgb = abrir_png(&caminho).unwrap();
        assert_eq!(rgb.rgba, vec![10, 20, 30, 255, 40, 50, 60, 255]);

        escrever(png::ColorType::GrayscaleAlpha, &[100, 7, 200, 9]);
        let ga = abrir_png(&caminho).unwrap();
        assert_eq!(ga.rgba, vec![100, 100, 100, 7, 200, 200, 200, 9]);

        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }

    #[test]
    fn imagem_abre_indexado_com_trns() {
        let caminho = caminho_temp("indexado");
        std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        let arq = File::create(&caminho).unwrap();
        let mut enc = png::Encoder::new(BufWriter::new(arq), 2, 1);
        enc.set_color(png::ColorType::Indexed);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_palette(vec![255, 0, 0, 0, 0, 255]);
        enc.set_trns(vec![255, 0]);
        enc.write_header().unwrap().write_image_data(&[0, 1]).unwrap();
        let img = abrir_png(&caminho).unwrap();
        assert_eq!(img.rgba, vec![255, 0, 0, 255, 0, 0, 255, 0]);
        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }

    #[test]
    fn imagem_abre_cinza_1_bit_e_rgb_16_bits() {
        let caminho = caminho_temp("cinza-16");
        std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        let escrever = |cor: png::ColorType, bits: png::BitDepth, dados: &[u8]| {
            let arq = File::create(&caminho).unwrap();
            let mut enc = png::Encoder::new(BufWriter::new(arq), 2, 1);
            enc.set_color(cor);
            enc.set_depth(bits);
            enc.write_header().unwrap().write_image_data(dados).unwrap();
        };

        escrever(png::ColorType::Grayscale, png::BitDepth::One, &[0b1000_0000]);
        assert_eq!(abrir_png(&caminho).unwrap().rgba, vec![255, 255, 255, 255, 0, 0, 0, 255]);

        escrever(png::ColorType::Rgb, png::BitDepth::Sixteen, &[0xFF, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00]);
        assert_eq!(abrir_png(&caminho).unwrap().rgba, vec![255, 0, 128, 255, 0, 255, 0, 255]);

        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }

    #[test]
    fn imagem_salvar_cria_pasta() {
        let caminho = caminho_temp("pasta-nova").parent().unwrap().join("sub").join("x.png");
        salvar_png(&nova(1, 1), &caminho).unwrap();
        assert!(caminho.exists());
        let _ = std::fs::remove_dir_all(caminho.parent().unwrap().parent().unwrap());
    }
}
