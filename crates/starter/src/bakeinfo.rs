//! A bake as of now: what the dough looks like, which step is due and when.
//! Shared by `starter bake`, the kitchen and `agent hint`, so all three agree.

use jiff::Timestamp;
use serde_json::{Value, json};
use sourdough_sim::bake::FOLDS_PLANNED;
use sourdough_sim::{
    BakeAction, BakeForecast, BakeStage, DoughObservation, Place, Poke, ScorePattern, Shape,
    bake_describe, bake_forecast, bake_glance, bake_observe, bake_poke,
};
use sourdough_store::BakeFile;

use crate::copy;
use crate::report::ts;

/// A step the baker can take, named as its command (`starter bake <word>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Mix,
    Levain,
    Fold,
    Shape,
    Proof,
    Retard,
    Score,
    Oven,
    Lid,
    Out,
    Slice,
}

impl Step {
    /// The word after `starter bake`.
    pub fn word(self) -> &'static str {
        match self {
            Step::Mix => "mix",
            Step::Levain => "levain",
            Step::Fold => "fold",
            Step::Shape => "shape",
            Step::Proof => "proof",
            Step::Retard => "proof --retard",
            Step::Score => "score",
            Step::Oven => "oven",
            Step::Lid => "lid",
            Step::Out => "out",
            Step::Slice => "slice",
        }
    }

    /// The simulation action, with competent defaults for hands-on steps.
    pub fn action(self) -> BakeAction {
        match self {
            Step::Mix => BakeAction::Mix,
            Step::Levain => BakeAction::AddLevain,
            Step::Fold => BakeAction::Fold,
            Step::Shape => BakeAction::shape(Shape::Batard),
            Step::Proof => BakeAction::Proof {
                place: Place::Counter,
            },
            Step::Retard => BakeAction::Proof {
                place: Place::Fridge,
            },
            Step::Score => BakeAction::score(ScorePattern::SingleSlash),
            Step::Oven => BakeAction::Oven,
            Step::Lid => BakeAction::LidOff,
            Step::Out => BakeAction::TakeOut,
            Step::Slice => BakeAction::Slice,
        }
    }
}

/// The step that comes next, when it is due, and when waiting starts to cost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Next {
    pub step: Step,
    pub at: Option<Timestamp>,
    pub past: Option<Timestamp>,
}

impl Next {
    pub fn due(&self, now: Timestamp) -> bool {
        self.at.is_none_or(|t| t <= now)
    }
}

/// Everything about a bake as of its `as_of`.
#[derive(Debug, Clone)]
pub struct BakeInfo {
    pub file: BakeFile,
    pub obs: DoughObservation,
    pub forecast: BakeForecast,
    pub next: Option<Next>,
    pub poke: Option<Poke>,
}

impl BakeInfo {
    /// `file` must already be fast-forwarded (as `Store::bake` does).
    pub fn new(file: BakeFile) -> BakeInfo {
        let obs = bake_observe(&file.bake, &file.env);
        let forecast = bake_forecast(&file.bake, &file.env);
        let next = next_step(&file, &forecast);
        // The poke test is for a shaped dough.
        let poke = bake_poke(&file.bake).filter(|_| file.bake.shape.is_some());
        BakeInfo {
            file,
            obs,
            forecast,
            next,
            poke,
        }
    }

    pub fn now(&self) -> Timestamp {
        self.file.bake.as_of
    }

    pub fn stage(&self) -> BakeStage {
        self.file.bake.stage
    }

    /// The simulation's paragraph about the dough.
    pub fn describe(&self) -> String {
        bake_describe(&self.file.bake, &self.file.env)
    }

    pub fn glance(&self) -> String {
        bake_glance(&self.file.bake, &self.file.env)
    }

    pub fn json(&self) -> Value {
        let b = &self.file.bake;
        let r = &b.recipe;
        let o = &self.obs;
        let round = |v: f64| (v * 100.0).round() / 100.0;
        json!({
            "starter": {"id": self.file.starter_id, "name": self.file.starter_name},
            "keeper": self.file.keeper.to_string(),
            "started_by": self.file.started_by.to_string(),
            "started_at": ts(b.started_at),
            "stage": b.stage,
            "stage_label": copy::bake_stage_label(b.stage),
            "stage_since": ts(b.stage_since),
            "stage_hours": round(o.stage_hours as f64),
            "recipe": recipe_json(r),
            "dough": {
                "rise": round(o.rise as f64),
                "activity": round(o.activity as f64),
                "gluten": round(o.gluten as f64),
                "folds": o.folds_done,
                "dome": round(o.dome as f64),
                "shape": o.shape,
                "score_pattern": o.score_pattern,
                "crust_colour": round(o.crust_colour as f64),
                "steam": round(o.steam as f64),
                "in_fridge": b.dough.as_ref().is_some_and(|d| d.place == Place::Fridge),
            },
            "poke": self.poke,
            "auto_fridged": b.auto_fridged,
            "description": self.describe(),
            "next": self.next.map(|n| json!({
                "step": n.step.word(),
                "command": format!("starter bake {}", n.step.word()),
                "due_now": n.due(self.now()),
                "at": n.at.map(ts),
                "past_at": n.past.map(ts),
            })),
            "forecast": {
                "ready_at": self.forecast.ready_at.map(ts),
                "past_at": self.forecast.past_at.map(ts),
                "next_fold_at": self.forecast.next_fold_at.map(ts),
                "auto_fridge_at": self.forecast.auto_fridge_at.map(ts),
            },
        })
    }
}

