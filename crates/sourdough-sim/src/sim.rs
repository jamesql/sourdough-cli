//! `advance` and `apply`: the pure fast-forward and the care actions (spec §1, §3, §4).

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::env::Env;
use crate::genome::{FlourMix, Genome};
use crate::model::{self, STEP_COUNTER_S, STEP_FRIDGE_S};
use crate::observation::Storage;
use crate::state::{CARE_HISTORY_LEN, CareRecord, Cycle, Starter, State};

/// Where a starter can be moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Counter,
    Fridge,
}

/// What the keeper saw their real jar do, for `Action::Sync` (D20).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Observed {
    /// The real jar is at `times` its post-feed height, `hours_after_feed` after the last feed
    /// ("doubled in 5 hours" is `times: 2.0, hours_after_feed: 5.0`).
    Rise { times: f64, hours_after_feed: f64 },
    /// No visible rise this cycle.
    NoRise,
    /// A layer of hooch on the real jar.
    Hooch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Action {
    /// Keep `keep_g` of the starter (the rest is discarded) and add fresh flour and water.
    Feed {
        keep_g: f64,
        flour_g: f64,
        water_g: f64,
        flour: FlourMix,
    },
    /// Reduce the starter to `keep_g`. Concentrations are unchanged.
    Discard {
        keep_g: f64,
    },
    Stir,
    PourHooch,
    Move {
        to: Place,
    },
    /// Start drying a flake backup. Takes a real 24 h; does not consume the starter.
    Dry,
    Sync {
        observed: Observed,
    },
    /// Take `grams` for a bake and record the starter's state (a stub until the bake lands).
    TakeLevain {
        grams: f64,
    },
}

impl Action {
    /// A 1:r:r feed keeping `keep_g` grams.
    pub fn feed_ratio(keep_g: f64, r: f64, flour: FlourMix) -> Action {
        Action::Feed {
            keep_g,
            flour_g: keep_g * r,
            water_g: keep_g * r,
            flour,
        }
    }

    fn is_care(&self) -> bool {
        !matches!(self, Action::Sync { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// You cannot back up a mouldy starter (spec §6).
    Spoiling,
    /// Asked to keep or take more starter than there is.
    NotEnoughStarter,
    AlreadyThere,
    NoHooch,
    /// The feed would not fit in the jar; keep less starter.
    WouldOverflow,
    /// Flakes dry from a living culture; there is nothing to dry yet in an unfed paste.
    TooYoung,
}

/// A dried flake backup (spec §6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlakeJar {
    pub genome: Genome,
    pub maturity: f64,
    pub flour: FlourMix,
    /// When drying started; the flakes are ready 24 h later.
    pub started_at: Timestamp,
    pub ready_at: Timestamp,
}

/// The starter's state at the moment a portion was taken for a bake (04-bake §1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevainSnapshot {
    pub at: Timestamp,
    pub grams: f64,
    /// Yeast strength × closeness to peak, 0–1.
    pub vigour: f64,
    pub acid_total: f64,
    pub acetic_share: f64,
    /// Hours past the peak (0 if before or at it).
    pub hours_past_peak: f64,
    pub rise: f64,
    pub high_water: f64,
    pub maturity: f64,
    pub flour: FlourMix,
    /// The starter's age in days when the portion was taken.
    #[serde(default)]
    pub age_days: f64,
    /// Lineage generation of the starter (0 for one mixed from flour and water).
    #[serde(default)]
    pub generation: u32,
    /// The starter's genome seed; the bake derives its own seed from it.
    #[serde(default)]
    pub seed: u64,
    /// How the starter had been kept, from its care history (04-bake §1).
    #[serde(default)]
    pub care: CareSummary,
    /// The portion itself as a living culture: the genome and full state, with
    /// `mass_g` equal to `grams`. The bake keeps simulating it (the levain jar)
    /// with the starter model. `None` in snapshots saved before the bake existed;
    /// those bake from the summary numbers above.
    #[serde(default)]
    pub culture: Option<Box<Starter>>,
}

/// How a starter had been looked after, read from its care history (04-bake §1).
/// It explains the loaf; the loaf itself follows from the culture's state.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct CareSummary {
    /// Feeds in the last 14 days.
    pub feeds_14d: u32,
    /// Share of those feeds given within 3 h either side of the previous peak, 0–1.
    pub near_peak_share: f64,
    /// Longest stretch on the counter without a feed in the last 14 days, hours
    /// (including the stretch up to the moment the levain was taken).
    pub longest_gap_h: f64,
    /// Days of the last 14 spent in the fridge, by feed records.
    pub fridge_days: f64,
}

