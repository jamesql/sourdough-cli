//! Prints the calibration scenarios (01-simulation §8) as distributions across
//! seeds, for tuning constants. The pass/fail contract is tests/calibration.rs.
//!
//! cargo run -p sourdough-sim --example calibrate --release -- [option]
//!
//!   --seeds N            seeds per scenario (default 30)
//!   --trace TEMP SEED [H]  per-cycle hidden state of one new starter (H: feed interval)
//!   --neglect            daily hidden state of a mature starter left unfed at 22 C
//!   --revive             daily feeds after six days of neglect (spec C6)
//!   --describe           the prose describer across phases

use jiff::{SignedDuration, Timestamp};
use sourdough_sim::scenario::{Schedule, at_hours, mature, run_schedule, summarise_creation};
use sourdough_sim::*;

fn born() -> Timestamp {
    "2026-01-05T08:00:00Z".parse().unwrap()
}

fn stats(mut v: Vec<f64>) -> String {
    if v.is_empty() {
        return "none".into();
    }
    v.sort_by(f64::total_cmp);
    let med = v[v.len() / 2];
    format!(
        "min {:5.2}  median {:5.2}  max {:5.2}  (n={})",
        v[0],
        med,
        v[v.len() - 1],
        v.len()
    )
}

fn creation(temp: f64, sched: &Schedule, seeds: u64, label: &str) {
    let env = Env::fixed(temp);
    let mut ready = Vec::new();
    let mut fr = Vec::new();
    let mut fr_t = Vec::new();
    let mut quiet = Vec::new();
    let mut never = 0;
    println!("{label}");
    for seed in 1..=seeds {
        let s = Starter::new(born(), &NewStarter::king_arthur(seed, FlourMix::WHOLEMEAL));
        let (s, cycles) = run_schedule(&s, &env, sched, 21.0 * 24.0);
        let sum = summarise_creation(&s, &cycles);
        match sum.ready_h {
            Some(h) => ready.push(h / 24.0),
            None => never += 1,
        }
        if std::env::var("OUTLIERS").is_ok()
            && (sum.false_rise < 1.8
                || sum.quiet_h < 48.0
                || sum.ready_h.is_some_and(|h| h > 7.8 * 24.0))
        {
            println!(
                "    outlier seed {seed}: {sum:?} traits {:?}",
                s.genome.traits
            );
        }
        fr.push(sum.false_rise);
        if let Some(t) = sum.false_rise_peak_h {
            fr_t.push(t / 24.0);
        }
        quiet.push(sum.quiet_h / 24.0);
    }
    println!("  ready (age days)     {}  never: {never}", stats(ready));
    println!("  false rise height    {}", stats(fr));
    println!("  false rise at (days) {}", stats(fr_t));
    println!("  quiet (days)         {}", stats(quiet));
}

fn trace(temp: f64, sched: &Schedule, seed: u64) {
    let env = Env::fixed(temp);
    let mut s = Starter::new(born(), &NewStarter::king_arthur(seed, FlourMix::WHOLEMEAL));
    println!("trace seed {seed} at {temp} C");
    let mut prev = 0.0;
    for h in sched.feed_hours(21.0 * 24.0) {
        let mid = advance(&s, at_hours(born(), (prev + h) / 2.0), &env);
        s = advance(&s, at_hours(born(), h), &env);
        let st = &s.state;
        let m = &mid.state;
        println!(
            "  {:6.1}h hw {:4.2} dbl {:>4} | mid: Y {:.4} B {:.3} G {:.3} E {:.2} pH {:.2} | end: Y {:.4} B {:.3} G {:.4} E {:.2} pH {:.2} food {:.2}",
            prev,
            st.high_water,
            st.cycle
                .doubled_at
                .map(|t| format!(
                    "{:.1}",
                    (t.as_second() - st.cycle.started_at.as_second()) as f64 / 3600.0
                ))
                .unwrap_or("-".into()),
            m.yeast,
            m.lab,
            m.bloom,
            m.established,
            m.ph(),
            st.yeast,
            st.lab,
            st.bloom,
            st.established,
            st.ph(),
            st.food
        );
        s = apply(&s, s.as_of, sched.action(), &env).0;
        prev = h;
    }
    println!(
        "  ready at {:?}",
        s.state.first_ready_at.map(|t| s.age_days(t))
    );
}

