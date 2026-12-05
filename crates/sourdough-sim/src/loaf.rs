//! The loaf and the dough as seen from outside the simulation. Like
//! `observation.rs`, this is a contract shared with the renderer and the
//! exporters (docs/architecture/04-bake-and-loaf.md). A `Loaf` is data, not
//! pixels: the same `Loaf` must always render the same picture.

use serde::{Deserialize, Serialize};

use crate::observation::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Boule,
    Batard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScorePattern {
    SingleSlash,
    Cross,
    Wheat,
    Spiral,
    Square,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrumbType {
    /// Glossy, irregular but balanced holes.
    OpenEven,
    /// Small even cells.
    Tight,
    /// Dense crumb with large tunnels in the upper half (underproofed).
    FoolsCrumb,
    /// Flat loaf, dense bottom layer, torn large holes (overproofed).
    Collapsed,
    /// Brick: few holes, gummy (weak or neglected starter).
    Dense,
}

/// Everything about how the loaf turned out. Unit ranges are 0..1 unless noted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoafAttrs {
    /// Signed proof error: negative underproofed, positive overproofed, about -1..1.
    pub proof: f32,
    /// Oven spring: loaf height and dome.
    pub spring: f32,
    /// Size of the ear along the score.
    pub ear: f32,
    /// Mean crumb hole size.
    pub crumb_open: f32,
    /// How uneven the hole sizes are.
    pub crumb_irregularity: f32,
    pub crumb_type: CrumbType,
    /// Crust colour position: 0 pale cream, 0.5 deep golden, 0.8 mahogany, 1 burnt.
    pub crust_colour: f32,
    /// Blister density on the crust.
    pub blisters: f32,
    /// Sourness.
    pub sour: f32,
    /// Share of the sourness that is sharp and vinegary rather than yoghurty.
    pub acetic: f32,
    /// Flavour depth and complexity.
    pub depth: f32,
    /// Glossy dense patches in the crumb.
    pub gummy: f32,
    /// Ruptures away from the score (an underproofed loaf bursting).
    pub blowout: f32,
    /// Crumb colour, from the flour blend.
    pub crumb_colour: Rgb,
}

/// A plain-language reason shown at the verdict, e.g.
/// "Tunnels up top: the bulk ended early."
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cause {
    /// Which attribute this explains, e.g. "crumb", "ear", "crust".
    pub about: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StarterRef {
    pub name: String,
    pub age_days: u32,
    /// Generation in the lineage; 1 for a starter made from scratch.
    pub generation: u32,
    /// Display form of the keeper, e.g. "sam" or "agent:codex".
    pub keeper: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Loaf {
    pub seed: u64,
    /// Bumped when a generator changes in a way that would alter old loaves.
    pub render_version: u16,
    /// Unix seconds, UTC.
    pub baked_at_unix: i64,
    pub starter: StarterRef,
    pub shape: Shape,
    pub score_pattern: ScorePattern,
    /// Fractions of white, wholemeal and rye flour; sums to 1.
    pub flour_white: f32,
    pub flour_wholemeal: f32,
    pub flour_rye: f32,
    /// Dough hydration in percent, e.g. 75.0.
    pub hydration: f32,
    pub attrs: LoafAttrs,
    pub causes: Vec<Cause>,
    pub tasting_note: String,
}

/// Where a bake is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BakeStage {
    Levain,
    Autolyse,
    Bulk,
    BenchRest,
    Proof,
    Retard,
    OvenLidOn,
    OvenLidOff,
    Cooling,
    Sliced,
    /// Abandoned or ruined before becoming a loaf.
    Lost,
}

/// What a person could see of the dough right now. Drives the dough scenes
/// the same way `Observation` drives the jar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DoughObservation {
    pub stage: BakeStage,
    /// Hours spent in the current stage.
    pub stage_hours: f32,
    /// Volume relative to just-mixed dough: 1.0 unrisen, 2.0 doubled.
    pub rise: f32,
    /// Surface bubbles and jiggle, 0..1.
    pub activity: f32,
    /// Gluten strength 0 (shaggy, slack) .. 1 (smooth, taut).
    pub gluten: f32,
    /// Stretch-and-folds done so far.
    pub folds_done: u8,
    /// -1 concave (overproofed, collapsing) .. +1 domed.
    pub dome: f32,
    /// Dough colour from the flour blend.
    pub colour: Rgb,
    pub shape: Option<Shape>,
    pub score_pattern: Option<ScorePattern>,
    /// In the oven or cooling: crust colour so far, same scale as `LoafAttrs::crust_colour`.
    pub crust_colour: f32,
    /// In the oven: how much of the final oven spring has happened, 0..1.
    pub spring_progress: f32,
    /// Steam coming off, 0..1.
    pub steam: f32,
}
