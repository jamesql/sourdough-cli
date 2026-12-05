//! The jar: the hero scene. State lives here (resolution-independent, in
//! normalised jar coordinates); painting lives in `paint`, the room in
//! `kitchen`.
//!
//! Coordinates used throughout:
//! - `v`: height inside the jar, 0 at the inner floor, 1 at the rim.
//! - `s`: across the jar, -1 (left inner wall) .. 1 (right inner wall).
//! - `d`: depth, -1 (front glass) .. 1 (back glass); (s, d) lies in the unit disc.
//! - `th`: angle around the cylinder seen from the front, `s = sin(th)`.

mod geom;
pub(crate) mod kitchen;
mod paint;

use sourdough_sim::{Observation, Phase, Storage};

use crate::color::Lin;
pub use geom::Geom;

/// Fixed animation timestep (60 Hz).
pub const STEP: f32 = 1.0 / 60.0;

/// Things about the world that are not part of the observation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneEnv {
    /// Local time of day in hours, 0..24. Drives sky and light colour.
    pub hour: f32,
    /// Bloom around bright things. Off for low bandwidth.
    pub glow: bool,
}

impl Default for SceneEnv {
    fn default() -> Self {
        Self {
            hour: 10.5,
            glow: true,
        }
    }
}

/// What covers the jar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    /// A gingham cloth tied with twine.
    Cloth,
    /// A screw lid.
    Lid,
}

/// Observation values as currently shown: eased towards the latest
/// observation so preset changes and sim updates move rather than jump.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shown {
    pub fill: f32,
    pub feed: f32,
    pub high_water: f32,
    /// Opacity of the residue: it fades in place after a feed instead of
    /// sliding down the glass to the new mark.
    pub smear_fade: f32,
    pub dome: f32,
    pub activity: f32,
    pub bubble_size: f32,
    pub hooch_depth: f32,
    pub hooch_dark: f32,
    pub spoilage: f32,
    pub body: Lin,
    /// 0 counter .. 1 fridge.
    pub chill: f32,
    /// 0 alive .. 1 dead (greying, stillness).
    pub dead: f32,
}

impl Shown {
    fn target(o: &Observation) -> Self {
        let fill = o.fill.clamp(0.0, 0.97);
        let feed = o.feed_level.clamp(0.0, 0.97);
        Self {
            fill,
            feed,
            high_water: (feed * o.high_water.max(0.0)).clamp(0.0, 0.97),
            smear_fade: 1.0,
            dome: o.dome.clamp(-1.0, 1.0),
            activity: o.activity.clamp(0.0, 1.0),
            bubble_size: o.bubble_size.clamp(0.0, 1.0),
            hooch_depth: o.hooch_depth.clamp(0.0, 0.25),
            hooch_dark: o.hooch_darkness.clamp(0.0, 1.0),
            spoilage: o.spoilage.clamp(0.0, 1.0),
            body: Lin::from_rgb(o.body_colour),
            chill: if o.storage == Storage::Fridge {
                1.0
            } else {
                0.0
            },
            dead: if o.phase == Phase::Dead { 1.0 } else { 0.0 },
        }
    }

    fn approach(&mut self, t: &Shown, dt: f32) {
        let k = |tau: f32| 1.0 - (-dt / tau).exp();
        let lv = k(0.9);
        let fast = k(0.5);
        self.fill += (t.fill - self.fill) * lv;
        self.feed += (t.feed - self.feed) * lv;
        if t.high_water < self.high_water - 0.015 {
            // a new cycle: the old mark fades where it is, then the new one takes over
            self.smear_fade -= dt / 0.8;
            if self.smear_fade <= 0.0 {
                self.high_water = t.high_water;
                self.smear_fade = 0.0;
            }
        } else {
            self.high_water += (t.high_water - self.high_water) * lv;
            self.smear_fade = (self.smear_fade + dt / 0.8).min(1.0);
        }
        self.dome += (t.dome - self.dome) * lv;
        self.activity += (t.activity - self.activity) * fast;
        self.bubble_size += (t.bubble_size - self.bubble_size) * fast;
        self.hooch_depth += (t.hooch_depth - self.hooch_depth) * lv;
        self.hooch_dark += (t.hooch_dark - self.hooch_dark) * lv;
        self.spoilage += (t.spoilage - self.spoilage) * fast;
        self.body = self.body.lerp(t.body, fast);
        self.chill += (t.chill - self.chill) * fast;
        self.dead += (t.dead - self.dead) * fast;
    }

