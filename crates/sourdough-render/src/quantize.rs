//! Colour tiers and the half-block packer: canvas pixels into ratatui cells.

use std::sync::OnceLock;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};

use crate::canvas::PixelCanvas;
use crate::caps::ColorTier;
use crate::color::{Lab, Lin, encode_f};

pub const UPPER_HALF: &str = "\u{2580}";
pub const LOWER_HALF: &str = "\u{2584}";
pub const FULL_BLOCK: &str = "\u{2588}";
pub const SHADE_LIGHT: &str = "\u{2591}";
pub const SHADE_MEDIUM: &str = "\u{2592}";
pub const SHADE_DARK: &str = "\u{2593}";

/// 4x4 Bayer matrix, values 0..15.
const BAYER4: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Ordered-dither threshold in -0.5..0.5 for pixel (x, y).
#[inline]
pub fn bayer(x: usize, y: usize) -> f32 {
    (BAYER4[y & 3][x & 3] as f32 + 0.5) / 16.0 - 0.5
}

/// The Windows Terminal "Campbell" scheme, used as the reference look of the
/// 16 ANSI colours (the real values are theme-dependent and unknowable).
pub const ANSI16_RGB: [[u8; 3]; 16] = [
    [12, 12, 12],
    [197, 15, 31],
    [19, 161, 14],
    [193, 156, 0],
    [0, 55, 218],
    [136, 23, 152],
    [58, 150, 221],
    [204, 204, 204],
    [118, 118, 118],
    [231, 72, 86],
    [22, 198, 12],
    [249, 241, 165],
    [59, 120, 255],
    [180, 0, 158],
    [97, 214, 214],
    [242, 242, 242],
];

const ANSI16_COLORS: [Color; 16] = [
    Color::Black,
    Color::Red,
    Color::Green,
    Color::Yellow,
    Color::Blue,
    Color::Magenta,
    Color::Cyan,
    Color::Gray,
    Color::DarkGray,
    Color::LightRed,
    Color::LightGreen,
    Color::LightYellow,
    Color::LightBlue,
    Color::LightMagenta,
    Color::LightCyan,
    Color::White,
];

/// sRGB of an xterm-256 palette index.
pub fn xterm_rgb(i: u8) -> [u8; 3] {
    match i {
        0..=15 => ANSI16_RGB[i as usize],
        16..=231 => {
            let i = i - 16;
            let lv = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            [lv(i / 36), lv((i / 6) % 6), lv(i % 6)]
        }
        _ => {
            let v = 8 + (i - 232) * 10;
            [v, v, v]
        }
    }
}

/// Best-effort sRGB for any ratatui colour, for image dumps and tests.
/// `Reset` resolves to the given default.
pub fn color_rgb(c: Color, default: [u8; 3]) -> [u8; 3] {
    match c {
        Color::Reset => default,
        Color::Rgb(r, g, b) => [r, g, b],
        Color::Indexed(i) => xterm_rgb(i),
        other => ANSI16_COLORS
            .iter()
            .position(|&a| a == other)
            .map(|i| ANSI16_RGB[i])
            .unwrap_or(default),
    }
}

/// One entry of the 256-colour lookup: two palette indices and how much of
/// the second to mix in (0..255). An ordered dither picks between them per
/// pixel, so dark muted colours keep their hue on average instead of
/// collapsing onto the grey ramp (the xterm cube has nothing between 0 and 95).
#[derive(Clone, Copy, Debug, Default)]
struct Pair {
    a: u8,
    b: u8,
    t: u8,
}

fn palette256() -> &'static [(u8, Lin, Lab)] {
    static P: OnceLock<Vec<(u8, Lin, Lab)>> = OnceLock::new();
    P.get_or_init(|| {
        (16u8..=255)
            .map(|i| {
                let [r, g, b] = xterm_rgb(i);
                let l = Lin::srgb(r, g, b);
                (i, l, l.to_oklab())
            })
            .collect()
    })
}

