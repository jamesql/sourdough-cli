//! Constants and per-step dynamics (01-simulation §3–4).
//!
//! Every constant here is fitted to a published timeline or measurement from
//! docs/research/04-sourdough-science.md, and the comment beside it says which.
//! Where sources disagree the more reputable one wins and the comment says so.
//! "Fitted" means the value was tuned until the calibration scenarios in
//! tests/calibration.rs (spec §8) matched the sourced timelines; nothing is
//! tuned for gameplay.

use jiff::Timestamp;

use crate::genome::{FlourMix, Genome, Personality};
use crate::observation::Storage;
use crate::state::State;

// ---------------------------------------------------------------------------
// Time stepping (spec §3)
// ---------------------------------------------------------------------------

/// Step length on the counter, seconds.
pub const STEP_COUNTER_S: i64 = 600;
/// Step length in the fridge, seconds. Fridge steps start only on hour
/// boundaries of the birth-aligned grid, so they are also counter grid points.
pub const STEP_FRIDGE_S: i64 = 3600;

// ---------------------------------------------------------------------------
// Temperature (spec §4; research §1.1, §1.3)
// ---------------------------------------------------------------------------

/// Reference temperature for all rates, °C.
pub const T_REF: f64 = 22.0;
/// Q10 for growth and metabolism between about 12 °C and the optimum. Spec C7
/// (time to peak 40 % shorter at 27 °C and 50 % longer at 18 °C than at 22 °C)
/// implies Q10 of 2.78 and 2.76 respectively; the spec's "≈ 3" agrees.
pub const Q10_GROWTH: f64 = 2.8;
/// Yeast optimum: Gänzle et al. 1998 (PMC106434) put *C. milleri* (now
/// *Kazachstania humilis*) at about 27 °C. Rates are clamped above it (spec §4).
pub const T_OPT_YEAST: f64 = 27.0;
/// Lactic acid bacteria optimum: same source, *L. sanfranciscensis* 32–33 °C.
pub const T_OPT_LAB: f64 = 32.5;
/// Early gas-producing bacteria (Enterobacteriaceae, *Leuconostoc*) are
/// mesophiles; no sourdough-specific optimum is published, so 30 °C is a guess
/// between the yeast and lactic optima.
pub const T_OPT_BLOOM: f64 = 30.0;
/// Below this the Q10 law overstates activity; rates follow the Ratkowsky
/// square-root model (Ratkowsky et al. 1982, standard in predictive
/// microbiology): rate ∝ (T − T_min)², joined continuously at the knee.
pub const T_COLD_KNEE: f64 = 12.0;
/// Notional minimum growth temperature for the Ratkowsky segment. Fitted so a
/// fed starter in a 4 °C fridge uses up its food in about a week, matching King
/// Arthur's "feed about weekly" in the fridge (research §1.3, §5).
pub const T_MIN: f64 = -2.0;
/// Q10 for decline: starvation die-off, acid self-poisoning, hooch darkening and
/// spoilage. Death is roughly two weeks on the counter (Scienceline anecdote,
/// research §3.3) but "months (months!)" in the fridge, with survival after 4–8+
/// months reported (King Arthur). The growth Q10 would put fridge death at about
/// three months, so decline is steeper in temperature. 4.5 places fridge death
/// beyond six months. There is no controlled study of starter death (McKenney,
/// via Scienceline), so this is the least-sourced constant in the model.
pub const Q10_DECLINE: f64 = 4.5;

/// Growth temperature factor, 1.0 at `T_REF`.
pub fn theta_growth(temp_c: f64, t_opt: f64) -> f64 {
    let t = temp_c.min(t_opt);
    if t >= T_COLD_KNEE {
        Q10_GROWTH.powf((t - T_REF) / 10.0)
    } else {
        let knee = Q10_GROWTH.powf((T_COLD_KNEE - T_REF) / 10.0);
        let x = ((t - T_MIN) / (T_COLD_KNEE - T_MIN)).max(0.0);
        knee * x * x
    }
}

/// Decline temperature factor, 1.0 at `T_REF`. Clamped above 30 °C (no data).
pub fn theta_decline(temp_c: f64) -> f64 {
    Q10_DECLINE.powf((temp_c.min(30.0) - T_REF) / 10.0)
}