fn first_where(s: &Starter, env: &Env, hours: f64, f: impl Fn(&Starter) -> bool) -> Option<f64> {
    let start = s.as_of;
    let mut cur = s.clone();
    let mut h = 0.0;
    while h < hours {
        h += 1.0 / 6.0;
        cur = advance(&cur, start + SignedDuration::from_secs_f64(h * 3600.0), env);
        if f(&cur) {
            return Some(h);
        }
    }
    None
}

fn mature_checks(seeds: u64) {
    let env = Env::fixed(22.0);
    let mut peak = Vec::new();
    let mut hooch = Vec::new();
    let mut slug = Vec::new();
    let mut sour = Vec::new();
    let mut spoil = Vec::new();
    let mut dead = Vec::new();
    let mut hw = Vec::new();
    let mut ph_peak = Vec::new();
    let mut ph_fed = Vec::new();
    for seed in 1..=seeds {
        let m = mature(seed, born());
        let (s, _) = apply(
            &m,
            m.as_of,
            Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
            &env,
        );
        ph_fed.push(s.state.ph());
        let f = forecast(&s, &env);
        let h =
            |t: Option<Timestamp>| t.map(|t| (t.as_second() - s.as_of.as_second()) as f64 / 3600.0);
        if let Some(p) = h(f.peak_at) {
            peak.push(p);
            let at = advance(&s, f.peak_at.unwrap(), &env);
            ph_peak.push(at.state.ph());
        }
        hw.push(f.peak_rise.unwrap_or(0.0) as f64);
        if let Some(p) = h(f.hooch_at) {
            hooch.push(p);
        }
        if let Some(p) = h(f.sluggish_at) {
            slug.push(p / 24.0);
        }
        if let Some(p) = first_where(&s, &env, 30.0 * 24.0, |x| phase(x, &env) == Phase::Sour) {
            sour.push(p / 24.0);
        }
        if let Some(p) = h(f.spoiling_at) {
            spoil.push(p / 24.0);
        }
        if let Some(p) = h(f.dies_at) {
            dead.push(p / 24.0);
        }
    }
    println!("C4 mature, fed, left on the counter at 22 C");
    println!("  peak (h)          {}", stats(peak));
    println!("  peak rise         {}", stats(hw));
    println!("  pH fed / peak     {} / {}", stats(ph_fed), stats(ph_peak));
    println!("  hooch (h)         {}", stats(hooch));
    println!("  sluggish (days)   {}", stats(slug));
    println!("  sour (days)       {}", stats(sour));
    println!("  spoiling (days)   {}", stats(spoil));
    println!("  dead (days)       {}", stats(dead));
}

fn fridge_checks(seeds: u64) {
    let env = Env::fixed(22.0);
    let mut hungry = Vec::new();
    let mut hooch = Vec::new();
    let mut slug = Vec::new();
    let mut spoil = Vec::new();
    let mut dead = Vec::new();
    for seed in 1..=seeds {
        let m = mature(seed, born());
        let (s, _) = apply(
            &m,
            m.as_of,
            Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
            &env,
        );
        let (s, _) = apply(&s, s.as_of, Action::Move { to: Place::Fridge }, &env);
        let f = forecast(&s, &env);
        let d = |t: Option<Timestamp>| {
            t.map(|t| (t.as_second() - s.as_of.as_second()) as f64 / 86400.0)
        };
        hungry.extend(d(f.hungry_at));
        hooch.extend(d(f.hooch_at));
        slug.extend(d(f.sluggish_at));
        spoil.extend(d(f.spoiling_at));
        dead.extend(d(f.dies_at));
    }
    println!("C5 mature, fed, then fridge (days)");
    println!("  hungry   {}", stats(hungry));
    println!("  hooch    {}", stats(hooch));
    println!("  sluggish {}", stats(slug));
    println!("  spoiling {}", stats(spoil));
    println!("  dead     {}", stats(dead));
}