/// Window either side of a peak that counts as feeding "near the peak".
pub const NEAR_PEAK_H: f64 = 3.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Outcome {
    Fed {
        ratio: f64,
        hydration_pct: f64,
        discarded_g: f64,
        mass_g: f64,
    },
    /// A second feed within 20 minutes: a successful no-op (idempotency for agent retries).
    AlreadyFed {
        fed_at: Timestamp,
    },
    Done,
    Moved {
        to: Storage,
    },
    /// Sync applied; `vigour_change` is the multiplier applied to yeast vigour.
    Synced {
        vigour_change: f64,
    },
    Drying {
        flakes: FlakeJar,
    },
    LevainTaken {
        snapshot: LevainSnapshot,
    },
    Refused {
        reason: Refusal,
    },
    /// The starter is dead; nothing brings it back.
    Dead,
}

/// Feeds closer together than this are treated as one (spec §4).
pub const FEED_IDEMPOTENCY_S: i64 = 20 * 60;
/// Drying takes a real day (spec §4).
pub const DRY_HOURS: i64 = 24;

fn ts(s: i64) -> Timestamp {
    Timestamp::from_second(s).unwrap_or(Timestamp::MAX)
}

/// Pure fast-forward to `to` (spec §1, §3).
///
/// Integrates whole fixed steps on the grid `born_at + k·10 min` (60 min steps
/// in the fridge, starting on the hour of the grid), so splitting a span across
/// calls gives exactly the same state as one call. Partial steps are never
/// integrated: the state lags `to` by less than one step, and `as_of` records
/// `to`. If `to` is not after `as_of` (the clock went backwards), nothing changes.
pub fn advance(s: &Starter, to: Timestamp, env: &Env) -> Starter {
    if to <= s.as_of {
        return s.clone();
    }
    let mut out = s.clone();
    run(&mut out.state, &out.genome, to.as_second(), env, |_| false);
    out.as_of = to;
    out
}

/// Steps `st` forward to `to_s` (seconds), calling `stop` after each step; if it
/// returns true, stepping halts there. Returns the number of steps taken.
pub(crate) fn run(
    st: &mut State,
    g: &Genome,
    to_s: i64,
    env: &Env,
    mut stop: impl FnMut(&State) -> bool,
) -> u64 {
    let born = st.born_at.as_second();
    let mut at = st.sim_at.as_second();
    let mut steps = 0;
    let auto = env.auto_fridge_hours();
    loop {
        if st.died_at.is_some() || st.storage == Storage::Dried {
            // Nothing happens to a dead or dried culture; keep the grid position current.
            let k = (to_s - born).div_euclid(STEP_COUNTER_S);
            at = at.max(born + k * STEP_COUNTER_S);
            break;
        }
        model::auto_fridge(st, ts(at), auto);
        let k = (at - born) / STEP_COUNTER_S;
        let len = if st.storage == Storage::Fridge && (at - born) % STEP_FRIDGE_S == 0 {
            STEP_FRIDGE_S
        } else {
            STEP_COUNTER_S
        };
        if at + len > to_s {
            break;
        }
        let mid = ts(at + len / 2);
        let temp = env.celsius(st.storage, mid);
        model::step(st, g, k as u64, len as f64 / 3600.0, temp, ts(at + len));
        at += len;
        steps += 1;
        st.sim_at = ts(at);
        if stop(st) {
            break;
        }
    }
    st.sim_at = ts(at);
    steps
}

