//! Feeding schedules and a runner that records each feed cycle. Used by the
//! calibration tests, the `week` example and time-lapse playback.

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::env::Env;
use crate::genome::FlourMix;
use crate::sim::{Action, advance, apply};
use crate::state::Starter;

/// A feeding schedule, in hours since birth.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Schedule {
    /// Feeds at these hours first (for example 24 and 48).
    pub first_feeds_h: Vec<f64>,
    /// Then a feed every this many hours after the last of those.
    pub every_h: f64,
    /// Starter kept at each feed, grams.
    pub keep_g: f64,
    /// Fresh flour and water each as a multiple of `keep_g` (1.0 for 1:1:1).
    pub ratio: f64,
    pub flour: FlourMix,
}

impl Schedule {
    /// The standard published creation schedule (King Arthur): feeds at 24 h and
    /// 48 h, then every 12 h, 1:1:1.
    pub fn standard(flour: FlourMix) -> Schedule {
        Schedule {
            first_feeds_h: vec![24.0, 48.0],
            every_h: 12.0,
            keep_g: 50.0,
            ratio: 1.0,
            flour,
        }
    }

    /// A feed every `every_h` hours from the first day.
    pub fn every(every_h: f64, flour: FlourMix) -> Schedule {
        Schedule {
            first_feeds_h: vec![every_h],
            every_h,
            keep_g: 50.0,
            ratio: 1.0,
            flour,
        }
    }

    /// Feed times in hours since birth, up to and including `until_h`.
    pub fn feed_hours(&self, until_h: f64) -> Vec<f64> {
        let mut out: Vec<f64> = self
            .first_feeds_h
            .iter()
            .copied()
            .filter(|h| *h <= until_h)
            .collect();
        let mut t = self.first_feeds_h.last().copied().unwrap_or(0.0) + self.every_h;
        if self.every_h > 0.0 {
            while t <= until_h {
                out.push(t);
                t += self.every_h;
            }
        }
        out
    }

    pub fn action(&self) -> Action {
        Action::feed_ratio(self.keep_g, self.ratio, self.flour)
    }
}

/// One feed cycle as a keeper would note it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CycleRecord {
    /// Hours since birth the cycle began (0 for the initial mix).
    pub start_h: f64,
    pub end_h: f64,
    /// Highest rise reached (2.0 = doubled).
    pub high_water: f64,
    /// Hours from the start of the cycle to its peak, if it peaked.
    pub peak_after_h: Option<f64>,
    /// Hours from the start of the cycle to doubling, if it doubled.
    pub doubled_after_h: Option<f64>,
}

pub fn at_hours(born: Timestamp, h: f64) -> Timestamp {
    born + SignedDuration::from_secs_f64(h * 3600.0)
}

/// Runs `schedule` from the starter's current time to `until_h` hours since
/// birth, returning the final starter and a record of every cycle.
pub fn run_schedule(
    start: &Starter,
    env: &Env,
    schedule: &Schedule,
    until_h: f64,
) -> (Starter, Vec<CycleRecord>) {
    let born = start.state.born_at;
    let now_h = start.age_days(start.as_of) * 24.0;
    let mut s = start.clone();
    let mut cycles = Vec::new();
    let mut boundaries: Vec<f64> = schedule
        .feed_hours(until_h)
        .into_iter()
        .filter(|h| *h > now_h)
        .collect();
    boundaries.push(until_h);
    let mut cycle_start = s.state.cycle.started_at;
    for (i, h) in boundaries.iter().enumerate() {
        s = advance(&s, at_hours(born, *h), env);
        let st = &s.state;
        let rel = |t: Option<Timestamp>| {
            t.filter(|t| *t >= cycle_start)
                .map(|t| (t.as_second() - cycle_start.as_second()) as f64 / 3600.0)
        };
        cycles.push(CycleRecord {
            start_h: (cycle_start.as_second() - born.as_second()) as f64 / 3600.0,
            end_h: *h,
            high_water: st.high_water,
            peak_after_h: rel(st.peaked_at),
            doubled_after_h: rel(st.cycle.doubled_at),
        });
        if i + 1 < boundaries.len() {
            let (next, _) = apply(&s, s.as_of, schedule.action(), env);
            s = next;
            cycle_start = s.state.cycle.started_at;
        }
    }
    (s, cycles)
}

/// What a keeper would note about a new starter's first weeks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CreationSummary {
    /// Hours since birth of the false-rise peak (the highest cycle starting in the first 72 h).
    pub false_rise_peak_h: Option<f64>,
    /// Height of that peak.
    pub false_rise: f64,
    /// Longest run of consecutive cycles after the false rise, before readiness,
    /// with no rise above 1.3x, in hours.
    pub quiet_h: f64,
    /// Hours since birth the starter first passed the readiness test.
    pub ready_h: Option<f64>,
}

pub fn summarise_creation(s: &Starter, cycles: &[CycleRecord]) -> CreationSummary {
    let born = s.state.born_at.as_second();
    let ready_h = s
        .state
        .first_ready_at
        .map(|t| (t.as_second() - born) as f64 / 3600.0);
    let early = cycles
        .iter()
        .enumerate()
        .filter(|(_, c)| c.start_h < 72.0)
        .max_by(|a, b| a.1.high_water.total_cmp(&b.1.high_water));
    let (fr_index, false_rise, false_rise_peak_h) = match early {
        Some((i, c)) => (i, c.high_water, c.peak_after_h.map(|p| c.start_h + p)),
        None => (0, 1.0, None),
    };
    let mut best = 0.0f64;
    let mut run_start: Option<f64> = None;
    for c in cycles.iter().skip(fr_index + 1) {
        if ready_h.is_some_and(|r| c.start_h >= r) {
            break;
        }
        if c.high_water <= 1.3 {
            let start = *run_start.get_or_insert(c.start_h);
            best = best.max(c.end_h - start);
        } else {
            run_start = None;
        }
    }
    CreationSummary {
        false_rise_peak_h,
        false_rise,
        quiet_h: best,
        ready_h,
    }
}

/// A mature starter for calibration: mixed from wholemeal at 22 °C, fed white
/// flour on the standard schedule for two weeks, then once a day for two more,
/// finishing just before its next feed would be due (28 days old).
pub fn mature(seed: u64, born: Timestamp) -> Starter {
    let env = Env::fixed(22.0);
    let s = Starter::new(
        born,
        &crate::state::NewStarter::king_arthur(seed, FlourMix::WHOLEMEAL),
    );
    let (s, _) = run_schedule(&s, &env, &Schedule::standard(FlourMix::WHITE), 14.0 * 24.0);
    let daily = Schedule {
        first_feeds_h: vec![14.0 * 24.0],
        ..Schedule::every(24.0, FlourMix::WHITE)
    };
    let (s, _) = run_schedule(&s, &env, &daily, 28.0 * 24.0 - 0.5);
    s
}
