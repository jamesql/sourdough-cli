//! The room around the jar: a modest kitchen with window light, or the inside
//! of a fridge.

use super::{Geom, SceneEnv};
use crate::canvas::PixelCanvas;
use crate::color::{Gradient, Lin, smoothstep};
use crate::noise::{fbm, noise2};

/// Sky and light colours for a time of day.
pub(crate) struct Daylight {
    pub sky_top: Lin,
    pub sky_bottom: Lin,
    pub light: Lin,
    /// Overall room brightness multiplier.
    pub ambient: f32,
}

pub(crate) fn daylight(hour: f32) -> Daylight {
    let h = hour.rem_euclid(24.0);
    // key frames: night, dawn, day, dusk
    let night = (
        Lin::hex(0x0b1430),
        Lin::hex(0x22304f),
        Lin::new(0.35, 0.45, 0.8) * 0.35,
        0.55,
    );
    let dawn = (
        Lin::hex(0x47598a),
        Lin::hex(0xf2b27a),
        Lin::new(1.0, 0.72, 0.48) * 0.9,
        0.85,
    );
    let day = (
        Lin::hex(0x5d9fd8),
        Lin::hex(0xd9eaf0),
        Lin::new(1.0, 0.93, 0.80),
        1.0,
    );
    let dusk = (
        Lin::hex(0x3a3f74),
        Lin::hex(0xf09a62),
        Lin::new(1.0, 0.62, 0.38) * 0.9,
        0.8,
    );
    let keys = [
        (0.0, night),
        (5.0, night),
        (7.0, dawn),
        (9.5, day),
        (16.5, day),
        (19.0, dusk),
        (21.0, night),
        (24.0, night),
    ];
    let mut out = keys[0].1;
    for w in keys.windows(2) {
        let (h0, a) = w[0];
        let (h1, b) = w[1];
        if h >= h0 && h <= h1 {
            let t = smoothstep(0.0, 1.0, (h - h0) / (h1 - h0).max(1e-3));
            out = (
                a.0.mix(b.0, t),
                a.1.mix(b.1, t),
                a.2.lerp(b.2, t),
                a.3 + (b.3 - a.3) * t,
            );
            break;
        }
    }
    Daylight {
        sky_top: out.0,
        sky_bottom: out.1,
        light: out.2,
        ambient: out.3,
    }
}

/// Window rectangle (x0, y0, x1, y1) in pixels, or None if there is no room.
pub(crate) fn window_rect(g: &Geom) -> Option<(f32, f32, f32, f32)> {
    let x0 = (g.w * 0.07).round();
    let x1 = (g.w * 0.31).min(g.cx - g.r_out * 1.6 - 2.0).round();
    let y0 = (g.h * 0.09).round();
    let y1 = (g.counter_y - g.h * 0.28).round();
    if x1 - x0 < 7.0 || y1 - y0 < 6.0 {
        None
    } else {
        Some((x0, y0, x1, y1))
    }
}

/// An xterm-256 palette colour in linear light.
fn xl(i: u8) -> Lin {
    let [r, g, b] = crate::quantize::xterm_rgb(i);
    Lin::srgb(r, g, b)
}