/// Applies a care action at `at` (spec §4). The starter is first advanced to `at`.
/// If `at` is before the starter's `as_of`, the action applies at `as_of`.
pub fn apply(s: &Starter, at: Timestamp, action: Action, env: &Env) -> (Starter, Outcome) {
    let mut out = advance(s, at, env);
    let at = out.as_of;
    if out.state.is_dead() {
        return (out, Outcome::Dead);
    }
    let care = action.is_care();
    let outcome = match action {
        Action::Feed {
            keep_g,
            flour_g,
            water_g,
            flour,
        } => feed(
            &mut out.state,
            &out.genome,
            at,
            keep_g,
            flour_g,
            water_g,
            flour,
        ),
        Action::Discard { keep_g } => {
            if !(keep_g.is_finite() && keep_g >= 0.0) {
                Outcome::Refused {
                    reason: Refusal::NotEnoughStarter,
                }
            } else {
                out.state.mass_g = out.state.mass_g.min(keep_g);
                Outcome::Done
            }
        }
        Action::Stir => {
            let st = &mut out.state;
            st.rise = 1.0 + (st.rise - 1.0) * (2.0 / 3.0);
            stir_in_hooch(st);
            Outcome::Done
        }
        Action::PourHooch => {
            let st = &mut out.state;
            if st.hooch < 0.01 {
                Outcome::Refused {
                    reason: Refusal::NoHooch,
                }
            } else {
                st.mass_g = (st.mass_g - hooch_grams(st)).max(0.0);
                st.hooch = 0.0;
                st.hooch_age_h = 0.0;
                Outcome::Done
            }
        }
        Action::Move { to } => {
            let st = &mut out.state;
            let target = match to {
                Place::Counter => Storage::Counter,
                Place::Fridge => Storage::Fridge,
            };
            if st.storage == target {
                Outcome::Refused {
                    reason: Refusal::AlreadyThere,
                }
            } else {
                if st.storage == Storage::Fridge && target == Storage::Counter {
                    st.cold_lag = 1.0;
                }
                st.storage = target;
                st.auto_fridged = false;
                Outcome::Moved { to: target }
            }
        }
        Action::Dry => {
            let st = &out.state;
            if st.spoilage >= model::SPOIL_VISIBLE {
                Outcome::Refused {
                    reason: Refusal::Spoiling,
                }
            } else if st.feeds == 0 {
                Outcome::Refused {
                    reason: Refusal::TooYoung,
                }
            } else {
                Outcome::Drying {
                    flakes: FlakeJar {
                        genome: out.genome.clone(),
                        maturity: st.maturity,
                        flour: st.flour,
                        started_at: at,
                        ready_at: at + SignedDuration::from_hours(DRY_HOURS),
                    },
                }
            }
        }
        Action::Sync { observed } => sync(&mut out.state, observed),
        Action::TakeLevain { grams } => {
            if !(grams.is_finite() && grams > 0.0 && grams <= out.state.mass_g) {
                Outcome::Refused {
                    reason: Refusal::NotEnoughStarter,
                }
            } else {
                let snapshot = levain_snapshot(&out, at, grams);
                out.state.mass_g -= grams;
                Outcome::LevainTaken { snapshot }
            }
        }
    };
    let changed = !matches!(
        outcome,
        Outcome::Refused { .. } | Outcome::AlreadyFed { .. }
    );
    if care && changed {
        out.state.last_care_at = at;
    }
    (out, outcome)
}

fn hooch_grams(st: &State) -> f64 {
    // A full hooch layer is about a tenth of the starter's mass.
    st.hooch * 0.10 * st.mass_g
}

fn stir_in_hooch(st: &mut State) {
    // Hooch is mostly water and alcohol with some acid; stirring it in sours the starter a little.
    st.acetic += st.hooch * 0.6;
    st.lactic += st.hooch * 0.3;
    st.hooch = 0.0;
    st.hooch_age_h = 0.0;
}

