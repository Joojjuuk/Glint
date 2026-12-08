use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

/// RGBA image, 8 bits, row by row, 4 bytes per pixel.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// Transparent image (all zeros).
pub fn new(w: u32, h: u32) -> Image {
    Image { w, h, rgba: vec![0; (w as usize) * (h as usize) * 4] }
}

/// Image from `[r, g, b, a]` per pixel, row by row (0.0..1.0, out-of-range values are clamped).
pub fn from_rgba(w: u32, h: u32, px: &[[f32; 4]]) -> Image {
    let mut img = new(w, h);
    for (i, c) in px.iter().take((w as usize) * (h as usize)).enumerate() {
        let c = c.map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
        img.rgba[i * 4..i * 4 + 4].copy_from_slice(&c);
    }
    img
}

/// White image whose alpha comes from `alpha` (0.0..1.0, out-of-range values are clamped).
pub fn from_alpha(w: u32, h: u32, alpha: &[f32]) -> Image {
    let px: Vec<[f32; 4]> = alpha.iter().map(|&a| [1.0, 1.0, 1.0, a]).collect();
    from_rgba(w, h, &px)
}

/// Resizes by nearest neighbor (samples the center of each target pixel).
pub fn resize(img: &Image, w: u32, h: u32) -> Image {
    let mut out = new(w, h);
    for y in 0..h {
        let sy = (2 * y as u64 + 1) * img.h as u64 / (2 * h as u64);
        for x in 0..w {
            let sx = (2 * x as u64 + 1) * img.w as u64 / (2 * w as u64);
            out.put(x, y, img.px(sx as u32, sy as u32));
        }
    }
    out
}

/// Recovers color and alpha of a frame drawn over black (`black`) and over white (`white`),
/// same size. Alpha = 1 - mean of (white - black) over the channels; color = black / alpha
/// (0 if alpha <= 0.004).
pub fn from_black_white(black: &Image, white: &Image) -> Image {
    let mut img = new(black.w, black.h);
    let pairs = black.rgba.chunks_exact(4).zip(white.rgba.chunks_exact(4));
    for (i, (p, b)) in pairs.enumerate() {
        let diff: f32 = (0..3).map(|c| (b[c] as f32 - p[c] as f32) / 255.0).sum::<f32>() / 3.0;
        let alpha = (1.0 - diff).clamp(0.0, 1.0);
        let mut out = [0, 0, 0, (alpha * 255.0).round() as u8];
        for c in 0..3 {
            let color = if alpha > 0.004 { (p[c] as f32 / 255.0 / alpha).min(1.0) } else { 0.0 };
            out[c] = (color * 255.0).round() as u8;
        }
        img.rgba[i * 4..i * 4 + 4].copy_from_slice(&out);
    }
    img
}

impl Image {
    fn index(&self, x: u32, y: u32) -> usize {
        ((y as usize) * (self.w as usize) + (x as usize)) * 4
    }

    pub fn px(&self, x: u32, y: u32) -> [u8; 4] {
        let i = self.index(x, y);
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }

    pub fn put(&mut self, x: u32, y: u32, c: [u8; 4]) {
        let i = self.index(x, y);
        self.rgba[i..i + 4].copy_from_slice(&c);
    }

    pub fn alpha(&self, x: u32, y: u32) -> u8 {
        self.rgba[self.index(x, y) + 3]
    }
}

pub fn save_png(img: &Image, path: &Path) -> Result<(), String> {
    if img.rgba.len() != (img.w as usize) * (img.h as usize) * 4 {
        return Err(format!("buffer of {} bytes does not match {}x{}", img.rgba.len(), img.w, img.h));
    }
    if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    }
    let file = File::create(path).map_err(|e| format!("could not create {}: {e}", path.display()))?;
    let mut enc = png::Encoder::new(BufWriter::new(file), img.w, img.h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&img.rgba).map_err(|e| e.to_string())
}

