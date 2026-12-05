//! A ratatui buffer as RGB pixels, for looking at composed frames without a
//! terminal (tests and `examples/frame.rs` write them out as PNG).
//!
//! Each cell becomes `s` x `2s` pixels. Half-block cells become two square
//! canvas pixels; text cells are drawn with a small 5x7 bitmap font and box
//! drawing characters as lines, so panels and labels stay readable.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use sourdough_render::quantize::cell_pixels;

pub struct Image {
    pub w: usize,
    pub h: usize,
    /// RGB, row-major.
    pub px: Vec<u8>,
}

impl Image {
    fn new(w: usize, h: usize) -> Image {
        Image {
            w,
            h,
            px: vec![0; w * h * 3],
        }
    }

    fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, c: [u8; 3]) {
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                let i = (yy * self.w + xx) * 3;
                self.px[i..i + 3].copy_from_slice(&c);
            }
        }
    }
}

/// The terminal's own colours when a cell asks for the default.
const TERM_FG: [u8; 3] = [214, 210, 200];
const TERM_BG: [u8; 3] = [24, 24, 28];

fn rgb(c: Color, default: [u8; 3]) -> [u8; 3] {
    match c {
        Color::Reset => default,
        Color::Rgb(r, g, b) => [r, g, b],
        other => {
            // Named and indexed colours: let the renderer's mapping decide.
            let (top, _) = cell_pixels("\u{2580}", other, Color::Reset);
            top
        }
    }
}

/// Renders `buf` to pixels at `scale` (cell = scale x 2*scale).
pub fn buffer_image(buf: &Buffer, scale: usize) -> Image {
    let s = scale.max(6);
    let area = buf.area;
    let mut img = Image::new(area.width as usize * s, area.height as usize * s * 2);
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buf[(area.x + x, area.y + y)];
            let sym = cell.symbol();
            let (px, py) = (x as usize * s, y as usize * s * 2);
            let mut fg = rgb(cell.fg, TERM_FG);
            let mut bg = rgb(cell.bg, TERM_BG);
            if cell.modifier.contains(Modifier::REVERSED) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if cell.modifier.contains(Modifier::DIM) {
                fg = [
                    fg[0] / 2 + bg[0] / 2,
                    fg[1] / 2 + bg[1] / 2,
                    fg[2] / 2 + bg[2] / 2,
                ];
            }
            match sym {
                "\u{2580}" | "\u{2584}" | "\u{2588}" | " " | "" => {
                    let (top, bot) = match sym {
                        "\u{2580}" => (fg, bg),
                        "\u{2584}" => (bg, fg),
                        "\u{2588}" => (fg, fg),
                        _ => (bg, bg),
                    };
                    img.rect(px, py, s, s, top);
                    img.rect(px, py + s, s, s, bot);
                }
                _ => {
                    img.rect(px, py, s, 2 * s, bg);
                    let ch = sym.chars().next().unwrap_or(' ');
                    if !draw_box(&mut img, px, py, s, ch, fg)
                        && !draw_shade(&mut img, px, py, s, ch, fg, bg)
                        && !draw_quad(&mut img, px, py, s, ch, fg)
                    {
                        draw_glyph(&mut img, px, py, s, ch, fg);
                    }
                }
            }
        }
    }
    img
}

fn draw_shade(
    img: &mut Image,
    x: usize,
    y: usize,
    s: usize,
    c: char,
    fg: [u8; 3],
    bg: [u8; 3],
) -> bool {
    let k = match c {
        '\u{2591}' => 0.25,
        '\u{2592}' => 0.5,
        '\u{2593}' => 0.75,
        _ => return false,
    };
    let mix = |a: u8, b: u8| (a as f32 * k + b as f32 * (1.0 - k)) as u8;
    img.rect(
        x,
        y,
        s,
        2 * s,
        [mix(fg[0], bg[0]), mix(fg[1], bg[1]), mix(fg[2], bg[2])],
    );
    true
}

/// Quadrant and half-column block glyphs: (upper left, upper right, lower left, lower right).
fn draw_quad(img: &mut Image, x: usize, y: usize, s: usize, c: char, col: [u8; 3]) -> bool {
    let q = match c {
        '\u{2596}' => [false, false, true, false],
        '\u{2597}' => [false, false, false, true],
        '\u{2598}' => [true, false, false, false],
        '\u{2599}' => [true, false, true, true],
        '\u{259a}' => [true, false, false, true],
        '\u{259b}' => [true, true, true, false],
        '\u{259c}' => [true, true, false, true],
        '\u{259d}' => [false, true, false, false],
        '\u{259e}' => [false, true, true, false],
        '\u{259f}' => [false, true, true, true],
        '\u{258c}' => [true, false, true, false],
        '\u{2590}' => [false, true, false, true],
        _ => return false,
    };
    let h = s / 2;
    for (i, on) in q.iter().enumerate() {
        if *on {
            img.rect(x + (i % 2) * h, y + (i / 2) * s, s - (i % 2) * h, s, col);
        }
    }
    true
}