#[allow(clippy::too_many_arguments)]
fn feed(
    st: &mut State,
    g: &Genome,
    at: Timestamp,
    keep_g: f64,
    flour_g: f64,
    water_g: f64,
    flour: FlourMix,
) -> Outcome {
    if let Some(fed) = st.fed_at {
        if (at.as_second() - fed.as_second()).abs() < FEED_IDEMPOTENCY_S {
            return Outcome::AlreadyFed { fed_at: fed };
        }
    }
    if !(keep_g.is_finite() && flour_g.is_finite() && water_g.is_finite())
        || keep_g <= 0.0
        || flour_g < 0.0
        || water_g < 0.0
        || flour_g + water_g <= 0.0
    {
        return Outcome::Refused {
            reason: Refusal::NotEnoughStarter,
        };
    }
    if keep_g > st.mass_g + 1e-9 {
        return Outcome::Refused {
            reason: Refusal::NotEnoughStarter,
        };
    }
    if keep_g + flour_g + water_g > crate::observe::JAR_CAPACITY_G {
        return Outcome::Refused {
            reason: Refusal::WouldOverflow,
        };
    }
    stir_in_hooch(st);
    let discarded = st.mass_g - keep_g;
    let total = keep_g + flour_g + water_g;
    let s = keep_g / total;
    let fresh = 1.0 - s;

    // Hydration and flour by mass.
    let kept_flour = keep_g / (1.0 + st.hydration);
    let kept_water = keep_g - kept_flour;
    let new_flour = kept_flour + flour_g;
    st.hydration = if new_flour > 0.0 {
        ((kept_water + water_g) / new_flour).clamp(model::HYDRATION_MIN, model::HYDRATION_MAX)
    } else {
        st.hydration
    };
    if flour_g > 0.0 {
        st.flour = st.flour.mixed_with(kept_flour, flour, flour_g);
    }

    // Dilution, with the wild microbes that arrive on fresh flour.
    let load = model::flour_microbe_factor(flour) * (flour_g / (flour_g + water_g).max(1e-9)) * 2.0;
    let t = &g.traits;
    st.yeast = (st.yeast * s + fresh * 10f64.powf(t.yeast_load) * load).min(1.0);
    st.lab = (st.lab * s + fresh * 10f64.powf(t.lab_load) * load).min(1.0);
    st.bloom = (st.bloom * s + fresh * 10f64.powf(t.bloom_load) * load).min(1.0);
    st.aab = (st.aab * s + fresh * model::AAB_LOAD * load).min(1.0);
    st.lactic *= s;
    st.acetic *= s;
    st.food = (st.food * s + fresh).min(1.0);
    st.spoilage *= s.max(0.5);
    st.acid_stress *= 1.0 - model::FEED_STRESS_RELIEF;

    // Maturity: a successful previous cycle adds its length, at most a day. A
    // false rise is not a success: it counts only once the community has settled.
    if st.high_water >= 1.8 && st.established >= 0.5 {
        let prev = st.fed_at.unwrap_or(st.born_at);
        let hours = (at.as_second() - prev.as_second()) as f64 / 3600.0;
        st.maturity += (hours / 24.0).clamp(0.0, 1.0);
    }

    let hours_after_peak = st
        .peaked_at
        .filter(|p| *p >= st.cycle.started_at)
        .map(|p| (at.as_second() - p.as_second()) as f64 / 3600.0);
    let ratio = if keep_g > 0.0 { flour_g / keep_g } else { 0.0 };
    st.care_history.push(CareRecord {
        at,
        hours_after_peak,
        ratio,
        hydration_pct: st.hydration * 100.0,
        flour,
        storage: st.storage,
    });
    if st.care_history.len() > CARE_HISTORY_LEN {
        let excess = st.care_history.len() - CARE_HISTORY_LEN;
        st.care_history.drain(..excess);
    }

    // A cycle that is still unscored when a new feed arrives did not double in time.
    if !st.cycle.scored {
        st.ready_streak = 0;
    }
    st.cycle = Cycle {
        started_at: at,
        doubled_at: None,
        bloom_driven: false,
        scored: false,
    };
    st.mass_g = total;
    st.rise = 1.0;
    st.high_water = 1.0;
    st.rise_rate = 0.0;
    st.fed_at = Some(at);
    st.feeds += 1;
    if st.auto_fridged && st.storage == Storage::Fridge {
        // An auto-fridged starter comes back to the counter on its next feed (spec §7).
        st.storage = Storage::Counter;
        st.cold_lag = 1.0;
    }
    st.auto_fridged = false;
    Outcome::Fed {
        ratio,
        hydration_pct: st.hydration * 100.0,
        discarded_g: discarded,
        mass_g: total,
    }
}

/// Nudges hidden state toward what the keeper's real jar did (spec §1, D20).
fn sync(st: &mut State, observed: Observed) -> Outcome {
    let change = match observed {
        Observed::Rise {
            times,
            hours_after_feed,
        } => {
            if !(times.is_finite() && hours_after_feed.is_finite())
                || times < 1.0
                || hours_after_feed < 0.0
            {
                1.0
            } else {
                let model_rise = st.rise.max(st.high_water);
                // Compare the rise per hour the keeper saw with the model's so far.
                let model_rate = (model_rise - 1.0).max(0.05);
                let real_rate = (times - 1.0).max(0.05);
                let c = (real_rate / model_rate).sqrt().clamp(0.7, 1.4);
                st.rise = times.clamp(1.0, model::RISE_MAX);
                st.high_water = st.high_water.max(st.rise);
                c
            }
        }
        Observed::NoRise => {
            st.rise = 1.0 + (st.rise - 1.0) * 0.3;
            if st.high_water > 1.3 { 0.8 } else { 0.9 }
        }
        Observed::Hooch => {
            st.hooch = st.hooch.max(model::HOOCH_VISIBLE * 1.5);
            st.food = st.food.min(model::STARVE_FOOD * 0.5);
            1.0
        }
    };
    let before = st.sync_bias;
    st.sync_bias = (st.sync_bias * change).clamp(0.5, 2.0);
    let applied = st.sync_bias / before;
    st.yeast = (st.yeast * applied.sqrt()).clamp(0.0, 1.0);
    Outcome::Synced {
        vigour_change: applied,
    }
}

