//! Whole bakes driven by a plan of when each step is taken, on a virtual
//! clock. Used by the bake tests, the `bake` example and `recipe_text`.

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::bake::{
    Bake, BakeAction, BakeForecast, COMPETENT, bake_advance, bake_apply, bake_forecast,
    bake_glance, bake_observe, bake_start,
};
use crate::env::Env;
use crate::genome::FlourMix;
use crate::loaf::{BakeStage, Loaf, ScorePattern, Shape};
use crate::recipe::Recipe;
use crate::scenario::{Schedule, run_schedule};
use crate::sim::{Action, LevainSnapshot, Outcome, Place, advance, apply};
use crate::state::{NewStarter, Starter};

/// When a step is taken.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum When {
    /// When the forecast says it is best: inside the window between ready and past.
    OnTime,
    /// This many hours after the stage began.
    After { hours: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ProofPlan {
    Counter {
        when: When,
    },
    /// Into the fridge straight after shaping, baked from cold after `hours`.
    Retard {
        hours: f64,
    },
}

/// How a baker goes about it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BakePlan {
    /// When the levain goes into the dough, from the bake's start.
    pub levain: When,
    /// Minutes of autolyse before the levain goes in (0 for none).
    pub autolyse_min: f64,
    pub folds: u8,
    pub fold_every_min: f64,
    /// When bulk ends, from the moment the levain went in.
    pub bulk: When,
    pub shape: Shape,
    pub shaping_skill: f64,
    pub bench_min: f64,
    pub proof: ProofPlan,
    pub score: ScorePattern,
    pub scoring_skill: f64,
    pub lid_on_min: f64,
    /// Minutes with the lid off; `None` takes it out when the forecast says.
    pub lid_off_min: Option<f64>,
    pub cool_min: f64,
}

impl Default for BakePlan {
    fn default() -> Self {
        BakePlan {
            levain: When::OnTime,
            autolyse_min: 45.0,
            folds: 4,
            fold_every_min: 30.0,
            bulk: When::OnTime,
            shape: Shape::Batard,
            shaping_skill: COMPETENT,
            bench_min: 25.0,
            proof: ProofPlan::Counter { when: When::OnTime },
            score: ScorePattern::SingleSlash,
            scoring_skill: COMPETENT,
            lid_on_min: 20.0,
            lid_off_min: None,
            cool_min: 90.0,
        }
    }
}

impl BakePlan {
    /// The usual overnight bake: shaped in the evening, baked from the fridge.
    pub fn overnight(hours: f64) -> BakePlan {
        BakePlan {
            proof: ProofPlan::Retard { hours },
            ..BakePlan::default()
        }
    }
}

/// One line of a bake's timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub at: Timestamp,
    pub stage: BakeStage,
    pub rise: f32,
    /// The action taken at this moment, if any.
    pub event: Option<String>,
    pub glance: String,
    /// On event rows: the forecast window for the stage just entered.
    pub ready_at: Option<Timestamp>,
    pub past_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BakeRun {
    pub bake: Bake,
    pub rows: Vec<Row>,
    pub loaf: Option<Loaf>,
}

fn hours(h: f64) -> SignedDuration {
    SignedDuration::from_secs_f64(h.max(0.0) * 3600.0)
}

fn mins(m: f64) -> SignedDuration {
    SignedDuration::from_secs_f64(m.max(0.0) * 60.0)
}

/// Fraction of the way from ready to past that counts as "on time" per stage:
/// the levain at its dome (ready an hour before the peak, past two hours after),
/// bulk in the middle of its window, the proof a little before the middle.
fn on_time(f: &BakeForecast, frac: f64, now: Timestamp) -> Timestamp {
    match (f.ready_at, f.past_at) {
        (Some(r), Some(p)) if p > r => {
            let span = (p.as_second() - r.as_second()) as f64;
            r + SignedDuration::from_secs_f64(span * frac)
        }
        (Some(r), _) => r,
        (None, Some(p)) => p,
        (None, None) => now,
    }
    .max(now)
}

