//! Colour in linear light, sRGB transfer, and OKLab.
//!
//! All painting happens on [`Lin`] values (linear-light RGB, roughly 0..1, may
//! exceed 1 for additive light before tone mapping). Conversion to 8-bit sRGB
//! happens once, in the quantiser.

use std::ops::{Add, AddAssign, Mul, Sub};
use std::sync::OnceLock;

/// Linear-light RGB.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lin {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

/// OKLab coordinates (L roughly 0..1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

fn srgb_to_linear_f(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_f(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

const ENC_N: usize = 4096;

fn decode_table() -> &'static [f32; 256] {
    static T: OnceLock<[f32; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0.0; 256];
        for (i, v) in t.iter_mut().enumerate() {
            *v = srgb_to_linear_f(i as f32 / 255.0);
        }
        t
    })
}

/// Encode table indexed by sqrt(linear), which spends resolution in the darks.
fn encode_table() -> &'static [u8] {
    static T: OnceLock<Vec<u8>> = OnceLock::new();
    T.get_or_init(|| {
        (0..ENC_N)
            .map(|i| {
                let s = i as f32 / (ENC_N - 1) as f32;
                (linear_to_srgb_f(s * s) * 255.0 + 0.5).clamp(0.0, 255.0) as u8
            })
            .collect()
    })
}

/// sRGB byte to linear light.
#[inline]
pub fn decode8(v: u8) -> f32 {
    decode_table()[v as usize]
}

/// Linear light to sRGB byte (clamped).
#[inline]
pub fn encode8(v: f32) -> u8 {
    let s = v.clamp(0.0, 1.0).sqrt();
    encode_table()[(s * (ENC_N - 1) as f32 + 0.5) as usize]
}

/// Linear light to sRGB as a float 0..255 (unclamped below 1.0 is clamped), for dithering.
#[inline]
pub fn encode_f(v: f32) -> f32 {
    linear_to_srgb_f(v.clamp(0.0, 1.0)) * 255.0
}