/// Box-drawing characters as lines through the middle of the cell.
fn draw_box(img: &mut Image, x: usize, y: usize, s: usize, c: char, col: [u8; 3]) -> bool {
    let (l, r, u, d) = match c {
        '\u{2500}' | '\u{2501}' => (true, true, false, false),
        '\u{2502}' | '\u{2503}' => (false, false, true, true),
        '\u{256d}' | '\u{250c}' => (false, true, false, true),
        '\u{256e}' | '\u{2510}' => (true, false, false, true),
        '\u{2570}' | '\u{2514}' => (false, true, true, false),
        '\u{256f}' | '\u{2518}' => (true, false, true, false),
        _ => return false,
    };
    let t = (s / 4).max(2);
    let (cx, cy) = (x + s / 2 - t / 2, y + s - t / 2);
    if l {
        img.rect(x, cy, s / 2 + t, t, col);
    }
    if r {
        img.rect(cx, cy, s - (cx - x), t, col);
    }
    if u {
        img.rect(cx, y, t, s + t, col);
    }
    if d {
        img.rect(cx, cy, t, 2 * s - (cy - y), col);
    }
    true
}

fn draw_glyph(img: &mut Image, x: usize, y: usize, s: usize, c: char, col: [u8; 3]) {
    let rows = glyph(c);
    let u = (s / 6).max(1);
    let gx = x + s.saturating_sub(5 * u) / 2;
    let gy = y + (2 * s).saturating_sub(7 * u) / 2;
    for (ry, row) in rows.iter().enumerate() {
        for rx in 0..5 {
            if row & (1 << (4 - rx)) != 0 {
                img.rect(gx + rx * u, gy + ry * u, u, u, col);
            }
        }
    }
}

const fn g(r: [u8; 7]) -> [u8; 7] {
    r
}