// ---------------------------------------------------------------------------
// Flour (research §1.3, §2.1)
// ---------------------------------------------------------------------------

/// Whole grain and rye ferment faster than white: more free sugars, minerals and
/// enzymes (Leo, The Perfect Loaf; King Arthur suggests rye or whole wheat to
/// revive). No source quantifies it; +20 % for wholemeal and +35 % for rye are
/// guesses at the size of the effect bakers describe.
pub fn flour_speed(f: FlourMix) -> f64 {
    1.0 + 0.20 * f.wholemeal + 0.35 * f.rye
}

/// Whole grain carries more wild microbes (they live on the bran), which is why
/// King Arthur starts with whole wheat or pumpernickel. Factor is a guess.
pub fn flour_microbe_factor(f: FlourMix) -> f64 {
    1.0 + 2.0 * f.wholemeal + 3.0 * f.rye
}

/// Acid buffering: whole grain flours have more ash, so the same acid gives a
/// smaller pH drop (higher titratable acidity at a given pH; standard cereal
/// chemistry). Scales the acid needed to halve the distance to the pH floor.
pub fn flour_buffer(f: FlourMix) -> f64 {
    1.0 + 0.6 * f.wholemeal + 0.9 * f.rye
}

// ---------------------------------------------------------------------------
// pH (spec §4: "a monotone map from total acid to roughly 6.0 → 3.4")
// ---------------------------------------------------------------------------

/// pH of fresh flour and water. Flour slurries measure about 6.0–6.3.
pub const PH_FRESH: f64 = 6.0;
/// The pH a starving starter approaches. Ripe starters measure about 3.5–4.0 and
/// over-ripe ones go a little lower; 3.4 is the spec's floor.
pub const PH_FLOOR: f64 = 3.4;

pub fn ph_of(total_acid: f64, flour: FlourMix) -> f64 {
    let a50 = flour_buffer(flour);
    PH_FLOOR + (PH_FRESH - PH_FLOOR) / (1.0 + total_acid.max(0.0) / a50)
}

// ---------------------------------------------------------------------------
// Microbes arriving with flour (creation timeline, research §2)
// ---------------------------------------------------------------------------

/// log10 loads relative to a full culture, for white flour (whole grain is
/// multiplied by `flour_microbe_factor`). Flour carries roughly 10^4–10^6 cells
/// per gram against about 10^9 in a ripe starter (Gänzle via Scienceline), with
/// yeast and lactics the rarer residents. The exact values are fitted so that,
/// at 21 °C on King Arthur's schedule, nothing happens on day 1, the false rise
/// comes on day 2–3 and the real rise around day 6–7 (KA guide; The Sourdough
/// Journey "stall point" PDF; spec C1).
pub const YEAST_LOAD_LOG10: f64 = -4.5;
pub const LAB_LOAD_LOG10: f64 = -5.6;
pub const BLOOM_LOAD_LOG10: f64 = -6.0;
pub const AAB_LOAD: f64 = 1e-4;
/// Microbes on dry flour need a rehydration lag before they grow (a standard
/// lag phase; King Arthur: "often no activity in the first 24 h"). Growth ramps
/// in linearly over this many temperature-scaled hours after a starter is mixed.
/// Later feeds do not reset it: the established culture does the work then.
pub const WAKE_H: f64 = 30.0;

// ---------------------------------------------------------------------------
// Growth, food and acid (spec §4)
// ---------------------------------------------------------------------------

/// Specific growth rates at 22 °C, per hour. Gänzle et al. 1998 report maximum
/// rates of a few tenths per hour for both partners near their optima; the
/// values are fitted to a mature 1:1:1 starter peaking 5–8 h after a feed (King
/// Arthur: doubles in 6–8 h when ready) and a 1:5:5 feed ripening in about 12 h
/// (Leo, The Perfect Loaf, at 24 °C).
pub const MU_YEAST: f64 = 0.33;
pub const MU_LAB: f64 = 0.40;
pub const MU_BLOOM: f64 = 0.40;
pub const MU_AAB: f64 = 0.08;

