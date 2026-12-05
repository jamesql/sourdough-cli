//! The oven: a cast-iron combo cooker on the rack above a burner. The
//! flames are procedural teardrop tongues, each flickering on its own clock,
//! so the fire is a pure function of time; its glow warms the enamel walls. With the lid off the loaf rises on a damped spring
//! towards its final height, the score opens into the ear and the crust
//! browns, all from the `DoughObservation`.

use std::sync::OnceLock;

use sourdough_sim::{BakeStage, DoughObservation, Loaf};

use super::layer::Layer;
use super::model::{Light, Model, Params, WHOLE, draw};
use super::show::fit;
use super::stage::{Ctx, steam};
use crate::canvas::PixelCanvas;
use crate::color::{Gradient, Lin, clamp01, smoothstep};
use crate::noise::{hash01, noise2};

/// The 37-step fire palette: black, red, orange, yellow, white.
fn palette() -> &'static [Lin; 37] {
    static P: OnceLock<[Lin; 37]> = OnceLock::new();
    P.get_or_init(|| {
        const RGB: [u32; 37] = [
            0x070707, 0x1f0707, 0x2f0f07, 0x470f07, 0x571707, 0x671f07, 0x771f07, 0x8f2707,
            0x9f2f07, 0xaf3f07, 0xbf4707, 0xc74707, 0xdf4f07, 0xdf5707, 0xdf5707, 0xd75f07,
            0xd75f07, 0xd7670f, 0xcf6f0f, 0xcf770f, 0xcf7f0f, 0xcf8717, 0xc78717, 0xc78f17,
            0xc7971f, 0xbf9f1f, 0xbf9f1f, 0xbfa727, 0xbfa727, 0xbfaf2f, 0xb7af2f, 0xb7b72f,
            0xb7b737, 0xcfcf6f, 0xdfdf9f, 0xefefc7, 0xffffff,
        ];
        let mut p = [Lin::BLACK; 37];
        for (o, v) in p.iter_mut().zip(RGB) {
            *o = Lin::hex(v);
        }
        p
    })
}

/// Heat (0..1) of the burner flames at canvas pixel (`x`, `y`): a row of
/// teardrop tongues rising from evenly spaced ports, each with its own
/// flickering height, leaning and licking more towards the tip. A pure
/// function of time; no two neighbouring tongues pulse together, so the
/// band never flashes as a whole.
#[allow(clippy::too_many_arguments)]
pub(crate) fn flame_heat(
    x: f32,
    y: f32,
    base_y: f32,
    fh: f32,
    period: f32,
    t: f32,
    seed: u32,
) -> f32 {
    let yy = (base_y - y) / fh.max(1.0);
    if !(0.0..1.0).contains(&yy) {
        return 0.0;
    }
    let u0 = x / period;
    // the whole tongue sways, the tip most
    let sway = noise2(u0 * 0.45 + 7.0, t * 0.9, seed ^ 0x11) * 0.5 * yy * yy
        + noise2(u0 * 1.3, yy * 2.5 - t * 3.1, seed ^ 0x13) * 0.2 * yy;
    let u = u0 + sway;
    let pid = u.floor();
    let pi = pid as i32;
    let du = u - pid - 0.5 - (hash01(pi, 2, seed) - 0.5) * 0.2;
    // each tongue's own size and height, flickering
    let wk = 0.8 + 0.45 * hash01(pi, 3, seed);
    let ht = 0.32
        + 0.3 * hash01(pi, 1, seed)
        + 0.4 * (0.5 + 0.5 * noise2(pid * 3.7, t * 2.2, seed ^ 0x17));
    let v = yy / ht;
    if v >= 1.0 {
        return 0.0;
    }
    // licks of turbulence travelling up the flame
    let turb = noise2(x * 0.35, y * 0.45 + t * 7.0, seed ^ 0x19) * 0.09 * (0.3 + v);
    // a teardrop: rounded low down, drawn to a point
    let width = 0.55 * wk * (1.0 - v).powf(0.8) * (0.35 + 2.2 * v).sqrt() + turb;
    let edge = width - du.abs();
    if edge <= 0.0 {
        return 0.0;
    }
    let core = clamp01(edge / width.max(0.02));
    clamp01(smoothstep(0.0, 0.07, edge) * (0.3 + 0.75 * core) * (1.0 - 0.55 * v))
}

/// Height of the loaf for a spring progress, on a damped spring: it
/// overshoots a little and settles.
fn sprung(s: f32) -> f32 {
    let s = clamp01(s);
    let (zeta, w) = (5.0, 7.0);
    1.0 - (-zeta * s).exp() * ((w * s).cos() + zeta / w * (w * s).sin())
}

