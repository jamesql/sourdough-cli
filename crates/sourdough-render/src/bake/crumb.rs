//! The crumb: the cut face of the loaf.
//!
//! Following docs/architecture/04-bake-and-loaf.md section 5:
//! 1. gas cells are seeded in world units (so the same loaf has the same
//!    holes at every size), sized by `crumb_open` with spread from
//!    `crumb_irregularity`. Cells pack against each other like a foam: where
//!    two touch, a thin membrane of crumb stays between them;
//! 2. each cell is stretched along the direction the loaf expanded (up and a
//!    little outward), and the whole field is domain-warped so walls wander;
//! 3. where gluten is weak, membranes between neighbours are missing and a
//!    few cellular-automaton passes tear thin walls, merging cells into
//!    tunnels and ragged holes;
//! 4. the crumb type rearranges the cells (fool's crumb: tunnels up top over
//!    a tight base; collapsed: a compact bottom band under torn holes;
//!    dense: almost nothing);
//! 5. shading: hole interiors in warm shadow with a lit, glossy lower
//!    membrane, soft occlusion round each hole, crumb colour from the flour,
//!    a crust line, glossy grey gummy patches.

use sourdough_sim::{CrumbType, Loaf};

use super::form::Form;
use super::layer::{Layer, SS};
use super::model::{Cam, crust_gradient, seed32};
use crate::color::{Lin, clamp01, smoothstep};
use crate::noise::{fbm, hash01, hash2, noise2};

#[derive(Clone, Copy, Debug)]
struct Bubble {
    x: f32,
    z: f32,
    ca: f32,
    sa: f32,
    /// Semi-axes along and across the stretch direction.
    ra: f32,
    rb: f32,
    /// Cells in the same group have no membrane between them.
    group: u32,
    /// How ragged the outline is: 0 for a gas cell, more for a rip.
    rag: f32,
}

impl Bubble {
    #[inline]
    fn q(&self, x: f32, z: f32) -> f32 {
        let (dx, dz) = (x - self.x, z - self.z);
        let u = (dx * self.ca + dz * self.sa) / self.ra;
        let v = (-dx * self.sa + dz * self.ca) / self.rb;
        u * u + v * v
    }

    fn reach(&self) -> f32 {
        self.ra.max(self.rb)
    }

    fn minor(&self) -> f32 {
        self.ra.min(self.rb)
    }
}

/// Tunable look of each crumb type.
#[derive(Clone, Copy, Debug)]
struct Look {
    /// Mean cell radius of the main population, world units.
    r_mean: f32,
    sigma: f32,
    /// Nominal coverage (sum of cell areas over face area) of the main
    /// population and of the small cells filling between them.
    cover: f32,
    fill: f32,
    elong: f32,
    /// Chance a membrane between two touching cells is missing.
    merge: f32,
    /// Membrane thickness in layer pixels.
    wall: f32,
    warp: f32,
    gloss: f32,
    /// How much darker and denser the crumb looks towards the base.
    low: f32,
    /// Height (0..1 of the face) of a compacted band at the base, 0 for none.
    band: f32,
}

/// The gas cells of one loaf's cut face, in world units.
#[derive(Clone, Debug)]
pub(crate) struct Crumb {
    form: Form,
    look: Look,
    seed: u32,
    bubbles: Vec<Bubble>,
    cell: f32,
    gx0: f32,
    gnx: usize,
    gnz: usize,
    grid: Vec<Vec<u32>>,
    colour: Lin,
    crust: f32,
    gummy: f32,
}

fn gauss(rng: &mut fastrand::Rng) -> f32 {
    let u = rng.f32().max(1e-6);
    let v = rng.f32();
    (-2.0 * u.ln()).sqrt() * (std::f32::consts::TAU * v).cos()
}

/// Simple spatial buckets used while placing cells.
struct Buckets {
    cs: f32,
    x0: f32,
    nx: usize,
    nz: usize,
    b: Vec<Vec<u32>>,
}

impl Buckets {
    fn new(form: &Form, cs: f32) -> Self {
        let nx = ((2.0 * form.half_len + 0.4) / cs).ceil() as usize + 1;
        let nz = ((form.height + 0.4) / cs).ceil() as usize + 1;
        Self {
            cs,
            x0: -form.half_len - 0.2,
            nx,
            nz,
            b: vec![Vec::new(); nx * nz],
        }
    }

    fn cell(&self, x: f32, z: f32) -> (i32, i32) {
        (
            ((x - self.x0) / self.cs) as i32,
            ((z + 0.2) / self.cs) as i32,
        )
    }

