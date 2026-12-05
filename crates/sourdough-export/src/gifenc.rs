//! Animated GIF encoding with one fixed global palette per file.
//!
//! A single palette for every frame keeps colours from flickering between
//! frames and lets unchanged pixels be skipped: each frame after the first
//! stores only the rectangle that changed, with untouched pixels inside it
//! marked transparent. Identical consecutive frames merge into one longer
//! frame. Everything is deterministic: no hashing order or randomness
//! reaches the output.

use std::collections::HashMap;

use gif::{DisposalMethod, Encoder, Frame, Repeat};

use crate::ExportError;
use crate::raster::{Image, Rgb8};

/// One frame and how long it shows, in hundredths of a second.
#[derive(Clone, Debug)]
pub struct GifFrame {
    pub image: Image,
    pub delay_cs: u16,
}

/// How to build the palette and map pixels onto it.
#[derive(Clone, Debug)]
pub struct GifOptions {
    /// Colours that must appear exactly (text, borders, backgrounds).
    pub pinned: Vec<Rgb8>,
    /// Ordered dither strength in 8-bit sRGB steps; 0 turns it off.
    pub dither: f32,
    /// Sample at most this many frames when building the palette.
    pub palette_frames: usize,
}

impl Default for GifOptions {
    fn default() -> Self {
        Self {
            pinned: Vec::new(),
            dither: 0.0,
            palette_frames: 48,
        }
    }
}

/// Index 255 is kept free for transparency.
const TRANSPARENT: u8 = 255;
const MAX_COLOURS: usize = 255;
/// Channel weights for distances and box splitting: green matters most to
/// the eye, blue least.
const W: [f32; 3] = [0.95, 1.25, 0.7];

const BAYER4: [[f32; 4]; 4] = [
    [0.0, 8.0, 2.0, 10.0],
    [12.0, 4.0, 14.0, 6.0],
    [3.0, 11.0, 1.0, 9.0],
    [15.0, 7.0, 13.0, 5.0],
];

#[derive(Clone, Copy)]
struct Entry {
    c: [f32; 3],
    n: f32,
}

/// Median-cut palette of at most `MAX_COLOURS` colours, pinned colours first.
pub fn build_palette(frames: &[&Image], pinned: &[Rgb8]) -> Vec<Rgb8> {
    // 6 bits per channel histogram with exact means per bucket
    const B: usize = 1 << 18;
    let mut count = vec![0u32; B];
    let mut sum = vec![[0u64; 3]; B];
    for img in frames {
        for p in img.px.chunks_exact(3) {
            let k =
                ((p[0] as usize >> 2) << 12) | ((p[1] as usize >> 2) << 6) | (p[2] as usize >> 2);
            count[k] += 1;
            sum[k][0] += p[0] as u64;
            sum[k][1] += p[1] as u64;
            sum[k][2] += p[2] as u64;
        }
    }
    let mut entries: Vec<Entry> = Vec::new();
    for k in 0..B {
        let n = count[k];
        if n > 0 {
            let s = sum[k];
            entries.push(Entry {
                c: [
                    s[0] as f32 / n as f32,
                    s[1] as f32 / n as f32,
                    s[2] as f32 / n as f32,
                ],
                // soften the dominance of huge flat areas so small details
                // (highlights, text) still get colours of their own
                n: (n as f32).powf(0.7),
            });
        }
    }
    let mut pinned_out: Vec<Rgb8> = Vec::new();
    for &p in pinned {
        if !pinned_out.contains(&p) && pinned_out.len() < MAX_COLOURS / 4 {
            pinned_out.push(p);
        }
    }
    let target = MAX_COLOURS - pinned_out.len();
    let mut boxes: Vec<(usize, usize, f32)> = Vec::new();
    if !entries.is_empty() {
        let len = entries.len();
        boxes.push((0, len, sse(&entries[0..len])));
    }
    while boxes.len() < target {
        // split the box with the most weighted error
        let mut best: Option<usize> = None;
        for (i, b) in boxes.iter().enumerate() {
            if b.1 - b.0 >= 2 && best.is_none_or(|j| b.2 > boxes[j].2) {
                best = Some(i);
            }
        }
        let Some(i) = best else { break };
        let (s, e, _) = boxes[i];
        if boxes[i].2 <= 0.0 {
            break;
        }
        let slice = &mut entries[s..e];
        let ch = widest_channel(slice);
        slice.sort_by(|a, b| a.c[ch].total_cmp(&b.c[ch]).then(a.n.total_cmp(&b.n)));
        let total: f32 = slice.iter().map(|e| e.n).sum();
        let mut acc = 0.0;
        let mut cut = 1;
        for (j, en) in slice.iter().enumerate() {
            acc += en.n;
            if acc >= total * 0.5 {
                cut = (j + 1).clamp(1, slice.len() - 1);
                break;
            }
        }
        let m = s + cut;
        let a = (s, m, sse(&entries[s..m]));
        let b = (m, e, sse(&entries[m..e]));
        boxes[i] = a;
        boxes.push(b);
    }
    let mut pal = pinned_out;
    for (s, e, _) in boxes {
        let sl = &entries[s..e];
        let n: f32 = sl.iter().map(|e| e.n).sum();
        let mut c = [0.0f32; 3];
        for en in sl {
            for (k, v) in c.iter_mut().enumerate() {
                *v += en.c[k] * en.n;
            }
        }
        let col = [0, 1, 2].map(|k| (c[k] / n.max(1e-6)).round().clamp(0.0, 255.0) as u8);
        if !pal.contains(&col) {
            pal.push(col);
        }
    }
    if pal.is_empty() {
        pal.push([0, 0, 0]);
    }
    pal
}

