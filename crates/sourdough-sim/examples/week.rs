//! A new starter's first week, hour by hour, on the standard schedule.
//!
//! cargo run -p sourdough-sim --example week -- [options]
//!
//!   --temp C        kitchen temperature, °C (default 21)
//!   --night C       night temperature, 22:00–08:00 (default: same as --temp)
//!   --flour F       white | wholemeal | rye | W,M,R blend parts (default wholemeal)
//!   --interval H    hours between feeds after the first two daily feeds (default 12)
//!   --daily         feed every 24 h from the start instead
//!   --ratio R       fresh flour and water each as a multiple of the starter kept (default 1)
//!   --keep G        grams of starter kept at each feed (default 50)
//!   --seed N        genome seed (default 1)
//!   --days N        days to show (default 8)
//!   --every H       hours per row (default 1)

use jiff::{SignedDuration, Timestamp};
use sourdough_sim::*;

struct Opts {
    temp: f64,
    night: Option<f64>,
    flour: FlourMix,
    flour_name: String,
    interval: f64,
    daily: bool,
    ratio: f64,
    keep: f64,
    seed: u64,
    days: f64,
    every: f64,
}

fn parse() -> Result<Opts, String> {
    let mut o = Opts {
        temp: 21.0,
        night: None,
        flour: FlourMix::WHOLEMEAL,
        flour_name: "wholemeal".into(),
        interval: 12.0,
        daily: false,
        ratio: 1.0,
        keep: 50.0,
        seed: 1,
        days: 8.0,
        every: 1.0,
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
            "--night" => o.night = Some(num(i)?),
            "--interval" => o.interval = num(i)?,
            "--ratio" => o.ratio = num(i)?,
            "--keep" => o.keep = num(i)?,
            "--seed" => o.seed = num(i)? as u64,
            "--days" => o.days = num(i)?,
            "--every" => o.every = num(i)?.max(1.0 / 6.0),
            "--daily" => {
                o.daily = true;
                i += 1;
                continue;
            }
            "--flour" => {
                let v = args
                    .get(i + 1)
                    .ok_or("--flour needs a value")?
                    .to_lowercase();
                o.flour = match v.as_str() {
                    "white" => FlourMix::WHITE,
                    "wholemeal" | "wholewheat" | "whole" => FlourMix::WHOLEMEAL,
                    "rye" => FlourMix::RYE,
                    blend => {
                        let p: Vec<f64> = blend
                            .split(',')
                            .filter_map(|x| x.trim().parse().ok())
                            .collect();
                        if p.len() != 3 {
                            return Err(format!("unknown flour {blend:?}"));
                        }
                        FlourMix::blend(p[0], p[1], p[2])
                    }
                };
                o.flour_name = v;
            }
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown option {other}")),
        }
        i += 2;
    }
    Ok(o)
}

fn bar(x: f32, width: usize) -> String {
    let n = ((x.clamp(0.0, 1.0) * width as f32).round() as usize).min(width);
    format!("{}{}", "#".repeat(n), ".".repeat(width - n))
}

fn hooch_words(o: &Observation) -> String {
    if o.hooch_depth < 0.006 {
        return "-".into();
    }
    let colour = match o.hooch_darkness {
        d if d < 0.2 => "clear",
        d if d < 0.45 => "amber",
        d if d < 0.75 => "dark",
        _ => "black",
    };
    let size = if o.hooch_depth < 0.012 {
        "film"
    } else if o.hooch_depth < 0.06 {
        "thin"
    } else {
        "thick"
    };
    format!("{size} {colour}")
}