    fn insert(&mut self, i: u32, b: &Bubble) {
        let r = b.reach();
        let (x0, z0) = self.cell(b.x - r, b.z - r);
        let (x1, z1) = self.cell(b.x + r, b.z + r);
        for gz in z0.max(0)..=z1.min(self.nz as i32 - 1) {
            for gx in x0.max(0)..=x1.min(self.nx as i32 - 1) {
                self.b[gz as usize * self.nx + gx as usize].push(i);
            }
        }
    }

    fn near(&self, x: f32, z: f32) -> &[u32] {
        let (gx, gz) = self.cell(x, z);
        if gx < 0 || gz < 0 || gx as usize >= self.nx || gz as usize >= self.nz {
            return &[];
        }
        &self.b[gz as usize * self.nx + gx as usize]
    }
}

impl Crumb {
    pub fn new(loaf: &Loaf, form: &Form) -> Crumb {
        let at = &loaf.attrs;
        let open = clamp01(at.crumb_open);
        let irr = clamp01(at.crumb_irregularity);
        let spring = clamp01(at.spring);
        let kind = at.crumb_type;
        let look = match kind {
            CrumbType::OpenEven => Look {
                r_mean: 0.018 + 0.042 * open,
                sigma: 0.3 + 0.45 * irr,
                cover: 0.5 + 0.25 * open,
                fill: 0.22,
                elong: 1.2 + 0.4 * spring,
                merge: 0.04 + 0.14 * irr,
                wall: 1.0,
                warp: 0.45,
                gloss: 0.10 + 0.12 * open,
                low: 0.0,
                band: 0.0,
            },
            CrumbType::Tight => Look {
                r_mean: 0.011 + 0.006 * open,
                sigma: 0.2 + 0.15 * irr,
                cover: 0.55,
                fill: 0.25,
                elong: 1.1,
                merge: 0.02,
                wall: 1.3,
                warp: 0.35,
                gloss: 0.05,
                low: 0.02,
                band: 0.0,
            },
            CrumbType::FoolsCrumb => Look {
                r_mean: 0.010,
                sigma: 0.3,
                cover: 0.34,
                fill: 0.18,
                elong: 1.1,
                merge: 0.05,
                wall: 1.4,
                warp: 0.5,
                gloss: 0.10,
                low: 0.12,
                band: 0.0,
            },
            CrumbType::Collapsed => Look {
                r_mean: 0.014 + 0.008 * open,
                sigma: 0.45 + 0.2 * irr,
                cover: 0.36,
                fill: 0.2,
                elong: 0.7,
                merge: 0.16,
                wall: 1.3,
                warp: 0.55,
                gloss: 0.05,
                low: 0.3,
                band: 0.36,
            },
            CrumbType::Dense => Look {
                r_mean: 0.008,
                sigma: 0.35,
                cover: 0.07,
                fill: 0.02,
                elong: 1.0,
                merge: 0.02,
                wall: 1.6,
                warp: 0.35,
                gloss: 0.02,
                low: 0.05,
                band: 0.0,
            },
        };
        let mut gummy = clamp01(at.gummy);
        if kind == CrumbType::Dense {
            gummy = gummy.max(0.4);
        }
        let mut c = Crumb {
            form: form.clone(),
            look,
            seed: seed32(loaf.seed) ^ 0xc2b2_ae35,
            bubbles: Vec::new(),
            cell: (look.r_mean * 6.0).max(0.05),
            gx0: 0.0,
            gnx: 1,
            gnz: 1,
            grid: Vec::new(),
            colour: Lin::from_rgb(at.crumb_colour),
            crust: clamp01(at.crust_colour),
            gummy,
        };
        c.seed_cells(loaf.seed, kind, irr, spring);
        c.build_grid();
        c
    }

    fn rel(&self, x: f32, z: f32) -> f32 {
        let top = self.form.top(x);
        let bot = self.form.bottom(x);
        ((z - bot) / (top - bot).max(1e-3)).clamp(0.0, 1.0)
    }

    /// Top of the compacted base band at `x`, as a fraction of the face height.
    fn band_at(&self, x: f32) -> f32 {
        if self.look.band <= 0.0 {
            return 0.0;
        }
        self.look.band + 0.05 * noise2(x * 2.6, 0.5, self.seed ^ 0x3b)
    }

    fn crust_dist(&self, x: f32, z: f32) -> f32 {
        let f = &self.form;
        (f.top(x) - z)
            .min(z - f.bottom(x))
            .min((f.half_len - x.abs()) * 0.7)
    }

