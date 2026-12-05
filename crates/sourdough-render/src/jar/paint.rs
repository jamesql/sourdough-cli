//! Painting the jar onto the canvas, back to front.

use std::f32::consts::PI;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use sourdough_sim::Storage;

use super::kitchen::{daylight, paint_fridge, paint_kitchen};
use super::{Cover, Geom, JarScene, POP_LIFE, POP_RING, POP_RIPPLE, SceneEnv};
use crate::canvas::PixelCanvas;
use crate::caps::{Caps, ColorTier};
use crate::color::{Lin, clamp01, smoothstep};
use crate::noise::{fbm, hash01, noise2, worley};
use crate::quantize::quantize;

/// Key light direction: x right, y up, z into the scene. From the window,
/// upper left and a little in front of the jar.
const LIGHT: (f32, f32, f32) = (-0.50027, 0.80044, -0.33018);
/// View direction (towards the viewer), looking slightly down.
const VIEW: (f32, f32, f32) = (0.0, 0.287, -0.958);

const BACK_TINT: Lin = Lin::new(0.80, 0.85, 0.83);
const GLASS_TINT: Lin = Lin::new(0.935, 0.965, 0.945);
const GLASS_EDGE: Lin = Lin::new(0.30, 0.38, 0.35);
const INK: u32 = 0x1d2742;

#[inline]
fn norm3(x: f32, y: f32, z: f32) -> (f32, f32, f32) {
    let l = (x * x + y * y + z * z).sqrt().max(1e-6);
    (x / l, y / l, z / l)
}

#[inline]
fn dot3(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    a.0 * b.0 + a.1 * b.1 + a.2 * b.2
}

fn half_vec() -> (f32, f32, f32) {
    norm3(LIGHT.0 + VIEW.0, LIGHT.1 + VIEW.1, LIGHT.2 + VIEW.2)
}

/// Lighting context for one frame.
struct Ctx {
    t: f32,
    light: Lin,
    amb: f32,
}

impl JarScene {
    /// Layout of this scene on a canvas of `w` x `h` pixels.
    pub fn geom(&self, w: usize, h: usize) -> Geom {
        let mut g = Geom::new(w, h, self.storage == Storage::Dried);
        g.cx += self.wobble.0 * g.r_out * 0.08;
        g
    }

    /// Paint the whole scene (room, jar, cover, label) onto the canvas.
    pub fn paint(&self, c: &mut PixelCanvas, env: &SceneEnv) {
        self.paint_for(c, env, ColorTier::TrueColor);
    }

    /// As [`paint`](Self::paint), adapting colour choices to the tier the
    /// canvas will be quantised to (the 256 tier gets a room in exact
    /// palette colours).
    pub fn paint_for(&self, c: &mut PixelCanvas, env: &SceneEnv, tier: ColorTier) {
        if c.width() < 4 || c.height() < 4 {
            c.clear(Lin::BLACK);
            return;
        }
        let g = self.geom(c.width(), c.height());
        let t = if self.reduced_motion {
            0.0
        } else {
            self.t as f32
        };
        let (light, amb) = if self.storage == Storage::Fridge {
            paint_fridge(c, &g, self.seed);
            (Lin::new(0.85, 0.95, 1.05), 1.0)
        } else {
            paint_kitchen(c, &g, env, self.seed, t, tier == ColorTier::Ansi256);
            let dl = daylight(env.hour);
            // after dark the room goes blue but a warm kitchen lamp still
            // falls on the jar, so the starter stays the clear subject
            let night = 1.0 - smoothstep(0.6, 0.9, dl.ambient);
            let lamp = Lin::new(0.95, 0.8, 0.6) * 0.62;
            (dl.light.lerp(lamp, 0.75 * night), dl.ambient + 0.18 * night)
        };
        let ctx = Ctx { t, light, amb };
        self.paint_jar(c, &g, &ctx);
        if self.storage != Storage::Dried {
            self.paint_band(c, &g, &ctx);
        }
        self.paint_tape(c, &g, &ctx);
        match self.cover {
            Cover::Cloth => self.paint_cloth(c, &g, &ctx),
            Cover::Lid => self.paint_lid(c, &g, &ctx),
        }
    }

    /// Draw text that sits on top of the packed canvas (the name on the label).
    pub fn overlay(&self, buf: &mut Buffer, area: Rect, canvas: &PixelCanvas, caps: &Caps) {
        let g = self.geom(canvas.width(), canvas.height());
        let Some((x0, row, w)) = self.label_rect(&g) else {
            return;
        };
        let chars: Vec<char> = self
            .name
            .chars()
            .map(|ch| {
                if ch.is_control() || (ch as u32) >= 0x1100 {
                    '?'
                } else {
                    ch
                }
            })
            .take((w - 2).max(0) as usize)
            .collect();
        let off = (w - chars.len() as i32) / 2;
        for (i, ch) in chars.iter().enumerate() {
            let cx = x0 + off + i as i32;
            if cx < 0 || row < 0 || cx >= area.width as i32 || row >= area.height as i32 {
                continue;
            }
            let (px, py) = (cx as usize, row as usize * 2);
            if px >= canvas.width() || py + 1 >= canvas.height() {
                continue;
            }
            let bgc = canvas.get(px, py).lerp(canvas.get(px, py + 1), 0.5);
            let pos = (area.x + cx as u16, area.y + row as u16);
            if !buf.area.contains(pos.into()) {
                continue;
            }
            let cell = &mut buf[pos];
            cell.set_char(*ch);
            if caps.color == ColorTier::Mono {
                cell.set_fg(Color::Reset);
                cell.set_bg(Color::Reset);
                cell.modifier = Modifier::REVERSED | Modifier::BOLD;
            } else {
                cell.set_fg(quantize(Lin::hex(INK), caps.color, px, py));
                cell.set_bg(quantize(bgc, caps.color, px, py));
                cell.modifier = Modifier::BOLD;
            }
        }
    }

    /// Cell rectangle of the label text: (x, row, width in cells).
    fn label_rect(&self, g: &Geom) -> Option<(i32, i32, i32)> {
        if self.name.is_empty() {
            return None;
        }
        let n = self.name.chars().count() as i32;
        let maxw = (g.r_in * 1.55).floor() as i32;
        let w = (n + 2).min(maxw);
        if w < 4 {
            return None;
        }
        let x0 = (g.cx - w as f32 / 2.0).round() as i32;
        let v = if self.storage == Storage::Dried {
            0.55
        } else {
            0.12
        };
        let y = g.v_to_y(v) + g.e_out(0.0);
        let row = (y / 2.0).floor() as i32;
        Some((x0, row, w))
    }