    /// The surface never sits lower than the high-water... and the high-water
    /// smear never sits below the surface.
    pub fn smear_level(&self) -> f32 {
        self.high_water.max(self.fill)
    }
}

/// A gas pocket pressed against the glass (a metaball).
#[derive(Clone, Copy, Debug)]
pub(crate) struct GasCell {
    pub th: f32,
    /// Height as a fraction of the starter level, so cells ride the rise.
    pub tv: f32,
    /// Radius in jar-height units.
    pub r: f32,
    pub r_target: f32,
    pub age: f32,
    pub life: f32,
    pub dying: bool,
}

/// A bubble climbing up the glass.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Riser {
    pub th: f32,
    pub v: f32,
    pub r: f32,
    pub vy: f32,
    pub phase: f32,
}

/// A bubble dome sitting on the top surface, waiting to pop.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SurfBubble {
    pub s: f32,
    pub d: f32,
    pub r: f32,
    pub age: f32,
    pub life: f32,
}

/// A popped bubble: a brief ring, then a fading pit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pop {
    pub s: f32,
    pub d: f32,
    pub r: f32,
    pub age: f32,
}

pub(crate) const POP_LIFE: f32 = 2.6;
pub(crate) const POP_RING: f32 = 0.22;
pub(crate) const POP_RIPPLE: f32 = 0.9;

/// Damped 2D wave on the starter surface (displacement in jar-height units).
#[derive(Clone, Debug)]
pub(crate) struct HeightField {
    pub n: usize,
    pub h: Vec<f32>,
    vel: Vec<f32>,
    tmp: Vec<f32>,
}

impl HeightField {
    fn new(n: usize) -> Self {
        Self {
            n,
            h: vec![0.0; n * n],
            vel: vec![0.0; n * n],
            tmp: vec![0.0; n * n],
        }
    }

    fn step(&mut self, stiffness: f32, damping: f32, relax: f32) {
        let n = self.n;
        let at = |h: &[f32], x: isize, y: isize| {
            let x = x.clamp(0, n as isize - 1) as usize;
            let y = y.clamp(0, n as isize - 1) as usize;
            h[y * n + x]
        };
        for y in 0..n {
            for x in 0..n {
                let (xi, yi) = (x as isize, y as isize);
                let c = self.h[y * n + x];
                let lap = at(&self.h, xi - 1, yi)
                    + at(&self.h, xi + 1, yi)
                    + at(&self.h, xi, yi - 1)
                    + at(&self.h, xi, yi + 1)
                    - 4.0 * c;
                self.tmp[y * n + x] = lap;
            }
        }
        for i in 0..n * n {
            self.vel[i] = (self.vel[i] + self.tmp[i] * stiffness) * damping;
            self.h[i] = (self.h[i] + self.vel[i]) * relax;
        }
    }

    fn grid(&self, s: f32, d: f32) -> (f32, f32) {
        let n = self.n as f32;
        ((s * 0.5 + 0.5) * (n - 1.0), (d * 0.5 + 0.5) * (n - 1.0))
    }

    /// Push the surface at (s, d) by `amount` with a small Gaussian footprint.
    fn kick(&mut self, s: f32, d: f32, amount: f32, radius_cells: f32) {
        let (gx, gy) = self.grid(s, d);
        let r = radius_cells.max(0.8);
        let n = self.n as isize;
        let ri = r.ceil() as isize + 1;
        for y in (gy as isize - ri)..=(gy as isize + ri) {
            for x in (gx as isize - ri)..=(gx as isize + ri) {
                if x < 0 || y < 0 || x >= n || y >= n {
                    continue;
                }
                let dx = x as f32 - gx;
                let dy = y as f32 - gy;
                let w = (-(dx * dx + dy * dy) / (r * r)).exp();
                self.h[y as usize * self.n + x as usize] += amount * w;
            }
        }
    }

