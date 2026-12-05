//! Constants and per-step dynamics for the dough (04-bake-and-loaf §2–3).
//!
//! The dough ferments with the starter's own microbiology: the same growth
//! rates, temperature law, Monod food term, acid production and acetic share
//! from `model.rs`, applied to the levain's yeast and lactic bacteria diluted
//! into fresh flour, water and salt. What is added here is only what a dough
//! has and a jar does not: salt, gluten, a dough's own temperature, a tub
//! instead of a jar, and the oven.
//!
//! As in `model.rs`, each constant names its source in
//! docs/research/04-sourdough-science.md. "Fitted" means tuned until the bake
//! calibration tests (tests/bake.rs) matched the sourced timeline; "guess"
//! means no source quantifies it and the value is a judgement inside what
//! bakers describe.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::genome::{FlourMix, Personality};
use crate::model::{
    self, AAB_RISE_PENALTY, ACID_TRICKLE, GAS_LAB, K_ACID, K_FOOD_USE, K_LAB_STARVE,
    K_YEAST_STARVE, MU_LAB, MU_YEAST, PH_LAB_STOP, T_OPT_LAB, T_OPT_YEAST, USE_LAB, USE_YEAST,
};
use crate::sim::Place;

// ---------------------------------------------------------------------------
// Stepping
// ---------------------------------------------------------------------------

/// Dough step, seconds, on the grid `started_at + k·10 min` (as the starter).
pub const DOUGH_STEP_S: i64 = 600;

// ---------------------------------------------------------------------------
// Salt (research §6.1: salt about 2 %)
// ---------------------------------------------------------------------------

/// Fractional slowing of yeast per percent of salt (baker's percentage). Salt
/// is well known to slow fermentation; no source in the research quantifies
/// it for sourdough. 2 % salt slowing yeast by about a fifth is a guess at the
/// size bakers describe ("a salt-free dough races").
pub const SALT_YEAST_PER_PCT: f64 = 0.10;
/// Lactic bacteria tolerate salt better than yeast. Guess.
pub const SALT_LAB_PER_PCT: f64 = 0.05;

// ---------------------------------------------------------------------------
// Gas and rise in a dough
// ---------------------------------------------------------------------------

/// Rise per unit gas per hour in a tub of dough. Plays the role of
/// `model::K_RISE` for a jar. Fitted so a 20 % levain dough at 75 % hydration
/// made with a ripe, mature levain rises about 50 % in 5–7 h at 24 °C and
/// about 75 % in 8–12 h at 21 °C (The Sourdough Journey's chart, research §6.1).
pub const DOUGH_K_RISE: f64 = 1.05;
/// The most a strong dough can rise above its mixed volume (2.6x). Doughs
/// left to peak in a tub commonly reach a little over double. Guess.
pub const DOUGH_ROOM: f64 = 1.6;
/// Foam collapse per hour once the food is gone (the jar uses
/// `model::K_COLLAPSE`); a dough is stiffer than a starter and sags more
/// slowly. Guess, giving an overproofed dough that slumps over a few hours.
pub const DOUGH_COLLAPSE: f64 = 0.18;

// ---------------------------------------------------------------------------
// Dough temperature
// ---------------------------------------------------------------------------

/// Time constant for a dough of about 1 kg to follow its surroundings, hours.
/// Bakers who probe a banneton report the core taking 3–4 h to get close to
/// fridge temperature; a first-order lag with 1.5 h reaches 95 % in 4.5 h.
/// Guess from those reports.
pub const DOUGH_TAU_H: f64 = 1.5;
/// Dough below this is "cold" for blistering (CO₂ held in solution, research
/// §6.2 "Blistering"). Guess.
pub const COLD_DOUGH_C: f64 = 10.0;
/// Cold hours at which the blistering effect saturates (an overnight retard).
pub const BLISTER_COLD_H: f64 = 8.0;

// ---------------------------------------------------------------------------
// Gluten (research §6.1 "Mix", "Bulk"; §6.2 "Ear", "Crumb")
// ---------------------------------------------------------------------------

