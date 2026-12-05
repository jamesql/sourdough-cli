//! Bake rendering tests: snapshots, the preset x view x tier x size matrix,
//! determinism, and frame times for the animated scenes.

use std::fmt::Write as _;
use std::time::Instant;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use sourdough_render::bake::{BakeShot, BakeView, ExteriorAngle, loaf_key, paint_card_art};
use sourdough_render::loaf_presets::{
    self, DOUGH_STAGES, LOAF_PRESETS, LoafPreset, dough_at, oven_at, scored, stage_name,
};
use sourdough_render::{Caps, ColorTier, PixelCanvas, SceneEnv};
use sourdough_sim::{DoughObservation, Loaf};

fn color_code(c: Color) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("{r:02x}{g:02x}{b:02x}"),
        Color::Indexed(i) => format!("i{i:03}  "),
        Color::Reset => "------".into(),
        other => format!(
            "{:<6}",
            format!("{other:?}").chars().take(6).collect::<String>()
        ),
    }
}

fn serialize(buf: &Buffer) -> String {
    let mut out = String::new();
    let a = buf.area;
    writeln!(out, "{}x{}", a.width, a.height).unwrap();
    for y in 0..a.height {
        let mut glyphs = String::new();
        let mut styles = String::new();
        for x in 0..a.width {
            let c = &buf[(x, y)];
            glyphs.push_str(c.symbol());
            write!(styles, "{}/{} ", color_code(c.fg), color_code(c.bg)).unwrap();
        }
        writeln!(out, "{y:02} |{glyphs}|").unwrap();
        writeln!(out, "   {}", styles.trim_end()).unwrap();
    }
    out
}

fn render(view: &mut BakeView, shot: &BakeShot, tier: ColorTier, w: u16, h: u16) -> Buffer {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    view.render(
        shot,
        &SceneEnv::default(),
        &Caps::default().with_color(tier),
        area,
        &mut buf,
    );
    buf
}

fn great() -> Loaf {
    loaf_presets::loaf(LoafPreset::Great)
}

#[test]
fn snapshot_crumb_great_truecolor_60x20() {
    let loaf = great();
    let buf = render(
        &mut BakeView::new(),
        &BakeShot::Crumb(&loaf),
        ColorTier::TrueColor,
        60,
        20,
    );
    insta::assert_snapshot!("crumb_great_truecolor_60x20", serialize(&buf));
}

#[test]
fn snapshot_exterior_fools_256_60x20() {
    let loaf = loaf_presets::loaf(LoafPreset::FoolsCrumb);
    let buf = render(
        &mut BakeView::new(),
        &BakeShot::Exterior(&loaf, ExteriorAngle::Side),
        ColorTier::Ansi256,
        60,
        20,
    );
    insta::assert_snapshot!("exterior_fools_256_60x20", serialize(&buf));
}

#[test]
fn snapshot_oven_lid_off_mono_60x20() {
    let loaf = great();
    let d = oven_at(&loaf, 0.6);
    let shot = BakeShot::Oven {
        dough: &d,
        loaf: Some(&loaf),
        seed: 7,
        time: 2.0,
    };
    let buf = render(&mut BakeView::new(), &shot, ColorTier::Mono, 60, 20);
    insta::assert_snapshot!("oven_lid_off_mono_60x20", serialize(&buf));
}

/// Every view the gallery offers, for one loaf.
fn doughs(loaf: &Loaf) -> Vec<DoughObservation> {
    let mut v: Vec<DoughObservation> = DOUGH_STAGES
        .iter()
        .map(|&s| dough_at(loaf, s, 0.6))
        .collect();
    v.push(scored(loaf));
    v
}

