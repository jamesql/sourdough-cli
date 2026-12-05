//! The loaf as a heightfield over its footprint, with the surface detail
//! (browning, flour rings, blisters, score, blowouts) baked into texel
//! channels once per loaf. Each frame turns those channels into heights and
//! lit colours for the current oven spring, score opening and crust colour,
//! and a voxel-space renderer draws it from any elevation and rotation.

use std::sync::OnceLock;

use sourdough_sim::{Loaf, ScorePattern};

use super::form::{Form, Stroke, nearest_stroke, strokes};
use super::layer::{Layer, SS};
use crate::color::{Gradient, Lin, clamp01, smoothstep};
use crate::noise::{fbm, hash01, noise2, worley};

/// Crust colour along the browning scale of `LoafAttrs::crust_colour`:
/// 0 pale cream, 0.5 deep golden, 0.8 mahogany, 1 burnt.
pub(crate) fn crust_gradient() -> &'static Gradient {
    static G: OnceLock<Gradient> = OnceLock::new();
    G.get_or_init(|| {
        Gradient::new(&[
            (0.00, Lin::hex(0xecdcb4)),
            (0.15, Lin::hex(0xe4c88e)),
            (0.30, Lin::hex(0xd6a962)),
            (0.45, Lin::hex(0xc08943)),
            (0.58, Lin::hex(0xa36b32)),
            (0.70, Lin::hex(0x825026)),
            (0.80, Lin::hex(0x633a1c)),
            (0.90, Lin::hex(0x432714)),
            (1.00, Lin::hex(0x251a12)),
        ])
    })
}

/// What the model needs to know about a loaf beyond its form.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spec {
    pub form: Form,
    pub pattern: ScorePattern,
    pub seed: u32,
    /// Banneton flour, 0..1.
    pub flour: f32,
    pub blisters: f32,
    pub blowout: f32,
    pub ear: f32,
}

impl Spec {
    pub fn of(loaf: &Loaf) -> Spec {
        let seed = seed32(loaf.seed);
        let at = &loaf.attrs;
        // rye and wholemeal doughs are proofed with more rice or rye flour
        let flour = 0.45 + 0.25 * hash01(1, 2, seed) + 0.4 * loaf.flour_rye.clamp(0.0, 1.0);
        Spec {
            form: Form::of(loaf),
            pattern: loaf.score_pattern,
            seed,
            flour: flour.min(1.0),
            blisters: clamp01(at.blisters),
            blowout: clamp01(at.blowout),
            ear: clamp01(at.ear),
        }
    }
}

pub(crate) fn seed32(seed: u64) -> u32 {
    (seed ^ (seed >> 32)) as u32 ^ 0x5bd1_e995
}

/// Static texel channels of a loaf surface.
#[derive(Clone, Debug)]
pub(crate) struct Model {
    pub spec: Spec,
    pub nx: usize,
    pub ny: usize,
    pub x0: f32,
    pub y0: f32,
    pub ts: f32,
    shape: Vec<f32>,
    rad: Vec<f32>,
    sd: Vec<f32>,
    side: Vec<f32>,
    taper: Vec<f32>,
    weight: Vec<f32>,
    bump: Vec<f32>,
    brown: Vec<f32>,
    flour: Vec<f32>,
    blister: Vec<f32>,
    blow: Vec<f32>,
    tear: Vec<f32>,
}

/// Per-frame look of the loaf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Params {
    /// Peak height in world units.
    pub height: f32,
    /// How far the scores have opened, 0..1.
    pub open: f32,
    /// Crust colour, same scale as `LoafAttrs::crust_colour`.
    pub crust: f32,
    /// 0 baked .. 1 raw dough.
    pub dough: f32,
    pub dough_col: Lin,
    /// Multiplier on the banneton flour.
    pub flour_k: f32,
}

/// Lighting for a frame, in camera space (x right, y away, z up).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Light {
    pub key: (f32, f32, f32),
    pub key_col: Lin,
    pub fill: (f32, f32, f32),
    pub fill_col: Lin,
    pub amb: Lin,
}

