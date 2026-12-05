//! Property-style tests: ranges hold over long random care histories, `advance`
//! composes exactly, and the same inputs always give the same output.

use jiff::{SignedDuration, Timestamp};
use sourdough_sim::*;

fn born() -> Timestamp {
    "2026-03-01T06:30:17Z".parse().unwrap()
}

fn random_env(rng: &mut fastrand::Rng) -> Env {
    let kitchen = if rng.bool() {
        Kitchen::Fixed {
            celsius: 2.0 + 33.0 * rng.f64(),
        }
    } else {
        Kitchen::DayNight {
            day_c: 15.0 + 15.0 * rng.f64(),
            night_c: 8.0 + 14.0 * rng.f64(),
            day_from_utc_min: rng.u16(0..1440),
            night_from_utc_min: rng.u16(0..1440),
        }
    };
    let policy = match rng.u8(0..3) {
        0 => Policy::Agent,
        1 => Policy::Human {
            auto_fridge_hours: Some(12.0 + 60.0 * rng.f64()),
        },
        _ => Policy::Human {
            auto_fridge_hours: None,
        },
    };
    Env {
        kitchen,
        fridge_c: 1.0 + 6.0 * rng.f64(),
        policy,
    }
}

fn random_flour(rng: &mut fastrand::Rng) -> FlourMix {
    match rng.u8(0..4) {
        0 => FlourMix::WHITE,
        1 => FlourMix::WHOLEMEAL,
        2 => FlourMix::RYE,
        _ => FlourMix::blend(rng.f64(), rng.f64(), rng.f64()),
    }
}

fn random_action(rng: &mut fastrand::Rng, s: &Starter) -> Action {
    let mass = s.state.mass_g;
    match rng.u8(0..12) {
        0..=4 => {
            let keep = (mass * (0.05 + 0.9 * rng.f64()))
                .max(1.0)
                .min(mass.max(1.0));
            Action::Feed {
                keep_g: keep,
                flour_g: keep * (0.3 + 9.7 * rng.f64()),
                water_g: keep * (0.2 + 9.8 * rng.f64()),
                flour: random_flour(rng),
            }
        }
        5 => Action::Discard {
            keep_g: mass * rng.f64(),
        },
        6 => Action::Stir,
        7 => Action::PourHooch,
        8 => Action::Move {
            to: if rng.bool() {
                Place::Fridge
            } else {
                Place::Counter
            },
        },
        9 => Action::Sync {
            observed: match rng.u8(0..3) {
                0 => Observed::Rise {
                    times: 1.0 + 2.5 * rng.f64(),
                    hours_after_feed: 12.0 * rng.f64(),
                },
                1 => Observed::NoRise,
                _ => Observed::Hooch,
            },
        },
        10 => Action::TakeLevain {
            grams: mass * rng.f64() * 0.5,
        },
        _ => Action::Dry,
    }
}