    /// Bilinear sample.
    pub fn sample(&self, s: f32, d: f32) -> f32 {
        let (gx, gy) = self.grid(s.clamp(-1.0, 1.0), d.clamp(-1.0, 1.0));
        let n = self.n;
        let x0 = (gx.floor() as usize).min(n - 2);
        let y0 = (gy.floor() as usize).min(n - 2);
        let tx = gx - x0 as f32;
        let ty = gy - y0 as f32;
        let h = &self.h;
        let a = h[y0 * n + x0] + (h[y0 * n + x0 + 1] - h[y0 * n + x0]) * tx;
        let b = h[(y0 + 1) * n + x0] + (h[(y0 + 1) * n + x0 + 1] - h[(y0 + 1) * n + x0]) * tx;
        a + (b - a) * ty
    }
}

/// Mould spreading over the surface by a simple growth automaton.
#[derive(Clone, Debug)]
pub(crate) struct Mould {
    pub n: usize,
    /// 0 = clean; >0 = colonised, value grows towards 1 with age.
    pub g: Vec<f32>,
}

impl Mould {
    fn new(n: usize) -> Self {
        Self {
            n,
            g: vec![0.0; n * n],
        }
    }

    fn in_disc(&self, x: usize, y: usize) -> bool {
        let n = self.n as f32;
        let s = (x as f32 + 0.5) / n * 2.0 - 1.0;
        let d = (y as f32 + 0.5) / n * 2.0 - 1.0;
        s * s + d * d < 1.0
    }

    fn coverage(&self) -> f32 {
        let mut total = 0;
        let mut on = 0;
        for y in 0..self.n {
            for x in 0..self.n {
                if self.in_disc(x, y) {
                    total += 1;
                    if self.g[y * self.n + x] > 0.0 {
                        on += 1;
                    }
                }
            }
        }
        on as f32 / total.max(1) as f32
    }

    /// One growth step towards `target` coverage.
    fn step(&mut self, target: f32, rng: &mut fastrand::Rng, dt: f32, seed: u32) {
        let n = self.n;
        for v in self.g.iter_mut() {
            if *v > 0.0 {
                *v = (*v + dt * 0.25).min(1.0);
            }
        }
        let cov = self.coverage();
        if cov + 0.002 < target {
            // grow: a few attempts per step
            for _ in 0..3 {
                let x = rng.usize(0..n);
                let y = rng.usize(0..n);
                if !self.in_disc(x, y) || self.g[y * n + x] > 0.0 {
                    continue;
                }
                let mut nb = 0;
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1)] {
                    let (xx, yy) = (x as i32 + dx, y as i32 + dy);
                    if xx >= 0
                        && yy >= 0
                        && (xx as usize) < n
                        && (yy as usize) < n
                        && self.g[yy as usize * n + xx as usize] > 0.0
                    {
                        nb += 1;
                    }
                }
                // colonies seed at a few noise-chosen sites and spread from neighbours
                let site = crate::noise::hash01(x as i32, y as i32, seed) < 0.025;
                let p = if nb > 0 {
                    0.5 + 0.12 * nb as f32
                } else if site {
                    0.25
                } else {
                    0.0
                };
                if rng.f32() < p {
                    self.g[y * n + x] = 0.01;
                }
            }
        } else if cov > target + 0.02 {
            for _ in 0..4 {
                let i = rng.usize(0..n * n);
                self.g[i] = 0.0;
            }
        }
    }

    pub fn sample(&self, s: f32, d: f32) -> f32 {
        let n = self.n as f32;
        let x = ((s * 0.5 + 0.5) * n - 0.5).clamp(0.0, n - 1.001);
        let y = ((d * 0.5 + 0.5) * n - 0.5).clamp(0.0, n - 1.001);
        let (x0, y0) = (x as usize, y as usize);
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let g = &self.g;
        let k = self.n;
        let at = |xx: usize, yy: usize| g[yy.min(k - 1) * k + xx.min(k - 1)].min(1.0);
        let a = at(x0, y0) + (at(x0 + 1, y0) - at(x0, y0)) * tx;
        let b = at(x0, y0 + 1) + (at(x0 + 1, y0 + 1) - at(x0, y0 + 1)) * tx;
        a + (b - a) * ty
    }
}

