//! The dough before (and after) the oven: autolyse in a bowl, bulk in a
//! marked tub, the bench rest, proof and retard in a banneton, the scoring
//! view from above, cooling on a rack, and a lost dough. Simpler than the jar
//! but each reads at a glance.

use std::f32::consts::PI;

use sourdough_sim::{
    BakeStage, DoughObservation, Loaf, Mood, Observation, Phase, ScorePattern, Shape, Storage,
};

use super::form::Form;
use super::layer::Layer;
use super::model::{Cam, Light, Model, Params, Spec, WHOLE, draw};
use super::show::{baked, counter_for, fit, light_for};
use super::stage::{Ctx, board, contact_shadow, kitchen, rack, steam};
use crate::canvas::PixelCanvas;
use crate::color::{Lin, clamp01, smoothstep};
use crate::jar::Geom;
use crate::jar::kitchen::paint_fridge;
use crate::noise::{fbm, hash01, noise2};

/// A generic, well-made loaf of the given shape, for doughs whose loaf is
/// not known yet.
pub(crate) fn spec_for(shape: Shape, pattern: ScorePattern, seed: u32) -> Spec {
    let (half_len, half_wid, height) = match shape {
        Shape::Boule => (1.0, 1.0, 0.98),
        Shape::Batard => (1.36, 0.74, 0.92),
    };
    Spec {
        form: Form {
            shape,
            half_len,
            half_wid,
            height,
            a: 2.1,
            b: 2.3,
            curl: 0.0,
        },
        pattern,
        seed,
        flour: 0.6,
        blisters: 0.2,
        blowout: 0.0,
        ear: 0.7,
    }
}

/// The levain jar's observation, so the jar scene can show it.
pub(crate) fn levain_observation(d: &DoughObservation) -> Observation {
    let rise = d.rise.clamp(0.8, 3.0);
    let feed = 0.3;
    Observation {
        phase: if rise > 1.8 {
            Phase::Peak
        } else {
            Phase::Rising
        },
        mood: Mood::Bubbly,
        storage: Storage::Counter,
        fill: (feed * rise).min(0.95),
        feed_level: feed,
        rise,
        high_water: rise,
        dome: d.dome.clamp(-1.0, 1.0),
        activity: clamp01(d.activity),
        bubble_size: clamp01(0.3 + 0.5 * d.activity),
        hooch_depth: 0.0,
        hooch_darkness: 0.0,
        body_colour: d.colour,
        spoilage: 0.0,
        smell: vec![],
        ready_to_bake: rise > 1.8,
    }
}

pub(crate) fn paint(
    c: &mut PixelCanvas,
    layer: &mut Layer,
    m: &Model,
    d: &DoughObservation,
    loaf: Option<&Loaf>,
    ctx: &Ctx,
) {
    match d.stage {
        BakeStage::Autolyse => bowl(c, d, ctx),
        BakeStage::Bulk => tub(c, d, ctx, false),
        BakeStage::Lost => tub(c, d, ctx, true),
        BakeStage::BenchRest => bench(c, layer, m, d, ctx),
        BakeStage::Proof | BakeStage::Retard if d.score_pattern.is_some() => {
            scoring(c, layer, m, d, ctx)
        }
        BakeStage::Proof | BakeStage::Retard => banneton(c, d, ctx),
        _ => cooling(c, layer, m, d, loaf, ctx),
    }
}

fn dough_light(ctx: &Ctx) -> (Lin, f32) {
    ctx.daylight()
}

