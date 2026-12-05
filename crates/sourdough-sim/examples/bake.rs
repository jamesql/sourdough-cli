//! A whole bake on a virtual clock, from levain to slice, in real time.
//!
//! cargo run -p sourdough-sim --example bake -- [options]
//!
//!   --temp C        kitchen temperature, °C (default 22)
//!   --age DAYS      starter age in days (default 60)
//!   --care Q        good | fair | neglected: fed daily; last fed 2 days ago; 6 days ago (default good)
//!   --levain H      hours from building the levain to adding it (default: on time, at its dome)
//!   --bulk H        hours of bulk from adding the levain (default: on time for the temperature)
//!   --proof H       hours of counter proof (default: on time by the poke test)
//!   --retard H      cold retard in the fridge for H hours instead of a counter proof
//!   --folds N       sets of stretch and folds (default 4)
//!   --lid-off MIN   minutes with the lid off (default: on time, deep golden)
//!   --cool MIN      minutes on the rack before slicing (default 90)
//!   --agent         an agent keeps the dough (it moves itself to the fridge after bulk)
//!   --seed N        starter seed (default 1)
//!   --every MIN     minutes between timeline rows (default 30)
//!   --recipe        print the recipe and expected timeline for --temp and stop

use jiff::{SignedDuration, Timestamp};
use sourdough_sim::bake_scenario::{
    BakePlan, ProofPlan, When, levain_at_peak, neglected, run_bake, well_kept,
};
use sourdough_sim::*;

struct Opts {
    temp: f64,
    age: f64,
    idle_days: f64,
    care: String,
    levain: When,
    bulk: When,
    proof: ProofPlan,
    folds: u8,
    lid_off: Option<f64>,
    cool: f64,
    agent: bool,
    seed: u64,
    every: f64,
    recipe: bool,
}

fn parse() -> Result<Opts, String> {
    let mut o = Opts {
        temp: 22.0,
        age: 60.0,
        idle_days: 0.0,
        care: "good".into(),
        levain: When::OnTime,
        bulk: When::OnTime,
        proof: ProofPlan::Counter { when: When::OnTime },
        folds: 4,
        lid_off: None,
        cool: 90.0,
        agent: false,
        seed: 1,
        every: 30.0,
        recipe: false,
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    let num = |i: usize| -> Result<f64, String> {
        args.get(i + 1)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| format!("{} needs a number", args[i]))
    };
    while i < args.len() {
        match args[i].as_str() {
            "--temp" => o.temp = num(i)?,
            "--age" => o.age = num(i)?,
            "--levain" => o.levain = When::After { hours: num(i)? },
            "--bulk" => o.bulk = When::After { hours: num(i)? },
            "--proof" => {
                o.proof = ProofPlan::Counter {
                    when: When::After { hours: num(i)? },
                }
            }
            "--retard" => o.proof = ProofPlan::Retard { hours: num(i)? },
            "--folds" => o.folds = num(i)? as u8,
            "--lid-off" => o.lid_off = Some(num(i)?),
            "--cool" => o.cool = num(i)?,
            "--seed" => o.seed = num(i)? as u64,
            "--every" => o.every = num(i)?.max(10.0),
            "--care" => {
                let v = args
                    .get(i + 1)
                    .ok_or("--care needs a value")?
                    .to_lowercase();
                o.idle_days = match v.as_str() {
                    "good" => 0.0,
                    "fair" => 2.0,
                    "neglected" => 6.0,
                    other => return Err(format!("unknown care {other:?}")),
                };
                o.care = v;
            }
            "--agent" | "--recipe" => {
                if args[i] == "--agent" {
                    o.agent = true;
                } else {
                    o.recipe = true;
                }
                i += 1;
                continue;
            }
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown option {other}")),
        }
        i += 2;
    }
    Ok(o)
}

fn bar(x: f32) -> String {
    let n = ((x.clamp(0.0, 1.0) * 10.0).round() as usize).min(10);
    format!("{}{}", "#".repeat(n), ".".repeat(10 - n))
}

fn stage_word(s: BakeStage) -> &'static str {
    match s {
        BakeStage::Levain => "levain",
        BakeStage::Autolyse => "autolyse",
        BakeStage::Bulk => "bulk",
        BakeStage::BenchRest => "bench",
        BakeStage::Proof => "proof",
        BakeStage::Retard => "fridge",
        BakeStage::OvenLidOn => "oven/lid",
        BakeStage::OvenLidOff => "oven",
        BakeStage::Cooling => "cooling",
        BakeStage::Sliced => "sliced",
        BakeStage::Lost => "lost",
    }
}

