//! The loaf's shape as numbers: footprint, height profile and score strokes.
//!
//! World units: a boule has a footprint radius of about 1 (so one unit is
//! roughly 11 cm); `x` runs left to right, `y` away from the viewer and `z`
//! up from the board.

use sourdough_sim::{CrumbType, Loaf, ScorePattern, Shape};

use crate::color::clamp01;
use crate::noise::hash01;

/// Footprint and profile of a loaf.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Form {
    pub shape: Shape,
    /// Half extent of the footprint along x and y.
    pub half_len: f32,
    pub half_wid: f32,
    /// Peak height.
    pub height: f32,
    /// Superellipse exponents: `a` flattens the top, `b` steepens the sides.
    pub a: f32,
    pub b: f32,
    /// How far the base lifts at the ends (an underproofed U-shaped bottom).
    pub curl: f32,
}

impl Form {
    pub fn of(loaf: &Loaf) -> Form {
        let at = &loaf.attrs;
        let spring = clamp01(at.spring);
        let proof = if at.proof.is_finite() { at.proof } else { 0.0 };
        let over = proof.clamp(0.0, 1.2);
        let under = (-proof).clamp(0.0, 1.2);
        let mut height = (0.5 + 0.6 * spring) * (1.0 - 0.15 * over);
        let mut spread = 1.0 + 0.1 * over + 0.05 * (1.0 - spring);
        // a flatter top and slumping sides when overproofed; a tight, tall
        // dome when underproofed
        let mut a = 2.1 + 1.1 * over - 0.2 * under;
        let mut b = 2.3 - 0.9 * over + 0.5 * under;
        match at.crumb_type {
            CrumbType::Collapsed => {
                height *= 1.12;
                a += 0.4;
                b -= 0.2;
            }
            CrumbType::Dense => {
                a += 0.3;
            }
            _ => {}
        }
        a = a.clamp(1.6, 4.0);
        b = b.clamp(1.15, 3.2);
        spread = spread.clamp(0.9, 1.35);
        let (half_len, half_wid, height) = match loaf.shape {
            Shape::Boule => (spread, spread, height),
            Shape::Batard => (1.36 * spread, 0.74 * spread, height * 0.94),
        };
        Form {
            shape: loaf.shape,
            half_len,
            half_wid,
            height,
            a,
            b,
            curl: 0.07 * under * height,
        }
    }

    /// Unit height (0..1) at normalised footprint radius `r`.
    #[inline]
    pub fn unit(&self, r: f32) -> f32 {
        if r >= 1.0 {
            0.0
        } else {
            (1.0 - r.max(0.0).powf(self.a)).powf(1.0 / self.b)
        }
    }

    /// Slope (dz/dx, dz/dy) of a dome of peak height `hgt` at ground point
    /// (x, y) with normalised radius `r`; steep but finite at the edge.
    #[inline]
    pub fn dome_slope(&self, x: f32, y: f32, r: f32, hgt: f32) -> (f32, f32) {
        let r = r.max(1e-3);
        let rc = r.min(0.995);
        let inner = (1.0 - rc.powf(self.a)).max(1e-4);
        let du = -(1.0 / self.b) * inner.powf(1.0 / self.b - 1.0) * self.a * rc.powf(self.a - 1.0);
        let dhdr = (hgt * du).max(-14.0);
        let (a2, b2) = (self.half_len * self.half_len, self.half_wid * self.half_wid);
        (dhdr * (x / a2) / r, dhdr * (y / b2) / r)
    }

    /// Normalised footprint radius of a ground point.
    #[inline]
    pub fn radius(&self, x: f32, y: f32) -> f32 {
        let (u, v) = (x / self.half_len, y / self.half_wid);
        (u * u + v * v).sqrt()
    }

    /// Height of the section through the middle (the cut face) at `x`.
    #[inline]
    pub fn top(&self, x: f32) -> f32 {
        self.height * self.unit((x / self.half_len).abs())
    }

    /// Base of the cut face at `x` (lifts at the ends when underproofed).
    #[inline]
    pub fn bottom(&self, x: f32) -> f32 {
        let u = (x / self.half_len).abs().min(1.0);
        self.curl * u.powi(4)
    }

    /// Largest footprint radius in world units.
    pub fn reach(&self) -> f32 {
        self.half_len.max(self.half_wid)
    }
}

/// One score: a polyline in normalised footprint coordinates (unit disc).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stroke {
    pub pts: Vec<(f32, f32)>,
    /// Which side lifts into an ear: +1 left of the direction of travel, -1 right.
    pub ear_side: f32,
    /// 1 for a main expansion cut, less for decorative ones.
    pub weight: f32,
}

fn line(a: (f32, f32), b: (f32, f32), ear_side: f32, weight: f32) -> Stroke {
    Stroke {
        pts: vec![a, b],
        ear_side,
        weight,
    }
}