    fn paint_jar(&self, c: &mut PixelCanvas, g: &Geom, ctx: &Ctx) {
        let h = c.height();
        let mut col = vec![Lin::BLACK; h];
        let mut orig = vec![Lin::BLACK; h];
        let mut spans: Vec<(f32, f32)> = Vec::with_capacity(64);
        let x0 = (g.cx - g.r_out - 1.0).floor() as i32;
        let x1 = (g.cx + g.r_out + 1.0).ceil() as i32;
        // the room behind the jar, kept so the glass can refract it
        let bw = (x1 - x0 + 1).max(1) as usize;
        let mut back = vec![Lin::BLACK; bw * h];
        for y in 0..h {
            for i in 0..bw {
                back[y * bw + i] = c.get_clamped(x0 + i as i32, y as i32);
            }
        }
        for x in x0..=x1 {
            if x < 0 || x >= c.width() as i32 {
                continue;
            }
            let dx = x as f32 + 0.5 - g.cx;
            let cov_x = clamp01(g.r_out - dx.abs() + 0.5);
            if cov_x <= 0.0 {
                continue;
            }
            let so = (dx / g.r_out).clamp(-1.0, 1.0);
            let top_y = g.rim_y - g.e_out(so);
            let bot_y = g.base_y + g.e_out(so);
            let p0 = (top_y.floor() as i32).max(0);
            let p1 = (bot_y.ceil() as i32).min(h as i32 - 1);
            if p1 < p0 {
                continue;
            }
            // through a cylinder the room is pulled in towards the edges
            let sx = g.cx + dx * (1.0 - 0.28 * so.powi(4)) - 0.5 - x0 as f32;
            let i0 = (sx.floor().max(0.0) as usize).min(bw - 1);
            let i1 = (i0 + 1).min(bw - 1);
            let tx = (sx - sx.floor()).clamp(0.0, 1.0);
            for p in p0..=p1 {
                let v = c.get(x as usize, p as usize);
                orig[p as usize] = v;
                let row = p as usize * bw;
                col[p as usize] = back[row + i0].lerp(back[row + i1], tx) * BACK_TINT;
            }
            let si = dx / g.r_in;
            if si.abs() < 1.0 {
                self.paint_contents(&mut col, &mut spans, g, si, ctx);
            }
            self.paint_glass(&mut col, g, so, si, x, p0, p1, ctx);
            for p in p0..=p1 {
                let pf = p as f32;
                let cov_y = clamp01(pf + 1.0 - top_y).min(clamp01(bot_y - pf));
                let a = cov_x * cov_y;
                c.set(x, p, orig[p as usize].lerp(col[p as usize], a));
            }
        }
    }

