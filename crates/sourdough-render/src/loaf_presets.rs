//! Hand-made loaves and dough observations for demos, tests, the README and
//! art review. Each preset loaf is what a baker would expect from the story
//! in its name.

use sourdough_sim::{
    BakeStage, Cause, CrumbType, DoughObservation, Loaf, LoafAttrs, Rgb, ScorePattern, Shape,
    StarterRef,
};

/// The preset loaves, in viewing order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LoafPreset {
    /// Mature starter, good timing: tall, big ear, open glossy crumb.
    Great,
    /// A week-old starter: a real but modest loaf.
    WeekOld,
    /// Underproofed: tunnels up top over dense crumb, a blowout.
    FoolsCrumb,
    /// Overproofed: flat, pale-ish, dense bottom band, torn holes.
    Collapsed,
    /// A weak, neglected starter: a brick.
    Dense,
    /// Pulled from the oven early.
    Pale,
    /// Left in too long.
    Burnt,
    /// A long cold retard: blistered all over.
    Blistered,
    /// 40 % rye: darker, tighter, heavily floured.
    Rye,
    /// Sliced while still hot: gummy patches.
    Gummy,
}

pub const LOAF_PRESETS: [LoafPreset; 10] = [
    LoafPreset::Great,
    LoafPreset::WeekOld,
    LoafPreset::FoolsCrumb,
    LoafPreset::Collapsed,
    LoafPreset::Dense,
    LoafPreset::Pale,
    LoafPreset::Burnt,
    LoafPreset::Blistered,
    LoafPreset::Rye,
    LoafPreset::Gummy,
];

impl LoafPreset {
    /// Short lowercase name, as used on the command line.
    pub fn name(self) -> &'static str {
        match self {
            LoafPreset::Great => "great",
            LoafPreset::WeekOld => "week-old",
            LoafPreset::FoolsCrumb => "fools-crumb",
            LoafPreset::Collapsed => "collapsed",
            LoafPreset::Dense => "dense",
            LoafPreset::Pale => "pale",
            LoafPreset::Burnt => "burnt",
            LoafPreset::Blistered => "blistered",
            LoafPreset::Rye => "rye",
            LoafPreset::Gummy => "gummy",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let s = s.to_ascii_lowercase().replace('_', "-");
        LOAF_PRESETS.iter().copied().find(|p| p.name() == s)
    }
}

const WHITE_CRUMB: Rgb = Rgb(236, 224, 196);

#[allow(clippy::too_many_arguments)]
fn attrs(
    proof: f32,
    spring: f32,
    ear: f32,
    open: f32,
    irregular: f32,
    crumb_type: CrumbType,
    crust: f32,
    blisters: f32,
) -> LoafAttrs {
    LoafAttrs {
        proof,
        spring,
        ear,
        crumb_open: open,
        crumb_irregularity: irregular,
        crumb_type,
        crust_colour: crust,
        blisters,
        sour: 0.5,
        acetic: 0.3,
        depth: 0.5,
        gummy: 0.0,
        blowout: 0.0,
        crumb_colour: WHITE_CRUMB,
    }
}

fn base(seed: u64, shape: Shape, score: ScorePattern, attrs: LoafAttrs) -> Loaf {
    Loaf {
        seed,
        render_version: 1,
        baked_at_unix: 1_797_235_200,
        starter: StarterRef {
            name: "Doughbert".into(),
            age_days: 60,
            generation: 1,
            keeper: "sam".into(),
        },
        shape,
        score_pattern: score,
        flour_white: 0.9,
        flour_wholemeal: 0.1,
        flour_rye: 0.0,
        hydration: 75.0,
        attrs,
        causes: vec![],
        tasting_note: String::new(),
    }
}

fn cause(about: &str, text: &str) -> Cause {
    Cause {
        about: about.into(),
        text: text.into(),
    }
}