impl Light {
    /// Window light from the upper left, a little in front.
    pub fn window(col: Lin, amb: f32) -> Light {
        Light {
            key: norm3(-0.62, -0.38, 0.69),
            key_col: col * 1.05,
            fill: norm3(0.8, -0.3, 0.3),
            fill_col: Lin::new(0.20, 0.22, 0.26) * amb,
            amb: Lin::new(0.30, 0.29, 0.28) * amb,
        }
    }
}

#[inline]
pub(crate) fn norm3(x: f32, y: f32, z: f32) -> (f32, f32, f32) {
    let l = (x * x + y * y + z * z).sqrt().max(1e-6);
    (x / l, y / l, z / l)
}

#[inline]
fn dot3(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    a.0 * b.0 + a.1 * b.1 + a.2 * b.2
}

#[inline]
fn rot2(p: (f32, f32), a: f32) -> (f32, f32) {
    let (s, c) = a.sin_cos();
    (p.0 * c - p.1 * s, p.0 * s + p.1 * c)
}

impl Model {
    pub fn new(spec: Spec) -> Model {
        let f = &spec.form;
        let seed = spec.seed;
        let ts = f.reach() * 2.08 / 150.0;
        let nx = ((f.half_len * 2.08) / ts).ceil() as usize + 2;
        let ny = ((f.half_wid * 2.08) / ts).ceil() as usize + 2;
        let x0 = -(nx as f32) * ts * 0.5;
        let y0 = -(ny as f32) * ts * 0.5;
        let n = nx * ny;
        let mut m = Model {
            nx,
            ny,
            x0,
            y0,
            ts,
            shape: vec![0.0; n],
            rad: vec![9.0; n],
            sd: vec![9.0; n],
            side: vec![0.0; n],
            taper: vec![0.0; n],
            weight: vec![0.0; n],
            bump: vec![0.0; n],
            brown: vec![0.0; n],
            flour: vec![0.0; n],
            blister: vec![0.0; n],
            blow: vec![0.0; n],
            tear: vec![0.0; n],
            spec: spec.clone(),
        };
        let st: Vec<Stroke> = strokes(spec.pattern, f.shape, seed);
        // blowout: a tear low on the side facing the viewer
        let blow_a = -std::f32::consts::FRAC_PI_2 + (hash01(5, 5, seed) - 0.5) * 1.1;
        let rings = 8.0 + 2.0 * hash01(9, 9, seed);
        for j in 0..ny {
            for i in 0..nx {
                let k = j * nx + i;
                let x = x0 + (i as f32 + 0.5) * ts;
                let y = y0 + (j as f32 + 0.5) * ts;
                let rr = f.radius(x, y);
                m.shape[k] = f.unit(rr);
                m.rad[k] = rr;
                let lump = 0.035 * fbm(x * 1.3, y * 1.3, 2, seed ^ 0x13)
                    + 0.012 * fbm(x * 7.0, y * 7.0, 3, seed ^ 0x17);
                m.bump[k] = lump;
                m.brown[k] = 0.16 * fbm(x * 2.6, y * 2.6, 3, seed ^ 0x19)
                    + 0.05 * fbm(x * 11.0, y * 11.0, 2, seed ^ 0x1d);
                if let Some(hit) = nearest_stroke(&st, f, x, y) {
                    m.sd[k] = hit.d;
                    m.side[k] = hit.side;
                    m.taper[k] = hit.taper;
                    m.weight[k] = hit.weight;
                    // the torn crust in an opened score: stretched sheets
                    // running along the cut, broken by cross tears
                    let (a, d) = (hit.along, hit.d * hit.side.signum());
                    let streak = noise2(a * 5.0, d * 60.0, seed ^ 0x51);
                    let cross = noise2(a * 26.0, d * 9.0, seed ^ 0x53);
                    let fleck = hash01(i as i32, j as i32, seed ^ 0x55);
                    m.tear[k] = 0.55 * streak + 0.3 * cross + 0.35 * (fleck - 0.5);
                }
                // banneton flour: a spiral of cane rings, patchy
                let ang = y.atan2(x) / std::f32::consts::TAU;
                let ph = rr * rings + ang;
                let ring = 0.5 + 0.5 * (ph * std::f32::consts::TAU).cos();
                let ring = smoothstep(0.6, 0.98, ring);
                let patch = smoothstep(-0.25, 0.45, fbm(x * 2.2, y * 2.2, 3, seed ^ 0x23));
                let centre = smoothstep(0.08, 0.3, rr);
                // only what lay in the basket: the top and upper sides
                let upper = 1.0 - smoothstep(0.72, 0.9, rr);
                let dust = 0.26 + 0.7 * ring * centre;
                m.flour[k] = clamp01(spec.flour * dust * patch * upper);
                // blisters: small bubbles, densest where the skin was stretched thin
                if spec.blisters > 0.01 {
                    let w = worley(x * 26.0, y * 26.0, seed ^ 0x31);
                    let keep = (w.id >> 8) as f32 / (1u32 << 24) as f32;
                    if keep < spec.blisters * 0.9 {
                        let rad = 0.22 + 0.2 * ((w.id & 0xff) as f32 / 255.0);
                        m.blister[k] = smoothstep(rad, rad * 0.35, w.f1);
                    }
                    let w2 = worley(x * 47.0, y * 47.0, seed ^ 0x37);
                    if ((w2.id >> 8) as f32 / (1u32 << 24) as f32) < spec.blisters * 0.7 {
                        m.blister[k] = m.blister[k].max(smoothstep(0.3, 0.1, w2.f1) * 0.8);
                    }
                }
                if spec.blowout > 0.03 {
                    let da = (y.atan2(x) - blow_a + std::f32::consts::PI)
                        .rem_euclid(std::f32::consts::TAU)
                        - std::f32::consts::PI;
                    let span = 0.35 + 0.55 * spec.blowout;
                    let jag = 0.05 * noise2(x * 14.0, y * 14.0, seed ^ 0x47)
                        + 0.03 * noise2(x * 31.0, y * 31.0, seed ^ 0x4b);
                    let width =
                        (0.035 + 0.06 * spec.blowout) * (1.0 - (da / span).powi(2)).max(0.0);
                    let band = (rr - 0.80 - jag).abs();
                    if da.abs() < span && band < width {
                        m.blow[k] = smoothstep(width, width * 0.3, band);
                    }
                }
            }
        }
        m
    }

