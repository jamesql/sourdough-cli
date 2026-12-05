//! The slice reveal, as a function of `t` in 0..1: the whole loaf on its
//! board; a bread knife saws down through the middle (the cut runs parallel
//! to the screen, so the front half hides the blade as it goes in); the
//! knife lifts away; the front half slides aside and the back half slides
//! the other way, its crumb facing the viewer.

use sourdough_sim::Loaf;

use super::crumb::Crumb;
use super::crumb::draw_face;
use super::layer::{Layer, SS};
use super::model::{Cam, Model, draw};
use super::show::{baked, counter_for, face_light, fit, light_for};
use super::stage::{Ctx, board, contact_shadow, kitchen};
use crate::canvas::PixelCanvas;
use crate::color::{Lin, clamp01, smoothstep};
use crate::noise::hash01;

/// Story beats, as fractions of the reveal.
const KNIFE_IN: f32 = 0.10;
const KNIFE_DOWN: f32 = 0.46;
const KNIFE_OUT: f32 = 0.56;
const PART_END: f32 = 0.84;

fn ease(x: f32) -> f32 {
    let x = clamp01(x);
    x * x * (3.0 - 2.0 * x)
}

pub(crate) fn slice(
    c: &mut PixelCanvas,
    layer: &mut Layer,
    m: &Model,
    crumb: &Crumb,
    loaf: &Loaf,
    t: f32,
    ctx: &Ctx,
) {
    let t = clamp01(t);
    let (w, h) = (c.width() as f32, c.height() as f32);
    let form = &m.spec.form;
    let elev = 0.22;
    let l = form.half_len;
    // framing: whole loaf at first, pulling back to fit both halves
    let whole = fit(
        form,
        form.height,
        (w * 0.22, h * 0.12, w * 0.78, h * 0.8),
        elev,
        0.0,
    );
    let gap = 0.12 * l;
    let wide = super::form::Form {
        half_len: l * 2.0 + gap,
        ..form.clone()
    };
    let parted = fit(
        &wide,
        form.height,
        (w * 0.04, h * 0.14, w * 0.96, h * 0.8),
        elev,
        0.0,
    );
    let part = ease((t - KNIFE_OUT) / (PART_END - KNIFE_OUT));
    let cam = Cam {
        cx: whole.cx + (parted.cx - whole.cx) * part,
        gy: whole.gy + (parted.gy - whole.gy) * part,
        scale: whole.scale + (parted.scale - whole.scale) * part,
        ..whole
    };
    let shift = (l + gap * 0.5) * part;
    let back = Cam {
        cx: cam.cx + shift * cam.scale,
        ..cam
    };
    let front = Cam {
        cx: cam.cx - shift * cam.scale,
        ..cam
    };
    // the front half also slides a touch towards the viewer as it is moved
    let front = Cam {
        gy: front.gy + part * form.half_wid * 0.25 * cam.scale * elev.sin(),
        ..front
    };

    let reach = form.reach();
    let (bw, bd, thick) = (reach * 1.3 + shift, reach * 1.1, 0.11);
    let counter = counter_for(&cam, bd, thick, h);
    kitchen(
        c,
        ctx,
        (cam.cx, counter.1, reach * cam.scale * 0.55),
        counter,
    );
    board(c, &cam, bw, bd, thick, ctx);
    if part > 0.0 {
        contact_shadow(c, &back, form.half_len, form.half_wid * 0.5);
        contact_shadow(c, &front, form.half_len, form.half_wid * 0.5);
    } else {
        contact_shadow(c, &cam, form.half_len, form.half_wid);
    }

    let p = baked(loaf, form);
    let light = light_for(ctx);
    layer.clear();
    // back half, with its face
    let fr = m.frame(&p, &light, cam.view(), 0.0);
    draw(layer, m, &fr, &back, (0.0, 9.0), false);
    if t >= KNIFE_DOWN {
        draw_face(layer, crumb, &back, false, &face_light(ctx));
    }
    // the knife, in the cut plane
    if (KNIFE_IN..KNIFE_OUT + 0.06).contains(&t) {
        knife(layer, &back, form.height, t, ctx);
    }
    // the front half covers the blade where it is inside the loaf
    draw(layer, m, &fr, &front, (-9.0, 0.0), false);
    layer.composite(c);
    if (KNIFE_IN..KNIFE_DOWN + 0.05).contains(&t) {
        crumbs(c, &cam, form.height, t, ctx, p.crust);
    }
}