/// A shaggy mass of flour and water in a mixing bowl.
fn bowl(c: &mut PixelCanvas, d: &DoughObservation, ctx: &Ctx) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    let (light, amb) = dough_light(ctx);
    let cx = w * 0.56;
    let rx = (w * 0.26).min(h * 0.62);
    let ry = rx * 0.28;
    let rim_y = h * 0.5;
    let depth = rx * 0.62;
    let base = rim_y + depth;
    kitchen(
        c,
        ctx,
        (cx, base + ry * 0.3, rx * 0.8),
        (h * 0.74, h * 0.95),
    );
    c.soft_ellipse(
        cx + rx * 0.2,
        base + ry * 0.2,
        rx * 0.9,
        ry * 0.9,
        2.0,
        Lin::BLACK,
        0.4,
    );
    let glaze = Lin::hex(0xe9e4da) * amb;
    let stripe = Lin::hex(0x3d5c8c) * amb;
    let shag = 1.0 - clamp01(d.gluten);
    // back inner wall, then the dough, then the front of the bowl
    c.soft_ellipse(cx, rim_y, rx, ry, 0.8, glaze * 0.62, 1.0);
    let dough = Lin::from_rgb(d.colour) * amb;
    let flour = Lin::hex(0xf2ede2) * amb;
    let top = rim_y - rx * 0.18;
    for y in (top - rx * 0.25) as i32..(rim_y + ry) as i32 {
        for x in (cx - rx) as i32..(cx + rx) as i32 {
            let (xf, yf) = (x as f32 + 0.5, y as f32 + 0.5);
            let u = (xf - cx) / (rx * 0.9);
            let lumps = 0.14 * fbm(xf / rx * 3.0, 0.3, 3, ctx.seed ^ 0xb1) * (0.4 + shag)
                + 0.06 * noise2(xf / rx * 9.0, yf / rx * 9.0, ctx.seed ^ 0xb3) * shag;
            let surf = top + rx * (0.05 + 0.32 * u * u - lumps);
            if u.abs() >= 1.0 || yf < surf {
                continue;
            }
            // inside the bowl's inner ellipse at the rim plane
            let ey = (yf - rim_y) / ry;
            if ey > 0.0 && u * u + ey * ey > 1.0 {
                continue;
            }
            let shade = 0.8 + 0.25 * (1.0 - smoothstep(0.0, rx * 0.2, yf - surf)) - 0.1 * u;
            let dry = smoothstep(
                0.25,
                0.65,
                fbm(xf / rx * 5.0, yf / rx * 5.0, 3, ctx.seed ^ 0xb5),
            ) * shag;
            let wet = smoothstep(
                0.55,
                0.8,
                noise2(xf / rx * 7.0, yf / rx * 4.0, ctx.seed ^ 0xb7),
            ) * (0.3 + 0.7 * clamp01(d.gluten));
            let col = dough.lerp(flour, dry * 0.85) * shade * (light * 0.85 + Lin::gray(0.2))
                + light * (0.08 * wet);
            c.set(x, y, col);
        }
    }
    // the bowl's outside: a half ellipse below the rim, with a blue stripe
    for y in rim_y as i32..(base + 1.0) as i32 {
        for x in (cx - rx - 1.0) as i32..(cx + rx + 1.0) as i32 {
            let (xf, yf) = (x as f32 + 0.5, y as f32 + 0.5);
            let v = (yf - rim_y) / depth;
            let half = rx * (1.0 - 0.38 * v * v);
            let u = (xf - cx) / half;
            if u.abs() > 1.0 || v > 1.0 {
                continue;
            }
            // the front half of the rim ellipse is in front of the dough
            let rim_front = rim_y + ry * (1.0 - u * u).max(0.0).sqrt();
            if yf < rim_front {
                continue;
            }
            let n = (1.0 - u * u).max(0.0).sqrt();
            let mut col = glaze * (0.45 + 0.55 * n) * (1.0 - 0.25 * v);
            let band = ((yf - rim_front) / depth - 0.18).abs() < 0.05;
            if band {
                col = stripe * (0.5 + 0.6 * n);
            }
            col += light * (0.25 * smoothstep(0.85, 1.0, 1.0 - (u + 0.45).abs()) * (1.0 - v));
            c.set(x, y, col);
        }
    }
    // rim highlight
    for x in (cx - rx) as i32..(cx + rx) as i32 {
        let u = (x as f32 + 0.5 - cx) / rx;
        let y = rim_y + ry * (1.0 - u * u).max(0.0).sqrt();
        c.blend(x, y.round() as i32, glaze * 1.15, 0.9);
    }
}