fn smell_words(o: &Observation) -> String {
    let words: Vec<String> = o
        .smell
        .iter()
        .map(|n| format!("{n:?}").to_lowercase())
        .collect();
    words
        .join(", ")
        .replace("gymsock", "gym sock")
        .replace("greenapple", "green apple")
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
                include_str!("week.rs")
                    .lines()
                    .skip(2)
                    .take(14)
                    .map(|l| l.trim_start_matches("//!").to_string() + "\n")
                    .collect::<String>()
            );
            std::process::exit(if e.is_empty() { 0 } else { 2 });
        }
    };
    let born: Timestamp = "2026-01-05T08:00:00Z".parse().unwrap();
    let kitchen = match o.night {
        Some(n) => Kitchen::DayNight {
            day_c: o.temp,
            night_c: n,
            day_from_utc_min: 8 * 60,
            night_from_utc_min: 22 * 60,
        },
        None => Kitchen::Fixed { celsius: o.temp },
    };
    let env = Env {
        kitchen,
        ..Env::fixed(o.temp)
    };
    let schedule = if o.daily {
        scenario::Schedule {
            keep_g: o.keep,
            ratio: o.ratio,
            ..scenario::Schedule::every(24.0, o.flour)
        }
    } else {
        scenario::Schedule {
            every_h: o.interval,
            keep_g: o.keep,
            ratio: o.ratio,
            ..scenario::Schedule::standard(o.flour)
        }
    };
    let end_h = o.days * 24.0;
    let feeds = schedule.feed_hours(end_h);
    let mut s = Starter::new(born, &NewStarter::king_arthur(o.seed, o.flour));

    let temp = match o.night {
        Some(n) => format!("{:.1} C by day, {n:.1} C at night", o.temp),
        None => format!("{:.1} C", o.temp),
    };
    let when = if o.daily {
        "every 24 h".to_string()
    } else {
        format!("at 24 h and 48 h, then every {} h", o.interval)
    };
    println!(
        "New {} starter (113 g flour + 113 g water), seed {}, kitchen {temp}.",
        o.flour_name, o.seed
    );
    println!(
        "Fed 1:{r}:{r} keeping {k} g, {when}. Mixed at 08:00.",
        r = o.ratio,
        k = o.keep
    );
    println!(
        "day = age in whole days (day 0 is mixing day); rise and peak are x the post-feed level."
    );
    println!();
    println!(
        "{:>3} {:>5}  {:<6} {:<10} {:>5} {:>5}  {:<10} {:>4}  {:<11} smell",
        "day", "time", "event", "phase", "rise", "peak", "activity", "pH", "hooch"
    );

    let mut next_feed = 0;
    let mut t = 0.0;
    let mut ready_shown = false;
    while t <= end_h + 1e-9 {
        let mut event = String::new();
        while next_feed < feeds.len() && feeds[next_feed] <= t + 1e-9 {
            let at = born + SignedDuration::from_secs_f64(feeds[next_feed] * 3600.0);
            s = advance(&s, at, &env);
            let (fed, outcome) = apply(&s, at, schedule.action(), &env);
            s = fed;
            event = match outcome {
                Outcome::Fed { .. } => "FEED".into(),
                _ => "skip".into(),
            };
            next_feed += 1;
        }
        s = advance(&s, born + SignedDuration::from_secs_f64(t * 3600.0), &env);
        if !ready_shown && s.state.first_ready_at.is_some() {
            event = if event.is_empty() {
                "READY".into()
            } else {
                format!("{event}+R")
            };
            ready_shown = true;
        }
        let obs = observe(&s, &env);
        let hour = (8.0 + t).rem_euclid(24.0);
        println!(
            "{:>3} {:>02}:{:02}  {:<6} {:<10} {:>4.2}x {:>4.2}x  {} {:>4.2}  {:<11} {}",
            (t / 24.0).floor() as i64,
            hour.floor() as i64,
            ((hour.fract()) * 60.0).round() as i64,
            event,
            format!("{:?}", obs.phase).to_lowercase(),
            obs.rise,
            obs.high_water,
            bar(obs.activity, 10),
            s.state.ph(),
            hooch_words(&obs),
            smell_words(&obs),
        );
        t += o.every;
    }
    println!();
    match s.state.first_ready_at {
        Some(r) => println!(
            "Ready to bake from day {:.1} (doubled within 8 h on two feeds in a row).",
            s.age_days(r)
        ),
        None => println!("Not yet ready to bake after {} days.", o.days),
    }
}
