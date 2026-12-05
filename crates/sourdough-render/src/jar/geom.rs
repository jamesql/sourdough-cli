//! Where the jar and the room sit on a canvas of a given pixel size.
//! Everything is derived from the canvas size, so the jar is the same
//! normalised object at every resolution.

/// Pixel-space layout of the scene. y grows downwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geom {
    pub w: f32,
    pub h: f32,
    /// Jar centre line.
    pub cx: f32,
    /// Outer and inner half-widths of the glass.
    pub r_out: f32,
    pub r_in: f32,
    /// Ellipse minor/major ratio: how far we look down onto circles.
    pub tilt: f32,
    /// Centre of the outer base ellipse.
    pub base_y: f32,
    /// Centre of the inner floor ellipse (v = 0).
    pub floor_y: f32,
    /// Centre of the inner top ellipse (v = 1).
    pub top_y: f32,
    /// Centre of the rim ellipse (top of the glass).
    pub rim_y: f32,
    /// Where the wall meets the counter, and the counter's front edge.
    pub counter_y: f32,
    pub counter_front: f32,
}

impl Geom {
    /// Layout for a `w` x `h` pixel canvas. `small` shrinks the jar (dried
    /// storage shows a little jar of flakes).
    pub fn new(w: usize, h: usize, small: bool) -> Self {
        let (wf, hf) = (w as f32, h as f32);
        let counter_y = (hf * 0.79).round();
        let counter_front = (hf * 0.95).round();
        let base_front = counter_y + (counter_front - counter_y) * 0.62;
        let tilt = 0.3;
        let top_margin = hf * 0.035;
        // cover adds about 0.12 of the jar height above the rim
        let mut jar_h = (base_front - top_margin) / (1.12 + tilt * 0.36);
        if small {
            jar_h *= 0.58;
        }
        let mut r_out = jar_h * 0.36;
        let max_r = wf * 0.30;
        if r_out > max_r {
            r_out = max_r;
            jar_h = r_out / 0.36;
        }
        let base_y = base_front - tilt * r_out;
        let rim_y = base_y - jar_h;
        let glass = (r_out * 0.07).max(1.0);
        let r_in = r_out - glass;
        let floor_y = base_y - (jar_h * 0.05).max(1.4);
        let top_y = rim_y + glass * 0.6;
        let cx = if wf > hf * 1.4 { wf * 0.56 } else { wf * 0.5 };
        let cx = if small { wf * 0.58 } else { cx };
        Self {
            w: wf,
            h: hf,
            cx: cx.round(),
            r_out,
            r_in,
            tilt,
            base_y,
            floor_y,
            top_y,
            rim_y,
            counter_y,
            counter_front,
        }
    }

    /// Inner height in pixels between v = 0 and v = 1.
    #[inline]
    pub fn hpx(&self) -> f32 {
        self.floor_y - self.top_y
    }

    /// Jar height, base to rim, in pixels.
    #[inline]
    pub fn jar_h(&self) -> f32 {
        self.base_y - self.rim_y
    }

    /// Screen y of the centre of the level-`v` ellipse.
    #[inline]
    pub fn v_to_y(&self, v: f32) -> f32 {
        self.floor_y - self.hpx() * v
    }

    /// Vertical offset of the front of the inner ellipse at across-position `s`.
    #[inline]
    pub fn e_in(&self, s: f32) -> f32 {
        self.tilt * self.r_in * (1.0 - s * s).max(0.0).sqrt()
    }

    #[inline]
    pub fn e_out(&self, s: f32) -> f32 {
        self.tilt * self.r_out * (1.0 - s * s).max(0.0).sqrt()
    }
}