    fn paint_contents(
        &self,
        col: &mut [Lin],
        spans: &mut Vec<(f32, f32)>,
        g: &Geom,
        si: f32,
        ctx: &Ctx,
    ) {
        let hh = col.len() as i32;
        let ci = (1.0 - si * si).sqrt();
        let th = si.asin();
        let e_in = g.e_in(si);
        let hpx = g.hpx();
        let sh = &self.shown;
        let dried = self.storage == Storage::Dried;
        let floor_front = g.floor_y + e_in;
        let ax = th * g.r_in / hpx;
        let blend = |col: &mut [Lin], p: i32, c: Lin, a: f32| {
            if p >= 0 && p < hh && a > 0.0 {
                let q = &mut col[p as usize];
                *q = q.lerp(c, a.min(1.0));
            }
        };

        if !dried && sh.fill < 0.004 {
            return;
        }
        // march the surface from the front glass to the back glass
        let edge_h = self.surface_h(si, -ci);
        let y_edge = g.v_to_y(edge_h) + e_in;
        spans.clear();
        let mut ytop = y_edge;
        let n = 32;
        for k in 0..=n {
            let d = -ci + 2.0 * ci * (k as f32 / n as f32);
            let yy = g.v_to_y(self.surface_h(si, d)) - d * g.tilt * g.r_in;
            if yy < ytop {
                spans.push((yy, d));
                ytop = yy;
            }
        }

        // residue on the back glass, seen above the starter
        let smear_hi = sh.smear_level();
        let smear_lo = edge_h.max(if sh.hooch_depth > 0.002 {
            self.hooch_top()
        } else {
            0.0
        });
        if !dried && smear_hi > smear_lo + 0.01 {
            let y_hi = g.v_to_y(smear_hi + 0.03) - e_in;
            for p in (y_hi.floor() as i32).max(0)..=(ytop.ceil() as i32).min(hh - 1) {
                let yc = p as f32 + 0.5;
                if yc >= ytop {
                    break;
                }
                let v = (g.floor_y - e_in - yc) / hpx;
                let (crust, film) = self.smear_alpha(-ax, v, smear_lo, smear_hi);
                // the inside of the back glass faces us and catches the light
                blend(col, p, sh.body.saturate(0.8) * (0.7 * ctx.amb), film * 0.9);
                blend(col, p, self.crust_colour(ctx) * 0.85, crust);
            }
        }

        // the starter itself: side face below the front edge, top face above
        let pstart = ytop.floor() as i32;
        let pend = floor_front.floor() as i32;
        for p in pstart.max(0)..=pend.min(hh - 1) {
            let yc = p as f32 + 0.5;
            let mut a = 1.0;
            if p == pstart {
                a = clamp01(p as f32 + 1.0 - ytop);
            }
            if p == pend {
                a = a.min(clamp01(floor_front - p as f32));
            }
            let c = if yc >= y_edge {
                let v = (g.floor_y + e_in - yc) / hpx;
                let c = self.side_shade(g, si, ci, th, v, ctx);
                // where the surface meets the glass: a thin wet shadow line
                let m = 1.0 - smoothstep(0.3, 1.5, yc - y_edge);
                if dried { c } else { c * (1.0 - 0.3 * m) }
            } else if !dried && y_edge - yc < 1.0 {
                // the rounded lip of the surface catches the light
                let d = spans
                    .iter()
                    .find(|(y, _)| *y <= yc)
                    .or(spans.last())
                    .map(|s| s.1)
                    .unwrap_or(-ci);
                self.top_shade(g, si, d, ctx) * 1.12
            } else {
                let d = spans
                    .iter()
                    .find(|(y, _)| *y <= yc)
                    .or(spans.last())
                    .map(|s| s.1)
                    .unwrap_or(-ci);
                self.top_shade(g, si, d, ctx)
            };
            blend(col, p, c, a);
        }
        if dried {
            return;
        }

        // hooch: a liquid layer resting on the starter
        if sh.hooch_depth > 0.002 {
            let ht = self.hooch_top();
            let t = ctx.t;
            let wave = |s: f32, d: f32| {
                0.0035 * (s * 5.0 + t * 1.1).sin() + 0.0025 * (d * 7.0 - t * 0.8 + s * 2.0).sin()
            };
            let y_hf = g.v_to_y(ht + wave(si, -ci)) + e_in;
            let y_hb = g.v_to_y(ht + wave(si, ci)) - e_in;
            let dark = sh.hooch_dark;
            // amber when fresh, grey-brown to near black when long neglected
            let liquid = Lin::hex(0xb08a3e)
                .mix(Lin::hex(0x5e4426), smoothstep(0.0, 0.6, dark))
                .mix(Lin::hex(0x150f0a), smoothstep(0.5, 1.0, dark))
                * ctx.amb;
            let a_side = 0.8 + 0.18 * dark;
            let depth_px = sh.hooch_depth * hpx;
            let diff_side = (si * LIGHT.0 - ci * LIGHT.2).max(0.0);
            for p in (y_hb.floor() as i32).max(0)..=(y_edge.max(y_hf).floor() as i32).min(hh - 1) {
                let yc = p as f32 + 0.5;
                let a_aa = clamp01(p as f32 + 1.0 - y_hb);
                if yc < y_hf {
                    let k = clamp01((yc - y_hb) / (y_hf - y_hb).max(0.5));
                    let dd = ci - 2.0 * ci * k;
                    // liquid surface: dark, glossy, with drifting glints of window light
                    let n = noise2(si * 4.0 + t * 0.35, dd * 3.0 - t * 0.22, self.seed ^ 91);
                    let glint = smoothstep(0.32, 0.6, n) * (0.22 + 0.25 * (1.0 - dark));
                    let fres = 0.06 + 0.22 * (1.0 - ci);
                    let refl = (liquid * 0.8).lerp(Lin::hex(0x8c8a7c) * ctx.amb, fres);
                    let mut c = refl + ctx.light * (glint * (0.6 + 0.4 * (-si).max(0.0)));
                    c = self.mould_shade(c, si, dd, g, 0.7, ctx);
                    blend(col, p, c, 0.95 * a_aa);
                } else if yc < y_edge {
                    // looking through the liquid: tinted, rippling, lit from the side
                    let rip = 1.0 + 0.08 * noise2(si * 8.0, yc * 0.5 - t * 1.4, self.seed ^ 17);
                    let deeper = clamp01((yc - y_hf) / depth_px.max(1.0));
                    let c = liquid * (rip * (0.75 + 0.45 * diff_side) * (1.0 - 0.15 * deeper));
                    blend(col, p, c, a_side);
                }
            }
            // meniscus: a bright hairline where the liquid meets the front glass
            let pm = y_hf.floor() as i32;
            if pm >= 0 && pm < hh {
                col[pm as usize] += ctx.light * (0.16 + 0.08 * (1.0 - dark));
            }
        }

        // residue on the front glass between the surface and the high-water mark
        if smear_hi > smear_lo + 0.01 {
            let y_hi = g.v_to_y(smear_hi + 0.03) + e_in;
            let y_lo = g.v_to_y(smear_lo) + e_in;
            for p in (y_hi.floor() as i32).max(0)..=(y_lo.ceil() as i32).min(hh - 1) {
                let yc = p as f32 + 0.5;
                let v = (g.floor_y + e_in - yc) / hpx;
                let (crust, film) = self.smear_alpha(ax, v, smear_lo, smear_hi);
                if crust > 0.0 || film > 0.0 {
                    let diff = (si * LIGHT.0 - ci * LIGHT.2).max(0.0);
                    let lit = 0.6 + 0.5 * diff;
                    // streaks on the front glass: a little darker than fresh paste
                    let c = sh.body.saturate(0.75) * (0.78 * lit * ctx.amb);
                    blend(col, p, c, film * 0.85);
                    blend(col, p, self.crust_colour(ctx) * lit, crust * 0.95);
                }
            }
        }
    }

    /// Residue left on the glass by the last rise, as (crust, film) opacity:
    /// a dried line at the high-water mark and streaks running down from it.
    fn smear_alpha(&self, ax: f32, v: f32, lo: f32, hi: f32) -> (f32, f32) {
        if v <= lo || v > hi + 0.04 {
            return (0.0, 0.0);
        }
        let span = (hi - lo).max(0.01);
        let wav = 0.006 * noise2(ax * 9.0, 3.0, self.seed ^ 61);
        let top = hi + wav;
        let below = top - v;
        // the crust: a thin dried line, slightly lumpy
        let band = 0.022 + 0.012 * (noise2(ax * 13.0, 7.0, self.seed ^ 62) * 0.5 + 0.5);
        let crust = smoothstep(-0.006, 0.002, below) * (1.0 - smoothstep(band * 0.7, band, below));
        // streaks: thin vertical runs starting at the crust, fading as they go
        let col = ax * 24.0;
        let id = col.floor() as i32;
        let in_col = 1.0 - smoothstep(0.18, 0.42, (col.fract() - 0.5).abs());
        let len = (0.25 + 0.75 * hash01(id, 1, self.seed)) * span;
        let run = if hash01(id, 2, self.seed) < 0.55 && below > 0.0 && below < len {
            in_col * (1.0 - below / len).powf(0.6)
        } else {
            0.0
        };
        // and a faint general film
        let film = 0.12 * smoothstep(lo, lo + span * 0.5, v) * smoothstep(0.0, 0.01, below);
        let k = self.shown.smear_fade;
        (crust * k, run.max(film) * k)
    }

    /// Dried starter: tan, darker and more saturated than the fresh paste.
    fn crust_colour(&self, ctx: &Ctx) -> Lin {
        (self.shown.body * Lin::new(0.78, 0.66, 0.5)).saturate(1.15) * ctx.amb
    }

