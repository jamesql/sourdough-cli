//! Shared set pieces: the kitchen behind the bread, a wooden board, a wire
//! rack, steam.

use super::model::Cam;
use crate::canvas::PixelCanvas;
use crate::caps::ColorTier;
use crate::color::{Lin, smoothstep};
use crate::jar::kitchen::{daylight, paint_kitchen};
use crate::jar::{Geom, SceneEnv};
use crate::noise::{fbm, hash01, noise2};

/// Everything a scene painter needs besides its subject.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ctx {
    pub env: SceneEnv,
    pub tier: ColorTier,
    pub seed: u32,
    /// Seconds, for ambient motion (motes, steam, fire).
    pub t: f32,
}

impl Ctx {
    pub fn flat256(&self) -> bool {
        self.tier == ColorTier::Ansi256
    }

    /// Key light colour and ambient level for the time of day.
    pub fn daylight(&self) -> (Lin, f32) {
        let dl = daylight(self.env.hour);
        (dl.light, dl.ambient)
    }
}

/// The kitchen wall, window and counter. `subject` is (centre x, base y,
/// half width) of what stands on the counter, for the window placement and
/// the soft shadow; `counter` is (back edge y, front edge y).
pub(crate) fn kitchen(
    c: &mut PixelCanvas,
    ctx: &Ctx,
    subject: (f32, f32, f32),
    counter: (f32, f32),
) {
    let (w, h) = (c.width(), c.height());
    let mut g = Geom::new(w, h, false);
    g.cx = subject.0.round();
    g.r_out = subject.2.max(1.0);
    g.r_in = g.r_out * 0.93;
    g.base_y = subject.1;
    g.counter_y = counter.0.round().clamp(2.0, h as f32 - 2.0);
    g.counter_front = counter.1.round().clamp(g.counter_y + 1.0, h as f32 - 1.0);
    paint_kitchen(c, &g, &ctx.env, ctx.seed, ctx.t, ctx.flat256());
}

/// A wooden board lying on the counter, drawn in the camera's projection.
/// `hw`, `hd` are half extents in world units, `thick` its thickness.
pub(crate) fn board(c: &mut PixelCanvas, cam: &Cam, hw: f32, hd: f32, thick: f32, ctx: &Ctx) {
    let (_, amb) = ctx.daylight();
    let (se, ce) = cam.elev.sin_cos();
    let (w, h) = (c.width() as i32, c.height() as i32);
    let corner = 0.12;
    let wood = Lin::hex(0xa77a4c) * amb;
    let edge = Lin::hex(0x6d4a2c) * amb;
    let top_back = cam.gy - cam.scale * hd * se;
    let front_bot = cam.gy + cam.scale * (hd * se + thick * ce);
    let y0 = (top_back.floor() as i32 - 1).max(0);
    let y1 = (front_bot.ceil() as i32 + 1).min(h);
    let x0 = ((cam.cx - hw * cam.scale).floor() as i32 - 1).max(0);
    let x1 = ((cam.cx + hw * cam.scale).ceil() as i32 + 1).min(w);
    let inside = |x: f32, y: f32| -> f32 {
        // rounded rectangle, signed distance in world units (negative inside)
        let qx = x.abs() - (hw - corner);
        let qy = y.abs() - (hd - corner);
        let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
        out + qx.max(qy).min(0.0) - corner
    };
    for py in y0..y1 {
        for px in x0..x1 {
            let (sx, sy) = (px as f32 + 0.5, py as f32 + 0.5);
            let x = (sx - cam.cx) / cam.scale;
            // top surface (z = 0)
            let yt = (cam.gy - sy) / (cam.scale * se.max(0.05));
            let dt = inside(x, yt);
            let aa = 0.7 / cam.scale;
            if dt < aa {
                let k = smoothstep(aa, -aa, dt);
                let grain = fbm(x * 1.4, yt * 16.0, 3, ctx.seed ^ 0x91);
                let ring = noise2(x * 0.7, yt * 40.0, ctx.seed ^ 0x93);
                let mut col = wood * (1.0 + 0.10 * grain + 0.05 * ring);
                // knife marks and wear
                col =
                    col * (1.0 - 0.05 * smoothstep(0.55, 0.9, noise2(x * 9.0, yt * 2.0, ctx.seed)));
                // lighter towards the window
                col = col * (1.0 - 0.08 * (x / hw));
                if ctx.flat256() {
                    col = wood;
                }
                c.blend(px, py, col, k);
                continue;
            }
            // front face: below the front edge of the top
            let y_front_top = cam.gy + cam.scale * (hd * se);
            let zf = -(sy - y_front_top) / (cam.scale * ce.max(0.05));
            if zf <= 0.0 && zf >= -thick && x.abs() < hw - corner * 0.3 {
                let shade = 0.75 - 0.25 * (-zf / thick);
                let col =
                    edge * shade * (1.0 + 0.06 * noise2(x * 20.0, zf * 50.0, ctx.seed ^ 0x95));
                c.set(px, py, if ctx.flat256() { edge * 0.7 } else { col });
            }
        }
    }
}