    #[inline]
    fn idx(&self, i: usize, j: usize) -> usize {
        j * self.nx + i
    }

    /// Heights and lit colours for one frame. The light is given in camera
    /// space and rotated into the loaf's frame by `rot`.
    pub fn frame(&self, p: &Params, light: &Light, view: (f32, f32, f32), rot: f32) -> Frame {
        let (nx, ny) = (self.nx, self.ny);
        let n = nx * ny;
        let mut h = vec![0.0f32; n];
        let mut alb = vec![Lin::BLACK; n];
        let mut gloss = vec![0.0f32; n];
        let mut cav = vec![0.0f32; n];
        let mut bare = vec![0.0f32; n];
        let mut flour = vec![0.0f32; n];
        let hgt = p.height.max(0.01);
        let open = clamp01(p.open);
        let ear = self.spec.ear;
        let grad = crust_gradient();
        let flour_base = Lin::new(0.86, 0.84, 0.79);
        for k in 0..n {
            let s = self.shape[k];
            if s <= 0.0 {
                continue;
            }
            let edge = smoothstep(1.0, 0.72, self.rad[k]);
            let mut z = hgt * s + self.bump[k] * hgt * edge;
            let (d, tp, wgt) = (self.sd[k], self.taper[k], self.weight[k]);
            // Across a score, from the front edge to the ear: the bloom (the
            // opened, torn crust, paler and rough) sinking towards the cut;
            // a steep wall under the ear; the crest, thin and burnt dark;
            // then the ear's outer skin falling back to the dome.
            let mut bloom = 0.0;
            let mut lip = 0.0;
            let mut hollow = 0.0;
            let mut crest = 0.0;
            if wgt > 0.0 {
                let sd = if self.side[k] > 0.0 { d } else { -d };
                let lift = ear * open;
                let wb = (0.016 + (0.08 + 0.17 * ear) * open * wgt) * (0.25 + 0.75 * tp);
                let depth = hgt * (0.03 + 0.08 * open) * wgt * tp * edge;
                let sc = (0.03 + 0.06 * lift) * (0.4 + 0.6 * tp);
                let ew = (0.05 + 0.17 * lift) * wgt * (0.3 + 0.7 * tp);
                let eh = hgt * (0.01 + 0.27 * ear) * open * wgt * tp.powf(0.6) * edge;
                if sd < 0.0 {
                    if sd > -wb {
                        let u = -sd / wb;
                        let g = 1.0 - u * u;
                        z -= depth * g;
                        bloom = smoothstep(1.0, 0.7, u);
                        hollow = g * g;
                    }
                } else if sd < sc {
                    let u = sd / sc;
                    z += -depth + (depth + eh) * smoothstep(0.0, 1.0, u);
                    bloom = 1.0 - smoothstep(0.2, 0.6, u);
                    lip = smoothstep(0.3, 0.65, u);
                    // the underside of the flap, overhanging the bloom
                    hollow = (0.8 - 0.5 * u)
                        .max(smoothstep(0.35, 0.7, u) * smoothstep(1.0, 0.75, u) * lift);
                } else if sd < sc + ew {
                    let q = (sd - sc) / ew;
                    z += eh * (1.0 - q) * (1.0 - q) * (1.0 + 2.0 * q);
                    lip = smoothstep(0.5, 0.05, q);
                    crest = smoothstep(0.3, 0.0, q);
                }
                lip *= smoothstep(0.05, 0.45, lift) * wgt;
                crest *= smoothstep(0.3, 0.7, lift) * wgt;
            }
            let blow = self.blow[k];
            z -= blow * hgt * 0.06;
            z += self.blister[k] * 0.006 * (1.0 - p.dough);
            h[k] = z.max(0.002);
            // texel-sized detail would smear down the steep sides; let the
            // per-sample grain and mottling carry those
            let (xk, yk) = (
                self.x0 + ((k % nx) as f32 + 0.5) * self.ts,
                self.y0 + ((k / nx) as f32 + 0.5) * self.ts,
            );
            let (sx, sy) = self
                .spec
                .form
                .dome_slope(xk, yk, self.spec.form.radius(xk, yk), hgt);
            let flat = 1.0 - smoothstep(0.9, 2.2, (sx * sx + sy * sy).sqrt());
            let baked = 1.0 - p.dough;
            // colour: browning scale, then dough, flour, blisters, crackle
            let tear = self.tear[k];
            let b = p.crust
                + self.brown[k] * (0.4 + p.crust) * (0.3 + 0.7 * flat)
                + lip * (0.12 + 0.5 * ear) * open
                - bloom * (0.17 + 0.36 * p.crust) * (0.4 + 0.6 * open)
                + bloom * tear * 0.45
                + (s - 0.55) * 0.14
                - blow * 0.22;
            let mut c = grad.at(b);
            // the opened score shows paler, rougher crust
            if bloom > 0.0 || blow > 0.0 {
                let rough = 1.0 + (0.3 * tear + 0.08) * bloom.max(blow) * baked;
                c = c * rough;
            }
            if p.dough > 0.0 {
                let raw = p.dough_col * (1.0 + 0.04 * self.brown[k]);
                c = c.lerp(raw, p.dough);
            }
            let fl = self.flour[k]
                * p.flour_k
                * (1.0 - bloom)
                * (1.0 - lip)
                * (1.0 - blow)
                * (1.0 - smoothstep(1.3, 3.6, (sx * sx + sy * sy).sqrt()));
            let bl = self.blister[k] * baked * (1.0 - fl) * flat;
            // blisters: pale glossy bubbles on a darker ring
            c = c.lerp(c * 1.6 + Lin::gray(0.03), bl * 0.75);
            alb[k] = c;
            flour[k] = fl;
            // bare crust takes the mottling and crackle, applied per sample
            bare[k] = baked * (1.0 - fl) * (1.0 - bloom) * (1.0 - 0.6 * lip) * (1.0 - blow);
            gloss[k] = 0.025
                + 0.30 * bl
                + 0.06 * p.dough * (1.0 - fl)
                + (0.07 * lip + 0.25 * crest) * baked;
            cav[k] = (hollow * (0.35 + 0.45 * open)).max(blow * 0.8);
        }
        // light into the loaf's frame
        let l3 = |v: (f32, f32, f32)| {
            let (x, y) = rot2((v.0, v.1), rot);
            (x, y, v.2)
        };
        let key = l3(light.key);
        let vw = l3(view);
        let ts = self.ts;
        let (kx, ky) = (key.0, key.1);
        let klen = (kx * kx + ky * ky).sqrt().max(1e-4);
        let slope = key.2 / klen;
        let mut tex = vec![Texel::default(); n];
        for j in 0..ny {
            for i in 0..nx {
                let k = self.idx(i, j);
                // finite differences of the detail only; the dome's own
                // slope is exact per sample
                let det = |ii: usize, jj: usize| {
                    let kk = self.idx(ii.min(nx - 1), jj.min(ny - 1));
                    if self.shape[kk] > 0.0 {
                        h[kk] - hgt * self.shape[kk]
                    } else {
                        0.0
                    }
                };
                let inner = smoothstep(1.0, 0.82, self.rad[k]);
                let gx = (det(i + 1, j) - det(i.saturating_sub(1), j)) / (2.0 * ts) * inner;
                let gy = (det(i, j + 1) - det(i, j.saturating_sub(1))) / (2.0 * ts) * inner;
                let a = if self.shape[k] > 0.0 {
                    alb[k]
                } else {
                    // borrow the nearest inside colour so bilinear edges stay clean
                    nearest_inside(&alb, &self.shape, nx, ny, i, j)
                };
                // shadows from the ear and score walls
                let mut sh = 1.0;
                if self.sd[k] < 0.3 && self.shape[k] > 0.0 {
                    let z0 = h[k];
                    for st in 1..14 {
                        let t = st as f32 * ts;
                        let xx = i as f32 + kx / klen * st as f32;
                        let yy = j as f32 + ky / klen * st as f32;
                        if xx < 0.0 || yy < 0.0 || xx >= nx as f32 || yy >= ny as f32 {
                            break;
                        }
                        let hs = h[self.idx(xx as usize, yy as usize)];
                        if hs > z0 + t * slope + 0.004 {
                            sh = 0.35;
                            break;
                        }
                    }
                }
                tex[k] = Texel {
                    alb: a,
                    gloss: gloss[k],
                    cav: cav[k],
                    bare: bare[k],
                    flour: flour[k],
                    sh,
                    gx,
                    gy,
                };
            }
        }
        let det = (0..n)
            .map(|k| {
                if self.shape[k] > 0.0 {
                    h[k] - hgt * self.shape[k]
                } else {
                    0.0
                }
            })
            .collect();
        let fill = l3(light.fill);
        Frame {
            det,
            tex,
            hgt,
            form: self.spec.form.clone(),
            key,
            fill,
            vw,
            half: norm3(key.0 + vw.0, key.1 + vw.1, key.2 + vw.2),
            key_col: light.key_col,
            fill_col: light.fill_col,
            amb: light.amb,
            crackle: smoothstep(0.3, 0.75, p.crust) * (1.0 - p.dough),
            flour: flour_base.mix(grad.at(p.crust * 0.5), 0.25 * p.crust * (1.0 - p.dough)),
        }
    }
}

