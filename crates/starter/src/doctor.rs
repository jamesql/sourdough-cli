//! Human-readable `starter doctor` report and glyph / colour test card.

use std::io::{self, Write};

use crate::detect::Detect;

/// Print the capability report. When `draw_card` is true (stdout is a TTY),
/// also print the colour and glyph test card.
pub fn print_report(detect: &Detect, draw_card: bool) -> io::Result<()> {
    let mut out = io::stdout();
    writeln!(out, "starter doctor")?;
    writeln!(out, "--------------")?;
    writeln!(
        out,
        "stdout tty:          {}",
        if detect.stdout_tty { "yes" } else { "no" }
    )?;
    writeln!(
        out,
        "stdin tty:           {}",
        if detect.stdin_tty { "yes" } else { "no" }
    )?;
    match (detect.cols, detect.rows) {
        (Some(c), Some(r)) => writeln!(out, "size:                {c}×{r}")?,
        _ => writeln!(out, "size:                unknown")?,
    }
    writeln!(out, "colour:              {}", detect.color.as_str())?;
    writeln!(out, "terminal:            {}", detect.terminal)?;
    writeln!(
        out,
        "synchronized output: {}",
        detect.synchronized_output.as_str()
    )?;
    writeln!(out, "background:          {}", detect.background.as_str())?;
    writeln!(
        out,
        "reduced motion:      {}",
        if detect.reduced_motion { "yes" } else { "no" }
    )?;

    if draw_card {
        writeln!(out)?;
        print_test_card(&mut out, detect.cols.unwrap_or(64))?;
    }

    Ok(())
}

fn print_test_card(out: &mut impl Write, cols: u16) -> io::Result<()> {
    let width = (cols as usize).saturating_sub(2).clamp(16, 72);

    writeln!(out, "test card")?;
    writeln!(out, "---------")?;

    writeln!(out, "truecolor gradient (half blocks):")?;
    write_truecolor_gradient(out, width)?;
    writeln!(out)?;

    writeln!(out, "256-colour gradient (half blocks):")?;
    write_256_gradient(out, width)?;
    writeln!(out)?;

    writeln!(out, "16 ANSI colours:")?;
    write_ansi16(out)?;
    writeln!(out)?;

    writeln!(out, "half blocks:  ▀ ▄ █ ▌ ▐")?;
    writeln!(out, "quadrants:    ▖▗▘▙▚▛▜▝▞▟")?;
    writeln!(out, "sextants:     🬀🬁🬂🬃🬄🬅🬆🬇🬈🬉🬊🬋🬌🬍🬎🬏")?;
    writeln!(out, "braille:      ⠁⠂⠄⡀⢀⠈⠐⠠⣀⣿")?;

    Ok(())
}

fn write_truecolor_gradient(out: &mut impl Write, width: usize) -> io::Result<()> {
    for row in 0..2 {
        for x in 0..width {
            let t0 = x as f64 / width as f64;
            let t1 = (x as f64 + 0.5) / width as f64;
            // Two pixel rows per text row: slight vertical shift so the band
            // shows two related hues stacked via ▀ (fg = top, bg = bottom).
            let (r0, g0, b0) = hsv_rgb(t0, 1.0, 1.0 - row as f64 * 0.15);
            let (r1, g1, b1) = hsv_rgb(t1, 1.0, 0.85 - row as f64 * 0.15);
            write!(out, "\x1b[38;2;{r0};{g0};{b0}m\x1b[48;2;{r1};{g1};{b1}m▀")?;
        }
        writeln!(out, "\x1b[0m")?;
    }
    Ok(())
}

fn write_256_gradient(out: &mut impl Write, width: usize) -> io::Result<()> {
    for row in 0..2 {
        for x in 0..width {
            let t0 = x as f64 / width as f64;
            let t1 = (x as f64 + 0.5) / width as f64;
            let (r0, g0, b0) = hsv_rgb(t0, 1.0, 1.0 - row as f64 * 0.15);
            let (r1, g1, b1) = hsv_rgb(t1, 1.0, 0.85 - row as f64 * 0.15);
            let fg = rgb_to_256(r0, g0, b0);
            let bg = rgb_to_256(r1, g1, b1);
            write!(out, "\x1b[38;5;{fg}m\x1b[48;5;{bg}m▀")?;
        }
        writeln!(out, "\x1b[0m")?;
    }
    Ok(())
}

fn write_ansi16(out: &mut impl Write) -> io::Result<()> {
    // Standard 0–7 then bright 8–15 as half-block pairs.
    for code in 0u8..8 {
        let fg = 30 + code;
        let bg = 40 + code;
        write!(out, "\x1b[{fg};{bg}m▀\x1b[0m")?;
    }
    write!(out, " ")?;
    for code in 0u8..8 {
        let fg = 90 + code;
        let bg = 100 + code;
        write!(out, "\x1b[{fg};{bg}m▀\x1b[0m")?;
    }
    writeln!(out)?;
    Ok(())
}

fn hsv_rgb(h: f64, s: f64, v: f64) -> (u8, u8, u8) {
    let h = h.fract().mul_add(6.0, 0.0);
    let i = h.floor();
    let f = h - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i as i32 % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    (
        (r * 255.0).round().clamp(0.0, 255.0) as u8,
        (g * 255.0).round().clamp(0.0, 255.0) as u8,
        (b * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

fn rgb_to_256(r: u8, g: u8, b: u8) -> u8 {
    // Nearest colour in the 6×6×6 colour cube (indices 16..231).
    let r6 = (u16::from(r) * 5 / 255) as u8;
    let g6 = (u16::from(g) * 5 / 255) as u8;
    let b6 = (u16::from(b) * 5 / 255) as u8;
    16 + 36 * r6 + 6 * g6 + b6
}
