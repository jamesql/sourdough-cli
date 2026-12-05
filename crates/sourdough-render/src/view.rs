//! One call from scene to cells: paint, post-process, quantise, pack, overlay.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::canvas::PixelCanvas;
use crate::caps::{Caps, ColorTier};
use crate::jar::{JarScene, SceneEnv};
use crate::post::{Glow, vignette};
use crate::quantize::pack;

/// Owns the canvas and post-pass scratch buffers so frames do not allocate.
#[derive(Clone, Debug, Default)]
pub struct JarView {
    canvas: PixelCanvas,
    glow: Glow,
}

impl JarView {
    pub fn new() -> Self {
        Self::default()
    }

    /// Paint the scene into the internal canvas at `w` x `h` pixels,
    /// including post passes, and return it.
    /// The 256 tier skips the vignette and keeps glow off the room so its
    /// flat palette colours survive without dithering.
    pub fn paint(
        &mut self,
        scene: &JarScene,
        env: &SceneEnv,
        tier: ColorTier,
        w: usize,
        h: usize,
    ) -> &PixelCanvas {
        if self.canvas.width() != w || self.canvas.height() != h {
            self.canvas.resize(w, h);
        }
        scene.paint_for(&mut self.canvas, env, tier);
        if tier != ColorTier::Ansi256 {
            if env.glow {
                self.glow
                    .apply(&mut self.canvas, 0.42, 0.55, (h as f32 * 0.06).max(2.0));
            }
            vignette(&mut self.canvas, 0.38);
        }
        &self.canvas
    }

    /// Render the scene into `area` of `buf`.
    pub fn render(
        &mut self,
        scene: &JarScene,
        env: &SceneEnv,
        caps: &Caps,
        area: Rect,
        buf: &mut Buffer,
    ) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        self.paint(
            scene,
            env,
            caps.color,
            area.width as usize,
            area.height as usize * 2,
        );
        pack(&self.canvas, buf, area, caps.color);
        scene.overlay(buf, area, &self.canvas, caps);
    }

    /// The canvas from the last paint.
    pub fn canvas(&self) -> &PixelCanvas {
        &self.canvas
    }
}
