//! A supersampled paint layer with coverage, composited onto the canvas with
//! a box filter. Silhouettes and crumb holes are drawn here so their edges
//! come out anti-aliased at half-block resolution.

use crate::canvas::PixelCanvas;
use crate::color::Lin;

/// Subpixels per canvas pixel along each axis.
pub(crate) const SS: usize = 2;

#[derive(Clone, Debug, Default)]
pub(crate) struct Layer {
    pub w: usize,
    pub h: usize,
    pub col: Vec<Lin>,
    pub a: Vec<f32>,
}

impl Layer {
    /// A clear layer for a canvas of `cw` x `ch` pixels.
    pub fn for_canvas(cw: usize, ch: usize) -> Self {
        let (w, h) = (cw * SS, ch * SS);
        Self {
            w,
            h,
            col: vec![Lin::BLACK; w * h],
            a: vec![0.0; w * h],
        }
    }

    pub fn clear(&mut self) {
        self.col.fill(Lin::BLACK);
        self.a.fill(0.0);
    }

    #[inline]
    pub fn put(&mut self, x: i32, y: i32, c: Lin) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let i = y as usize * self.w + x as usize;
            self.col[i] = c;
            self.a[i] = 1.0;
        }
    }

    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, c: Lin, a: f32) {
        if a <= 0.0 || x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            return;
        }
        let i = y as usize * self.w + x as usize;
        let a = a.min(1.0);
        // straight alpha over
        let a0 = self.a[i];
        let out = a + a0 * (1.0 - a);
        if out > 0.0 {
            self.col[i] = (c * a + self.col[i] * (a0 * (1.0 - a))) * (1.0 / out);
        }
        self.a[i] = out;
    }

    /// Box-filter the layer down and blend it over the canvas.
    pub fn composite(&self, c: &mut PixelCanvas) {
        let (cw, ch) = (c.width().min(self.w / SS), c.height().min(self.h / SS));
        let inv = 1.0 / (SS * SS) as f32;
        for y in 0..ch {
            for x in 0..cw {
                let mut acc = Lin::BLACK;
                let mut a = 0.0;
                for sy in 0..SS {
                    let row = (y * SS + sy) * self.w + x * SS;
                    for sx in 0..SS {
                        let k = self.a[row + sx];
                        acc += self.col[row + sx] * k;
                        a += k;
                    }
                }
                if a > 0.0 {
                    let col = acc * (1.0 / a);
                    c.blend(x as i32, y as i32, col, a * inv);
                }
            }
        }
    }
}