/// A 5x7 font: each row is five bits, high bit on the left.
fn glyph(c: char) -> [u8; 7] {
    match c {
        'A' => g([14, 17, 17, 31, 17, 17, 17]),
        'B' => g([30, 17, 17, 30, 17, 17, 30]),
        'C' => g([14, 17, 16, 16, 16, 17, 14]),
        'D' => g([30, 17, 17, 17, 17, 17, 30]),
        'E' => g([31, 16, 16, 30, 16, 16, 31]),
        'F' => g([31, 16, 16, 30, 16, 16, 16]),
        'G' => g([14, 17, 16, 23, 17, 17, 15]),
        'H' => g([17, 17, 17, 31, 17, 17, 17]),
        'I' => g([14, 4, 4, 4, 4, 4, 14]),
        'J' => g([7, 2, 2, 2, 2, 18, 12]),
        'K' => g([17, 18, 20, 24, 20, 18, 17]),
        'L' => g([16, 16, 16, 16, 16, 16, 31]),
        'M' => g([17, 27, 21, 21, 17, 17, 17]),
        'N' => g([17, 17, 25, 21, 19, 17, 17]),
        'O' => g([14, 17, 17, 17, 17, 17, 14]),
        'P' => g([30, 17, 17, 30, 16, 16, 16]),
        'Q' => g([14, 17, 17, 17, 21, 18, 13]),
        'R' => g([30, 17, 17, 30, 20, 18, 17]),
        'S' => g([15, 16, 16, 14, 1, 1, 30]),
        'T' => g([31, 4, 4, 4, 4, 4, 4]),
        'U' => g([17, 17, 17, 17, 17, 17, 14]),
        'V' => g([17, 17, 17, 17, 17, 10, 4]),
        'W' => g([17, 17, 17, 21, 21, 21, 10]),
        'X' => g([17, 17, 10, 4, 10, 17, 17]),
        'Y' => g([17, 17, 10, 4, 4, 4, 4]),
        'Z' => g([31, 1, 2, 4, 8, 16, 31]),
        'a' => g([0, 0, 14, 1, 15, 17, 15]),
        'b' => g([16, 16, 22, 25, 17, 17, 30]),
        'c' => g([0, 0, 14, 16, 16, 17, 14]),
        'd' => g([1, 1, 13, 19, 17, 17, 15]),
        'e' => g([0, 0, 14, 17, 31, 16, 14]),
        'f' => g([6, 9, 8, 28, 8, 8, 8]),
        'g' => g([0, 15, 17, 17, 15, 1, 14]),
        'h' => g([16, 16, 22, 25, 17, 17, 17]),
        'i' => g([4, 0, 12, 4, 4, 4, 14]),
        'j' => g([2, 0, 6, 2, 2, 18, 12]),
        'k' => g([16, 16, 18, 20, 24, 20, 18]),
        'l' => g([12, 4, 4, 4, 4, 4, 14]),
        'm' => g([0, 0, 26, 21, 21, 17, 17]),
        'n' => g([0, 0, 22, 25, 17, 17, 17]),
        'o' => g([0, 0, 14, 17, 17, 17, 14]),
        'p' => g([0, 0, 30, 17, 30, 16, 16]),
        'q' => g([0, 0, 13, 19, 15, 1, 1]),
        'r' => g([0, 0, 22, 25, 16, 16, 16]),
        's' => g([0, 0, 14, 16, 14, 1, 30]),
        't' => g([8, 8, 28, 8, 8, 9, 6]),
        'u' => g([0, 0, 17, 17, 17, 19, 13]),
        'v' => g([0, 0, 17, 17, 17, 10, 4]),
        'w' => g([0, 0, 17, 17, 21, 21, 10]),
        'x' => g([0, 0, 17, 10, 4, 10, 17]),
        'y' => g([0, 0, 17, 17, 15, 1, 14]),
        'z' => g([0, 0, 31, 2, 4, 8, 31]),
        '0' => g([14, 17, 19, 21, 25, 17, 14]),
        '1' => g([4, 12, 4, 4, 4, 4, 14]),
        '2' => g([14, 17, 1, 2, 4, 8, 31]),
        '3' => g([31, 2, 4, 2, 1, 17, 14]),
        '4' => g([2, 6, 10, 18, 31, 2, 2]),
        '5' => g([31, 16, 30, 1, 1, 17, 14]),
        '6' => g([6, 8, 16, 30, 17, 17, 14]),
        '7' => g([31, 1, 2, 4, 8, 8, 8]),
        '8' => g([14, 17, 17, 14, 17, 17, 14]),
        '9' => g([14, 17, 17, 15, 1, 2, 12]),
        '.' => g([0, 0, 0, 0, 0, 12, 12]),
        ',' => g([0, 0, 0, 0, 12, 4, 8]),
        ':' => g([0, 12, 12, 0, 12, 12, 0]),
        ';' => g([0, 12, 12, 0, 12, 4, 8]),
        '!' => g([4, 4, 4, 4, 4, 0, 4]),
        '?' => g([14, 17, 1, 2, 4, 0, 4]),
        '-' | '\u{2013}' | '\u{2014}' => g([0, 0, 0, 31, 0, 0, 0]),
        '+' => g([0, 4, 4, 31, 4, 4, 0]),
        '/' => g([0, 1, 2, 4, 8, 16, 0]),
        '(' => g([2, 4, 8, 8, 8, 4, 2]),
        ')' => g([8, 4, 2, 2, 2, 4, 8]),
        '[' => g([14, 8, 8, 8, 8, 8, 14]),
        ']' => g([14, 2, 2, 2, 2, 2, 14]),
        '\'' | '\u{2019}' | '\u{2018}' => g([12, 4, 8, 0, 0, 0, 0]),
        '"' | '\u{201c}' | '\u{201d}' => g([10, 10, 10, 0, 0, 0, 0]),
        '%' => g([24, 25, 2, 4, 8, 19, 3]),
        '_' => g([0, 0, 0, 0, 0, 0, 31]),
        '<' => g([2, 4, 8, 16, 8, 4, 2]),
        '>' => g([8, 4, 2, 1, 2, 4, 8]),
        '=' => g([0, 0, 31, 0, 31, 0, 0]),
        '*' => g([0, 4, 21, 14, 21, 4, 0]),
        '#' => g([10, 10, 31, 10, 31, 10, 10]),
        '&' => g([12, 18, 20, 8, 21, 18, 13]),
        '\u{b7}' | '\u{2022}' | '\u{25cf}' => g([0, 0, 0, 12, 12, 0, 0]),
        '\u{b0}' => g([12, 18, 18, 12, 0, 0, 0]),
        '\u{2026}' => g([0, 0, 0, 0, 0, 0, 21]),
        '\u{25b0}' => g([0, 0, 15, 31, 30, 0, 0]),
        '\u{25b1}' => g([0, 0, 15, 17, 30, 0, 0]),
        ' ' => g([0; 7]),
        c if c.is_ascii_lowercase() => glyph(c.to_ascii_uppercase()),
        // Anything else (the renderer's quadrant glyphs and the like): a mid-grey blob.
        _ => g([0, 14, 14, 14, 14, 14, 0]),
    }
}
