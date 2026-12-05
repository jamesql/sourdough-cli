//! The bake, from levain to slice, in real time (docs/architecture/04-bake-and-loaf.md).
//!
//! Same shape as the starter: a serialisable `Bake`, a pure `bake_advance` on a
//! fixed 10-minute grid that composes exactly, `bake_apply` for the baker's
//! actions, and read-only `bake_observe`, `bake_forecast` and `bake_describe`.
//! Nothing stops for you: the dough keeps fermenting and the loaf keeps
//! browning until someone acts.

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::bake_model::{self as bm, Dough};
use crate::env::{Env, Policy};
use crate::genome::{FlourMix, Personality};
use crate::loaf::{BakeStage, DoughObservation, Loaf, ScorePattern, Shape, StarterRef};
use crate::model;
use crate::observation::Rgb;
use crate::recipe::Recipe;
use crate::sim::{self, Action, LevainSnapshot, Place};
use crate::state::Starter;

/// Default skill for interactions that need hands at a keyboard (04-bake §2).
pub const COMPETENT: f64 = 0.7;

/// What the baker does. Each is recorded with the time it really happened.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum BakeAction {
    /// Mix the dough flour and water and leave it to autolyse.
    Mix,
    /// Add the levain and salt; the bulk clock starts.
    AddLevain,
    /// One set of stretch and folds.
    Fold,
    /// Pre-shape and shape (ends bulk); the dough rests on the bench.
    Shape {
        shape: Shape,
        skill: f64,
    },
    /// Into the banneton on the counter, or into the fridge. From bulk, the
    /// fridge means a bulk retard of the unshaped dough. From the fridge,
    /// the counter means taking it out to warm up.
    Proof {
        place: Place,
    },
    Score {
        pattern: ScorePattern,
        skill: f64,
    },
    /// Into a preheated Dutch oven, lid on.
    Oven,
    LidOff,
    TakeOut,
    Slice,
    Abandon,
}

impl BakeAction {
    pub fn shape(shape: Shape) -> BakeAction {
        BakeAction::Shape {
            shape,
            skill: COMPETENT,
        }
    }