/// A preset loaf.
pub fn loaf(p: LoafPreset) -> Loaf {
    use CrumbType::*;
    match p {
        LoafPreset::Great => {
            let mut l = base(
                1201,
                Shape::Batard,
                ScorePattern::SingleSlash,
                attrs(0.02, 0.92, 0.92, 0.82, 0.5, OpenEven, 0.7, 0.3),
            );
            l.attrs.depth = 0.8;
            l.causes = vec![cause(
                "crumb",
                "Open and glossy: a ripe levain and well-timed bulk.",
            )];
            l.tasting_note = "tangy, wheaty, a little green apple".into();
            l
        }
        LoafPreset::WeekOld => {
            let mut l = base(
                702,
                Shape::Boule,
                ScorePattern::Cross,
                attrs(-0.12, 0.55, 0.38, 0.42, 0.3, OpenEven, 0.55, 0.08),
            );
            l.starter.age_days = 7;
            l.flour_white = 0.8;
            l.flour_wholemeal = 0.2;
            l.attrs.depth = 0.15;
            l.attrs.crumb_colour = Rgb(230, 214, 182);
            l.tasting_note = "mild, milky, a hint of yoghurt".into();
            l
        }
        LoafPreset::FoolsCrumb => {
            let mut l = base(
                3303,
                Shape::Boule,
                ScorePattern::SingleSlash,
                attrs(-0.7, 0.68, 0.3, 0.45, 0.9, FoolsCrumb, 0.62, 0.05),
            );
            l.attrs.blowout = 0.65;
            l.attrs.gummy = 0.2;
            l.causes = vec![cause(
                "crumb",
                "Tunnels up top: the bulk ended early. Your starter was strong; the timing wasn't.",
            )];
            l
        }
        LoafPreset::Collapsed => {
            let mut l = base(
                4404,
                Shape::Batard,
                ScorePattern::SingleSlash,
                attrs(0.85, 0.15, 0.04, 0.45, 0.8, Collapsed, 0.36, 0.05),
            );
            l.attrs.sour = 0.85;
            l.causes = vec![cause(
                "spring",
                "Flat and pale: it overproofed and used up its sugars.",
            )];
            l
        }
        LoafPreset::Dense => {
            let mut l = base(
                5505,
                Shape::Boule,
                ScorePattern::Square,
                attrs(-0.25, 0.1, 0.02, 0.06, 0.2, Dense, 0.6, 0.0),
            );
            l.flour_white = 0.6;
            l.flour_wholemeal = 0.4;
            l.attrs.gummy = 0.55;
            l.attrs.crumb_colour = Rgb(212, 192, 158);
            l.causes = vec![cause(
                "crumb",
                "A brick: the starter was too weak to raise it.",
            )];
            l
        }
        LoafPreset::Pale => base(
            6606,
            Shape::Boule,
            ScorePattern::Wheat,
            attrs(0.0, 0.72, 0.55, 0.6, 0.45, OpenEven, 0.16, 0.1),
        ),
        LoafPreset::Burnt => base(
            7707,
            Shape::Batard,
            ScorePattern::SingleSlash,
            attrs(0.05, 0.8, 0.78, 0.66, 0.5, OpenEven, 0.97, 0.25),
        ),
        LoafPreset::Blistered => {
            let mut l = base(
                8808,
                Shape::Batard,
                ScorePattern::Wheat,
                attrs(0.0, 0.86, 0.75, 0.72, 0.55, OpenEven, 0.66, 0.95),
            );
            l.attrs.sour = 0.75;
            l.attrs.depth = 0.85;
            l
        }
        LoafPreset::Rye => {
            let mut l = base(
                9909,
                Shape::Boule,
                ScorePattern::Spiral,
                attrs(0.05, 0.42, 0.2, 0.3, 0.3, Tight, 0.72, 0.05),
            );
            l.flour_white = 0.6;
            l.flour_wholemeal = 0.0;
            l.flour_rye = 0.4;
            l.attrs.crumb_colour = Rgb(178, 152, 120);
            l.hydration = 80.0;
            l
        }
        LoafPreset::Gummy => {
            let mut l = base(
                1010,
                Shape::Boule,
                ScorePattern::Square,
                attrs(-0.05, 0.75, 0.6, 0.6, 0.45, OpenEven, 0.64, 0.15),
            );
            l.attrs.gummy = 0.85;
            l.causes = vec![cause("crumb", "Gummy: it was sliced before it had cooled.")];
            l
        }
    }
}