struct Runner<'a> {
    b: Bake,
    env: &'a Env,
    rows: Vec<Row>,
    sample: Option<SignedDuration>,
    next_sample: Timestamp,
}

impl Runner<'_> {
    fn row(&mut self, event: Option<String>) {
        let o = bake_observe(&self.b, self.env);
        let f = event.as_ref().map(|_| bake_forecast(&self.b, self.env));
        self.rows.push(Row {
            at: self.b.as_of,
            stage: self.b.stage,
            rise: o.rise,
            event,
            glance: bake_glance(&self.b, self.env),
            ready_at: f.as_ref().and_then(|f| f.ready_at),
            past_at: f.as_ref().and_then(|f| f.past_at),
        });
    }

    fn wait_until(&mut self, t: Timestamp) {
        if let Some(step) = self.sample {
            while self.next_sample < t {
                if self.next_sample > self.b.as_of {
                    self.b = bake_advance(&self.b, self.next_sample, self.env);
                    self.row(None);
                }
                self.next_sample += step;
            }
        }
        self.b = bake_advance(&self.b, t, self.env);
    }

    fn act(&mut self, t: Timestamp, action: BakeAction, label: &str) {
        self.wait_until(t);
        let (b, _) = bake_apply(&self.b, t, action, self.env);
        self.b = b;
        self.row(Some(label.to_string()));
    }
}

/// Runs a whole bake from a levain taken at `levain.at`. `sample` adds a
/// timeline row at that interval between steps.
pub fn run_bake(
    levain: &LevainSnapshot,
    recipe: &Recipe,
    env: &Env,
    plan: &BakePlan,
    sample: Option<SignedDuration>,
) -> BakeRun {
    let b = bake_start(levain, recipe, levain.at);
    let start = b.started_at;
    let mut r = Runner {
        b,
        env,
        rows: Vec::new(),
        sample,
        next_sample: start,
    };
    let label = if recipe.build.is_some() {
        "build the levain"
    } else {
        "levain taken"
    };
    r.row(Some(label.into()));

    // Levain into the dough, with the autolyse mixed before it.
    let add_at = match plan.levain {
        When::OnTime => {
            let f = bake_forecast(&r.b, env);
            on_time(&f, 1.0 / 3.0, start)
        }
        When::After { hours: h } => start + hours(h),
    };
    // The jar has its own clock; make sure the forecast saw it up to date.
    let mix_at = (add_at - mins(plan.autolyse_min)).max(start);
    if plan.autolyse_min > 0.0 && mix_at < add_at {
        r.act(mix_at, BakeAction::Mix, "mix flour and water (autolyse)");
    }
    r.act(add_at, BakeAction::AddLevain, "add levain and salt");

    for i in 0..plan.folds {
        let t = add_at + mins(plan.fold_every_min * f64::from(i + 1));
        r.act(t, BakeAction::Fold, "stretch and fold");
    }
    let shape_at = match plan.bulk {
        When::OnTime => {
            let f = bake_forecast(&r.b, env);
            on_time(&f, 0.5, r.b.as_of)
        }
        When::After { hours: h } => (add_at + hours(h)).max(r.b.as_of),
    };
    if r.b.stage == BakeStage::Bulk || r.b.stage == BakeStage::Retard {
        // Wait in steps so an agent's dough can move itself to the fridge.
        r.act(
            shape_at,
            BakeAction::Shape {
                shape: plan.shape,
                skill: plan.shaping_skill,
            },
            "pre-shape and shape",
        );
    }
    let proof_at = r.b.as_of + mins(plan.bench_min);
    let oven_at = match plan.proof {
        ProofPlan::Counter { when } => {
            r.act(
                proof_at,
                BakeAction::Proof {
                    place: Place::Counter,
                },
                "into the banneton, on the counter",
            );
            match when {
                When::OnTime => {
                    let f = bake_forecast(&r.b, env);
                    on_time(&f, 0.4, r.b.as_of)
                }
                When::After { hours: h } => proof_at + hours(h),
            }
        }
        ProofPlan::Retard { hours: h } => {
            r.act(
                proof_at,
                BakeAction::Proof {
                    place: Place::Fridge,
                },
                "into the banneton, in the fridge",
            );
            proof_at + hours(h)
        }
    };
    r.act(
        oven_at - mins(2.0),
        BakeAction::Score {
            pattern: plan.score,
            skill: plan.scoring_skill,
        },
        "score",
    );
    r.act(oven_at, BakeAction::Oven, "into the oven, lid on");
    r.act(
        oven_at + mins(plan.lid_on_min),
        BakeAction::LidOff,
        "lid off",
    );
    let out_at = match plan.lid_off_min {
        Some(m) => r.b.as_of + mins(m),
        None => {
            let f = bake_forecast(&r.b, env);
            f.ready_at.unwrap_or(r.b.as_of + mins(22.0))
        }
    };
    r.act(out_at, BakeAction::TakeOut, "out of the oven");
    r.act(out_at + mins(plan.cool_min), BakeAction::Slice, "slice");
    let loaf = r.b.loaf.clone();
    BakeRun {
        bake: r.b,
        rows: r.rows,
        loaf,
    }
}

