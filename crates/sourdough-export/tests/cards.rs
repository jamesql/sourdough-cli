//! Every card format for every preset loaf.

use sourdough_export::card::{CARD_COLS, image_size};
use sourdough_export::{CardFormat, CardOptions, render_card};
use sourdough_render::ColorTier;
use sourdough_render::loaf_presets::{self, LoafPreset};

fn opts() -> CardOptions {
    CardOptions {
        loaf_number: Some(12),
        code: Some("SD1-7KQ2-M9XA".into()),
        ..CardOptions::default()
    }
}

/// Smaller images keep the slow formats quick in debug test runs.
fn small() -> CardOptions {
    CardOptions { scale: 2, ..opts() }
}

#[test]
fn text_formats_render_for_every_preset() {
    for (p, l) in loaf_presets::all() {
        for f in [CardFormat::Ansi, CardFormat::Txt, CardFormat::Html] {
            let out = render_card(&l, f, &opts()).unwrap_or_else(|e| panic!("{p:?} {f:?}: {e}"));
            let s = String::from_utf8(out).unwrap_or_else(|_| panic!("{p:?} {f:?} not UTF-8"));
            assert!(s.contains("Doughbert"), "{p:?} {f:?}");
            assert!(s.contains("loaf #12"), "{p:?} {f:?}");
            assert!(s.contains("SD1-7KQ2-M9XA"), "{p:?} {f:?}");
        }
    }
}

#[test]
fn image_formats_render_and_decode_for_every_preset() {
    for (p, l) in loaf_presets::all() {
        let o = small();
        let (w, h) = image_size(&l, &o);

        let png_bytes = render_card(&l, CardFormat::Png, &o).unwrap();
        let dec = png::Decoder::new(std::io::Cursor::new(png_bytes));
        let reader = dec.read_info().unwrap_or_else(|e| panic!("{p:?} png: {e}"));
        let info = reader.info();
        assert_eq!((info.width as usize, info.height as usize), (w, h), "{p:?}");

        let gif_bytes = render_card(&l, CardFormat::Gif, &o).unwrap();
        let mut dec = gif::DecodeOptions::new()
            .read_info(std::io::Cursor::new(gif_bytes))
            .unwrap_or_else(|e| panic!("{p:?} gif: {e}"));
        assert_eq!(
            (dec.width() as usize, dec.height() as usize),
            (w, h),
            "{p:?}"
        );
        let mut frames = 0;
        while let Some(f) = dec.read_next_frame().unwrap() {
            assert!(f.left as usize + f.width as usize <= w);
            assert!(f.top as usize + f.height as usize <= h);
            frames += 1;
        }
        assert!(frames > 10, "{p:?}: only {frames} frames");
    }
}

#[test]
fn default_png_card_size() {
    let l = loaf_presets::loaf(LoafPreset::Great);
    let bytes = render_card(&l, CardFormat::Png, &opts()).unwrap();
    let dec = png::Decoder::new(std::io::Cursor::new(bytes));
    let reader = dec.read_info().unwrap();
    assert_eq!(reader.info().width, 960);
    assert_eq!(
        (reader.info().width as usize, reader.info().height as usize),
        image_size(&l, &opts())
    );
}

#[test]
fn card_gif_stays_small() {
    let l = loaf_presets::loaf(LoafPreset::Great);
    let bytes = render_card(&l, CardFormat::Gif, &opts()).unwrap();
    assert!(bytes.len() < 2_000_000, "{} bytes", bytes.len());
}

/// Every escape is a complete SGR sequence (`ESC [ digits ; ... m`), and
/// every line ends by resetting.
fn check_ansi(s: &str) {
    for (n, line) in s.lines().enumerate() {
        assert!(
            line.ends_with("\x1b[0m"),
            "line {n} does not reset: {line:?}"
        );
        let b = line.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i] == 0x1b {
                assert_eq!(b.get(i + 1), Some(&b'['), "line {n}: bare escape");
                let mut j = i + 2;
                while j < b.len() && (b[j].is_ascii_digit() || b[j] == b';') {
                    j += 1;
                }
                assert_eq!(b.get(j), Some(&b'm'), "line {n}: not an SGR sequence");
                i = j + 1;
            } else {
                assert!(b[i] >= 0x20, "line {n}: control byte {:#x}", b[i]);
                i += 1;
            }
        }
    }
}

#[test]
fn ansi_uses_only_sgr_and_resets_each_line() {
    for (_, l) in loaf_presets::all() {
        for tier in ColorTier::ALL {
            let o = CardOptions {
                color: tier,
                ..opts()
            };
            let s = String::from_utf8(render_card(&l, CardFormat::Ansi, &o).unwrap()).unwrap();
            check_ansi(&s);
            if tier == ColorTier::Mono {
                assert!(!s.contains("38;"), "mono must not set colours");
            }
            if tier == ColorTier::TrueColor {
                assert!(s.contains("38;2;"), "truecolor should use RGB");
            }
            if tier == ColorTier::Ansi256 {
                assert!(s.contains("38;5;") && !s.contains("38;2;"));
            }
        }
    }
}