    fn living_tint(&self, c: Lin) -> Lin {
        let sh = &self.shown;
        let mut c = c;
        if sh.chill > 0.0 {
            c = c.lerp(c * Lin::new(0.86, 0.95, 1.1), sh.chill * 0.6);
        }
        if sh.dead > 0.0 {
            c = c.saturate(1.0 - 0.6 * sh.dead) * (1.0 - 0.25 * sh.dead);
        }
        c
    }

    /// The starter seen through the glass, at height `v` on the front wall.
    fn side_shade(&self, g: &Geom, si: f32, ci: f32, th: f32, v: f32, ctx: &Ctx) -> Lin {
        let sh = &self.shown;
        let hpx = g.hpx();
        let ax = th * g.r_in / hpx;
        let diff = (si * LIGHT.0 - ci * LIGHT.2).max(0.0);
        if self.storage == Storage::Dried {
            return self.flake_shade(ax, v, 0.5 + 0.6 * diff) * ctx.amb;
        }
        let level = sh.fill.max(0.02);
        let grow = (level / sh.feed.max(0.05)).clamp(0.7, 3.0).sqrt();
        let shade = 0.56 + 0.62 * diff;
        let depth = 0.74 + 0.26 * smoothstep(0.0, level * 0.9, v);
        let mut c = sh.body * (shade * depth * ctx.amb);

        // paste texture: lumpy, with vertical gluten strands stretched by the
        // rise; hushed on a small jar, where it would only read as grime
        let fine = smoothstep(14.0, 40.0, hpx);
        let t1 = fbm(ax * 11.0, v * 11.0, 3, self.seed);
        let strand = noise2(ax * 30.0, v * 3.5 / grow, self.seed ^ 3);
        c = c * (1.0 + (0.05 * t1 + 0.05 * strand * (0.25 + sh.activity)) * (0.4 + 0.6 * fine));

        // pinholes: a field of tiny bubbles that expands with the rise
        let cell = 0.05 * grow;
        let wl = worley(ax / cell, v / cell, self.seed ^ 0x51);
        let density = (0.03 + 0.25 * sh.activity + 0.05 * sh.bubble_size)
            * (1.0 - 0.8 * sh.chill)
            * (1.0 - sh.dead);
        if hash01(wl.id as i32, 0, 1) < density {
            let hs = hash01(wl.id as i32, 1, 2);
            let rr = (0.10 + 0.16 * sh.bubble_size) * (0.6 + 0.6 * hs);
            let aa = 0.6 / (cell * hpx);
            let k = smoothstep(rr + aa, rr - aa, wl.f1);
            c = c * (1.0 - 0.28 * (0.35 + 0.65 * fine) * k);
        }

        // gas cells and climbing bubbles: separate rounded pockets flattened
        // against the front glass. Distances are measured on screen, so a
        // pocket near the jar's edge is foreshortened like the glass it sits on.
        let mut best = (f32::MAX, 0.0f32, 0.0f32, 1.0f32, 0.0f32);
        let mut test = |bth: f32, bv: f32, r: f32| {
            if r <= 0.0 || bth.abs() >= 1.55 {
                return;
            }
            let rpx = (r * hpx).max(1.1);
            let rx = (rpx * bth.cos()).max(0.8);
            let dx = (si - bth.sin()) * g.r_in / rx;
            let dy = (v - bv) * hpx / rpx;
            let q = (dx * dx + dy * dy).sqrt();
            if q < best.0 {
                best = (q, dx, -dy, rpx, bth * 7.3 + bv * 31.0);
            }
        };
        let breathe_t = ctx.t * 0.9;
        for gc in &self.cells {
            // pockets swell and settle a little as gas comes and goes
            let br = 1.0 + 0.06 * (breathe_t + gc.th * 13.0 + gc.tv * 29.0).sin() * sh.activity;
            test(gc.th, gc.tv * level, gc.r * br);
        }
        for b in &self.risers {
            test(b.th, b.v, b.r);
        }
        let (mut q, ux, uy, rpx, ph) = best;
        if q < 1.6 && rpx >= 2.5 {
            // pockets are pressed into the paste unevenly: not quite round
            let ang = uy.atan2(ux);
            let wob = 0.09 * (2.0 * ang + ph).sin() + 0.06 * (3.0 * ang + ph * 1.7).sin();
            q *= 1.0 + wob * smoothstep(2.5, 5.0, rpx);
        }
        if q < 1.0 + 1.2 / rpx {
            let edge = 1.0 / rpx;
            let cov = smoothstep(1.0 + 0.5 * edge, 1.0 - 0.5 * edge, q);
            // a faint contact shadow just outside the pocket separates it from the paste
            let outline = smoothstep(1.0 + 1.2 * edge, 1.0 + 0.2 * edge, q) * (1.0 - cov);
            c = c * (1.0 - 0.18 * outline);
            if cov > 0.0 {
                c = c.lerp(cell_shade(c, ux, uy, rpx, ctx), cov);
            }
        }

        // pink streaks of spoilage creeping down the glass
        if sh.spoilage > 0.2 {
            let n = noise2(ax * 13.0, v * 1.4, self.seed ^ 77) * 0.5 + 0.5;
            let thr = 0.95 - (sh.spoilage - 0.2) * 0.55;
            let k = smoothstep(thr, thr + 0.1, n) * smoothstep(level - 0.4, level - 0.02, v);
            c = c.lerp(Lin::hex(0xc9708a) * (shade * ctx.amb), k * 0.75);
        }
        self.living_tint(c)
    }