/// Best pair for one 5-bit-per-channel colour.
fn solve256(key: usize) -> Pair {
    let pal = palette256();
    let to8 = |v: usize| ((v * 255 + 15) / 31) as u8;
    let src = Lin::srgb(to8(key >> 10), to8((key >> 5) & 31), to8(key & 31));
    let lab = src.to_oklab();
    // the ten nearest palette colours, by insertion into a small sorted list
    let mut near: [(f32, usize); 10] = [(f32::MAX, 0); 10];
    for (k, p) in pal.iter().enumerate() {
        let d = lab.dist2(p.2);
        if d < near[9].0 {
            let mut i = 9;
            while i > 0 && near[i - 1].0 > d {
                near[i] = near[i - 1];
                i -= 1;
            }
            near[i] = (d, k);
        }
    }
    let best = near[0];
    let mut pick = Pair {
        a: pal[best.1].0,
        b: pal[best.1].0,
        t: 0,
    };
    let mut best_d = best.0;
    for &(_, k2) in near.iter().skip(1) {
        let (c1, c2) = (pal[best.1].1, pal[k2].1);
        let d = c2 - c1;
        let dd = d.r * d.r + d.g * d.g + d.b * d.b;
        if dd <= 1e-9 {
            continue;
        }
        let e = src - c1;
        let tt = ((e.r * d.r + e.g * d.g + e.b * d.b) / dd).clamp(0.0, 1.0);
        // quantise the mix to the 16 dither levels before judging it
        let tq = (tt * 16.0).round() / 16.0;
        let mix = c1.lerp(c2, tq).to_oklab();
        // patterns of very different colours look noisy: penalise by how far
        // apart the pair is, weighted by how evenly it is mixed
        let spread = pal[best.1].2.dist2(pal[k2].2);
        let dist = lab.dist2(mix) + 0.9 * spread * tq * (1.0 - tq) + 0.00002;
        if dist < best_d {
            best_d = dist;
            pick = Pair {
                a: pal[best.1].0,
                b: pal[k2].0,
                t: (tq * 255.0) as u8,
            };
        }
    }
    pick
}

/// Lazily filled 32x32x32 lookup: only colours actually drawn are solved,
/// so there is no start-up pause.
fn lut256(key: usize) -> Pair {
    use std::sync::atomic::{AtomicU32, Ordering};
    static T: OnceLock<Vec<AtomicU32>> = OnceLock::new();
    let t = T.get_or_init(|| {
        (0..32 * 32 * 32)
            .map(|_| AtomicU32::new(u32::MAX))
            .collect()
    });
    let v = t[key].load(Ordering::Relaxed);
    if v != u32::MAX {
        return Pair {
            a: v as u8,
            b: (v >> 8) as u8,
            t: (v >> 16) as u8,
        };
    }
    let p = solve256(key);
    t[key].store(
        p.a as u32 | (p.b as u32) << 8 | (p.t as u32) << 16,
        Ordering::Relaxed,
    );
    p
}

/// The 16 ANSI colours are theme-dependent, so the mapping is by role rather
/// than by exact distance: low-chroma colours (walls, paste, glass) go to the
/// four neutrals by lightness; only clearly coloured things (sky, cloth,
/// rubber band, wood, mould) get a hue, matched in OKLab hue and lightness.
fn lut16() -> &'static [u8] {
    static T: OnceLock<Vec<u8>> = OnceLock::new();
    T.get_or_init(|| {
        let pal: Vec<Lab> = ANSI16_RGB
            .iter()
            .map(|&[r, g, b]| Lin::srgb(r, g, b).to_oklab())
            .collect();
        let neutrals = [0usize, 8, 7, 15];
        let mut t = vec![0u8; 32 * 32 * 32];
        for r in 0..32u32 {
            for g in 0..32u32 {
                for b in 0..32u32 {
                    let to8 = |v: u32| ((v * 255 + 15) / 31) as u8;
                    let lab = Lin::srgb(to8(r), to8(g), to8(b)).to_oklab();
                    let chroma = (lab.a * lab.a + lab.b * lab.b).sqrt();
                    let mut best = (f32::MAX, 0usize);
                    // cool blues (sky, gingham) keep their hue at lower chroma
                    let cut = if lab.b < -0.02 { 0.04 } else { 0.085 };
                    if chroma < cut || lab.l < 0.36 {
                        // neutral by lightness, with thresholds tuned so dark
                        // walls stay black and the starter reads white/grey
                        let l = lab.l;
                        let i = if l < 0.47 {
                            0
                        } else if l < 0.66 {
                            8
                        } else if l < 0.84 {
                            7
                        } else {
                            15
                        };
                        best.1 = i;
                    } else {
                        for (i, p) in pal.iter().enumerate() {
                            if neutrals.contains(&i) {
                                continue;
                            }
                            let pc = (p.a * p.a + p.b * p.b).sqrt();
                            let hue_d = 1.0 - (lab.a * p.a + lab.b * p.b) / (chroma * pc).max(1e-6);
                            let dl = lab.l - p.l;
                            let d = hue_d * 1.0 + dl * dl * 2.0;
                            if d < best.0 {
                                best = (d, i);
                            }
                        }
                    }
                    t[((r * 32 + g) * 32 + b) as usize] = best.1 as u8;
                }
            }
        }
        t
    })
}

