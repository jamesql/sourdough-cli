//! The living state of a starter and the snapshot type that is saved to disk.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::genome::{FlourMix, Genome, Lineage};
use crate::model;
use crate::observation::Storage;

/// One record in the bounded care history kept for the bake (01-simulation §2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CareRecord {
    pub at: Timestamp,
    /// Hours between the previous peak and this feed (negative: fed before it peaked;
    /// `None`: there was no peak in the previous cycle).
    pub hours_after_peak: Option<f64>,
    /// Fresh flour to starter kept, by weight (1.0 for 1:1:1, 5.0 for 1:5:5).
    pub ratio: f64,
    /// Hydration of the jar after the feed, percent.
    pub hydration_pct: f64,
    pub flour: FlourMix,
    pub storage: Storage,
}

/// Bookkeeping for the current feed cycle, used for the readiness test
/// ("doubles within 6–8 h of feeding, on two consecutive cycles").
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cycle {
    /// When this cycle began (the last feed, or birth).
    pub started_at: Timestamp,
    /// When the starter first reached double its post-feed height this cycle.
    pub doubled_at: Option<Timestamp>,
    /// Whether that doubling was mostly bloom gas (a false rise).
    #[serde(default)]
    pub bloom_driven: bool,
    /// Whether this cycle has been scored for readiness yet.
    pub scored: bool,
}

/// Hidden simulation state. Ranges are kept by `model::step`; see the property tests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    /// Yeast, 0–1 of a full culture: leavening power.
    pub yeast: f64,
    /// Lactic acid bacteria, 0–1: acid production and mould defence.
    pub lab: f64,
    /// Early gas-producing bacteria behind the false rise, 0–1.
    pub bloom: f64,
    /// Acetic acid bacteria, 0–1: vinegar note, slightly suppresses rise.
    pub aab: f64,
    /// How settled the acid-tolerant community is, 0–1; gates yeast during creation.
    pub established: f64,
    /// Available sugars, 0–1 (1 = freshly fed).
    pub food: f64,
    /// Acid pools, arbitrary units; `ph()` is derived from their sum.
    pub lactic: f64,
    pub acetic: f64,
    /// Water to flour by weight, 0.5–1.25 (50–125 %).
    pub hydration: f64,
    pub flour: FlourMix,
    pub mass_g: f64,
    /// Height relative to the post-feed level: 1.0 unrisen, 2.0 doubled, at most 3.0.
    pub rise: f64,
    /// Highest `rise` since the last feed.
    pub high_water: f64,
    /// Rate of change of `rise`, per hour, over the last step (drives the dome).
    pub rise_rate: f64,
    /// Hooch layer, 0–1.
    pub hooch: f64,
    /// Temperature-scaled hours the current hooch has been sitting (darkens it).
    pub hooch_age_h: f64,
    /// Mould or pink-streak progress, 0–1; 1 is death.
    pub spoilage: f64,
    /// Accumulated acid stress under starvation (pH-hours, temperature-scaled).
    /// This is what lets starving lactic bacteria "kill themselves" (Gänzle, via Scienceline).
    pub acid_stress: f64,
    /// 1 just after leaving the fridge, decaying to 0 over about a cycle.
    pub cold_lag: f64,
    /// 0 when mixed from dry flour, ramping to 1 as its microbes rehydrate and wake.
    #[serde(default = "one")]
    pub wake: f64,
    /// Days of successful feed cycles; grows at most one per day.
    pub maturity: f64,
    /// Multiplier the keeper's `Sync` reports have nudged yeast vigour by (0.5–2).
    pub sync_bias: f64,
    pub storage: Storage,
    /// Set when the starter was moved to the fridge by the auto-fridge rule.
    pub auto_fridged: bool,
    pub born_at: Timestamp,
    pub fed_at: Option<Timestamp>,
    pub peaked_at: Option<Timestamp>,
    pub died_at: Option<Timestamp>,
    /// Last care action (feed, stir, move...), for auto-fridging.
    pub last_care_at: Timestamp,
    /// The step grid point the dynamics have been integrated to. Always on the
    /// grid `born_at + k * 10 min`, and never after the starter's `as_of`.
    pub sim_at: Timestamp,
    pub cycle: Cycle,
    /// Consecutive cycles that doubled within 8 h of feeding.
    pub ready_streak: u32,
    /// The first time the starter passed the readiness test.
    pub first_ready_at: Option<Timestamp>,
    pub feeds: u32,
    pub care_history: Vec<CareRecord>,
}