pub fn open_png(path: &Path) -> Result<Image, String> {
    let file = File::open(path).map_err(|e| format!("could not open {}: {e}", path.display()))?;
    // EXPAND: palette becomes RGB(A) (tRNS becomes alpha) and 1, 2 and 4 bit gray becomes 8 bit. STRIP_16: 16 bit becomes 8.
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let size = reader.output_buffer_size().ok_or("image too large")?;
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let buf = &buf[..info.buffer_size()];
    if info.bit_depth != png::BitDepth::Eight {
        return Err(format!("unsupported format: {:?} {:?}", info.color_type, info.bit_depth));
    }
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf.to_vec(),
        png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        other => return Err(format!("unsupported format: {other:?} {:?}", info.bit_depth)),
    };
    Ok(Image { w: info.width, h: info.height, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("glint-image-{}-{name}", std::process::id())).join("img.png")
    }

    #[test]
    fn image_round_trip() {
        let path = temp_path("round-trip");
        let mut img = new(3, 2);
        img.put(0, 0, [1, 2, 3, 4]);
        img.put(2, 1, [250, 128, 0, 255]);
        save_png(&img, &path).unwrap();
        let read = open_png(&path).unwrap();
        assert_eq!(read, img);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn image_from_alpha() {
        let img = from_alpha(2, 1, &[0.0, 1.0]);
        assert_eq!(img.alpha(0, 0), 0);
        assert_eq!(img.alpha(1, 0), 255);
        assert_eq!(img.px(1, 0), [255, 255, 255, 255]);
    }

    #[test]
    fn image_opens_rgb_and_gray_alpha() {
        let path = temp_path("formats");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let write = |color: png::ColorType, data: &[u8]| {
            let file = File::create(&path).unwrap();
            let mut enc = png::Encoder::new(BufWriter::new(file), 2, 1);
            enc.set_color(color);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(data).unwrap();
        };

        write(png::ColorType::Rgb, &[10, 20, 30, 40, 50, 60]);
        let rgb = open_png(&path).unwrap();
        assert_eq!(rgb.rgba, vec![10, 20, 30, 255, 40, 50, 60, 255]);

        write(png::ColorType::GrayscaleAlpha, &[100, 7, 200, 9]);
        let ga = open_png(&path).unwrap();
        assert_eq!(ga.rgba, vec![100, 100, 100, 7, 200, 200, 200, 9]);

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn image_opens_indexed_with_trns() {
        let path = temp_path("indexed");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = File::create(&path).unwrap();
        let mut enc = png::Encoder::new(BufWriter::new(file), 2, 1);
        enc.set_color(png::ColorType::Indexed);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_palette(vec![255, 0, 0, 0, 0, 255]);
        enc.set_trns(vec![255, 0]);
        enc.write_header().unwrap().write_image_data(&[0, 1]).unwrap();
        let img = open_png(&path).unwrap();
        assert_eq!(img.rgba, vec![255, 0, 0, 255, 0, 0, 255, 0]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn image_opens_1_bit_gray_and_rgb_16_bit() {
        let path = temp_path("gray-16");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let write = |color: png::ColorType, bits: png::BitDepth, data: &[u8]| {
            let file = File::create(&path).unwrap();
            let mut enc = png::Encoder::new(BufWriter::new(file), 2, 1);
            enc.set_color(color);
            enc.set_depth(bits);
            enc.write_header().unwrap().write_image_data(data).unwrap();
        };

        write(png::ColorType::Grayscale, png::BitDepth::One, &[0b1000_0000]);
        assert_eq!(open_png(&path).unwrap().rgba, vec![255, 255, 255, 255, 0, 0, 0, 255]);

        write(png::ColorType::Rgb, png::BitDepth::Sixteen, &[0xFF, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00]);
        assert_eq!(open_png(&path).unwrap().rgba, vec![255, 0, 128, 255, 0, 255, 0, 255]);

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn image_save_creates_folder() {
        let path = temp_path("new-folder").parent().unwrap().join("sub").join("x.png");
        save_png(&new(1, 1), &path).unwrap();
        assert!(path.exists());
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }
}
