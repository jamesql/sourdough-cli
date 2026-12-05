//! Views of a finished loaf: exterior, crumb, the breadbox turntable and the
//! card art.

use sourdough_sim::Loaf;

use super::crumb::{Crumb, FaceLight, draw_face};
use super::form::Form;
use super::layer::Layer;
use super::model::{Cam, Light, Model, Params, WHOLE, draw};
use super::stage::{Ctx, board, contact_shadow, kitchen};
use crate::canvas::PixelCanvas;
use crate::color::{Gradient, Lin, clamp01, smoothstep};
use crate::noise::{fbm, noise2};

/// Which way round the exterior is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ExteriorAngle {
    /// From the side, looking slightly down.
    #[default]
    Side,
    /// Turned and seen from higher up, showing the score.
    ThreeQuarter,
}

/// Look of a fully baked loaf.
pub(crate) fn baked(loaf: &Loaf, form: &Form) -> Params {
    Params {
        height: form.height,
        open: 1.0,
        crust: clamp01(loaf.attrs.crust_colour),
        dough: 0.0,
        dough_col: Lin::from_rgb(loaf.attrs.crumb_colour),
        flour_k: 1.0,
    }
}

/// Fit a loaf of `form` (at peak height `height`) into a canvas rectangle.
pub(crate) fn fit(
    form: &Form,
    height: f32,
    rect: (f32, f32, f32, f32),
    elev: f32,
    rot: f32,
) -> Cam {
    let (se, ce) = elev.sin_cos();
    let (rs, rc) = rot.sin_cos();
    // projected half extents of the footprint ellipse
    let hx = ((form.half_len * rc).powi(2) + (form.half_wid * rs).powi(2)).sqrt();
    let hy = ((form.half_len * rs).powi(2) + (form.half_wid * rc).powi(2)).sqrt();
    let (x0, y0, x1, y1) = rect;
    let vert = height * ce + 2.0 * hy * se;
    let scale = ((x1 - x0) / (2.0 * hx))
        .min((y1 - y0) / vert.max(0.1))
        .max(0.5);
    Cam {
        cx: (x0 + x1) * 0.5,
        gy: y1 - scale * hy * se,
        scale,
        elev,
        rot,
    }
}

/// Counter band for a board under `cam`.
pub(crate) fn counter_for(cam: &Cam, hd: f32, thick: f32, h: f32) -> (f32, f32) {
    let (se, ce) = cam.elev.sin_cos();
    let back = cam.gy - cam.scale * hd * se;
    let front = cam.gy + cam.scale * (hd * se + thick * ce);
    let back = back.min(h * 0.86);
    (
        back - (h * 0.04).max(1.5),
        (front + (h * 0.03).max(1.5)).min(h - 1.0),
    )
}

pub(crate) fn light_for(ctx: &Ctx) -> Light {
    let (col, amb) = ctx.daylight();
    Light::window(col, amb)
}

pub(crate) fn face_light(ctx: &Ctx) -> FaceLight {
    let (col, amb) = ctx.daylight();
    FaceLight {
        light: col * 0.78,
        amb: Lin::new(0.24, 0.23, 0.22) * amb,
    }
}

/// The loaf on a board in the kitchen.
pub(crate) fn exterior(
    c: &mut PixelCanvas,
    layer: &mut Layer,
    model: &Model,
    loaf: &Loaf,
    angle: ExteriorAngle,
    ctx: &Ctx,
) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    let form = &model.spec.form;
    let (elev, rot) = match angle {
        ExteriorAngle::Side => (0.36, 0.0),
        ExteriorAngle::ThreeQuarter => (0.62, -0.55),
    };
    let rect = (w * 0.24, h * 0.14, w * 0.84, h * 0.80);
    let cam = fit(form, form.height, rect, elev, rot);
    let reach = form.reach();
    let (bw, bd) = (reach * 1.3, reach * 1.08);
    let thick = 0.11;
    let counter = counter_for(&cam, bd, thick, h);
    kitchen(
        c,
        ctx,
        (cam.cx, counter.1, reach * cam.scale * 0.55),
        counter,
    );
    board(c, &cam, bw, bd, thick, ctx);
    contact_shadow(c, &cam, form.half_len, form.half_wid);
    let p = baked(loaf, form);
    let fr = model.frame(&p, &light_for(ctx), cam.view(), rot);
    layer.clear();
    draw(layer, model, &fr, &cam, WHOLE, false);
    layer.composite(c);
}