/// Half-saturation of food (Monod). Small, so fermentation runs near full speed
/// until the food is nearly gone, then stops over an hour or two, which is what
/// gives a starter its sharp peak and collapse.
pub const K_FOOD: f64 = 0.04;
/// Food below which the culture counts as starving.
pub const STARVE_FOOD: f64 = 0.03;
/// Food use per unit of culture per hour at 22 °C. Fitted with `MU_*` to the
/// peak timings above.
pub const K_FOOD_USE: f64 = 0.14;
/// Relative appetite of yeast, lactics and bloom bacteria.
pub const USE_YEAST: f64 = 1.0;
pub const USE_LAB: f64 = 0.55;
pub const USE_BLOOM: f64 = 0.8;

/// Acid made per unit of lactic bacteria per hour at 22 °C while fed. Fitted so
/// a ripe 1:1:1 starter reaches about pH 3.8 and a just-fed one sits near 4.4.
pub const K_ACID: f64 = 0.75;
/// Residual acid production once the sugars are gone (amylases keep releasing a
/// trickle of sugar from starch): why a hungry starter keeps getting more sour.
pub const ACID_TRICKLE: f64 = 0.04;
/// Lactic bacteria stop growing as pH approaches this (ripe starters level off
/// around pH 3.5).
pub const PH_LAB_STOP: f64 = 3.45;

/// The false rise: gas-producing bacteria stop at about pH 4.5 (Debra Wink's
/// pineapple-juice experiments, forum-reported, research §2.2).
pub const PH_BLOOM_STOP: f64 = 4.5;
/// Kill rate per hour per pH unit below `PH_BLOOM_STOP`.
pub const K_BLOOM_KILL: f64 = 4.0;

/// The quiet period: yeast "doesn't start until about pH 3.5" (same forum
/// source). Modelled as an acid-tolerant community settling in once the jar has
/// become acidic, which gates yeast growth (spec §4). The drive ramps from zero
/// at `PH_SETTLE` to full at `PH_SETTLE_FULL`. The spec sketch makes it
/// proportional to depth below 4.2; that made a 17 °C kitchen (whose jar
/// equilibrates near pH 4.0–4.2 on 12-hourly feeds) almost never settle, which
/// contradicts reports of cold starters being slow rather than stuck.
pub const PH_SETTLE: f64 = 4.4;
pub const PH_SETTLE_FULL: f64 = 4.1;
/// Settling rate per hour at full drive. Fitted to The Sourdough Journey's
/// "three days of slow growth (typically days 4, 5 and 6)".
pub const K_SETTLE: f64 = 0.022;
/// Floor of the yeast gate before the community settles (spec §4).
pub const GATE_FLOOR: f64 = 0.05;

// ---------------------------------------------------------------------------
// Gas and rise (spec §4)
// ---------------------------------------------------------------------------

/// Gas from bloom bacteria relative to yeast. The spec sketch says 1.5; 1.6 is
/// fitted so every seed's false rise reaches the 1.8x of spec C1. Unsourced.
pub const GAS_BLOOM: f64 = 1.6;
/// Heterofermentative lactics (*L. brevis* and friends) make a little CO2 too.
pub const GAS_LAB: f64 = 0.03;
/// Rise per unit gas per hour. Fitted to a mature 1:1:1 starter rising to about
/// 2.3–2.6x (bakers: "doubles or triples").
pub const K_RISE: f64 = 1.7;
/// Collapse rate of the foam per hour once food runs out. Fitted to a dome
/// that falls over a few hours, leaving the smear on the glass.
pub const K_COLLAPSE: f64 = 0.30;
/// The foam can hold at most this much rise above the post-feed level (3x).
pub const RISE_ROOM: f64 = 2.0;
pub const RISE_MAX: f64 = 3.0;
/// Acetic acid bacteria abundance correlates with slower rise (ρ = −0.51,
/// Landis et al. 2021); spec: gas × (1 − 0.3·aab).
pub const AAB_RISE_PENALTY: f64 = 0.3;

// ---------------------------------------------------------------------------
// Neglect (spec §6; research §3)
// ---------------------------------------------------------------------------

