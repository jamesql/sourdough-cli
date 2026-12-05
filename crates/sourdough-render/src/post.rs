//! Post passes on the canvas: glow (bloom) and vignette.

use crate::canvas::PixelCanvas;
use crate::color::Lin;

/// Bright parts to a half-resolution side buffer, two box-blur passes,
/// additive composite. Keeps its scratch buffers between frames.
#[derive(Clone, Debug, Default)]
pub struct Glow {
    a: Vec<Lin>,
    b: Vec<Lin>,
}

impl Glow {
    /// `threshold` is in linear luma; `strength` scales the added light;
    /// `radius` is the blur radius in canvas pixels.
    pub fn apply(&mut self, c: &mut PixelCanvas, threshold: f32, strength: f32, radius: f32) {
        let (w, h) = (c.width(), c.height());
        if w < 4 || h < 4 || strength <= 0.0 {
            return;
        }
        let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
        self.a.clear();
        self.a.resize(hw * hh, Lin::BLACK);
        self.b.clear();
        self.b.resize(hw * hh, Lin::BLACK);
        // bright pass + 2x downsample
        for y in 0..hh {
            for x in 0..hw {
                let mut s = Lin::BLACK;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = c.get_clamped((x * 2 + dx) as i32, (y * 2 + dy) as i32);
                    let l = p.luma();
                    if l > threshold {
                        s += p * ((l - threshold) / l.max(1e-4));
                    }
                }
                self.a[y * hw + x] = s * 0.25;
            }
        }
        let r = ((radius * 0.5).round() as i32).max(1);
        for _ in 0..2 {
            box_blur_h(&self.a, &mut self.b, hw, hh, r);
            box_blur_v(&self.b, &mut self.a, hw, hh, r);
        }
        // bilinear upsample and add
        let px = c.pixels_mut();
        for y in 0..h {
            let fy = (y as f32 + 0.5) * 0.5 - 0.5;
            let y0 = fy.floor().clamp(0.0, (hh - 1) as f32) as usize;
            let y1 = (y0 + 1).min(hh - 1);
            let ty = (fy - y0 as f32).clamp(0.0, 1.0);
            for x in 0..w {
                let fx = (x as f32 + 0.5) * 0.5 - 0.5;
                let x0 = fx.floor().clamp(0.0, (hw - 1) as f32) as usize;
                let x1 = (x0 + 1).min(hw - 1);
                let tx = (fx - x0 as f32).clamp(0.0, 1.0);
                let top = self.a[y0 * hw + x0].lerp(self.a[y0 * hw + x1], tx);
                let bot = self.a[y1 * hw + x0].lerp(self.a[y1 * hw + x1], tx);
                px[y * w + x] += top.lerp(bot, ty) * strength;
            }
        }
    }
}

fn box_blur_h(src: &[Lin], dst: &mut [Lin], w: usize, h: usize, r: i32) {
    let inv = 1.0 / (2 * r + 1) as f32;
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let at = |i: i32| row[i.clamp(0, w as i32 - 1) as usize];
        let mut acc = Lin::BLACK;
        for i in -r..=r {
            acc += at(i);
        }
        for x in 0..w as i32 {
            dst[y * w + x as usize] = acc * inv;
            acc += at(x + r + 1);
            acc = acc - at(x - r);
        }
    }
}

fn box_blur_v(src: &[Lin], dst: &mut [Lin], w: usize, h: usize, r: i32) {
    let inv = 1.0 / (2 * r + 1) as f32;
    for x in 0..w {
        let at = |i: i32| src[i.clamp(0, h as i32 - 1) as usize * w + x];
        let mut acc = Lin::BLACK;
        for i in -r..=r {
            acc += at(i);
        }
        for y in 0..h as i32 {
            dst[y as usize * w + x] = acc * inv;
            acc += at(y + r + 1);
            acc = acc - at(y - r);
        }
    }
}

/// Darken towards the corners. `strength` 0..1.
pub fn vignette(c: &mut PixelCanvas, strength: f32) {
    let (w, h) = (c.width(), c.height());
    if w == 0 || h == 0 {
        return;
    }
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let px = c.pixels_mut();
    for y in 0..h {
        let dy = (y as f32 + 0.5 - cy) / cy;
        for x in 0..w {
            let dx = (x as f32 + 0.5 - cx) / cx;
            let d2 = dx * dx * 0.8 + dy * dy;
            let k = 1.0 - strength * (d2 * 0.5).min(1.0).powf(1.4);
            px[y * w + x] = px[y * w + x] * k;
        }
    }
}