/// All preset loaves with their names.
pub fn all() -> Vec<(LoafPreset, Loaf)> {
    LOAF_PRESETS.iter().map(|&p| (p, loaf(p))).collect()
}

/// The stages with a dough scene, in bake order.
pub const DOUGH_STAGES: [BakeStage; 11] = [
    BakeStage::Levain,
    BakeStage::Autolyse,
    BakeStage::Bulk,
    BakeStage::BenchRest,
    BakeStage::Proof,
    BakeStage::Retard,
    BakeStage::OvenLidOn,
    BakeStage::OvenLidOff,
    BakeStage::Cooling,
    BakeStage::Sliced,
    BakeStage::Lost,
];

/// Short lowercase name of a bake stage.
pub fn stage_name(s: BakeStage) -> &'static str {
    match s {
        BakeStage::Levain => "levain",
        BakeStage::Autolyse => "autolyse",
        BakeStage::Bulk => "bulk",
        BakeStage::BenchRest => "bench-rest",
        BakeStage::Proof => "proof",
        BakeStage::Retard => "retard",
        BakeStage::OvenLidOn => "oven-lid-on",
        BakeStage::OvenLidOff => "oven-lid-off",
        BakeStage::Cooling => "cooling",
        BakeStage::Sliced => "sliced",
        BakeStage::Lost => "lost",
    }
}

pub fn parse_stage(s: &str) -> Option<BakeStage> {
    let s = s.to_ascii_lowercase().replace('_', "-");
    DOUGH_STAGES.iter().copied().find(|&st| stage_name(st) == s)
}

const DOUGH: Rgb = Rgb(232, 220, 194);

fn obs(stage: BakeStage) -> DoughObservation {
    DoughObservation {
        stage,
        stage_hours: 0.0,
        rise: 1.0,
        activity: 0.3,
        gluten: 0.5,
        folds_done: 0,
        dome: 0.3,
        colour: DOUGH,
        shape: None,
        score_pattern: None,
        crust_colour: 0.0,
        spring_progress: 0.0,
        steam: 0.0,
    }
}