    pub fn score(pattern: ScorePattern) -> BakeAction {
        BakeAction::Score {
            pattern,
            skill: COMPETENT,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BakeRefusal {
    /// That step does not happen at this stage.
    WrongStage,
    /// The loaf is sliced or the bake was abandoned.
    Finished,
    /// There is no levain left to add.
    NotEnoughLevain,
    /// Shape the dough before proofing, scoring or baking it.
    NotShaped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum BakeOutcome {
    Done {
        stage: BakeStage,
    },
    Folded {
        folds: u8,
        /// Gluten strength gained by this fold.
        gain: f64,
    },
    /// Bulk fermentation ended (by shaping or by a bulk retard).
    BulkEnded {
        /// Rise reached, 1.5 = 50 %.
        rise: f64,
        /// Target rise for the dough's temperature, 0.5 = 50 %.
        target: f64,
        /// Signed bulk error (0 on target).
        error: f64,
    },
    InOven {
        proof: ProofParts,
    },
    Sliced {
        loaf: Box<Loaf>,
    },
    Refused {
        reason: BakeRefusal,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BakeEvent {
    pub at: Timestamp,
    pub action: BakeAction,
    /// Done by the keeper policy (an agent's dough moving itself to the fridge).
    #[serde(default)]
    pub automatic: bool,
}

/// When each step really happened.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BakeTimes {
    pub mixed_at: Option<Timestamp>,
    pub levain_added_at: Option<Timestamp>,
    pub folds: Vec<Timestamp>,
    pub bulk_ended_at: Option<Timestamp>,
    pub shaped_at: Option<Timestamp>,
    pub proof_at: Option<Timestamp>,
    /// First time the dough went into the fridge.
    pub retard_at: Option<Timestamp>,
    pub scored_at: Option<Timestamp>,
    pub oven_at: Option<Timestamp>,
    pub lid_off_at: Option<Timestamp>,
    pub out_at: Option<Timestamp>,
    pub sliced_at: Option<Timestamp>,
}

/// The levain as it went into the dough.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LevainUse {
    pub at: Timestamp,
    pub grams: f64,
    /// Leavening power, 0–1: yeast × maturity × health × ripeness (04-bake §1).
    pub vigour: f64,
    /// 0 just fed .. 1 ripe (its food used up).
    pub ripeness: f64,
    /// Hours past the levain's peak (0 if it had not peaked).
    pub hours_past_peak: f64,
    pub maturity: f64,
    pub rise: f64,
}

/// Where bulk ended.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BulkResult {
    pub at: Timestamp,
    /// Highest rise reached in bulk.
    pub rise: f64,
    /// Gas-weighted mean dough temperature during bulk.
    pub temp_c: f64,
    pub target: f64,
    pub error: f64,
    /// Hours since the levain went in.
    pub hours: f64,
    pub starve_h: f64,
}

/// The signed proof and what it is made of (04-bake §3, `proof`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProofParts {
    /// Bulk error (signed), before weighting.
    pub bulk: f64,
    /// From how much of its food the dough has used.
    pub ferment: f64,
    /// From hours spent starving after bulk.
    pub starve: f64,
    /// From protein breakdown (long retards, over-ripe levain).
    pub breakdown: f64,
    /// Signed proof, −1 underproofed .. +1 overproofed.
    pub total: f64,
}

/// A bake in progress. Serialisable; the store saves it like a starter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bake {
    pub seed: u64,
    pub recipe: Recipe,
    /// Who made it; the caller fills in the name and keeper.
    pub starter: StarterRef,
    /// The portion taken from the starter (its culture moves into `jar`).
    pub levain: LevainSnapshot,
    pub started_at: Timestamp,
    pub as_of: Timestamp,
    pub stage: BakeStage,
    pub stage_since: Timestamp,
    /// The levain jar, simulated with the starter model until it goes in.
    pub jar: Option<Starter>,
    pub dough: Option<Dough>,
    pub levain_use: Option<LevainUse>,
    pub bulk: Option<BulkResult>,
    /// Fixed when the dough goes into the oven.
    pub proof: Option<ProofParts>,
    pub shape: Option<Shape>,
    pub shaping_skill: f64,
    pub score_pattern: Option<ScorePattern>,
    pub scoring_skill: f64,
    pub folds: u8,
    pub times: BakeTimes,
    pub events: Vec<BakeEvent>,
    /// The dough was moved to the fridge by the agent policy.
    pub auto_fridged: bool,
    pub loaf: Option<Loaf>,
}

fn ts(s: i64) -> Timestamp {
    Timestamp::from_second(s).unwrap_or(Timestamp::MAX)
}

fn hours_between(a: Timestamp, b: Timestamp) -> f64 {
    (b.as_second() - a.as_second()) as f64 / 3600.0
}

fn mins_between(a: Timestamp, b: Timestamp) -> f64 {
    (b.as_second() - a.as_second()) as f64 / 60.0
}

/// Starts a bake at `at` from a levain taken with `Action::TakeLevain`.
/// With a levain build in the recipe, the portion is fed into a levain jar at
/// `at`; without one it is used as it is. The bake's seed comes from the
/// starter and the moment the levain was taken.
pub fn bake_start(levain: &LevainSnapshot, recipe: &Recipe, at: Timestamp) -> Bake {
    let at = at.max(levain.at);
    let at = ts(at.as_second());
    let seed = levain.seed ^ (levain.at.as_second() as u64).rotate_left(23) ^ 0xB44E_0000;
    let jar = levain.culture.as_ref().map(|c| {
        let mut j: Starter = (**c).clone();
        // A fresh jar: the levain is not the starter, so the feed is always new.
        j.state.fed_at = None;
        j.state.last_care_at = j.as_of;
        if let Some(b) = recipe.build {
            // The build is fed the moment the portion is taken; the jar then
            // runs on its own clock, so `apply` here never has to advance it
            // (the kitchen does not matter for a zero-length advance).
            let env = Env::fixed(model::T_REF);
            let maturity = j.state.maturity;
            let (fed, _) = sim::apply(
                &j,
                j.as_of,
                Action::Feed {
                    keep_g: j.state.mass_g,
                    flour_g: b.flour_g,
                    water_g: b.water_g,
                    flour: b.flour,
                },
                &env,
            );
            j = fed;
            j.state.maturity = maturity;
        }
        j
    });
    let mut snapshot = levain.clone();
    snapshot.culture = None;
    Bake {
        seed,
        recipe: *recipe,
        starter: StarterRef {
            name: String::new(),
            age_days: levain.age_days.max(0.0).floor() as u32,
            generation: levain.generation + 1,
            keeper: String::new(),
        },
        levain: snapshot,
        started_at: at,
        as_of: at,
        stage: BakeStage::Levain,
        stage_since: at,
        jar,
        dough: None,
        levain_use: None,
        bulk: None,
        proof: None,
        shape: None,
        shaping_skill: COMPETENT,
        score_pattern: None,
        scoring_skill: COMPETENT,
        folds: 0,
        times: BakeTimes::default(),
        events: Vec::new(),
        auto_fridged: false,
        loaf: None,
    }
}

fn fermenting(stage: BakeStage) -> bool {
    matches!(
        stage,
        BakeStage::Bulk | BakeStage::BenchRest | BakeStage::Proof | BakeStage::Retard
    )
}

/// Pure fast-forward to `to`. The levain jar follows the starter model; the
/// dough steps on the grid `started_at + k·10 min`, so splitting a span across
/// calls gives exactly the same bake as one call. The oven and the cooling rack
/// are closed-form in the timestamps. If `to` is not after `as_of`, nothing changes.
pub fn bake_advance(b: &Bake, to: Timestamp, env: &Env) -> Bake {
    if to <= b.as_of {
        return b.clone();
    }
    let mut out = b.clone();
    run(&mut out, to.as_second(), env, |_| false);
    out.as_of = to;
    out
}

/// Steps the bake to `to_s`, calling `stop` after each dough step.
pub(crate) fn run(b: &mut Bake, to_s: i64, env: &Env, mut stop: impl FnMut(&Bake) -> bool) {
    if b.dough.is_none() {
        if let Some(jar) = &b.jar {
            b.jar = Some(sim::advance(jar, ts(to_s), env));
        }
        return;
    }
    let start = b.started_at.as_second();
    loop {
        if !fermenting(b.stage) {
            break;
        }
        let Some(d) = b.dough.as_mut() else { break };
        let at = d.sim_at.as_second();
        if at + bm::DOUGH_STEP_S > to_s {
            break;
        }
        let mid = ts(at + bm::DOUGH_STEP_S / 2);
        let ambient = match d.place {
            Place::Counter => env.kitchen.celsius_at(mid),
            Place::Fridge => env.fridge_c,
        };
        let k = (at - start).div_euclid(bm::DOUGH_STEP_S);
        bm::step(d, k as u64, bm::DOUGH_STEP_S as f64 / 3600.0, ambient);
        let now = ts(at + bm::DOUGH_STEP_S);
        d.sim_at = now;
        // An agent's dough moves itself to the fridge at the end of its bulk
        // window if nobody comes (04-bake §2, mirroring the starter's auto-fridge).
        if env.policy == Policy::Agent
            && b.stage == BakeStage::Bulk
            && d.place == Place::Counter
            && d.bulk_error() > bm::BULK_TOL
        {
            end_bulk(b, now);
            if let Some(d) = b.dough.as_mut() {
                d.place = Place::Fridge;
            }
            b.stage = BakeStage::Retard;
            b.stage_since = now;
            b.auto_fridged = true;
            b.times.retard_at.get_or_insert(now);
            b.events.push(BakeEvent {
                at: now,
                action: BakeAction::Proof {
                    place: Place::Fridge,
                },
                automatic: true,
            });
        }
        if stop(b) {
            break;
        }
    }
}

fn end_bulk(b: &mut Bake, at: Timestamp) -> Option<BulkResult> {
    let started = b.times.levain_added_at?;
    let d = b.dough.as_mut()?;
    if d.bulk_done {
        return None;
    }
    let temp = d.bulk_temp();
    let r = BulkResult {
        at,
        rise: d.high_water.max(d.rise),
        temp_c: temp,
        target: bm::bulk_target(temp),
        error: d.bulk_error(),
        hours: hours_between(started, at),
        starve_h: d.starve_h,
    };
    d.bulk_done = true;
    b.bulk = Some(r);
    b.times.bulk_ended_at = Some(at);
    Some(r)
}

/// The signed proof if the dough went into the oven now.
pub fn proof_now(b: &Bake) -> Option<ProofParts> {
    if let Some(p) = b.proof {
        return Some(p);
    }
    let d = b.dough.as_ref()?;
    let (bulk, starve_before) = match b.bulk {
        Some(r) => (r.error, r.starve_h),
        None => (d.bulk_error(), d.starve_h),
    };
    let f = d.fermented();
    let ferment = if f < bm::FERMENT_LOW {
        -(bm::FERMENT_LOW - f) / bm::FERMENT_LOW
    } else if f > bm::FERMENT_HIGH {
        bm::FERMENT_OVER * (f - bm::FERMENT_HIGH) / (1.0 - bm::FERMENT_HIGH)
    } else {
        0.0
    };
    let starve = (d.starve_h - starve_before).max(0.0) / bm::STARVE_OVER_H;
    let breakdown = (d.breakdown - bm::BREAKDOWN_FREE).max(0.0) * bm::BREAKDOWN_WEIGHT;
    let total = (bm::BULK_WEIGHT * bulk + ferment + starve + breakdown).clamp(-1.0, 1.0);
    Some(ProofParts {
        bulk,
        ferment,
        starve,
        breakdown,
        total,
    })
}

/// The poke test (research §6.1 "Final proof").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Poke {
    /// Springs straight back: underproofed.
    SpringsBack,
    /// Springs back slowly, leaving a small dent: ready.
    SlowSpring,
    /// Stays dented: overproofed.
    StaysDented,
}

