//! The pixel canvas: linear-light RGB, two pixels per terminal cell vertically.

use crate::color::{Gradient, Lin};

/// A linear-light RGB pixel buffer. Pixel (x, y) maps to terminal cell
/// (x, y / 2); even rows are the upper half of a cell, odd rows the lower half.
#[derive(Clone, Debug, Default)]
pub struct PixelCanvas {
    w: usize,
    h: usize,
    px: Vec<Lin>,
}

impl PixelCanvas {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            px: vec![Lin::BLACK; w * h],
        }
    }

    /// A canvas sized for a cell area: `cols` wide, `rows * 2` tall.
    pub fn for_cells(cols: u16, rows: u16) -> Self {
        Self::new(cols as usize, rows as usize * 2)
    }

    /// Resize, keeping the allocation where possible. Contents are cleared to black.
    pub fn resize(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.px.clear();
        self.px.resize(w * h, Lin::BLACK);
    }

    #[inline]
    pub fn width(&self) -> usize {
        self.w
    }

    #[inline]
    pub fn height(&self) -> usize {
        self.h
    }

    pub fn pixels(&self) -> &[Lin] {
        &self.px
    }

    pub fn pixels_mut(&mut self) -> &mut [Lin] {
        &mut self.px
    }

    pub fn clear(&mut self, c: Lin) {
        self.px.fill(c);
    }

    #[inline]
    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> Lin {
        self.px[y * self.w + x]
    }

    /// Clamped read; out-of-range coordinates read the nearest edge pixel.
    #[inline]
    pub fn get_clamped(&self, x: i32, y: i32) -> Lin {
        if self.w == 0 || self.h == 0 {
            return Lin::BLACK;
        }
        let x = x.clamp(0, self.w as i32 - 1) as usize;
        let y = y.clamp(0, self.h as i32 - 1) as usize;
        self.px[y * self.w + x]
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, c: Lin) {
        if self.in_bounds(x, y) {
            let w = self.w;
            self.px[y as usize * w + x as usize] = c;
        }
    }

    /// Alpha-blend `c` over the pixel, in linear light.
    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, c: Lin, a: f32) {
        if a <= 0.0 || !self.in_bounds(x, y) {
            return;
        }
        let w = self.w;
        let p = &mut self.px[y as usize * w + x as usize];
        *p = p.lerp(c, a.min(1.0));
    }

    /// Additive light.
    #[inline]
    pub fn add(&mut self, x: i32, y: i32, c: Lin) {
        if self.in_bounds(x, y) {
            let w = self.w;
            self.px[y as usize * w + x as usize] += c;
        }
    }

    /// Multiply the pixel by `k` per channel.
    #[inline]
    pub fn mul(&mut self, x: i32, y: i32, k: Lin) {
        if self.in_bounds(x, y) {
            let w = self.w;
            let p = &mut self.px[y as usize * w + x as usize];
            *p = *p * k;
        }
    }

    /// Fill rows `y0..y1` with a vertical gradient (gradient position 0 at y0).
    pub fn fill_vgradient(&mut self, y0: usize, y1: usize, g: &Gradient) {
        let y1 = y1.min(self.h);
        if y1 <= y0 {
            return;
        }
        let span = (y1 - y0).max(1) as f32;
        for y in y0..y1 {
            let c = g.at((y - y0) as f32 / span);
            let row = &mut self.px[y * self.w..(y + 1) * self.w];
            row.fill(c);
        }
    }

    /// Soft-edged filled ellipse blended over the canvas.
    #[allow(clippy::too_many_arguments)]
    pub fn soft_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, soft: f32, c: Lin, a: f32) {
        let (x0, x1) = (
            (cx - rx - soft).floor() as i32,
            (cx + rx + soft).ceil() as i32,
        );
        let (y0, y1) = (
            (cy - ry - soft).floor() as i32,
            (cy + ry + soft).ceil() as i32,
        );
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = (x as f32 + 0.5 - cx) / rx.max(0.01);
                let dy = (y as f32 + 0.5 - cy) / ry.max(0.01);
                let d = (dx * dx + dy * dy).sqrt();
                // approximate distance in pixels from the edge
                let edge = (1.0 - d) * rx.min(ry);
                let k = crate::color::smoothstep(-soft, soft, edge);
                self.blend(x, y, c, k * a);
            }
        }
    }

    /// The whole canvas as 8-bit sRGB, row-major RGB triples.
    pub fn to_srgb8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 3);
        for p in &self.px {
            out.extend_from_slice(&p.to_srgb8());
        }
        out
    }
}
