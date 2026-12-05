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
use sourdough_sim::{Action, FlourMix, NewStarter, Place, forecast};
use sourdough_store::{Actor, Store};

use crate::clock::VirtualClock;
use crate::tui::app::{App, Msg};

/// When every fixture starter is mixed.
pub const T0: &str = "2026-12-01T08:00:00Z";

pub const SCENARIOS: &[&str] = &[
    "fresh", "day3", "peak", "hungry", "hooch", "fridge", "dead", "empty",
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
        other => return Err(format!("unknown scenario {other}; try {SCENARIOS:?}")),
    };
    clock.set(look);
    Ok((store, clock))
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