    fn seed_cells(&mut self, seed: u64, kind: CrumbType, irr: f32, spring: f32) {
        let f = self.form.clone();
        let lk = self.look;
        let mut rng = fastrand::Rng::with_seed(seed ^ 0x00c8_7f3a_11d4);
        let mut area = 0.0;
        for i in 0..64 {
            let x = -f.half_len + (i as f32 + 0.5) / 64.0 * 2.0 * f.half_len;
            area += (f.top(x) - f.bottom(x)).max(0.0);
        }
        area *= 2.0 * f.half_len / 64.0;
        let origin_z = -0.6 * f.height;
        let mut out: Vec<Bubble> = Vec::new();
        let mut bk = Buckets::new(&f, (lk.r_mean * 5.0).max(0.04));
        let mut group = 0u32;
        // the type's signature holes go in first so the foam packs round them
        match kind {
            CrumbType::FoolsCrumb => {
                let n = 4 + rng.usize(0..3);
                for t in 0..n {
                    let x = ((t as f32 + 0.5) / n as f32 * 1.4 - 0.7 + (rng.f32() - 0.5) * 0.2)
                        * f.half_len;
                    let zn = 0.5 + 0.32 * rng.f32();
                    let len = 0.18 + 0.2 * rng.f32();
                    group += 1;
                    for b in self.tunnel(&mut rng, x, zn, len, t, group) {
                        bk.insert(out.len() as u32, &b);
                        out.push(b);
                    }
                }
                group += 1;
                let x = (rng.f32() - 0.5) * 0.4 * f.half_len;
                for b in self.flying_crust(&mut rng, x, group) {
                    bk.insert(out.len() as u32, &b);
                    out.push(b);
                }
            }
            CrumbType::Collapsed => {
                let n = 5 + rng.usize(0..3);
                for _ in 0..n {
                    let x = (rng.f32() * 1.5 - 0.75) * f.half_len;
                    let zn = 0.42 + 0.3 * rng.f32();
                    group += 1;
                    for b in self.torn(&mut rng, x, zn, group) {
                        bk.insert(out.len() as u32, &b);
                        out.push(b);
                    }
                }
            }
            CrumbType::Dense => {
                for _ in 0..(3 + rng.usize(0..4)) {
                    let x = (rng.f32() * 1.4 - 0.7) * f.half_len;
                    let zn = 0.25 + 0.5 * rng.f32();
                    let z = f.bottom(x) + zn * (f.top(x) - f.bottom(x));
                    let r = 0.018 + 0.022 * rng.f32();
                    group += 1;
                    let b = Bubble {
                        x,
                        z,
                        ca: 1.0,
                        sa: 0.0,
                        ra: r * 1.25,
                        rb: r * 0.8,
                        group,
                        rag: 0.0,
                    };
                    bk.insert(out.len() as u32, &b);
                    out.push(b);
                }
            }
            CrumbType::OpenEven if irr > 0.4 => {
                // a few larger irregular voids in a wild open crumb
                for _ in 0..(1 + ((irr - 0.4) * 6.0) as usize) {
                    let x = (rng.f32() * 1.2 - 0.6) * f.half_len;
                    let zn = 0.3 + 0.45 * rng.f32();
                    let z = f.bottom(x) + zn * (f.top(x) - f.bottom(x));
                    let r = lk.r_mean * (1.8 + 1.0 * rng.f32());
                    group += 1;
                    for _ in 0..3 {
                        let ang = std::f32::consts::FRAC_PI_2 + (rng.f32() - 0.5) * 1.2;
                        let (sa, ca) = ang.sin_cos();
                        let b = Bubble {
                            x: x + (rng.f32() - 0.5) * r * 1.2,
                            z: z + (rng.f32() - 0.5) * r * 1.2,
                            ca,
                            sa,
                            ra: r * (0.8 + 0.5 * rng.f32()) * 1.2,
                            rb: r * (0.5 + 0.3 * rng.f32()),
                            group,
                            rag: 0.0,
                        };
                        bk.insert(out.len() as u32, &b);
                        out.push(b);
                    }
                }
            }
            _ => {}
        }
        // main population, then small cells filling between
        for pass in 0..2 {
            let (r_mean, sigma, cover) = if pass == 0 {
                (lk.r_mean, lk.sigma, lk.cover)
            } else {
                (lk.r_mean * 0.42, 0.3, lk.fill)
            };
            let mean_r2 = r_mean * r_mean * (2.0 * sigma * sigma).exp();
            let n_target = ((cover * area / (std::f32::consts::PI * mean_r2)) as usize).min(4500);
            let mut placed = 0;
            let mut attempts = 0;
            while placed < n_target && attempts < n_target * 6 + 100 {
                attempts += 1;
                let x = (rng.f32() * 2.0 - 1.0) * f.half_len;
                let z = rng.f32() * f.height;
                if z >= f.top(x) || z <= f.bottom(x) {
                    continue;
                }
                let zn = self.rel(x, z);
                let cd = self.crust_dist(x, z);
                // the zone under the crust is compressed
                let mut accept = smoothstep(0.012, 0.07, cd);
                let mut size = 0.5 + 0.5 * smoothstep(0.02, 0.18, cd);
                let mut elong = lk.elong;
                let mut horiz = false;
                match kind {
                    CrumbType::OpenEven => {
                        // gas collects higher in the loaf
                        size *= 0.8 + 0.35 * zn;
                    }
                    CrumbType::Tight => {}
                    CrumbType::FoolsCrumb => {
                        accept *= 0.3 + 0.7 * zn;
                        size *= 0.75 + 0.35 * zn;
                    }
                    CrumbType::Collapsed => {
                        // the bubbles at the base collapsed into a dense,
                        // compacted band; what is left there is squashed flat
                        if zn < self.band_at(x) {
                            accept *= 0.035;
                            size *= 0.45;
                            elong = 0.4;
                            horiz = true;
                        } else {
                            accept *= 0.8;
                            size *= 0.85 + 0.3 * smoothstep(0.3, 0.6, zn);
                        }
                    }
                    CrumbType::Dense => {
                        accept *= 0.5 + 0.5 * zn;
                    }
                }
                if rng.f32() > accept {
                    continue;
                }
                // never start a cell deep inside another
                let inside = bk
                    .near(x, z)
                    .iter()
                    .any(|&o| out[o as usize].q(x, z) < if pass == 0 { 0.55 } else { 1.05 });
                if inside {
                    continue;
                }
                let r = r_mean * (sigma * gauss(&mut rng)).exp().min(3.5) * size;
                // stretch: mostly upward, fanning out towards the sides
                let radial = (z - origin_z).atan2(x);
                let up = std::f32::consts::FRAC_PI_2;
                let mut ang = up + (radial - up) * (0.55 + 0.2 * spring);
                ang += (rng.f32() - 0.5) * (0.5 + 0.8 * irr);
                if horiz {
                    ang = (rng.f32() - 0.5) * 0.3;
                }
                let (sa, ca) = ang.sin_cos();
                let e = elong * (0.8 + 0.4 * rng.f32());
                group += 1;
                let b = Bubble {
                    x,
                    z,
                    ca,
                    sa,
                    ra: r * e.sqrt(),
                    rb: r / e.sqrt(),
                    group,
                    rag: 0.0,
                };
                bk.insert(out.len() as u32, &b);
                out.push(b);
                placed += 1;
            }
        }
        self.bubbles = out;
    }