fn shots<'a>(loaf: &'a Loaf, doughs: &'a [DoughObservation]) -> Vec<(String, BakeShot<'a>)> {
    let mut v = vec![
        (
            "exterior".to_string(),
            BakeShot::Exterior(loaf, ExteriorAngle::Side),
        ),
        (
            "three-quarter".to_string(),
            BakeShot::Exterior(loaf, ExteriorAngle::ThreeQuarter),
        ),
        ("crumb".to_string(), BakeShot::Crumb(loaf)),
        ("slice-0.3".to_string(), BakeShot::Slice(loaf, 0.3)),
        ("slice-0.9".to_string(), BakeShot::Slice(loaf, 0.9)),
        ("rotating".to_string(), BakeShot::Rotating(loaf, 1.3)),
        ("card".to_string(), BakeShot::Card(loaf)),
    ];
    for d in doughs {
        v.push((
            format!("dough-{}", stage_name(d.stage)),
            BakeShot::Dough {
                dough: d,
                loaf: Some(loaf),
                seed: loaf.seed,
                time: 1.5,
            },
        ));
    }
    v
}

fn allowed_block(sym: &str, tier: ColorTier) -> bool {
    match sym {
        " " | "\u{2580}" | "\u{2584}" | "\u{2588}" => true,
        "\u{2591}" | "\u{2592}" | "\u{2593}" => tier == ColorTier::Mono,
        _ => false,
    }
}