/// The living jar. Driven only by observations, elapsed time and its own
/// seeded RNG, so a given sequence of updates always produces the same frame.
#[derive(Clone, Debug)]
pub struct JarScene {
    rng: fastrand::Rng,
    pub(crate) seed: u32,
    pub(crate) t: f64,
    acc: f32,
    pub(crate) obs_phase: Phase,
    pub(crate) storage: Storage,
    target: Shown,
    pub(crate) shown: Shown,
    pub(crate) hf: HeightField,
    pub(crate) cells: Vec<GasCell>,
    pub(crate) risers: Vec<Riser>,
    pub(crate) surf: Vec<SurfBubble>,
    pub(crate) pops: Vec<Pop>,
    pub(crate) mould: Mould,
    pub(crate) name: String,
    pub(crate) cover: Cover,
    pub(crate) reduced_motion: bool,
    /// Jar wobble from a poke: (offset, velocity) of a damped spring.
    pub(crate) wobble: (f32, f32),
}

impl JarScene {
    /// A new scene showing `obs`, already settled (bubbles present, mould grown).
    pub fn new(seed: u64, obs: &Observation) -> Self {
        let target = Shown::target(obs);
        let mut s = Self {
            rng: fastrand::Rng::with_seed(seed),
            seed: (seed ^ (seed >> 32)) as u32,
            t: 0.0,
            acc: 0.0,
            obs_phase: obs.phase,
            storage: obs.storage,
            target,
            shown: target,
            hf: HeightField::new(28),
            cells: Vec::new(),
            risers: Vec::new(),
            surf: Vec::new(),
            pops: Vec::new(),
            mould: Mould::new(28),
            name: String::from("Starter"),
            cover: if obs.storage == Storage::Counter {
                Cover::Cloth
            } else {
                Cover::Lid
            },
            reduced_motion: false,
            wobble: (0.0, 0.0),
        };
        // settle: populate cells and mould, then run a couple of seconds
        for _ in 0..2000 {
            if s.mould.coverage() + 0.002 >= mould_target(s.shown.spoilage) {
                break;
            }
            let (target, seed) = (mould_target(s.shown.spoilage), s.seed);
            s.mould.step(target, &mut s.rng, 0.0, seed);
        }
        for (i, v) in s.mould.g.iter_mut().enumerate() {
            if *v > 0.0 {
                *v = 0.4 + 0.6 * crate::noise::hash01(i as i32, 7, 3);
            }
        }
        let want = s.cell_target();
        for _ in 0..want {
            let mut c = s.spawn_cell();
            c.r = c.r_target * (0.6 + 0.4 * s.rng.f32());
            c.age = s.rng.f32() * c.life;
            s.cells.push(c);
        }
        for _ in 0..150 {
            s.step();
        }
        s.t = 0.0;
        s
    }