fn main() {
    let o = match parse() {
        Ok(o) => o,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("{e}\n");
            }
            eprintln!(
                "{}",
                include_str!("bake.rs")
                    .lines()
                    .skip(2)
                    .take(18)
                    .map(|l| l.trim_start_matches("//!").to_string() + "\n")
                    .collect::<String>()
            );
            std::process::exit(if e.is_empty() { 0 } else { 2 });
        }
    };
    let recipe = Recipe::country_loaf();
    if o.recipe {
        print!("{}", recipe_text(&recipe, o.temp));
        return;
    }
    // Born late in the evening, so the last daily feed falls at 23:00 and the
    // starter peaks around dawn: the levain is built first thing in the morning.
    let born: Timestamp = "2026-01-04T23:30:00Z".parse().unwrap();
    let starter = if o.idle_days > 0.0 {
        neglected(o.seed, born, (o.age - o.idle_days).max(1.0), o.idle_days)
    } else {
        well_kept(o.seed, born, o.age)
    };
    let policy = if o.agent {
        Policy::Agent
    } else {
        Policy::Human {
            auto_fridge_hours: None,
        }
    };
    let env = Env::fixed(o.temp).with_policy(policy);
    let (_, levain) = levain_at_peak(&starter, &env, recipe.starter_needed_g());
    let plan = BakePlan {
        levain: o.levain,
        bulk: o.bulk,
        proof: o.proof,
        folds: o.folds,
        lid_off_min: o.lid_off,
        cool_min: o.cool,
        ..BakePlan::default()
    };
    let run = run_bake(
        &levain,
        &recipe,
        &env,
        &plan,
        Some(SignedDuration::from_secs_f64(o.every * 60.0)),
    );

    let proof = match o.proof {
        ProofPlan::Counter { .. } => "counter proof".to_string(),
        ProofPlan::Retard { hours } => format!("{hours:.0} h cold retard"),
    };
    println!(
        "Starter seed {}, {:.0} days old, care: {}. Kitchen {:.0} C, {proof}{}.",
        o.seed,
        o.age,
        o.care,
        o.temp,
        if o.agent { ", kept by an agent" } else { "" }
    );
    println!(
        "Recipe: {:.0} g flour, {:.0} g water ({:.0} %), {:.0} g levain, {:.0} g salt. Levain: 25 g starter + 50 g flour + 50 g water.",
        recipe.flour_g,
        recipe.water_g,
        recipe.hydration_pct(),
        recipe.levain_g,
        recipe.salt_g
    );
    println!(
        "Starter refreshed 1:1:1 the evening before; 25 g taken at its peak ({:.1}x). Times are kitchen clock.",
        levain.rise
    );
    println!();
    println!(
        "{:>9}  {:<8} {:>5}  what is happening",
        "time", "stage", "rise"
    );
    let start = run.bake.started_at;
    for r in &run.rows {
        let m = (r.at.as_second() - start.as_second() + 30) / 60;
        let day_clock = r.at.as_second().rem_euclid(86_400) / 60;
        let rise = if matches!(
            r.stage,
            BakeStage::OvenLidOn | BakeStage::OvenLidOff | BakeStage::Cooling | BakeStage::Sliced
        ) {
            "   - ".to_string()
        } else {
            format!("{:>4.0}%", (r.rise - 1.0).max(0.0) * 100.0)
        };
        let text = match &r.event {
            Some(e) => format!("** {e}. {}", r.glance),
            None => r.glance.clone(),
        };
        println!(
            "{:>3}:{:02} {:02}h{:02}  {:<8} {rise}  {text}",
            m / 60,
            m % 60,
            day_clock / 60,
            day_clock % 60,
            stage_word(r.stage),
        );
    }
    println!();
    let b = &run.bake;
    if let Some(r) = b.bulk {
        println!(
            "Bulk: {:.1} h to {:.0} % rise (target {:.0} % at {:.1} C), error {:+.2}.",
            r.hours,
            (r.rise - 1.0) * 100.0,
            r.target * 100.0,
            r.temp_c,
            r.error
        );
    }
    if let Some(p) = b.proof {
        println!(
            "Proof {:+.2} (bulk {:+.2}, fermentation {:+.2}, starving {:+.2}, gluten breakdown {:+.2}).",
            p.total, p.bulk, p.ferment, p.starve, p.breakdown
        );
    }
    if let Some(lu) = b.levain_use {
        println!(
            "Levain into the dough at {:.2}x, {:.1} h past its peak: vigour {:.2}, ripeness {:.2}.",
            lu.rise, lu.hours_past_peak, lu.vigour, lu.ripeness
        );
    }
    if let Some(d) = &b.dough {
        println!(
            "Dough at the oven: {:.0} % of its sugars used, pH {:.2}, gluten {:.2} ({:.0} % broken down), {:.1} h cold.",
            d.fermented() * 100.0,
            d.ph(),
            d.gluten(),
            d.breakdown * 100.0,
            d.cold_h
        );
    }
    let Some(loaf) = &run.loaf else {
        println!("No loaf.");
        return;
    };
    let a = &loaf.attrs;
    println!();
    println!("THE LOAF ({:?}, {:?})", loaf.shape, a.crumb_type);
    for (name, v) in [
        ("spring", a.spring),
        ("ear", a.ear),
        ("crumb open", a.crumb_open),
        ("irregular", a.crumb_irregularity),
        ("crust", a.crust_colour),
        ("blisters", a.blisters),
        ("sour", a.sour),
        ("depth", a.depth),
        ("gummy", a.gummy),
        ("blowout", a.blowout),
    ] {
        println!("  {name:<11} {} {v:.2}", bar(v));
    }
    println!();
    for c in &loaf.causes {
        println!("  {}: {}", c.about, c.text);
    }
    println!();
    println!("  Tasting note: \"{}\"", loaf.tasting_note);
}