/// Hooch growth per hour while starving at 22 °C. Fitted to visible hooch by
/// about 36 h after a feed on the counter (spec C4; research: hungry 12–24 h
/// after peak).
pub const K_HOOCH: f64 = 0.0075;
/// Hooch at or above this is a visible layer.
pub const HOOCH_VISIBLE: f64 = 0.10;
/// Hooch darkening time constant, temperature-scaled hours. King Arthur's
/// (apparently refrigerated) timeline: light amber at a week, darker at a month,
/// near-black at six months. On the counter that is dark by days 3–7.
pub const HOOCH_DARKEN_H: f64 = 90.0;

/// Starving yeast die-off per hour at 22 °C. Fitted to the counter "sluggish,
/// needs several feeds" stage at 3–7 days (research §3.3) and to revival after
/// six days taking 3–4 daily feeds (spec C6; King Arthur revival guide).
pub const K_YEAST_STARVE: f64 = 0.016;
/// Starving lactic die-off per hour at 22 °C, before acid stress.
pub const K_LAB_STARVE: f64 = 0.007;
/// Acid stress accumulates under starvation below this pH.
pub const PH_STRESS: f64 = 4.0;
/// Acid stress (pH-hours) at which lactic die-off has doubled. Fitted so the
/// lactics "kill themselves" (Gänzle, via Scienceline) about 9–10 days into
/// counter neglect, opening the door to mould around day 10–12.
pub const STRESS_REF: f64 = 27.0;
/// Cells that survive long acid starvation are injured and regrow slowly, which
/// is why a neglected starter "needs several feeds" (spec §6; King Arthur
/// revival guide: several days of feeding). Growth is divided by
/// 1 + (stress / STRESS_INJURY)³, which leaves a regularly fed starter (stress
/// of a few units) almost untouched. Each feed relieves `FEED_STRESS_RELIEF` of
/// the stress, so recovery takes a few feeds. Fitted to spec C6 (six days of
/// neglect, doubling within 8 h again after 3–4 daily feeds).
pub const STRESS_INJURY: f64 = 8.0;
pub const FEED_STRESS_RELIEF: f64 = 0.5;
/// How sharply die-off accelerates with acid stress.
pub const STRESS_EXP: f64 = 3.0;
/// Lactic bacteria below this no longer keep mould out.
pub const LAB_FLOOR: f64 = 0.06;
/// Spoilage growth per hour at 22 °C once defences are down. Fitted to first
/// mould around day 10–12 and a mould-covered jar around day 13–16 (Scienceline:
/// mould and a rotten-cheese smell after about two weeks unfed).
pub const K_SPOIL: f64 = 0.14;
/// Spoilage organisms present from the start, as a fraction of a full takeover.
pub const SPOIL_SEED: f64 = 2e-4;
/// Spoilage at or above this is visible (a pink streak or mould speck).
pub const SPOIL_VISIBLE: f64 = 0.05;
/// Spoilage recedes per hour while fed and defended (spec §6).
pub const K_RECEDE: f64 = 0.02;
/// Moulds consume acid, so a spoiling starter's pH creeps back up.
pub const K_DEACID: f64 = 0.04;

/// Leaving the fridge leaves the starter sluggish for one cycle (spec §4).
pub const COLD_LAG_PENALTY: f64 = 0.4;
pub const COLD_LAG_H: f64 = 10.0;

/// Maturity makes rises stronger for weeks (research §2.2: community shift over
/// weeks). Gas multiplier rises from `1 − MATURITY_GAIN` toward 1 with this
/// time constant in days. The size of the effect is a guess.
pub const MATURITY_GAIN: f64 = 0.15;
pub const MATURITY_DAYS: f64 = 14.0;

/// Per-step rate jitter (± fraction), from `fastrand` seeded with seed ^ step.
pub const JITTER: f64 = 0.04;

/// Hydration limits (spec §2).
pub const HYDRATION_MIN: f64 = 0.5;
pub const HYDRATION_MAX: f64 = 1.25;

/// Readiness: doubles within this many hours of feeding (King Arthur, 6–8 h).
pub const READY_HOURS: f64 = 8.0;
/// ... on this many consecutive cycles.
pub const READY_CYCLES: u32 = 2;