    /// Set the name hand-lettered on the label.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_cover(&mut self, cover: Cover) {
        self.cover = cover;
    }

    /// Reduced motion: no particles or shimmer.
    pub fn set_reduced_motion(&mut self, on: bool) {
        self.reduced_motion = on;
        if on {
            self.risers.clear();
            self.surf.clear();
            self.pops.clear();
        }
    }

    /// Scene time in seconds since construction.
    pub fn time(&self) -> f64 {
        self.t
    }

    /// Give the jar a nudge (it wobbles and the surface sloshes).
    pub fn poke(&mut self, strength: f32) {
        self.wobble.1 += strength * 6.0;
        self.hf.kick(-0.5, 0.0, 0.01 * strength, 3.0);
        self.hf.kick(0.5, 0.0, -0.01 * strength, 3.0);
    }

    /// Feed the latest observation and advance by `dt` seconds (fixed 60 Hz
    /// substeps; at most a quarter second is simulated per call).
    pub fn update(&mut self, obs: &Observation, dt: f32) {
        self.target = Shown::target(obs);
        self.obs_phase = obs.phase;
        if obs.storage != self.storage {
            self.storage = obs.storage;
            self.cover = if obs.storage == Storage::Counter {
                Cover::Cloth
            } else {
                Cover::Lid
            };
        }
        self.acc += dt.max(0.0);
        let mut n = 0;
        while self.acc >= STEP && n < 15 {
            self.step();
            self.acc -= STEP;
            n += 1;
        }
        if n == 15 {
            self.acc = 0.0;
        }
    }

    fn cell_target(&self) -> usize {
        let s = &self.shown;
        let n = (4.0 + 22.0 * s.activity + 9.0 * s.bubble_size * s.activity.sqrt())
            * (1.0 - 0.85 * s.chill)
            * (1.0 - s.dead);
        n.max(0.0) as usize
    }

    fn spawn_cell(&mut self) -> GasCell {
        let bs = self.shown.bubble_size;
        let u = self.rng.f32();
        // mostly small pockets with the odd big one, as in a real starter
        let r_target = (0.018 + 0.052 * bs) * (0.4 + 1.05 * u * u * u);
        // keep pockets mostly apart so they read as round bubbles, not stains;
        // try a few spots and keep the one with most clearance
        let level = self.shown.fill.max(0.05);
        let mut best = (f32::MIN, 0.0, 0.5);
        for _ in 0..6 {
            let th = (self.rng.f32() * 2.0 - 1.0) * 1.45;
            let tv = 0.08 + 0.82 * self.rng.f32().powf(0.8);
            let mut clear = f32::MAX;
            for c in &self.cells {
                // arc length and height in jar-height units (radius ~ 0.4 of height)
                let dx = (th - c.th) * 0.4;
                let dy = (tv - c.tv) * level;
                clear = clear.min((dx * dx + dy * dy).sqrt() - c.r_target - r_target);
            }
            if clear > best.0 {
                best = (clear, th, tv);
            }
            if clear > 0.01 {
                break;
            }
        }
        let (_, th, tv) = best;
        GasCell {
            th,
            tv,
            r: 0.0,
            // gas collects higher up: pockets grow larger towards the top
            r_target: r_target * (0.75 + 0.5 * tv),
            age: 0.0,
            life: 5.0 + 14.0 * self.rng.f32(),
            dying: false,
        }
    }

    /// Height of the starter surface at (s, d), in `v` units.
    pub(crate) fn surface_h(&self, s: f32, d: f32) -> f32 {
        let r2 = (s * s + d * d).min(1.0);
        if self.storage == Storage::Dried {
            // a loose heap of flakes
            let lump = 0.025 * crate::noise::noise2(s * 5.0, d * 5.0, self.seed ^ 0x61);
            return 0.12 + 0.10 * (1.0 - r2) + lump;
        }
        let dome = self.shown.dome;
        let amp = if dome >= 0.0 { 0.07 } else { 0.125 };
        // a dome is rounder than a parabola; a sag clings to the glass
        let shape = if dome >= 0.0 {
            (1.0 - r2).powf(0.8)
        } else {
            (1.0 - r2).powf(1.4)
        };
        self.shown.fill + dome * amp * shape + self.hf.sample(s, d)
    }

    /// Level of the hooch's top surface (flat, gentle waves added in paint).
    pub(crate) fn hooch_top(&self) -> f32 {
        self.shown.fill + self.shown.hooch_depth
    }

    fn step(&mut self) {
        let dt = STEP;
        self.shown.approach(&self.target, dt);
        self.t += dt as f64;
        let act = self.shown.activity * (1.0 - 0.9 * self.shown.chill) * (1.0 - self.shown.dead);
        let bs = self.shown.bubble_size;
        let level = self.shown.fill;

        // jar wobble spring
        let (x, v) = self.wobble;
        let v = (v - x * 120.0) * (-dt * 5.0f32).exp();
        self.wobble = (x + v * dt, v);

        // gas cells: grow, age, die or detach as risers
        let want = self.cell_target();
        let alive = self.cells.iter().filter(|c| !c.dying).count();
        if alive < want && self.rng.f32() < 0.25 {
            let c = self.spawn_cell();
            self.cells.push(c);
        } else if alive > want + 1 {
            if let Some(c) = self.cells.iter_mut().find(|c| !c.dying) {
                c.dying = true;
            }
        }
        let mut detached = Vec::new();
        for c in self.cells.iter_mut() {
            c.age += dt;
            if c.dying {
                c.r -= dt * 0.02;
            } else {
                c.r += (c.r_target - c.r) * (1.0 - (-dt * 0.6f32).exp());
                // slow creep upward with the gas
                c.tv += dt * 0.002 * act;
            }
            if !c.dying && c.age > c.life {
                if act > 0.25 && !self.reduced_motion && self.rng.f32() < 0.5 {
                    detached.push(*c);
                    c.r = 0.0;
                }
                c.dying = true;
            }
        }
        self.cells.retain(|c| c.r > 0.0 && c.tv < 1.0);

        if !self.reduced_motion {
            // risers
            let rate = act * 3.0 + bs * act * 2.0;
            if self.rng.f32() < rate * dt {
                let r = (0.006 + 0.022 * bs) * (0.5 + self.rng.f32());
                self.risers.push(Riser {
                    th: (self.rng.f32() * 2.0 - 1.0) * 1.4,
                    v: level * (0.05 + 0.6 * self.rng.f32()),
                    r: r * 0.3,
                    vy: 0.0,
                    phase: self.rng.f32() * std::f32::consts::TAU,
                });
            }
            for c in detached {
                self.risers.push(Riser {
                    th: c.th,
                    v: c.tv * level,
                    r: c.r_target.min(0.03),
                    vy: 0.0,
                    phase: self.rng.f32() * std::f32::consts::TAU,
                });
            }
            let mut popped = Vec::new();
            for b in self.risers.iter_mut() {
                b.r += dt * 0.004;
                let terminal = 0.016 + b.r * 2.4;
                b.vy += (terminal - b.vy) * (1.0 - (-dt * 2.0f32).exp());
                b.v += b.vy * dt;
                b.th += (self.t as f32 * 1.7 + b.phase).sin() * 0.04 * dt;
                b.phase += dt * 0.3;
            }
            let mut i = 0;
            while i < self.risers.len() {
                let b = self.risers[i];
                let s = b.th.sin();
                let edge = self.surface_h(s, -b.th.cos());
                if b.v + b.r * 0.6 >= edge {
                    popped.push((s, -b.th.cos() * 0.88, b.r * 2.2));
                    self.risers.swap_remove(i);
                } else {
                    i += 1;
                }
            }
            // bubbles surfacing on top
            let srate = act * 4.5 + bs * act * 2.0;
            if self.rng.f32() < srate * dt {
                let a = self.rng.f32() * std::f32::consts::TAU;
                let rr = self.rng.f32().sqrt() * 0.9;
                let r = (0.035 + 0.09 * bs) * (0.5 + self.rng.f32());
                self.surf.push(SurfBubble {
                    s: a.cos() * rr,
                    d: a.sin() * rr,
                    r,
                    age: 0.0,
                    life: 0.8 + 2.5 * self.rng.f32(),
                });
            }
            for b in self.surf.iter_mut() {
                b.age += dt;
                if b.age >= b.life {
                    popped.push((b.s, b.d, b.r));
                }
            }
            self.surf.retain(|b| b.age < b.life);
            for (s, d, r) in popped {
                self.pops.push(Pop { s, d, r, age: 0.0 });
                self.hf.kick(s, d, -0.007 * (r / 0.06).min(2.0), 1.2);
            }
            for p in self.pops.iter_mut() {
                p.age += dt;
            }
            self.pops.retain(|p| p.age < POP_LIFE);
        }

        // a viscous paste: stiff damping, slow relaxation
        self.hf.step(0.16, 0.90, 0.992);

        let (target, seed) = (mould_target(self.shown.spoilage), self.seed);
        self.mould.step(target, &mut self.rng, dt, seed);
    }
}

fn mould_target(spoilage: f32) -> f32 {
    if spoilage < 0.05 {
        0.0
    } else {
        (spoilage.powf(1.3) * 0.6).min(0.6)
    }
}
