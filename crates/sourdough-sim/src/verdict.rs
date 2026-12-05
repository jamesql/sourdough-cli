//! The care-to-loaf mapping (04-bake-and-loaf §3; research §6.2, §8.3).
//!
//! Every attribute follows from what the levain, the dough and the oven
//! actually did. Weights are tuning values inside the causes the research
//! lists; there is no single score.

use crate::bake::{Bake, crumb_colour, crust_at, crust_words, oven_minutes};
use crate::bake_model::{self as bm};
use crate::loaf::{Cause, CrumbType, Loaf, LoafAttrs, ScorePattern};

/// Bumped when the mapping or a generator changes in a way that alters old loaves.
pub const RENDER_VERSION: u16 = 1;

/// Maturity time constant for flavour depth, days: depth saturates over about
/// 60 days (04-bake §3; research §2.2, community shift over weeks).
pub const DEPTH_DAYS: f64 = 20.0;

/// Below this levain vigour the dough cannot be raised properly (Dense).
pub const WEAK_VIGOUR: f64 = 0.4;
/// A dough whose highest rise never passed this is a brick.
pub const BRICK_RISE: f64 = 1.3;

fn score_factor(p: Option<ScorePattern>) -> f64 {
    // A single long cut at a shallow angle opens the biggest ear; decorative
    // patterns spread the expansion over many cuts (research §6.1 "Score").
    match p {
        Some(ScorePattern::SingleSlash) => 1.0,
        Some(ScorePattern::Cross) | Some(ScorePattern::Square) => 0.6,
        Some(ScorePattern::Wheat) => 0.45,
        Some(ScorePattern::Spiral) => 0.35,
        Some(ScorePattern::None) | None => 0.0,
    }
}

fn add(causes: &mut Vec<Cause>, about: &str, text: String) {
    causes.push(Cause {
        about: about.to_string(),
        text,
    });
}

fn hm(h: f64) -> String {
    let m = (h * 60.0).round() as i64;
    if m >= 60 {
        format!("{} h {:02} m", m / 60, m % 60)
    } else {
        format!("{m} m")
    }
}