fn nearest_inside(alb: &[Lin], shape: &[f32], nx: usize, ny: usize, i: usize, j: usize) -> Lin {
    for r in 1..4i32 {
        for (di, dj) in [
            (-r, 0),
            (r, 0),
            (0, -r),
            (0, r),
            (-r, -r),
            (r, r),
            (-r, r),
            (r, -r),
        ] {
            let (ii, jj) = (i as i32 + di, j as i32 + dj);
            if ii >= 0 && jj >= 0 && (ii as usize) < nx && (jj as usize) < ny {
                let k = jj as usize * nx + ii as usize;
                if shape[k] > 0.0 {
                    return alb[k];
                }
            }
        }
    }
    Lin::BLACK
}

/// Surface look of one texel, before lighting.
#[derive(Clone, Copy, Debug, Default)]
struct Texel {
    alb: Lin,
    gloss: f32,
    cav: f32,
    bare: f32,
    flour: f32,
    sh: f32,
    gx: f32,
    gy: f32,
}

impl Texel {
    #[inline]
    fn lerp(&self, o: &Texel, t: f32) -> Texel {
        Texel {
            alb: self.alb.lerp(o.alb, t),
            gloss: self.gloss + (o.gloss - self.gloss) * t,
            cav: self.cav + (o.cav - self.cav) * t,
            bare: self.bare + (o.bare - self.bare) * t,
            flour: self.flour + (o.flour - self.flour) * t,
            sh: self.sh + (o.sh - self.sh) * t,
            gx: self.gx + (o.gx - self.gx) * t,
            gy: self.gy + (o.gy - self.gy) * t,
        }
    }
}

