//! A plain RGB image with the few drawing operations the cards and the
//! README media need: rectangles, canvas blits at an integer scale, bitmap
//! text, ratatui buffers turned back into pixels, and PNG encoding.

use ratatui::buffer::Buffer;
use ratatui::style::Modifier;
use sourdough_render::PixelCanvas;
use sourdough_render::quantize::cell_pixels;

use crate::ExportError;
use crate::font;

/// sRGB, 8 bits per channel.
pub type Rgb8 = [u8; 3];

/// Parse `0xRRGGBB` into an sRGB triple.
pub const fn hex(v: u32) -> Rgb8 {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// An 8-bit sRGB image, row-major RGB triples.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Image {
    pub fn new(w: usize, h: usize, fill: Rgb8) -> Self {
        let mut px = Vec::with_capacity(w * h * 3);
        for _ in 0..w * h {
            px.extend_from_slice(&fill);
        }
        Self { w, h, px }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> Rgb8 {
        let i = (y * self.w + x) * 3;
        [self.px[i], self.px[i + 1], self.px[i + 2]]
    }

    #[inline]
    pub fn put(&mut self, x: usize, y: usize, c: Rgb8) {
        if x < self.w && y < self.h {
            let i = (y * self.w + x) * 3;
            self.px[i..i + 3].copy_from_slice(&c);
        }
    }

    /// Blend `c` over the pixel with opacity `a` (in sRGB; fine for UI).
    #[inline]
    pub fn blend(&mut self, x: usize, y: usize, c: Rgb8, a: f32) {
        if x < self.w && y < self.h {
            let p = self.get(x, y);
            let m = |i: usize| (p[i] as f32 + (c[i] as f32 - p[i] as f32) * a).round() as u8;
            self.put(x, y, [m(0), m(1), m(2)]);
        }
    }

    pub fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, c: Rgb8) {
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                self.put(xx, yy, c);
            }
        }
    }

    /// A one-pixel-wide (times `t`) rectangle outline.
    pub fn frame(&mut self, x: usize, y: usize, w: usize, h: usize, t: usize, c: Rgb8) {
        self.rect(x, y, w, t, c);
        self.rect(x, (y + h).saturating_sub(t), w, t, c);
        self.rect(x, y, t, h, c);
        self.rect((x + w).saturating_sub(t), y, t, h, c);
    }

    /// Copy `o` in with its top-left corner at (x, y), clipped.
    pub fn blit(&mut self, o: &Image, x: usize, y: usize) {
        for yy in 0..o.h {
            if y + yy >= self.h {
                break;
            }
            let n = o.w.min(self.w.saturating_sub(x));
            if n == 0 {
                break;
            }
            let src = &o.px[yy * o.w * 3..yy * o.w * 3 + n * 3];
            let di = ((y + yy) * self.w + x) * 3;
            self.px[di..di + n * 3].copy_from_slice(src);
        }
    }

    /// Draw a canvas with each canvas pixel a `scale` x `scale` square.
    pub fn canvas(&mut self, c: &PixelCanvas, x: usize, y: usize, scale: usize) {
        let s = scale.max(1);
        for cy in 0..c.height() {
            for cx in 0..c.width() {
                let col = c.get(cx, cy).to_srgb8();
                self.rect(x + cx * s, y + cy * s, s, s, col);
            }
        }
    }

    /// Draw text with the bitmap font, `px` output pixels per font pixel,
    /// starting at (x, y) (top-left of the first cell). Returns the width drawn.
    pub fn text(&mut self, x: usize, y: usize, px: usize, s: &str, c: Rgb8) -> usize {
        let px = px.max(1);
        let mut cx = x;
        for ch in s.chars() {
            font::draw_char(ch, cx, y, px, &mut |xx, yy| self.put(xx, yy, c));
            cx += font::CELL_W * px;
        }
        cx - x
    }

    /// Width in output pixels of `s` drawn at `px`.
    pub fn text_width(s: &str, px: usize) -> usize {
        s.chars().count() * font::CELL_W * px.max(1)
    }

    /// Encode as an 8-bit RGB PNG.
    pub fn to_png(&self) -> Result<Vec<u8>, ExportError> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.w as u32, self.h as u32);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::High);
            let mut wr = enc
                .write_header()
                .map_err(|e| ExportError::Encode(e.to_string()))?;
            wr.write_image_data(&self.px)
                .map_err(|e| ExportError::Encode(e.to_string()))?;
            wr.finish()
                .map_err(|e| ExportError::Encode(e.to_string()))?;
        }
        Ok(out)
    }

    /// Mix two images of the same size, `t` 0 gives `self`, 1 gives `o`.
    pub fn mix(&self, o: &Image, t: f32) -> Image {
        let px = self
            .px
            .iter()
            .zip(&o.px)
            .map(|(&a, &b)| (a as f32 + (b as f32 - a as f32) * t).round() as u8)
            .collect();
        Image {
            w: self.w,
            h: self.h,
            px,
        }
    }
}