/// A straight-sided clear tub with level marks and a tape line at the
/// starting level. `lost`: an overproofed dough that rose, collapsed and left
/// its residue on the walls.
fn tub(c: &mut PixelCanvas, d: &DoughObservation, ctx: &Ctx, lost: bool) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    let (light, amb) = dough_light(ctx);
    let t = ctx.t;
    let cx = w * 0.56;
    let half = (w * 0.17).min(h * 0.42);
    let bottom = h * 0.86;
    let height = h * 0.72;
    let top = bottom - height;
    let tilt = half * 0.22;
    kitchen(c, ctx, (cx, bottom + tilt * 0.4, half), (h * 0.8, h * 0.96));
    c.soft_ellipse(
        cx + half * 0.3,
        bottom + 1.0,
        half * 1.15,
        tilt * 0.8,
        2.0,
        Lin::BLACK,
        0.45,
    );
    let start = 0.34; // dough level at mix, as a fraction of tub height
    let rise = d.rise.clamp(0.5, 2.8);
    // a lost dough has slumped back to barely above where it started, its
    // middle sagging below the edges where it still clings to the plastic
    let level = if lost { start * 1.3 } else { start * rise };
    let dome = if lost { -1.0 } else { d.dome.clamp(-1.0, 1.0) };
    let sag = if lost { 0.1 } else { 0.06 };
    let raw = Lin::from_rgb(d.colour);
    let body = if lost {
        // grey, wet, spent
        raw.lerp(Lin::gray(raw.luma()), 0.85) * Lin::new(0.7, 0.71, 0.68)
    } else {
        raw
    };
    let surf_y = |u: f32| -> f32 {
        let wob = if lost {
            0.025 * noise2(u * 2.2, 0.3, ctx.seed)
        } else {
            0.01 * noise2(u * 3.0, t * 0.05, ctx.seed)
        };
        bottom - height * (level + dome * sag * (1.0 - u * u) + wob)
    };
    let act = clamp01(d.activity);
    // back wall of the tub
    for y in top as i32..bottom as i32 {
        for x in (cx - half) as i32..(cx + half) as i32 {
            c.mul(x, y, Lin::new(0.9, 0.92, 0.92));
        }
    }
    // where it peaked and fell: a crusted tide line high on the walls, a
    // film of dough below it and drips running back down
    if lost {
        let film = body * Lin::new(0.92, 0.9, 0.86) * amb * (light * 0.6 + Lin::gray(0.3));
        for x in (cx - half) as i32..(cx + half) as i32 {
            let xf = x as f32 + 0.5;
            let u = (xf - cx) / half;
            let hi =
                bottom - height * (start * 2.35 + 0.04 * noise2(xf * 0.25, 1.7, ctx.seed ^ 0xc9));
            let drip = smoothstep(0.1, 0.6, noise2(xf * 0.9, 3.1, ctx.seed ^ 0xcb));
            let run = drip * height * 0.3 * (0.5 + 0.5 * hash01(x, 7, ctx.seed));
            let sy = surf_y(u);
            for y in hi as i32..(sy as i32) {
                let yf = y as f32 + 0.5;
                let below = yf - hi;
                let a = if below < 1.2 {
                    // the dried rim, darker and crusty
                    0.75
                } else if below < run {
                    0.5 + 0.2 * (1.0 - below / run.max(1.0))
                } else {
                    0.1 + 0.24 * smoothstep(0.0, 0.6, fbm(xf * 0.3, yf * 0.15, 2, ctx.seed ^ 0xc5))
                };
                let col = if below < 1.2 { film * 0.72 } else { film };
                c.blend(x, y, col, a);
            }
        }
    }
    // the dough: front face pressed to the plastic, bubbles at the walls
    for y in top as i32..bottom as i32 {
        for x in (cx - half) as i32..(cx + half) as i32 {
            let (xf, yf) = (x as f32 + 0.5, y as f32 + 0.5);
            let u = (xf - cx) / half;
            let sy = surf_y(u);
            if yf < sy - tilt * 0.6 {
                continue;
            }
            // top surface seen slightly from above: a band above the front edge
            let on_top = yf < sy;
            let depth = (yf - sy) / height;
            let mut col = body * amb * (light * 0.75 + Lin::gray(0.25));
            if on_top && lost {
                // a wet, slack skin: burst craters, a grey liquid pooling in
                // the sag, and a sheen from the window
                let crater = noise2(xf * 0.45, yf * 1.1, ctx.seed ^ 0xc1);
                let ring = smoothstep(0.42, 0.5, crater) * (1.0 - smoothstep(0.55, 0.62, crater));
                let pit = smoothstep(0.58, 0.68, crater);
                col = col * (1.0 - 0.3 * pit + 0.12 * ring);
                let pool = (1.0 - u.abs() / 0.7).max(0.0)
                    * smoothstep(0.0, 0.5, (yf - (sy - tilt * 0.6)) / (tilt * 0.6));
                col = col.lerp(Lin::new(0.42, 0.40, 0.33) * amb, 0.55 * pool);
                let sheen = smoothstep(0.55, 0.95, 1.0 - ((u + 0.35) * 2.2).abs());
                col += light * (0.12 * sheen * (1.0 - 0.5 * pit));
            } else if on_top {
                col = col * 1.08;
                let pock = smoothstep(0.55, 0.8, noise2(xf * 0.6, yf * 1.4, ctx.seed ^ 0xc1)) * act;
                col = col * (1.0 - 0.25 * pock);
            } else if lost {
                // collapsed: smeared, flattened voids against the plastic and
                // a soupy, darker band just under the surface
                let smear = noise2(xf * 0.22, yf * 0.9, ctx.seed ^ 0xcd);
                let void = smoothstep(0.35, 0.5, smear);
                let wet = 1.0 - smoothstep(0.0, 0.12, depth);
                col = col * (1.0 - 0.3 * depth) * (0.9 + 0.1 * (1.0 - u.abs()));
                col = col * (1.0 - 0.32 * void) * (1.0 - 0.18 * wet);
            } else {
                col = col * (1.0 - 0.25 * depth) * (0.92 + 0.08 * (1.0 - u.abs()));
                col = col * (1.0 + 0.04 * noise2(xf * 0.4, yf * 0.4, ctx.seed ^ 0xc3));
            }
            c.set(x, y, col);
        }
    }
    // gas bubbles against the walls, more and larger as it ferments
    let n = (4.0 + 40.0 * act) as i32;
    for i in 0..n {
        let hh = |k: i32| hash01(i, k, ctx.seed ^ 0xc7);
        let u = hh(1) * 2.0 - 1.0;
        let edge_bias = u.signum() * u.abs().powf(0.6);
        let bx = cx + edge_bias * half * 0.95;
        let surf = surf_y(edge_bias);
        let v = hh(2).powf(0.7);
        let by = surf + (bottom - surf) * v + (t * 0.3 + i as f32).sin() * 0.3;
        let r = (0.5 + 2.2 * hh(3) * act * (1.0 - 0.6 * v)) * (h / 60.0);
        if by - r < surf + 1.0 {
            continue;
        }
        c.soft_ellipse(bx, by, r, r, 0.6, body * amb * 0.62, 0.85);
        c.soft_ellipse(
            bx - r * 0.3,
            by - r * 0.35,
            r * 0.35,
            r * 0.3,
            0.5,
            Lin::WHITE * amb,
            0.35,
        );
    }
    // plastic: edges, a sheen, marks and tape
    let plastic_edge = Lin::new(0.85, 0.9, 0.92) * amb;
    for y in top as i32..bottom as i32 {
        for x in [(cx - half) as i32, (cx + half) as i32 - 1] {
            c.blend(x, y, plastic_edge, 0.7);
        }
        c.blend((cx - half * 0.7) as i32, y, Lin::WHITE * amb, 0.12);
    }
    for x in (cx - half) as i32..(cx + half) as i32 {
        c.blend(x, top as i32, plastic_edge, 0.8);
        c.blend(x, bottom as i32, plastic_edge * 0.7, 0.8);
    }
    // level marks on the right: 1x, 1.5x, 2x the starting level
    for (k, mult) in [1.0f32, 1.5, 2.0].iter().enumerate() {
        let y = (bottom - height * start * mult).round() as i32;
        let len = if k == 1 { half * 0.18 } else { half * 0.32 };
        for x in ((cx + half - len) as i32)..((cx + half) as i32) {
            c.blend(x, y, Lin::new(0.95, 0.95, 0.95) * amb, 0.8);
        }
    }
    // blue tape at the starting level, ticked once per fold
    let ty = (bottom - height * start).round();
    let tape = Lin::hex(0x3f7fc4) * amb;
    let tw = half * 0.55;
    let tx0 = cx - half * 0.9;
    for y in (ty - 1.0) as i32..=(ty + 1.0) as i32 {
        for x in tx0 as i32..(tx0 + tw) as i32 {
            c.set(x, y, tape * (0.9 + 0.1 * (y - ty as i32) as f32));
        }
    }
    for f in 0..d.folds_done.min(6) {
        let x = (tx0 + 2.0 + f as f32 * (tw / 7.0).max(2.0)) as i32;
        c.set(x, ty as i32 - 1, Lin::hex(0x10141c));
        c.set(x, ty as i32, Lin::hex(0x10141c));
    }
}

