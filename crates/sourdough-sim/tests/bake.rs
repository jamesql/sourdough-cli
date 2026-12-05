//! The bake: named scenarios, ordering, composition, determinism and ranges
//! (docs/architecture/04-bake-and-loaf.md).

use jiff::{SignedDuration, Timestamp};
use sourdough_sim::bake_model::{BURNT, PROOF_TOL};
use sourdough_sim::bake_scenario::{
    BakePlan, BakeRun, ProofPlan, When, levain_at_peak, neglected, run_bake, well_kept,
};
use sourdough_sim::*;

fn born() -> Timestamp {
    "2026-01-05T08:00:00Z".parse().unwrap()
}

fn levain(seed: u64, age_days: f64, env: &Env) -> LevainSnapshot {
    let s = well_kept(seed, born(), age_days);
    levain_at_peak(&s, env, Recipe::country_loaf().starter_needed_g()).1
}

fn bake(seed: u64, age_days: f64, temp: f64, plan: BakePlan) -> BakeRun {
    let env = Env::fixed(temp);
    let l = levain(seed, age_days, &env);
    run_bake(&l, &Recipe::country_loaf(), &env, &plan, None)
}

fn loaf(run: &BakeRun) -> &Loaf {
    run.loaf.as_ref().expect("the bake made a loaf")
}

fn causes(l: &Loaf) -> String {
    l.causes
        .iter()
        .map(|c| format!("{}: {}", c.about, c.text))
        .collect::<Vec<_>>()
        .join(" | ")
}

// ---------------------------------------------------------------------------
// Timings against the research (§6.1)
// ---------------------------------------------------------------------------

