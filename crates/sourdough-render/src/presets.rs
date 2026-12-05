//! Hand-made observations covering every phase, for demos, tests and art review.

use sourdough_sim::{Mood, Note, Observation, Phase, Rgb, Storage};

/// The phases with a preset, in a sensible viewing order.
pub const PRESET_PHASES: [Phase; 14] = [
    Phase::Newborn,
    Phase::FalseRise,
    Phase::Quiet,
    Phase::Rising,
    Phase::Peak,
    Phase::Falling,
    Phase::Hungry,
    Phase::Hooch,
    Phase::Sluggish,
    Phase::Sour,
    Phase::Spoiling,
    Phase::Chilled,
    Phase::Dead,
    Phase::Dried,
];

/// Short lowercase name of a phase, as used on the command line.
pub fn phase_name(p: Phase) -> &'static str {
    match p {
        Phase::Newborn => "newborn",
        Phase::FalseRise => "false-rise",
        Phase::Quiet => "quiet",
        Phase::Rising => "rising",
        Phase::Peak => "peak",
        Phase::Falling => "falling",
        Phase::Hungry => "hungry",
        Phase::Hooch => "hooch",
        Phase::Sluggish => "sluggish",
        Phase::Sour => "sour",
        Phase::Spoiling => "spoiling",
        Phase::Dead => "dead",
        Phase::Chilled => "chilled",
        Phase::Dried => "dried",
    }
}

pub fn parse_phase(s: &str) -> Option<Phase> {
    let s = s.to_ascii_lowercase().replace('_', "-");
    PRESET_PHASES.iter().copied().find(|&p| phase_name(p) == s)
}

#[allow(clippy::too_many_arguments)]
fn obs(
    phase: Phase,
    mood: Mood,
    feed_level: f32,
    rise: f32,
    high_water: f32,
    dome: f32,
    activity: f32,
    bubble_size: f32,
    body: Rgb,
) -> Observation {
    Observation {
        phase,
        mood,
        storage: Storage::Counter,
        fill: (feed_level * rise).min(0.95),
        feed_level,
        rise,
        high_water,
        dome,
        activity,
        bubble_size,
        hooch_depth: 0.0,
        hooch_darkness: 0.0,
        body_colour: body,
        spoilage: 0.0,
        smell: vec![],
        ready_to_bake: false,
    }
}

const CREAM: Rgb = Rgb(232, 218, 186);
const PASTE: Rgb = Rgb(212, 194, 158);

/// A representative observation for a phase.
pub fn preset(phase: Phase) -> Observation {
    use Phase::*;
    match phase {
        Newborn => {
            let mut o = obs(phase, Mood::Sleepy, 0.24, 1.0, 1.0, -0.05, 0.04, 0.1, PASTE);
            o.smell = vec![Note::Floury];
            o
        }
        FalseRise => {
            let mut o = obs(
                phase,
                Mood::Bubbly,
                0.24,
                1.55,
                1.55,
                0.55,
                0.6,
                0.85,
                Rgb(222, 204, 168),
            );
            o.smell = vec![Note::Funky, Note::GymSock];
            o
        }
        Quiet => {
            let mut o = obs(
                phase,
                Mood::Groggy,
                0.26,
                1.0,
                1.1,
                -0.1,
                0.08,
                0.15,
                Rgb(218, 202, 168),
            );
            o.smell = vec![Note::Floury, Note::Funky];
            o
        }
        Rising => {
            let mut o = obs(
                phase,
                Mood::Bubbly,
                0.30,
                1.45,
                1.45,
                0.6,
                0.65,
                0.45,
                CREAM,
            );
            o.smell = vec![Note::Yoghurty, Note::Fruity];
            o
        }
        Peak => {
            let mut o = obs(
                phase,
                Mood::Proud,
                0.27,
                2.05,
                2.05,
                0.35,
                0.92,
                0.75,
                CREAM,
            );
            o.smell = vec![Note::Fruity, Note::GreenApple, Note::Yoghurty];
            o.ready_to_bake = true;
            o
        }
        Falling => {
            let mut o = obs(
                phase,
                Mood::Deflated,
                0.27,
                1.7,
                2.05,
                -0.55,
                0.42,
                0.5,
                CREAM,
            );
            o.smell = vec![Note::Tangy, Note::Yoghurty];
            o
        }
        Hungry => {
            let mut o = obs(
                phase,
                Mood::Hangry,
                0.27,
                1.25,
                2.05,
                -0.8,
                0.16,
                0.25,
                Rgb(226, 212, 182),
            );
            o.smell = vec![Note::Tangy, Note::Vinegar];
            o
        }
        Hooch => {
            let mut o = obs(
                phase,
                Mood::Sulking,
                0.27,
                1.12,
                2.0,
                -0.6,
                0.06,
                0.15,
                Rgb(206, 194, 168),
            );
            o.hooch_depth = 0.07;
            o.hooch_darkness = 0.55;
            o.smell = vec![Note::Beery, Note::Acetone];
            o
        }
        Sluggish => {
            let mut o = obs(
                phase,
                Mood::Groggy,
                0.30,
                1.2,
                1.25,
                0.15,
                0.2,
                0.2,
                Rgb(222, 208, 176),
            );
            o.smell = vec![Note::Floury, Note::Yoghurty];
            o
        }
        Sour => {
            let mut o = obs(
                phase,
                Mood::Sulking,
                0.30,
                1.35,
                1.8,
                -0.3,
                0.3,
                0.3,
                Rgb(214, 202, 174),
            );
            o.hooch_depth = 0.02;
            o.hooch_darkness = 0.3;
            o.smell = vec![Note::Vinegar, Note::Tangy];
            o
        }
        Spoiling => {
            let mut o = obs(
                phase,
                Mood::Sulking,
                0.30,
                1.1,
                1.9,
                -0.4,
                0.04,
                0.1,
                Rgb(200, 188, 164),
            );
            o.hooch_depth = 0.04;
            o.hooch_darkness = 0.85;
            o.spoilage = 0.65;
            o.smell = vec![Note::Cheesy, Note::Rotten];
            o
        }
        Chilled => {
            let mut o = obs(
                phase,
                Mood::Chilly,
                0.30,
                1.12,
                1.2,
                0.1,
                0.03,
                0.15,
                Rgb(226, 214, 188),
            );
            o.storage = Storage::Fridge;
            o.smell = vec![Note::Yoghurty];
            o
        }
        Dead => {
            let mut o = obs(
                phase,
                Mood::Sulking,
                0.30,
                1.0,
                1.9,
                -0.2,
                0.0,
                0.0,
                Rgb(170, 164, 150),
            );
            o.hooch_depth = 0.09;
            o.hooch_darkness = 0.95;
            o.spoilage = 0.9;
            o.smell = vec![Note::Rotten];
            o
        }
        Dried => {
            let mut o = obs(
                phase,
                Mood::Sleepy,
                0.2,
                1.0,
                1.0,
                0.0,
                0.0,
                0.0,
                Rgb(236, 224, 196),
            );
            o.storage = Storage::Dried;
            o.smell = vec![Note::Floury];
            o
        }
    }
}