    /// The top surface of the starter at (s, d).
    fn top_shade(&self, g: &Geom, si: f32, d: f32, ctx: &Ctx) -> Lin {
        let sh = &self.shown;
        let eps = 0.05;
        let k = g.hpx() / g.r_in;
        let hx = (self.surface_h(si + eps, d) - self.surface_h(si - eps, d)) / (2.0 * eps) * k;
        let hd = (self.surface_h(si, d + eps) - self.surface_h(si, d - eps)) / (2.0 * eps) * k;
        let n = norm3(-hx, 1.0, -hd);
        let diff = dot3(n, LIGHT).max(0.0);
        let spec = dot3(n, half_vec()).max(0.0).powf(30.0);
        if self.storage == Storage::Dried {
            return self.flake_shade(si * 0.9, d * 0.5 + 3.0, 0.55 + 0.6 * diff) * ctx.amb;
        }
        let grow = (sh.fill.max(0.02) / sh.feed.max(0.05))
            .clamp(0.7, 3.0)
            .sqrt();
        // a sunken surface sits in its own shadow
        let sunk = (sh.fill - self.surface_h(si, d)).max(0.0);
        let ao = 1.0 - 0.6 * smoothstep(0.0, 0.07, sunk);
        let mut c = sh.body * (1.04 * (0.36 + 0.8 * diff) * ao * ctx.amb);
        c = c * (1.0 + 0.05 * fbm(si * 6.0, d * 6.0, 2, self.seed ^ 9));

        // screen-space position on the top face, in units of the inner radius
        let (sx, sy) = (si, d * g.tilt);
        let px = 1.0 / g.r_in;

        // pits left by bubbles that burst earlier
        let pit_cell = 0.17 * grow;
        let wl = worley(sx / pit_cell, sy / pit_cell, self.seed ^ 0x77);
        let pit_density =
            (0.12 + 0.45 * sh.activity + 0.35 * (-sh.dome).max(0.0)) * (1.0 - sh.chill * 0.7);
        if hash01(wl.id as i32, 3, 4) < pit_density {
            let rr = (0.18 + 0.2 * sh.bubble_size) * (0.5 + hash01(wl.id as i32, 5, 6));
            let aa = px / pit_cell;
            let kp = smoothstep(rr + aa, rr - aa, wl.f1);
            if kp > 0.0 {
                let lower = smoothstep(-0.2, 0.8, -wl.dy / rr);
                let hole = (c * 0.55).lerp(c * 1.1, lower * 0.5);
                c = c.lerp(hole, kp);
            }
        }

        // bubbles domed on the surface, waiting to pop
        for b in &self.surf {
            let grow_in = smoothstep(0.0, 0.5, b.age);
            let r = (b.r * grow_in).max(px * 1.1);
            let dx = sx - b.s;
            let dy = sy - b.d * g.tilt;
            let q2 = (dx * dx + dy * dy) / (r * r);
            if q2 < 1.6 {
                let q = q2.sqrt();
                let aa = smoothstep(1.0 + px / r, 1.0 - px / r, q);
                let hgt = (1.0 - q2.min(1.0)).sqrt();
                let glint = 1.0
                    - smoothstep(
                        0.0,
                        0.45,
                        ((dx / r + 0.35).powi(2) + (dy / r + 0.4).powi(2)).sqrt(),
                    );
                let dome = c * (0.78 + 0.4 * hgt) + ctx.light * (glint * 0.55);
                c = c.lerp(dome, aa);
            }
        }

        // pops: a bright ring that bursts outwards, a ripple running across
        // the surface, then a pit that slowly heals. Sizes are in pixels so
        // they read at small terminal sizes too.
        for p in &self.pops {
            let dx = sx - p.s;
            // rings lie on the surface: squash them vertically, but less than
            // true perspective so they stay legible
            let dy = (sy - p.d * g.tilt) / 0.6;
            let dist = (dx * dx + dy * dy).sqrt();
            let r = p.r.max(px * 1.2);
            if dist > r + px * 14.0 {
                continue;
            }
            if p.age < POP_RING {
                let u = p.age / POP_RING;
                let rr = r + px * 3.5 * u.sqrt();
                let kr = 1.0 - smoothstep(px * 0.3, px * 1.1, (dist - rr).abs());
                c = c.lerp(c * 1.2 + ctx.light * 0.55, kr * (1.0 - u * u));
            }
            if p.age < POP_RIPPLE {
                let u = p.age / POP_RIPPLE;
                let rr = r + px * (2.0 + 11.0 * u);
                let w = (dist - rr) / px;
                // a raised crest of light with a shadowed trough behind it
                let crest = (-(w * w) / 0.6).exp();
                let trough = (-((w + 1.2) * (w + 1.2)) / 0.6).exp();
                let k = (1.0 - u).powf(1.3) * (r / (r + px * 2.0) + 0.4).min(1.0);
                c = c * (1.0 + 0.32 * crest * k - 0.18 * trough * k);
            }
            let fade = (1.0 - p.age / POP_LIFE).max(0.0).powf(1.5);
            let kp = 1.0 - smoothstep(r * 0.35, r * 0.8 + px * 0.5, dist);
            c = c * (1.0 - 0.5 * kp * fade);
        }

        // mould grows on whatever is on top; under hooch it is drawn on the liquid
        if sh.hooch_depth <= 0.002 {
            c = self.mould_shade(c, si, d, g, diff, ctx);
        }

        c += ctx.light * (spec * 0.16 * (1.0 - sh.spoilage));
        // where the paste meets the glass it dips into shadow
        let r2 = si * si + d * d;
        let sag = (-sh.dome).max(0.0);
        // a domed surface dips into shadow at the glass; a sunken one leaves a
        // lit ring of paste clinging to it around a darker hollow
        let ring = smoothstep(0.62, 0.92, r2);
        c = c * (1.0 - 0.2 * (1.0 - sag) * smoothstep(0.8, 1.0, r2) + 0.2 * sag * ring);
        // steep slopes facing the light must not blow out to white
        let lim = sh.body * (1.15 * ctx.amb) + ctx.light * 0.25;
        c = Lin::new(c.r.min(lim.r), c.g.min(lim.g), c.b.min(lim.b));
        self.living_tint(c)
    }

    /// Mould on the top surface at (s, d): pink and orange colonies with
    /// white fuzzy tufts.
    fn mould_shade(&self, c: Lin, si: f32, d: f32, g: &Geom, diff: f32, ctx: &Ctx) -> Lin {
        if self.shown.spoilage <= 0.02 {
            return c;
        }
        let m = self.mould.sample(si, d);
        if m <= 0.01 {
            return c;
        }
        let (sx, sy) = (si, d * g.tilt);
        let hue = noise2(si * 3.0, d * 3.0, self.seed ^ 33) * 0.5 + 0.5;
        let colony = Lin::hex(0xd8728e).mix(Lin::hex(0xdf9a52), smoothstep(0.35, 0.75, hue))
            * ((0.6 + 0.55 * diff) * ctx.amb);
        let edge = smoothstep(0.02, 0.3, m);
        let mut c = c.lerp(colony, edge * 0.85);
        let fw = worley(sx / 0.09, sy / 0.09, self.seed ^ 0x99);
        if m > 0.3 && hash01(fw.id as i32, 9, 9) < 0.6 {
            let rr = 0.3 + 0.2 * hash01(fw.id as i32, 8, 8);
            let kf = smoothstep(rr + 0.2, rr - 0.1, fw.f1) * smoothstep(0.3, 0.65, m);
            let fuzz = Lin::hex(0xeeede4)
                .mix(Lin::hex(0x7f8f6c), smoothstep(rr * 0.55, 0.0, fw.f1))
                * ((0.8 + 0.35 * diff) * ctx.amb);
            c = c.lerp(fuzz, kf);
        }
        c
    }