/// What a floured finger pressed into the dough would show, if there is dough.
pub fn bake_poke(b: &Bake) -> Option<Poke> {
    if b.dough.is_none() || !fermenting(b.stage) {
        return None;
    }
    let p = proof_now(b)?;
    Some(if p.total < -bm::PROOF_TOL {
        Poke::SpringsBack
    } else if p.total > bm::PROOF_TOL {
        Poke::StaysDented
    } else {
        Poke::SlowSpring
    })
}

fn levain_use(jar: &Starter, at: Timestamp, grams: f64) -> LevainUse {
    let st = &jar.state;
    let past = st
        .peaked_at
        .filter(|p| *p > st.cycle.started_at)
        .map(|p| hours_between(p, at).max(0.0))
        .unwrap_or(0.0);
    // Ripe once it has used most of its food (the dome); young levain has fewer
    // working cells per gram.
    let ripeness = ((1.0 - st.food) / 0.85).clamp(0.0, 1.0);
    // Injured cells (acid stress from neglect) are relieved by the dough's feed, as in a jar.
    let vit = bm::vitality(st.acid_stress * (1.0 - model::FEED_STRESS_RELIEF));
    let lag = 1.0 - model::COLD_LAG_PENALTY * st.cold_lag;
    let vigour = st.yeast
        * model::maturity_factor(st.maturity)
        * vit
        * lag
        * st.sync_bias.min(1.0)
        * (0.55 + 0.45 * ripeness);
    LevainUse {
        at,
        grams,
        vigour: (vigour / bm::VIGOUR_REF).clamp(0.0, 1.0),
        ripeness,
        hours_past_peak: past,
        maturity: st.maturity,
        rise: st.rise,
    }
}

fn dough_colour(f: FlourMix) -> Rgb {
    let c = [
        238.0 * f.white + 205.0 * f.wholemeal + 170.0 * f.rye,
        228.0 * f.white + 178.0 * f.wholemeal + 146.0 * f.rye,
        206.0 * f.white + 138.0 * f.wholemeal + 122.0 * f.rye,
    ];
    Rgb(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8)
}

/// Crumb colour from the flour: a little warmer than raw dough.
pub(crate) fn crumb_colour(f: FlourMix) -> Rgb {
    let c = [
        242.0 * f.white + 196.0 * f.wholemeal + 160.0 * f.rye,
        226.0 * f.white + 160.0 * f.wholemeal + 128.0 * f.rye,
        190.0 * f.white + 118.0 * f.wholemeal + 104.0 * f.rye,
    ];
    Rgb(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8)
}