/// Gluten strength of a freshly mixed shaggy dough, 0–1.
pub const STRENGTH_MIXED: f64 = 0.30;
/// ... after an autolyse of at least `AUTOLYSE_MIN` (flour hydrates and gluten
/// starts to form on its own; 30–60 min, research §6.1). Size is a guess.
pub const STRENGTH_AUTOLYSED: f64 = 0.40;
pub const AUTOLYSE_MIN: f64 = 20.0;
/// Pinching in the levain and salt works the dough a little. Guess.
pub const STRENGTH_PINCH: f64 = 0.04;
/// Strength gained by one set of stretch and folds, as a share of what is left
/// to gain. Four sets over the first two hours (every ~30 min, 04-bake §2)
/// take a 0.44 dough to about 0.85. Guess.
pub const FOLD_GAIN: f64 = 0.30;
/// Folds closer together than this gain less: gluten needs to relax between
/// sets (the usual 30 min spacing).
pub const FOLD_SPACING_MIN: f64 = 30.0;
/// Gluten also develops slowly by itself in a wet dough ("time does the
/// kneading"), per hour at 22 °C, toward `PASSIVE_MAX`. Guess.
pub const PASSIVE_RATE: f64 = 0.05;
pub const PASSIVE_MAX: f64 = 0.62;
/// Strength added by shaping, at full skill. Guess.
pub const SHAPE_TENSION: f64 = 0.12;

/// Protein breakdown. Cereal proteases are activated by the acidity of
/// sourdough and weaken gluten over time; an over-ripe levain brings more
/// (Leo, The Perfect Loaf, research §6.1 "Levain build"). They work in the
/// cold far better than the microbes do (enzyme Q10 is about 2, against the
/// microbial 2.8 and the Ratkowsky fall-off below 12 °C), which is why a
/// long retard eventually overproofs even though little gas is made.
pub const PROT_Q10: f64 = 2.0;
/// Breakdown per hour at 22 °C and full acidity. Fitted so a retard stays
/// sound to about 48 h and is clearly overproofed by 72 h (04-bake §2, "Leave
/// a retard past about 48 hours and it overproofs"; research §9: 8–48 h).
pub const K_PROT: f64 = 0.011;
/// Acidity ramp for the proteases: none above pH 5.0, full by pH 4.0.
pub const PH_PROT_START: f64 = 5.0;
pub const PH_PROT_FULL: f64 = 4.0;
/// Extra proteolysis per unit of levain over-ripeness.
pub const OVERRIPE_PROT: f64 = 1.5;
/// Raw levain vigour (yeast × maturity × health × ripeness on the starter
/// model's scale) of a two-month-old, well-kept starter's levain at its dome.
/// Vigour is reported relative to it, so such a levain scores about 0.95.
/// Fitted to the model, not to a source.
pub const VIGOUR_REF: f64 = 0.68;
/// Hours past its peak at which a levain counts as fully over-ripe. Research
/// §1.2: use within 30–60 min of a full dome. Guess for "fully".
pub const OVERRIPE_H: f64 = 6.0;

// ---------------------------------------------------------------------------
// Judging fermentation (research §6.1 "Bulk", "Final proof"; 04-bake §3)
// ---------------------------------------------------------------------------

/// The rise at which bulk is done depends on dough temperature (The Sourdough
/// Journey, research §6.1): about 30 % at 27 °C, 50 % at 24 °C and 75–100 %
/// at 21 °C. Below 21 °C the chart keeps climbing; 100 % at 18 °C is read off
/// its trend. The same chart's "27 °C about 5.5 h to 30 %" is not consistent
/// with its other rows under any temperature law; Tartine's own 3–4 h bulk at
/// 27 °C is, and is what the model reproduces.
pub const BULK_TARGET: [(f64, f64); 5] = [
    (18.0, 1.00),
    (21.0, 0.875),
    (24.0, 0.50),
    (27.0, 0.30),
    (30.0, 0.25),
];
/// Bulk error within ±this is "on time". At 21 °C ±0.2 spans 70–105 %,
/// which is the chart's 75–100 % band with a little room.
pub const BULK_TOL: f64 = 0.2;

