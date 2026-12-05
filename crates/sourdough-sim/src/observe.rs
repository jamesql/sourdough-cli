//! What a person could see and smell (spec §9). Phases are derived from state,
//! never from timers.

use jiff::Timestamp;

use crate::env::Env;
use crate::genome::Genome;
use crate::model::{self, HOOCH_DARKEN_H, HOOCH_VISIBLE, SPOIL_VISIBLE, STARVE_FOOD};
use crate::observation::{Mood, Note, Observation, Phase, Rgb, Storage};
use crate::state::{Starter, State};

/// Jar volume in millilitres. A 750 ml clip-top or Weck jar is the common size
/// in starter guides; the fill fraction is computed against it.
pub const JAR_ML: f64 = 750.0;
/// Density of unrisen starter at about 100 % hydration, g/ml (a flour and water
/// paste is a little denser than water).
pub const STARTER_DENSITY: f64 = 1.15;
/// Most unrisen starter the jar holds, grams. A feed that would exceed it is
/// refused: discard first (spec §4).
pub const JAR_CAPACITY_G: f64 = JAR_ML * STARTER_DENSITY;

/// Lactic bacteria below this while starving: the "sour and weak" stage.
pub const SOUR_LAB: f64 = 0.2;
/// Acid stress (temperature-scaled pH-hours) at which a starving starter is
/// "sluggish, needs several feeds": fitted to 3–7 days on the counter and 1–2
/// months in the fridge (spec §6).
pub const SLUGGISH_STRESS: f64 = 22.0;
/// Gas production of a mature starter going full tilt at 22 °C; activity 1.0.
const GAS_FULL: f64 = 0.6;
/// Rise rate (per hour) below which the surface counts as still.
const STILL: f64 = 0.04;

/// Derives the phase from state.
pub fn phase(s: &Starter, env: &Env) -> Phase {
    phase_of(&s.state, &s.genome, env, s.as_of)
}

pub(crate) fn phase_of(st: &State, genome: &Genome, env: &Env, at: Timestamp) -> Phase {
    if st.is_dead() {
        return Phase::Dead;
    }
    if st.storage == Storage::Dried {
        return Phase::Dried;
    }
    if st.spoilage >= SPOIL_VISIBLE {
        return Phase::Spoiling;
    }
    let starving = st.food < STARVE_FOOD;
    if starving && st.lab < SOUR_LAB && st.acid_stress >= SLUGGISH_STRESS {
        return Phase::Sour;
    }
    if starving && st.acid_stress >= SLUGGISH_STRESS {
        return Phase::Sluggish;
    }
    if st.storage == Storage::Fridge {
        return Phase::Chilled;
    }
    if st.hooch >= HOOCH_VISIBLE {
        return Phase::Hooch;
    }
    let collapsed = st.rise_rate <= STILL && (st.rise - 1.0) <= 0.6 * (st.high_water - 1.0) + 0.02;
    if starving && collapsed {
        return Phase::Hungry;
    }
    let temp = env.celsius(st.storage, at);
    let r = model::rates(st, genome, temp);
    if r.bloom_share > 0.5 && (st.high_water > 1.2 || st.rise_rate > STILL || st.bloom > 0.05) {
        return Phase::FalseRise;
    }
    if st.first_ready_at.is_none() && st.high_water < 1.5 && st.rise_rate < 0.08 {
        // Before the jar has soured it is still a newborn paste; after, the
        // lull before the yeast takes over is the quiet period.
        return if st.established < 0.02 {
            Phase::Newborn
        } else {
            Phase::Quiet
        };
    }
    if st.rise_rate > STILL {
        Phase::Rising
    } else if st.rise_rate < -STILL {
        Phase::Falling
    } else if st.rise > 1.3 && st.rise >= st.high_water - 0.1 {
        Phase::Peak
    } else if st.high_water - st.rise > 0.1 {
        Phase::Falling
    } else {
        // Just fed: level with the band, the lag before the first bubbles.
        Phase::Rising
    }
}

