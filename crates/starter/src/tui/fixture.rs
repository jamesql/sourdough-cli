//! Deterministic kitchens for tests, demos and frame dumps: a save directory
//! with starters at known seeds and a care history played through the real
//! store and simulation at chosen times, then looked at through a
//! `VirtualClock`. Nothing here is faster or kinder than real time; it simply
//! decides what "now" is.

use std::path::Path;
use std::time::Duration;

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sourdough_render::Caps;
use sourdough_sim::{
    Action, BakeAction, BakeStage, FlourMix, NewStarter, Place, Recipe, ScorePattern, Shape,
    bake_forecast, forecast, observe,
};
use sourdough_store::{Actor, Store};

use crate::clock::VirtualClock;
use crate::tui::app::{App, Msg};

/// When every fixture starter is mixed.
pub const T0: &str = "2026-12-01T08:00:00Z";

pub const SCENARIOS: &[&str] = &[
    "fresh", "day3", "peak", "hungry", "hooch", "fridge", "dead", "empty", "ready", "levain",
    "autolyse", "bulk", "bench", "proof", "retard", "oven", "lid-off", "cooling", "baked",
];

/// The bake scenarios: a ready starter, then a bake stopped at each stage.
pub const BAKE_SCENARIOS: &[&str] = &[
    "levain", "autolyse", "bulk", "bench", "proof", "retard", "oven", "lid-off", "cooling",
];

fn hours(h: i64) -> SignedDuration {
    SignedDuration::from_hours(h)
}

