//! A starter as of now: observation, forecast, care due and streak, and the
//! JSON and prose built from them. Every output mode reads from this, so the
//! words, the numbers and the picture always agree.

use std::collections::BTreeSet;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};
use sourdough_sim::{
    Action, DescribeContext, Forecast, Observation, Outcome, Phase, Place, Storage, describe,
    forecast, observe,
};
use sourdough_store::{Actor, Event, EventKind, StarterFile};

use crate::copy;
use crate::due::{self, Due};

/// Whole-second UTC timestamp in RFC 3339, as in the JSON contract.
pub fn ts(t: Timestamp) -> String {
    Timestamp::from_second(t.as_second())
        .unwrap_or(t)
        .to_string()
}

fn round(v: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (v * k).round() / k
}

#[derive(Debug, Clone)]
pub struct Report {
    /// Fast-forwarded to `now`.
    pub file: StarterFile,
    pub obs: Observation,
    pub forecast: Forecast,
    pub due: Due,
    pub now: Timestamp,
    pub streak_days: u32,
}

impl Report {
    /// `file` must already be fast-forwarded to `now` (as `Store::load` does).
    /// `events` (the starter's log) feed the streak; pass `None` to skip it.
    pub fn new(
        file: StarterFile,
        now: Timestamp,
        events: Option<&[Event]>,
        tz: &TimeZone,
    ) -> Report {
        let obs = observe(&file.starter, &file.env);
        let forecast = forecast(&file.starter, &file.env);
        let due = due::due(&file, &obs, now);
        let streak_days = events.map(|e| streak_days(&file, e, now, tz)).unwrap_or(0);
        Report {
            file,
            obs,
            forecast,
            due,
            now,
            streak_days,
        }
    }

    pub fn name(&self) -> &str {
        &self.file.name
    }

    pub fn is_dead(&self) -> bool {
        self.obs.phase == Phase::Dead
    }

    pub fn age_days(&self) -> f64 {
        self.file.starter.age_days(self.now)
    }

    pub fn fed_secs_ago(&self) -> Option<i64> {
        self.file
            .starter
            .state
            .fed_at
            .map(|t| self.now.as_second() - t.as_second())
    }

    /// The keeper, when it is worth naming (an agent).
    pub fn keeper_label(&self) -> Option<String> {
        match &self.file.keeper {
            Actor::Human => None,
            a => Some(a.to_string()),
        }
    }

    /// The next threshold worth worrying about, with its time (principle 3).
    pub fn next_danger(&self) -> Option<(&'static str, Timestamp)> {
        let f = &self.forecast;
        [
            (copy::DANGER_HOOCH, f.hooch_at),
            (copy::DANGER_SLUGGISH, f.sluggish_at),
            (copy::DANGER_SPOILING, f.spoiling_at),
            (copy::DANGER_DIES, f.dies_at),
        ]
        .into_iter()
        .filter_map(|(k, t)| t.map(|t| (k, t)))
        .filter(|(_, t)| *t > self.now)
        .min_by_key(|(_, t)| *t)
    }

    /// The prose paragraph (`status --text`), from `sourdough_sim::describe`.
    pub fn describe(&self, tz: Option<&TimeZone>) -> String {
        let keeper = self.keeper_label();
        let ctx = DescribeContext {
            name: &self.file.name,
            age_days: self.age_days(),
            keeper: keeper.as_deref(),
            now: self.now,
            fed_at: self.file.starter.state.fed_at,
            forecast: Some(&self.forecast),
            utc_offset: tz.map(|tz| tz.to_offset(self.now)),
        };
        describe(&self.obs, &ctx)
    }

