//! Frame-time measurement for the jar: `cargo bench -p sourdough-render`.
//! Reports mean, p95 and worst frame time (scene update + paint + post +
//! quantise + pack) at the layout breakpoints, for each colour tier.

use std::time::Instant;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use sourdough_render::presets::preset;
use sourdough_render::{Caps, ColorTier, JarScene, JarView, SceneEnv};
use sourdough_sim::Phase;

fn main() {
    let frames = 300;
    for &(w, h) in &[(60u16, 20u16), (100, 30), (140, 40), (200, 60)] {
        for tier in [ColorTier::TrueColor, ColorTier::Ansi256] {
            let obs = preset(Phase::Peak);
            let mut scene = JarScene::new(7, &obs);
            scene.set_name("Doughbert");
            let area = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(area);
            let mut view = JarView::new();
            let env = SceneEnv::default();
            let caps = Caps::default().with_color(tier);
            // warm up (also builds the 256-colour lookup table)
            for _ in 0..20 {
                scene.update(&obs, 1.0 / 30.0);
                view.render(&scene, &env, &caps, area, &mut buf);
            }
            let mut times = Vec::with_capacity(frames);
            for _ in 0..frames {
                let t0 = Instant::now();
                scene.update(&obs, 1.0 / 30.0);
                view.render(&scene, &env, &caps, area, &mut buf);
                times.push(t0.elapsed().as_secs_f64() * 1e3);
            }
            times.sort_by(|a, b| a.total_cmp(b));
            let mean = times.iter().sum::<f64>() / times.len() as f64;
            let p95 = times[(times.len() as f64 * 0.95) as usize];
            let max = times[times.len() - 1];
            println!(
                "jar {w:>3}x{h:<3} {:<9}  mean {mean:6.3} ms   p95 {p95:6.3} ms   max {max:6.3} ms",
                tier.name()
            );
        }
    }
}