/// Final proof is judged on how much of the dough's food is spent: a dough
/// ready to bake has used most of its sugars but still has some push left
/// (research §6.1: proof to 75–80 % of full height; the poke test springs
/// back slowly). Fitted so an on-time bulk proofs on the counter for 1–4 h
/// (04-bake §2) and an overnight retard lands inside the window.
pub const FERMENT_LOW: f64 = 0.42;
pub const FERMENT_HIGH: f64 = 0.90;
/// Overproof added by using the last of the food (at `FERMENT_HIGH` → 0, all
/// gone → this much). Small: the real damage comes from starving afterwards
/// and from protein breakdown. Fitted with `K_PROT` to the retard window.
pub const FERMENT_OVER: f64 = 0.15;
/// Hours starving (temperature-scaled) that add a full unit of overproof:
/// the gas cells coalesce and the dough sags. Guess.
pub const STARVE_OVER_H: f64 = 8.0;
/// Breakdown below this does no harm; above it each unit adds this much
/// overproof. Guess, fitted with `K_PROT`.
pub const BREAKDOWN_FREE: f64 = 0.10;
pub const BREAKDOWN_WEIGHT: f64 = 1.0;
/// Weight of the bulk error in the signed proof (04-bake §3: proof = bulk
/// error + proof error + over-long retard).
pub const BULK_WEIGHT: f64 = 0.5;
/// Proof within ±this bakes as well-proofed.
pub const PROOF_TOL: f64 = 0.15;
/// Shortest retard that counts as an overnight retard (04-bake §2: 8–48 h).
pub const RETARD_MIN_H: f64 = 8.0;

// ---------------------------------------------------------------------------
// Oven and cooling (research §6.1 "Bake", "Cool")
// ---------------------------------------------------------------------------

/// Crust browning: colour = 1 − exp(−(m·k)^n), where m is minutes with the
/// lid off plus `LID_ON_BROWN` × minutes with it on, scaled by residual sugar.
/// Fitted so the common 20 min lid on, 20–25 min lid off (research §6.1, a
/// single unverified source) gives a deep golden to light mahogany crust
/// (0.6), 35 min off a bold bake (0.85), and another 20–30 min past that burns
/// it (0.95 and up). The burn timings are a guess from common experience.
pub const CRUST_K: f64 = 0.033;
pub const CRUST_N: f64 = 2.03;
/// Under the lid the crust stays moist and browns about a third as fast. Guess.
pub const LID_ON_BROWN: f64 = 0.35;
/// Crust colour at or above this is burnt.
pub const BURNT: f64 = 0.95;
/// Steam keeps the crust soft so the loaf can spring (Fresh Loaf, research
/// §6.1). Spring is mostly done in the first 15 minutes; taking the lid off
/// sooner sets the crust early. Steam factor = STEAM_FLOOR + (1 − STEAM_FLOOR)
/// × (1 − exp(−lid_on_min / STEAM_TAU_MIN)). Guess.
pub const STEAM_FLOOR: f64 = 0.45;
pub const STEAM_TAU_MIN: f64 = 6.0;
/// Oven spring progress time constant, minutes. Guess.
pub const SPRING_TAU_MIN: f64 = 5.0;
/// Doneness (the crumb setting through) time constant, minutes: about 96 %
/// after 40 min in the oven, when bakers expect an internal 96–99 °C. Guess.
pub const DONE_TAU_MIN: f64 = 12.5;
/// Cooling: the crumb is still setting while it steams; slicing early gives a
/// gummy crumb (research §6.1 "Cool"). Gumminess from a hot slice decays with
/// this time constant in minutes: about 0.1 after an hour, the usual advice.
/// Guess.
pub const COOL_TAU_MIN: f64 = 26.0;

// ---------------------------------------------------------------------------
// The dough
// ---------------------------------------------------------------------------