fn widest_channel(sl: &[Entry]) -> usize {
    let mut best = (0, -1.0f32);
    for (ch, w) in W.iter().enumerate() {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for e in sl {
            lo = lo.min(e.c[ch]);
            hi = hi.max(e.c[ch]);
        }
        let r = (hi - lo) * w;
        if r > best.1 {
            best = (ch, r);
        }
    }
    best.0
}

fn sse(sl: &[Entry]) -> f32 {
    let n: f32 = sl.iter().map(|e| e.n).sum();
    if n <= 0.0 {
        return 0.0;
    }
    let mut mean = [0.0f32; 3];
    for e in sl {
        for (k, m) in mean.iter_mut().enumerate() {
            *m += e.c[k] * e.n;
        }
    }
    for m in &mut mean {
        *m /= n;
    }
    let mut s = 0.0;
    for e in sl {
        for k in 0..3 {
            let d = (e.c[k] - mean[k]) * W[k];
            s += d * d * e.n;
        }
    }
    s
}

/// Maps colours to palette indices, remembering answers.
pub struct Mapper {
    pal: Vec<Rgb8>,
    cache: HashMap<u32, u8>,
    dither: f32,
}

impl Mapper {
    pub fn new(pal: Vec<Rgb8>, dither: f32) -> Self {
        Self {
            pal,
            cache: HashMap::new(),
            dither,
        }
    }

    fn nearest(&mut self, c: Rgb8) -> u8 {
        let key = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32;
        if let Some(&i) = self.cache.get(&key) {
            return i;
        }
        let mut best = (0usize, f32::MAX);
        for (i, p) in self.pal.iter().enumerate() {
            let mut d = 0.0;
            for k in 0..3 {
                let v = (c[k] as f32 - p[k] as f32) * W[k];
                d += v * v;
            }
            if d < best.1 {
                best = (i, d);
            }
        }
        let i = best.0 as u8;
        self.cache.insert(key, i);
        i
    }