pub fn recipe_json(r: &sourdough_sim::Recipe) -> Value {
    json!({
        "flour_g": r.flour_g, "water_g": r.water_g, "levain_g": r.levain_g, "salt_g": r.salt_g,
        "flour": copy::flour_label(&r.flour),
        "hydration_pct": (r.hydration_pct() * 10.0).round() / 10.0,
        "starter_g": r.starter_needed_g(),
        "levain_build": r.build.map(|b| json!({
            "starter_g": b.starter_g, "flour_g": b.flour_g, "water_g": b.water_g,
            "flour": copy::flour_label(&b.flour),
        })),
    })
}

/// Which step comes next and its window, read from the simulation's forecast.
pub fn next_step(file: &BakeFile, f: &BakeForecast) -> Option<Next> {
    use BakeStage as S;
    let b = &file.bake;
    let at = b.as_of;
    let n = |step, at, past| Some(Next { step, at, past });
    match b.stage {
        S::Levain => {
            // Mix the dough about 45 minutes before the levain is at its best.
            let mix = f
                .ready_at
                .map(|r| (r - jiff::SignedDuration::from_mins(45)).max(at));
            n(Step::Mix, mix, f.past_at)
        }
        S::Autolyse => n(Step::Levain, f.ready_at, f.past_at),
        S::Bulk => {
            let fold_first = b.folds < FOLDS_PLANNED
                && match (f.next_fold_at, f.ready_at) {
                    (Some(fold), Some(ready)) => fold < ready,
                    (Some(_), None) => true,
                    _ => false,
                };
            if fold_first {
                n(Step::Fold, f.next_fold_at, None)
            } else {
                n(Step::Shape, f.ready_at, f.past_at)
            }
        }
        S::BenchRest => n(Step::Proof, f.ready_at, None),
        S::Proof | S::Retard if b.shape.is_none() => n(Step::Shape, f.ready_at, f.past_at),
        S::Proof | S::Retard => {
            if b.score_pattern.is_none() {
                n(Step::Score, f.ready_at, f.past_at)
            } else {
                n(Step::Oven, f.ready_at, f.past_at)
            }
        }
        S::OvenLidOn => n(Step::Lid, f.ready_at, f.past_at),
        S::OvenLidOff => n(Step::Out, f.ready_at, f.past_at),
        S::Cooling => n(Step::Slice, f.ready_at, None),
        S::Sliced | S::Lost => None,
    }
}

/// Order of stages, for telling "already done" from "not yet".
pub fn stage_rank(s: BakeStage) -> u8 {
    use BakeStage as S;
    match s {
        S::Levain => 0,
        S::Autolyse => 1,
        S::Bulk => 2,
        S::BenchRest => 3,
        S::Proof | S::Retard => 4,
        S::OvenLidOn => 5,
        S::OvenLidOff => 6,
        S::Cooling => 7,
        S::Sliced => 8,
        S::Lost => 9,
    }
}

/// Whether `action` has in effect already been done, so a retry is a no-op.
pub fn already_done(file: &BakeFile, action: &BakeAction) -> bool {
    let b = &file.bake;
    let rank = stage_rank(b.stage);
    match action {
        BakeAction::Mix => rank >= 1,
        BakeAction::AddLevain => rank >= 2,
        BakeAction::Shape { .. } => b.shape.is_some(),
        BakeAction::Proof { place } => match place {
            Place::Counter => b.stage == BakeStage::Proof,
            Place::Fridge => b.stage == BakeStage::Retard,
        },
        BakeAction::Score { .. } => b.score_pattern.is_some(),
        BakeAction::Oven => rank >= 5,
        BakeAction::LidOff => rank >= 6,
        BakeAction::TakeOut => rank >= 7,
        BakeAction::Slice => rank >= 8,
        BakeAction::Fold | BakeAction::Abandon => false,
    }
}