/// A dough in its tub or banneton: the levain's microbes diluted into the
/// dough, plus what only a dough has. Serialisable; ranges kept by `step`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dough {
    /// Grid point the dough has been integrated to.
    pub sim_at: Timestamp,
    /// Yeast and lactic acid bacteria, 0–1 (same scale as the starter).
    pub yeast: f64,
    pub lab: f64,
    pub aab: f64,
    /// The levain's settled community (gates yeast as in the jar).
    pub established: f64,
    pub food: f64,
    /// Food just after mixing, for judging how far fermentation has gone.
    pub food0: f64,
    pub lactic: f64,
    pub acetic: f64,
    /// Acid stress carried over from the levain (injured cells regrow slowly).
    pub acid_stress: f64,
    pub maturity: f64,
    pub sync_bias: f64,
    pub yeast_rate: f64,
    pub lab_rate: f64,
    pub personality: Personality,
    pub seed: u64,
    pub flour: FlourMix,
    /// Total water to total flour, including the levain's.
    pub hydration: f64,
    /// Salt in baker's percent of total flour.
    pub salt_pct: f64,
    /// Dough temperature, °C (lags its surroundings).
    pub temp_c: f64,
    pub place: Place,
    /// Volume relative to the just-mixed dough.
    pub rise: f64,
    pub high_water: f64,
    pub rise_rate: f64,
    /// Gluten strength built by mixing, folding and shaping, 0–1.
    pub strength: f64,
    /// Share of the gluten broken down by proteases, 0–1.
    pub breakdown: f64,
    /// Levain over-ripeness at mixing, 0–1.
    pub over_ripe: f64,
    /// Temperature-scaled hours spent starving.
    pub starve_h: f64,
    /// Hours spent below `COLD_DOUGH_C`.
    pub cold_h: f64,
    /// Gas-weighted sums of dough temperature during bulk, for the bulk target.
    pub bulk_wt: f64,
    pub bulk_w: f64,
    /// Whether bulk has ended (shaped, or moved to the fridge unshaped).
    pub bulk_done: bool,
}

pub fn salt_yeast(salt_pct: f64) -> f64 {
    (1.0 - SALT_YEAST_PER_PCT * salt_pct.max(0.0)).clamp(0.3, 1.0)
}

pub fn salt_lab(salt_pct: f64) -> f64 {
    (1.0 - SALT_LAB_PER_PCT * salt_pct.max(0.0)).clamp(0.3, 1.0)
}

pub fn theta_prot(temp_c: f64) -> f64 {
    PROT_Q10.powf((temp_c.min(40.0) - model::T_REF) / 10.0)
}

/// Injury from acid stress, as in the jar (`model::STRESS_INJURY`).
pub fn vitality(acid_stress: f64) -> f64 {
    1.0 / (1.0 + (acid_stress.max(0.0) / model::STRESS_INJURY).powi(3))
}

/// Bulk target as a fractional rise (0.5 = 50 %) at dough temperature `t`.
pub fn bulk_target(t: f64) -> f64 {
    let pts = &BULK_TARGET;
    if t <= pts[0].0 {
        return pts[0].1;
    }
    for w in pts.windows(2) {
        let ((t0, r0), (t1, r1)) = (w[0], w[1]);
        if t <= t1 {
            return r0 + (r1 - r0) * (t - t0) / (t1 - t0);
        }
    }
    pts[pts.len() - 1].1
}

impl Dough {
    pub fn ph(&self) -> f64 {
        model::ph_of(self.lactic + self.acetic, self.flour)
    }

    pub fn acetic_share(&self) -> f64 {
        let t = self.lactic + self.acetic;
        if t > 0.0 { self.acetic / t } else { 0.0 }
    }

    /// Effective gluten: built strength less what the proteases have undone.
    pub fn gluten(&self) -> f64 {
        (self.strength * (1.0 - self.breakdown)).clamp(0.0, 1.0)
    }

    /// Share of the food used since mixing, 0–1.
    pub fn fermented(&self) -> f64 {
        if self.food0 <= 0.0 {
            return 1.0;
        }
        (1.0 - self.food / self.food0).clamp(0.0, 1.0)
    }