// ---------------------------------------------------------------------------
// Starters for named bakes
// ---------------------------------------------------------------------------

/// A well-kept starter `days` old: mixed from wholemeal, fed white flour on
/// the standard schedule (twice daily from day 2) for two weeks, then once a
/// day at 1:1:1, at 22 °C. It ends half an hour before its next feed is due.
pub fn well_kept(seed: u64, born: Timestamp, days: f64) -> Starter {
    let env = Env::fixed(22.0);
    let s = Starter::new(born, &NewStarter::king_arthur(seed, FlourMix::WHOLEMEAL));
    let first = days.min(14.0);
    let (s, _) = run_schedule(
        &s,
        &env,
        &Schedule::standard(FlourMix::WHITE),
        first * 24.0 - 0.5,
    );
    if days <= 14.0 {
        return s;
    }
    let daily = Schedule {
        first_feeds_h: vec![14.0 * 24.0],
        ..Schedule::every(24.0, FlourMix::WHITE)
    };
    let (s, _) = run_schedule(&s, &env, &daily, days * 24.0 - 0.5);
    s
}

/// A starter that was well kept for `days` and then left on the counter
/// without a feed for `idle_days`.
pub fn neglected(seed: u64, born: Timestamp, days: f64, idle_days: f64) -> Starter {
    let s = well_kept(seed, born, days);
    advance(&s, s.as_of + hours(idle_days * 24.0), &Env::fixed(22.0))
}

/// Refreshes a starter 1:1:1 keeping 50 g and takes `grams` for a bake at its
/// peak, as a baker who watches the jar would. If it never peaks within 12 h
/// (a sluggish starter), it is taken at 8 h, as a baker following the clock would.
pub fn levain_at_peak(s: &Starter, env: &Env, grams: f64) -> (Starter, LevainSnapshot) {
    let keep = 50.0f64.min(s.state.mass_g);
    let (fed, _) = apply(
        s,
        s.as_of,
        Action::feed_ratio(keep, 1.0, FlourMix::WHITE),
        env,
    );
    let f = crate::forecast::forecast(&fed, env);
    let take = match f.peak_at {
        Some(p) if p <= fed.as_of + hours(12.0) => p,
        _ => fed.as_of + hours(8.0),
    };
    let (after, outcome) = apply(&fed, take, Action::TakeLevain { grams }, env);
    match outcome {
        Outcome::LevainTaken { snapshot } => (after, snapshot),
        other => panic!("could not take levain: {other:?}"),
    }
}

/// A healthy two-month-old reference starter's levain, for timelines.
pub fn reference_levain(env: &Env, recipe: &Recipe) -> LevainSnapshot {
    let born: Timestamp = "2026-01-05T08:00:00Z".parse().expect("valid time");
    let s = well_kept(1, born, 60.0);
    levain_at_peak(&s, env, recipe.starter_needed_g()).1
}