fn mood(phase: Phase, s: &Starter) -> Mood {
    if s.state.storage == Storage::Counter
        && s.state.cold_lag > 0.4
        && !matches!(phase, Phase::Dead | Phase::Spoiling)
    {
        return Mood::Groggy;
    }
    match phase {
        Phase::Newborn | Phase::Quiet | Phase::Dead | Phase::Dried => Mood::Sleepy,
        Phase::FalseRise | Phase::Rising => Mood::Bubbly,
        Phase::Peak => Mood::Proud,
        Phase::Falling => Mood::Deflated,
        Phase::Hungry | Phase::Hooch => Mood::Hangry,
        Phase::Sluggish | Phase::Sour | Phase::Spoiling => Mood::Sulking,
        Phase::Chilled => Mood::Chilly,
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn body_colour(s: &Starter, hooch_darkness: f64) -> Rgb {
    let st = &s.state;
    let f = st.flour;
    // Paste colours: white flour cream, wholemeal tan, rye grey-brown.
    let base = [
        236.0 * f.white + 196.0 * f.wholemeal + 158.0 * f.rye,
        224.0 * f.white + 160.0 * f.wholemeal + 128.0 * f.rye,
        198.0 * f.white + 118.0 * f.wholemeal + 102.0 * f.rye,
    ];
    // Foam is paler than paste.
    let pale = ((st.rise - 1.0) * 0.06).clamp(0.0, 0.12);
    // Hooch sitting on a starter turns it grey (King Arthur), and neglect adds a grey cast.
    let neglect = (st.acid_stress / (model::STRESS_REF * 2.0)).clamp(0.0, 1.0);
    let grey = (0.35 * hooch_darkness * (st.hooch / 0.5).min(1.0) + 0.4 * neglect).clamp(0.0, 0.6);
    let target_grey = [150.0, 146.0, 140.0];
    let c: Vec<u8> = (0..3)
        .map(|i| {
            let v = lerp(base[i], 255.0, pale);
            lerp(v, target_grey[i], grey).round().clamp(0.0, 255.0) as u8
        })
        .collect();
    Rgb(c[0], c[1], c[2])
}

fn smell(phase: Phase, s: &Starter, bloom_share: f64) -> Vec<Note> {
    let st = &s.state;
    let ph = st.ph();
    let mut notes: Vec<Note> = Vec::new();
    fn add(notes: &mut Vec<Note>, n: Note) {
        if !notes.contains(&n) && notes.len() < 3 {
            notes.push(n);
        }
    }
    match phase {
        Phase::Dead => {
            add(&mut notes, Note::Rotten);
            add(&mut notes, Note::Cheesy);
        }
        Phase::Spoiling => {
            add(&mut notes, Note::Rotten);
            add(&mut notes, Note::Cheesy);
            add(&mut notes, Note::Vinegar);
        }
        Phase::Dried => add(&mut notes, Note::Floury),
        _ => {
            let starving = st.food < STARVE_FOOD;
            if st.feeds == 0 && ph > 5.5 && bloom_share < 0.5 {
                add(&mut notes, Note::Floury);
            }
            // New starters smell funky, cheesy, "gym sock" (Tim Chin, via Scienceline).
            if bloom_share > 0.4 && st.bloom > 0.05 {
                add(&mut notes, Note::Funky);
                if st.bloom > 0.3 {
                    add(&mut notes, Note::GymSock);
                }
            }
            if starving {
                // Hunger: acetone and vinegar (King Arthur).
                if st.acid_stress > 4.0 || st.hooch > 0.04 {
                    add(&mut notes, Note::Acetone);
                }
                if st.acetic_share() > 0.25 || st.acid_stress > 20.0 {
                    add(&mut notes, Note::Vinegar);
                }
                if st.lab < SOUR_LAB {
                    add(&mut notes, Note::Cheesy);
                }
            }
            let healthy = st.yeast > 0.2 && st.established > 0.5;
            if healthy && !starving {
                // Healthy: fresh, fruity, yoghurty, beery (King Arthur guide).
                if st.rise > 1.4 || phase == Phase::Peak {
                    add(&mut notes, Note::Beery);
                }
                add(&mut notes, Note::Fruity);
                if st.maturity < 5.0 && st.rise > 1.2 {
                    add(&mut notes, Note::GreenApple);
                }
            }
            if ph < 4.4 && st.acetic_share() < 0.3 && !starving {
                add(&mut notes, Note::Yoghurty);
            }
            if ph < 4.0 {
                add(&mut notes, Note::Tangy);
            }
            if st.acetic_share() > 0.3 {
                add(&mut notes, Note::Vinegar);
            }
            if notes.is_empty() {
                add(
                    &mut notes,
                    if ph > 5.0 {
                        Note::Floury
                    } else {
                        Note::Yoghurty
                    },
                );
            }
        }
    }
    notes
}

/// What a person could see and smell, at the starter's `as_of`.
/// Callers advance the starter first; `observe` itself never moves time.
pub fn observe(s: &Starter, env: &Env) -> Observation {
    let st = &s.state;
    let phase = phase(s, env);
    let temp = env.celsius(st.storage, s.as_of);
    let r = model::rates(st, &s.genome, temp);
    let alive = !st.is_dead() && st.storage != Storage::Dried;

    let feed_level = (st.mass_g / STARTER_DENSITY / JAR_ML).clamp(0.0, 1.0);
    let fill = (feed_level * st.rise).clamp(0.0, 1.0);
    let dome = if alive {
        let d = (st.rise_rate / 0.2).clamp(-1.0, 1.0);
        if matches!(
            phase,
            Phase::Hungry | Phase::Hooch | Phase::Sluggish | Phase::Sour
        ) {
            d.min(-0.4)
        } else {
            d
        }
    } else {
        -0.2
    };
    let activity = if alive {
        (r.gas / GAS_FULL).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bubble_size = if alive {
        let base = 0.2 + 0.5 * ((st.rise - 1.0) / 1.5).clamp(0.0, 1.0) + 0.3 * r.bloom_share;
        (base * (0.3 + 0.7 * (activity * 4.0).min(1.0))).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let hooch_darkness = 1.0 - (-st.hooch_age_h / HOOCH_DARKEN_H).exp();
    let ready_to_bake = alive
        && st.ready_streak >= model::READY_CYCLES
        && st.storage == Storage::Counter
        && !matches!(phase, Phase::Sluggish | Phase::Sour | Phase::Spoiling);

    Observation {
        phase,
        mood: mood(phase, s),
        storage: st.storage,
        fill: fill as f32,
        feed_level: feed_level as f32,
        rise: st.rise as f32,
        high_water: st.high_water as f32,
        dome: dome as f32,
        activity: activity as f32,
        bubble_size: bubble_size as f32,
        hooch_depth: (st.hooch * 0.12) as f32,
        hooch_darkness: if st.hooch > 0.01 {
            hooch_darkness as f32
        } else {
            0.0
        },
        body_colour: body_colour(s, hooch_darkness),
        spoilage: st.spoilage as f32,
        smell: smell(phase, s, r.bloom_share),
        ready_to_bake,
    }
}