    /// Gas-weighted mean dough temperature during bulk.
    pub fn bulk_temp(&self) -> f64 {
        if self.bulk_w > 1e-9 {
            self.bulk_wt / self.bulk_w
        } else {
            self.temp_c
        }
    }

    /// Signed bulk error if bulk ended now: 0 at the temperature's target rise,
    /// −1 for no rise at all, positive past it (capped at 1). A dough that rose
    /// and fell is judged by its highest point, plus the time it has starved.
    pub fn bulk_error(&self) -> f64 {
        let target = bulk_target(self.bulk_temp());
        let risen = self.high_water.max(self.rise) - 1.0;
        let e = (risen - target) / target + self.starve_h / STARVE_OVER_H;
        e.clamp(-1.0, 1.0)
    }

    /// Instantaneous gas production (yeast-equivalent units).
    pub fn gas(&self) -> f64 {
        let m = model_mods(self.personality);
        let t = self.temp_c;
        let ty = model::theta_growth(t, T_OPT_YEAST + m);
        let tb = model::theta_growth(t, T_OPT_LAB);
        let gate = model::GATE_FLOOR + (1.0 - model::GATE_FLOOR) * self.established;
        let yeast_gas = self.yeast
            * ty
            * gate
            * model::maturity_factor(self.maturity)
            * self.sync_bias
            * salt_yeast(self.salt_pct);
        let lab_gas = GAS_LAB * self.lab * tb * salt_lab(self.salt_pct);
        (yeast_gas + lab_gas)
            * model::monod(self.food)
            * (1.0 - AAB_RISE_PENALTY * self.aab)
            * model::flour_speed(self.flour)
    }
}

fn model_mods(p: Personality) -> f64 {
    model::mods(p).opt_shift
}