fn add_levain(b: &mut Bake, at: Timestamp, env: &Env) -> Result<(), BakeRefusal> {
    let r = &b.recipe;
    let autolysed = b
        .times
        .mixed_at
        .is_some_and(|m| mins_between(m, at) >= bm::AUTOLYSE_MIN);
    let (grams, lf, lw, lu, d0) = if let Some(jar) = &b.jar {
        let grams = r.levain_g.min(jar.state.mass_g);
        if grams <= 0.0 {
            return Err(BakeRefusal::NotEnoughLevain);
        }
        let st = &jar.state;
        let lf = grams / (1.0 + st.hydration);
        let lu = levain_use(jar, at, grams);
        let base = (
            st.yeast,
            st.lab,
            st.aab,
            st.established,
            st.food,
            st.lactic,
            st.acetic,
            st.acid_stress,
            st.maturity,
            st.sync_bias,
            jar.genome.traits.yeast_rate,
            jar.genome.traits.lab_rate,
            jar.genome.personality,
            st.flour,
        );
        (grams, lf, grams - lf, lu, base)
    } else {
        // A snapshot saved before the bake existed: rebuild a plausible culture
        // from its summary numbers.
        let s = &b.levain;
        let grams = r.levain_g.min(s.grams).max(0.0);
        if grams <= 0.0 {
            return Err(BakeRefusal::NotEnoughLevain);
        }
        let lf = grams / 2.0;
        let lu = LevainUse {
            at,
            grams,
            vigour: (s.vigour / bm::VIGOUR_REF).clamp(0.0, 1.0),
            ripeness: 1.0,
            hours_past_peak: s.hours_past_peak,
            maturity: s.maturity,
            rise: s.rise,
        };
        let base = (
            s.vigour.max(0.05),
            0.85,
            0.02,
            1.0,
            0.05,
            s.acid_total * (1.0 - s.acetic_share),
            s.acid_total * s.acetic_share,
            0.0,
            s.maturity,
            1.0,
            1.0,
            1.0,
            Personality::Stoic,
            s.flour,
        );
        (grams, lf, grams - lf, lu, base)
    };
    let (y, lab, aab, est, food, lac, ace, stress, mat, sync, yr, lr, pers, lflour) = d0;
    let flour_total = r.flour_g + lf;
    let water_total = r.water_g + lw;
    let mass = flour_total + water_total + r.salt_g;
    let s = grams / mass.max(1e-9);
    let strength = if autolysed {
        bm::STRENGTH_AUTOLYSED
    } else {
        bm::STRENGTH_MIXED
    } + bm::STRENGTH_PINCH;
    let start = b.started_at.as_second();
    let grid = start + (at.as_second() - start).div_euclid(bm::DOUGH_STEP_S) * bm::DOUGH_STEP_S;
    let food = (food * s + (1.0 - s)).min(1.0);
    b.dough = Some(Dough {
        sim_at: ts(grid),
        yeast: y * s,
        lab: lab * s,
        aab: aab * s,
        established: est,
        food,
        food0: food,
        lactic: lac * s,
        acetic: ace * s,
        acid_stress: stress * (1.0 - model::FEED_STRESS_RELIEF),
        maturity: mat,
        sync_bias: sync,
        yeast_rate: yr,
        lab_rate: lr,
        personality: pers,
        seed: b.seed,
        flour: r.flour.mixed_with(r.flour_g, lflour, lf),
        hydration: water_total / flour_total.max(1e-9),
        salt_pct: 100.0 * r.salt_g / flour_total.max(1e-9),
        temp_c: env.kitchen.celsius_at(at),
        place: Place::Counter,
        rise: 1.0,
        high_water: 1.0,
        rise_rate: 0.0,
        strength,
        breakdown: 0.0,
        over_ripe: (lu.hours_past_peak / bm::OVERRIPE_H).clamp(0.0, 1.0),
        starve_h: 0.0,
        cold_h: 0.0,
        bulk_wt: 0.0,
        bulk_w: 0.0,
        bulk_done: false,
    });
    b.levain_use = Some(lu);
    b.jar = None;
    Ok(())
}

fn set_stage(b: &mut Bake, stage: BakeStage, at: Timestamp) {
    b.stage = stage;
    b.stage_since = at;
}