/// A soft contact shadow under something sitting at (cx, base) on the board.
pub(crate) fn contact_shadow(c: &mut PixelCanvas, cam: &Cam, half_x: f32, half_y: f32) {
    let se = cam.elev.sin().max(0.08);
    let (x, y) = cam.project(0.12 * half_x, 0.0, 0.0);
    c.soft_ellipse(
        x,
        y,
        half_x * cam.scale * 1.08,
        (half_y * se * cam.scale * 1.15).max(1.2),
        (cam.scale * 0.12).max(1.0),
        Lin::BLACK,
        0.55,
    );
}

/// Wisps of steam rising from a region (x0..x1 at y), thinning as `amount`
/// falls. Stateless: a function of time only.
#[allow(clippy::too_many_arguments)]
pub(crate) fn steam(
    c: &mut PixelCanvas,
    x0: f32,
    x1: f32,
    y: f32,
    rise: f32,
    amount: f32,
    t: f32,
    seed: u32,
) {
    if amount <= 0.01 {
        return;
    }
    // Each wisp is a thin ribbon traced up a wavering line: narrow where it
    // leaves the loaf, widening and fading as it climbs, with denser puffs
    // travelling up it. Wisps are born and die on their own clocks, so the
    // whole plume never pulses at once.
    let n = (3.0 + 6.0 * amount).round() as i32;
    let span = (x1 - x0).max(1.0);
    let segs = ((rise / 1.2).ceil() as i32).clamp(6, 40);
    let white = Lin::new(0.92, 0.92, 0.94);
    for i in 0..n {
        let hsh = |k: i32| hash01(i, k, seed ^ 0xa1);
        let life = 3.2 + 2.4 * hsh(1);
        let age = (t + hsh(2) * life).rem_euclid(life) / life;
        // a wisp fades in, holds, and thins away
        let life_k = smoothstep(0.0, 0.2, age) * (1.0 - smoothstep(0.65, 1.0, age));
        if life_k <= 0.01 {
            continue;
        }
        let born = ((t + hsh(2) * life) / life).floor() as i32;
        let base = x0 + span * (0.08 + 0.84 * hash01(i, born, seed ^ 0xa3));
        let lean = (hash01(i, born, seed ^ 0xa5) - 0.5) * span * 0.25 + span * 0.06;
        let ph = hsh(4) * std::f32::consts::TAU;
        let freq = 4.0 + 3.0 * hsh(5);
        for k in 0..segs {
            let s = (k as f32 + 0.5) / segs as f32;
            // the ribbon is only as long as the wisp is old
            let reach = (age * 1.6).min(1.0);
            if s > reach {
                break;
            }
            let wave = (s * freq + ph - t * 1.6).sin() * span * 0.05 * s
                + (s * freq * 2.3 + ph * 1.7 - t * 2.4).sin() * span * 0.015;
            let px = base + lean * s * s + wave;
            let py = y - s * rise;
            let r = 0.7 + s * rise * 0.16;
            let puff = 0.65 + 0.35 * (s * 9.0 - t * 3.0 + ph).sin();
            let fade = smoothstep(0.0, 0.12, s)
                * (1.0 - s).powf(1.4)
                * (1.0 - smoothstep(0.8, 1.0, s / reach.max(0.01)) * 0.6);
            let alpha = 0.075 * amount * life_k * fade * puff * (1.6 / (0.8 + r * 0.4)).min(1.4);
            c.soft_ellipse(px, py, r, r * 1.1, r * 0.75, white, alpha);
        }
    }
}

/// A cooling rack: thin bright wires seen from the front.
pub(crate) fn rack(c: &mut PixelCanvas, cam: &Cam, hw: f32, hd: f32, legs: f32, amb: f32) {
    let (se, ce) = cam.elev.sin_cos();
    let wire = Lin::hex(0xb8bcc0) * amb;
    let dark = Lin::hex(0x55585c) * amb;
    // wires running left to right at several depths, back to front
    let rows = 7;
    for r in 0..rows {
        let y = hd - 2.0 * hd * r as f32 / (rows - 1) as f32;
        let sy = cam.gy - cam.scale * (y * se);
        let x0 = cam.cx - hw * cam.scale;
        let x1 = cam.cx + hw * cam.scale;
        for x in x0 as i32..=x1 as i32 {
            c.blend(x, sy.round() as i32, wire, 0.8);
        }
    }
    // the front rail and legs
    let fy = cam.gy + cam.scale * hd * se;
    for x in (cam.cx - hw * cam.scale) as i32..=(cam.cx + hw * cam.scale) as i32 {
        c.set(x, fy.round() as i32, wire * 1.1);
    }
    let leg_h = legs * cam.scale * ce;
    for lx in [
        cam.cx - hw * cam.scale * 0.95,
        cam.cx + hw * cam.scale * 0.95,
    ] {
        for k in 0..leg_h.ceil() as i32 {
            c.set(lx.round() as i32, fy.round() as i32 + 1 + k, dark);
        }
    }
}