/// Acetic share of new acid. The common baker's model: stiffer, cooler, more
/// whole grain and more acetic bacteria lean acetic (research §1.3, disputed;
/// weights are guesses inside the range bakers report, 10–40 % acetic).
pub fn acetic_share(st: &State, temp_c: f64) -> f64 {
    acetic_share_of(st.hydration, st.flour, st.aab, temp_c)
}

/// `acetic_share` from its inputs, so dough can use the same rule as the jar.
pub fn acetic_share_of(hydration: f64, flour: FlourMix, aab: f64, temp_c: f64) -> f64 {
    let stiff = (1.0 - hydration).max(0.0);
    let cool = ((24.0 - temp_c) / 10.0).clamp(0.0, 1.0);
    (0.12 + 0.08 * flour.wholemeal + 0.12 * flour.rye + 0.15 * stiff + 0.08 * cool + 0.5 * aab)
        .clamp(0.05, 0.6)
}

/// How much of a fresh feed's height the foam can hold, from hydration: stiff
/// starters dome higher, very wet ones leak gas (bakers' consensus; size guessed).
pub fn retention(hydration: f64) -> f64 {
    (1.0 - 0.5 * (hydration - 1.0)).clamp(0.85, 1.2)
}

/// Gas multiplier from maturity.
pub fn maturity_factor(maturity_days: f64) -> f64 {
    1.0 - MATURITY_GAIN * (-maturity_days.max(0.0) / MATURITY_DAYS).exp()
}

pub fn monod(food: f64) -> f64 {
    let f = food.max(0.0);
    f / (f + K_FOOD)
}

pub fn starving(food: f64) -> f64 {
    (1.0 - food / STARVE_FOOD).clamp(0.0, 1.0)
}

/// Personality offsets.
pub(crate) struct Mods {
    pub retention: f64,
    pub collapse: f64,
    pub appetite: f64,
    pub decline: f64,
    pub jitter: f64,
    pub opt_shift: f64,
}

pub(crate) fn mods(p: Personality) -> Mods {
    let base = Mods {
        retention: 1.0,
        collapse: 1.0,
        appetite: 1.0,
        decline: 1.0,
        jitter: JITTER,
        opt_shift: 0.0,
    };
    match p {
        Personality::Dramatic => Mods {
            retention: 1.06,
            collapse: 1.12,
            ..base
        },
        Personality::Stoic => Mods {
            decline: 0.93,
            jitter: JITTER * 0.5,
            ..base
        },
        Personality::Greedy => Mods {
            appetite: 1.08,
            ..base
        },
        Personality::NightOwl => Mods {
            opt_shift: -1.5,
            ..base
        },
    }
}

/// Instantaneous rates that `observe` also needs.
pub struct Rates {
    /// Gas production, in yeast-equivalent units (≈1 for a mature starter at full tilt at 22 °C).
    pub gas: f64,
    /// Share of gas coming from bloom bacteria.
    pub bloom_share: f64,
}

pub fn rates(st: &State, g: &Genome, temp_c: f64) -> Rates {
    let m = mods(g.personality);
    let ty = theta_growth(temp_c, T_OPT_YEAST + m.opt_shift);
    let tb = theta_growth(temp_c, T_OPT_LAB);
    let tg = theta_growth(temp_c, T_OPT_BLOOM);
    let mon = monod(st.food);
    let gate = GATE_FLOOR + (1.0 - GATE_FLOOR) * st.established;
    let lag = 1.0 - COLD_LAG_PENALTY * st.cold_lag;
    let yeast_gas = st.yeast * ty * gate * lag * maturity_factor(st.maturity) * st.sync_bias;
    let bloom_gas = GAS_BLOOM * st.bloom * tg;
    let lab_gas = GAS_LAB * st.lab * tb;
    let gas = (yeast_gas + bloom_gas + lab_gas)
        * mon
        * (1.0 - AAB_RISE_PENALTY * st.aab)
        * flour_speed(st.flour);
    let total = yeast_gas + bloom_gas + lab_gas;
    Rates {
        gas,
        bloom_share: if total > 0.0 { bloom_gas / total } else { 0.0 },
    }
}

