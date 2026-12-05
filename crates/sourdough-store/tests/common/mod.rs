#![allow(dead_code)]

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use sourdough_sim::{Action, FlourMix, NewStarter};
use sourdough_store::{Actor, Paths, Store};

pub fn t0() -> Timestamp {
    "2026-12-05T08:00:00Z".parse().unwrap()
}

pub fn hours(h: i64) -> SignedDuration {
    SignedDuration::from_hours(h)
}

pub fn store(dir: &tempfile::TempDir) -> Store {
    Store::at(Paths::at(dir.path())).with_time_zone(TimeZone::UTC)
}

pub fn agent(name: &str) -> Actor {
    Actor::agent(name).unwrap()
}

pub fn mix(seed: u64) -> NewStarter {
    NewStarter::king_arthur(seed, FlourMix::WHOLEMEAL)
}

pub fn feed() -> Action {
    Action::feed_ratio(50.0, 1.0, FlourMix::WHITE)
}

pub fn write_config(dir: &tempfile::TempDir, text: &str) {
    std::fs::write(dir.path().join("config.toml"), text).unwrap();
}