/// Advances the dough one step of `dt_h` hours in surroundings at `ambient` °C.
/// `step_index` seeds the jitter, as in `model::step`.
pub fn step(d: &mut Dough, step_index: u64, dt_h: f64, ambient: f64) {
    // The dough's own temperature follows its surroundings (exact first-order lag).
    let t0 = d.temp_c;
    d.temp_c = ambient + (t0 - ambient) * (-dt_h / DOUGH_TAU_H).exp();
    let t = 0.5 * (t0 + d.temp_c);

    let m = model::mods(d.personality);
    let mut rng = fastrand::Rng::with_seed(d.seed ^ 0xD0_06 ^ step_index);
    let mut jit = || 1.0 + m.jitter * (rng.f64() * 2.0 - 1.0);

    let ty = model::theta_growth(t, T_OPT_YEAST + m.opt_shift);
    let tb = model::theta_growth(t, T_OPT_LAB);
    let td = model::theta_decline(t) * m.decline;
    let speed = model::flour_speed(d.flour);
    let mon = model::monod(d.food);
    let starve = model::starving(d.food);
    let ph = d.ph();
    let gate = model::GATE_FLOOR + (1.0 - model::GATE_FLOOR) * d.established;
    let lab_ok = ((ph - PH_LAB_STOP) / 0.5).clamp(0.0, 1.0);
    let vit = vitality(d.acid_stress);
    let sy = salt_yeast(d.salt_pct);
    let sb = salt_lab(d.salt_pct);

    // Microbes: the starter's growth laws (model::step), with salt.
    let mu_y = MU_YEAST * d.yeast_rate * d.sync_bias * ty * speed * sy * vit * jit();
    let grow_y = mu_y * mon * gate * d.yeast * (1.0 - d.yeast);
    let die_y = K_YEAST_STARVE * td * starve;
    let mu_b = MU_LAB * d.lab_rate * tb * speed * sb * vit * jit();
    let grow_b = mu_b * mon * lab_ok * d.lab * (1.0 - d.lab);
    let die_b = K_LAB_STARVE * td * starve;

    let use_rate = K_FOOD_USE
        * speed
        * m.appetite
        * (USE_YEAST * d.yeast * ty * sy + USE_LAB * d.lab * tb * sb)
        * mon;
    let acid = K_ACID * tb * speed * sb * d.lab * (mon + ACID_TRICKLE) * lab_ok.max(0.15);
    let share = model::acetic_share_of(d.hydration, d.flour, d.aab, t);

    // Gas and rise. Weak gluten leaks gas and cannot stretch as far.
    let gas = d.gas();
    let g = d.gluten();
    let hold = 0.5 + 0.5 * g;
    let room_max = DOUGH_ROOM * (0.55 + 0.45 * g);
    let room = (1.0 - (d.rise - 1.0) / room_max).max(0.0);
    let d_rise = DOUGH_K_RISE * gas * hold * room
        - DOUGH_COLLAPSE * ty.max(0.2) * (d.rise - 1.0) * (1.0 - 0.75 * mon) * (1.0 + d.breakdown);

    // Gluten: slow passive development, and proteolysis in acid.
    let acidity = ((PH_PROT_START - ph) / (PH_PROT_START - PH_PROT_FULL)).clamp(0.0, 1.0);
    let prot = K_PROT * theta_prot(t) * acidity * (1.0 + OVERRIPE_PROT * d.over_ripe);
    let passive = PASSIVE_RATE * ty * (PASSIVE_MAX - d.strength).max(0.0);

    let decay = |x: f64, k: f64| x * (-k * dt_h).exp();
    d.yeast = decay(d.yeast + grow_y * dt_h, die_y).clamp(0.0, 1.0);
    d.lab = decay(d.lab + grow_b * dt_h, die_b).clamp(0.0, 1.0);
    d.food = (d.food - use_rate * dt_h).clamp(0.0, 1.0);
    d.lactic += (1.0 - share) * acid * dt_h;
    d.acetic += share * acid * dt_h;
    let old = d.rise;
    d.rise = (d.rise + d_rise * dt_h).clamp(1.0, 1.0 + DOUGH_ROOM);
    d.rise_rate = (d.rise - old) / dt_h;
    d.high_water = d.high_water.max(d.rise);
    d.strength = (d.strength + passive * dt_h).clamp(0.0, 1.0);
    d.breakdown = (1.0 - (1.0 - d.breakdown) * (-prot * dt_h).exp()).clamp(0.0, 1.0);
    d.starve_h += starve * ty * dt_h;
    if t < COLD_DOUGH_C {
        d.cold_h += dt_h;
    }
    if !d.bulk_done {
        let w = gas.max(1e-6) * dt_h;
        d.bulk_wt += w * t;
        d.bulk_w += w;
    }
}

/// Crust colour from minutes with the lid on and off, and residual sugar 0–1.
pub fn crust_colour(lid_on_min: f64, lid_off_min: f64, sugar: f64) -> f64 {
    let m = (lid_off_min.max(0.0) + LID_ON_BROWN * lid_on_min.max(0.0))
        * (0.6 + 0.4 * sugar.clamp(0.0, 1.0));
    (1.0 - (-(m * CRUST_K).powf(CRUST_N)).exp()).clamp(0.0, 1.0)
}

/// Steam factor from minutes the lid stayed on.
pub fn steam_factor(lid_on_min: f64) -> f64 {
    STEAM_FLOOR + (1.0 - STEAM_FLOOR) * (1.0 - (-lid_on_min.max(0.0) / STEAM_TAU_MIN).exp())
}

/// How far the crumb has set through, from total minutes in the oven.
pub fn doneness(oven_min: f64) -> f64 {
    1.0 - (-oven_min.max(0.0) / DONE_TAU_MIN).exp()
}

/// Gumminess from slicing after `cool_min` minutes on the rack.
pub fn hot_slice(cool_min: f64) -> f64 {
    (-cool_min.max(0.0) / COOL_TAU_MIN).exp()
}

/// Residual sugar for browning: a dough that has used its food bakes pale
/// (research §6.2 "Crust colour": pale when overproofed).
pub fn residual_sugar(d: &Dough) -> f64 {
    let left = if d.food0 > 0.0 { d.food / d.food0 } else { 0.0 };
    (0.55 + 2.0 * left - d.starve_h / (2.0 * STARVE_OVER_H)).clamp(0.2, 1.0)
}