/// `flat256`: paint the room in flat colours that are exact xterm-256 entries
/// (dark grey wall, teal tiles, ochre counter), so the 256-colour tier needs
/// no dither on the large surfaces.
pub(crate) fn paint_kitchen(
    c: &mut PixelCanvas,
    g: &Geom,
    env: &SceneEnv,
    seed: u32,
    t: f32,
    flat256: bool,
) {
    let dl = daylight(env.hour);
    let (w, h) = (c.width(), c.height());
    let amb = dl.ambient;

    // wall: deep sage, darker up top
    let wall = Gradient::new(&[
        (0.0, Lin::hex(0x1f2824) * amb),
        (0.55, Lin::hex(0x34423a) * amb),
        (1.0, Lin::hex(0x435348) * amb),
    ]);
    let tile_top = (g.counter_y - g.h * 0.2).round();
    let tile = (g.h * 0.055).max(2.0);
    for y in 0..(g.counter_y as usize).min(h) {
        let base = wall.at(y as f32 / g.counter_y.max(1.0));
        for x in 0..w {
            let (xf, yf) = (x as f32, y as f32);
            let mut col = base * (1.0 + 0.035 * fbm(xf / g.h * 9.0, yf / g.h * 9.0, 2, seed ^ 11));
            if flat256 {
                col = xl(236);
                if yf >= tile_top {
                    let row = ((yf - tile_top) / tile).floor();
                    let off = if row as i32 % 2 == 0 { 0.0 } else { tile };
                    let gx = ((xf + off) / (tile * 2.0)).fract() * tile * 2.0;
                    let gy = ((yf - tile_top) / tile).fract() * tile;
                    col = if gx < 1.0 || gy < 1.0 { xl(66) } else { xl(23) };
                }
            } else if yf >= tile_top {
                // subway tile backsplash: lighter tiles, faint grout
                let row = ((yf - tile_top) / tile).floor();
                let off = if row as i32 % 2 == 0 { 0.0 } else { tile };
                let gx = ((xf + off) / (tile * 2.0)).fract() * tile * 2.0;
                let gy = ((yf - tile_top) / tile).fract() * tile;
                let grout = (1.0 - smoothstep(0.0, 1.0, gx)).max(1.0 - smoothstep(0.0, 1.0, gy));
                let tint = Lin::hex(0x55675a) * amb;
                col = tint * (1.0 + 0.04 * noise2(xf * 0.7, yf * 0.7, seed ^ 5));
                // glaze sheen near the top edge of each tile
                col = col * (1.0 + 0.06 * (1.0 - gy / tile));
                col = col.lerp(Lin::hex(0x6f7c70) * amb, grout * 0.55);
            }
            c.set(x as i32, y as i32, col);
        }
    }

    // window
    let win = window_rect(g);
    if let Some((x0, y0, x1, y1)) = win {
        paint_window(c, g, &dl, (x0, y0, x1, y1), seed, t);
    }

    // counter: warm oak, grain running left-right
    let ctop = Gradient::new(&[
        (0.0, Lin::hex(0x4a3324) * amb),
        (1.0, Lin::hex(0x7a5536) * amb),
    ]);
    let depth = (g.counter_front - g.counter_y).max(1.0);
    for y in (g.counter_y as usize)..h {
        let yf = y as f32;
        for x in 0..w {
            let xf = x as f32;
            let col = if flat256 {
                if yf < g.counter_front {
                    xl(94)
                } else if yf < g.counter_front + 1.0 {
                    xl(137)
                } else {
                    xl(52)
                }
            } else if yf < g.counter_front {
                let t = (yf - g.counter_y) / depth;
                let grain = fbm(xf / g.h * 1.6, yf / g.h * 26.0, 3, seed ^ 23);
                let streak = noise2(xf / g.h * 0.8, yf / g.h * 60.0, seed ^ 29);
                ctop.at(t) * (1.0 + 0.10 * grain + 0.05 * streak)
            } else if yf < g.counter_front + 1.0 {
                Lin::hex(0x9a7452) * amb
            } else {
                let t = (yf - g.counter_front) / (g.h - g.counter_front).max(1.0);
                Lin::hex(0x3a281b).mix(Lin::hex(0x1e140d), t) * amb
            };
            c.set(x as i32, y as i32, col);
        }
    }
    // a soft line where the wall meets the counter
    for x in 0..if flat256 { 0 } else { w } {
        c.mul(x as i32, g.counter_y as i32 - 1, Lin::gray(0.72));
        c.mul(x as i32, g.counter_y as i32, Lin::gray(0.82));
    }

    // sunbeam from the window across wall and counter, with mullion shadows
    if let Some((x0, y0, x1, y1)) = win {
        paint_beam(c, g, &dl, (x0, y0, x1, y1), flat256);
        paint_motes(c, g, &dl, (x0, y0, x1, y1), t, seed);
    }

    // jar shadow and caustic on the counter
    let e = g.tilt * g.r_out;
    if flat256 {
        c.soft_ellipse(
            g.cx + g.r_out * 0.55,
            g.base_y + e * 0.35,
            g.r_out * 1.3,
            e * 1.4,
            0.2,
            xl(58),
            1.0,
        );
    } else {
        c.soft_ellipse(
            g.cx + g.r_out * 0.55,
            g.base_y + e * 0.35,
            g.r_out * 1.35,
            e * 1.45,
            2.5,
            Lin::BLACK,
            0.42,
        );
        c.soft_ellipse(
            g.cx,
            g.base_y + e * 0.15,
            g.r_out * 1.02,
            e * 1.08,
            1.0,
            Lin::BLACK,
            0.45,
        );
    }
}