fn peak_time(s: &Starter, env: &Env, ratio: f64) -> (f64, f64, f64) {
    let (s, _) = apply(
        s,
        s.as_of,
        Action::feed_ratio(20.0, ratio, FlourMix::WHITE),
        env,
    );
    let start = s.as_of;
    let mut cur = s;
    let mut series = Vec::new();
    for i in 1..(30 * 6) {
        cur = advance(&cur, start + SignedDuration::from_mins(10 * i), env);
        series.push(((10 * i) as f64 / 60.0, cur.state.rise));
    }
    let best = series
        .iter()
        .copied()
        .fold((0.0, 1.0), |b, x| if x.1 > b.1 { x } else { b });
    // Hours within 0.1 of the peak height.
    let hold = series.iter().filter(|x| x.1 >= best.1 - 0.1).count() as f64 / 6.0;
    (best.0, best.1, hold)
}

fn neglect_trace() {
    let env = Env::fixed(22.0);
    let m = mature(1, born());
    let (s, _) = apply(
        &m,
        m.as_of,
        Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
        &env,
    );
    println!("neglect trace (mature seed 1, 22 C)");
    for d in 0..=20 {
        let x = advance(&s, s.as_of + SignedDuration::from_hours(24 * d), &env);
        let st = &x.state;
        println!(
            "  day {d:2}  food {:.3} yeast {:.3} lab {:.3} est {:.2} pH {:.2} stress {:6.1} hooch {:.2} spoil {:.4}  {:?}",
            st.food,
            st.yeast,
            st.lab,
            st.established,
            st.ph(),
            st.acid_stress,
            st.hooch,
            st.spoilage,
            phase(&x, &env)
        );
    }
}

fn revive_trace() {
    let env = Env::fixed(22.0);
    for seed in 1..=5 {
        let m = mature(seed, born());
        let (s, _) = apply(
            &m,
            m.as_of,
            Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
            &env,
        );
        let mut s = advance(&s, s.as_of + SignedDuration::from_hours(144), &env);
        print!("seed {seed}: Y at day 6 {:.3} |", s.state.yeast);
        for _ in 0..6 {
            let (fed, _) = apply(
                &s,
                s.as_of,
                Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
                &env,
            );
            let start = fed.as_of;
            let y0 = fed.state.yeast;
            s = advance(&fed, start + SignedDuration::from_hours(24), &env);
            let d = s
                .state
                .cycle
                .doubled_at
                .map(|t| (t.as_second() - start.as_second()) as f64 / 3600.0);
            print!(
                " Y {y0:.3} hw {:.2} dbl {:?} |",
                s.state.high_water,
                d.map(|x| (x * 10.0).round() / 10.0)
            );
        }
        println!();
    }
}