/// Surface coordinates for procedural detail: the footprint, with points on
/// the sides pushed outwards by how far below the top they sit, so a texture
/// keeps its proportions down a steep side instead of streaking.
#[inline]
fn unwrap(x: f32, y: f32, hz: f32, hgt: f32) -> (f32, f32) {
    let rw = (x * x + y * y).sqrt().max(0.05);
    let k = 1.0 + (hgt - hz).max(0.0) / rw;
    (x * k, y * k)
}

/// A point on the surface under a camera ray: world position, footprint
/// radius, height, and its texel cell with the bilinear weights.
#[derive(Clone, Copy, Debug)]
struct Hit {
    x: f32,
    y: f32,
    r: f32,
    hz: f32,
    k: usize,
    tx: f32,
    ty: f32,
}

/// One frame of the surface: detail heights and texel looks, lit per sample.
#[derive(Clone, Debug)]
pub(crate) struct Frame {
    det: Vec<f32>,
    tex: Vec<Texel>,
    hgt: f32,
    form: Form,
    key: (f32, f32, f32),
    fill: (f32, f32, f32),
    vw: (f32, f32, f32),
    half: (f32, f32, f32),
    key_col: Lin,
    fill_col: Lin,
    amb: Lin,
    /// Strength of the crust crackle, from the browning.
    crackle: f32,
    /// Colour of the banneton flour on this crust.
    flour: Lin,
}

