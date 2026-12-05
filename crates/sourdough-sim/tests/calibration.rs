//! Calibration scenarios C1–C10 (docs/architecture/01-simulation.md §8).
//!
//! Day numbering follows the project's convention: "day N" is the starter's age
//! in whole days, so day 0 is the day it is mixed (`starter new` reports day 0).
//! "Readiness between day 5 and day 8" therefore means 5.0 <= age < 9.0 days.
//! For elapsed-time scenarios (C4, C5) "day N" is N whole days after the feed.

use jiff::{SignedDuration, Timestamp};
use sourdough_sim::scenario::{
    CreationSummary, Schedule, mature, run_schedule, summarise_creation,
};
use sourdough_sim::*;

const SEEDS: u64 = 50;

fn born() -> Timestamp {
    "2026-01-05T08:00:00Z".parse().unwrap()
}

fn hours(h: f64) -> SignedDuration {
    SignedDuration::from_secs_f64(h * 3600.0)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn creation(temp: f64, schedule: &Schedule) -> Vec<(u64, CreationSummary)> {
    let env = Env::fixed(temp);
    (1..=SEEDS)
        .map(|seed| {
            let s = Starter::new(born(), &NewStarter::king_arthur(seed, FlourMix::WHOLEMEAL));
            let (s, cycles) = run_schedule(&s, &env, schedule, 24.0 * 24.0);
            (seed, summarise_creation(&s, &cycles))
        })
        .collect()
}

fn ready_days(runs: &[(u64, CreationSummary)]) -> Vec<f64> {
    runs.iter()
        .map(|(seed, c)| {
            c.ready_h
                .unwrap_or_else(|| panic!("seed {seed} never became ready in 24 days"))
                / 24.0
        })
        .collect()
}

/// C1: new wholemeal starter at 21 °C on the standard schedule.
#[test]
fn c1_standard_schedule() {
    let runs = creation(21.0, &Schedule::standard(FlourMix::WHOLEMEAL));
    for (seed, c) in &runs {
        assert!(
            c.false_rise >= 1.8,
            "seed {seed}: false rise only {:.2}x",
            c.false_rise
        );
        // The false rise peaks on day 2–3. If a feed cuts it off before it turns, it
        // peaked at that feed; either way it is the highest cycle of the first 72 h.
        let at = c.false_rise_peak_h.unwrap_or(72.0) / 24.0;
        assert!(
            (2.0..4.0).contains(&at),
            "seed {seed}: false rise peaked at age {at:.2} d"
        );
        assert!(
            c.quiet_h >= 48.0,
            "seed {seed}: quiet stretch only {:.0} h",
            c.quiet_h
        );
        let r = c.ready_h.unwrap() / 24.0;
        assert!(
            (5.0..9.0).contains(&r),
            "seed {seed}: ready at age {r:.2} d"
        );
    }
    let m = median(ready_days(&runs));
    assert!((6.0..8.0).contains(&m), "median readiness at age {m:.2} d");
}

/// C2: the same, fed once every 24 h throughout.
#[test]
fn c2_daily_feeding_is_slower() {
    let c1 = creation(21.0, &Schedule::standard(FlourMix::WHOLEMEAL));
    let c2 = creation(21.0, &Schedule::every(24.0, FlourMix::WHOLEMEAL));
    for ((seed, a), (_, b)) in c1.iter().zip(&c2) {
        assert!(
            b.ready_h.unwrap() > a.ready_h.unwrap(),
            "seed {seed}: daily feeding was not slower"
        );
    }
    let m = median(ready_days(&c2));
    assert!((8.0..12.0).contains(&m), "median readiness at age {m:.2} d");
}

/// C3: the same as C1 at 17 °C.
#[test]
fn c3_cold_kitchen() {
    let runs = creation(17.0, &Schedule::standard(FlourMix::WHOLEMEAL));
    let days = ready_days(&runs);
    let m = median(days.clone());
    assert!(
        m >= 10.0,
        "median readiness at age {m:.2} d, should be later than day 9"
    );
    assert!(
        days.iter().any(|d| *d >= 15.0),
        "no seed took beyond day 14"
    );
}

/// C3b: the same as C1 at 26 °C.
#[test]
fn c3b_warm_kitchen() {
    let runs = creation(26.0, &Schedule::standard(FlourMix::WHOLEMEAL));
    let days = ready_days(&runs);
    for (seed, d) in (1..).zip(&days) {
        assert!(
            *d >= 4.0,
            "seed {seed}: ready at age {d:.2} d, before day 4"
        );
    }
    let m = median(days);
    assert!((5.0..7.0).contains(&m), "median readiness at age {m:.2} d");
}

fn fed_mature(seed: u64, env: &Env) -> Starter {
    let m = mature(seed, born());
    apply(
        &m,
        m.as_of,
        Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
        env,
    )
    .0
}

fn after(s: &Starter, t: Option<Timestamp>) -> Option<f64> {
    t.map(|t| (t.as_second() - s.as_of.as_second()) as f64 / 3600.0)
}

/// C4: mature starter, fed, then left on the counter.
#[test]
fn c4_neglect_on_the_counter() {
    let env = Env::fixed(22.0);
    for seed in 1..=10 {
        let s = fed_mature(seed, &env);
        let f = forecast(&s, &env);
        let peak = after(&s, f.peak_at).expect("no peak");
        assert!(
            (5.0..=8.0).contains(&peak),
            "seed {seed}: peak {peak:.1} h after feeding"
        );
        let hooch = after(&s, f.hooch_at).expect("no hooch");
        assert!(
            hooch <= 36.0,
            "seed {seed}: hooch only visible at {hooch:.1} h"
        );
        let spoil = after(&s, f.spoiling_at).expect("never spoils") / 24.0;
        assert!(
            (10.0..13.0).contains(&spoil),
            "seed {seed}: spoiling begins day {spoil:.2}"
        );
        let dead = after(&s, f.dies_at).expect("never dies") / 24.0;
        assert!(
            (13.0..17.0).contains(&dead),
            "seed {seed}: dies day {dead:.2}"
        );
        // The forecast is what actually happens.
        let at_spoil = advance(&s, f.spoiling_at.unwrap(), &env);
        assert_eq!(phase(&at_spoil, &env), Phase::Spoiling);
        let at_death = advance(&s, f.dies_at.unwrap(), &env);
        assert_eq!(phase(&at_death, &env), Phase::Dead);
        let before = advance(&s, f.dies_at.unwrap() - SignedDuration::from_mins(10), &env);
        assert_ne!(phase(&before, &env), Phase::Dead);
    }
}

/// Feeds daily on the counter from `s`; returns the 1-based index of the first
/// feed whose cycle doubled within 8 h, if any within `max_feeds`.
fn feeds_to_double(s: &Starter, env: &Env, max_feeds: u32) -> Option<u32> {
    let mut s = s.clone();
    for i in 1..=max_feeds {
        let (fed, _) = apply(
            &s,
            s.as_of,
            Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
            env,
        );
        let start = fed.as_of;
        s = advance(&fed, start + hours(8.0), env);
        if s.state.cycle.doubled_at.is_some() && !s.state.cycle.bloom_driven {
            return Some(i);
        }
        s = advance(&s, start + hours(24.0), env);
    }
    None
}

/// C5: mature starter, fed, then left in the fridge.
#[test]
fn c5_neglect_in_the_fridge() {
    let env = Env::fixed(22.0);
    for seed in 1..=5 {
        let s = fed_mature(seed, &env);
        let (s, _) = apply(&s, s.as_of, Action::Move { to: Place::Fridge }, &env);
        let day60 = advance(&s, s.as_of + hours(60.0 * 24.0), &env);
        assert!(!day60.state.is_dead(), "seed {seed}: dead at 60 days");
        assert!(
            day60.state.spoilage < model::SPOIL_VISIBLE,
            "seed {seed}: spoiling at 60 days"
        );
        let (out, _) = apply(
            &day60,
            day60.as_of,
            Action::Move { to: Place::Counter },
            &env,
        );
        let n = feeds_to_double(&out, &env, 10);
        assert!(
            n.is_some(),
            "seed {seed}: not revived by 10 daily feeds after 60 days in the fridge"
        );
        let f = forecast(&s, &env);
        if let Some(d) = after(&s, f.dies_at) {
            assert!(
                d / 24.0 >= 180.0,
                "seed {seed}: dies after only {:.0} days in the fridge",
                d / 24.0
            );
        }
    }
}

/// C6: mature starter neglected six days on the counter, then fed daily.
#[test]
fn c6_revival_after_six_days() {
    let env = Env::fixed(22.0);
    for seed in 1..=10 {
        let s = fed_mature(seed, &env);
        let s = advance(&s, s.as_of + hours(6.0 * 24.0), &env);
        let n = feeds_to_double(&s, &env, 10);
        assert!(
            matches!(n, Some(3..=4)),
            "seed {seed}: doubled within 8 h again after {n:?} feeds"
        );
    }
}

fn time_to_peak(s: &Starter, env: &Env, keep: f64, ratio: f64) -> (f64, f64, f64) {
    let (s, _) = apply(
        s,
        s.as_of,
        Action::feed_ratio(keep, ratio, FlourMix::WHITE),
        env,
    );
    let start = s.as_of;
    let mut cur = s;
    let mut series = Vec::new();
    for i in 1..=(30 * 6) {
        cur = advance(&cur, start + SignedDuration::from_mins(10 * i), env);
        series.push(((10 * i) as f64 / 60.0, cur.state.rise));
    }
    let (t, top) = series
        .iter()
        .copied()
        .fold((0.0, 1.0), |b, x| if x.1 > b.1 { x } else { b });
    let hold = series.iter().filter(|x| x.1 >= top - 0.1).count() as f64 / 6.0;
    (t, top, hold)
}

/// C7: time to peak at 27 °C vs 22 °C vs 18 °C.
#[test]
fn c7_temperature_sets_the_pace() {
    for seed in 1..=5 {
        let m = mature(seed, born());
        let (t22, _, _) = time_to_peak(&m, &Env::fixed(22.0), 50.0, 1.0);
        let (t27, _, _) = time_to_peak(&m, &Env::fixed(27.0), 50.0, 1.0);
        let (t18, _, _) = time_to_peak(&m, &Env::fixed(18.0), 50.0, 1.0);
        let warm = t27 / t22;
        let cold = t18 / t22;
        assert!(
            (0.5..=0.7).contains(&warm),
            "seed {seed}: 27 °C peak at {warm:.2} of 22 °C (want about 0.6)"
        );
        assert!(
            (1.35..=1.65).contains(&cold),
            "seed {seed}: 18 °C peak at {cold:.2} of 22 °C (want about 1.5)"
        );
    }
}

/// C8: a 1:5:5 feed against 1:1:1.
#[test]
fn c8_bigger_feed_peaks_later_and_holds() {
    let env = Env::fixed(22.0);
    for seed in 1..=5 {
        let m = mature(seed, born());
        let (t1, _, hold1) = time_to_peak(&m, &env, 20.0, 1.0);
        let (t5, _, hold5) = time_to_peak(&m, &env, 20.0, 5.0);
        assert!(
            (10.0..=14.0).contains(&t5),
            "seed {seed}: 1:5:5 peaked at {t5:.1} h"
        );
        assert!(t5 > t1, "seed {seed}: 1:5:5 not later than 1:1:1");
        assert!(
            hold5 > hold1,
            "seed {seed}: 1:5:5 held {hold5:.1} h vs 1:1:1 {hold1:.1} h"
        );
    }
}

/// C9: `advance(a→c)` equals `advance(a→b)` then `advance(b→c)`, bit for bit.
#[test]
fn c9_advance_composes_exactly() {
    let env = Env::fixed(22.0);
    let s = fed_mature(3, &env);
    let a = s.as_of;
    let c = a + hours(20.0 * 24.0);
    let whole = advance(&s, c, &env);
    for split_min in [1, 7, 10, 59, 61, 600, 1441, 4000, 10_007, 28_799] {
        let b = a + SignedDuration::from_mins(split_min);
        let parts = advance(&advance(&s, b, &env), c, &env);
        assert_eq!(whole, parts, "split at +{split_min} min");
    }
}

/// C10: agent policy, no care for five days.
#[test]
fn c10_agent_starter_goes_in_the_fridge() {
    let env = Env::fixed(22.0).with_policy(Policy::Agent);
    for seed in 1..=5 {
        let s = fed_mature(seed, &env);
        let before = advance(&s, s.as_of + hours(35.8), &env);
        assert_eq!(before.state.storage, Storage::Counter, "seed {seed}");
        let after_36 = advance(
            &s,
            s.as_of + hours(36.0) + SignedDuration::from_mins(10),
            &env,
        );
        assert_eq!(
            after_36.state.storage,
            Storage::Fridge,
            "seed {seed}: not in the fridge just after 36 h"
        );
        let day5 = advance(&s, s.as_of + hours(5.0 * 24.0), &env);
        assert_eq!(day5.state.storage, Storage::Fridge);
        assert!(
            day5.state.spoilage < 0.001,
            "seed {seed}: spoilage {:.4}",
            day5.state.spoilage
        );
        let p = phase(&day5, &env);
        assert!(
            !matches!(
                p,
                Phase::Sluggish | Phase::Sour | Phase::Spoiling | Phase::Dead
            ),
            "seed {seed}: {p:?}"
        );
        let f = forecast(&day5, &env);
        let spoil = after(&day5, f.spoiling_at)
            .map(|h| h / 24.0)
            .unwrap_or(f64::INFINITY);
        assert!(
            spoil > 60.0,
            "seed {seed}: forecast to spoil in {spoil:.0} days"
        );
        // Feeding brings an auto-fridged starter back to the counter.
        let (fed, _) = apply(
            &day5,
            day5.as_of,
            Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
            &env,
        );
        assert_eq!(fed.state.storage, Storage::Counter);
    }
}