fn arc(c: (f32, f32), r: f32, a0: f32, a1: f32, ear_side: f32, weight: f32) -> Stroke {
    let n = 14;
    let pts = (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect();
    Stroke {
        pts,
        ear_side,
        weight,
    }
}

/// The score strokes for a pattern. A little seeded wobble keeps two loaves
/// with the same pattern from being identical.
pub(crate) fn strokes(pattern: ScorePattern, shape: Shape, seed: u32) -> Vec<Stroke> {
    let j = |k: i32| (hash01(k, 3, seed) - 0.5) * 0.08;
    let mut out = match (pattern, shape) {
        (ScorePattern::None, _) => vec![],
        (ScorePattern::SingleSlash, Shape::Batard) => {
            // the classic: one long cut just off centre, slightly angled
            vec![line((-0.74, 0.08 + j(1)), (0.76, -0.12 + j(2)), 1.0, 1.0)]
        }
        (ScorePattern::SingleSlash, Shape::Boule) => {
            // a long curved cut across the top, offset towards the back
            vec![arc((0.05, -0.95 + j(1)), 1.18, 1.05, 2.15, -1.0, 1.0)]
        }
        (ScorePattern::Cross, _) => vec![
            line((-0.62, 0.0 + j(1)), (0.62, 0.0 + j(2)), 1.0, 0.85),
            line((0.0 + j(3), -0.62), (0.0 + j(4), 0.62), 1.0, 0.85),
        ],
        (ScorePattern::Square, _) => vec![
            line((-0.42, -0.58), (-0.42, 0.58), -1.0, 0.75),
            line((0.42, 0.58), (0.42, -0.58), -1.0, 0.75),
            line((-0.58, 0.42), (0.58, 0.42), 1.0, 0.75),
            line((0.58, -0.42), (-0.58, -0.42), 1.0, 0.75),
        ],
        (ScorePattern::Wheat, _) => {
            let mut v = vec![line((-0.78, 0.0), (0.78, 0.0), 1.0, 0.55)];
            for i in 0..5 {
                let u = -0.62 + i as f32 * 0.29;
                v.push(line((u, 0.07), (u + 0.17, 0.42 + j(i)), 1.0, 0.6));
                v.push(line(
                    (u + 0.12, -0.07),
                    (u + 0.29, -0.42 + j(i + 9)),
                    -1.0,
                    0.6,
                ));
            }
            v
        }
        (ScorePattern::Spiral, _) => (0..5)
            .map(|i| {
                let a0 = i as f32 * std::f32::consts::TAU / 5.0;
                let c = (0.30 * a0.cos(), 0.30 * a0.sin());
                arc(c, 0.42, a0 + 0.4, a0 + 2.1, 1.0, 0.6)
            })
            .collect(),
    };
    // batard strokes follow the long axis: squash decorative patterns a bit
    if shape == Shape::Batard && pattern != ScorePattern::SingleSlash {
        for s in &mut out {
            for p in &mut s.pts {
                p.1 *= 0.9;
            }
        }
    }
    out
}

/// Nearest point on a set of strokes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StrokeHit {
    /// Distance in world units.
    pub d: f32,
    /// Signed: positive on the ear side.
    pub side: f32,
    /// 0 at the ends of the stroke, 1 in the middle.
    pub taper: f32,
    pub weight: f32,
    /// Distance along the stroke from its start, in world units.
    pub along: f32,
}

/// Distance from world point (x, y) to the nearest stroke.
pub(crate) fn nearest_stroke(strokes: &[Stroke], form: &Form, x: f32, y: f32) -> Option<StrokeHit> {
    let (sx, sy) = (form.half_len, form.half_wid);
    let mut best: Option<StrokeHit> = None;
    for s in strokes {
        // total length for the taper
        let mut total = 0.0;
        for w in s.pts.windows(2) {
            total += (((w[1].0 - w[0].0) * sx).powi(2) + ((w[1].1 - w[0].1) * sy).powi(2)).sqrt();
        }
        let mut acc = 0.0;
        for w in s.pts.windows(2) {
            let (ax, ay) = (w[0].0 * sx, w[0].1 * sy);
            let (bx, by) = (w[1].0 * sx, w[1].1 * sy);
            let (dx, dy) = (bx - ax, by - ay);
            let len2 = (dx * dx + dy * dy).max(1e-9);
            let len = len2.sqrt();
            let t = (((x - ax) * dx + (y - ay) * dy) / len2).clamp(0.0, 1.0);
            let (px, py) = (ax + dx * t, ay + dy * t);
            let d = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
            if best.is_none_or(|b| d < b.d) {
                let cross = dx * (y - ay) - dy * (x - ax);
                let along = (acc + t * len) / total.max(1e-6);
                best = Some(StrokeHit {
                    d,
                    side: cross.signum() * s.ear_side,
                    taper: (along * std::f32::consts::PI).sin().max(0.0),
                    weight: s.weight,
                    along: acc + t * len,
                });
            }
            acc += len;
        }
    }
    best
}