/// Builds the loaf from a bake that has been sliced (or at least taken out).
pub(crate) fn make_loaf(b: &Bake) -> Loaf {
    let d = b.dough.as_ref().expect("a sliced bake has dough");
    let lu = b.levain_use.expect("a sliced bake has a levain");
    let p = b
        .proof
        .or_else(|| crate::bake::proof_now(b))
        .expect("dough");
    let out_at = b.times.out_at.unwrap_or(b.as_of);
    let sliced_at = b.times.sliced_at.unwrap_or(b.as_of);
    let (lid_on, lid_off) = oven_minutes(b, out_at);
    let steam = bm::steam_factor(lid_on);
    let done = bm::doneness(lid_on + lid_off);
    let cool_min = (sliced_at.as_second() - out_at.as_second()) as f64 / 60.0;
    let hot = bm::hot_slice(cool_min);
    let crust = crust_at(b, out_at);

    let v = lu.vigour;
    let g = d.gluten();
    let over_ripe = d.over_ripe;
    let total = p.total;
    let under = (-total).max(0.0);
    let over = total.max(0.0);
    let hyd = d.hydration;
    let whole = d.flour.whole_grain();
    let shaping = b.shaping_skill;
    let scoring = b.scoring_skill;
    let sf = score_factor(b.score_pattern);
    let bulk = b.bulk;
    let bulk_err = bulk.map(|r| r.error).unwrap_or(p.bulk);
    let peak_rise = bulk.map(|r| r.rise).unwrap_or(1.0).max(d.high_water);
    let retard = (d.cold_h / bm::BLISTER_COLD_H).clamp(0.0, 1.0);

    // Oven spring: vigour × gluten × steam, cut by over-ripe levain; an
    // underproofed loaf keeps much of its height (and bursts), an overproofed
    // one spreads flat (research §6.2 "Oven spring").
    let spring_base = v * (0.35 + 0.65 * g) * steam * (1.0 - 0.5 * over_ripe);
    let spring = (spring_base * (1.0 - 0.3 * under - 1.2 * over)).clamp(0.0, 1.0);

    // Ear: vigour × gluten × proof accuracy × scoring, with steam (research §6.2 "Ear").
    let ear = (v
        * (0.3 + 0.7 * g)
        * steam
        * (1.0 - 0.6 * over_ripe)
        * (1.0 - 1.3 * total.abs()).max(0.0)
        * sf
        * (0.35 + 0.65 * scoring))
        .clamp(0.0, 1.0);

    // Crumb openness: vigour × enough fermentation × hydration × gentle hands
    // (research §6.2 "Crumb: open"); whole grain tightens it.
    let hyd_f = (0.45 + (hyd - 0.62) * 2.6).clamp(0.3, 1.0);
    let ferm = (1.0 - 0.8 * under - 0.9 * over).clamp(0.0, 1.0);
    let crumb_open =
        (v.sqrt() * ferm * hyd_f * (0.6 + 0.4 * shaping) * (1.0 - 0.3 * whole)).clamp(0.0, 1.0);
    let crumb_irregularity =
        (0.25 + 0.6 * (hyd - 0.72).max(0.0) + 0.9 * under + 0.6 * over).clamp(0.0, 1.0);

    let crumb_type = if v < WEAK_VIGOUR || peak_rise < BRICK_RISE {
        CrumbType::Dense
    } else if over > 0.45 {
        CrumbType::Collapsed
    } else if bulk_err < -0.45 || under > 0.45 {
        CrumbType::FoolsCrumb
    } else if hyd < 0.68 || over > bm::PROOF_TOL || g < 0.45 || shaping < 0.35 || whole > 0.6 {
        CrumbType::Tight
    } else {
        CrumbType::OpenEven
    };

    // Blisters: cold retard × vigour, and they need steam (research §6.2).
    let blisters = (retard * v.sqrt() * steam * (1.0 - 0.5 * over)).clamp(0.0, 1.0);

    // Sourness from the dough's acidity; acetic acid tastes sharper.
    let ph = d.ph();
    let acetic = d.acetic_share();
    let sour = ((5.05 - ph) / 1.6 + 0.4 * (acetic - 0.2).max(0.0)).clamp(0.0, 1.0);

    // Depth: a mature starter (saturating over ~60 days) and a long cold retard.
    let maturity = lu.maturity;
    let depth = (0.72 * (1.0 - (-maturity / DEPTH_DAYS).exp()) + 0.2 * retard + 0.08 * whole)
        .clamp(0.0, 1.0);

    // Gummy: sliced hot, underbaked, strongly underproofed, or a brick.
    let underbaked = ((0.95 - done) / 0.25).clamp(0.0, 1.0);
    let gummy_under = ((under - 0.3) * 1.2).max(0.0);
    let gummy_dense = if crumb_type == CrumbType::Dense {
        0.6
    } else {
        0.0
    };
    let gummy = hot
        .max(underbaked)
        .max(gummy_under)
        .max(gummy_dense)
        .clamp(0.0, 1.0);

    // Ruptures away from the score: underproofed dough bursting, or no score at all.
    let unscored = if sf == 0.0 { 0.5 * v } else { 0.0 };
    let blowout = (under * 0.9 * v * (1.1 - 0.4 * scoring) + unscored).clamp(0.0, 1.0);

    let attrs = LoafAttrs {
        proof: total as f32,
        spring: spring as f32,
        ear: ear as f32,
        crumb_open: crumb_open as f32,
        crumb_irregularity: crumb_irregularity as f32,
        crumb_type,
        crust_colour: crust as f32,
        blisters: blisters as f32,
        sour: sour as f32,
        acetic: acetic as f32,
        depth: depth as f32,
        gummy: gummy as f32,
        blowout: blowout as f32,
        crumb_colour: crumb_colour(d.flour),
    };

    // ---- Causes ---------------------------------------------------------
    let mut causes = Vec::new();
    let care = b.levain.care;
    let neglect_days = care.longest_gap_h / 24.0;
    let strong = v >= 0.6;
    if let Some(r) = bulk {
        let rose = format!("{:.0} %", (r.rise - 1.0).max(0.0) * 100.0);
        let due = format!("{:.0} %", r.target * 100.0);
        let temp = format!("{:.0} °C", r.temp_c);
        match crumb_type {
            CrumbType::Dense => {
                let why = if neglect_days >= 3.0 {
                    format!(
                        "the starter had gone {:.0} days without a feed, and a neglected starter needs several feeds before it can raise a dough",
                        neglect_days
                    )
                } else if lu.ripeness < 0.4 {
                    "the levain went in long before it was ripe".to_string()
                } else if lu.hours_past_peak > 4.0 {
                    format!(
                        "the levain was used {:.0} h past its peak and had little life left",
                        lu.hours_past_peak
                    )
                } else {
                    "the levain was too weak to raise it".to_string()
                };
                add(
                    &mut causes,
                    "crumb",
                    format!("Dense and close, almost a brick: {why}. The dough only rose {rose}."),
                );
            }
            CrumbType::FoolsCrumb => {
                let tail = if strong {
                    " Your starter was strong; the timing wasn't."
                } else {
                    ""
                };
                add(
                    &mut causes,
                    "crumb",
                    format!(
                        "Tunnels up top over a tight crumb: underfermented. The bulk ended after {} at {rose} rise, where about {due} was due at {temp}.{tail}",
                        hm(r.hours)
                    ),
                );
            }
            CrumbType::Collapsed => {
                let why = if r.error > bm::BULK_TOL {
                    format!(
                        "the bulk ran {} at {temp}, rising to {rose} where {due} was due, and the dough peaked and fell",
                        hm(r.hours)
                    )
                } else if p.breakdown > 0.1 {
                    format!(
                        "it sat {} in the fridge; the acids and enzymes wore the gluten out",
                        hm(d.cold_h)
                    )
                } else {
                    "the final proof went on long after the dough was ready".to_string()
                };
                add(
                    &mut causes,
                    "crumb",
                    format!(
                        "Flat, with torn holes over a dense band at the bottom: overproofed. {}.",
                        capital(&why)
                    ),
                );
            }
            CrumbType::OpenEven => add(
                &mut causes,
                "crumb",
                format!(
                    "Open, even crumb: the bulk went to {rose} at {temp} (about {due} was due) and the proof was right."
                ),
            ),
            CrumbType::Tight => {
                let why = if hyd < 0.68 {
                    "a stiff, low-hydration dough".to_string()
                } else if over > bm::PROOF_TOL {
                    "a little overproofed".to_string()
                } else if g < 0.45 {
                    format!("the gluten never got strong ({} sets of folds)", b.folds)
                } else if shaping < 0.35 {
                    "rough shaping pressed the gas out".to_string()
                } else {
                    "a lot of whole grain".to_string()
                };
                add(&mut causes, "crumb", format!("Tight, even crumb: {why}."));
            }
        }
    }
    if under > bm::PROOF_TOL && crumb_type != CrumbType::Dense {
        add(
            &mut causes,
            "spring",
            "Underproofed: it burst upward in the oven and tore away from the score.".to_string(),
        );
    }
    if spring >= 0.6 && ear >= 0.45 {
        add(
            &mut causes,
            "ear",
            format!(
                "Tall with a proud ear: strong gluten from {} sets of folds, a lively levain and a steamy start under the lid.",
                b.folds
            ),
        );
    } else if sf == 0.0 {
        add(
            &mut causes,
            "ear",
            "No score, so no ear: the crust split wherever it was weakest.".to_string(),
        );
    } else if ear < 0.25 && crumb_type != CrumbType::Dense && over <= 0.45 {
        let why = if lid_on < 10.0 {
            "the lid came off early and the crust set before it could open"
        } else if g < 0.5 {
            "the gluten was weak"
        } else if total.abs() > bm::PROOF_TOL {
            "the proof was off"
        } else {
            "the score was shallow"
        };
        add(&mut causes, "ear", format!("Little ear: {why}."));
    }
    if over_ripe > 0.3 {
        add(
            &mut causes,
            "ear",
            format!(
                "The levain went in {:.0} h past its peak; its acids and enzymes had started to weaken the gluten.",
                lu.hours_past_peak
            ),
        );
    }
    if crust >= bm::BURNT {
        add(
            &mut causes,
            "crust",
            format!(
                "Burnt: {} in the oven with the lid off.",
                hm(lid_off / 60.0)
            ),
        );
    } else if crust < 0.35 {
        let why = if lid_off < 12.0 {
            "it came out before the crust could colour"
        } else {
            "the dough had used up its sugars"
        };
        add(&mut causes, "crust", format!("Pale crust: {why}."));
    } else if blisters > 0.4 {
        add(
            &mut causes,
            "crust",
            format!(
                "A {} crust, blistered from {} cold in the fridge.",
                crust_words(crust),
                hm(d.cold_h)
            ),
        );
    }
    if hot > 0.3 {
        add(
            &mut causes,
            "crumb",
            format!(
                "Gummy: sliced {} out of the oven, while the crumb was still setting.",
                hm(cool_min / 60.0)
            ),
        );
    } else if underbaked > 0.3 {
        add(
            &mut causes,
            "crumb",
            format!(
                "Gummy in the middle: only {} in the oven, not baked through.",
                hm((lid_on + lid_off) / 60.0)
            ),
        );
    }
    if maturity < 14.0 {
        add(
            &mut causes,
            "flavour",
            format!(
                "Simple, mild flavour: the starter is only {} days old. Depth comes with weeks of feeding.",
                b.starter.age_days
            ),
        );
    } else if depth >= 0.7 {
        add(
            &mut causes,
            "flavour",
            "Deep, layered flavour from a mature starter and a long, cold rest.".to_string(),
        );
    }

    Loaf {
        seed: b.seed,
        render_version: RENDER_VERSION,
        baked_at_unix: out_at.as_second(),
        starter: b.starter.clone(),
        shape: b.shape.unwrap_or(crate::loaf::Shape::Boule),
        score_pattern: b.score_pattern.unwrap_or(ScorePattern::None),
        flour_white: d.flour.white as f32,
        flour_wholemeal: d.flour.wholemeal as f32,
        flour_rye: d.flour.rye as f32,
        hydration: (hyd * 100.0) as f32,
        tasting_note: tasting_note(&attrs, d.flour, maturity),
        attrs,
        causes,
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// A short tasting note from sourness, acidity profile, depth and flour (04-bake §3).
pub fn tasting_note(a: &LoafAttrs, flour: crate::genome::FlourMix, maturity: f64) -> String {
    let mut words: Vec<&str> = Vec::new();
    words.push(match a.sour {
        s if s < 0.3 => "mild",
        s if s < 0.5 => "gently tangy",
        s if s < 0.72 => "tangy",
        _ => "sharply sour",
    });
    if a.acetic > 0.32 {
        words.push("with a vinegar edge");
    } else if a.sour < 0.5 {
        words.push("milky");
    }
    words.push(if flour.rye > 0.2 {
        "earthy with rye"
    } else if flour.wholemeal > 0.2 {
        "nutty"
    } else {
        "wheaty"
    });
    if a.depth >= 0.7 {
        words.push("toasty, with a long finish");
    } else if a.depth >= 0.5 {
        words.push("a little caramel");
    } else if maturity < 14.0 {
        words.push("a little green apple");
    }
    if a.crust_colour >= bm::BURNT as f32 {
        words.push("and a bitter, charred crust");
    } else if a.gummy > 0.4 {
        words.push("damp and doughy in the middle");
    }
    words.join(", ")
}