fn feed(store: &Store, who: &Actor, name: &str, at: Timestamp) -> Result<(), String> {
    store
        .act(
            name,
            who,
            Action::Feed {
                keep_g: 50.0,
                flour_g: 50.0,
                water_g: 50.0,
                flour: FlourMix::WHOLEMEAL,
            },
            at,
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Builds `scenario` in `home` and returns the store and a clock set to the
/// moment to look at it.
pub fn build(home: &Path, scenario: &str) -> Result<(Store, VirtualClock), String> {
    let store = Store::open(Some(home))
        .map_err(|e| e.to_string())?
        .with_time_zone(TimeZone::UTC);
    let t0: Timestamp = T0.parse().map_err(|e: jiff::Error| e.to_string())?;
    let clock = VirtualClock::new(t0);
    if scenario == "empty" {
        return Ok((store, clock));
    }
    let human = Actor::Human;
    let agent = Actor::agent("claude-code")?;
    let clint = "Clint Yeastwood";
    store
        .create_with(
            &human,
            clint,
            NewStarter::king_arthur(7, FlourMix::WHOLEMEAL),
            t0,
        )
        .map_err(|e| e.to_string())?;
    store
        .create_with(
            &agent,
            "Crumbelina",
            NewStarter::king_arthur(11, FlourMix::RYE),
            t0 + hours(1),
        )
        .map_err(|e| e.to_string())?;

    // Daily feeds at 08:00 for `days` days; the agent feeds its own at 09:00.
    let care_days = |days: i64| -> Result<Timestamp, String> {
        let mut last = t0;
        for d in 1..=days {
            last = t0 + hours(24 * d);
            feed(&store, &human, clint, last)?;
            feed(&store, &agent, "crumbelina", last + hours(1))?;
        }
        Ok(last)
    };
    let journal = |at: Timestamp| -> Result<(), String> {
        store
            .journal_add(
                clint,
                &human,
                "Smells like green apples today. Rubber band moved up a notch.",
                at,
            )
            .map_err(|e| e.to_string())?;
        store
            .journal_add(
                "crumbelina",
                &agent,
                "Risen to nearly double; fixed the flaky date test today.",
                at + hours(1),
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    };

    let look = match scenario {
        "fresh" => t0 + SignedDuration::from_mins(10),
        "day3" => {
            let last = care_days(3)?;
            journal(last + hours(2))?;
            last + hours(6)
        }
        "peak" => {
            let last = care_days(9)?;
            journal(last + hours(2))?;
            let f = store.load(clint, last).map_err(|e| e.to_string())?;
            forecast(&f.starter, &f.env)
                .peak_at
                .unwrap_or(last + hours(6))
        }
        "hungry" => {
            let last = care_days(9)?;
            journal(last + hours(2))?;
            last + hours(30)
        }
        "hooch" => {
            let last = care_days(9)?;
            journal(last + hours(2))?;
            last + hours(24 * 4)
        }
        "fridge" => {
            let last = care_days(9)?;
            store
                .act(
                    clint,
                    &human,
                    Action::Move { to: Place::Fridge },
                    last + hours(2),
                )
                .map_err(|e| e.to_string())?;
            last + hours(24 * 3)
        }
        "dead" => t0 + hours(24 * 40),
        "ready" => ready(&store, &human, clint, t0)?,
        "baked" => {
            let r = ready(&store, &human, clint, t0)?;
            bake_until(&store, &human, clint, r, "sliced")?
        }
        stage if BAKE_SCENARIOS.contains(&stage) => {
            let r = ready(&store, &human, clint, t0)?;
            bake_until(&store, &human, clint, r, stage)?
        }
        other => return Err(format!("unknown scenario {other}; try {SCENARIOS:?}")),
    };
    clock.set(look);
    Ok((store, clock))
}

/// Feeds twice a day (50 g each of flour and water) for twelve days, the way
/// a keeper bringing a starter up to strength would, and returns the first
/// moment after that it is ready to bake.
pub fn ready(store: &Store, who: &Actor, name: &str, t0: Timestamp) -> Result<Timestamp, String> {
    let mut last = t0;
    for d in 0..12 {
        for h in [1, 13] {
            last = t0 + hours(24 * d + h);
            feed(store, who, name, last)?;
        }
    }
    for m in (0..36 * 60).step_by(10) {
        let at = last + SignedDuration::from_mins(m);
        let f = store.load(name, at).map_err(|e| e.to_string())?;
        if observe(&f.starter, &f.env).ready_to_bake {
            return Ok(at);
        }
    }
    Err(format!("{name} never became ready"))
}

/// The moment `k` of the way from `a` to `b`.
fn frac(a: Timestamp, b: Timestamp, k: f64) -> Timestamp {
    a + SignedDuration::from_secs(((b.as_second() - a.as_second()) as f64 * k) as i64)
}

/// When to take the bake's next step: a third of the way into its window.
fn due_at(store: &Store, name: &str, now: Timestamp) -> Result<Timestamp, String> {
    let bf = store
        .bake(name, now)
        .map_err(|e| e.to_string())?
        .ok_or("no bake")?;
    let f = bake_forecast(&bf.bake, &bf.env);
    Ok(match (f.ready_at, f.past_at) {
        (Some(r), Some(p)) if p > r => {
            r + SignedDuration::from_secs((p.as_second() - r.as_second()) / 3)
        }
        (Some(r), _) => r,
        _ => now,
    }
    .max(now))
}

/// Starts a bake at `start` and takes each step when it is due, stopping
/// partway into the stage named by `until`; returns the moment to look.
pub fn bake_until(
    store: &Store,
    who: &Actor,
    name: &str,
    start: Timestamp,
    until: &str,
) -> Result<Timestamp, String> {
    let mins = SignedDuration::from_mins;
    let err = |e: sourdough_store::StoreError| e.to_string();
    store
        .bake_start(name, who, &Recipe::country_loaf(), start)
        .map_err(err)?;
    let step = |a: BakeAction, at: Timestamp| -> Result<(), String> {
        let r = store.bake_act(name, who, a, at).map_err(err)?;
        if let sourdough_sim::BakeOutcome::Refused { reason } = r.outcome {
            return Err(format!("{a:?} refused: {reason:?}"));
        }
        Ok(())
    };
    let stage = |at: Timestamp| -> Result<BakeStage, String> {
        Ok(store
            .bake(name, at)
            .map_err(err)?
            .map(|b| b.bake.stage)
            .unwrap_or(BakeStage::Sliced))
    };
    if until == "levain" {
        return Ok(start + hours(2));
    }
    let add = due_at(store, name, start)?;
    step(BakeAction::Mix, add - mins(45))?;
    if until == "autolyse" {
        return Ok(add - mins(20));
    }
    step(BakeAction::AddLevain, add)?;
    let mut now = add;
    for _ in 0..4 {
        now += mins(30);
        step(BakeAction::Fold, now)?;
    }
    let shape_at = due_at(store, name, now)?;
    if until == "bulk" {
        return Ok(frac(now, shape_at, 0.5));
    }
    step(BakeAction::shape(Shape::Batard), shape_at)?;
    now = shape_at;
    if until == "bench" {
        return Ok(now + mins(10));
    }
    now += mins(25);
    if until == "retard" {
        step(
            BakeAction::Proof {
                place: Place::Fridge,
            },
            now,
        )?;
        return Ok(now + hours(9));
    }
    step(
        BakeAction::Proof {
            place: Place::Counter,
        },
        now,
    )?;
    let oven_at = due_at(store, name, now)?;
    if until == "proof" {
        return Ok(frac(now, oven_at, 0.75));
    }
    step(
        BakeAction::score(ScorePattern::SingleSlash),
        oven_at - mins(2),
    )?;
    step(BakeAction::Oven, oven_at)?;
    if until == "oven" {
        return Ok(oven_at + mins(12));
    }
    step(BakeAction::LidOff, oven_at + mins(20))?;
    now = oven_at + mins(20);
    let out_at = due_at(store, name, now)?;
    if until == "lid-off" {
        return Ok((now + mins(12)).min(out_at));
    }
    step(BakeAction::TakeOut, out_at)?;
    if until == "cooling" {
        return Ok(out_at + mins(95));
    }
    step(BakeAction::Slice, out_at + mins(100))?;
    debug_assert_eq!(stage(out_at + mins(101))?, BakeStage::Sliced);
    Ok(out_at + mins(110))
}

/// An app on `scenario` at `size`, with the jar settled for a couple of seconds.
pub fn app(
    home: &Path,
    scenario: &str,
    size: (u16, u16),
    caps: Caps,
) -> Result<(App, VirtualClock), String> {
    let (store, clock) = build(home, scenario)?;
    let mut app = App::new(
        store,
        Actor::Human,
        None,
        Box::new(clock.clone()),
        caps,
        size,
    );
    settle(&mut app, &clock, 2.0);
    Ok((app, clock))
}

/// Ticks the app (and the clock) forward by `secs` in 1/30 s frames.
pub fn settle(app: &mut App, clock: &VirtualClock, secs: f32) {
    let frames = (secs * 30.0).round() as u32;
    for _ in 0..frames {
        clock.advance(SignedDuration::from_millis(33));
        app.update(Msg::Tick(Duration::from_millis(33)));
    }
}

/// A key press message.
pub fn key(code: KeyCode) -> Msg {
    Msg::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

/// Presses each character of `s` in turn.
pub fn type_str(app: &mut App, s: &str) {
    for c in s.chars() {
        app.update(key(KeyCode::Char(c)));
    }
}