    pub fn starter_json(&self, tz: Option<&TimeZone>) -> Value {
        let st = &self.file.starter.state;
        json!({
            "id": self.file.id,
            "name": self.file.name,
            "keeper": self.file.keeper.to_string(),
            "age_days": self.age_days().max(0.0).floor() as i64,
            "born_at": ts(st.born_at),
            "storage": self.obs.storage,
            "phase": self.obs.phase,
            "mood": self.obs.mood,
            "rise": round(st.rise, 2),
            "high_water": round(st.high_water, 2),
            "hooch": round(st.hooch, 2),
            "mass_g": round(st.mass_g, 1),
            "flour": copy::flour_label(&st.flour),
            "ready_to_bake": self.obs.ready_to_bake,
            "fed_at": st.fed_at.map(ts),
            "feeds": st.feeds,
            "streak_days": self.streak_days,
            "smell": self.obs.smell,
            "description": self.describe(tz).replace('\n', " "),
            "last_actor": self.file.last_actor.as_ref().map(|a| a.to_string()),
            "carers": self.file.carers.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
        })
    }

    pub fn forecast_json(&self) -> Value {
        let f = &self.forecast;
        json!({
            "peak_at": f.peak_at.map(ts),
            "peak_rise": f.peak_rise.map(|r| round(r as f64, 2)),
            "hungry_at": f.hungry_at.map(ts),
            "hooch_at": f.hooch_at.map(ts),
            "sluggish_at": f.sluggish_at.map(ts),
            "spoiling_at": f.spoiling_at.map(ts),
            "dies_at": f.dies_at.map(ts),
            "next_phase": f.next_phase.map(|p| json!({"phase": p.phase, "at": ts(p.at)})),
        })
    }

    pub fn due_json(&self) -> Value {
        json!({
            "care": self.due.care,
            "reason": self.due.reason,
            "message": self.due.reason.map(copy::reason_word),
        })
    }

    /// `starter`, `forecast` and `due`, ready to merge into an envelope.
    pub fn fields(&self, tz: Option<&TimeZone>) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("starter".into(), self.starter_json(tz));
        m.insert("forecast".into(), self.forecast_json());
        m.insert("due".into(), self.due_json());
        m
    }

    /// Hidden simulation state, for `status --json --debug` only.
    pub fn debug_json(&self) -> Value {
        json!({
            "state": self.file.starter.state,
            "genome": self.file.starter.genome,
            "env": self.file.env,
            "as_of": ts(self.file.starter.as_of),
        })
    }
}

/// Consecutive local days with a feed, counting back from today (or from
/// yesterday, if today has not had its feed yet). Days spent in the fridge
/// pause the streak rather than break it (D10).
pub fn streak_days(file: &StarterFile, events: &[Event], now: Timestamp, tz: &TimeZone) -> u32 {
    let day_of = |t: Timestamp| t.to_zoned(tz.clone()).date();
    let mut fed: BTreeSet<Date> = BTreeSet::new();
    // (time, in fridge after this moment)
    let mut moves: Vec<(Timestamp, bool)> = Vec::new();
    for e in events {
        if let EventKind::Action { action, outcome } = &e.event {
            match (action, outcome.as_ref()) {
                (Action::Feed { .. }, Outcome::Fed { .. }) => {
                    fed.insert(day_of(e.at));
                }
                (Action::Move { to }, Outcome::Moved { .. }) => {
                    moves.push((e.at, *to == Place::Fridge));
                }
                _ => {}
            }
        }
    }
    moves.sort_by_key(|m| m.0);
    let in_fridge_on = |d: Date| -> bool {
        let Ok(start) = d.to_zoned(tz.clone()) else {
            return false;
        };
        let start = start.timestamp();
        let end = start + jiff::SignedDuration::from_hours(24);
        let at_start = moves
            .iter()
            .rev()
            .find(|(t, _)| *t <= start)
            .map(|(_, f)| *f)
            .unwrap_or(false);
        at_start || moves.iter().any(|(t, f)| *f && *t > start && *t < end)
    };
    let born = day_of(file.created_at);
    let mut day = day_of(now);
    if !fed.contains(&day) {
        match day.yesterday() {
            Ok(d) => day = d,
            Err(_) => return 0,
        }
    }
    let mut streak = 0;
    for _ in 0..3660 {
        if day < born {
            break;
        }
        if fed.contains(&day) {
            streak += 1;
        } else if !in_fridge_on(day) {
            break;
        }
        match day.yesterday() {
            Ok(d) => day = d,
            Err(_) => break,
        }
    }
    if file.starter.state.storage == Storage::Dried {
        return 0;
    }
    streak
}