impl Frame {
    /// (height, lit colour) at world (x, y): the exact dome plus bilinear
    /// detail, lit with the dome's exact normal so steep sides stay smooth.
    #[inline]
    fn height(&self, m: &Model, x: f32, y: f32) -> Option<Hit> {
        let f = &self.form;
        let r = f.radius(x, y);
        let base = self.hgt * f.unit(r);
        if base <= 0.0 {
            return None;
        }
        let fx = (x - m.x0) / m.ts - 0.5;
        let fy = (y - m.y0) / m.ts - 0.5;
        if fx < 0.0 || fy < 0.0 || fx >= (m.nx - 1) as f32 || fy >= (m.ny - 1) as f32 {
            return None;
        }
        let (i, j) = (fx as usize, fy as usize);
        let (tx, ty) = (fx - i as f32, fy - j as f32);
        let k = j * m.nx + i;
        let d = &self.det;
        let d0 = d[k] + (d[k + 1] - d[k]) * tx;
        let d1 = d[k + m.nx] + (d[k + m.nx + 1] - d[k + m.nx]) * tx;
        let hz = (base + d0 + (d1 - d0) * ty).max(0.004);
        Some(Hit {
            x,
            y,
            r,
            hz,
            k,
            tx,
            ty,
        })
    }

    /// Lit colour at a surface point found by [`Frame::height`].
    #[inline]
    fn shade(&self, m: &Model, hit: &Hit) -> Lin {
        let f = &self.form;
        let Hit {
            x,
            y,
            r,
            hz,
            k,
            tx,
            ty,
        } = *hit;
        let t0 = self.tex[k].lerp(&self.tex[k + 1], tx);
        let t1 = self.tex[k + m.nx].lerp(&self.tex[k + m.nx + 1], tx);
        let t = t0.lerp(&t1, ty);
        let (bx, by) = f.dome_slope(x, y, r, self.hgt);
        let nrm = norm3(-(bx + t.gx), -(by + t.gy), 1.0);
        let diff = ((dot3(nrm, self.key) + 0.22) / 1.22).max(0.0);
        let fl = dot3(nrm, self.fill).max(0.0);
        let sp = dot3(nrm, self.half).max(0.0);
        let sp2 = sp * sp;
        let sp4 = sp2 * sp2;
        let spec = sp4 * sp4 * sp4 * sp2 * t.gloss;
        let rim = (1.0 - dot3(nrm, self.vw).max(0.0)).powi(3) * 0.06;
        // darker and browner towards the board
        let zn = hz / self.hgt;
        let low = 1.0 - smoothstep(0.0, 0.3, zn);
        let ao = (0.62 + 0.38 * smoothstep(0.0, 0.22, zn)) * (1.0 - 0.5 * t.cav);
        let mut alb = t.alb * Lin::new(1.0 - 0.18 * low, 1.0 - 0.24 * low, 1.0 - 0.3 * low);
        let (ux, uy) = unwrap(x, y, hz, self.hgt);
        if t.bare > 0.01 {
            // mottled browning and hairline crackle, in 3D so they hold on
            // the steep sides instead of smearing into streaks
            let sd = m.spec.seed;
            let (u, v) = (ux * 5.0, uy * 5.0);
            let mo =
                0.6 * noise2(u, v, sd ^ 0x71) + 0.4 * noise2(u * 2.4 + 3.1, v * 2.4, sd ^ 0x73);
            let cr = noise2(ux * 7.0, uy * 7.0, sd ^ 0x75).abs();
            let crack = (1.0 - smoothstep(0.02, 0.11, cr)) * self.crackle;
            let k = t.bare;
            let dk = (mo * 1.1 + 0.45 * crack) * k;
            alb = alb * Lin::new(1.0 - 0.4 * dk, 1.0 - 0.52 * dk, 1.0 - 0.62 * dk);
        }
        if t.flour > 0.01 {
            // the dusting is matte and grainy: denser in drifts, specks at
            // the thin edges
            let sd = m.spec.seed ^ 0x2f;
            let g = noise2(ux * 23.0, uy * 23.0, sd) + 0.7 * noise2(ux * 9.0, uy * 9.0, sd ^ 5);
            let dust = clamp01(t.flour * (1.25 + 1.8 * g));
            alb = alb.lerp(self.flour * (1.0 - 0.18 * low), dust);
        }
        let lit = self.amb + self.key_col * (diff * t.sh) + self.fill_col * fl;
        alb * lit * ao + self.key_col * (spec * t.sh) + alb * self.key_col * rim
    }
}
/// An orthographic camera: canvas-pixel placement of the world origin, scale
/// in canvas pixels per world unit, elevation above the horizon and the
/// loaf's rotation on the board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cam {
    pub cx: f32,
    pub gy: f32,
    pub scale: f32,
    pub elev: f32,
    pub rot: f32,
}