pub(crate) fn paint(
    c: &mut PixelCanvas,
    layer: &mut Layer,
    m: &Model,
    d: &DoughObservation,
    loaf: Option<&Loaf>,
    ctx: &Ctx,
) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    let t = ctx.t;
    let lid_off = d.stage != BakeStage::OvenLidOn;
    // seconds since the lid came off, in bake time
    let since = if lid_off { d.stage_hours * 3600.0 } else { 0.0 };
    let lift = if lid_off {
        smoothstep(0.0, 4.0, since)
    } else {
        0.0
    };
    let flicker =
        1.0 + 0.04 * noise2(t * 1.7, 0.0, ctx.seed) + 0.02 * noise2(t * 6.0, 3.0, ctx.seed);

    // the enamel cavity, lit from below by the element
    let fire_h = (h * 0.2).max(4.0).round();
    let fire_top = h - fire_h;
    let enamel = Gradient::new(&[
        (0.0, Lin::hex(0x0e1014)),
        (0.6, Lin::hex(0x171a21)),
        (1.0, Lin::hex(0x1d1a1a)),
    ]);
    let heat = Lin::new(1.0, 0.42, 0.12);
    let side = (w * 0.12).max(3.0);
    for y in 0..c.height() {
        let yf = y as f32 / h;
        let base = enamel.at(yf);
        let warm = yf.powi(3) * 0.55 * flicker;
        for x in 0..c.width() {
            let xf = x as f32;
            // side walls in perspective: lighter panels at the edges
            let edge = (side - xf).max(xf - (w - side)).max(0.0) / side;
            let speck = 1.0 + 0.08 * noise2(xf * 0.9, y as f32 * 0.9, ctx.seed ^ 0xe1);
            let mut col = base * (1.0 + 0.5 * edge) * speck + heat * (warm * (0.6 + 0.6 * edge));
            if ctx.flat256() {
                col = Lin::hex(0x1c1c1c) + heat * (warm * 0.6);
            }
            c.set(x as i32, y as i32, col);
        }
    }
    // the oven light, a warm spot top centre
    c.soft_ellipse(
        w * 0.5,
        -h * 0.02,
        w * 0.12,
        h * 0.08,
        h * 0.06,
        Lin::new(1.0, 0.85, 0.6),
        0.35,
    );

    // the burner and its flames
    let fw = c.width();
    let pal = palette();
    let base_y = h - 1.0;
    let period = (w / 11.0).max(4.0);
    for y in (fire_top.max(0.0) as usize)..c.height() {
        for x in 0..fw {
            let q = flame_heat(
                x as f32 + 0.5,
                y as f32 + 0.5,
                base_y,
                fire_h + 1.0,
                period,
                t,
                ctx.seed,
            );
            if q <= 0.0 {
                continue;
            }
            let col = pal[(q * 36.0).round().min(36.0) as usize];
            c.blend(x as i32, y as i32, col * 1.15, smoothstep(0.0, 0.35, q));
        }
    }
    // the glowing coil along the bottom
    let coil_y = h - 1.0;
    for x in 0..fw {
        let k = 0.85 + 0.15 * noise2(x as f32 * 0.4, t * 0.5, ctx.seed ^ 0x3c);
        c.blend(x as i32, coil_y as i32, Lin::new(1.4, 0.55, 0.15) * k, 0.9);
    }

    // rack
    let rack_y = (fire_top - h * 0.02).round();
    let chrome = Lin::hex(0x8c9096);
    for x in 0..fw {
        c.set(x as i32, rack_y as i32, chrome * (0.7 + 0.3 * flicker));
        if (x as f32 % (w / 14.0).max(3.0)) < 1.0 {
            for k in 1..3 {
                c.blend(x as i32, rack_y as i32 + k, chrome * 0.6, 0.6);
            }
        }
    }

    // the loaf and the pot
    let form = &m.spec.form;
    let final_h = form.height;
    let start_h = final_h * 0.62;
    let height = start_h + (final_h - start_h) * sprung(d.spring_progress);
    let crust = clamp01(d.crust_colour);
    let p = Params {
        height,
        open: smoothstep(0.1, 0.9, d.spring_progress),
        crust,
        dough: 1.0 - smoothstep(0.02, 0.3, crust),
        dough_col: Lin::from_rgb(d.colour),
        flour_k: 1.0,
    };
    let elev = 0.32;
    let pot_w = w * 0.62;
    let base_top = rack_y - (h * 0.07).max(2.0);
    let rect = (
        w * 0.5 - pot_w * 0.36,
        h * 0.18,
        w * 0.5 + pot_w * 0.36,
        base_top + h * 0.02,
    );
    let cam = fit(form, final_h * 1.12, rect, elev, 0.0);
    // shallow skillet base: back rim, then the loaf, then the front wall
    let pot_l = w * 0.5 - pot_w * 0.5;
    let pot_r = w * 0.5 + pot_w * 0.5;
    let rim_ry = (pot_w * 0.5 * elev.sin()).max(1.5);
    let iron = Lin::hex(0x1b1b1d);
    let glint = Lin::new(1.0, 0.6, 0.3);
    c.soft_ellipse(w * 0.5, base_top, pot_w * 0.5, rim_ry, 0.8, iron * 0.7, 1.0);
    c.soft_ellipse(
        w * 0.5,
        base_top,
        pot_w * 0.46,
        rim_ry * 0.86,
        0.8,
        Lin::hex(0x0b0b0c),
        1.0,
    );
    // parchment under the loaf
    c.soft_ellipse(
        w * 0.5,
        base_top + rim_ry * 0.1,
        pot_w * 0.3,
        rim_ry * 0.55,
        1.0,
        Lin::hex(0x7a6448) * 0.6,
        0.8,
    );
    if lift < 1.0 || lid_off {
        layer.clear();
        if lid_off {
            let light = Light {
                key: (-0.3, -0.5, 0.81),
                key_col: Lin::new(1.0, 0.72, 0.45) * 0.9,
                fill: (0.0, -0.3, -0.95),
                fill_col: Lin::new(1.0, 0.45, 0.15) * 0.5 * flicker,
                amb: Lin::new(0.16, 0.12, 0.10),
            };
            let fr = m.frame(&p, &light, cam.view(), 0.0);
            draw(layer, m, &fr, &cam, WHOLE, false);
            layer.composite(c);
        }
    }
    // front wall of the skillet with its handle
    let front_y = base_top + rim_ry;
    let wall_h = (h * 0.06).max(2.0);
    for y in (front_y - rim_ry * 0.2) as i32..(front_y + wall_h) as i32 {
        for x in pot_l as i32..pot_r as i32 {
            let u = (x as f32 - w * 0.5) / (pot_w * 0.5);
            let curve = rim_ry * (1.0 - u * u).max(0.0).sqrt();
            let top = base_top + curve;
            if (y as f32) < top || (y as f32) > top + wall_h {
                continue;
            }
            let shade = 0.8 + 0.5 * (1.0 - u.abs()) + 0.4 * ((y as f32 - top) / wall_h);
            c.set(x, y, iron * shade + glint * (0.05 * (1.0 - u.abs())));
        }
    }
    for x in pot_r as i32..(pot_r + w * 0.08) as i32 {
        for dy in 0..2 {
            c.set(x, (base_top + rim_ry * 0.4) as i32 + dy, iron * 1.4);
        }
    }

    // the lid: a deep cast-iron dome, lifting away when it comes off
    if lift < 1.0 {
        let off = lift * lift * h * 1.1;
        let lid_h = h * 0.5;
        let cx = w * 0.5;
        let bottom = base_top + rim_ry * 0.6 - off;
        for y in ((bottom - lid_h).floor() as i32).max(0)..(bottom.ceil() as i32 + 1).min(h as i32)
        {
            for x in (cx - pot_w * 0.5) as i32..(cx + pot_w * 0.5) as i32 + 1 {
                let u = (x as f32 + 0.5 - cx) / (pot_w * 0.5);
                let v = (bottom - y as f32 - 0.5) / lid_h;
                // a rounded dome profile
                let prof = (1.0 - u.abs().powf(3.0)).max(0.0).powf(0.35);
                if v < 0.0 || v > prof {
                    continue;
                }
                let n = 1.0 - u.abs();
                let sheen =
                    smoothstep(0.7, 0.98, 1.0 - (u + 0.4).abs()) * smoothstep(0.3, 0.8, v) * 0.06;
                let warm_low = (1.0 - v).powi(3) * 0.12 * flicker;
                let col =
                    iron * (0.55 + 0.45 * n) + Lin::new(0.6, 0.62, 0.66) * sheen + heat * warm_low;
                c.set(x, y, col);
            }
        }
        // knob
        let kt = bottom - lid_h * 1.0;
        c.soft_ellipse(
            cx,
            kt,
            pot_w * 0.06,
            (h * 0.025).max(1.0),
            0.6,
            iron * 1.3,
            1.0,
        );
        if !lid_off {
            // steam leaking from under the lid
            steam(
                c,
                cx - pot_w * 0.48,
                cx + pot_w * 0.48,
                bottom,
                h * 0.12,
                d.steam * 0.6,
                t,
                ctx.seed,
            );
        }
    }
    if lid_off {
        // the burst when the lid lifts, then the bake's own steam
        let burst = (1.0 - smoothstep(0.0, 40.0, since)) * 0.8;
        let (lx, ly) = cam.project(0.0, 0.0, height);
        steam(
            c,
            lx - form.half_len * cam.scale * 0.9,
            lx + form.half_len * cam.scale * 0.9,
            ly + 2.0,
            h * 0.35,
            clamp01(d.steam + burst),
            t,
            ctx.seed ^ 7,
        );
    }
    let _ = loaf;
}