#[test]
fn ansi_lines_are_the_card_width() {
    let l = loaf_presets::loaf(LoafPreset::Great);
    let s = String::from_utf8(render_card(&l, CardFormat::Ansi, &opts()).unwrap()).unwrap();
    for line in s.lines() {
        let mut visible = 0;
        let mut in_esc = false;
        for c in line.chars() {
            match (in_esc, c) {
                (false, '\x1b') => in_esc = true,
                (true, 'm') => in_esc = false,
                (true, _) => {}
                (false, _) => visible += 1,
            }
        }
        assert_eq!(visible, CARD_COLS, "{line:?}");
    }
}

#[test]
fn txt_is_pure_text() {
    for (p, l) in loaf_presets::all() {
        let out = render_card(&l, CardFormat::Txt, &opts()).unwrap();
        let s = String::from_utf8(out).unwrap();
        for c in s.chars() {
            assert!(c == '\n' || !c.is_control(), "{p:?}: control char {c:?}");
        }
        for line in s.lines() {
            assert!(line.chars().count() <= CARD_COLS, "{p:?}: {line:?}");
        }
    }
}

#[test]
fn html_is_a_pre_with_spans() {
    let l = loaf_presets::loaf(LoafPreset::Great);
    let s = String::from_utf8(render_card(&l, CardFormat::Html, &opts()).unwrap()).unwrap();
    assert!(s.starts_with("<!doctype html>"));
    assert_eq!(s.matches("<pre").count(), 1);
    assert_eq!(s.matches("<span").count(), s.matches("</span>").count());
    assert!(s.contains("background:#1a1714"));
    assert!(!s.contains('\x1b'));
}

#[test]
fn output_is_identical_on_repeat_calls() {
    for (_, l) in loaf_presets::all().into_iter().take(3) {
        for f in CardFormat::ALL {
            let o = if matches!(f, CardFormat::Png | CardFormat::Gif) {
                small()
            } else {
                opts()
            };
            let a = render_card(&l, f, &o).unwrap();
            let b = render_card(&l, f, &o).unwrap();
            assert!(a == b, "{f:?} differs between calls");
        }
    }
}

#[test]
fn bad_scale_is_an_error() {
    let l = loaf_presets::loaf(LoafPreset::Great);
    let o = CardOptions { scale: 0, ..opts() };
    assert!(render_card(&l, CardFormat::Png, &o).is_err());
    assert!(render_card(&l, CardFormat::Txt, &o).is_ok());
}

/// The text half of the TXT card is pinned exactly. The art rows above it
/// come from the renderer, which has its own snapshots, so here they are only
/// checked for shape.
#[test]
fn txt_card_snapshot() {
    let l = loaf_presets::loaf(LoafPreset::Great);
    let s = String::from_utf8(render_card(&l, CardFormat::Txt, &opts()).unwrap()).unwrap();
    let lines: Vec<&str> = s.lines().collect();
    let first_text = lines
        .iter()
        .position(|l| l.contains("Doughbert"))
        .expect("title line");
    // top border, art rows, one blank row, then the text
    let art = &lines[1..first_text - 1];
    assert_eq!(art.len(), 12);
    for row in art {
        assert!(
            row.starts_with('\u{2502}') && row.ends_with('\u{2502}'),
            "{row:?}"
        );
        assert_eq!(row.chars().count(), CARD_COLS);
    }
    let text = lines[first_text - 1..].join("\n");
    let expected = "\
│                                                                              │
│  Doughbert · loaf #12                                     baked 14 Dec 2026  │
│  starter age 60 days                                                         │
│                                                                              │
│  spring ▰▰▰▰▰▰▰▰▰▱  tall, with a proud dome                                  │
│  ear    ▰▰▰▰▰▰▰▰▰▱  a bold ear                                               │
│  crumb  ▰▰▰▰▰▰▰▰▱▱  open and glossy                                          │
│  crust  deep golden · blistered                                              │
│  flour  90% white, 10% wholemeal · 75% water                                 │
│                                                                              │
│  \u{201c}tangy, wheaty, a little green apple\u{201d}                                       │
│                                                                              │
│  kept by sam                                             code SD1-7KQ2-M9XA  │
╰───────────────────────────────────────────────────────────────── sourdough ──╯";
    assert_eq!(text, expected, "\n{text}\n");
    assert_eq!(
        lines[0],
        format!("\u{256d}{}\u{256e}", "\u{2500}".repeat(CARD_COLS - 2))
    );
}