fn paint_window(
    c: &mut PixelCanvas,
    g: &Geom,
    dl: &Daylight,
    r: (f32, f32, f32, f32),
    seed: u32,
    t: f32,
) {
    let (x0, y0, x1, y1) = r;
    let frame = (g.h * 0.022).max(1.0).round();
    let sky = Gradient::new(&[(0.0, dl.sky_top), (1.0, dl.sky_bottom)]);
    let mx = ((x0 + x1) * 0.5).round();
    let my = (y0 + (y1 - y0) * 0.45).round();
    let frame_col = Lin::hex(0xd6cdb6) * dl.ambient;
    let hills = (y1 - y0) * 0.72 + y0;
    for y in (y0 - frame) as i32..(y1 + frame) as i32 {
        for x in (x0 - frame) as i32..(x1 + frame) as i32 {
            let (xf, yf) = (x as f32 + 0.5, y as f32 + 0.5);
            let in_pane = xf > x0 && xf < x1 && yf > y0 && yf < y1;
            let on_mullion = (xf - mx).abs() <= frame * 0.5 || (yf - my).abs() <= frame * 0.5;
            let col = if in_pane && !on_mullion {
                let ty = (yf - y0) / (y1 - y0);
                let mut s = sky.at(ty) * 1.25;
                // slow clouds drifting across
                let cl = fbm(xf / g.h * 2.6 + t * 0.006, yf / g.h * 7.0, 4, seed ^ 47);
                let k = smoothstep(0.05, 0.45, cl) * (1.0 - smoothstep(0.45, 0.7, ty));
                let cloud = dl.sky_bottom.lerp(Lin::WHITE * dl.ambient, 0.5)
                    * (1.05 - 0.25 * smoothstep(0.2, 0.6, cl));
                s = s.lerp(cloud * 1.2, k * 0.8);
                // distant treeline and hedge, softly lit by the sky
                let ridge =
                    hills - (y1 - y0) * (0.10 + 0.08 * fbm(xf / g.h * 7.0, 0.5, 3, seed ^ 41));
                if yf > ridge {
                    let k = smoothstep(ridge, ridge + 1.0, yf);
                    let tree =
                        dl.sky_bottom.mix(Lin::hex(0x31452d), 0.8) * (0.55 + 0.25 * dl.ambient);
                    s = s.lerp(tree, k * 0.9);
                }
                s
            } else {
                // frame: lit from outside on its inner bevel
                let edge = if in_pane { 1.1 } else { 0.95 };
                frame_col * edge
            };
            c.set(x, y, col);
        }
    }
    // sill: a lit ledge with a shadow under it
    let sill_y = (y1 + frame) as i32;
    for x in (x0 - frame * 2.0) as i32..(x1 + frame * 2.0) as i32 {
        c.set(x, sill_y, Lin::hex(0xe2dac6) * dl.ambient);
        c.mul(x, sill_y + 1, Lin::gray(0.7));
    }
}

fn paint_beam(
    c: &mut PixelCanvas,
    g: &Geom,
    dl: &Daylight,
    r: (f32, f32, f32, f32),
    flat256: bool,
) {
    let (x0, y0, x1, y1) = r;
    let slope = 0.75; // pixels right per pixel down
    let mx = (x0 + x1) * 0.5;
    let my = y0 + (y1 - y0) * 0.45;
    let frame = (g.h * 0.022).max(1.0);
    let (w, h) = (c.width() as i32, c.height() as i32);
    let start = y1 + frame * 2.0;
    for y in (start as i32)..(g.counter_front as i32).min(h) {
        let yf = y as f32 + 0.5;
        let dist = yf - start;
        // project back up to the window plane along the beam
        let on_counter = yf >= g.counter_y;
        let soft = 1.0 + dist * 0.06;
        for x in 0..w {
            let xf = x as f32 + 0.5;
            let wx = xf - dist * slope;
            // vertical position in the window the light came through
            let wy = y0 + (y1 - y0) * ((dist / (h as f32 - start).max(1.0)) * 0.9 + 0.05);
            let inside =
                smoothstep(x0 - soft, x0 + soft, wx) * (1.0 - smoothstep(x1 - soft, x1 + soft, wx));
            if inside <= 0.0 {
                continue;
            }
            let mull =
                1.0 - 0.6 * (1.0 - smoothstep(frame * 0.4, frame * 0.4 + soft, (wx - mx).abs()));
            let mull =
                mull * (1.0 - 0.5 * (1.0 - smoothstep(frame * 0.4, frame + soft, (wy - my).abs())));
            let fade = 1.0 - (dist / (h as f32)).min(1.0) * 0.6;
            // a bright patch on the counter; only a faint shaft through the air
            let k = if on_counter { 0.26 } else { 0.028 };
            if flat256 {
                // a hard-edged patch in a palette colour, no shafts in the air
                if on_counter && inside * mull * fade > 0.5 {
                    c.set(x, y, xl(137));
                }
                continue;
            }
            c.add(x, y, dl.light * (inside * mull * fade * k));
        }
    }
}