/// Applies a baker's action at `at` (the bake is first advanced to `at`; an
/// earlier `at` applies at `as_of`). Refused actions change nothing but time.
pub fn bake_apply(b: &Bake, at: Timestamp, action: BakeAction, env: &Env) -> (Bake, BakeOutcome) {
    let mut out = bake_advance(b, at, env);
    let at = out.as_of;
    use BakeStage as S;
    let refuse = |reason| BakeOutcome::Refused { reason };
    if matches!(out.stage, S::Sliced | S::Lost) {
        return (out, refuse(BakeRefusal::Finished));
    }
    let done = |s: S| BakeOutcome::Done { stage: s };
    let outcome = match action {
        BakeAction::Mix => {
            if out.stage == S::Levain {
                out.times.mixed_at = Some(at);
                set_stage(&mut out, S::Autolyse, at);
                done(S::Autolyse)
            } else {
                refuse(BakeRefusal::WrongStage)
            }
        }
        BakeAction::AddLevain => {
            if matches!(out.stage, S::Levain | S::Autolyse) {
                match add_levain(&mut out, at, env) {
                    Ok(()) => {
                        out.times.mixed_at.get_or_insert(at);
                        out.times.levain_added_at = Some(at);
                        set_stage(&mut out, S::Bulk, at);
                        done(S::Bulk)
                    }
                    Err(r) => refuse(r),
                }
            } else {
                refuse(BakeRefusal::WrongStage)
            }
        }
        BakeAction::Fold => {
            let bulk_open = out.dough.as_ref().is_some_and(|d| !d.bulk_done);
            if out.stage == S::Bulk && bulk_open {
                let last = out
                    .times
                    .folds
                    .last()
                    .copied()
                    .or(out.times.levain_added_at)
                    .unwrap_or(at);
                let quality = (mins_between(last, at) / bm::FOLD_SPACING_MIN).clamp(0.25, 1.0);
                let d = out.dough.as_mut().expect("bulk has dough");
                let gain = bm::FOLD_GAIN * (1.0 - d.strength) * quality;
                d.strength = (d.strength + gain).min(1.0);
                // Folding knocks a little gas out.
                d.rise = 1.0 + (d.rise - 1.0) * 0.92;
                out.times.folds.push(at);
                out.folds = out.folds.saturating_add(1);
                BakeOutcome::Folded {
                    folds: out.folds,
                    gain,
                }
            } else {
                refuse(BakeRefusal::WrongStage)
            }
        }
        BakeAction::Shape { shape, skill } => {
            let skill = if skill.is_finite() {
                skill.clamp(0.0, 1.0)
            } else {
                COMPETENT
            };
            let ok = out.stage == S::Bulk || (out.stage == S::Retard && out.shape.is_none());
            if ok {
                let ended = end_bulk(&mut out, at);
                let d = out.dough.as_mut().expect("bulk has dough");
                // Pre-shaping and shaping knock out gas; a gentle, skilled hand keeps more.
                d.rise = 1.0 + (d.rise - 1.0) * (0.45 + 0.3 * skill);
                d.high_water = d.rise;
                d.strength = (d.strength + bm::SHAPE_TENSION * skill * (1.0 - d.strength)).min(1.0);
                d.place = Place::Counter;
                out.shape = Some(shape);
                out.shaping_skill = skill;
                out.times.shaped_at = Some(at);
                set_stage(&mut out, S::BenchRest, at);
                match ended {
                    Some(r) => BakeOutcome::BulkEnded {
                        rise: r.rise,
                        target: r.target,
                        error: r.error,
                    },
                    None => done(S::BenchRest),
                }
            } else {
                refuse(BakeRefusal::WrongStage)
            }
        }
        BakeAction::Proof { place } => match (out.stage, place) {
            (S::Bulk, Place::Fridge) => {
                let r = end_bulk(&mut out, at);
                if let Some(d) = out.dough.as_mut() {
                    d.place = Place::Fridge;
                }
                out.times.retard_at.get_or_insert(at);
                set_stage(&mut out, S::Retard, at);
                match r {
                    Some(r) => BakeOutcome::BulkEnded {
                        rise: r.rise,
                        target: r.target,
                        error: r.error,
                    },
                    None => done(S::Retard),
                }
            }
            (S::BenchRest, p) | (S::Proof, p @ Place::Fridge) => {
                let d = out.dough.as_mut().expect("shaped dough");
                d.place = p;
                out.times.proof_at.get_or_insert(at);
                let stage = if p == Place::Fridge {
                    out.times.retard_at.get_or_insert(at);
                    S::Retard
                } else {
                    S::Proof
                };
                set_stage(&mut out, stage, at);
                done(stage)
            }
            (S::Retard, Place::Counter) => {
                let d = out.dough.as_mut().expect("dough");
                d.place = Place::Counter;
                let stage = if out.shape.is_some() {
                    S::Proof
                } else {
                    S::Bulk
                };
                set_stage(&mut out, stage, at);
                done(stage)
            }
            _ => refuse(BakeRefusal::WrongStage),
        },
        BakeAction::Score { pattern, skill } => {
            if matches!(out.stage, S::Proof | S::Retard | S::BenchRest) {
                if out.shape.is_none() {
                    refuse(BakeRefusal::NotShaped)
                } else {
                    out.score_pattern = Some(pattern);
                    out.scoring_skill = if skill.is_finite() {
                        skill.clamp(0.0, 1.0)
                    } else {
                        COMPETENT
                    };
                    out.times.scored_at = Some(at);
                    done(out.stage)
                }
            } else {
                refuse(BakeRefusal::WrongStage)
            }
        }
        BakeAction::Oven => {
            if matches!(out.stage, S::Proof | S::Retard | S::BenchRest) {
                if out.shape.is_none() {
                    refuse(BakeRefusal::NotShaped)
                } else {
                    let p = proof_now(&out).expect("shaped dough");
                    out.proof = Some(p);
                    out.times.oven_at = Some(at);
                    set_stage(&mut out, S::OvenLidOn, at);
                    BakeOutcome::InOven { proof: p }
                }
            } else {
                refuse(BakeRefusal::WrongStage)
            }
        }
        BakeAction::LidOff => {
            if out.stage == S::OvenLidOn {
                out.times.lid_off_at = Some(at);
                set_stage(&mut out, S::OvenLidOff, at);
                done(S::OvenLidOff)
            } else {
                refuse(BakeRefusal::WrongStage)
            }
        }
        BakeAction::TakeOut => {
            if matches!(out.stage, S::OvenLidOn | S::OvenLidOff) {
                out.times.out_at = Some(at);
                set_stage(&mut out, S::Cooling, at);
                done(S::Cooling)
            } else {
                refuse(BakeRefusal::WrongStage)
            }
        }
        BakeAction::Slice => {
            if out.stage == S::Cooling {
                out.times.sliced_at = Some(at);
                set_stage(&mut out, S::Sliced, at);
                let loaf = crate::verdict::make_loaf(&out);
                out.loaf = Some(loaf.clone());
                BakeOutcome::Sliced {
                    loaf: Box::new(loaf),
                }
            } else {
                refuse(BakeRefusal::WrongStage)
            }
        }
        BakeAction::Abandon => {
            set_stage(&mut out, S::Lost, at);
            done(S::Lost)
        }
    };
    if !matches!(outcome, BakeOutcome::Refused { .. }) {
        out.events.push(BakeEvent {
            at,
            action,
            automatic: false,
        });
    }
    (out, outcome)
}

/// Oven minutes so far: (with the lid on, with it off), at `at`.
pub(crate) fn oven_minutes(b: &Bake, at: Timestamp) -> (f64, f64) {
    let Some(oven) = b.times.oven_at else {
        return (0.0, 0.0);
    };
    let end = b.times.out_at.unwrap_or(at).min(at.max(oven));
    match b.times.lid_off_at {
        Some(off) if off <= end => (mins_between(oven, off), mins_between(off, end)),
        _ => (mins_between(oven, end), 0.0),
    }
}

/// Crust colour at `at` (0 before the oven).
pub(crate) fn crust_at(b: &Bake, at: Timestamp) -> f64 {
    if b.times.oven_at.is_none() {
        return 0.0;
    }
    let sugar = b.dough.as_ref().map(bm::residual_sugar).unwrap_or(1.0);
    let (on, off) = oven_minutes(b, at);
    bm::crust_colour(on, off, sugar)
}

/// Gas production of a lively dough at 22 °C, for the activity scale.
const DOUGH_GAS_FULL: f64 = 0.45;