/// A shaped round resting on a floured bench.
fn bench(c: &mut PixelCanvas, layer: &mut Layer, m: &Model, d: &DoughObservation, ctx: &Ctx) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    let form = &m.spec.form;
    let relax = clamp01(d.stage_hours / 0.5);
    let hgt = form.height * (0.5 - 0.08 * relax) * (0.8 + 0.2 * clamp01(d.gluten));
    let cam = fit(
        form,
        form.height * 0.55,
        (w * 0.28, h * 0.25, w * 0.82, h * 0.8),
        0.32,
        0.0,
    );
    let reach = form.reach();
    let counter = counter_for(&cam, reach * 1.2, 0.08, h);
    kitchen(
        c,
        ctx,
        (cam.cx, counter.1, reach * cam.scale * 0.5),
        counter,
    );
    board(c, &cam, reach * 1.45, reach * 1.2, 0.08, ctx);
    // a scatter of bench flour
    for i in 0..60 {
        let hh = |k: i32| hash01(i, k, ctx.seed ^ 0xd1);
        let (x, y) = cam.project(
            (hh(1) - 0.5) * reach * 2.6,
            (hh(2) - 0.5) * reach * 2.0,
            0.0,
        );
        c.blend(x as i32, y as i32, Lin::hex(0xf0ece2), 0.35 + 0.3 * hh(3));
    }
    contact_shadow(c, &cam, form.half_len, form.half_wid);
    let p = Params {
        height: hgt,
        open: 0.0,
        crust: 0.0,
        dough: 1.0,
        dough_col: Lin::from_rgb(d.colour),
        flour_k: 0.12,
    };
    let fr = m.frame(&p, &light_for(ctx), cam.view(), 0.0);
    layer.clear();
    draw(layer, m, &fr, &cam, WHOLE, false);
    layer.composite(c);
}

