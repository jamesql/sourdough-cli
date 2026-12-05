//! Small, fast, deterministic noise: hashing, 2D gradient noise, fBm and Worley.
//! Self-contained so frames are bit-for-bit reproducible across platforms.

#[inline]
pub fn hash2(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    h
}

/// Hash to 0..1.
#[inline]
pub fn hash01(x: i32, y: i32, seed: u32) -> f32 {
    (hash2(x, y, seed) >> 8) as f32 / (1u32 << 24) as f32
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn grad(h: u32, x: f32, y: f32) -> f32 {
    // 8 gradient directions
    match h & 7 {
        0 => x + y,
        1 => x - y,
        2 => -x + y,
        3 => -x - y,
        4 => x * 1.414,
        5 => -x * 1.414,
        6 => y * 1.414,
        _ => -y * 1.414,
    }
}

/// 2D gradient noise, roughly -1..1.
pub fn noise2(x: f32, y: f32, seed: u32) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let (fx, fy) = (x - xi, y - yi);
    let (ix, iy) = (xi as i32, yi as i32);
    let u = fade(fx);
    let v = fade(fy);
    let n00 = grad(hash2(ix, iy, seed), fx, fy);
    let n10 = grad(hash2(ix + 1, iy, seed), fx - 1.0, fy);
    let n01 = grad(hash2(ix, iy + 1, seed), fx, fy - 1.0);
    let n11 = grad(hash2(ix + 1, iy + 1, seed), fx - 1.0, fy - 1.0);
    let a = n00 + (n10 - n00) * u;
    let b = n01 + (n11 - n01) * u;
    (a + (b - a) * v) * 0.7
}

/// Fractal Brownian motion of [`noise2`], roughly -1..1.
pub fn fbm(x: f32, y: f32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut f = 1.0;
    let mut norm = 0.0;
    for o in 0..octaves {
        sum += amp * noise2(x * f, y * f, seed.wrapping_add(o * 101));
        norm += amp;
        amp *= 0.5;
        f *= 2.03;
    }
    sum / norm
}

/// Result of a Worley lookup.
#[derive(Clone, Copy, Debug)]
pub struct Worley {
    /// Distance to the nearest feature point (in cell units).
    pub f1: f32,
    /// Offset from the feature point to the sample (sample - feature).
    pub dx: f32,
    pub dy: f32,
    /// Hash of the winning cell, for per-feature randomness.
    pub id: u32,
}

/// Cellular noise: nearest jittered feature point.
pub fn worley(x: f32, y: f32, seed: u32) -> Worley {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let mut best = Worley {
        f1: f32::MAX,
        dx: 0.0,
        dy: 0.0,
        id: 0,
    };
    for oy in -1..=1 {
        for ox in -1..=1 {
            let cx = xi + ox;
            let cy = yi + oy;
            let h = hash2(cx, cy, seed);
            let px = cx as f32 + (h & 0xffff) as f32 / 65536.0;
            let py = cy as f32 + (h >> 16) as f32 / 65536.0;
            let dx = x - px;
            let dy = y - py;
            let d = dx * dx + dy * dy;
            if d < best.f1 {
                best = Worley {
                    f1: d,
                    dx,
                    dy,
                    id: hash2(cx, cy, seed ^ 0x9e37_79b9),
                };
            }
        }
    }
    best.f1 = best.f1.sqrt();
    best
}