fn check_ranges(s: &Starter, env: &Env, context: &str) {
    let st = &s.state;
    let unit = [
        ("yeast", st.yeast),
        ("lab", st.lab),
        ("bloom", st.bloom),
        ("aab", st.aab),
        ("established", st.established),
        ("food", st.food),
        ("hooch", st.hooch),
        ("spoilage", st.spoilage),
        ("cold_lag", st.cold_lag),
        ("wake", st.wake),
    ];
    for (name, v) in unit {
        assert!(
            v.is_finite() && (0.0..=1.0).contains(&v),
            "{context}: {name} = {v}"
        );
    }
    let nonneg = [
        ("lactic", st.lactic),
        ("acetic", st.acetic),
        ("mass_g", st.mass_g),
        ("maturity", st.maturity),
        ("acid_stress", st.acid_stress),
        ("hooch_age_h", st.hooch_age_h),
    ];
    for (name, v) in nonneg {
        assert!(v.is_finite() && v >= 0.0, "{context}: {name} = {v}");
    }
    assert!(
        (0.5..=1.25).contains(&st.hydration),
        "{context}: hydration {}",
        st.hydration
    );
    assert!(
        (1.0..=3.0).contains(&st.rise),
        "{context}: rise {}",
        st.rise
    );
    assert!(
        st.high_water >= st.rise - 1e-12 && st.high_water <= 3.0,
        "{context}: high water {}",
        st.high_water
    );
    assert!(st.rise_rate.is_finite(), "{context}: rise rate");
    assert!(
        (0.5..=2.0).contains(&st.sync_bias),
        "{context}: sync bias {}",
        st.sync_bias
    );
    let ph = st.ph();
    assert!((3.4..=6.0).contains(&ph), "{context}: pH {ph}");
    let f = st.flour;
    assert!(
        (f.white + f.wholemeal + f.rye - 1.0).abs() < 1e-9,
        "{context}: flour fractions"
    );
    assert!(
        st.sim_at <= s.as_of,
        "{context}: state integrated past as_of"
    );
    assert_eq!(
        (st.sim_at.as_second() - st.born_at.as_second()) % 600,
        0,
        "{context}: off the step grid"
    );
    assert!(
        st.care_history.len() <= 30,
        "{context}: care history unbounded"
    );

    let o = observe(s, env);
    for (name, v) in [
        ("fill", o.fill),
        ("feed_level", o.feed_level),
        ("activity", o.activity),
        ("bubble_size", o.bubble_size),
        ("hooch_darkness", o.hooch_darkness),
        ("spoilage", o.spoilage),
    ] {
        assert!(
            v.is_finite() && (0.0..=1.0).contains(&v),
            "{context}: observation {name} = {v}"
        );
    }
    assert!((-1.0..=1.0).contains(&o.dome), "{context}: dome {}", o.dome);
    assert!(
        (0.0..=0.15).contains(&o.hooch_depth),
        "{context}: hooch depth {}",
        o.hooch_depth
    );
    assert!(
        !o.smell.is_empty() && o.smell.len() <= 3,
        "{context}: smell {:?}",
        o.smell
    );
    if st.is_dead() {
        assert_eq!(o.phase, Phase::Dead);
    }
}

/// Runs a random care history; returns every intermediate starter.
fn random_history(seed: u64, days: f64) -> (Env, Vec<Starter>) {
    let mut rng = fastrand::Rng::with_seed(seed);
    let env = random_env(&mut rng);
    let flour = random_flour(&mut rng);
    let mut s = Starter::new(born(), &NewStarter::king_arthur(seed, flour));
    let end = born() + SignedDuration::from_secs_f64(days * 86_400.0);
    let mut out = vec![s.clone()];
    while s.as_of < end {
        // Mostly hours apart, sometimes days, occasionally a long absence.
        let gap_h = match rng.u8(0..10) {
            0 => 0.05 + rng.f64(),
            1..=6 => 2.0 + 22.0 * rng.f64(),
            7 | 8 => 24.0 + 72.0 * rng.f64(),
            _ => 96.0 + 300.0 * rng.f64(),
        };
        let t = s.as_of + SignedDuration::from_secs_f64(gap_h * 3600.0);
        s = advance(&s, t, &env);
        out.push(s.clone());
        let action = random_action(&mut rng, &s);
        let (next, _) = apply(&s, t, action, &env);
        s = next;
        out.push(s.clone());
    }
    (env, out)
}

#[test]
fn ranges_hold_over_long_random_histories() {
    for seed in 1..=24 {
        let (env, history) = random_history(seed, 120.0);
        for (i, s) in history.iter().enumerate() {
            check_ranges(s, &env, &format!("seed {seed} event {i}"));
        }
    }
}