/// The shaped dough proofing in a cane banneton; in the fridge, under a
/// shower cap, when retarding.
fn banneton(c: &mut PixelCanvas, d: &DoughObservation, ctx: &Ctx) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    let retard = d.stage == BakeStage::Retard;
    let shape = d.shape.unwrap_or(Shape::Boule);
    let cx = w * 0.55;
    let rx = match shape {
        Shape::Boule => (w * 0.2).min(h * 0.5),
        Shape::Batard => (w * 0.28).min(h * 0.7),
    };
    let ry = match shape {
        Shape::Boule => rx * 0.42,
        Shape::Batard => rx * 0.26,
    };
    let rim_y = h * 0.46;
    let depth = h * 0.3;
    let base = rim_y + depth;
    let (light, amb) = if retard {
        let mut g = Geom::new(c.width(), c.height(), false);
        g.cx = cx;
        g.r_out = rx * 0.9;
        g.r_in = rx * 0.85;
        g.base_y = base;
        g.counter_y = (base - h * 0.06).min(h * 0.8);
        g.counter_front = (base + h * 0.08).min(h - 2.0);
        paint_fridge(c, &g, ctx.seed);
        (Lin::new(0.85, 0.95, 1.05), 0.95)
    } else {
        kitchen(c, ctx, (cx, base, rx * 0.8), (h * 0.78, h * 0.95));
        dough_light(ctx)
    };
    c.soft_ellipse(
        cx + rx * 0.25,
        base,
        rx * 1.0,
        ry * 0.8,
        2.0,
        Lin::BLACK,
        0.35,
    );
    let cane = Lin::hex(0xb08a58) * amb;
    let cane_dark = Lin::hex(0x6e5233) * amb;
    // inside back wall
    c.soft_ellipse(cx, rim_y, rx, ry, 0.8, cane_dark * 0.8, 1.0);
    // the dough's surface inside, rising towards the rim
    let rise = clamp01((d.rise - 1.0) / 0.6);
    let level = rim_y + ry * (0.55 - 0.5 * rise);
    let dough = Lin::from_rgb(d.colour) * amb;
    let flour = Lin::hex(0xf4f0e6) * amb;
    for y in (level - ry) as i32..(rim_y + ry) as i32 {
        for x in (cx - rx) as i32..(cx + rx) as i32 {
            let (xf, yf) = (x as f32 + 0.5, y as f32 + 0.5);
            let u = (xf - cx) / (rx * 0.92);
            let v = (yf - level) / (ry * 0.92);
            let r2 = u * u + v * v;
            if r2 >= 1.0 {
                continue;
            }
            // inside the rim
            let ru = (xf - cx) / rx;
            let rv = (yf - rim_y) / ry;
            if ru * ru + rv * rv >= 1.0 && yf > rim_y {
                continue;
            }
            let dome = (1.0 - r2).sqrt();
            let shade = 0.7 + 0.35 * dome - 0.12 * u;
            let dust = 0.25 + 0.2 * noise2(xf * 0.5, yf * 0.8, ctx.seed ^ 0xd3);
            let col = dough.lerp(flour, dust) * shade * (light * 0.8 + Lin::gray(0.22));
            // a soft seam line down the middle
            let seam = 1.0 - 0.15 * (1.0 - smoothstep(0.0, 0.05, u.abs())) * dome;
            c.set(x, y, col * seam);
        }
    }
    // outer wall: a tapering cone of cane coils
    for y in rim_y as i32..(base + 1.0) as i32 {
        let v = (y as f32 + 0.5 - rim_y) / depth;
        let half = rx * (1.0 - 0.18 * v);
        for x in (cx - half) as i32..(cx + half) as i32 + 1 {
            let xf = x as f32 + 0.5;
            let u = (xf - cx) / half;
            if u.abs() > 1.0 {
                continue;
            }
            let rim_front = rim_y + ry * (1.0 - u * u).max(0.0).sqrt();
            if (y as f32 + 0.5) < rim_front {
                continue;
            }
            let curve = ry * (1.0 - u * u).max(0.0).sqrt() * (1.0 - 0.18 * v);
            let coil = ((y as f32 + 0.5 - curve) / (h / 26.0).max(1.2) * PI).sin();
            let n = (1.0 - u * u).max(0.0).sqrt();
            let col = cane.lerp(cane_dark, 0.5 - 0.5 * coil) * (0.55 + 0.5 * n) * (1.0 - 0.2 * v)
                + light * (0.1 * smoothstep(0.8, 1.0, 1.0 - (u + 0.5).abs()));
            c.set(x, y, col);
        }
    }
    for x in (cx - rx) as i32..(cx + rx) as i32 {
        let u = (x as f32 + 0.5 - cx) / rx;
        let y = rim_y + ry * (1.0 - u * u).max(0.0).sqrt();
        c.blend(x, y.round() as i32, cane * 1.2, 0.9);
    }
    if retard {
        // a clear shower cap over the basket, beaded with condensation
        let cap = Lin::new(0.9, 0.95, 1.0);
        c.soft_ellipse(cx, rim_y - ry * 0.2, rx * 1.05, ry * 1.6, 1.5, cap, 0.12);
        for i in 0..24 {
            let hh = |k: i32| hash01(i, k, ctx.seed ^ 0xd7);
            let a = hh(1) * PI;
            let (x, y) = (
                cx - a.cos() * rx * 0.95 * hh(2).sqrt(),
                rim_y - a.sin() * ry * 1.4 * hh(3),
            );
            c.blend(x as i32, y as i32, Lin::WHITE, 0.4);
        }
        // the cold: a bluish wash
        for p in c.pixels_mut() {
            *p = *p * Lin::new(0.93, 0.98, 1.06);
        }
    }
}