fn is_block_symbol(sym: &str) -> bool {
    matches!(
        sym,
        " " | "\u{2580}" | "\u{2584}" | "\u{2588}" | "\u{2591}" | "\u{2592}" | "\u{2593}"
    )
}

/// A scene as a terminal would show it: the canvas behind, each canvas pixel
/// a `scale` square, with the text cells of `buf` (labels, overlays) drawn in
/// the bitmap font over their cell background. `buf` must cover the canvas
/// from its top-left corner, one cell per pixel column and two pixel rows.
pub fn scene_image(canvas: &PixelCanvas, buf: &Buffer, scale: usize) -> Image {
    let s = scale.max(1);
    let mut img = Image::new(canvas.width() * s, canvas.height() * s, [0, 0, 0]);
    img.canvas(canvas, 0, 0, s);
    let area = buf.area;
    let fpx = (s / font::CELL_W).max(1);
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buf[(area.x + x, area.y + y)];
            let sym = cell.symbol();
            // pack() writes flat art cells as spaces with fg == bg; a space
            // with distinct colours belongs to text (a panel or a label)
            let text_space = sym == " " && cell.fg != cell.bg;
            if (is_block_symbol(sym) && !text_space) || sym.chars().count() != 1 {
                continue;
            }
            let ch = sym.chars().next().unwrap_or(' ');
            let (f, b) = cell_pixels("\u{2580}", cell.fg, cell.bg);
            let (fg, bg) = if cell.modifier.contains(Modifier::REVERSED) {
                (b, f)
            } else {
                (f, b)
            };
            let (px, py) = (x as usize * s, y as usize * 2 * s);
            img.rect(px, py, s, 2 * s, bg);
            match ch {
                // line drawing joins up across cells
                '\u{2500}' | '\u{2501}' => {
                    let t = if ch == '\u{2501}' { 2 * fpx } else { fpx };
                    img.rect(px, py + s - t / 2, s, t, fg);
                }
                '\u{2502}' => img.rect(px + s / 2 - fpx / 2, py, fpx, 2 * s, fg),
                _ => {
                    let gx = px + s.saturating_sub(font::CELL_W * fpx) / 2 + fpx / 2;
                    let gy = py + (2 * s).saturating_sub(font::CELL_H * fpx) / 2;
                    font::draw_char(ch, gx, gy, fpx, &mut |xx, yy| img.put(xx, yy, fg));
                }
            }
        }
    }
    img
}

/// Surround an image with a plain dark border, the way a terminal window
/// shows its contents: `pad` pixels of near-black and a thin edge line.
pub fn terminal_frame(img: &Image, pad: usize) -> Image {
    let edge = 2;
    let w = img.w + 2 * (pad + edge);
    let h = img.h + 2 * (pad + edge);
    let mut out = Image::new(w, h, hex(0x0e0e10));
    out.frame(0, 0, w, h, edge, hex(0x2c2b2e));
    out.blit(img, pad + edge, pad + edge);
    out
}