/// Dust motes drifting in the sunbeam.
fn paint_motes(
    c: &mut PixelCanvas,
    g: &Geom,
    dl: &Daylight,
    r: (f32, f32, f32, f32),
    t: f32,
    seed: u32,
) {
    let (x0, _y0, x1, y1) = r;
    let slope = 0.75;
    let frame = (g.h * 0.022).max(1.0);
    let start = y1 + frame * 2.0;
    let span = g.counter_y - start;
    if span < 3.0 {
        return;
    }
    let n = (g.w * g.h / 260.0).clamp(8.0, 40.0) as i32;
    for i in 0..n {
        let h = |k: i32| crate::noise::hash01(i, k, seed ^ 0x3d);
        let speed = 0.008 + 0.014 * h(2);
        let a = (h(1) + t * speed).fract();
        let b = h(0) + 0.04 * (t * (0.2 + 0.3 * h(3)) + i as f32).sin();
        let y = start + a * span;
        let x = x0 + b * (x1 - x0) + (y - start) * slope;
        let tw = 0.5 + 0.5 * (t * (0.8 + h(4)) + i as f32 * 2.1).sin();
        let edge = (a * 6.0).min(1.0) * ((1.0 - a) * 6.0).min(1.0);
        let k = 0.22 * tw * edge * dl.ambient;
        // bilinear splat so motes glide between pixels
        let (fx, fy) = (x - 0.5, y - 0.5);
        let (ix, iy) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - ix, fy - iy);
        for (dx, dy, w) in [
            (0, 0, (1.0 - tx) * (1.0 - ty)),
            (1, 0, tx * (1.0 - ty)),
            (0, 1, (1.0 - tx) * ty),
            (1, 1, tx * ty),
        ] {
            c.add(ix as i32 + dx, iy as i32 + dy, dl.light * (k * w));
        }
    }
}

/// The inside of a fridge: cool white walls, a glass shelf, the door light.
pub(crate) fn paint_fridge(c: &mut PixelCanvas, g: &Geom, seed: u32) {
    let (w, h) = (c.width(), c.height());
    let back = Gradient::new(&[
        (0.0, Lin::hex(0xcfdfe8)),
        (0.6, Lin::hex(0x8fa9b8)),
        (1.0, Lin::hex(0x6f8a9a)),
    ]);
    for y in 0..h {
        let yf = y as f32;
        for x in 0..w {
            let xf = x as f32;
            let col = if yf < g.counter_y {
                let mut b = back.at(yf / g.counter_y.max(1.0));
                // moulded ribs on the back wall
                let rib = ((xf / (g.h * 0.09)).fract() - 0.5).abs();
                b = b * (0.94 + 0.08 * smoothstep(0.35, 0.5, rib));
                b * (1.0 + 0.02 * noise2(xf * 0.3, yf * 0.3, seed))
            } else if yf < g.counter_front {
                // glass shelf seen from above: pale, with the cold below showing through
                let t = (yf - g.counter_y) / (g.counter_front - g.counter_y).max(1.0);
                Lin::hex(0xb9d2dc).mix(Lin::hex(0x9ab8c6), t)
            } else if yf < g.counter_front + 1.5 {
                Lin::hex(0xe8f6fa)
            } else {
                Lin::hex(0x5a7584).mix(
                    Lin::hex(0x3e5664),
                    (yf - g.counter_front) / (g.h - g.counter_front).max(1.0),
                )
            };
            c.set(x as i32, y as i32, col);
        }
    }
    // door light: a cool bright glow from the top
    c.soft_ellipse(
        g.w * 0.5,
        -g.h * 0.05,
        g.w * 0.45,
        g.h * 0.22,
        g.h * 0.2,
        Lin::new(1.1, 1.15, 1.2),
        0.55,
    );
    // jar shadow straight below (light from above)
    let e = g.tilt * g.r_out;
    c.soft_ellipse(
        g.cx,
        g.base_y + e * 0.3,
        g.r_out * 1.2,
        e * 1.3,
        2.0,
        Lin::hex(0x2a3c48),
        0.45,
    );
}