#[inline]
fn lut_index(r: f32, g: f32, b: f32) -> usize {
    let q = |v: f32| ((v.clamp(0.0, 255.0) * 31.0 / 255.0) + 0.5) as usize;
    (q(r) * 32 + q(g)) * 32 + q(b)
}

/// Quantise one linear colour for a tier at pixel position (x, y) (used for
/// the dither pattern). Mono returns `Color::Reset`.
pub fn quantize(c: Lin, tier: ColorTier, x: usize, y: usize) -> Color {
    let t = c.tonemap();
    match tier {
        ColorTier::TrueColor => {
            // 6 bits per channel so near-identical cells diff as equal; a small
            // ordered dither hides the banding that would otherwise show.
            let d = bayer(x, y) * 4.0;
            let q = |v: f32| {
                let v = (encode_f(v) + d).clamp(0.0, 255.0) as u8;
                (v & 0xFC) | (v >> 6)
            };
            Color::Rgb(q(t.r), q(t.g), q(t.b))
        }
        ColorTier::Ansi256 => {
            // a small offset first breaks up the 5-bit lookup steps
            let d = bayer(y + 1, x + 2) * 6.0;
            let p = lut256(lut_index(
                encode_f(t.r) + d,
                encode_f(t.g) + d,
                encode_f(t.b) + d,
            ));
            let th = ((bayer(x, y) + 0.5) * 255.0) as u8;
            Color::Indexed(if p.t > th { p.b } else { p.a })
        }
        ColorTier::Ansi16 => {
            let i = lut16()[lut_index(encode_f(t.r), encode_f(t.g), encode_f(t.b))];
            ANSI16_COLORS[i as usize]
        }
        ColorTier::Mono => Color::Reset,
    }
}

/// Perceptual lightness 0..1 used by the mono tier.
#[inline]
fn lightness(c: Lin) -> f32 {
    c.tonemap().luma().max(0.0).cbrt()
}

/// Write the canvas into `area` of `buf` as half-block cells. The canvas is
/// read from its top-left corner; cells outside the canvas are left alone.
pub fn pack(canvas: &PixelCanvas, buf: &mut Buffer, area: Rect, tier: ColorTier) {
    let area = area.intersection(buf.area);
    let cols = (area.width as usize).min(canvas.width());
    let rows = (area.height as usize).min(canvas.height() / 2);
    for cy in 0..rows {
        for cx in 0..cols {
            let top = canvas.get(cx, cy * 2);
            let bot = canvas.get(cx, cy * 2 + 1);
            let cell = &mut buf[(area.x + cx as u16, area.y + cy as u16)];
            if tier == ColorTier::Mono {
                let (sym, m) = mono_cell(lightness(top), lightness(bot));
                cell.set_symbol(sym);
                cell.set_fg(Color::Reset);
                cell.set_bg(Color::Reset);
                cell.modifier = m;
                continue;
            }
            let ft = quantize(top, tier, cx, cy * 2);
            // identical pixels share a colour (and become a plain space), even
            // where the dither pattern would have nudged them apart
            let fb = if top.to_srgb8() == bot.to_srgb8() {
                ft
            } else {
                quantize(bot, tier, cx, cy * 2 + 1)
            };
            cell.modifier = Modifier::empty();
            if ft == fb {
                cell.set_symbol(" ");
                cell.set_fg(ft);
                cell.set_bg(fb);
            } else {
                cell.set_symbol(UPPER_HALF);
                cell.set_fg(ft);
                cell.set_bg(fb);
            }
        }
    }
}

/// Mono: shapes from density glyphs and half blocks on the default colours.
fn mono_cell(lt: f32, lb: f32) -> (&'static str, Modifier) {
    let level = |l: f32| ((l - 0.30) / 0.62 * 4.0).round().clamp(0.0, 4.0) as i32;
    let (a, b) = (level(lt), level(lb));
    if (a - b).abs() >= 2 {
        let hi = a.max(b);
        let m = if hi >= 4 {
            Modifier::BOLD
        } else {
            Modifier::empty()
        };
        return (if a > b { UPPER_HALF } else { LOWER_HALF }, m);
    }
    let avg = (lt + lb) * 0.5;
    match level(avg) {
        0 => (" ", Modifier::empty()),
        1 => (SHADE_LIGHT, Modifier::empty()),
        2 => (SHADE_MEDIUM, Modifier::empty()),
        3 => (SHADE_DARK, Modifier::empty()),
        _ => (FULL_BLOCK, Modifier::empty()),
    }
}