/// The proofed dough turned out on parchment, seen from above, scored.
fn scoring(c: &mut PixelCanvas, layer: &mut Layer, m: &Model, d: &DoughObservation, ctx: &Ctx) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    let (light, amb) = dough_light(ctx);
    let form = &m.spec.form;
    // a peel, parchment on it, all from directly above
    let wood = Lin::hex(0x9c7146) * amb;
    for y in 0..c.height() {
        for x in 0..c.width() {
            let (xf, yf) = (x as f32, y as f32);
            let g = fbm(xf / h * 1.2, yf / h * 14.0, 3, ctx.seed ^ 0xe5);
            let col = if ctx.flat256() {
                wood
            } else {
                wood * (1.0 + 0.12 * g)
            };
            c.set(x as i32, y as i32, col);
        }
    }
    let elev = PI * 0.5;
    let rect = (w * 0.2, h * 0.08, w * 0.8, h * 0.92);
    let cam = fit(form, form.height * 0.5, rect, elev, 0.0);
    let reach = form.reach();
    let (px0, py0) = cam.project(-reach * 1.25, reach * 1.25, 0.0);
    let (px1, py1) = cam.project(reach * 1.25, -reach * 1.25, 0.0);
    let paper = Lin::hex(0xe8dcc0) * amb;
    for y in py0 as i32..py1 as i32 {
        for x in px0 as i32..px1 as i32 {
            let crease =
                1.0 - 0.05 * (1.0 - smoothstep(0.0, 1.5, (x as f32 - (px0 + px1) * 0.5).abs()));
            let n = 1.0 + 0.03 * noise2(x as f32 * 0.2, y as f32 * 0.2, ctx.seed ^ 0xe7);
            c.set(x, y, paper * crease * n);
        }
    }
    // the lame resting beside it
    let lx = (px1 + w * 0.06).min(w - 3.0);
    for y in (h * 0.25) as i32..(h * 0.75) as i32 {
        c.set(lx as i32, y, Lin::hex(0x3a2a1c) * amb);
        c.set(lx as i32 + 1, y, Lin::hex(0x55402a) * amb);
    }
    for y in (h * 0.2) as i32..(h * 0.26) as i32 {
        for x in (lx - 1.0) as i32..(lx + 3.0) as i32 {
            c.set(x, y, Lin::new(0.75, 0.77, 0.8) * amb + light * 0.1);
        }
    }
    contact_shadow(c, &cam, form.half_len * 0.95, form.half_wid * 0.95);
    let p = Params {
        height: form.height * 0.5,
        open: 0.32,
        crust: 0.0,
        dough: 1.0,
        dough_col: Lin::from_rgb(d.colour),
        flour_k: 1.5,
    };
    let fr = m.frame(&p, &Light::window(light, amb), cam.view(), 0.0);
    layer.clear();
    draw(layer, m, &fr, &cam, WHOLE, false);
    layer.composite(c);
}

