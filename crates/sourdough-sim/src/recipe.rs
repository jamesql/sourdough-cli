//! A bread recipe in real grams, with baker's percentages (research §6.1).

use serde::{Deserialize, Serialize};

use crate::genome::FlourMix;

/// Feeding a portion of starter into a levain for the dough (04-bake §2, first row).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LevainBuild {
    /// Starter taken from the jar (`Action::TakeLevain { grams }`).
    pub starter_g: f64,
    pub flour_g: f64,
    pub water_g: f64,
    pub flour: FlourMix,
}

/// One loaf. Amounts are what goes in the bowl; percentages are derived.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    /// Flour in the dough, not counting the levain's.
    pub flour_g: f64,
    pub flour: FlourMix,
    pub water_g: f64,
    /// Ripe levain added to the dough.
    pub levain_g: f64,
    pub salt_g: f64,
    /// `None` uses the portion taken from the starter directly as the levain.
    pub build: Option<LevainBuild>,
}

impl Default for Recipe {
    fn default() -> Self {
        Recipe::country_loaf()
    }
}

impl Recipe {
    /// A plain country loaf: 500 g flour (10 % wholemeal), 75 % hydration,
    /// 20 % levain, 2 % salt (research §6.1: water 70–80 % for mostly white
    /// flour, salt about 2 %, levain 10–20 %). The levain is built from 25 g of
    /// starter with 50 g flour and 50 g water (1:2:2), which leaves 25 g in the
    /// jar so the 100 g can be scooped without scraping.
    pub fn country_loaf() -> Recipe {
        Recipe {
            flour_g: 500.0,
            flour: FlourMix::blend(90.0, 10.0, 0.0),
            water_g: 375.0,
            levain_g: 100.0,
            salt_g: 10.0,
            build: Some(LevainBuild {
                starter_g: 25.0,
                flour_g: 50.0,
                water_g: 50.0,
                flour: FlourMix::WHITE,
            }),
        }
    }

    /// Grams of starter to take from the jar for this recipe.
    pub fn starter_needed_g(&self) -> f64 {
        self.build.map(|b| b.starter_g).unwrap_or(self.levain_g)
    }

    /// Water as a percentage of the dough flour (the usual baker's figure).
    pub fn hydration_pct(&self) -> f64 {
        100.0 * self.water_g / self.flour_g.max(1e-9)
    }

    pub fn levain_pct(&self) -> f64 {
        100.0 * self.levain_g / self.flour_g.max(1e-9)
    }

    pub fn salt_pct(&self) -> f64 {
        100.0 * self.salt_g / self.flour_g.max(1e-9)
    }

    /// Hydration counting the levain's flour and water, for a levain at
    /// `levain_hydration` (1.0 for equal weights).
    pub fn total_hydration_pct(&self, levain_hydration: f64) -> f64 {
        let lf = self.levain_g / (1.0 + levain_hydration);
        let lw = self.levain_g - lf;
        100.0 * (self.water_g + lw) / (self.flour_g + lf).max(1e-9)
    }

    /// Weight of the dough before baking.
    pub fn dough_g(&self) -> f64 {
        self.flour_g + self.water_g + self.levain_g + self.salt_g
    }

    /// Levain hydration implied by the build (1.0 if used straight from the starter).
    pub fn levain_hydration(&self) -> f64 {
        match self.build {
            Some(b) if b.flour_g > 0.0 => {
                // The starter part is close to the jar's own hydration; assume 100 %.
                let f = b.flour_g + b.starter_g / 2.0;
                let w = b.water_g + b.starter_g / 2.0;
                w / f
            }
            _ => 1.0,
        }
    }

    /// Whether the amounts make a dough at all.
    pub fn is_valid(&self) -> bool {
        let finite = [self.flour_g, self.water_g, self.levain_g, self.salt_g]
            .iter()
            .all(|x| x.is_finite() && *x >= 0.0);
        finite && self.flour_g > 0.0 && self.levain_g > 0.0
    }
}

fn flour_words(f: FlourMix, grams: f64) -> String {
    let parts = [
        (f.white, "white"),
        (f.wholemeal, "wholemeal"),
        (f.rye, "rye"),
    ];
    let named: Vec<String> = parts
        .iter()
        .filter(|(x, _)| *x > 0.001)
        .map(|(x, n)| format!("{:.0} g {n}", x * grams))
        .collect();
    if named.len() <= 1 {
        parts
            .iter()
            .find(|(x, _)| *x > 0.001)
            .map(|(_, n)| format!("{n} flour"))
            .unwrap_or_else(|| "flour".to_string())
    } else {
        named.join(", ")
    }
}

fn clock(start: jiff::Timestamp, t: jiff::Timestamp) -> String {
    let m = ((t.as_second() - start.as_second()).max(0) + 30) / 60;
    format!("{:>2}:{:02}", m / 60, m % 60)
}