/// The back half of the loaf, cut face towards the viewer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn half_with_face(
    layer: &mut Layer,
    model: &Model,
    crumb: &Crumb,
    p: &Params,
    cam: &Cam,
    mirror: bool,
    ctx: &Ctx,
) {
    let fr = model.frame(p, &light_for(ctx), cam.view(), cam.rot);
    draw(layer, model, &fr, cam, (0.0, 9.0), mirror);
    draw_face(layer, crumb, cam, mirror, &face_light(ctx));
}

/// The crumb shot: half a loaf on the board, cut face forward.
pub(crate) fn crumb_view(
    c: &mut PixelCanvas,
    layer: &mut Layer,
    model: &Model,
    crumb: &Crumb,
    loaf: &Loaf,
    ctx: &Ctx,
) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    let form = &model.spec.form;
    let elev = 0.2;
    let mut cam = fit(
        form,
        form.height,
        (w * 0.08, h * 0.08, w * 0.92, h * 0.84),
        elev,
        0.0,
    );
    // only the back half stands on the board: shift it forward to sit centred
    let se = elev.sin();
    cam.gy += cam.scale * form.half_wid * se * 0.5;
    let reach = form.reach();
    let (bw, bd) = (reach * 1.25, form.half_wid * 0.75);
    let thick = 0.11;
    let mut bcam = cam;
    bcam.gy -= cam.scale * form.half_wid * 0.5 * se;
    let counter = counter_for(&bcam, bd, thick, h);
    kitchen(
        c,
        ctx,
        (cam.cx, counter.1, reach * cam.scale * 0.5),
        counter,
    );
    board(c, &bcam, bw, bd, thick, ctx);
    contact_shadow(c, &bcam, form.half_len, form.half_wid * 0.5);
    let p = baked(loaf, form);
    layer.clear();
    half_with_face(layer, model, crumb, &p, &cam, false, ctx);
    layer.composite(c);
}

/// The breadbox turntable: the loaf turning on a round board.
pub(crate) fn rotating(
    c: &mut PixelCanvas,
    layer: &mut Layer,
    model: &Model,
    loaf: &Loaf,
    angle: f32,
    ctx: &Ctx,
) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    let form = &model.spec.form;
    let elev = 0.42;
    let reach = form.reach();
    // fit on the reach so the scale holds steady as it turns
    let round = Form {
        half_len: reach,
        half_wid: reach,
        ..form.clone()
    };
    let cam = fit(
        &round,
        form.height,
        (w * 0.2, h * 0.12, w * 0.84, h * 0.8),
        elev,
        0.0,
    );
    let cam = Cam { rot: angle, ..cam };
    let rb = reach * 1.18;
    let thick = 0.1;
    let counter = counter_for(&cam, rb, thick, h);
    kitchen(
        c,
        ctx,
        (cam.cx, counter.1, reach * cam.scale * 0.5),
        counter,
    );
    round_board(c, &cam, rb, thick, ctx);
    let (se, _) = elev.sin_cos();
    let (x, y) = cam.project(0.1, 0.0, 0.0);
    c.soft_ellipse(
        x,
        y,
        reach * cam.scale * 1.0,
        reach * cam.scale * se * 1.0,
        cam.scale * 0.15,
        Lin::BLACK,
        0.5,
    );
    let p = baked(loaf, form);
    let fr = model.frame(&p, &light_for(ctx), cam.view(), angle);
    layer.clear();
    draw(layer, model, &fr, &cam, WHOLE, false);
    layer.composite(c);
}