/// What a person could see of the dough (or levain, or loaf) right now.
pub fn bake_observe(b: &Bake, env: &Env) -> DoughObservation {
    use BakeStage as S;
    let at = b.as_of;
    let stage_hours = hours_between(b.stage_since, at).max(0.0) as f32;
    let flour = b.dough.as_ref().map(|d| d.flour).unwrap_or(b.recipe.flour);
    let mut o = DoughObservation {
        stage: b.stage,
        stage_hours,
        rise: 1.0,
        activity: 0.0,
        gluten: 0.0,
        folds_done: b.folds,
        dome: 0.0,
        colour: dough_colour(flour),
        shape: b.shape,
        score_pattern: b.score_pattern,
        crust_colour: 0.0,
        spring_progress: 0.0,
        steam: 0.0,
    };
    match b.stage {
        S::Levain => {
            if let Some(jar) = &b.jar {
                let jo = crate::observe::observe(jar, env);
                o.rise = jo.rise;
                o.activity = jo.activity;
                o.dome = jo.dome;
                o.colour = jo.body_colour;
            }
        }
        S::Autolyse => {
            o.gluten = if b
                .times
                .mixed_at
                .is_some_and(|m| mins_between(m, at) >= bm::AUTOLYSE_MIN)
            {
                bm::STRENGTH_AUTOLYSED as f32
            } else {
                bm::STRENGTH_MIXED as f32
            };
        }
        _ => {}
    }
    if let Some(d) = &b.dough {
        if fermenting(b.stage) || b.stage == S::Lost {
            o.rise = d.rise as f32;
            o.activity = (d.gas() / DOUGH_GAS_FULL).clamp(0.0, 1.0) as f32;
            o.gluten = d.gluten() as f32;
            let mut dome = (d.rise_rate / 0.06).clamp(-1.0, 1.0);
            if b.shape.is_some() && dome >= 0.0 {
                // A shaped dough holds a domed top from its surface tension.
                dome = (dome + 0.4 * d.gluten()).min(1.0);
            }
            if d.fermented() > 0.97 && d.rise_rate <= 0.0 {
                dome = dome.min(-0.3 - 0.5 * (d.starve_h / bm::STARVE_OVER_H).min(1.0));
            }
            o.dome = dome.clamp(-1.0, 1.0) as f32;
        } else {
            o.rise = d.rise as f32;
            o.gluten = d.gluten() as f32;
        }
    }
    if let Some(oven) = b.times.oven_at {
        o.crust_colour = crust_at(b, at) as f32;
        let (on, off) = oven_minutes(b, at);
        o.spring_progress = (1.0 - (-(on + off) / bm::SPRING_TAU_MIN).exp()) as f32;
        o.steam = match b.stage {
            S::OvenLidOn => 0.2,
            S::OvenLidOff => {
                let since = b
                    .times
                    .lid_off_at
                    .map(|t| mins_between(t, at))
                    .unwrap_or(0.0);
                (0.15 + 0.85 * (-since / 4.0).exp()) as f32
            }
            S::Cooling | S::Sliced => {
                let out = b.times.out_at.unwrap_or(oven);
                (0.8 * (-mins_between(out, at) / 30.0).exp()) as f32
            }
            _ => 0.0,
        };
        if b.times.out_at.is_some() {
            o.spring_progress = 1.0;
        }
        o.dome = 0.0;
        o.activity = 0.0;
    }
    o
}

/// When the current stage is likely to be ready, and when it will be past saving.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BakeForecast {
    pub stage: BakeStage,
    /// When the next step is due (now or later); `None` if it does not apply.
    pub ready_at: Option<Timestamp>,
    /// When waiting longer starts to cost the loaf: the levain over-ripe, bulk
    /// past its window, the dough overproofed, the crust burnt.
    pub past_at: Option<Timestamp>,
    /// During the first hours of bulk, when the next set of folds is due.
    pub next_fold_at: Option<Timestamp>,
    /// For an agent-kept dough, when it will move itself to the fridge.
    pub auto_fridge_at: Option<Timestamp>,
}

/// How far ahead the dough forecast looks.
pub const BAKE_HORIZON_H: i64 = 120;
/// Sets of folds the forecast prompts for, every `FOLD_SPACING_MIN`.
pub const FOLDS_PLANNED: u8 = 4;

fn scan_dough(
    b: &Bake,
    env: &Env,
    ready: impl Fn(&Bake) -> bool,
    past: impl Fn(&Bake) -> bool,
) -> (Option<Timestamp>, Option<Timestamp>, Option<Timestamp>) {
    let mut sim = b.clone();
    let mut r = if ready(&sim) { Some(b.as_of) } else { None };
    let mut p = if past(&sim) { Some(b.as_of) } else { None };
    let mut fridge = None;
    let was_auto = sim.auto_fridged;
    let horizon = b.as_of + SignedDuration::from_hours(BAKE_HORIZON_H);
    run(&mut sim, horizon.as_second(), env, |x| {
        let t = x.dough.as_ref().map(|d| d.sim_at).unwrap_or(x.as_of);
        if r.is_none() && ready(x) {
            r = Some(t);
        }
        if p.is_none() && past(x) {
            p = Some(t);
        }
        if fridge.is_none() && !was_auto && x.auto_fridged {
            fridge = Some(t);
        }
        r.is_some() && p.is_some()
    });
    (r, p, fridge)
}

