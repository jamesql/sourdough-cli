//! The bake: the loaf, its crumb, the slice reveal, the oven and the dough
//! on its way there. Design: docs/architecture/04-bake-and-loaf.md.
//!
//! Every view is a pure function of its inputs: a [`Loaf`] (or a
//! [`DoughObservation`]), a seed and a time. [`BakeView`] owns the canvas and
//! caches the per-loaf work (surface texels, gas cells) so animation frames
//! stay cheap; a cache hit and a cold paint give identical pixels.
//!
//! ```
//! use ratatui::{buffer::Buffer, layout::Rect};
//! use sourdough_render::bake::{BakeShot, BakeView};
//! use sourdough_render::{Caps, SceneEnv, loaf_presets};
//!
//! let loaf = loaf_presets::loaf(loaf_presets::LoafPreset::Great);
//! let area = Rect::new(0, 0, 60, 20);
//! let mut buf = Buffer::empty(area);
//! let mut view = BakeView::new();
//! view.render(&BakeShot::Crumb(&loaf), &SceneEnv::default(), &Caps::default(), area, &mut buf);
//! ```

mod crumb;
mod dough;
mod form;
mod layer;
mod model;
mod oven;
mod show;
mod slice;
mod stage;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use sourdough_sim::{BakeStage, DoughObservation, Loaf};

use crate::canvas::PixelCanvas;
use crate::caps::{Caps, ColorTier};
use crate::color::Lin;
use crate::jar::{JarScene, SceneEnv};
use crate::post::{Glow, vignette};
use crate::quantize::pack;

pub use show::ExteriorAngle;

use crumb::Crumb;
use layer::Layer;
use model::{Model, Spec, seed32};
use stage::Ctx;