/// A serrated bread knife lying in the cut plane, sawing as it descends.
fn knife(layer: &mut Layer, cam: &Cam, top: f32, t: f32, ctx: &Ctx) {
    let ss = SS as f32;
    let ce = cam.elev.cos();
    let (light, amb) = ctx.daylight();
    // cutting edge height and saw offset
    let (edge, saw, fade) = if t < KNIFE_DOWN {
        let k = (t - KNIFE_IN) / (KNIFE_DOWN - KNIFE_IN);
        let e = top * 1.35 * (1.0 - ease(k * 1.05));
        (
            e.max(0.0),
            0.28 * (k * 7.0 * std::f32::consts::TAU).sin(),
            1.0,
        )
    } else {
        let k = (t - KNIFE_DOWN) / (KNIFE_OUT + 0.06 - KNIFE_DOWN);
        (
            top * 1.8 * ease(k),
            0.6 * ease(k),
            1.0 - smoothstep(0.6, 1.0, k),
        )
    };
    let (x0, x1, hx1) = (-1.75 + saw, 1.05 + saw, 1.85 + saw);
    let blade_h = 0.2;
    let steel = Lin::new(0.62, 0.64, 0.68) * amb;
    let handle = Lin::hex(0x3b2416) * amb;
    let (sx0, _) = cam.project(x0 - 0.05, 0.0, 0.0);
    let (sx1, _) = cam.project(hx1 + 0.05, 0.0, 0.0);
    let (_, sy0) = cam.project(0.0, 0.0, edge + blade_h * 1.6);
    let (_, sy1) = cam.project(0.0, 0.0, edge - 0.05);
    for j in ((sy0 * ss) as i32).max(0)..((sy1 * ss) as i32).min(layer.h as i32) {
        for i in ((sx0 * ss) as i32).max(0)..((sx1 * ss) as i32).min(layer.w as i32) {
            let x = ((i as f32 + 0.5) / ss - cam.cx) / cam.scale;
            let z = (cam.gy - (j as f32 + 0.5) / ss) / (cam.scale * ce);
            let dz = z - edge;
            if x >= x0 && x <= x1 {
                // the tip tapers; the spine runs straight
                let tip = smoothstep(x0, x0 + 0.5, x);
                let hgt = blade_h * (0.35 + 0.65 * tip);
                if dz >= 0.0 && dz <= hgt {
                    let v = dz / hgt;
                    let shine = smoothstep(0.55, 0.75, v) * (1.0 - smoothstep(0.75, 0.95, v));
                    let serr = if dz < 0.025 && ((x * 40.0).fract() < 0.5) {
                        0.8
                    } else {
                        1.0
                    };
                    let col = (steel * (0.8 + 0.3 * v) + light * (0.35 * shine)) * serr;
                    layer.blend(i, j, col, fade);
                }
            } else if x > x1 && x <= hx1 {
                let hh = 0.26;
                let mid = blade_h * 0.5;
                if (dz - mid).abs() <= hh * 0.5 {
                    let v = (dz - mid) / (hh * 0.5);
                    let col = handle * (1.0 - 0.35 * v.abs()) + light * (0.05 * (1.0 - v.abs()));
                    layer.blend(i, j, col, fade);
                }
            }
        }
    }
}

/// A few crumbs of crust flicked off by the saw, falling.
fn crumbs(c: &mut PixelCanvas, cam: &Cam, top: f32, t: f32, ctx: &Ctx, crust: f32) {
    let col = super::model::crust_gradient().at(crust) * ctx.daylight().1;
    for i in 0..14 {
        let hh = |k: i32| hash01(i, k, ctx.seed ^ 0xf1);
        let born = KNIFE_IN + 0.04 + hh(1) * (KNIFE_DOWN - KNIFE_IN - 0.06);
        let age = (t - born) * 6.0;
        if !(0.0..1.2).contains(&age) {
            continue;
        }
        let x = (hh(2) - 0.5) * 0.9 + (hh(3) - 0.5) * age * 0.8;
        let z = top * 0.95 + age * 0.25 - age * age * 1.6;
        if z < 0.0 {
            continue;
        }
        let (sx, sy) = cam.project(x, -0.3, z);
        c.blend(sx as i32, sy as i32, col, 0.9);
    }
}
