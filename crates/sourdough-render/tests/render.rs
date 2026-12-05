//! Rendering tests: snapshots, the preset x tier x size matrix, determinism
//! and a frame-time budget check.

use std::fmt::Write as _;
use std::time::Instant;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use sourdough_render::presets::{PRESET_PHASES, phase_name, preset};
use sourdough_render::{Caps, ColorTier, JarScene, JarView, Motion, SceneEnv};
use sourdough_sim::Phase;

const SEED: u64 = 7;

fn scene_at(phase: Phase, seconds: f32) -> (JarScene, sourdough_sim::Observation) {
    let obs = preset(phase);
    let mut scene = JarScene::new(SEED, &obs);
    scene.set_name("Doughbert");
    for _ in 0..(seconds * 60.0).round() as u32 {
        scene.update(&obs, 1.0 / 60.0);
    }
    (scene, obs)
}

fn draw(scene: &JarScene, caps: Caps, w: u16, h: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    let mut view = JarView::new();
    terminal
        .draw(|f| view.render(scene, &SceneEnv::default(), &caps, f.area(), f.buffer_mut()))
        .unwrap();
    terminal.backend().buffer().clone()
}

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

/// TestBackend's own Display output is glyphs only, so the snapshot records
/// glyph, fg and bg per cell: one row of glyphs, then one line per cell group.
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

#[test]
fn snapshot_peak_truecolor_60x20() {
    let (scene, _) = scene_at(Phase::Peak, 1.0);
    let buf = draw(&scene, Caps::default(), 60, 20);
    insta::assert_snapshot!("peak_truecolor_60x20", serialize(&buf));
}

#[test]
fn snapshot_hooch_256_60x20() {
    let (scene, _) = scene_at(Phase::Hooch, 1.0);
    let buf = draw(
        &scene,
        Caps::default().with_color(ColorTier::Ansi256),
        60,
        20,
    );
    insta::assert_snapshot!("hooch_256_60x20", serialize(&buf));
}

#[test]
fn snapshot_spoiling_mono_60x20() {
    let (scene, _) = scene_at(Phase::Spoiling, 1.0);
    let buf = draw(&scene, Caps::default().with_color(ColorTier::Mono), 60, 20);
    insta::assert_snapshot!("spoiling_mono_60x20", serialize(&buf));
}

/// Glyphs the renderer may emit at the `half` glyph tier, besides label text.
fn allowed_block(sym: &str, tier: ColorTier) -> bool {
    match sym {
        " " | "\u{2580}" | "\u{2584}" | "\u{2588}" => true,
        "\u{2591}" | "\u{2592}" | "\u{2593}" => tier == ColorTier::Mono,
        _ => false,
    }
}

