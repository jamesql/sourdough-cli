//! Times the `starter prompt` path: open the store, read the active pointer and
//! one snapshot, fast-forward it in memory. The starter was last saved two weeks
//! before `now`. Each measurement runs in a fresh process, as a prompt hook does
//! (process start-up itself is not counted).
//!
//! `cargo run --release -p sourdough-store --example prompt_path`

use std::process::Command;
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use sourdough_sim::{Action, FlourMix, NewStarter, Place};
use sourdough_store::{Actor, Store};

const RUNS: usize = 30;

fn now() -> Timestamp {
    fed() + SignedDuration::from_hours(24 * 14)
}

fn fed() -> Timestamp {
    t0() + SignedDuration::from_hours(24 * 7)
}

fn t0() -> Timestamp {
    "2026-11-01T08:00:00Z".parse().unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == "once" {
        // Child: one prompt-path call.
        let actor: Actor = args[3].parse().unwrap();
        let start = Instant::now();
        let s = Store::open(Some(args[2].as_ref())).unwrap();
        let f = s.load_active(&actor, now()).unwrap().unwrap();
        let took = start.elapsed();
        let steps_h = (f.starter.state.sim_at.as_second() - fed().as_second()) as f64 / 3600.0;
        println!("{} {} {}", took.as_nanos(), f.is_dead(), steps_h);
        return;
    }

    let exe = std::env::current_exe().unwrap();
    for (label, actor, fridge, temp) in [
        ("human, counter 21 C", Actor::Human, false, 21.0),
        ("human, counter 16 C", Actor::Human, false, 16.0),
        ("human, fridge", Actor::Human, true, 21.0),
        (
            "agent (auto-fridges)",
            Actor::agent("bench").unwrap(),
            false,
            21.0,
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            format!("[kitchen]\ncelsius = {temp}\n"),
        )
        .unwrap();
        let store = Store::open(Some(dir.path())).unwrap();
        store
            .create_with(
                &actor,
                "Bench",
                NewStarter::king_arthur(3, FlourMix::WHOLEMEAL),
                t0(),
            )
            .unwrap();
        for day in 1..=7 {
            let at = t0() + SignedDuration::from_hours(24 * day);
            store
                .act(
                    "bench",
                    &actor,
                    Action::feed_ratio(50.0, 1.0, FlourMix::WHITE),
                    at,
                )
                .unwrap();
        }
        if fridge {
            store
                .act(
                    "bench",
                    &actor,
                    Action::Move { to: Place::Fridge },
                    fed() + SignedDuration::from_mins(30),
                )
                .unwrap();
        }

        let mut times = Vec::new();
        let mut note = String::new();
        for _ in 0..RUNS {
            let out = Command::new(&exe)
                .arg("once")
                .arg(dir.path())
                .arg(actor.to_string())
                .output()
                .unwrap();
            let line = String::from_utf8(out.stdout).unwrap();
            let mut it = line.split_whitespace();
            times.push(Duration::from_nanos(it.next().unwrap().parse().unwrap()));
            let dead: bool = it.next().unwrap().parse().unwrap();
            let hours: f64 = it.next().unwrap().parse().unwrap();
            note = if dead {
                format!("died, simulated {:.0} h of 336", hours)
            } else {
                format!("alive, simulated {hours:.0} h")
            };
        }
        times.sort();
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        println!(
            "{label:22} median {:6.3} ms  p90 {:6.3} ms  max {:6.3} ms  ({note})",
            ms(times[RUNS / 2]),
            ms(times[RUNS * 9 / 10]),
            ms(times[RUNS - 1]),
        );
    }
}
