//! What happens next if nobody does anything (spec §6, "Forecast").

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::env::Env;
use crate::model::{HOOCH_VISIBLE, SPOIL_VISIBLE, STARVE_FOOD};
use crate::observation::Phase;
use crate::observe::{SLUGGISH_STRESS, phase_of};
use crate::sim::run;
use crate::state::Starter;

/// How far ahead `forecast` looks. Long enough to see a fridge starter die.
pub const HORIZON_DAYS: i64 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseChange {
    pub phase: Phase,
    pub at: Timestamp,
}

/// Projected times, found by simulating forward on a copy with no care.
/// Each time is `None` if the starter is already past that point or will not
/// reach it within `HORIZON_DAYS`. The auto-fridge rule applies, so an
/// agent-kept starter's dates reflect its move to the fridge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Forecast {
    /// The next peak of the current cycle.
    pub peak_at: Option<Timestamp>,
    /// Height at that peak (2.0 = doubled).
    pub peak_rise: Option<f32>,
    /// When the food runs out.
    pub hungry_at: Option<Timestamp>,
    /// When a visible layer of hooch forms.
    pub hooch_at: Option<Timestamp>,
    /// When it becomes sluggish and will need several feeds.
    pub sluggish_at: Option<Timestamp>,
    /// When the first pink streak or mould speck appears.
    pub spoiling_at: Option<Timestamp>,
    /// When mould takes the jar.
    pub dies_at: Option<Timestamp>,
    /// The next change of phase.
    pub next_phase: Option<PhaseChange>,
}

pub fn forecast(s: &Starter, env: &Env) -> Forecast {
    let g = &s.genome;
    let mut st = s.state.clone();
    let now_phase = phase_of(&s.state, g, env, s.as_of);
    let mut f = Forecast {
        peak_at: None,
        peak_rise: None,
        hungry_at: None,
        hooch_at: None,
        sluggish_at: None,
        spoiling_at: None,
        dies_at: None,
        next_phase: None,
    };
    if st.is_dead() || st.storage == crate::observation::Storage::Dried {
        return f;
    }
    let was_hungry = st.food < STARVE_FOOD;
    let had_hooch = st.hooch >= HOOCH_VISIBLE;
    let was_sluggish = was_hungry && st.acid_stress >= SLUGGISH_STRESS;
    let was_spoiling = st.spoilage >= SPOIL_VISIBLE;
    let peak_before = st.peaked_at;
    let horizon = s.as_of + SignedDuration::from_hours(HORIZON_DAYS * 24);
    run(&mut st, g, horizon.as_second(), env, |x| {
        let t = x.sim_at;
        if f.peak_at.is_none() && x.peaked_at != peak_before && f.hungry_at.is_none() {
            if let Some(p) = x.peaked_at {
                f.peak_at = Some(p);
                f.peak_rise = Some(x.high_water as f32);
            }
        }
        if !was_hungry && f.hungry_at.is_none() && x.food < STARVE_FOOD {
            f.hungry_at = Some(t);
        }
        if !had_hooch && f.hooch_at.is_none() && x.hooch >= HOOCH_VISIBLE {
            f.hooch_at = Some(t);
        }
        if !was_sluggish
            && f.sluggish_at.is_none()
            && x.food < STARVE_FOOD
            && x.acid_stress >= SLUGGISH_STRESS
        {
            f.sluggish_at = Some(t);
        }
        if !was_spoiling && f.spoiling_at.is_none() && x.spoilage >= SPOIL_VISIBLE {
            f.spoiling_at = Some(t);
        }
        if f.next_phase.is_none() {
            let p = phase_of(x, g, env, t);
            if p != now_phase {
                f.next_phase = Some(PhaseChange { phase: p, at: t });
            }
        }
        if let Some(d) = x.died_at {
            f.dies_at = Some(d);
            return true;
        }
        false
    });
    f
}