    /// Palette indices for a whole image.
    pub fn map(&mut self, img: &Image) -> Vec<u8> {
        let mut out = Vec::with_capacity(img.w * img.h);
        for y in 0..img.h {
            for x in 0..img.w {
                let p = img.get(x, y);
                let c = if self.dither > 0.0 {
                    let d = (BAYER4[y & 3][x & 3] / 16.0 - 0.47) * self.dither;
                    p.map(|v| (v as f32 + d).round().clamp(0.0, 255.0) as u8)
                } else {
                    p
                };
                out.push(self.nearest(c));
            }
        }
        out
    }

    pub fn palette(&self) -> &[Rgb8] {
        &self.pal
    }
}

/// Encode frames (all the same size) as a looping GIF.
pub fn encode(frames: &[GifFrame], opts: &GifOptions) -> Result<Vec<u8>, ExportError> {
    let Some(first) = frames.first() else {
        return Err(ExportError::Encode("no frames".into()));
    };
    let (w, h) = (first.image.w, first.image.h);
    if w == 0 || h == 0 || w > u16::MAX as usize || h > u16::MAX as usize {
        return Err(ExportError::Encode(format!("bad GIF size {w}x{h}")));
    }
    if frames.iter().any(|f| f.image.w != w || f.image.h != h) {
        return Err(ExportError::Encode("frames differ in size".into()));
    }
    let step = frames.len().div_ceil(opts.palette_frames.max(1)).max(1);
    let sample: Vec<&Image> = frames.iter().step_by(step).map(|f| &f.image).collect();
    let pal = build_palette(&sample, &opts.pinned);
    let mut mapper = Mapper::new(pal, opts.dither);

    let mut flat = Vec::with_capacity(256 * 3);
    for c in mapper.palette() {
        flat.extend_from_slice(c);
    }
    flat.resize(256 * 3, 0);

    let mut out = Vec::new();
    {
        let enc_err = |e: gif::EncodingError| ExportError::Encode(e.to_string());
        let mut enc = Encoder::new(&mut out, w as u16, h as u16, &flat).map_err(enc_err)?;
        enc.set_repeat(Repeat::Infinite).map_err(enc_err)?;

        let mut prev: Option<Vec<u8>> = None;
        let mut pending: Option<Frame<'static>> = None;
        for f in frames {
            let idx = mapper.map(&f.image);
            let frame = match &prev {
                None => Some(Frame {
                    width: w as u16,
                    height: h as u16,
                    buffer: idx.clone().into(),
                    delay: f.delay_cs,
                    dispose: DisposalMethod::Keep,
                    ..Frame::default()
                }),
                Some(p) => diff_frame(p, &idx, w, h, f.delay_cs),
            };
            match frame {
                Some(fr) => {
                    if let Some(done) = pending.take() {
                        enc.write_frame(&done).map_err(enc_err)?;
                    }
                    pending = Some(fr);
                }
                None => {
                    // nothing changed: show the previous frame for longer
                    if let Some(p) = pending.as_mut() {
                        p.delay = p.delay.saturating_add(f.delay_cs);
                    }
                }
            }
            prev = Some(idx);
        }
        if let Some(done) = pending.take() {
            enc.write_frame(&done).map_err(enc_err)?;
        }
    }
    Ok(out)
}

/// The changed rectangle between two indexed frames, unchanged pixels
/// inside it transparent; `None` when nothing changed.
fn diff_frame(prev: &[u8], cur: &[u8], w: usize, h: usize, delay: u16) -> Option<Frame<'static>> {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            if prev[row + x] != cur[row + x] {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    if x0 > x1 {
        return None;
    }
    let (fw, fh) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut buf = Vec::with_capacity(fw * fh);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let i = y * w + x;
            buf.push(if prev[i] == cur[i] {
                TRANSPARENT
            } else {
                cur[i]
            });
        }
    }
    Some(Frame {
        left: x0 as u16,
        top: y0 as u16,
        width: fw as u16,
        height: fh as u16,
        buffer: buf.into(),
        delay,
        dispose: DisposalMethod::Keep,
        transparent: Some(TRANSPARENT),
        ..Frame::default()
    })
}
