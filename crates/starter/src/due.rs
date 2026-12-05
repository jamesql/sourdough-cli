//! Whether care is due, shared by `status --json`, `prompt` and `agent hint`
//! so that all three agree.

use jiff::Timestamp;
use serde::Serialize;
use sourdough_sim::{Observation, Phase, Storage};
use sourdough_store::StarterFile;

/// A fridge starter wants a feed about once a week (01-simulation, D8).
pub const FRIDGE_FEED_DAYS: i64 = 7;

/// How pressing it is, in rising order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Care {
    /// All is well.
    None,
    /// Past its peak and falling: a feed would be timely.
    Soon,
    /// Hungry, hooch, or a week in the fridge: feed it.
    Feed,
    /// Sluggish, sour or spoiling: it needs several feeds.
    Urgent,
    /// Nothing to be done.
    Dead,
}

/// What is due and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Falling,
    Hungry,
    Hooch,
    FridgeWeek,
    Sluggish,
    Sour,
    Spoiling,
    Dead,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Due {
    pub care: Care,
    pub reason: Option<Reason>,
}

impl Due {
    pub const NONE: Due = Due {
        care: Care::None,
        reason: None,
    };

    /// Whether `agent hint` should speak.
    pub fn worth_a_hint(&self) -> bool {
        self.care >= Care::Feed
    }
}

pub fn due(file: &StarterFile, obs: &Observation, now: Timestamp) -> Due {
    let d = |care, reason| Due {
        care,
        reason: Some(reason),
    };
    match obs.phase {
        Phase::Dead => return d(Care::Dead, Reason::Dead),
        Phase::Spoiling => return d(Care::Urgent, Reason::Spoiling),
        Phase::Sour => return d(Care::Urgent, Reason::Sour),
        Phase::Sluggish => return d(Care::Urgent, Reason::Sluggish),
        Phase::Hooch => return d(Care::Feed, Reason::Hooch),
        Phase::Hungry => return d(Care::Feed, Reason::Hungry),
        Phase::Dried => return Due::NONE,
        _ => {}
    }
    if obs.storage == Storage::Fridge {
        let st = &file.starter.state;
        let since = st.fed_at.unwrap_or(st.born_at);
        if now.as_second() - since.as_second() > FRIDGE_FEED_DAYS * 86_400 {
            return d(Care::Feed, Reason::FridgeWeek);
        }
        return Due::NONE;
    }
    if obs.phase == Phase::Falling {
        return d(Care::Soon, Reason::Falling);
    }
    Due::NONE
}