    /// A chain of overlapping cells following the crust: a tunnel.
    fn tunnel(
        &self,
        rng: &mut fastrand::Rng,
        x: f32,
        zn: f32,
        len: f32,
        t: usize,
        group: u32,
    ) -> Vec<Bubble> {
        let f = &self.form;
        let len = len * f.half_len;
        let steps = 13 + rng.usize(0..4);
        let thick = (0.08 + 0.07 * rng.f32()) * f.height.max(0.5);
        let dir = if t % 2 == 0 { 1.0 } else { -1.0 };
        let mut v = Vec::new();
        for s in 0..steps {
            let k = s as f32 / (steps - 1) as f32;
            let xx = x + dir * (k - 0.5) * len;
            if xx.abs() > f.half_len * 0.85 {
                continue;
            }
            let top = f.top(xx);
            let bot = f.bottom(xx);
            let z = bot + (zn + 0.07 * (k * 5.0 + t as f32).sin()) * (top - bot);
            if z > top - 0.05 {
                continue;
            }
            let slope = (f.top(xx + 0.01) - f.top(xx - 0.01)) / 0.02;
            let ang = slope.atan() + (rng.f32() - 0.5) * 0.2;
            let (sa, ca) = ang.sin_cos();
            let fat = (k * std::f32::consts::PI).sin().powf(0.45) * (0.85 + 0.3 * rng.f32());
            v.push(Bubble {
                x: xx,
                z: z + (rng.f32() - 0.5) * thick * 0.35,
                ca,
                sa,
                ra: len / steps as f32 * (1.6 + 0.6 * rng.f32()),
                rb: (thick * fat).max(0.014),
                group,
                rag: 0.0,
            });
            // ragged lobes off the main channel
            if rng.f32() < 0.08 {
                let (sb, cb) = (ang + (rng.f32() - 0.5) * 1.2).sin_cos();
                v.push(Bubble {
                    x: xx + (rng.f32() - 0.5) * thick,
                    z: z + (rng.f32() - 0.3) * thick * 1.4,
                    ca: cb,
                    sa: sb,
                    ra: thick * (0.5 + 0.4 * rng.f32()),
                    rb: thick * (0.38 + 0.25 * rng.f32()),
                    group,
                    rag: 0.0,
                });
            }
        }
        v
    }

