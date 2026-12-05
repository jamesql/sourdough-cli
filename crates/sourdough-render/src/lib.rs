//! Terminal graphics for the sourdough starter: a linear-light pixel canvas
//! packed into half-block cells, colour tiers, post effects, and the jar
//! scene. No terminal I/O and no wall clock: time, RNG seed and capabilities
//! are passed in, so every frame is reproducible.
//!
//! Design: docs/architecture/02-rendering.md.
//!
//! ```
//! use ratatui::{buffer::Buffer, layout::Rect};
//! use sourdough_render::{Caps, JarScene, JarView, SceneEnv, presets};
//! use sourdough_sim::Phase;
//!
//! let obs = presets::preset(Phase::Peak);
//! let mut scene = JarScene::new(7, &obs);
//! scene.update(&obs, 1.0 / 30.0);
//! let area = Rect::new(0, 0, 60, 20);
//! let mut buf = Buffer::empty(area);
//! JarView::new().render(&scene, &SceneEnv::default(), &Caps::default(), area, &mut buf);
//! ```

pub mod bake;
pub mod canvas;
pub mod caps;
pub mod color;
pub mod jar;
pub mod loaf_presets;
pub mod noise;
pub mod post;
pub mod presets;
pub mod quantize;
pub mod view;

pub use bake::{BakeShot, BakeView, ExteriorAngle};
pub use canvas::PixelCanvas;
pub use caps::{Background, Caps, ColorTier, GlyphTier, Motion};
pub use color::{Gradient, Lab, Lin};
pub use jar::{Cover, Geom, JarScene, SceneEnv};
pub use view::JarView;