/// Advances `st` by one step of `dt_h` hours ending at `t_end`, at `temp_c`.
/// `step_index` counts 10-minute grid steps since birth and seeds the jitter.
pub fn step(st: &mut State, g: &Genome, step_index: u64, dt_h: f64, temp_c: f64, t_end: Timestamp) {
    let tr = &g.traits;
    let m = mods(g.personality);
    let mut rng = fastrand::Rng::with_seed(g.seed ^ step_index);
    let mut jit = || 1.0 + m.jitter * (rng.f64() * 2.0 - 1.0);

    let ty = theta_growth(temp_c, T_OPT_YEAST + m.opt_shift);
    let tb = theta_growth(temp_c, T_OPT_LAB);
    let tg = theta_growth(temp_c, T_OPT_BLOOM);
    let td = theta_decline(temp_c) * m.decline / tr.hardiness;
    let speed = flour_speed(st.flour);
    let mon = monod(st.food);
    let starve = starving(st.food);
    let ph = st.ph();
    let gate = GATE_FLOOR + (1.0 - GATE_FLOOR) * st.established;
    let lag = 1.0 - COLD_LAG_PENALTY * st.cold_lag;
    let lab_ok = ((ph - PH_LAB_STOP) / 0.5).clamp(0.0, 1.0);
    let wake = st.wake.clamp(0.0, 1.0);
    let vitality = 1.0 / (1.0 + (st.acid_stress / STRESS_INJURY).powi(3));

    // Yeast: logistic in food, gated while the community settles.
    let mu_y = MU_YEAST * tr.yeast_rate * st.sync_bias * ty * speed * lag * wake * vitality * jit();
    let grow_y = mu_y * mon * gate * st.yeast * (1.0 - st.yeast);
    let die_y = K_YEAST_STARVE * td * starve;

    // Lactic acid bacteria: logistic, slowed near their acid limit; under long
    // starvation acid stress accelerates their death (spec §4).
    let mu_b = MU_LAB * tr.lab_rate * tb * speed * lag * wake * vitality * jit();
    let grow_b = mu_b * mon * lab_ok * st.lab * (1.0 - st.lab);
    let stress = (st.acid_stress / STRESS_REF).powf(STRESS_EXP);
    let die_b = K_LAB_STARVE * td * starve * (1.0 + stress);

    // Bloom bacteria: fast, killed below pH 4.5.
    let bloom_ok = ((ph - PH_BLOOM_STOP) / 0.8).clamp(0.0, 1.0);
    let grow_g =
        MU_BLOOM * tg * speed * wake * jit() * mon * bloom_ok * st.bloom * (1.0 - st.bloom);
    let die_g = K_BLOOM_KILL * (PH_BLOOM_STOP - ph).max(0.0) + K_YEAST_STARVE * td * starve;

    // Acetic acid bacteria: slow, capped by the genome.
    let grow_a = MU_AAB * tb * mon * st.aab * (tr.aab_cap - st.aab).max(0.0) / tr.aab_cap.max(1e-6);

    // Settling of the acid-tolerant community.
    let acidic = ((PH_SETTLE - ph) / (PH_SETTLE - PH_SETTLE_FULL)).clamp(0.0, 1.0);
    let settle = K_SETTLE * tr.settle_rate * ty * acidic * (1.0 - st.established);

    // Food.
    let use_rate = K_FOOD_USE
        * speed
        * m.appetite
        * (USE_YEAST * st.yeast * ty + USE_LAB * st.lab * tb + USE_BLOOM * st.bloom * tg)
        * mon;

    // Acid.
    let acid = K_ACID * tb * speed * st.lab * (mon + ACID_TRICKLE) * lab_ok.max(0.15);
    let share = acetic_share(st, temp_c);

    // Gas and rise.
    let r = rates(st, g, temp_c);
    let room = (1.0 - (st.rise - 1.0) / RISE_ROOM).max(0.0);
    let d_rise = K_RISE * r.gas * retention(st.hydration) * m.retention * room
        - K_COLLAPSE * m.collapse * ty.max(0.2) * (st.rise - 1.0) * (1.0 - 0.75 * mon);

    // Hooch, spoilage, stress.
    let d_hooch = K_HOOCH * ty * starve * (0.25 + st.yeast) * (1.0 - st.hooch);
    let deficit = ((LAB_FLOOR - st.lab) / LAB_FLOOR).clamp(0.0, 1.0);
    let grow_s = K_SPOIL * td * starve * deficit * (st.spoilage + SPOIL_SEED) * (1.0 - st.spoilage);
    let recede = if st.lab > LAB_FLOOR {
        K_RECEDE * (1.0 - starve) * ty
    } else {
        0.0
    };

    // Integrate: growth explicitly, decay exponentially (stable at any step).
    let decay = |x: f64, k: f64| x * (-k * dt_h).exp();
    st.yeast = decay(st.yeast + grow_y * dt_h, die_y).clamp(0.0, 1.0);
    st.lab = decay(st.lab + grow_b * dt_h, die_b).clamp(0.0, 1.0);
    st.bloom = decay(st.bloom + grow_g * dt_h, die_g).clamp(0.0, 1.0);
    st.aab = decay(st.aab + grow_a * dt_h, K_YEAST_STARVE * td * starve).clamp(0.0, 1.0);
    st.established = (st.established + settle * dt_h).clamp(0.0, 1.0);
    st.food = (st.food - use_rate * dt_h).clamp(0.0, 1.0);
    st.lactic = decay(
        st.lactic + (1.0 - share) * acid * dt_h,
        K_DEACID * st.spoilage * td,
    );
    st.acetic = decay(st.acetic + share * acid * dt_h, K_DEACID * st.spoilage * td);
    let old_rise = st.rise;
    st.rise = (st.rise + d_rise * dt_h).clamp(1.0, RISE_MAX);
    st.rise_rate = (st.rise - old_rise) / dt_h;
    st.hooch = (st.hooch + d_hooch * dt_h).clamp(0.0, 1.0);
    if st.hooch > 0.01 {
        st.hooch_age_h += td * dt_h;
    }
    st.spoilage = decay(st.spoilage + grow_s * dt_h, recede).clamp(0.0, 1.0);
    st.acid_stress += td * starve * (PH_STRESS - ph).max(0.0) * dt_h;
    st.cold_lag = decay(st.cold_lag, ty.max(0.05) / COLD_LAG_H);
    st.wake = (st.wake + tb * dt_h / WAKE_H).min(1.0);

    // Peak and readiness bookkeeping.
    if st.rise > st.high_water {
        st.high_water = st.rise;
    }
    // A peak is a step that falls from the highest point of the cycle.
    if old_rise > 1.15 && st.rise_rate <= 0.0 && old_rise >= st.high_water && st.rise < old_rise {
        st.peaked_at = Some(t_end);
    }
    if st.rise >= 2.0 && st.cycle.doubled_at.is_none() {
        st.cycle.doubled_at = Some(t_end);
        st.cycle.bloom_driven = r.bloom_share > 0.5;
    }
    if !st.cycle.scored {
        let since_h = (t_end.as_second() - st.cycle.started_at.as_second()) as f64 / 3600.0;
        if st.cycle.doubled_at.is_some() && st.cycle.bloom_driven {
            // A false rise smells funky, not yeasty, and bakers know not to trust it
            // (King Arthur "fake out"; The Sourdough Journey). It does not count.
            st.cycle.scored = true;
            st.ready_streak = 0;
        } else if st.cycle.doubled_at.is_some() && since_h <= READY_HOURS + 1e-9 {
            st.cycle.scored = true;
            st.ready_streak += 1;
            if st.ready_streak >= READY_CYCLES && st.first_ready_at.is_none() {
                st.first_ready_at = Some(t_end);
            }
        } else if since_h > READY_HOURS {
            st.cycle.scored = true;
            st.ready_streak = 0;
        }
    }

    if st.spoilage >= 0.999 {
        st.spoilage = 1.0;
        st.died_at = Some(t_end);
    }
}

/// Applies the auto-fridge rule at grid point `t` (spec §7).
pub fn auto_fridge(st: &mut State, t: Timestamp, after_h: Option<f64>) {
    let Some(h) = after_h else { return };
    if st.storage == Storage::Counter
        && (t.as_second() - st.last_care_at.as_second()) as f64 >= h * 3600.0
    {
        st.storage = Storage::Fridge;
        st.auto_fridged = true;
    }
}