/// Bulk reaches the temperature's target rise on the published timeline: 24 °C
/// 5–7 h to 50 %, 21 °C 8–12 h to 75–100 % (The Sourdough Journey), 27 °C about
/// 3–4 h to 30 % (Tartine). Counter proof after an on-time bulk takes 1–4 h at
/// 21–27 °C (04-bake §2). The levain build ripens in 4–12 h.
#[test]
fn bulk_and_proof_follow_the_published_timeline() {
    for seed in 1..=4 {
        for (temp, lo, hi) in [(21.0, 8.0, 12.5), (24.0, 4.5, 7.0), (27.0, 2.5, 4.0)] {
            let run = bake(seed, 60.0, temp, BakePlan::default());
            let b = &run.bake;
            let r = b.bulk.unwrap();
            assert!(
                (lo..=hi).contains(&r.hours),
                "seed {seed} at {temp} C: bulk {:.1} h",
                r.hours
            );
            assert!(r.error.abs() <= 0.2, "seed {seed} at {temp}: {r:?}");
            let build = (b.times.levain_added_at.unwrap().as_second() - b.started_at.as_second())
                as f64
                / 3600.0;
            assert!(
                (4.0..=12.0).contains(&build),
                "seed {seed} at {temp}: levain took {build:.1} h"
            );
            let proof = (b.times.oven_at.unwrap().as_second()
                - b.times.proof_at.unwrap().as_second()) as f64
                / 3600.0;
            assert!(
                (0.75..=4.0).contains(&proof),
                "seed {seed} at {temp}: counter proof {proof:.1} h"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Named bakes (the owner's list)
// ---------------------------------------------------------------------------

#[test]
fn well_kept_mature_starter_with_good_timing_gives_open_crumb_spring_and_ear() {
    for seed in 1..=6 {
        let run = bake(seed, 60.0, 22.0, BakePlan::default());
        let l = loaf(&run);
        let a = &l.attrs;
        assert_eq!(
            a.crumb_type,
            CrumbType::OpenEven,
            "seed {seed}: {}",
            causes(l)
        );
        assert!(a.spring >= 0.65, "seed {seed}: spring {}", a.spring);
        assert!(a.ear >= 0.5, "seed {seed}: ear {}", a.ear);
        assert!(
            a.proof.abs() <= PROOF_TOL as f32,
            "seed {seed}: proof {}",
            a.proof
        );
        assert!(a.gummy < 0.2, "seed {seed}: gummy {}", a.gummy);
        assert!(
            (0.45..0.85).contains(&a.crust_colour),
            "seed {seed}: crust {}",
            a.crust_colour
        );
    }
}

#[test]
fn bulk_ended_far_too_early_gives_fools_crumb() {
    for seed in 1..=4 {
        let plan = BakePlan {
            bulk: When::After { hours: 3.0 },
            ..BakePlan::default()
        };
        let run = bake(seed, 60.0, 22.0, plan);
        let l = loaf(&run);
        assert_eq!(
            l.attrs.crumb_type,
            CrumbType::FoolsCrumb,
            "seed {seed}: {}",
            causes(l)
        );
        assert!(l.attrs.proof < 0.0);
        assert!(causes(l).contains("bulk ended"), "{}", causes(l));
    }
}

#[test]
fn bulk_left_overnight_on_a_warm_counter_collapses() {
    for seed in 1..=4 {
        let plan = BakePlan {
            bulk: When::After { hours: 14.0 },
            proof: ProofPlan::Counter {
                when: When::After { hours: 1.5 },
            },
            ..BakePlan::default()
        };
        let run = bake(seed, 60.0, 26.0, plan);
        let l = loaf(&run);
        assert_eq!(
            l.attrs.crumb_type,
            CrumbType::Collapsed,
            "seed {seed}: {}",
            causes(l)
        );
        assert!(l.attrs.proof > 0.45);
        assert!(l.attrs.spring < 0.35, "spring {}", l.attrs.spring);
        // Overproofed dough has eaten its sugars: a paler crust for the same bake.
        let good = bake(seed, 60.0, 26.0, BakePlan::default());
        assert!(l.attrs.crust_colour < loaf(&good).attrs.crust_colour);
    }
}

#[test]
fn week_old_starter_makes_a_modest_loaf_with_less_depth() {
    for seed in 1..=4 {
        let young = bake(seed, 7.0, 22.0, BakePlan::default());
        let old = bake(seed, 60.0, 22.0, BakePlan::default());
        let (y, o) = (&loaf(&young).attrs, &loaf(&old).attrs);
        assert!(
            y.depth + 0.25 < o.depth,
            "seed {seed}: depth {} vs {}",
            y.depth,
            o.depth
        );
        assert!(
            y.spring <= o.spring,
            "seed {seed}: spring {} vs {}",
            y.spring,
            o.spring
        );
        assert!(y.ear <= o.ear, "seed {seed}: ear {} vs {}", y.ear, o.ear);
        // Real but modest: still a loaf with some rise, not a brick.
        assert_ne!(y.crumb_type, CrumbType::Dense, "seed {seed}");
        assert!(y.spring > 0.3, "seed {seed}: spring {}", y.spring);
    }
}

#[test]
fn neglected_sluggish_starter_gives_a_dense_loaf() {
    // Left six days unfed on the counter, refreshed once, and baked on the
    // usual clock (bulk 9 h, proof 2 h) by a baker who did not know.
    for seed in 1..=4 {
        let env = Env::fixed(22.0);
        let s = neglected(seed, born(), 30.0, 6.0);
        assert!(
            matches!(phase(&s, &env), Phase::Sluggish | Phase::Sour),
            "seed {seed}: {:?}",
            phase(&s, &env)
        );
        let (_, l) = levain_at_peak(&s, &env, 25.0);
        let plan = BakePlan {
            levain: When::After { hours: 8.0 },
            bulk: When::After { hours: 9.0 },
            proof: ProofPlan::Counter {
                when: When::After { hours: 2.0 },
            },
            ..BakePlan::default()
        };
        let run = run_bake(&l, &Recipe::country_loaf(), &env, &plan, None);
        let lf = loaf(&run);
        assert_eq!(
            lf.attrs.crumb_type,
            CrumbType::Dense,
            "seed {seed}: {}",
            causes(lf)
        );
        assert!(
            lf.attrs.spring < 0.3,
            "seed {seed}: spring {}",
            lf.attrs.spring
        );
        assert!(causes(lf).contains("without a feed"), "{}", causes(lf));
    }
}

#[test]
fn overnight_retard_adds_blisters_and_depth() {
    for seed in 1..=4 {
        let counter = bake(seed, 60.0, 22.0, BakePlan::default());
        let retard = bake(seed, 60.0, 22.0, BakePlan::overnight(14.0));
        let (c, r) = (&loaf(&counter).attrs, &loaf(&retard).attrs);
        assert!(
            r.blisters > 0.5 && c.blisters < 0.1,
            "{} vs {}",
            r.blisters,
            c.blisters
        );
        assert!(r.depth > c.depth + 0.1, "{} vs {}", r.depth, c.depth);
        // Cold fermentation leans acetic (research §1.3, disputed); the total
        // acid made in a cold dough is not more than in a warm counter proof.
        assert!(r.acetic > c.acetic, "acetic {} vs {}", r.acetic, c.acetic);
        assert!(r.sour >= c.sour - 0.05, "sour {} vs {}", r.sour, c.sour);
        assert_eq!(
            r.crumb_type,
            CrumbType::OpenEven,
            "{}",
            causes(loaf(&retard))
        );
    }
}

#[test]
fn retard_past_48_hours_overproofs() {
    for seed in 1..=4 {
        let fine = bake(seed, 60.0, 22.0, BakePlan::overnight(24.0));
        let long = bake(seed, 60.0, 22.0, BakePlan::overnight(72.0));
        let (f, l) = (&loaf(&fine).attrs, &loaf(&long).attrs);
        assert!(f.proof.abs() <= PROOF_TOL as f32, "24 h: proof {}", f.proof);
        assert!(l.proof > PROOF_TOL as f32, "72 h: proof {}", l.proof);
        assert!(
            matches!(l.crumb_type, CrumbType::Tight | CrumbType::Collapsed),
            "{:?}",
            l.crumb_type
        );
        assert!(l.spring < f.spring - 0.2, "{} vs {}", l.spring, f.spring);
        // The forecast at the start of the retard says when it will be past saving.
        let row = long
            .rows
            .iter()
            .find(|r| r.stage == BakeStage::Retard && r.event.is_some())
            .unwrap();
        let past_h = (row.past_at.unwrap().as_second() - row.at.as_second()) as f64 / 3600.0;
        assert!(
            (36.0..60.0).contains(&past_h),
            "seed {seed}: past after {past_h:.1} h"
        );
    }
}

#[test]
fn sliced_hot_is_gummy() {
    let plan = BakePlan {
        cool_min: 8.0,
        ..BakePlan::default()
    };
    let run = bake(2, 60.0, 22.0, plan);
    let l = loaf(&run);
    assert!(l.attrs.gummy > 0.6, "gummy {}", l.attrs.gummy);
    assert!(causes(l).contains("Gummy"), "{}", causes(l));
    assert!(l.tasting_note.contains("doughy"), "{}", l.tasting_note);
}

#[test]
fn left_in_the_oven_burns() {
    let plan = BakePlan {
        lid_off_min: Some(75.0),
        ..BakePlan::default()
    };
    let run = bake(3, 60.0, 22.0, plan);
    let l = loaf(&run);
    assert!(
        l.attrs.crust_colour >= BURNT as f32,
        "crust {}",
        l.attrs.crust_colour
    );
    assert!(causes(l).contains("Burnt"), "{}", causes(l));
}

#[test]
fn an_agents_dough_moves_itself_to_the_fridge_at_the_end_of_bulk() {
    let env = Env::fixed(24.0).with_policy(Policy::Agent);
    let l = levain(1, 60.0, &env);
    let b = bake_start(&l, &Recipe::country_loaf(), l.at);
    let at = l.at + SignedDuration::from_hours(7);
    let (b, _) = bake_apply(&b, at, BakeAction::AddLevain, &env);
    let f = bake_forecast(&b, &env);
    let due = f
        .auto_fridge_at
        .expect("an agent's dough has an auto-fridge time");
    assert!(f.past_at.unwrap() <= due + SignedDuration::from_mins(10));
    // Nobody comes back for a day.
    let later = bake_advance(&b, at + SignedDuration::from_hours(24), &env);
    assert_eq!(later.stage, BakeStage::Retard);
    assert!(later.auto_fridged);
    assert_eq!(later.times.retard_at, Some(due));
    assert!(later.events.last().unwrap().automatic);
    let bulk = later.bulk.unwrap();
    assert!(bulk.error > 0.2 && bulk.error < 0.4, "{bulk:?}");
    // A person's dough just keeps going on the counter.
    let human = Env::fixed(24.0);
    let (hb, _) = bake_apply(
        &bake_start(&l, &Recipe::country_loaf(), l.at),
        at,
        BakeAction::AddLevain,
        &human,
    );
    let hl = bake_advance(&hb, at + SignedDuration::from_hours(24), &human);
    assert_eq!(hl.stage, BakeStage::Bulk);
    assert!(hl.dough.unwrap().bulk_error() >= 1.0);
}

// ---------------------------------------------------------------------------
// Ordering: better care never gives a worse attribute, all else equal
// ---------------------------------------------------------------------------

fn monotone(xs: &[f32], up: bool, what: &str) {
    for w in xs.windows(2) {
        let ok = if up {
            w[1] >= w[0] - 1e-6
        } else {
            w[1] <= w[0] + 1e-6
        };
        assert!(ok, "{what} not monotone: {xs:?}");
    }
}

#[test]
fn more_folds_never_weaken_the_loaf() {
    let runs: Vec<BakeRun> = (0..=4)
        .map(|n| {
            bake(
                1,
                60.0,
                22.0,
                BakePlan {
                    folds: n,
                    ..BakePlan::default()
                },
            )
        })
        .collect();
    let gluten: Vec<f32> = runs
        .iter()
        .map(|r| r.bake.dough.as_ref().unwrap().gluten() as f32)
        .collect();
    monotone(&gluten, true, "gluten");
    let ear: Vec<f32> = runs.iter().map(|r| loaf(r).attrs.ear).collect();
    monotone(&ear, true, "ear");
    let spring: Vec<f32> = runs.iter().map(|r| loaf(r).attrs.spring).collect();
    monotone(&spring, true, "spring");
}

#[test]
fn better_scoring_and_shaping_never_hurt() {
    let ears: Vec<f32> = [0.1, 0.4, 0.7, 1.0]
        .iter()
        .map(|&s| {
            loaf(&bake(
                2,
                60.0,
                22.0,
                BakePlan {
                    scoring_skill: s,
                    ..BakePlan::default()
                },
            ))
            .attrs
            .ear
        })
        .collect();
    monotone(&ears, true, "ear by scoring skill");
    let open: Vec<f32> = [0.1, 0.4, 0.7, 1.0]
        .iter()
        .map(|&s| {
            loaf(&bake(
                2,
                60.0,
                22.0,
                BakePlan {
                    shaping_skill: s,
                    ..BakePlan::default()
                },
            ))
            .attrs
            .crumb_open
        })
        .collect();
    monotone(&open, true, "crumb by shaping skill");
}

#[test]
fn an_older_well_kept_starter_never_tastes_simpler() {
    let depth: Vec<f32> = [7.0, 14.0, 28.0, 60.0, 120.0]
        .iter()
        .map(|&d| loaf(&bake(3, d, 22.0, BakePlan::default())).attrs.depth)
        .collect();
    monotone(&depth, true, "depth by age");
}

#[test]
fn waiting_longer_to_slice_never_makes_it_gummier() {
    let gummy: Vec<f32> = [5.0, 20.0, 45.0, 90.0, 150.0]
        .iter()
        .map(|&m| {
            loaf(&bake(
                1,
                60.0,
                22.0,
                BakePlan {
                    cool_min: m,
                    ..BakePlan::default()
                },
            ))
            .attrs
            .gummy
        })
        .collect();
    monotone(&gummy, false, "gummy by cooling time");
}

#[test]
fn longer_with_the_lid_off_is_always_darker() {
    let crust: Vec<f32> = [5.0, 15.0, 22.0, 30.0, 45.0, 70.0]
        .iter()
        .map(|&m| {
            loaf(&bake(
                1,
                60.0,
                22.0,
                BakePlan {
                    lid_off_min: Some(m),
                    ..BakePlan::default()
                },
            ))
            .attrs
            .crust_colour
        })
        .collect();
    monotone(&crust, true, "crust by minutes lid off");
}

#[test]
fn neglect_never_beats_care() {
    // Same seed, same clock-driven bake: the longer the starter went unfed, the
    // weaker the loaf.
    let env = Env::fixed(22.0);
    let plan = BakePlan {
        levain: When::After { hours: 7.0 },
        bulk: When::After { hours: 9.0 },
        proof: ProofPlan::Counter {
            when: When::After { hours: 2.0 },
        },
        ..BakePlan::default()
    };
    let spring: Vec<f32> = [6.0, 3.0, 1.5, 0.0]
        .iter()
        .map(|&idle| {
            let s = if idle > 0.0 {
                neglected(5, born(), 30.0, idle)
            } else {
                well_kept(5, born(), 30.0)
            };
            let (_, l) = levain_at_peak(&s, &env, 25.0);
            loaf(&run_bake(&l, &Recipe::country_loaf(), &env, &plan, None))
                .attrs
                .spring
        })
        .collect();
    monotone(&spring, true, "spring by care");
}

// ---------------------------------------------------------------------------
// Composition, determinism, ranges
// ---------------------------------------------------------------------------

/// Advances a bake through levain, bulk and proof, both in one call and in
/// random pieces, and compares.
#[test]
fn bake_advance_composes_exactly() {
    let env = Env::fixed(23.0);
    let l = levain(4, 30.0, &env);
    let start = bake_start(&l, &Recipe::country_loaf(), l.at);
    let mut rng = fastrand::Rng::with_seed(11);
    // Through the levain jar.
    let end = start.as_of + SignedDuration::from_mins(397);
    let whole = bake_advance(&start, end, &env);
    let mut parts = start.clone();
    for _ in 0..6 {
        let t = parts.as_of + SignedDuration::from_mins(rng.i64(1..70));
        parts = bake_advance(&parts, t.min(end), &env);
    }
    parts = bake_advance(&parts, end, &env);
    assert_eq!(whole, parts);
    // Through the dough.
    let (b, _) = bake_apply(&whole, end, BakeAction::AddLevain, &env);
    let (b, _) = bake_apply(
        &b,
        end + SignedDuration::from_mins(30),
        BakeAction::Fold,
        &env,
    );
    let end2 = b.as_of + SignedDuration::from_mins(60 * 30 + 7);
    let whole = bake_advance(&b, end2, &env);
    let mut parts = b.clone();
    while parts.as_of < end2 {
        let t = parts.as_of + SignedDuration::from_mins(rng.i64(1..200));
        parts = bake_advance(&parts, t.min(end2), &env);
    }
    assert_eq!(whole, parts);
    // The clock going backwards changes nothing.
    assert_eq!(bake_advance(&whole, b.as_of, &env), whole);
}

#[test]
fn same_inputs_give_identical_bakes() {
    let a = bake(7, 30.0, 21.5, BakePlan::overnight(13.0));
    let b = bake(7, 30.0, 21.5, BakePlan::overnight(13.0));
    assert_eq!(a, b);
    let json = serde_json::to_string(&a.bake).unwrap();
    let back: Bake = serde_json::from_str(&json).unwrap();
    assert_eq!(back, a.bake);
    // A saved bake picks up exactly where it left off.
    let mid = bake(7, 30.0, 21.5, BakePlan::overnight(13.0)).bake;
    assert_eq!(
        serde_json::from_str::<Bake>(&serde_json::to_string(&mid).unwrap()).unwrap(),
        mid
    );
    // Different starters give different loaves.
    let c = bake(8, 30.0, 21.5, BakePlan::overnight(13.0));
    assert_ne!(loaf(&a).seed, loaf(&c).seed);
}

#[test]
fn snapshots_saved_before_the_bake_still_load_and_bake() {
    let old = r#"{"at":"2026-02-01T08:00:00Z","grams":100.0,"vigour":0.6,
        "acid_total":1.2,"acetic_share":0.2,"hours_past_peak":0.0,"rise":2.3,
        "high_water":2.4,"maturity":20.0,
        "flour":{"white":1.0,"wholemeal":0.0,"rye":0.0}}"#;
    let snap: LevainSnapshot = serde_json::from_str(old).unwrap();
    assert!(snap.culture.is_none());
    let recipe = Recipe {
        build: None,
        ..Recipe::country_loaf()
    };
    let env = Env::fixed(22.0);
    let run = run_bake(&snap, &recipe, &env, &BakePlan::default(), None);
    let l = loaf(&run);
    assert!(l.attrs.spring > 0.3, "{:?}", l.attrs);
}

#[test]
fn ranges_hold_over_random_bakes() {
    let mut rng = fastrand::Rng::with_seed(2026);
    let starters: Vec<Starter> = [7.0, 20.0, 60.0]
        .iter()
        .map(|&d| well_kept(rng.u64(1..1000), born(), d))
        .collect();
    for i in 0..40 {
        let temp = 16.0 + 14.0 * rng.f64();
        let env = if rng.bool() {
            Env::fixed(temp)
        } else {
            Env::fixed(temp).with_policy(Policy::Agent)
        };
        let s = &starters[i % starters.len()];
        let (_, l) = levain_at_peak(s, &env, 25.0);
        let maybe = |rng: &mut fastrand::Rng, max: f64| {
            if rng.bool() {
                When::OnTime
            } else {
                When::After {
                    hours: max * rng.f64(),
                }
            }
        };
        let plan = BakePlan {
            levain: maybe(&mut rng, 20.0),
            autolyse_min: 90.0 * rng.f64(),
            folds: rng.u8(0..7),
            fold_every_min: 5.0 + 50.0 * rng.f64(),
            bulk: maybe(&mut rng, 24.0),
            shape: if rng.bool() {
                Shape::Boule
            } else {
                Shape::Batard
            },
            shaping_skill: rng.f64(),
            bench_min: 60.0 * rng.f64(),
            proof: if rng.bool() {
                ProofPlan::Counter {
                    when: maybe(&mut rng, 10.0),
                }
            } else {
                ProofPlan::Retard {
                    hours: 100.0 * rng.f64(),
                }
            },
            score: [
                ScorePattern::SingleSlash,
                ScorePattern::Cross,
                ScorePattern::Wheat,
                ScorePattern::Spiral,
                ScorePattern::Square,
                ScorePattern::None,
            ][rng.usize(0..6)],
            scoring_skill: rng.f64(),
            lid_on_min: 40.0 * rng.f64(),
            lid_off_min: if rng.bool() {
                None
            } else {
                Some(90.0 * rng.f64())
            },
            cool_min: 180.0 * rng.f64(),
        };
        let run = run_bake(
            &l,
            &Recipe::country_loaf(),
            &env,
            &plan,
            Some(SignedDuration::from_mins(45)),
        );
        let ctx = format!("bake {i} at {temp:.1} C, {plan:?}");
        for r in &run.rows {
            let b = &run.bake;
            let _ = b;
            assert!(
                r.rise.is_finite() && (1.0..=3.0).contains(&r.rise),
                "{ctx}: rise {}",
                r.rise
            );
            assert!(!r.glance.is_empty(), "{ctx}");
        }
        let l = loaf(&run);
        let a = &l.attrs;
        for (name, v) in [
            ("spring", a.spring),
            ("ear", a.ear),
            ("crumb_open", a.crumb_open),
            ("crumb_irregularity", a.crumb_irregularity),
            ("crust_colour", a.crust_colour),
            ("blisters", a.blisters),
            ("sour", a.sour),
            ("acetic", a.acetic),
            ("depth", a.depth),
            ("gummy", a.gummy),
            ("blowout", a.blowout),
        ] {
            assert!(
                v.is_finite() && (0.0..=1.0).contains(&v),
                "{ctx}: {name} = {v}"
            );
        }
        assert!((-1.0..=1.0).contains(&a.proof), "{ctx}: proof {}", a.proof);
        let f = l.flour_white + l.flour_wholemeal + l.flour_rye;
        assert!((f - 1.0).abs() < 1e-4, "{ctx}: flour");
        assert!(!l.causes.is_empty(), "{ctx}: no causes");
        assert!(!l.tasting_note.is_empty(), "{ctx}");
        let d = run.bake.dough.as_ref().unwrap();
        for (name, v) in [
            ("yeast", d.yeast),
            ("lab", d.lab),
            ("food", d.food),
            ("strength", d.strength),
            ("breakdown", d.breakdown),
        ] {
            assert!(
                v.is_finite() && (0.0..=1.0).contains(&v),
                "{ctx}: dough {name} = {v}"
            );
        }
        assert!((3.4..=6.0).contains(&d.ph()), "{ctx}: pH {}", d.ph());
    }
}

#[test]
fn observation_ranges_hold_through_a_bake() {
    let env = Env::fixed(22.0);
    let l = levain(1, 60.0, &env);
    let mut b = bake_start(&l, &Recipe::country_loaf(), l.at);
    let mut t = b.as_of;
    let steps = [
        (8.0, BakeAction::Mix),
        (0.7, BakeAction::AddLevain),
        (0.5, BakeAction::Fold),
        (0.5, BakeAction::Fold),
        (8.0, BakeAction::shape(Shape::Boule)),
        (
            0.4,
            BakeAction::Proof {
                place: Place::Fridge,
            },
        ),
        (14.0, BakeAction::score(ScorePattern::Cross)),
        (0.05, BakeAction::Oven),
        (0.33, BakeAction::LidOff),
        (0.4, BakeAction::TakeOut),
        (1.5, BakeAction::Slice),
    ];
    for (h, action) in steps {
        let end = t + SignedDuration::from_secs_f64(h * 3600.0);
        while t < end {
            t = (t + SignedDuration::from_mins(20)).min(end);
            b = bake_advance(&b, t, &env);
            let o = bake_observe(&b, &env);
            for (name, v) in [
                ("activity", o.activity),
                ("gluten", o.gluten),
                ("crust", o.crust_colour),
                ("spring", o.spring_progress),
                ("steam", o.steam),
            ] {
                assert!(
                    v.is_finite() && (0.0..=1.0).contains(&v),
                    "{name} = {v} at {:?}",
                    o.stage
                );
            }
            assert!((-1.0..=1.0).contains(&o.dome));
            assert!(o.rise >= 1.0 && o.rise <= 3.0);
            assert!(!bake_describe(&b, &env).is_empty());
        }
        let (next, outcome) = bake_apply(&b, t, action, &env);
        assert!(
            !matches!(outcome, BakeOutcome::Refused { .. }),
            "{action:?} refused: {outcome:?}"
        );
        b = next;
    }
    assert_eq!(b.stage, BakeStage::Sliced);
    assert!(b.loaf.is_some());
    assert_eq!(b.events.len(), 11);
}

#[test]
fn steps_out_of_order_are_refused_and_change_nothing() {
    let env = Env::fixed(22.0);
    let l = levain(1, 30.0, &env);
    let b = bake_start(&l, &Recipe::country_loaf(), l.at);
    for action in [
        BakeAction::Fold,
        BakeAction::shape(Shape::Boule),
        BakeAction::Oven,
        BakeAction::LidOff,
        BakeAction::Slice,
    ] {
        let (after, outcome) = bake_apply(&b, b.as_of, action, &env);
        assert!(matches!(outcome, BakeOutcome::Refused { .. }), "{action:?}");
        assert_eq!(after, b);
    }
    let (gone, _) = bake_apply(&b, b.as_of, BakeAction::Abandon, &env);
    assert_eq!(gone.stage, BakeStage::Lost);
    let (_, outcome) = bake_apply(&gone, gone.as_of, BakeAction::Mix, &env);
    assert_eq!(
        outcome,
        BakeOutcome::Refused {
            reason: BakeRefusal::Finished
        }
    );
}

#[test]
fn describe_reads_like_a_baker() {
    let env = Env::fixed(22.0);
    let l = levain(1, 60.0, &env);
    let b = bake_start(&l, &Recipe::country_loaf(), l.at);
    let text = bake_describe(&b, &env);
    assert!(text.starts_with("Levain"), "{text}");
    let at = b.as_of + SignedDuration::from_hours(8);
    let (b, _) = bake_apply(&b, at, BakeAction::AddLevain, &env);
    let b = bake_advance(&b, at + SignedDuration::from_mins(20), &env);
    let text = bake_describe(&b, &env);
    assert!(text.starts_with("Bulk fermentation"), "{text}");
    assert!(text.contains("stretch and fold"), "{text}");
    assert!(text.contains("% rise"), "{text}");
}

#[test]
fn recipe_text_gives_grams_and_a_timeline() {
    let text = recipe_text(&Recipe::country_loaf(), 22.0);
    for needle in [
        "500 g  flour",
        "375 g  water",
        "100 g  ripe levain",
        "10 g  salt",
        "75.0 %",
        "20.0 %",
        "Bulk done",
        "Lid off",
        "fridge",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in\n{text}");
    }
    let r = Recipe::country_loaf();
    assert_eq!(r.hydration_pct(), 75.0);
    assert_eq!(r.levain_pct(), 20.0);
    assert_eq!(r.salt_pct(), 2.0);
    assert!((r.total_hydration_pct(1.0) - 77.27).abs() < 0.01);
}