pub fn bake_forecast(b: &Bake, env: &Env) -> BakeForecast {
    use BakeStage as S;
    let at = b.as_of;
    let mut f = BakeForecast {
        stage: b.stage,
        ready_at: None,
        past_at: None,
        next_fold_at: None,
        auto_fridge_at: None,
    };
    let mins = |m: f64| SignedDuration::from_secs_f64(m * 60.0);
    let levain_window = |b: &Bake| -> (Option<Timestamp>, Option<Timestamp>) {
        let Some(jar) = &b.jar else {
            return (Some(at), None);
        };
        let st = &jar.state;
        let peaked = st.peaked_at.filter(|p| *p > st.cycle.started_at);
        if let Some(p) = peaked {
            return (Some(at), Some(p + SignedDuration::from_hours(2)));
        }
        let fc = crate::forecast::forecast(jar, env);
        match fc.peak_at {
            Some(p) => (
                Some((p - SignedDuration::from_hours(1)).max(at)),
                Some(p + SignedDuration::from_hours(2)),
            ),
            None => (Some(at), None),
        }
    };
    match b.stage {
        S::Levain => {
            let (r, p) = levain_window(b);
            f.ready_at = r;
            f.past_at = p;
        }
        S::Autolyse => {
            let (r, p) = levain_window(b);
            let mixed = b.times.mixed_at.unwrap_or(at);
            let soak = (mixed + mins(30.0)).max(at);
            f.ready_at = Some(r.map_or(soak, |r| r.max(soak)));
            f.past_at = p;
        }
        S::Bulk => {
            let (r, p, fridge) = scan_dough(
                b,
                env,
                |x| {
                    x.dough
                        .as_ref()
                        .is_some_and(|d| d.bulk_done || d.bulk_error() >= -bm::BULK_TOL)
                },
                |x| {
                    x.dough
                        .as_ref()
                        .is_some_and(|d| d.bulk_error() > bm::BULK_TOL)
                },
            );
            f.ready_at = r;
            f.past_at = p;
            f.auto_fridge_at = fridge;
            if b.folds < FOLDS_PLANNED {
                let last = b
                    .times
                    .folds
                    .last()
                    .copied()
                    .or(b.times.levain_added_at)
                    .unwrap_or(at);
                f.next_fold_at = Some((last + mins(bm::FOLD_SPACING_MIN)).max(at));
            }
        }
        S::BenchRest | S::Proof | S::Retard => {
            let since = b.stage_since;
            let retard = b.stage == S::Retard && b.shape.is_some();
            let min_until = if retard {
                since + SignedDuration::from_secs_f64(bm::RETARD_MIN_H * 3600.0)
            } else if b.stage == S::BenchRest {
                since + mins(20.0)
            } else {
                since
            };
            let (r, p, _) = scan_dough(
                b,
                env,
                |x| {
                    let t = x.dough.as_ref().map(|d| d.sim_at).unwrap_or(x.as_of);
                    t >= min_until && proof_now(x).is_some_and(|p| p.total >= -bm::PROOF_TOL)
                },
                |x| proof_now(x).is_some_and(|p| p.total > bm::PROOF_TOL),
            );
            f.ready_at = r;
            f.past_at = p;
            if b.shape.is_none() {
                // An unshaped dough in the fridge (a bulk retard): shape it once cold.
                f.ready_at = Some((since + SignedDuration::from_hours(3)).max(at));
            }
        }
        S::OvenLidOn => {
            let oven = b.times.oven_at.unwrap_or(at);
            f.ready_at = Some((oven + mins(20.0)).max(at));
            f.past_at = Some(oven + mins(30.0));
        }
        S::OvenLidOff => {
            let mut t = at;
            let end = at + SignedDuration::from_hours(4);
            while t < end {
                let c = crust_at(b, t);
                let (on, off) = oven_minutes(b, t);
                if f.ready_at.is_none() && c >= 0.55 && bm::doneness(on + off) >= 0.95 {
                    f.ready_at = Some(t);
                }
                if c >= bm::BURNT {
                    f.past_at = Some(t);
                    break;
                }
                t += mins(1.0);
            }
        }
        S::Cooling => {
            let out = b.times.out_at.unwrap_or(at);
            f.ready_at = Some((out + mins(60.0)).max(at));
        }
        S::Sliced | S::Lost => {}
    }
    f
}

pub(crate) fn duration(secs: i64) -> String {
    let mins = (secs.max(0) + 30) / 60;
    let (h, m) = (mins / 60, mins % 60);
    if h >= 48 {
        format!("{} days", (h + 12) / 24)
    } else if h > 0 {
        format!("{h} h {m:02} m")
    } else {
        format!("{m} m")
    }
}

pub(crate) fn stage_name(s: BakeStage) -> &'static str {
    match s {
        BakeStage::Levain => "Levain",
        BakeStage::Autolyse => "Autolyse",
        BakeStage::Bulk => "Bulk fermentation",
        BakeStage::BenchRest => "Bench rest",
        BakeStage::Proof => "Final proof",
        BakeStage::Retard => "Cold retard",
        BakeStage::OvenLidOn => "In the oven, lid on",
        BakeStage::OvenLidOff => "In the oven, lid off",
        BakeStage::Cooling => "Cooling",
        BakeStage::Sliced => "Sliced",
        BakeStage::Lost => "Abandoned",
    }
}

pub(crate) fn crust_words(c: f64) -> &'static str {
    match c {
        c if c < 0.15 => "pale and matt",
        c if c < 0.35 => "pale gold",
        c if c < 0.5 => "golden",
        c if c < 0.68 => "deep golden",
        c if c < 0.85 => "mahogany",
        c if c < bm::BURNT => "very dark",
        _ => "burnt black at the edges",
    }
}

fn pct(rise: f64) -> String {
    format!("{:.0} %", ((rise - 1.0) * 100.0).max(0.0))
}

/// A short paragraph: what the dough looks and feels like, and what a baker
/// would do next. Times are relative to the bake's `as_of`.
pub fn bake_describe(b: &Bake, env: &Env) -> String {
    use BakeStage as S;
    let o = bake_observe(b, env);
    let f = bake_forecast(b, env);
    let at = b.as_of;
    let mut lines: Vec<String> = Vec::new();
    let since = duration((o.stage_hours as f64 * 3600.0) as i64);
    let kitchen = env.kitchen.celsius_at(at);
    let head = match b.stage {
        S::Retard => format!("{}, {since} in the fridge.", stage_name(b.stage)),
        S::Sliced | S::Lost => format!("{}.", stage_name(b.stage)),
        _ => format!(
            "{}, {since} in. Kitchen {kitchen:.0} °C.",
            stage_name(b.stage)
        ),
    };
    lines.push(head);
    lines.push(look(b, &o));
    let next = next_step(b, &f, at);
    if !next.is_empty() {
        lines.push(next);
    }
    lines.join(" ")
}

/// One sentence on what the dough (or levain, or loaf) looks and feels like.
pub fn bake_glance(b: &Bake, env: &Env) -> String {
    look(b, &bake_observe(b, env))
}