    /// Dried starter flakes.
    fn flake_shade(&self, u: f32, v: f32, light: f32) -> Lin {
        let wl = worley(u * 9.0, v * 14.0, self.seed ^ 0x31);
        let base = self.shown.body * (0.7 + 0.45 * hash01(wl.id as i32, 1, 1));
        let gap = smoothstep(0.38, 0.55, wl.f1);
        (base * light).lerp(base * 0.3, gap)
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_glass(
        &self,
        col: &mut [Lin],
        g: &Geom,
        so: f32,
        si: f32,
        x: i32,
        p0: i32,
        p1: i32,
        ctx: &Ctx,
    ) {
        let co = (1.0 - so * so).sqrt();
        let hh = col.len() as i32;
        let hpx = g.hpx();

        // thick glass base between the inner floor and the outer base
        let ys = if si.abs() < 1.0 {
            g.floor_y + g.e_in(si)
        } else {
            g.floor_y
        };
        let ye = g.base_y + g.e_out(so);
        for p in (ys.floor() as i32).max(0)..=(ye.ceil() as i32).min(hh - 1) {
            let pf = p as f32;
            let a = clamp01(pf + 1.0 - ys).min(clamp01(ye - pf + 0.0));
            let q = &mut col[p as usize];
            let slab = *q * Lin::new(0.78, 0.86, 0.83) + Lin::new(0.02, 0.03, 0.028) * ctx.amb;
            *q = q.lerp(slab, a);
        }
        // light caught in the base: a bright arc along its front edge
        let pb = (ye - 1.2).floor() as i32;
        if pb >= 0 && pb < hh {
            let k = 0.18 + 0.2 * (-so).max(0.0);
            col[pb as usize] += ctx.light * (k * co);
        }
        let pf = ys.floor() as i32;
        if pf >= 0 && pf < hh && si.abs() < 1.0 {
            col[pf as usize] += ctx.light * 0.05;
        }

        let fres = (1.0 - co).powf(2.0);
        let wall = si.abs() >= 1.0;
        let sway = if self.reduced_motion {
            0.0
        } else {
            0.03 * (ctx.t * 0.31).sin()
        };
        let s1 = -0.55 + sway;
        let g1 = (-((so - s1) / 0.075).powi(2)).exp();
        let g1b = (-((so - (s1 + 0.16)) / 0.025).powi(2)).exp();
        let g2 = (-((so - 0.68) / 0.04).powi(2)).exp();
        let g3 = (-((so + 0.86) / 0.035).powi(2)).exp();
        let chill = self.shown.chill;
        let dxp = (x as f32 + 0.5 - g.cx).abs();
        let edge_px = g.r_out - dxp;
        let inner_px = g.r_in - dxp;
        for p in p0..=p1 {
            let yc = p as f32 + 0.5;
            let vo = (g.floor_y + g.e_out(so) - yc) / hpx;
            let vert = smoothstep(-0.06, 0.1, vo) * smoothstep(1.04, 0.86, vo);
            let mut c = col[p as usize] * GLASS_TINT;
            if wall {
                // glass seen edge-on: dense and green, a dark outer line
                // from refraction and a bright line on the lit side
                c = c.lerp(GLASS_EDGE * ctx.amb + c * 0.35, 0.55);
                let outer = 1.0 - smoothstep(0.3, 1.0, edge_px);
                c = c * (1.0 - 0.45 * outer);
                let lit = if so < 0.0 { 1.0 } else { 0.35 };
                let line = 1.0 - smoothstep(0.0, 0.6, (edge_px - 1.3).abs());
                c += ctx.light * (line * 0.32 * lit * vert);
            } else {
                // inner surface of the glass catches a faint line too
                let inner = 1.0 - smoothstep(0.0, 0.8, (inner_px).abs());
                c += ctx.light * (inner * 0.06 * vert);
            }
            // the edges reflect the room
            c += Lin::new(0.55, 0.62, 0.6) * (fres * 0.32 * (1.0 + 0.5 * (-so).max(0.0)) * ctx.amb);
            // window reflections running up the glass
            let streaks = g1 * 0.40 + g1b * 0.22 + g2 * 0.17 + g3 * 0.30;
            let wobble = 1.0 + 0.12 * noise2(so * 3.0, vo * 4.0, self.seed ^ 13);
            c += ctx.light * (streaks * vert * wobble);
            // condensation when chilled
            if chill > 0.05 {
                let wl = worley(so * 9.0 / 0.6, vo * 9.0 * 1.6, self.seed ^ 0x44);
                if hash01(wl.id as i32, 4, 4) < 0.55 * chill {
                    let rr = 0.18 + 0.22 * hash01(wl.id as i32, 5, 5);
                    let k = smoothstep(rr + 0.08, rr - 0.08, wl.f1);
                    let lower = smoothstep(-0.3, 0.6, -wl.dy / rr);
                    let drop = (c * 0.75).lerp(c * 1.25 + ctx.light * 0.1, lower);
                    c = c.lerp(drop, k * vert);
                }
                c = c.lerp(Lin::new(0.75, 0.82, 0.86), 0.10 * chill * vert);
            }
            col[p as usize] = c;
        }
    }

    /// The baker's rubber band at the post-feed level.
    fn paint_band(&self, c: &mut PixelCanvas, g: &Geom, ctx: &Ctx) {
        let feed = self.shown.feed;
        if feed < 0.03 {
            return;
        }
        let thick = (g.hpx() * 0.028).max(1.25);
        let yv = g.v_to_y(feed);
        let rb = g.r_out + 0.4;
        let band = Lin::hex(0xa63a2a);
        for x in (g.cx - rb - 1.0).floor() as i32..=(g.cx + rb + 1.0).ceil() as i32 {
            let dx = x as f32 + 0.5 - g.cx;
            let covx = clamp01(rb - dx.abs() + 0.5);
            if covx <= 0.0 {
                continue;
            }
            let s = (dx / rb).clamp(-1.0, 1.0);
            let cs = (1.0 - s * s).sqrt();
            let yc = yv + g.tilt * rb * cs;
            let (ya, yb) = (yc - thick * 0.5, yc + thick * 0.5);
            let diff = (s * LIGHT.0 - cs * LIGHT.2).max(0.0);
            let spec = diff.powf(10.0) * 0.35;
            let colr = band * ((0.3 + 0.85 * diff) * ctx.amb) + ctx.light * spec;
            for p in ya.floor() as i32..=yb.floor() as i32 {
                let cov = (yb.min(p as f32 + 1.0) - ya.max(p as f32)).max(0.0);
                c.blend(x, p, colr, cov * covx);
            }
        }
    }

    /// A strip of masking tape on the glass, cell-aligned so the name can be
    /// written on it as text.
    fn paint_tape(&self, c: &mut PixelCanvas, g: &Geom, ctx: &Ctx) {
        let Some((x0, row, w)) = self.label_rect(g) else {
            return;
        };
        let tape = Lin::hex(0xd9c79c);
        for p in (row * 2 - 1)..=(row * 2 + 2) {
            let edge_row = p == row * 2 - 1 || p == row * 2 + 2;
            for x in (x0 - 1)..=(x0 + w) {
                let end = x == x0 - 1 || x == x0 + w;
                // torn ends and a slightly ragged edge
                let hcut = hash01(x, p, self.seed ^ 0x7a);
                if end && hcut < 0.55 {
                    continue;
                }
                let alpha = if edge_row {
                    0.55 + 0.3 * hcut
                } else if end {
                    0.7
                } else {
                    0.95
                };
                let s = ((x as f32 + 0.5 - g.cx) / g.r_out).clamp(-1.0, 1.0);
                let cs = (1.0 - s * s).sqrt();
                let diff = (s * LIGHT.0 - cs * LIGHT.2).max(0.0);
                let crinkle = 1.0 + 0.05 * noise2(x as f32 * 0.9, p as f32 * 0.9, self.seed ^ 0x3c);
                let col = tape * ((0.62 + 0.45 * diff) * crinkle * ctx.amb);
                c.blend(x, p, col, alpha);
            }
        }
    }

    /// Gingham cloth over the mouth, tied with twine.
    fn paint_cloth(&self, c: &mut PixelCanvas, g: &Geom, ctx: &Ctx) {
        let jh = g.jar_h();
        let drop = jh * 0.095;
        let l_tie = 0.30;
        let bulge = jh * 0.045;
        let r0 = g.r_out;
        let radius = |l: f32| {
            if l < l_tie {
                r0 * (1.035 + 0.05 * (PI * l / l_tie).sin())
            } else {
                r0 * (1.02 + 0.17 * ((l - l_tie) / (1.0 - l_tie)).max(0.0).powf(1.3))
            }
        };
        let seed = self.seed;
        let hem = |th: f32| {
            let corner = (2.0 * th).sin().powi(2);
            1.0 + 0.55 * corner.powf(1.5) + 0.06 * noise2(th * 4.0, 0.0, seed ^ 0x21)
        };
        let cs = (r0 * 0.21).max(1.6);
        let aa = 0.6 / cs;
        let white = Lin::hex(0xece7da);
        let mid = Lin::hex(0x8a9ec6);
        let dark = Lin::hex(0x2c4a86);
        let gingham = |u: f32, v: f32| {
            let st = |t: f32| smoothstep(0.25 - aa, 0.25 + aa, (t.rem_euclid(1.0) - 0.5).abs());
            let (a, b) = (st(u), st(v));
            white * ((1.0 - a) * (1.0 - b)) + mid * (a + b - 2.0 * a * b) + dark * (a * b)
        };
        let e0 = g.tilt * radius(0.0);
        let rmax = r0 * 1.3;
        let x0 = (g.cx - rmax - 1.0).floor() as i32;
        let x1 = (g.cx + rmax + 1.0).ceil() as i32;
        let y0 = (g.rim_y - e0 - bulge - 2.0).floor() as i32;
        let y1 = (g.rim_y + drop * 1.7 + g.tilt * rmax + 2.0).ceil() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (xc, yc) = (x as f32 + 0.5, y as f32 + 0.5);
                let dx = xc - g.cx;
                // solve for the skirt level l whose front arc passes through this pixel
                let mut l = (yc - g.rim_y - g.tilt * r0) / drop;
                let mut ok = true;
                for _ in 0..4 {
                    let r = radius(l.clamp(0.0, 2.0));
                    let s = dx / r;
                    if s.abs() >= 1.0 {
                        ok = false;
                        break;
                    }
                    l = (yc - g.rim_y - g.tilt * r * (1.0 - s * s).sqrt()) / drop;
                }
                let r_here = radius(l.clamp(0.0, 2.0));
                let covx = clamp01(r_here - dx.abs() + 0.5);
                if ok && l >= -0.02 {
                    let s = (dx / r_here).clamp(-0.999, 0.999);
                    let th = s.asin();
                    let lh = hem(th);
                    let covy = clamp01((lh - l) * drop + 0.5);
                    if covy <= 0.0 {
                        // the hem's shadow on the glass just below it
                        let below = (l - lh) * drop;
                        if below < 1.6 && dx.abs() < g.r_out {
                            c.mul(x, y, Lin::gray(0.72 + 0.17 * below));
                        }
                        continue;
                    }
                    let cth = th.cos();
                    // folds fall from the tie towards the hem
                    let fold_k = smoothstep(l_tie, l_tie + 0.25, l);
                    let fold =
                        (th * 11.0 + 1.7 * noise2(th * 2.5, l * 0.8, self.seed ^ 0x2f)).sin();
                    let nx = s + 0.35 * fold * fold_k;
                    let n = norm3(nx, 0.15 - 0.2 * fold_k, -cth);
                    let diff = dot3(n, LIGHT).max(0.0);
                    let gather = 1.0 - 0.25 * (1.0 - smoothstep(0.0, 0.12, (l - l_tie).abs()));
                    let shade = (0.38 + 0.72 * diff)
                        * gather
                        * (0.85 + 0.15 * fold * fold_k + 0.15 * (1.0 - fold_k));
                    let u = th * r0 / cs;
                    let v = l * drop / cs;
                    let mut col = gingham(u, v) * (shade * ctx.amb);
                    // twine
                    let tw = ((l - l_tie) * drop).abs();
                    if tw < 0.75 {
                        let k = 1.0 - smoothstep(0.35, 0.75, tw);
                        let twine = Lin::hex(0xcbb487) * ((0.45 + 0.7 * diff) * ctx.amb);
                        col = col.lerp(twine, k);
                    }
                    c.blend(x, y, col, covx * covy);
                } else {
                    // the domed top of the cloth over the mouth
                    let u = dx / radius(0.0);
                    if u.abs() >= 1.0 {
                        continue;
                    }
                    let cu = (1.0 - u * u).sqrt();
                    let y_front = g.rim_y + e0 * cu;
                    let y_top = g.rim_y - e0 * cu - bulge * cu.powf(0.7);
                    if yc < y_top - 0.5 || yc > y_front + 0.5 {
                        continue;
                    }
                    let covy = clamp01(yc - y_top + 0.5);
                    let w = 1.0 - 2.0 * clamp01((yc - y_top) / (y_front - y_top).max(0.5));
                    let n = norm3(u * 0.8, 1.0, w * 0.6);
                    let diff = dot3(n, LIGHT).max(0.0);
                    let wrinkle = 1.0 + 0.08 * noise2(u * 5.0, w * 3.0, self.seed ^ 0x5d);
                    let col = gingham(dx / cs, w * radius(0.0) / cs)
                        * ((0.42 + 0.7 * diff) * wrinkle * ctx.amb);
                    c.blend(x, y, col, covx * covy);
                }
            }
        }
        // the knot and its loose ends, front left
        let kth: f32 = -0.45;
        let kr = radius(l_tie);
        let kx = g.cx + kr * kth.sin();
        let ky = g.rim_y + l_tie * drop + g.tilt * kr * kth.cos();
        let twine = Lin::hex(0xd6c193) * ctx.amb;
        c.soft_ellipse(kx, ky, 1.1, 0.9, 0.5, twine, 0.95);
        let len = (drop * 0.6).max(2.0);
        for i in 0..(len * 2.0) as i32 {
            let t = i as f32 / 2.0;
            c.blend(
                (kx - 0.4 - t * 0.25).floor() as i32,
                (ky + 0.8 + t).floor() as i32,
                twine * 0.9,
                0.85,
            );
            c.blend(
                (kx + 0.6 + t * 0.15).floor() as i32,
                (ky + 0.8 + t * 0.9).floor() as i32,
                twine * 0.75,
                0.75,
            );
        }
    }

    /// A screw lid (fridge and dried storage).
    fn paint_lid(&self, c: &mut PixelCanvas, g: &Geom, ctx: &Ctx) {
        let rl = g.r_out * 1.04;
        let lid_h = (g.jar_h() * 0.075).max(1.5);
        let top = g.rim_y - lid_h;
        let metal = Lin::hex(0x8f979e);
        for x in (g.cx - rl - 1.0).floor() as i32..=(g.cx + rl + 1.0).ceil() as i32 {
            let dx = x as f32 + 0.5 - g.cx;
            let covx = clamp01(rl - dx.abs() + 0.5);
            if covx <= 0.0 {
                continue;
            }
            let s = (dx / rl).clamp(-1.0, 1.0);
            let cs = (1.0 - s * s).sqrt();
            let e = g.tilt * rl * cs;
            let diff = (s * LIGHT.0 - cs * LIGHT.2).max(0.0);
            let th = s.asin();
            let knurl = 0.9 + 0.1 * (th * rl * 2.2).sin();
            let spec = (-((s + 0.45) / 0.12).powi(2)).exp() * 0.6;
            let side = metal * ((0.35 + 0.75 * diff) * knurl * ctx.amb) + ctx.light * spec;
            let top_col = Lin::hex(0xbfc5ca) * ((0.7 + 0.35 * (-s * 0.5 + 0.5)) * ctx.amb);
            let (ya, yb) = (top - e, g.rim_y + e);
            for p in ya.floor() as i32..=yb.ceil() as i32 {
                let yc = p as f32 + 0.5;
                let covy = clamp01(p as f32 + 1.0 - ya).min(clamp01(yb - p as f32));
                if covy <= 0.0 {
                    continue;
                }
                let col = if yc < top + e {
                    // top face, with a bright rolled edge at the front
                    let edge = 1.0 - smoothstep(0.0, 1.2, (yc - (top + e)).abs());
                    top_col + ctx.light * (edge * 0.25)
                } else if yb - yc < 1.0 {
                    side * 0.6
                } else {
                    side
                };
                c.blend(x, p, col, covx * covy);
            }
        }
    }
}