impl Lin {
    pub const BLACK: Lin = Lin::new(0.0, 0.0, 0.0);
    pub const WHITE: Lin = Lin::new(1.0, 1.0, 1.0);

    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b }
    }

    pub const fn gray(v: f32) -> Self {
        Self::new(v, v, v)
    }

    /// From 8-bit sRGB.
    pub fn srgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(decode8(r), decode8(g), decode8(b))
    }

    /// From a 0xRRGGBB sRGB literal.
    pub fn hex(v: u32) -> Self {
        Self::srgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    pub fn from_rgb(c: sourdough_sim::Rgb) -> Self {
        Self::srgb(c.0, c.1, c.2)
    }

    /// To 8-bit sRGB with a soft shoulder above 0.85 so additive light rolls off.
    pub fn to_srgb8(self) -> [u8; 3] {
        let t = self.tonemap();
        [encode8(t.r), encode8(t.g), encode8(t.b)]
    }

    /// Soft-clip highlights: identity below 0.85, smooth approach to 1.0 above.
    #[inline]
    pub fn tonemap(self) -> Lin {
        #[inline]
        fn f(x: f32) -> f32 {
            const K: f32 = 0.85;
            if x <= K {
                x.max(0.0)
            } else {
                let d = x - K;
                K + (1.0 - K) * (d / (d + (1.0 - K)))
            }
        }
        Lin::new(f(self.r), f(self.g), f(self.b))
    }

    #[inline]
    pub fn lerp(self, o: Lin, t: f32) -> Lin {
        Lin::new(
            self.r + (o.r - self.r) * t,
            self.g + (o.g - self.g) * t,
            self.b + (o.b - self.b) * t,
        )
    }

    /// Perceptual interpolation through OKLab.
    pub fn mix(self, o: Lin, t: f32) -> Lin {
        let a = self.to_oklab();
        let b = o.to_oklab();
        Lab {
            l: a.l + (b.l - a.l) * t,
            a: a.a + (b.a - a.a) * t,
            b: a.b + (b.b - a.b) * t,
        }
        .to_lin()
    }

    #[inline]
    pub fn luma(self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    #[inline]
    pub fn max_c(self) -> f32 {
        self.r.max(self.g).max(self.b)
    }

    /// Scale saturation around the luma (0 = grey, 1 = unchanged).
    pub fn saturate(self, k: f32) -> Lin {
        let y = self.luma();
        Lin::gray(y).lerp(self, k)
    }

    pub fn to_oklab(self) -> Lab {
        let (r, g, b) = (self.r.max(0.0), self.g.max(0.0), self.b.max(0.0));
        let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
        let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
        let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;
        let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
        Lab {
            l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        }
    }
}

impl Lab {
    pub fn to_lin(self) -> Lin {
        let l = self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b;
        let m = self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b;
        let s = self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b;
        let (l, m, s) = (l * l * l, m * m * m, s * s * s);
        Lin::new(
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        )
    }

    #[inline]
    pub fn dist2(self, o: Lab) -> f32 {
        let (dl, da, db) = (self.l - o.l, self.a - o.a, self.b - o.b);
        dl * dl + da * da + db * db
    }
}

impl Add for Lin {
    type Output = Lin;
    #[inline]
    fn add(self, o: Lin) -> Lin {
        Lin::new(self.r + o.r, self.g + o.g, self.b + o.b)
    }
}

impl Sub for Lin {
    type Output = Lin;
    #[inline]
    fn sub(self, o: Lin) -> Lin {
        Lin::new(self.r - o.r, self.g - o.g, self.b - o.b)
    }
}

impl AddAssign for Lin {
    #[inline]
    fn add_assign(&mut self, o: Lin) {
        self.r += o.r;
        self.g += o.g;
        self.b += o.b;
    }
}

impl Mul<f32> for Lin {
    type Output = Lin;
    #[inline]
    fn mul(self, k: f32) -> Lin {
        Lin::new(self.r * k, self.g * k, self.b * k)
    }
}

impl Mul<Lin> for Lin {
    type Output = Lin;
    #[inline]
    fn mul(self, o: Lin) -> Lin {
        Lin::new(self.r * o.r, self.g * o.g, self.b * o.b)
    }
}

/// Multi-stop gradient interpolated in OKLab, sampled into a lookup table.
#[derive(Clone, Debug)]
pub struct Gradient {
    lut: Vec<Lin>,
}

impl Gradient {
    /// `stops` are (position 0..1, colour), sorted by position.
    pub fn new(stops: &[(f32, Lin)]) -> Self {
        const N: usize = 64;
        let mut lut = Vec::with_capacity(N);
        for i in 0..N {
            let t = i as f32 / (N - 1) as f32;
            lut.push(sample_stops(stops, t));
        }
        Self { lut }
    }

    #[inline]
    pub fn at(&self, t: f32) -> Lin {
        let n = self.lut.len() - 1;
        let f = t.clamp(0.0, 1.0) * n as f32;
        let i = (f as usize).min(n - 1);
        self.lut[i].lerp(self.lut[i + 1], f - i as f32)
    }
}

fn sample_stops(stops: &[(f32, Lin)], t: f32) -> Lin {
    match stops {
        [] => Lin::BLACK,
        [(_, c)] => *c,
        _ => {
            if t <= stops[0].0 {
                return stops[0].1;
            }
            for w in stops.windows(2) {
                let (p0, c0) = w[0];
                let (p1, c1) = w[1];
                if t <= p1 {
                    let k = if p1 > p0 { (t - p0) / (p1 - p0) } else { 1.0 };
                    return c0.mix(c1, k);
                }
            }
            stops[stops.len() - 1].1
        }
    }
}

#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_roundtrip() {
        for v in [0u8, 1, 17, 64, 128, 200, 254, 255] {
            let l = decode8(v);
            assert_eq!(encode8(l), v, "value {v}");
        }
    }

    #[test]
    fn oklab_roundtrip() {
        let c = Lin::srgb(200, 120, 40);
        let back = c.to_oklab().to_lin();
        assert!((c.r - back.r).abs() < 1e-3);
        assert!((c.g - back.g).abs() < 1e-3);
        assert!((c.b - back.b).abs() < 1e-3);
    }
}