fn care_summary(st: &State, at: Timestamp) -> CareSummary {
    let from = at.as_second() - 14 * 86_400;
    let recent: Vec<&CareRecord> = st
        .care_history
        .iter()
        .filter(|r| r.at.as_second() >= from)
        .collect();
    let near = recent
        .iter()
        .filter(|r| r.hours_after_peak.is_some_and(|h| h.abs() <= NEAR_PEAK_H))
        .count();
    let mut longest = 0.0f64;
    let mut prev = from.max(st.born_at.as_second());
    let mut prev_counter = true;
    let mut fridge_s = 0i64;
    for r in &recent {
        let gap = r.at.as_second() - prev;
        if prev_counter {
            longest = longest.max(gap as f64 / 3600.0);
        } else {
            fridge_s += gap;
        }
        prev = r.at.as_second();
        prev_counter = r.storage == Storage::Counter;
    }
    let tail = at.as_second() - prev;
    if st.storage == Storage::Counter && prev_counter {
        longest = longest.max(tail as f64 / 3600.0);
    } else if !prev_counter {
        fridge_s += tail;
    }
    CareSummary {
        feeds_14d: recent.len() as u32,
        near_peak_share: if recent.is_empty() {
            0.0
        } else {
            near as f64 / recent.len() as f64
        },
        longest_gap_h: longest,
        fridge_days: fridge_s.max(0) as f64 / 86_400.0,
    }
}

fn levain_snapshot(s: &Starter, at: Timestamp, grams: f64) -> LevainSnapshot {
    let st = &s.state;
    let mut culture = s.clone();
    culture.state.mass_g = grams;
    let past = st
        .peaked_at
        .filter(|p| *p >= st.cycle.started_at)
        .map(|p| ((at.as_second() - p.as_second()) as f64 / 3600.0).max(0.0))
        .unwrap_or(0.0);
    let closeness = if st.high_water > 1.05 {
        ((st.rise - 1.0) / (st.high_water - 1.0)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    LevainSnapshot {
        at,
        grams,
        vigour: (st.yeast * closeness).clamp(0.0, 1.0),
        acid_total: st.total_acid(),
        acetic_share: st.acetic_share(),
        hours_past_peak: past,
        rise: st.rise,
        high_water: st.high_water,
        maturity: st.maturity,
        flour: st.flour,
        age_days: s.age_days(at),
        generation: s.genome.lineage.generation,
        seed: s.genome.seed,
        care: care_summary(st, at),
        culture: Some(Box::new(culture)),
    }
}

impl Starter {
    /// Revives a new living starter from flakes at `at`, with the same genome and
    /// lineage (spec §6). `flour_g`/`water_g` are the first feed's flour and water.
    /// It starts dormant and takes several days of feeding to become ready;
    /// flakes older than 18 months wake more slowly.
    pub fn from_flakes(flakes: &FlakeJar, at: Timestamp, flour_g: f64, water_g: f64) -> Starter {
        let mix = crate::state::NewStarter {
            seed: flakes.genome.seed,
            flour_g,
            water_g,
            flour: flakes.flour,
            lineage: flakes.genome.lineage.clone(),
        };
        let mut s = Starter::new(at, &mix);
        s.genome = flakes.genome.clone();
        let age_months = (at.as_second() - flakes.ready_at.as_second()) as f64 / (86_400.0 * 30.4);
        // Drying keeps a settled community but kills most cells; old flakes keep fewer.
        let survival = if age_months > 18.0 { 0.3 } else { 1.0 };
        let st = &mut s.state;
        st.yeast = 0.004 * survival;
        st.lab = 0.01 * survival;
        st.bloom = 0.0;
        st.established = 0.85;
        st.maturity = flakes.maturity;
        st.lactic = 1.0;
        st.cold_lag = 1.0;
        s
    }
}