/// The dough partway (`t` 0..1) through a stage of a bake that ends in
/// `loaf`. Use it to play a stage forward or to pick a representative frame.
pub fn dough_at(loaf: &Loaf, stage: BakeStage, t: f32) -> DoughObservation {
    let t = t.clamp(0.0, 1.0);
    let mut o = obs(stage);
    o.shape = Some(loaf.shape);
    o.colour = dough_colour(loaf);
    match stage {
        BakeStage::Levain => {
            o.stage_hours = 1.0 + 7.0 * t;
            o.rise = 1.0 + 1.1 * t;
            o.activity = 0.3 + 0.6 * t;
            o.dome = 0.6 - 0.3 * t;
            o.shape = None;
        }
        BakeStage::Autolyse => {
            o.stage_hours = t;
            o.gluten = 0.05 + 0.3 * t;
            o.activity = 0.0;
            o.shape = None;
        }
        BakeStage::Bulk => {
            o.stage_hours = 6.0 * t;
            o.rise = 1.0 + 0.85 * t;
            o.activity = 0.2 + 0.7 * t;
            o.gluten = 0.4 + 0.5 * t.min(0.5) * 2.0 * 0.5;
            o.folds_done = (t * 8.0).min(4.0) as u8;
            o.dome = 0.2 + 0.6 * t;
            o.shape = None;
        }
        BakeStage::BenchRest => {
            o.stage_hours = 0.4 * t;
            o.rise = 1.0;
            o.gluten = 0.85;
            o.activity = 0.4;
            o.dome = 0.7 - 0.3 * t;
        }
        BakeStage::Proof | BakeStage::Retard => {
            o.stage_hours = if stage == BakeStage::Retard {
                14.0 * t
            } else {
                2.5 * t
            };
            o.rise = 1.0 + 0.45 * t;
            o.gluten = 0.9;
            o.activity = if stage == BakeStage::Retard {
                0.15
            } else {
                0.55
            };
            o.dome = 0.6;
        }
        BakeStage::OvenLidOn | BakeStage::OvenLidOff => {
            o = oven_at(
                loaf,
                if stage == BakeStage::OvenLidOn {
                    t * 0.3
                } else {
                    0.3 + t * 0.7
                },
            );
        }
        BakeStage::Cooling => {
            o.stage_hours = 1.5 * t;
            o.crust_colour = loaf.attrs.crust_colour;
            o.spring_progress = 1.0;
            o.steam = 0.9 * (1.0 - t);
            o.score_pattern = Some(loaf.score_pattern);
        }
        BakeStage::Sliced => {
            o.crust_colour = loaf.attrs.crust_colour;
            o.spring_progress = 1.0;
            o.score_pattern = Some(loaf.score_pattern);
        }
        BakeStage::Lost => {
            o.stage_hours = 20.0;
            o.rise = 2.4;
            o.activity = 0.05;
            o.gluten = 0.1;
            o.dome = -0.8;
            o.shape = None;
        }
    }
    if matches!(
        stage,
        BakeStage::Proof | BakeStage::Retard | BakeStage::BenchRest
    ) {
        o.score_pattern = None;
    }
    o
}

/// The dough at the scoring step: proofed, turned out, scored.
pub fn scored(loaf: &Loaf) -> DoughObservation {
    let mut o = dough_at(loaf, BakeStage::Proof, 1.0);
    o.score_pattern = Some(loaf.score_pattern);
    o.stage_hours = 0.0;
    o
}

/// A whole oven session scripted over `t` 0..1: lid on until 0.3 (most of
/// the spring happens unseen under the lid), the lid lifts, the loaf
/// finishes springing and the crust browns to the loaf's final colour.
pub fn oven_at(loaf: &Loaf, t: f32) -> DoughObservation {
    let t = t.clamp(0.0, 1.0);
    let lid_off = 0.3;
    let mut o = obs(BakeStage::OvenLidOn);
    o.shape = Some(loaf.shape);
    o.score_pattern = Some(loaf.score_pattern);
    o.colour = dough_colour(loaf);
    o.gluten = 0.9;
    let target = loaf.attrs.crust_colour;
    if t < lid_off {
        let k = t / lid_off;
        o.stage_hours = k * 20.0 / 60.0;
        o.spring_progress = 0.6 * (k * 1.4).min(1.0);
        o.crust_colour = 0.08 * k;
        o.steam = 0.9;
    } else {
        let k = (t - lid_off) / (1.0 - lid_off);
        o.stage = BakeStage::OvenLidOff;
        o.stage_hours = k * 25.0 / 60.0;
        o.spring_progress = 0.6 + 0.4 * (k / 0.35).min(1.0);
        let brown = ((k - 0.05) / 0.9).clamp(0.0, 1.0);
        o.crust_colour = 0.08 + (target - 0.08) * brown.powf(0.8);
        o.steam = 0.9 * (1.0 - k).powi(2) + 0.1;
    }
    o
}

/// Raw dough colour for a loaf's flour.
pub fn dough_colour(loaf: &Loaf) -> Rgb {
    let c = loaf.attrs.crumb_colour;
    let mix = |v: u8, k: f32| (v as f32 * (1.0 - k) + 238.0 * k) as u8;
    Rgb(mix(c.0, 0.15), mix(c.1, 0.12), mix(c.2, 0.05))
}