#[test]
fn every_preset_every_view_every_tier_every_size() {
    let sizes = [(60u16, 20u16), (100, 30), (140, 40)];
    for &p in LOAF_PRESETS.iter() {
        let loaf = loaf_presets::loaf(p);
        let ds = doughs(&loaf);
        let mut view = BakeView::new();
        for (name, shot) in shots(&loaf, &ds) {
            for tier in ColorTier::ALL {
                for &(w, h) in &sizes {
                    let buf = render(&mut view, &shot, tier, w, h);
                    for y in 0..h {
                        for x in 0..w {
                            let c = &buf[(x, y)];
                            let sym = c.symbol();
                            let is_text = sym.chars().count() == 1
                                && sym.chars().all(|ch| ch.is_ascii_graphic());
                            assert!(
                                allowed_block(sym, tier) || is_text,
                                "{} {name} {} {w}x{h}: glyph {sym:?} at {x},{y}",
                                p.name(),
                                tier.name()
                            );
                            if tier == ColorTier::Mono {
                                assert_eq!(c.fg, Color::Reset);
                            }
                            if tier == ColorTier::Ansi256 && !is_text {
                                assert!(matches!(c.fg, Color::Indexed(_)), "256 tier: {:?}", c.fg);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn tiny_and_odd_areas_do_not_panic() {
    let loaf = great();
    let ds = doughs(&loaf);
    let mut view = BakeView::new();
    for (_, shot) in shots(&loaf, &ds) {
        for &(w, h) in &[(1u16, 1u16), (3, 2), (7, 3), (20, 6), (200, 10), (20, 60)] {
            let _ = render(&mut view, &shot, ColorTier::TrueColor, w, h);
        }
    }
    let mut buf = Buffer::empty(Rect::new(0, 0, 10, 10));
    view.render(
        &BakeShot::Crumb(&loaf),
        &SceneEnv::default(),
        &Caps::default(),
        Rect::new(20, 20, 5, 5),
        &mut buf,
    );
}

#[test]
fn the_same_loaf_gives_the_same_pixels() {
    for &p in &[
        LoafPreset::Great,
        LoafPreset::FoolsCrumb,
        LoafPreset::Collapsed,
    ] {
        let a = loaf_presets::loaf(p);
        let b = loaf_presets::loaf(p);
        assert_eq!(loaf_key(&a), loaf_key(&b));
        for shot in [BakeShot::Crumb(&a), BakeShot::Slice(&a, 0.7)] {
            let one = render(&mut BakeView::new(), &shot, ColorTier::TrueColor, 100, 30);
            let two = render(&mut BakeView::new(), &shot, ColorTier::TrueColor, 100, 30);
            assert_eq!(one, two, "{} differs between fresh views", p.name());
        }
        // a warm cache paints exactly what a cold one does
        let mut warm = BakeView::new();
        let _ = render(
            &mut warm,
            &BakeShot::Exterior(&b, ExteriorAngle::Side),
            ColorTier::TrueColor,
            80,
            24,
        );
        let hot = render(
            &mut warm,
            &BakeShot::Crumb(&b),
            ColorTier::TrueColor,
            100,
            30,
        );
        let cold = render(
            &mut BakeView::new(),
            &BakeShot::Crumb(&a),
            ColorTier::TrueColor,
            100,
            30,
        );
        assert_eq!(hot, cold);
    }
    // different loaves differ
    let g = great();
    let mut other = great();
    other.seed += 1;
    assert_ne!(
        render(
            &mut BakeView::new(),
            &BakeShot::Crumb(&g),
            ColorTier::TrueColor,
            100,
            30
        ),
        render(
            &mut BakeView::new(),
            &BakeShot::Crumb(&other),
            ColorTier::TrueColor,
            100,
            30
        )
    );
}

#[test]
fn crumb_types_look_different() {
    // texture contrast in a band that lies inside every face: open crumb is
    // full of holes, a dense brick is nearly flat
    fn contrast(p: LoafPreset) -> f32 {
        let loaf = loaf_presets::loaf(p);
        let mut view = BakeView::new();
        let c = view.paint(
            &BakeShot::Crumb(&loaf),
            &SceneEnv::default(),
            ColorTier::TrueColor,
            140,
            80,
        );
        let (w, h) = (c.width(), c.height());
        let mut v = Vec::new();
        for y in h * 62 / 100..h * 74 / 100 {
            for x in w * 35 / 100..w * 65 / 100 {
                v.push(c.get(x, y).luma());
            }
        }
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        (v.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt() / mean
    }
    let open = contrast(LoafPreset::Great);
    let dense = contrast(LoafPreset::Dense);
    assert!(open > dense * 1.8, "open {open} vs dense {dense}");
}

#[test]
fn card_art_fills_any_canvas() {
    let loaf = great();
    for &(w, h) in &[(40usize, 20usize), (90, 50), (5, 5)] {
        let mut c = PixelCanvas::new(w, h);
        paint_card_art(&mut c, &loaf);
        if w > 10 {
            assert!(c.pixels().iter().any(|p| p.luma() > 0.2));
        }
    }
}

#[test]
fn presets_round_trip_their_names() {
    for &p in LOAF_PRESETS.iter() {
        assert_eq!(LoafPreset::parse(p.name()), Some(p));
    }
    for &s in DOUGH_STAGES.iter() {
        assert_eq!(loaf_presets::parse_stage(stage_name(s)), Some(s));
    }
}

fn time_frames(label: &str, mut frame: impl FnMut(&mut BakeView, f32, &mut Buffer)) -> f64 {
    let area = Rect::new(0, 0, 140, 40);
    let mut buf = Buffer::empty(area);
    let mut view = BakeView::new();
    frame(&mut view, 0.0, &mut buf);
    let n = 30;
    let t0 = Instant::now();
    for i in 0..n {
        frame(&mut view, i as f32 / n as f32, &mut buf);
    }
    let per = t0.elapsed().as_secs_f64() * 1e3 / n as f64;
    eprintln!("{label} 140x40: {per:.2} ms/frame (test profile)");
    per
}

#[test]
fn frame_time_oven_and_slice_140x40() {
    // Sanity bounds only: the test profile is lightly optimised.
    let loaf = great();
    let env = SceneEnv::default();
    let caps = Caps::default();
    let area = Rect::new(0, 0, 140, 40);
    let oven = time_frames("oven", |v, t, buf| {
        let d = oven_at(&loaf, 0.3 + 0.6 * t);
        let shot = BakeShot::Oven {
            dough: &d,
            loaf: Some(&loaf),
            seed: 7,
            time: t * 10.0,
        };
        v.render(&shot, &env, &caps, area, buf);
    });
    let slice = time_frames("slice", |v, t, buf| {
        v.render(&BakeShot::Slice(&loaf, t), &env, &caps, area, buf);
    });
    let rot = time_frames("rotating", |v, t, buf| {
        v.render(&BakeShot::Rotating(&loaf, t * 6.0), &env, &caps, area, buf);
    });
    assert!(oven < 120.0, "oven frame took {oven:.2} ms");
    assert!(slice < 120.0, "slice frame took {slice:.2} ms");
    assert!(rot < 120.0, "rotating frame took {rot:.2} ms");
}