fn look(b: &Bake, o: &DoughObservation) -> String {
    use BakeStage as S;
    match b.stage {
        S::Levain => {
            if b.jar.is_some() {
                let dome = if o.rise < 1.3 && o.dome >= -0.15 {
                    "starting to rise"
                } else if o.dome > 0.3 {
                    "domed and still climbing"
                } else if o.dome < -0.15 {
                    "past its dome and starting to fall"
                } else if o.rise > 1.5 {
                    "full and domed"
                } else {
                    "only just stirring"
                };
                format!(
                    "The levain jar has risen {} and is {dome}.",
                    pct(o.rise as f64)
                )
            } else {
                "The levain is ready in its jar.".to_string()
            }
        }
        S::Autolyse => "Flour and water rest as a shaggy mass, slowly turning smooth.".to_string(),
        S::Bulk | S::BenchRest | S::Proof | S::Retard => {
            let d = b.dough.as_ref().expect("dough");
            let bubbles = match o.activity {
                a if a > 0.6 => "big bubbles at the edges and on top",
                a if a > 0.3 => "plenty of small bubbles",
                a if a > 0.1 => "a few bubbles",
                _ => "hardly a bubble",
            };
            let feel = match o.gluten {
                g if g > 0.75 => "smooth, strong and springy",
                g if g > 0.55 => "smooth and holding its shape",
                g if g > 0.4 => "soft and a little slack",
                _ => "slack and sticky",
            };
            let surface = if o.dome < -0.25 {
                "the top has sunk and the dough smells boozy"
            } else if o.dome > 0.3 {
                "the top is domed"
            } else {
                "the top is level"
            };
            let place = match d.place {
                Place::Fridge if d.temp_c > 12.0 => format!(
                    " It is in the fridge, still {:.0} °C inside; it takes a few hours to chill through.",
                    d.temp_c
                ),
                Place::Fridge => format!(" It is cold ({:.0} °C inside).", d.temp_c),
                Place::Counter if d.temp_c < 12.0 => format!(
                    " It is still cold from the fridge ({:.0} °C inside).",
                    d.temp_c
                ),
                Place::Counter => String::new(),
            };
            format!(
                "Risen {} with {bubbles}; {surface}. It feels {feel}.{place}",
                pct(d.rise)
            )
        }
        S::OvenLidOn => "Under the lid the loaf is springing in the steam.".to_string(),
        S::OvenLidOff | S::Cooling => {
            let c = crust_words(o.crust_colour as f64);
            if b.stage == S::Cooling {
                format!("On the rack, crust {c}, still crackling as it cools.")
            } else {
                format!("Lid off: the crust is {c}.")
            }
        }
        S::Sliced => b
            .loaf
            .as_ref()
            .map(|l| format!("Sliced. {}", l.tasting_note))
            .unwrap_or_else(|| "Sliced.".to_string()),
        S::Lost => "The dough was given up.".to_string(),
    }
}

fn next_step(b: &Bake, f: &BakeForecast, at: Timestamp) -> String {
    use BakeStage as S;
    let rel = |t: Timestamp| {
        let s = t.as_second() - at.as_second();
        if s <= 60 {
            "now".to_string()
        } else {
            format!("in about {}", duration(s))
        }
    };
    match b.stage {
        S::Levain => {
            let past = f
                .past_at
                .map(|p| format!(" It will be past its best {}.", rel(p)))
                .unwrap_or_default();
            match f.ready_at {
                Some(r) if r <= at => format!(
                    "Ready to use: mix the dough (or add it straight to an autolysed dough).{past}"
                ),
                Some(r) => format!(
                    "Mix the flour and water about an hour before it peaks, {}.{past}",
                    rel(r)
                ),
                None => "Use it when it domes.".to_string(),
            }
        }
        S::Autolyse => match f.ready_at {
            Some(r) if r <= at => "Add the levain and salt and pinch them in.".to_string(),
            Some(r) => format!("Add the levain and salt {}.", rel(r)),
            None => "Add the levain and salt.".to_string(),
        },
        S::Bulk => {
            let d = b.dough.as_ref().expect("dough");
            let target = bm::bulk_target(d.bulk_temp());
            let mut s = format!(
                "At {:.0} °C bulk is done at about {:.0} % rise.",
                d.bulk_temp(),
                target * 100.0
            );
            if let Some(n) = f.next_fold_at {
                s.push_str(&format!(" Next stretch and fold {}.", rel(n)));
            }
            match (f.ready_at, f.past_at) {
                (Some(r), _) if r <= at && f.past_at.is_none_or(|p| p > at) => {
                    s.push_str(" It is ready: shape it now.")
                }
                (_, Some(p)) if p <= at => {
                    s.push_str(" It has gone past: shape it now and proof it short, or chill it.")
                }
                (Some(r), Some(p)) => s.push_str(&format!(
                    " Ready {}, past its best {}.",
                    rel(r),
                    rel(p)
                )),
                (Some(r), None) => s.push_str(&format!(" Ready {}.", rel(r))),
                _ => {}
            }
            if let Some(t) = f.auto_fridge_at {
                s.push_str(&format!(
                    " If nobody comes it moves itself to the fridge {}.",
                    rel(t)
                ));
            }
            s
        }
        S::BenchRest => "Let it rest 20–30 minutes, then into the banneton: counter for a few hours, or the fridge overnight.".to_string(),
        S::Proof | S::Retard => {
            if b.shape.is_none() {
                "Bulk-retarding in the fridge: shape it straight from cold.".to_string()
            } else {
                let poke = match bake_poke(b) {
                    Some(Poke::SpringsBack) => "A poke springs straight back: not yet.",
                    Some(Poke::SlowSpring) => "A poke springs back slowly: ready to bake.",
                    Some(Poke::StaysDented) => "A poke stays dented: it is overproofed.",
                    None => "",
                };
                let when = match (f.ready_at, f.past_at) {
                    (Some(r), Some(p)) if r > at => {
                        format!(" Bake {}; it will be overproofed {}.", rel(r), rel(p))
                    }
                    (_, Some(p)) if p > at => {
                        format!(" Score and bake; it will be overproofed {}.", rel(p))
                    }
                    (Some(r), None) if r > at => format!(" Bake {}.", rel(r)),
                    _ => " Score it and bake it now.".to_string(),
                };
                format!("{poke}{when}")
            }
        }
        S::OvenLidOn => match f.ready_at {
            Some(r) if r <= at => "Take the lid off now to let the crust colour.".to_string(),
            Some(r) => format!("Take the lid off {}.", rel(r)),
            None => String::new(),
        },
        S::OvenLidOff => match (f.ready_at, f.past_at) {
            (_, Some(p)) if p <= at => "It is burning: take it out.".to_string(),
            (Some(r), Some(p)) if r > at => {
                format!("Take it out {}; it burns {}.", rel(r), rel(p))
            }
            (_, Some(p)) => format!("Take it out when the colour is right; it burns {}.", rel(p)),
            _ => "Take it out.".to_string(),
        },
        S::Cooling => match f.ready_at {
            Some(r) if r > at => format!(
                "Let it cool before slicing, {}; a hot loaf slices gummy.",
                rel(r)
            ),
            _ => "Cool enough to slice.".to_string(),
        },
        S::Sliced | S::Lost => String::new(),
    }
}