#[test]
fn same_inputs_give_identical_output() {
    for seed in [3, 17, 99] {
        let (_, a) = random_history(seed, 40.0);
        let (_, b) = random_history(seed, 40.0);
        assert_eq!(a, b, "seed {seed}");
        let last = a.last().unwrap();
        let json = serde_json::to_string(last).unwrap();
        let back: Starter = serde_json::from_str(&json).unwrap();
        assert_eq!(
            &back, last,
            "seed {seed}: JSON round trip changed the starter"
        );
    }
}

#[test]
fn advance_composes_exactly_at_random_splits() {
    for seed in 1..=12 {
        let (env, history) = random_history(seed, 30.0);
        let mut rng = fastrand::Rng::with_seed(seed * 7919);
        for s in history.iter().step_by(5) {
            let total_min = rng.i64(1..(20 * 1440));
            let end = s.as_of + SignedDuration::from_mins(total_min);
            let whole = advance(s, end, &env);
            let mut cuts: Vec<i64> = (0..rng.usize(1..5))
                .map(|_| rng.i64(0..=total_min))
                .collect();
            cuts.sort_unstable();
            let mut parts = s.clone();
            for c in cuts {
                parts = advance(&parts, s.as_of + SignedDuration::from_mins(c), &env);
            }
            parts = advance(&parts, end, &env);
            assert_eq!(whole, parts, "seed {seed}");
        }
    }
}

#[test]
fn clock_going_backwards_changes_nothing() {
    let env = Env::fixed(21.0);
    let (_, history) = random_history(5, 10.0);
    for s in history.iter().step_by(3) {
        let earlier = s.as_of - SignedDuration::from_hours(5);
        assert_eq!(&advance(s, earlier, &env), s);
        assert_eq!(&advance(s, s.as_of, &env), s);
    }
}

#[test]
fn feeding_twice_within_twenty_minutes_is_a_no_op() {
    let env = Env::fixed(22.0);
    let s = Starter::new(born(), &NewStarter::king_arthur(1, FlourMix::WHOLEMEAL));
    let s = advance(&s, born() + SignedDuration::from_hours(24), &env);
    let feed = Action::feed_ratio(50.0, 1.0, FlourMix::WHITE);
    let (a, first) = apply(&s, s.as_of, feed.clone(), &env);
    assert!(matches!(first, Outcome::Fed { .. }));
    let retry_at = a.as_of + SignedDuration::from_mins(19);
    let (b, second) = apply(&a, retry_at, feed.clone(), &env);
    assert!(matches!(second, Outcome::AlreadyFed { .. }), "{second:?}");
    assert_eq!(b.state.feeds, a.state.feeds);
    assert_eq!(b.state.mass_g, a.state.mass_g);
    assert_eq!(
        b,
        advance(&a, retry_at, &env),
        "a retried feed must not change anything"
    );
    let (_, third) = apply(&a, a.as_of + SignedDuration::from_mins(21), feed, &env);
    assert!(matches!(third, Outcome::Fed { .. }));
}

#[test]
fn dead_starters_stay_dead() {
    let env = Env::fixed(24.0);
    let s = Starter::new(born(), &NewStarter::king_arthur(2, FlourMix::WHITE));
    let (s, _) = apply(
        &advance(&s, born() + SignedDuration::from_hours(24), &env),
        born() + SignedDuration::from_hours(24),
        Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
        &env,
    );
    let dead = advance(&s, s.as_of + SignedDuration::from_hours(60 * 24), &env);
    assert!(dead.state.is_dead());
    let (after, outcome) = apply(
        &dead,
        dead.as_of,
        Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
        &env,
    );
    assert_eq!(outcome, Outcome::Dead);
    assert!(after.state.is_dead());
    assert_eq!(observe(&after, &env).phase, Phase::Dead);
    assert!(forecast(&after, &env).dies_at.is_none());
}