/// Decode a packed cell back into its (top, bottom) sRGB pixels, for image
/// dumps and tests. Text cells come back as their background colour.
pub fn cell_pixels(symbol: &str, fg: Color, bg: Color) -> ([u8; 3], [u8; 3]) {
    const MONO_FG: [u8; 3] = [216, 214, 206];
    const MONO_BG: [u8; 3] = [18, 18, 20];
    let f = color_rgb(fg, MONO_FG);
    let b = color_rgb(bg, MONO_BG);
    let mixc = |k: f32| -> [u8; 3] {
        [0, 1, 2].map(|i| (b[i] as f32 + (f[i] as f32 - b[i] as f32) * k).round() as u8)
    };
    match symbol {
        UPPER_HALF => (f, b),
        LOWER_HALF => (b, f),
        FULL_BLOCK => (f, f),
        SHADE_LIGHT => (mixc(0.25), mixc(0.25)),
        SHADE_MEDIUM => (mixc(0.5), mixc(0.5)),
        SHADE_DARK => (mixc(0.75), mixc(0.75)),
        _ => (b, b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xterm_palette_corners() {
        assert_eq!(xterm_rgb(16), [0, 0, 0]);
        assert_eq!(xterm_rgb(231), [255, 255, 255]);
        assert_eq!(xterm_rgb(196), [255, 0, 0]);
        assert_eq!(xterm_rgb(232), [8, 8, 8]);
        assert_eq!(xterm_rgb(255), [238, 238, 238]);
    }

    #[test]
    fn tiers_emit_their_own_colour_kinds() {
        let c = Lin::srgb(200, 120, 60);
        assert!(matches!(
            quantize(c, ColorTier::TrueColor, 0, 0),
            Color::Rgb(..)
        ));
        assert!(matches!(
            quantize(c, ColorTier::Ansi256, 0, 0),
            Color::Indexed(16..=255)
        ));
        assert!(ANSI16_COLORS.contains(&quantize(c, ColorTier::Ansi16, 0, 0)));
        assert_eq!(quantize(c, ColorTier::Mono, 0, 0), Color::Reset);
    }

    #[test]
    fn sixteen_colour_roles() {
        // pale starter reads white, a dark wall reads black, the cloth reads blue
        assert_eq!(
            quantize(Lin::srgb(232, 218, 186), ColorTier::Ansi16, 0, 0),
            Color::White
        );
        assert_eq!(
            quantize(Lin::hex(0x34423a), ColorTier::Ansi16, 0, 0),
            Color::Black
        );
        let blue = quantize(Lin::hex(0x2c4a86), ColorTier::Ansi16, 0, 0);
        assert!(matches!(blue, Color::Blue | Color::LightBlue), "{blue:?}");
        let red = quantize(Lin::hex(0xa63a2a), ColorTier::Ansi16, 0, 0);
        assert!(matches!(red, Color::Red | Color::LightRed), "{red:?}");
    }

    #[test]
    fn ansi256_dither_averages_to_the_source() {
        // over a 4x4 tile the mixed palette colours should land near the input
        let src = Lin::srgb(120, 84, 60);
        let mut acc = Lin::BLACK;
        for y in 0..4 {
            for x in 0..4 {
                if let Color::Indexed(i) = quantize(src, ColorTier::Ansi256, x, y) {
                    let [r, g, b] = xterm_rgb(i);
                    acc += Lin::srgb(r, g, b) * (1.0 / 16.0);
                }
            }
        }
        assert!(acc.to_oklab().dist2(src.to_oklab()).sqrt() < 0.05);
    }

    #[test]
    fn mono_shapes() {
        assert_eq!(mono_cell(0.0, 0.0).0, " ");
        assert_eq!(mono_cell(1.0, 1.0).0, FULL_BLOCK);
        assert_eq!(mono_cell(1.0, 0.0).0, UPPER_HALF);
        assert_eq!(mono_cell(0.0, 1.0).0, LOWER_HALF);
    }

    #[test]
    fn packing_round_trips_through_cell_pixels() {
        let mut c = PixelCanvas::new(2, 2);
        c.set(0, 0, Lin::srgb(255, 0, 0));
        c.set(0, 1, Lin::srgb(0, 0, 255));
        c.set(1, 0, Lin::srgb(10, 200, 10));
        c.set(1, 1, Lin::srgb(10, 200, 10));
        let mut buf = Buffer::empty(Rect::new(0, 0, 2, 1));
        let area = buf.area;
        pack(&c, &mut buf, area, ColorTier::TrueColor);
        let a = &buf[(0, 0)];
        let (top, bot) = cell_pixels(a.symbol(), a.fg, a.bg);
        assert!(top[0] > 240 && top[2] < 10, "{top:?}");
        assert!(bot[2] > 240 && bot[0] < 10, "{bot:?}");
        assert_eq!(buf[(1, 0)].symbol(), " ");
    }
}