/// A gas pocket pressed against the glass, in its own normalised coordinates
/// (`ux`, `uy` in the unit disc, y down) and `rpx` pixels across its radius:
/// a darker hollow, lighter towards the bottom, a thin bright rim where the
/// paste thins against the glass, and one glint.
fn cell_shade(base: Lin, ux: f32, uy: f32, rpx: f32, ctx: &Ctx) -> Lin {
    let r = (ux * ux + uy * uy).sqrt().min(1.0);
    let warm = base * Lin::new(1.0, 0.92, 0.80);
    // a pocket against the glass is shallow and lets light through: only a
    // little darker than the paste, shadowed under its top edge
    let big = smoothstep(2.0, 6.0, rpx);
    let mut v = warm * (0.5 + 0.08 * big + 0.18 * uy.clamp(-1.0, 1.0));
    if rpx >= 1.6 {
        // the rim: about one pixel wide whatever the size
        let w = (1.0 / rpx).clamp(0.15, 0.5);
        let rim = smoothstep(1.0 - 1.8 * w, 1.0 - 0.6 * w, r);
        v = v.lerp(base * 1.12, rim * 0.85);
    }
    // glint upper left, sized to cover about one pixel
    let gx = (ux + 0.42) * rpx;
    let gy = (uy + 0.42) * rpx;
    let gl = if rpx >= 1.7 {
        1.0 - smoothstep(0.3, 0.8, (gx * gx + gy * gy).sqrt())
    } else {
        0.0
    };
    v + ctx.light * (gl * 0.7)
}