/// The baked loaf cooling on a wire rack, steaming.
fn cooling(
    c: &mut PixelCanvas,
    layer: &mut Layer,
    m: &Model,
    d: &DoughObservation,
    loaf: Option<&Loaf>,
    ctx: &Ctx,
) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    let form = &m.spec.form;
    let elev = 0.26;
    let cam = fit(
        form,
        form.height,
        (w * 0.25, h * 0.2, w * 0.83, h * 0.76),
        elev,
        0.0,
    );
    let reach = form.reach();
    let legs = 0.12;
    let counter = counter_for(&cam, reach * 1.1, legs, h);
    kitchen(
        c,
        ctx,
        (cam.cx, counter.1, reach * cam.scale * 0.5),
        counter,
    );
    let (_, amb) = ctx.daylight();
    contact_shadow(
        c,
        &Cam {
            gy: cam.gy + legs * cam.scale,
            ..cam
        },
        form.half_len,
        form.half_wid,
    );
    rack(c, &cam, reach * 1.3, reach * 1.05, legs, amb);
    let mut p = match loaf {
        Some(l) => baked(l, form),
        None => Params {
            height: form.height,
            open: 1.0,
            crust: 0.65,
            dough: 0.0,
            dough_col: Lin::from_rgb(d.colour),
            flour_k: 1.0,
        },
    };
    if d.crust_colour > 0.0 {
        p.crust = clamp01(d.crust_colour);
    }
    let fr = m.frame(&p, &light_for(ctx), cam.view(), 0.0);
    layer.clear();
    draw(layer, m, &fr, &cam, WHOLE, false);
    layer.composite(c);
    let (tx, ty) = cam.project(0.0, 0.0, form.height);
    steam(
        c,
        tx - form.half_len * cam.scale * 0.7,
        tx + form.half_len * cam.scale * 0.7,
        ty + 1.0,
        h * 0.4,
        clamp01(d.steam),
        ctx.t,
        ctx.seed,
    );
}