#[test]
fn drying_is_refused_while_spoiling() {
    let env = Env::fixed(22.0);
    let s = scenario_mature();
    let f = forecast(&s, &env);
    let spoiling = advance(
        &s,
        f.spoiling_at.unwrap() + SignedDuration::from_hours(2),
        &env,
    );
    let (_, outcome) = apply(&spoiling, spoiling.as_of, Action::Dry, &env);
    assert_eq!(
        outcome,
        Outcome::Refused {
            reason: Refusal::Spoiling
        }
    );
    let (_, ok) = apply(&s, s.as_of, Action::Dry, &env);
    assert!(matches!(ok, Outcome::Drying { .. }), "{ok:?}");
}

fn scenario_mature() -> Starter {
    sourdough_sim::scenario::mature(4, born())
}

#[test]
fn forecast_matches_what_happens() {
    let env = Env::fixed(22.0);
    let m = scenario_mature();
    let (s, _) = apply(
        &m,
        m.as_of,
        Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
        &env,
    );
    let f = forecast(&s, &env);
    let peak = f.peak_at.unwrap();
    let at_peak = advance(&s, peak, &env);
    assert_eq!(at_peak.state.peaked_at, Some(peak));
    let hungry = f.hungry_at.unwrap();
    assert!(advance(&s, hungry, &env).state.food < model::STARVE_FOOD);
    assert!(
        advance(&s, hungry - SignedDuration::from_mins(10), &env)
            .state
            .food
            >= model::STARVE_FOOD
    );
    let next = f.next_phase.unwrap();
    assert_eq!(phase(&advance(&s, next.at, &env), &env), next.phase);
}

#[test]
fn describe_reads_like_the_cli_example() {
    let env = Env::fixed(22.0);
    let m = scenario_mature();
    let (s, _) = apply(
        &m,
        m.as_of,
        Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
        &env,
    );
    let f = forecast(&s, &env);
    let near_peak = advance(&s, f.peak_at.unwrap() - SignedDuration::from_mins(20), &env);
    let o = observe(&near_peak, &env);
    let text = describe(
        &o,
        &DescribeContext {
            name: "Clint Yeastwood",
            age_days: near_peak.age_days(near_peak.as_of),
            keeper: Some("sam"),
            now: near_peak.as_of,
            fed_at: near_peak.state.fed_at,
            forecast: Some(&forecast(&near_peak, &env)),
            utc_offset: Some(jiff::tz::Offset::constant(1)),
        },
    );
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 5, "{text}");
    assert!(
        lines[0].starts_with("Clint Yeastwood, day 28, on the counter. Kept by sam."),
        "{text}"
    );
    assert!(lines[1].starts_with("Risen to about"), "{text}");
    assert!(lines[2].starts_with("Smells "), "{text}");
    assert!(
        lines[3].starts_with("Fed 6 h")
            || lines[3].starts_with("Fed 5 h")
            || lines[3].starts_with("Fed 7 h"),
        "{text}"
    );
    assert!(lines[3].contains("Next:"), "{text}");
    assert_eq!(lines[4], "Ready to bake: yes.", "{text}");
}

#[test]
fn flakes_revive_in_three_to_five_days() {
    let env = Env::fixed(22.0);
    for seed in 1..=5 {
        let m = sourdough_sim::scenario::mature(seed, born());
        let (_, outcome) = apply(&m, m.as_of, Action::Dry, &env);
        let Outcome::Drying { flakes } = outcome else {
            panic!("{outcome:?}")
        };
        let woke = flakes.ready_at + SignedDuration::from_hours(24 * 30);
        let s = Starter::from_flakes(&flakes, woke, 50.0, 50.0);
        assert_eq!(s.genome, m.genome);
        let schedule = sourdough_sim::scenario::Schedule::every(24.0, FlourMix::WHITE);
        let (s, _) = sourdough_sim::scenario::run_schedule(&s, &env, &schedule, 14.0 * 24.0);
        let ready = s
            .state
            .first_ready_at
            .map(|t| s.age_days(t))
            .expect("flakes never revived");
        assert!(
            (3.0..6.0).contains(&ready),
            "seed {seed}: revived flakes ready after {ready:.1} days"
        );
    }
}
