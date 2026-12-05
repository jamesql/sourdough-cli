//! What a starter is born with: its seed, personality, lineage and flour.

use serde::{Deserialize, Serialize};

/// Flour as mass fractions of white, wholemeal (whole wheat) and rye.
/// The fractions always sum to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FlourMix {
    pub white: f64,
    pub wholemeal: f64,
    pub rye: f64,
}

impl FlourMix {
    pub const WHITE: FlourMix = FlourMix {
        white: 1.0,
        wholemeal: 0.0,
        rye: 0.0,
    };
    pub const WHOLEMEAL: FlourMix = FlourMix {
        white: 0.0,
        wholemeal: 1.0,
        rye: 0.0,
    };
    pub const RYE: FlourMix = FlourMix {
        white: 0.0,
        wholemeal: 0.0,
        rye: 1.0,
    };

    /// A blend from any non-negative parts (for example 70, 0, 30 for 30 % rye).
    /// All-zero parts give white flour.
    pub fn blend(white: f64, wholemeal: f64, rye: f64) -> FlourMix {
        let (w, m, r) = (white.max(0.0), wholemeal.max(0.0), rye.max(0.0));
        let sum = w + m + r;
        if sum <= 0.0 || !sum.is_finite() {
            return FlourMix::WHITE;
        }
        FlourMix {
            white: w / sum,
            wholemeal: m / sum,
            rye: r / sum,
        }
    }

    /// Mass-weighted mix of `self` (weight `a`) with `other` (weight `b`).
    pub fn mixed_with(self, a: f64, other: FlourMix, b: f64) -> FlourMix {
        let (a, b) = (a.max(0.0), b.max(0.0));
        if a + b <= 0.0 {
            return self;
        }
        FlourMix::blend(
            self.white * a + other.white * b,
            self.wholemeal * a + other.wholemeal * b,
            self.rye * a + other.rye * b,
        )
    }

    /// Fraction that is whole grain (wholemeal plus rye).
    pub fn whole_grain(&self) -> f64 {
        self.wholemeal + self.rye
    }
}

/// Small, fixed offsets to rates (01-simulation §2). They never move a
/// starter outside the real spread; they only decide where in it it sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Personality {
    /// Holds gas a little better and collapses a little faster: taller, shorter peaks.
    Dramatic,
    /// Less step-to-step jitter and a slightly slower decline.
    Stoic,
    /// Eats a little faster, so it peaks and gets hungry a little sooner.
    Greedy,
    /// Yeast optimum slightly cooler; marginally happier in a cold kitchen.
    NightOwl,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Lineage {
    /// Name of the starter this one was adopted or revived from, if any.
    pub parent: Option<String>,
    /// 0 for a starter mixed from flour and water; parent's generation + 1 for a daughter.
    pub generation: u32,
}

/// Per-starter biology drawn from the seed. These place each starter within
/// the real spread of behaviour under the same schedule (01-simulation §1,
/// "Honest about variance"). Stored rather than recomputed so that a model
/// update never silently changes the character of an existing starter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Traits {
    /// log10 of the wild yeast arriving with fresh flour, relative to a full culture.
    pub yeast_load: f64,
    /// log10 of the lactic acid bacteria arriving with fresh flour.
    pub lab_load: f64,
    /// log10 of the gas-producing "bloom" bacteria arriving with fresh flour.
    pub bloom_load: f64,
    /// Multiplier on yeast growth rate (strain vigour).
    pub yeast_rate: f64,
    /// Multiplier on lactic acid bacteria growth rate.
    pub lab_rate: f64,
    /// Multiplier on how fast an acid-tolerant community settles in during creation.
    pub settle_rate: f64,
    /// Ceiling for the acetic acid bacteria population (most starters low, some high).
    pub aab_cap: f64,
    /// Divides decline rates: above 1 survives neglect a little longer.
    pub hardiness: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Genome {
    pub seed: u64,
    pub personality: Personality,
    pub lineage: Lineage,
    pub birth_flour: FlourMix,
    pub traits: Traits,
}

impl Genome {
    /// Draws a genome from a seed. The same seed always gives the same genome.
    pub fn from_seed(seed: u64, birth_flour: FlourMix, lineage: Lineage) -> Genome {
        // Mix the seed so nearby seeds (1, 2, 3, ...) still give unrelated traits.
        let mut rng = fastrand::Rng::with_seed(seed ^ 0x5D0D_0A6E_57A2_7E12);
        let personality = match rng.u8(0..4) {
            0 => Personality::Dramatic,
            1 => Personality::Stoic,
            2 => Personality::Greedy,
            _ => Personality::NightOwl,
        };
        // Approximately normal draws from the sum of three uniforms (variance 1/4 each side).
        let mut normal = || (rng.f64() + rng.f64() + rng.f64() - 1.5) * 2.0;
        let yeast_load = crate::model::YEAST_LOAD_LOG10 + 0.25 * normal();
        let lab_load = crate::model::LAB_LOAD_LOG10 + 0.12 * normal();
        let bloom_load = crate::model::BLOOM_LOAD_LOG10 + 0.12 * normal();
        let yeast_rate = 1.0 + 0.04 * normal();
        let lab_rate = 1.0 + 0.03 * normal();
        let settle_rate = (0.14 * normal()).exp();
        let hardiness = 1.0 + 0.03 * normal();
        let mut rng = fastrand::Rng::with_seed(seed ^ 0xAAB0_0000_0000_0001);
        // Landis et al. 2021 (eLife, 500 starters): acetic acid bacteria above 1 % of
        // bacterial reads in about 29 % of starters.
        let aab_cap = if rng.f64() < 0.29 {
            0.15 + 0.25 * rng.f64()
        } else {
            0.01 + 0.04 * rng.f64()
        };
        Genome {
            seed,
            personality,
            lineage,
            birth_flour,
            traits: Traits {
                yeast_load,
                lab_load,
                bloom_load,
                yeast_rate,
                lab_rate,
                settle_rate,
                aab_cap,
                hardiness,
            },
        }
    }
}