impl Cam {
    /// Direction towards the viewer in camera space.
    pub fn view(&self) -> (f32, f32, f32) {
        let (s, c) = self.elev.sin_cos();
        (0.0, -c, s)
    }

    /// Canvas position of a world point given in camera space.
    #[inline]
    pub fn project(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        let (s, c) = self.elev.sin_cos();
        (
            self.cx + x * self.scale,
            self.gy - self.scale * (z * c + y * s),
        )
    }
}

/// Draw the loaf into the layer. `clip` limits the camera-space depth range
/// (for half loaves); `mirror` flips it left to right.
pub(crate) fn draw(
    layer: &mut Layer,
    m: &Model,
    fr: &Frame,
    cam: &Cam,
    clip: (f32, f32),
    mirror: bool,
) {
    let ss = SS as f32;
    let (se, ce) = cam.elev.sin_cos();
    let reach = m.spec.form.reach() * 1.06;
    let step = 0.7 / (cam.scale * ss).max(1.0);
    let y_lo = clip.0.max(-reach);
    let y_hi = clip.1.min(reach);
    if y_hi <= y_lo {
        return;
    }
    let (rs, rc) = cam.rot.sin_cos();
    let seed = m.spec.seed ^ 0x6a09_e667;
    // A sample's colour is only worked out once something needs it: when it
    // is visible, or when the next visible sample blends towards it.
    let colour = |hit: &Hit| -> Lin {
        // surface grain, unwrapped down the sides so it reads there too
        let (ux, uy) = unwrap(hit.x, hit.y, hit.hz, fr.hgt);
        let grain = 1.0
            + 0.08 * noise2(ux * 26.0, uy * 26.0, seed)
            + 0.04 * noise2(ux * 61.0, uy * 61.0, seed ^ 3);
        fr.shade(m, hit) * grain
    };
    for i in 0..layer.w {
        let mut xc = ((i as f32 + 0.5) / ss - cam.cx) / cam.scale;
        if mirror {
            xc = -xc;
        }
        if xc.abs() > reach {
            continue;
        }
        let mut ybuf = f32::MAX;
        // the previous sample: its hit and, once worked out, its colour
        let mut prev: Option<(Hit, Option<Lin>)> = None;
        let mut prev_y = y_lo;
        let probe = |yc: f32| -> Option<(f32, Hit)> {
            let (xw, yw) = (xc * rc - yc * rs, xc * rs + yc * rc);
            let hit = fr.height(m, xw, yw)?;
            if hit.hz <= 0.003 {
                return None;
            }
            let sy = (cam.gy - cam.scale * (hit.hz * ce + yc * se)) * ss;
            Some((sy, hit))
        };
        let mut emit =
            |sy: f32, hit: Hit, yc: f32, ybuf: &mut f32, prev: &mut Option<(Hit, Option<Lin>)>| {
                if *ybuf == f32::MAX {
                    // the front edge stands on the board
                    *ybuf = (cam.gy - cam.scale * yc * se) * ss;
                }
                let mut col = None;
                if sy < *ybuf {
                    let c = colour(&hit);
                    col = Some(c);
                    let pc = prev
                        .as_mut()
                        .map(|(ph, pcol)| *pcol.get_or_insert_with(|| colour(ph)));
                    let top = sy.max(0.0);
                    let bot = ybuf.min(layer.h as f32);
                    let r0 = top.floor() as i32;
                    let r1 = bot.ceil() as i32;
                    let span = (bot - top).max(1e-3);
                    for r in r0..r1 {
                        let mid = r as f32 + 0.5;
                        let cc = match pc {
                            Some(p) => c.lerp(p, clamp01((mid - top) / span)),
                            None => c,
                        };
                        if r == r0 {
                            let cover = (r as f32 + 1.0 - top).min(1.0);
                            layer.blend(i as i32, r, cc, cover);
                        } else {
                            layer.put(i as i32, r, cc);
                        }
                    }
                    *ybuf = sy;
                }
                *prev = Some((hit, col));
            };
        let mut yc = y_lo;
        while yc <= y_hi {
            match probe(yc) {
                Some((sy, hit)) => {
                    // steep sides: subdivide so each pixel gets its own sample
                    let first = ybuf == f32::MAX;
                    let jump = if first {
                        (cam.gy - cam.scale * yc * se) * ss - sy
                    } else {
                        ybuf - sy
                    };
                    if jump > 1.5 && (prev.is_some() || first) {
                        let n = (jump.ceil() as usize).min(32);
                        for s in 1..n {
                            let ys = prev_y + (yc - prev_y) * s as f32 / n as f32;
                            if let Some((sy2, h2)) = probe(ys) {
                                emit(sy2, h2, ys, &mut ybuf, &mut prev);
                            }
                        }
                    }
                    emit(sy, hit, yc, &mut ybuf, &mut prev);
                }
                None => prev = None,
            }
            prev_y = yc;
            yc += step;
        }
    }
}
/// Typical camera-space depth range of the whole loaf.
pub(crate) const WHOLE: (f32, f32) = (-9.0, 9.0);
