//! What a person could see and smell. This is the contract between the
//! simulation and the renderer (docs/architecture/01-simulation.md §9).
//! The renderer and the text describer both consume it, which keeps the
//! picture and the words in agreement.

use serde::{Deserialize, Serialize};

/// sRGB colour, 8 bits per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Newborn,
    FalseRise,
    Quiet,
    Rising,
    Peak,
    Falling,
    Hungry,
    Hooch,
    Sluggish,
    Sour,
    Spoiling,
    Dead,
    Chilled,
    Dried,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    Sleepy,
    Bubbly,
    Proud,
    Deflated,
    Hangry,
    Sulking,
    Chilly,
    Groggy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Storage {
    Counter,
    Fridge,
    Dried,
}

/// A smell descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Note {
    Floury,
    Funky,
    GymSock,
    Fruity,
    GreenApple,
    Yoghurty,
    Beery,
    Tangy,
    Vinegar,
    Acetone,
    Cheesy,
    Rotten,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub phase: Phase,
    pub mood: Mood,
    pub storage: Storage,
    /// Fraction of the jar's height occupied by starter (body, including rise), 0..1.
    pub fill: f32,
    /// Fraction of the jar's height the starter occupied just after the last feed
    /// (where the rubber band sits), 0..1.
    pub feed_level: f32,
    /// Current height relative to the post-feed level, 1.0 = unrisen, 2.0 = doubled.
    pub rise: f32,
    /// Highest `rise` since the last feed (the smear on the glass).
    pub high_water: f32,
    /// Surface shape: -1 concave (collapsed) .. 0 flat .. +1 convex (domed).
    pub dome: f32,
    /// Fermentation activity 0..1; drives bubble spawn rate.
    pub activity: f32,
    /// Typical bubble size 0..1; larger near peak and during the false rise.
    pub bubble_size: f32,
    /// Hooch layer depth as a fraction of jar height, 0..~0.15.
    pub hooch_depth: f32,
    /// Hooch darkness 0 (clear) .. 1 (near black).
    pub hooch_darkness: f32,
    /// Colour of the starter body, from flour mix, acid and greyness.
    pub body_colour: Rgb,
    /// Mould / pink streak progress 0..1.
    pub spoilage: f32,
    pub smell: Vec<Note>,
    pub ready_to_bake: bool,
}