fn describe_tour() {
    let env = Env::fixed(22.0);
    let show = |label: &str, s: &Starter| {
        let f = forecast(s, &env);
        let o = observe(s, &env);
        let ctx = DescribeContext {
            name: "Clint Yeastwood",
            age_days: s.age_days(s.as_of),
            keeper: Some("sam"),
            now: s.as_of,
            fed_at: s.state.fed_at,
            forecast: Some(&f),
            utc_offset: Some(jiff::tz::Offset::constant(0)),
        };
        println!(
            "--- {label} [{:?}/{:?}]
{}
",
            o.phase,
            o.mood,
            describe(&o, &ctx)
        );
    };
    let s = Starter::new(born(), &NewStarter::king_arthur(1, FlourMix::WHOLEMEAL));
    show(
        "newborn",
        &advance(&s, born() + SignedDuration::from_hours(5), &env),
    );
    let (c, _) = run_schedule(&s, &env, &Schedule::standard(FlourMix::WHOLEMEAL), 54.0);
    show("false rise", &c);
    let (c, _) = run_schedule(&s, &env, &Schedule::standard(FlourMix::WHOLEMEAL), 90.0);
    show("quiet", &c);
    let m = mature(1, born());
    let (fed, _) = apply(
        &m,
        m.as_of,
        Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
        &env,
    );
    show(
        "just fed",
        &advance(&fed, fed.as_of + SignedDuration::from_mins(20), &env),
    );
    for h in [
        6.5,
        9.0,
        20.0,
        40.0,
        24.0 * 4.0,
        24.0 * 8.0,
        24.0 * 11.5,
        24.0 * 16.0,
    ] {
        show(
            &format!("+{h} h"),
            &advance(
                &fed,
                fed.as_of + SignedDuration::from_secs_f64(h * 3600.0),
                &env,
            ),
        );
    }
    let (fr, _) = apply(&fed, fed.as_of, Action::Move { to: Place::Fridge }, &env);
    show(
        "fridge +20 d",
        &advance(&fr, fr.as_of + SignedDuration::from_hours(20 * 24), &env),
    );
}

fn main() {
    if std::env::args().any(|a| a == "--describe") {
        describe_tour();
        return;
    }
    if std::env::args().any(|a| a == "--revive") {
        revive_trace();
        return;
    }
    let args0: Vec<String> = std::env::args().collect();
    if let Some(i) = args0.iter().position(|a| a == "--trace") {
        let temp: f64 = args0[i + 1].parse().unwrap();
        let seed: u64 = args0[i + 2].parse().unwrap();
        let every = args0
            .get(i + 3)
            .and_then(|x| x.parse().ok())
            .unwrap_or(12.0);
        let sched = if every == 12.0 {
            Schedule::standard(FlourMix::WHOLEMEAL)
        } else {
            Schedule::every(every, FlourMix::WHOLEMEAL)
        };
        trace(temp, &sched, seed);
        return;
    }
    if std::env::args().any(|a| a == "--neglect") {
        neglect_trace();
        return;
    }
    let args: Vec<String> = std::env::args().collect();
    let seeds = args
        .iter()
        .position(|a| a == "--seeds")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(30u64);
    let wm = FlourMix::WHOLEMEAL;
    trace(21.0, &Schedule::standard(wm), 1);
    creation(
        21.0,
        &Schedule::standard(wm),
        seeds,
        "C1 wholemeal 21 C standard",
    );
    creation(
        21.0,
        &Schedule::every(24.0, wm),
        seeds,
        "C2 wholemeal 21 C daily",
    );
    creation(
        17.0,
        &Schedule::standard(wm),
        seeds,
        "C3 wholemeal 17 C standard",
    );
    creation(
        26.0,
        &Schedule::standard(wm),
        seeds,
        "C3b wholemeal 26 C standard",
    );
    creation(
        21.0,
        &Schedule::standard(FlourMix::WHITE),
        seeds,
        "white 21 C standard (no target)",
    );
    mature_checks(seeds.min(20));
    fridge_checks(seeds.min(10));
    let m = mature(1, born());
    for t in [18.0, 22.0, 27.0] {
        let (p, r, hold) = peak_time(&m, &Env::fixed(t), 1.0);
        println!("C7 1:1:1 at {t} C: peak {p:.1} h at {r:.2}x, holds {hold:.1} h");
    }
    let (p, r, hold) = peak_time(&m, &Env::fixed(22.0), 5.0);
    println!("C8 1:5:5 at 22 C: peak {p:.1} h at {r:.2}x, holds {hold:.1} h");
}