/// The recipe in grams and baker's percentages, and the expected timeline at a
/// kitchen held at `kitchen_c`, worked out by the model for a healthy,
/// two-month-old starter. Plain text a person can follow at the bench.
pub fn recipe_text(recipe: &Recipe, kitchen_c: f64) -> String {
    use crate::bake_scenario::{BakePlan, reference_levain, run_bake};
    use crate::env::Env;
    use crate::loaf::BakeStage;
    use std::fmt::Write;

    let env = Env::fixed(kitchen_c);
    let mut s = String::new();
    let lh = recipe.levain_hydration();
    let _ = writeln!(
        s,
        "Sourdough loaf: about {:.0} g of dough",
        recipe.dough_g()
    );
    let rows = [
        (
            recipe.flour_g,
            format!("flour ({})", flour_words(recipe.flour, recipe.flour_g)),
            100.0,
        ),
        (recipe.water_g, "water".to_string(), recipe.hydration_pct()),
        (
            recipe.levain_g,
            "ripe levain".to_string(),
            recipe.levain_pct(),
        ),
        (recipe.salt_g, "salt".to_string(), recipe.salt_pct()),
    ];
    for (g, what, pct) in rows {
        let _ = writeln!(s, "  {g:>5.0} g  {what:<38} {pct:>5.1} %");
    }
    let _ = writeln!(
        s,
        "  Hydration counting the levain's flour and water: {:.0} %.",
        recipe.total_hydration_pct(lh)
    );
    match recipe.build {
        Some(b) => {
            let _ = writeln!(
                s,
                "Levain: {:.0} g starter + {:.0} g {} + {:.0} g water, from a starter that is rising well.",
                b.starter_g,
                b.flour_g,
                flour_words(b.flour, b.flour_g),
                b.water_g
            );
        }
        None => {
            let _ = writeln!(
                s,
                "Levain: {:.0} g of starter taken at its peak.",
                recipe.levain_g
            );
        }
    }

    let levain = reference_levain(&env, recipe);
    let counter = run_bake(&levain, recipe, &env, &BakePlan::default(), None);
    let retard = run_bake(&levain, recipe, &env, &BakePlan::overnight(14.0), None);
    let b = &counter.bake;
    let t = &b.times;
    let start = b.started_at;
    let _ = writeln!(
        s,
        "\nTimeline at {kitchen_c:.0} °C (hours:minutes from building the levain), worked out for a healthy, two-month-old starter. Yours may run faster or slower: go by the dough."
    );
    let line = |s: &mut String, at: Option<jiff::Timestamp>, text: &str| {
        if let Some(at) = at {
            let _ = writeln!(s, "  {}  {text}", clock(start, at));
        }
    };
    line(
        &mut s,
        Some(start),
        "Build the levain and leave it covered at room temperature.",
    );
    line(
        &mut s,
        t.mixed_at.filter(|m| Some(*m) != t.levain_added_at),
        "Mix the flour and water until no dry bits remain; cover and autolyse.",
    );
    if let Some(lu) = b.levain_use {
        line(
            &mut s,
            t.levain_added_at,
            &format!(
                "The levain should be domed, about {:.0} % up. Add it with the salt and pinch them through. Bulk starts.",
                (lu.rise - 1.0).max(0.0) * 100.0
            ),
        );
    }
    if let (Some(first), Some(last)) = (t.folds.first(), t.folds.last()) {
        let _ = writeln!(
            s,
            "  {}  {} sets of stretch and folds, every 30 minutes, until {}.",
            clock(start, *first),
            t.folds.len(),
            clock(start, *last).trim()
        );
    }
    if let Some(r) = b.bulk {
        line(
            &mut s,
            t.shaped_at,
            &format!(
                "Bulk done when the dough has risen about {:.0} % (dough at {:.0} °C), domed and jiggly with bubbles at the sides. Pre-shape, rest 20-30 minutes, shape.",
                r.target * 100.0,
                r.temp_c
            ),
        );
    }
    if let (Some(p), Some(o)) = (t.proof_at, t.oven_at) {
        let _ = writeln!(
            s,
            "  {}  Into a floured banneton. On the counter it should be ready in about {}: a poke springs back slowly.",
            clock(start, p),
            crate::bake::duration(o.as_second() - p.as_second())
        );
    }
    let mut overnight =
        "         Or proof it in the fridge overnight instead and bake straight from cold"
            .to_string();
    let into_fridge = retard
        .rows
        .iter()
        .find(|r| r.stage == BakeStage::Retard && r.event.is_some());
    if let Some(row) = into_fridge {
        let h = |t: Option<jiff::Timestamp>| {
            t.map(|t| (t.as_second() - row.at.as_second()) as f64 / 3600.0)
        };
        match (h(row.ready_at), h(row.past_at)) {
            (Some(r), Some(p)) => overnight.push_str(&format!(
                ": anywhere from {:.0} h to about {:.0} h in the fridge",
                r.max(crate::bake_model::RETARD_MIN_H),
                p
            )),
            (Some(r), None) => overnight.push_str(&format!(
                ": from {:.0} h in the fridge",
                r.max(crate::bake_model::RETARD_MIN_H)
            )),
            _ => {}
        }
    }
    let _ = writeln!(s, "{overnight}.");
    line(
        &mut s,
        t.oven_at,
        "Score and bake in a Dutch oven preheated to 250 °C (start preheating 45 minutes before), 20 minutes with the lid on.",
    );
    if let (Some(off), Some(out)) = (t.lid_off_at, t.out_at) {
        let _ = writeln!(
            s,
            "  {}  Lid off. Bake about {:.0} minutes more, until deep golden to mahogany.",
            clock(start, off),
            (out.as_second() - off.as_second()) as f64 / 60.0
        );
    }
    line(
        &mut s,
        t.out_at,
        "Out onto a rack. Let it cool at least an hour before slicing; two is better.",
    );
    s
}