    fn flying_crust(&self, rng: &mut fastrand::Rng, x0: f32, group: u32) -> Vec<Bubble> {
        let f = &self.form;
        let span = f.half_len * (0.6 + 0.3 * rng.f32());
        let n = 14;
        (0..n)
            .map(|s| {
                let k = s as f32 / (n - 1) as f32;
                let x = x0 + (k - 0.5) * span;
                let top = f.top(x);
                let depth = 0.07 + 0.015 * (k * 7.0).sin().abs();
                let slope = (f.top(x + 0.01) - f.top(x - 0.01)) / 0.02;
                let (sa, ca) = slope.atan().sin_cos();
                let fat = (k * std::f32::consts::PI).sin().powf(0.5);
                Bubble {
                    x,
                    z: top - depth,
                    ca,
                    sa,
                    ra: span / n as f32 * 1.4,
                    rb: (0.03 * fat * (0.8 + 0.5 * rng.f32())).max(0.01),
                    group,
                    rag: 0.0,
                }
            })
            .collect()
    }

    /// A ragged, flattened hole where the structure ripped: a wide body
    /// with torn lobes and the odd sharp split up or down.
    fn torn(&self, rng: &mut fastrand::Rng, x: f32, zn: f32, group: u32) -> Vec<Bubble> {
        let f = &self.form;
        let top = f.top(x);
        let bot = f.bottom(x);
        let z = bot + zn * (top - bot);
        let r = (0.08 + 0.07 * rng.f32()) * f.half_len;
        let mut v = Vec::new();
        for _ in 0..(6 + rng.usize(0..4)) {
            let (sa, ca) = ((rng.f32() - 0.5) * 0.6).sin_cos();
            v.push(Bubble {
                x: x + (rng.f32() - 0.5) * r * 2.0,
                z: z + (rng.f32() - 0.5) * r * 0.45,
                ca,
                sa,
                ra: r * (0.45 + 0.55 * rng.f32()),
                rb: r * (0.2 + 0.2 * rng.f32()),
                group,
                rag: 0.5,
            });
        }
        // splits where the tear ran up or down through the crumb
        for _ in 0..(1 + rng.usize(0..3)) {
            let ang = std::f32::consts::FRAC_PI_2 + (rng.f32() - 0.5) * 1.4;
            let (sa, ca) = ang.sin_cos();
            v.push(Bubble {
                x: x + (rng.f32() - 0.5) * r * 1.6,
                z: z + (rng.f32() - 0.5) * r * 0.5,
                ca,
                sa,
                ra: r * (0.35 + 0.3 * rng.f32()),
                rb: r * (0.08 + 0.06 * rng.f32()),
                group,
                rag: 0.35,
            });
        }
        v
    }

    fn build_grid(&mut self) {
        let f = &self.form;
        self.gx0 = -f.half_len - 0.2;
        self.gnx = ((2.0 * f.half_len + 0.4) / self.cell).ceil() as usize + 1;
        self.gnz = ((f.height + 0.4) / self.cell).ceil() as usize + 1;
        let mut grid = vec![Vec::new(); self.gnx * self.gnz];
        let pad = self.look.warp * self.look.r_mean * 2.0;
        for (i, b) in self.bubbles.iter().enumerate() {
            let r = b.reach() * 1.6 + pad;
            let x0 = (((b.x - r) - self.gx0) / self.cell).floor().max(0.0) as usize;
            let x1 = ((((b.x + r) - self.gx0) / self.cell).floor() as usize).min(self.gnx - 1);
            let z0 = ((b.z - r + 0.2) / self.cell).floor().max(0.0) as usize;
            let z1 = (((b.z + r + 0.2) / self.cell).floor() as usize).min(self.gnz - 1);
            for gz in z0..=z1 {
                for gx in x0..=x1 {
                    grid[gz * self.gnx + gx].push(i as u32);
                }
            }
        }
        self.grid = grid;
    }