/// What to draw.
#[derive(Clone, Copy, Debug)]
pub enum BakeShot<'a> {
    /// The finished loaf on a board.
    Exterior(&'a Loaf, ExteriorAngle),
    /// Half the loaf, cut face towards the viewer: the crumb shot.
    Crumb(&'a Loaf),
    /// Whole loaf, knife, halves parting, crumb revealed; `t` runs 0..1.
    Slice(&'a Loaf, f32),
    /// The Dutch oven. `loaf` is the loaf this dough will become, when known
    /// (it sets the final height, ear and crumb); `time` is seconds of scene
    /// time for the fire and steam.
    Oven {
        dough: &'a DoughObservation,
        loaf: Option<&'a Loaf>,
        seed: u64,
        time: f32,
    },
    /// The dough before the oven (levain, autolyse, bulk, bench rest, proof,
    /// retard, scoring), and after it (cooling, sliced, lost). Oven stages
    /// are forwarded to the oven scene.
    Dough {
        dough: &'a DoughObservation,
        loaf: Option<&'a Loaf>,
        seed: u64,
        time: f32,
    },
    /// The breadbox turntable at `angle` radians.
    Rotating(&'a Loaf, f32),
    /// Exterior and crumb side by side on a plain backdrop, for loaf cards.
    Card(&'a Loaf),
}

/// Per-loaf work that does not change from frame to frame.
#[derive(Clone, Debug)]
struct LoafCache {
    key: u64,
    model: Model,
    crumb: Crumb,
}

/// A surface model on loan from one of the caches.
enum Held {
    Loaf(LoafCache),
    Dough(u64, Model),
}

impl Held {
    fn model(&self) -> &Model {
        match self {
            Held::Loaf(c) => &c.model,
            Held::Dough(_, m) => m,
        }
    }
}

#[derive(Clone, Debug)]
struct LevainCache {
    key: u64,
    time: f32,
    scene: JarScene,
}

/// Owns the canvas, post buffers and caches. Rendering the same shot twice,
/// or with a fresh view, gives identical pixels.
#[derive(Clone, Debug, Default)]
pub struct BakeView {
    canvas: PixelCanvas,
    glow: Glow,
    layer: Layer,
    loaf: Option<LoafCache>,
    dough: Option<(u64, Model)>,
    levain: Option<LevainCache>,
}

/// A stable fingerprint of everything about a loaf that affects its picture.
pub fn loaf_key(l: &Loaf) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut put = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    let a = &l.attrs;
    put(l.seed);
    put(l.render_version as u64);
    put(l.shape as u64);
    put(l.score_pattern as u64);
    for f in [
        l.flour_white,
        l.flour_wholemeal,
        l.flour_rye,
        l.hydration,
        a.proof,
        a.spring,
        a.ear,
        a.crumb_open,
        a.crumb_irregularity,
        a.crust_colour,
        a.blisters,
        a.gummy,
        a.blowout,
    ] {
        put(f.to_bits() as u64);
    }
    put(a.crumb_type as u64);
    put(((a.crumb_colour.0 as u64) << 16)
        | ((a.crumb_colour.1 as u64) << 8)
        | a.crumb_colour.2 as u64);
    h
}

impl BakeView {
    pub fn new() -> Self {
        Self::default()
    }

    /// Take the per-loaf cache out (building it if needed); put it back
    /// with `self.loaf = Some(..)` after painting.
    fn take_loaf(&mut self, loaf: &Loaf) -> LoafCache {
        let key = loaf_key(loaf);
        match self.loaf.take() {
            Some(c) if c.key == key => c,
            _ => {
                let spec = Spec::of(loaf);
                let crumb = Crumb::new(loaf, &spec.form);
                LoafCache {
                    key,
                    model: Model::new(spec),
                    crumb,
                }
            }
        }
    }

    /// The surface model for a dough: the loaf's own when known, otherwise a
    /// generic one for its shape and score.
    fn take_dough(&mut self, d: &DoughObservation, loaf: Option<&Loaf>, seed: u64) -> Held {
        if let Some(l) = loaf {
            return Held::Loaf(self.take_loaf(l));
        }
        let shape = d.shape.unwrap_or(sourdough_sim::Shape::Boule);
        let pattern = d.score_pattern.unwrap_or(sourdough_sim::ScorePattern::None);
        let key = seed ^ ((shape as u64) << 56) ^ ((pattern as u64) << 48) ^ 0x5eed;
        match self.dough.take() {
            Some((k, m)) if k == key => Held::Dough(k, m),
            _ => Held::Dough(
                key,
                Model::new(dough::spec_for(shape, pattern, seed32(seed))),
            ),
        }
    }

    fn put_back(&mut self, h: Held) {
        match h {
            Held::Loaf(c) => self.loaf = Some(c),
            Held::Dough(k, m) => self.dough = Some((k, m)),
        }
    }

    /// Paint `shot` into the internal canvas at `w` x `h` pixels, including
    /// post passes, and return it.
    pub fn paint(
        &mut self,
        shot: &BakeShot,
        env: &SceneEnv,
        tier: ColorTier,
        w: usize,
        h: usize,
    ) -> &PixelCanvas {
        if self.canvas.width() != w || self.canvas.height() != h {
            self.canvas.resize(w, h);
        }
        if w < 4 || h < 4 {
            self.canvas.clear(Lin::BLACK);
            return &self.canvas;
        }
        if self.layer.w != w * layer::SS || self.layer.h != h * layer::SS {
            self.layer = Layer::for_canvas(w, h);
        }
        let mut glow = 0.0;
        let mut vig = 0.38;
        match *shot {
            BakeShot::Exterior(loaf, angle) => {
                let ctx = ctx_for(env, tier, loaf.seed, 0.0);
                let lc = self.take_loaf(loaf);
                show::exterior(
                    &mut self.canvas,
                    &mut self.layer,
                    &lc.model,
                    loaf,
                    angle,
                    &ctx,
                );
                self.loaf = Some(lc);
            }
            BakeShot::Crumb(loaf) => {
                let ctx = ctx_for(env, tier, loaf.seed, 0.0);
                let lc = self.take_loaf(loaf);
                show::crumb_view(
                    &mut self.canvas,
                    &mut self.layer,
                    &lc.model,
                    &lc.crumb,
                    loaf,
                    &ctx,
                );
                self.loaf = Some(lc);
            }
            BakeShot::Slice(loaf, t) => {
                let ctx = ctx_for(env, tier, loaf.seed, t * 6.0);
                let lc = self.take_loaf(loaf);
                slice::slice(
                    &mut self.canvas,
                    &mut self.layer,
                    &lc.model,
                    &lc.crumb,
                    loaf,
                    t,
                    &ctx,
                );
                self.loaf = Some(lc);
            }
            BakeShot::Rotating(loaf, angle) => {
                let ctx = ctx_for(env, tier, loaf.seed, 0.0);
                let lc = self.take_loaf(loaf);
                show::rotating(
                    &mut self.canvas,
                    &mut self.layer,
                    &lc.model,
                    loaf,
                    angle,
                    &ctx,
                );
                self.loaf = Some(lc);
            }
            BakeShot::Card(loaf) => {
                let ctx = ctx_for(env, tier, loaf.seed, 0.0);
                let lc = self.take_loaf(loaf);
                show::card(
                    &mut self.canvas,
                    &mut self.layer,
                    &lc.model,
                    &lc.crumb,
                    loaf,
                    &ctx,
                );
                self.loaf = Some(lc);
                vig = 0.2;
            }
            BakeShot::Oven {
                dough,
                loaf,
                seed,
                time,
            } => {
                self.paint_oven(dough, loaf, seed, time, env, tier);
                glow = 0.7;
                vig = 0.45;
            }
            BakeShot::Dough {
                dough,
                loaf,
                seed,
                time,
            } => match dough.stage {
                BakeStage::OvenLidOn | BakeStage::OvenLidOff => {
                    self.paint_oven(dough, loaf, seed, time, env, tier);
                    glow = 0.7;
                    vig = 0.45;
                }
                BakeStage::Levain => {
                    self.paint_levain(dough, seed, time, env, tier);
                    glow = 0.55;
                }
                BakeStage::Sliced if loaf.is_some() => {
                    let loaf = loaf.expect("checked");
                    let ctx = ctx_for(env, tier, loaf.seed, time);
                    let lc = self.take_loaf(loaf);
                    show::crumb_view(
                        &mut self.canvas,
                        &mut self.layer,
                        &lc.model,
                        &lc.crumb,
                        loaf,
                        &ctx,
                    );
                    self.loaf = Some(lc);
                }
                _ => {
                    let ctx = ctx_for(env, tier, seed, time);
                    let held = self.take_dough(dough, loaf, seed);
                    dough::paint(
                        &mut self.canvas,
                        &mut self.layer,
                        held.model(),
                        dough,
                        loaf,
                        &ctx,
                    );
                    self.put_back(held);
                }
            },
        }
        if tier != ColorTier::Ansi256 {
            if env.glow && glow > 0.0 {
                self.glow
                    .apply(&mut self.canvas, 0.42, glow, (h as f32 * 0.06).max(2.0));
            }
            vignette(&mut self.canvas, vig);
        }
        &self.canvas
    }

    fn paint_oven(
        &mut self,
        d: &DoughObservation,
        loaf: Option<&Loaf>,
        seed: u64,
        time: f32,
        env: &SceneEnv,
        tier: ColorTier,
    ) {
        let ctx = ctx_for(env, tier, seed, time);
        let held = self.take_dough(d, loaf, seed);
        oven::paint(
            &mut self.canvas,
            &mut self.layer,
            held.model(),
            d,
            loaf,
            &ctx,
        );
        self.put_back(held);
    }

    fn paint_levain(
        &mut self,
        d: &DoughObservation,
        seed: u64,
        time: f32,
        env: &SceneEnv,
        tier: ColorTier,
    ) {
        let obs = dough::levain_observation(d);
        let key = seed ^ 0x1e7a_1e7a;
        let time = time.max(0.0);
        let fresh = match &self.levain {
            Some(c) => c.key != key || time < c.time,
            None => true,
        };
        if fresh {
            let mut scene = JarScene::new(seed, &obs);
            scene.set_name("Levain");
            self.levain = Some(LevainCache {
                key,
                time: 0.0,
                scene,
            });
        }
        let c = self.levain.as_mut().expect("just filled");
        let mut left = time - c.time;
        while left > 0.0 {
            let dt = left.min(0.25);
            c.scene.update(&obs, dt);
            left -= dt;
        }
        c.time = time;
        c.scene.paint_for(&mut self.canvas, env, tier);
    }

    /// Render `shot` into `area` of `buf`.
    pub fn render(
        &mut self,
        shot: &BakeShot,
        env: &SceneEnv,
        caps: &Caps,
        area: Rect,
        buf: &mut Buffer,
    ) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        self.paint(
            shot,
            env,
            caps.color,
            area.width as usize,
            area.height as usize * 2,
        );
        pack(&self.canvas, buf, area, caps.color);
        if let BakeShot::Dough { dough, .. } = shot {
            if dough.stage == BakeStage::Levain {
                if let Some(c) = &self.levain {
                    c.scene.overlay(buf, area, &self.canvas, caps);
                }
            }
        }
    }

    /// The canvas from the last paint.
    pub fn canvas(&self) -> &PixelCanvas {
        &self.canvas
    }
}

fn ctx_for(env: &SceneEnv, tier: ColorTier, seed: u64, t: f32) -> Ctx {
    Ctx {
        env: *env,
        tier,
        seed: seed32(seed),
        t,
    }
}

/// Paint the loaf card art (exterior and crumb side by side) into a canvas
/// of any size, in true colour, ready for the card exporter.
pub fn paint_card_art(c: &mut PixelCanvas, loaf: &Loaf) {
    let mut view = BakeView::new();
    let (w, h) = (c.width(), c.height());
    view.paint(
        &BakeShot::Card(loaf),
        &SceneEnv::default(),
        ColorTier::TrueColor,
        w,
        h,
    );
    c.pixels_mut().copy_from_slice(view.canvas.pixels());
}