/// A round wooden board whose grain turns with the camera's rotation.
fn round_board(c: &mut PixelCanvas, cam: &Cam, r: f32, thick: f32, ctx: &Ctx) {
    let (_, amb) = ctx.daylight();
    let (se, ce) = cam.elev.sin_cos();
    let wood = Lin::hex(0xa77a4c) * amb;
    let edge = Lin::hex(0x6a4529) * amb;
    let (w, h) = (c.width() as i32, c.height() as i32);
    let ry = r * se * cam.scale;
    let rx = r * cam.scale;
    let tk = thick * ce * cam.scale;
    let (rs, rc) = cam.rot.sin_cos();
    for py in ((cam.gy - ry - 1.0) as i32).max(0)..((cam.gy + ry + tk + 2.0) as i32).min(h) {
        for px in ((cam.cx - rx - 1.0) as i32).max(0)..((cam.cx + rx + 2.0) as i32).min(w) {
            let dx = (px as f32 + 0.5 - cam.cx) / rx;
            let dy = (py as f32 + 0.5 - cam.gy) / ry.max(0.5);
            let d = (dx * dx + dy * dy).sqrt();
            let aa = 1.0 / rx.max(1.0);
            if d < 1.0 + aa {
                let k = smoothstep(1.0 + aa, 1.0 - aa, d);
                let (x, y) = (dx * r, -dy * r);
                let (gx, gy) = (x * rc + y * rs, -x * rs + y * rc);
                let grain = fbm(gx * 1.3, gy * 14.0, 3, ctx.seed ^ 0x91);
                let ring = noise2(gx * 0.6, gy * 36.0, ctx.seed ^ 0x93);
                let col = wood * (1.0 + 0.10 * grain + 0.05 * ring - 0.08 * dx);
                c.blend(px, py, if ctx.flat256() { wood } else { col }, k);
            } else {
                // the rim below the top ellipse
                let dyb = (py as f32 + 0.5 - cam.gy - tk) / ry.max(0.5);
                if dx.abs() < 1.0 && dy > 0.0 && dx * dx + dyb * dyb < 1.0 {
                    let shade = 0.65 + 0.2 * (1.0 - dx.abs());
                    c.set(px, py, edge * shade);
                }
            }
        }
    }
}

/// Card art: the exterior on the left, the crumb on the right, on a plain
/// dark backdrop so the exporter can set text beside it.
pub(crate) fn card(
    c: &mut PixelCanvas,
    layer: &mut Layer,
    model: &Model,
    crumb: &Crumb,
    loaf: &Loaf,
    ctx: &Ctx,
) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    let bg = Gradient::new(&[
        (0.0, Lin::hex(0x2a2622)),
        (0.7, Lin::hex(0x1c1916)),
        (1.0, Lin::hex(0x141210)),
    ]);
    for y in 0..c.height() {
        let col = bg.at(y as f32 / h.max(1.0));
        for x in 0..c.width() {
            let n = 1.0 + 0.03 * noise2(x as f32 * 0.3, y as f32 * 0.3, ctx.seed);
            c.set(x as i32, y as i32, col * n);
        }
    }
    let form = &model.spec.form;
    let p = baked(loaf, form);
    let light = light_for(ctx);
    layer.clear();
    // exterior, left
    let mut cam_l = fit(
        form,
        form.height,
        (w * 0.03, h * 0.18, w * 0.44, h * 0.86),
        0.24,
        0.0,
    );
    // crumb, right: the star of the card, drawn larger than the exterior
    let mut cam_r = fit(
        form,
        form.height,
        (w * 0.47, h * 0.06, w * 0.98, h * 0.86),
        0.2,
        0.0,
    );
    cam_r.scale = cam_r.scale.min(cam_l.scale * 1.3);
    // stand both on one line, the pair centred in the frame
    let top = cam_l.gy - cam_r.scale * form.height * 0.2f32.cos() * 1.04;
    let bot = cam_l.gy + cam_l.scale * form.half_wid * 0.24f32.sin();
    let shift = (h * 0.53 - (top + bot) * 0.5).min(0.0);
    cam_l.gy += shift;
    cam_r.gy = cam_l.gy;
    contact_shadow(c, &cam_l, form.half_len, form.half_wid);
    let fr = model.frame(&p, &light, cam_l.view(), 0.0);
    draw(layer, model, &fr, &cam_l, WHOLE, false);
    contact_shadow(c, &cam_r, form.half_len, form.half_wid * 0.5);
    half_with_face(layer, model, crumb, &p, &cam_r, false, ctx);
    layer.composite(c);
}