impl State {
    /// pH from the acid pools; see `model::ph_of`.
    pub fn ph(&self) -> f64 {
        model::ph_of(self.lactic + self.acetic, self.flour)
    }

    pub fn total_acid(&self) -> f64 {
        self.lactic + self.acetic
    }

    pub fn acetic_share(&self) -> f64 {
        let t = self.total_acid();
        if t > 0.0 { self.acetic / t } else { 0.0 }
    }

    pub fn is_dead(&self) -> bool {
        self.died_at.is_some()
    }
}

/// A starter as saved: fixed genome, current state, and the time the snapshot is for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Starter {
    pub genome: Genome,
    pub state: State,
    pub as_of: Timestamp,
}

/// How a new starter is mixed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewStarter {
    pub seed: u64,
    pub flour_g: f64,
    pub water_g: f64,
    pub flour: FlourMix,
    pub lineage: Lineage,
}

impl NewStarter {
    /// King Arthur's day-1 mix: 113 g flour and 113 g water.
    pub fn king_arthur(seed: u64, flour: FlourMix) -> NewStarter {
        NewStarter {
            seed,
            flour_g: 113.0,
            water_g: 113.0,
            flour,
            lineage: Lineage::default(),
        }
    }
}

fn one() -> f64 {
    1.0
}

/// Maximum entries in `care_history` (01-simulation §2).
pub const CARE_HISTORY_LEN: usize = 30;

impl Starter {
    /// Mixes a new starter from flour and water at `at` (day 0).
    pub fn new(at: Timestamp, mix: &NewStarter) -> Starter {
        let genome = Genome::from_seed(mix.seed, mix.flour, mix.lineage.clone());
        let born_at = Timestamp::from_second(at.as_second()).unwrap_or(at);
        let flour_g = mix.flour_g.max(1.0);
        let water_g = mix.water_g.max(0.0);
        let t = &genome.traits;
        let load = model::flour_microbe_factor(mix.flour);
        let state = State {
            yeast: 10f64.powf(t.yeast_load) * load,
            lab: 10f64.powf(t.lab_load) * load,
            bloom: 10f64.powf(t.bloom_load) * load,
            aab: model::AAB_LOAD * load,
            established: 0.0,
            food: 1.0,
            lactic: 0.0,
            acetic: 0.0,
            hydration: (water_g / flour_g).clamp(model::HYDRATION_MIN, model::HYDRATION_MAX),
            flour: mix.flour,
            mass_g: flour_g + water_g,
            rise: 1.0,
            high_water: 1.0,
            rise_rate: 0.0,
            hooch: 0.0,
            hooch_age_h: 0.0,
            spoilage: 0.0,
            acid_stress: 0.0,
            cold_lag: 0.0,
            wake: 0.0,
            maturity: 0.0,
            sync_bias: 1.0,
            storage: Storage::Counter,
            auto_fridged: false,
            born_at,
            fed_at: None,
            peaked_at: None,
            died_at: None,
            last_care_at: born_at,
            sim_at: born_at,
            cycle: Cycle {
                started_at: born_at,
                doubled_at: None,
                bloom_driven: false,
                scored: false,
            },
            ready_streak: 0,
            first_ready_at: None,
            feeds: 0,
            care_history: Vec::new(),
        };
        Starter {
            genome,
            state,
            as_of: born_at,
        }
    }

    /// Age in days at `at` (0.0 at birth).
    pub fn age_days(&self, at: Timestamp) -> f64 {
        (at.as_second() - self.state.born_at.as_second()) as f64 / 86_400.0
    }
}
