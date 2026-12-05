//! Shared by the examples: turning a ratatui buffer into a PNG (each canvas
//! pixel a square block, text drawn with a tiny bitmap font) and a strip of
//! frames.

#![allow(dead_code)]

use std::fs::File;
use std::io::{self, BufWriter};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use sourdough_render::quantize::cell_pixels;

pub fn crop_buffer(buf: &Buffer, (x, y, w, h): (u16, u16, u16, u16)) -> Buffer {
    let r = Rect::new(x, y, w, h).intersection(buf.area);
    let mut out = Buffer::empty(Rect::new(0, 0, r.width, r.height));
    for yy in 0..r.height {
        for xx in 0..r.width {
            out[(xx, yy)] = buf[(r.x + xx, r.y + yy)].clone();
        }
    }
    out
}

pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Image {
    pub fn new(w: usize, h: usize, fill: [u8; 3]) -> Self {
        let mut px = Vec::with_capacity(w * h * 3);
        for _ in 0..w * h {
            px.extend_from_slice(&fill);
        }
        Self { w, h, px }
    }

    pub fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, c: [u8; 3]) {
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                let i = (yy * self.w + xx) * 3;
                self.px[i..i + 3].copy_from_slice(&c);
            }
        }
    }

    pub fn blit(&mut self, o: &Image, x: usize, y: usize) {
        for yy in 0..o.h {
            if y + yy >= self.h {
                break;
            }
            let src = &o.px[yy * o.w * 3..(yy + 1) * o.w * 3];
            let n = o.w.min(self.w.saturating_sub(x));
            let di = ((y + yy) * self.w + x) * 3;
            self.px[di..di + n * 3].copy_from_slice(&src[..n * 3]);
        }
    }
}

/// Each cell becomes `scale` x `2*scale` pixels: two square canvas pixels.
/// Text cells are drawn with a tiny bitmap font so labels stay readable.
pub fn buffer_image(buf: &Buffer, scale: u32) -> Image {
    let s = scale.max(1) as usize;
    let area = buf.area;
    let mut img = Image::new(
        area.width as usize * s,
        area.height as usize * s * 2,
        [0, 0, 0],
    );
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buf[(area.x + x, area.y + y)];
            let sym = cell.symbol();
            let (top, bot) = cell_pixels(sym, cell.fg, cell.bg);
            let (px, py) = (x as usize * s, y as usize * s * 2);
            let reversed = cell.modifier.contains(Modifier::REVERSED);
            let is_text = sym.chars().count() == 1
                && !matches!(
                    sym,
                    " " | "\u{2580}"
                        | "\u{2584}"
                        | "\u{2588}"
                        | "\u{2591}"
                        | "\u{2592}"
                        | "\u{2593}"
                );
            if is_text {
                let (f, b) = cell_pixels("\u{2580}", cell.fg, cell.bg);
                let (fg, bg) = if reversed { (b, f) } else { (f, b) };
                img.rect(px, py, s, s * 2, bg);
                draw_glyph(&mut img, px, py, s, sym.chars().next().unwrap_or(' '), fg);
            } else {
                img.rect(px, py, s, s, top);
                img.rect(px, py + s, s, s, bot);
            }
        }
    }
    img
}

fn glyph_bits(c: char) -> &'static str {
    match c.to_ascii_uppercase() {
        'A' => "010101111101101",
        'B' => "110101110101110",
        'C' => "011100100100011",
        'D' => "110101101101110",
        'E' => "111100110100111",
        'F' => "111100110100100",
        'G' => "011100101101011",
        'H' => "101101111101101",
        'I' => "111010010010111",
        'J' => "001001001101010",
        'K' => "101101110101101",
        'L' => "100100100100111",
        'M' => "101111111101101",
        'N' => "110101101101101",
        'O' => "010101101101010",
        'P' => "110101110100100",
        'Q' => "010101101110011",
        'R' => "110101110101101",
        'S' => "011100010001110",
        'T' => "111010010010010",
        'U' => "101101101101111",
        'V' => "101101101101010",
        'W' => "101101111111101",
        'X' => "101101010101101",
        'Y' => "101101010010010",
        'Z' => "111001010100111",
        '0' => "111101101101111",
        '1' => "010110010010111",
        '2' => "110001010100111",
        '3' => "110001010001110",
        '4' => "101101111001001",
        '5' => "111100110001110",
        '6' => "011100111101111",
        '7' => "111001010010010",
        '8' => "111101111101111",
        '9' => "111101111001110",
        '.' => "000000000000010",
        ':' => "000010000010000",
        '-' => "000000111000000",
        '/' => "001001010100100",
        '%' => "101001010100101",
        '?' => "110001010000010",
        ',' => "000000000010100",
        '(' => "010100100100010",
        ')' => "010001001001010",
        '+' => "000010111010000",
        '|' | '\u{2502}' => "010010010010010",
        '\u{2501}' | '\u{2500}' => "000000111000000",
        '\u{25b2}' | '^' => "000010111000000",
        '\u{25cf}' => "000111111111000",
        '\u{00b7}' => "000000010000000",
        _ => "000000000000000",
    }
}

fn draw_glyph(img: &mut Image, x: usize, y: usize, s: usize, c: char, col: [u8; 3]) {
    // 3x5 glyph centred in an s x 2s cell
    let u = (s / 4).max(1);
    let gx = x + (s.saturating_sub(3 * u)) / 2;
    let gy = y + (2 * s).saturating_sub(5 * u) / 2;
    for (i, b) in glyph_bits(c).bytes().enumerate() {
        if b == b'1' {
            img.rect(gx + (i % 3) * u, gy + (i / 3) * u, u, u, col);
        }
    }
}

pub fn write_png(path: &str, img: &Image) -> io::Result<()> {
    if let Some(dir) = std::path::Path::new(path).parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir)?;
        }
    }
    let w = BufWriter::new(File::create(path)?);
    let mut enc = png::Encoder::new(w, img.w as u32, img.h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(io::Error::other)?;
    writer.write_image_data(&img.px).map_err(io::Error::other)?;
    Ok(())
}

/// Tile frames side by side with a small gap.
pub fn strip(frames: &[Image], gap: usize) -> Image {
    let (tw, th) = (frames[0].w, frames[0].h);
    let mut img = Image::new(frames.len() * (tw + gap) + gap, th + 2 * gap, [10, 10, 12]);
    for (i, t) in frames.iter().enumerate() {
        img.blit(t, gap + i * (tw + gap), gap);
    }
    img
}

/// A buffer as an image, optionally cropped to (x, y, w, h) cells.
pub fn image_of(buf: &Buffer, crop: Option<(u16, u16, u16, u16)>, scale: u32) -> Image {
    match crop {
        Some(c) => buffer_image(&crop_buffer(buf, c), scale),
        None => buffer_image(buf, scale),
    }
}