#[test]
fn every_preset_every_tier_every_size() {
    let sizes = [(60u16, 20u16), (100, 30), (140, 40)];
    for &phase in PRESET_PHASES.iter() {
        let (scene, _) = scene_at(phase, 0.5);
        for tier in ColorTier::ALL {
            for &(w, h) in &sizes {
                let buf = draw(&scene, Caps::default().with_color(tier), w, h);
                for y in 0..h {
                    for x in 0..w {
                        let c = &buf[(x, y)];
                        let sym = c.symbol();
                        let is_text =
                            sym.chars().count() == 1 && sym.chars().all(|ch| ch.is_ascii_graphic());
                        assert!(
                            allowed_block(sym, tier) || is_text,
                            "{} {} {w}x{h}: unexpected glyph {sym:?} at {x},{y}",
                            phase_name(phase),
                            tier.name()
                        );
                        if tier == ColorTier::Mono {
                            assert_eq!(c.fg, Color::Reset);
                            assert_eq!(c.bg, Color::Reset);
                        }
                        if tier == ColorTier::Ansi256 && !is_text {
                            assert!(
                                matches!(c.fg, Color::Indexed(_)),
                                "256 tier emitted {:?}",
                                c.fg
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn label_carries_the_name() {
    let (scene, _) = scene_at(Phase::Peak, 0.5);
    for &(w, h) in &[(60u16, 20u16), (100, 30), (140, 40)] {
        let buf = draw(&scene, Caps::default(), w, h);
        let text: String = (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("Doughbert"), "name missing at {w}x{h}");
    }
}

#[test]
fn tiny_and_odd_areas_do_not_panic() {
    let (scene, _) = scene_at(Phase::Rising, 0.2);
    for &(w, h) in &[
        (1u16, 1u16),
        (2, 1),
        (5, 2),
        (12, 4),
        (30, 8),
        (59, 19),
        (200, 10),
        (20, 60),
        (301, 91),
    ] {
        for tier in ColorTier::ALL {
            let _ = draw(&scene, Caps::default().with_color(tier), w, h);
        }
    }
    // an empty area and an area outside the buffer
    let mut buf = Buffer::empty(Rect::new(0, 0, 10, 10));
    JarView::new().render(
        &scene,
        &SceneEnv::default(),
        &Caps::default(),
        Rect::new(0, 0, 0, 0),
        &mut buf,
    );
    JarView::new().render(
        &scene,
        &SceneEnv::default(),
        &Caps::default(),
        Rect::new(20, 20, 5, 5),
        &mut buf,
    );
}

#[test]
fn frames_are_reproducible() {
    let (a, _) = scene_at(Phase::FalseRise, 2.0);
    let (b, _) = scene_at(Phase::FalseRise, 2.0);
    assert_eq!(
        draw(&a, Caps::default(), 80, 24),
        draw(&b, Caps::default(), 80, 24)
    );
    // different seeds differ
    let obs = preset(Phase::FalseRise);
    let mut c = JarScene::new(SEED + 1, &obs);
    c.set_name("Doughbert");
    for _ in 0..120 {
        c.update(&obs, 1.0 / 60.0);
    }
    assert_ne!(
        draw(&a, Caps::default(), 80, 24),
        draw(&c, Caps::default(), 80, 24)
    );
}

#[test]
fn update_granularity_does_not_matter() {
    // one 0.25 s update equals fifteen 1/60 s updates: fixed internal timestep
    let obs = preset(Phase::Rising);
    let mut a = JarScene::new(SEED, &obs);
    let mut b = JarScene::new(SEED, &obs);
    a.update(&obs, 0.25);
    for _ in 0..15 {
        b.update(&obs, 1.0 / 60.0);
    }
    assert_eq!(
        draw(&a, Caps::default(), 60, 20),
        draw(&b, Caps::default(), 60, 20)
    );
}

#[test]
fn resizing_does_not_disturb_the_animation() {
    // state is resolution-independent: rendering at other sizes in between
    // leaves the next frame unchanged
    let (mut a, obs) = scene_at(Phase::Peak, 1.0);
    let (mut b, _) = scene_at(Phase::Peak, 1.0);
    let _ = draw(&a, Caps::default(), 140, 40);
    let _ = draw(&a, Caps::default(), 61, 21);
    a.update(&obs, 0.5);
    b.update(&obs, 0.5);
    assert_eq!(
        draw(&a, Caps::default(), 100, 30),
        draw(&b, Caps::default(), 100, 30)
    );
}

#[test]
fn reduced_motion_renders() {
    let (mut scene, obs) = scene_at(Phase::Peak, 0.5);
    scene.set_reduced_motion(true);
    scene.update(&obs, 1.0);
    let caps = Caps {
        motion: Motion::Reduced,
        ..Caps::default()
    };
    let _ = draw(&scene, caps, 100, 30);
}

#[test]
fn frame_time_budget_140x40() {
    // Sanity bound only: tests run unoptimised-ish (opt-level 1). The real
    // number comes from `cargo bench -p sourdough-render`.
    let (mut scene, obs) = scene_at(Phase::Peak, 1.0);
    let area = Rect::new(0, 0, 140, 40);
    let mut buf = Buffer::empty(area);
    let mut view = JarView::new();
    let env = SceneEnv::default();
    let caps = Caps::default();
    view.render(&scene, &env, &caps, area, &mut buf);
    let n = 30;
    let t0 = Instant::now();
    for _ in 0..n {
        scene.update(&obs, 1.0 / 30.0);
        view.render(&scene, &env, &caps, area, &mut buf);
    }
    let per = t0.elapsed().as_secs_f64() * 1e3 / n as f64;
    eprintln!("jar 140x40: {per:.2} ms/frame (test profile)");
    assert!(per < 60.0, "jar frame took {per:.2} ms");
}

#[test]
fn ansi256_room_sits_on_palette_entries() {
    // the wall in the 256 tier is a flat palette colour: no dither speckle
    let (scene, _) = scene_at(Phase::Peak, 0.5);
    let buf = draw(
        &scene,
        Caps::default().with_color(ColorTier::Ansi256),
        100,
        30,
    );
    for x in 85..100 {
        for y in 1..4 {
            let c = &buf[(x, y)];
            assert_eq!(c.bg, Color::Indexed(236), "wall cell {x},{y}");
        }
    }
}