    /// Classify a world point: hole (with the membrane test between the two
    /// nearest cells) or crumb.
    #[inline]
    fn is_hole(&self, x: f32, z: f32, wall: f32, gum: f32) -> bool {
        let gx = ((x - self.gx0) / self.cell).floor();
        let gz = ((z + 0.2) / self.cell).floor();
        if gx < 0.0 || gz < 0.0 || gx as usize >= self.gnx || gz as usize >= self.gnz {
            return false;
        }
        let (mut s1, mut s2) = (f32::MAX, f32::MAX);
        let (mut i1, mut i2) = (0usize, 0usize);
        for &i in &self.grid[gz as usize * self.gnx + gx as usize] {
            let s = self.bubbles[i as usize].q(x, z);
            if s < s1 {
                s2 = s1;
                i2 = i1;
                s1 = s;
                i1 = i as usize;
            } else if s < s2 {
                s2 = s;
                i2 = i as usize;
            }
        }
        if s1 < 2.0 {
            let b1 = &self.bubbles[i1];
            if b1.rag > 0.0 {
                // a rip has a torn, jagged outline
                let fq = 2.2 / b1.minor().max(1e-3);
                let n = noise2(x * fq, z * fq, self.seed ^ 0x5b)
                    + 0.6 * noise2(x * fq * 2.7, z * fq * 2.7, self.seed ^ 0x5d);
                s1 *= 1.0 + b1.rag * n;
            }
        }
        // gummy patches close all but the cores of the holes
        let lim = 1.0 - 0.75 * gum;
        if s1 >= lim {
            return false;
        }
        if s2 < 2.6 {
            let (a, b) = (&self.bubbles[i1], &self.bubbles[i2]);
            if a.group != b.group {
                let r1 = a.minor().min(b.minor());
                let d = (s2.sqrt() - s1.sqrt()) * r1;
                let (g0, g1) = (a.group.min(b.group), a.group.max(b.group));
                let h = (hash2(g0 as i32, g1 as i32, self.seed) >> 8) as f32 / (1u32 << 24) as f32;
                let torn = h < self.look.merge;
                if d < wall && !torn {
                    return false;
                }
            }
        }
        true
    }

    /// Gummy patch strength at a world point.
    fn gum(&self, x: f32, zn: f32) -> f32 {
        if self.gummy <= 0.01 {
            return 0.0;
        }
        let n = fbm(x * 2.2, zn * 2.4, 3, self.seed ^ 0x77);
        let bias = (1.0 - zn) * 0.35 - (x / self.form.half_len).abs() * 0.25;
        let t = 0.62 - 0.55 * self.gummy;
        smoothstep(t, t + 0.18, n + bias + 0.15)
    }
}

/// How the face is lit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FaceLight {
    /// Light falling on the face, and the ambient level.
    pub light: Lin,
    pub amb: Lin,
}

const OUTSIDE: u8 = 0;
const WALL: u8 = 1;
const HOLE: u8 = 2;
const CRUST: u8 = 3;

/// Paint the cut face (the section through the middle of the loaf, at depth
/// y = 0 in camera space) into the layer.
pub(crate) fn draw_face(layer: &mut Layer, cr: &Crumb, cam: &Cam, mirror: bool, fl: &FaceLight) {
    let f = &cr.form;
    let ss = SS as f32;
    let ce = cam.elev.cos();
    let k = cam.scale * ss;
    let (xa, ya) = cam.project(-f.half_len, 0.0, f.height * 1.02);
    let (xb, yb) = cam.project(f.half_len, 0.0, -0.01);
    let ix0 = ((xa.min(xb) * ss).floor() as i32 - 1).max(0);
    let ix1 = ((xa.max(xb) * ss).ceil() as i32 + 1).min(layer.w as i32);
    let iy0 = ((ya * ss).floor() as i32 - 1).max(0);
    let iy1 = ((yb * ss).ceil() as i32 + 1).min(layer.h as i32);
    if ix1 <= ix0 || iy1 <= iy0 {
        return;
    }
    let (bw, bh) = ((ix1 - ix0) as usize, (iy1 - iy0) as usize);
    let px = 1.0 / k; // world units per layer pixel
    let lk = cr.look;
    let crust_t = (0.036f32).max(1.7 * px);
    let wall = lk.wall * px * 0.9;
    let warp = lk.warp * lk.r_mean + 0.003;
    let wf = 1.0 / (lk.r_mean * 3.5);
    let jag = lk.merge * lk.r_mean * 0.5 + 0.15 * px;
    let mut state = vec![OUTSIDE; bw * bh];
    let mut cdist = vec![0.0f32; bw * bh];
    let mut gum = vec![0.0f32; bw * bh];
    let world = |ix: i32, iy: i32| -> (f32, f32) {
        let sx = (ix as f32 + 0.5) / ss;
        let sy = (iy as f32 + 0.5) / ss;
        let mut x = (sx - cam.cx) / cam.scale;
        if mirror {
            x = -x;
        }
        let z = (cam.gy - sy) / (cam.scale * ce.max(0.2));
        (x, z)
    };
    let seed = cr.seed;
    for j in 0..bh {
        for i in 0..bw {
            let (x, z) = world(ix0 + i as i32, iy0 + j as i32);
            if x.abs() >= f.half_len {
                continue;
            }
            let top = f.top(x);
            let bot = f.bottom(x);
            if z > top || z < bot {
                continue;
            }
            let slope = (f.top(x + 0.004) - f.top(x - 0.004)) / 0.008;
            let d_top = (top - z) / (1.0 + slope * slope).sqrt();
            let d_bot = (z - bot) * 0.8;
            let d = d_top.min(d_bot);
            let idx = j * bw + i;
            cdist[idx] = d;
            let thick = if d_bot < d_top {
                crust_t * 1.3
            } else {
                crust_t
            };
            if d < thick {
                state[idx] = CRUST;
                continue;
            }
            let zn = ((z - bot) / (top - bot).max(1e-3)).clamp(0.0, 1.0);
            let g = cr.gum(x, zn);
            gum[idx] = g;
            let wx = x
                + warp * fbm(x * wf, z * wf, 2, seed ^ 0x51)
                + jag * noise2(x * wf * 3.3, z * wf * 3.3, seed ^ 0x53);
            let wz = z
                + warp * fbm(x * wf + 5.2, z * wf + 1.3, 2, seed ^ 0x55)
                + jag * noise2(x * wf * 3.3 + 7.0, z * wf * 3.3, seed ^ 0x57);
            state[idx] = if cr.is_hole(wx, wz, wall, g) {
                HOLE
            } else {
                WALL
            };
        }
    }
    // cellular automaton: tear thin walls between holes where gluten is weak
    let passes = if lk.merge > 0.12 { 3 } else { 1 };
    for pass in 0..passes {
        let prev = state.clone();
        for j in 1..bh.saturating_sub(1) {
            for i in 1..bw.saturating_sub(1) {
                let idx = j * bw + i;
                if prev[idx] != WALL || cdist[idx] < crust_t * 2.2 {
                    continue;
                }
                let at = |di: i32, dj: i32| {
                    prev[(j as i32 + dj) as usize * bw + (i as i32 + di) as usize] == HOLE
                };
                let bridge = (at(-1, 0) && at(1, 0)) || (at(0, -1) && at(0, 1));
                if !bridge {
                    continue;
                }
                let r = (hash2(ix0 + i as i32, iy0 + j as i32, seed ^ (pass as u32 * 7919)) >> 8)
                    as f32
                    / (1u32 << 24) as f32;
                if r < lk.merge * 0.8 * (1.0 - gum[idx]) {
                    state[idx] = HOLE;
                }
            }
        }
    }
    // vertical runs inside holes: distance to the wall above and below
    let mut up = vec![0u16; bw * bh];
    let mut down = vec![0u16; bw * bh];
    for i in 0..bw {
        let mut run = 0u16;
        for j in 0..bh {
            let idx = j * bw + i;
            run = if state[idx] == HOLE { run + 1 } else { 0 };
            up[idx] = run;
        }
        run = 0;
        for j in (0..bh).rev() {
            let idx = j * bw + i;
            run = if state[idx] == HOLE { run + 1 } else { 0 };
            down[idx] = run;
        }
    }
    // shade
    let grad = crust_gradient();
    let lit = fl.amb + fl.light;
    let crumb_lit = cr.colour * lit;
    let shadow_tint = Lin::new(0.92, 0.80, 0.64);
    // gummy crumb looks wet: darker, warmer and a little translucent
    let gum_col = (cr.colour * Lin::new(0.80, 0.74, 0.64)).saturate(1.1) * lit;
    let is_hole = |i: i32, j: i32| -> bool {
        i >= 0
            && j >= 0
            && (i as usize) < bw
            && (j as usize) < bh
            && state[j as usize * bw + i as usize] == HOLE
    };
    for j in 0..bh {
        for i in 0..bw {
            let idx = j * bw + i;
            let st = state[idx];
            if st == OUTSIDE {
                continue;
            }
            let (lx, ly) = (ix0 + i as i32, iy0 + j as i32);
            let (x, z) = world(lx, ly);
            let xn = x / f.half_len * if mirror { -1.0 } else { 1.0 };
            let top = f.top(x).max(1e-3);
            // light falls off a little towards the lower right of the face
            let face = 1.05 - 0.07 * xn - 0.07 * (1.0 - z / top);
            let d = cdist[idx];
            let col = if st == CRUST {
                let t = d / crust_t;
                let bottom = z < f.bottom(x) + crust_t * 1.4;
                let b = cr.crust + 0.12 * (1.0 - t) + if bottom { 0.08 } else { 0.0 } - 0.1 * t;
                let n = 1.0 + 0.08 * noise2(x * 60.0, z * 60.0, seed ^ 0x71);
                grad.at(b) * lit * n
            } else {
                let grain = 1.0
                    + 0.045 * fbm(x * 40.0, z * 40.0, 2, seed ^ 0x73)
                    + 0.05 * (hash01(lx, ly, seed) - 0.5);
                // crumb just under the crust takes on a little colour
                let under = 1.0 - smoothstep(crust_t, crust_t + 0.06, d);
                let mut wall_c =
                    crumb_lit.lerp(crumb_lit * Lin::new(0.93, 0.85, 0.72), under * 0.75);
                if lk.low > 0.0 {
                    // compressed crumb near the base is denser and a touch darker
                    let zn = ((z - f.bottom(x)) / (top - f.bottom(x)).max(1e-3)).clamp(0.0, 1.0);
                    if lk.band > 0.0 {
                        // a compacted band: greyer, waxy, with squashed streaks
                        let b = cr.band_at(x);
                        let inb = 1.0 - smoothstep(b - 0.035, b + 0.025, zn);
                        let streak = 0.5 + 0.5 * noise2(x * 9.0, zn * 60.0, seed ^ 0x3d);
                        let dense = crumb_lit * Lin::new(0.62, 0.55, 0.45) * (0.9 + 0.2 * streak);
                        wall_c = wall_c.lerp(dense, inb * (0.6 + lk.low).min(1.0));
                    } else {
                        let k = (1.0 - smoothstep(0.0, 0.45, zn)) * lk.low;
                        wall_c = wall_c * Lin::new(1.0 - k, 1.0 - 1.1 * k, 1.0 - 1.3 * k);
                    }
                }
                let g = gum[idx];
                if g > 0.0 {
                    let sheen =
                        smoothstep(0.35, 0.9, noise2(x * 5.0 + z * 3.0, z * 9.0, seed ^ 0x79));
                    wall_c = wall_c.lerp(gum_col + fl.light * (0.06 * sheen), g);
                }
                if st == HOLE {
                    let (u, dn) = (up[idx] as f32, down[idx] as f32);
                    let size = u + dn - 1.0;
                    let t = (u - 0.5) / size.max(1.0);
                    let deep = clamp01((size - 2.0) / 14.0);
                    // the far wall of the cavity, faintly textured
                    let back = 1.0 + 0.12 * noise2(x * 70.0, z * 70.0, seed ^ 0x7b);
                    if size < 3.0 {
                        // pinholes are shallow: barely darker than the crumb
                        let k = if size < 2.0 { 0.8 } else { 0.68 };
                        layer.put(lx, ly, wall_c * shadow_tint * k * face);
                        continue;
                    }
                    let mut c =
                        wall_c * shadow_tint * ((0.46 - 0.24 * deep) * (0.62 + 0.38 * t) * back);
                    if u <= 1.0 + size * 0.15 && size >= 3.0 {
                        // the overhanging upper wall shades the top of the cavity
                        c = c * 0.7;
                    }
                    let lip = 1.5 + size * 0.12;
                    if dn <= lip && size >= 3.0 {
                        // the lit lower membrane, glossy when well fermented
                        let k = 1.0 - (dn - 1.0) / lip;
                        c = c.lerp(wall_c * 0.88 + fl.light * lk.gloss, 0.45 + 0.55 * k);
                    } else if dn <= lip * 2.2 && size >= 6.0 {
                        c = c.lerp(wall_c * shadow_tint * 0.7, 0.5);
                    }
                    c
                } else {
                    let (ii, jj) = (i as i32, j as i32);
                    let occ = if is_hole(ii, jj - 1) || is_hole(ii - 1, jj) || is_hole(ii + 1, jj) {
                        0.82
                    } else if is_hole(ii, jj + 1) {
                        // the cut edge just above a hole catches the light
                        1.06
                    } else if is_hole(ii - 1, jj - 1)
                        || is_hole(ii + 1, jj - 1)
                        || is_hole(ii, jj - 2)
                    {
                        0.92
                    } else {
                        1.0
                    };
                    wall_c * (grain * occ)
                }
            };
            layer.put(lx, ly, col * face);
        }
    }
}
