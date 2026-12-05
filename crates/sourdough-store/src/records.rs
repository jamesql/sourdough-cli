//! What is written to disk, and what store operations return.

use std::collections::{BTreeMap, BTreeSet};

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use sourdough_sim::{
    Action, Bake, BakeAction, BakeOutcome, BakeTimes, Env, FlakeJar, Loaf, Outcome, Recipe, Starter,
};

use crate::actor::Actor;
use crate::fsutil::FORMAT_VERSION;

/// `starters/<id>.json`: one starter's snapshot plus its custody and bookkeeping.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StarterFile {
    pub version: u32,
    /// Stable id; the file name. Never changes, unlike the name.
    pub id: String,
    pub name: String,
    pub keeper: Actor,
    pub created_at: Timestamp,
    /// The simulation snapshot, valid at `starter.as_of`.
    pub starter: Starter,
    /// The environment in force from `starter.as_of` onwards. Readers fast-forward
    /// with this, so the prompt path never parses config, and a later change of
    /// kitchen temperature is never applied to time that has already passed.
    pub env: Env,
    /// Number of events appended to the log so far (the last event's `seq`).
    pub seq: u64,
    pub last_actor: Option<Actor>,
    pub last_event_at: Option<Timestamp>,
    /// When `starter agent hint` last mentioned this starter (at most one per 6 h).
    #[serde(default)]
    pub hinted_at: Option<Timestamp>,
    /// Actors other than the keeper who have cared for it ("co-parented").
    #[serde(default)]
    pub carers: BTreeSet<Actor>,
    /// Journal entries per actor on their most recent local day, for the daily limit.
    #[serde(default)]
    pub journal_quota: BTreeMap<String, Quota>,
    /// Loaves baked from this starter so far; the next loaf is number `loaves + 1`.
    #[serde(default)]
    pub loaves: u32,
    /// Agents that have been shown the hand-off note for this starter (06 §5).
    #[serde(default)]
    pub handed_off: BTreeSet<Actor>,
}

impl StarterFile {
    pub fn is_dead(&self) -> bool {
        self.starter.state.is_dead()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quota {
    pub day: Date,
    pub count: u32,
}

/// `memorial/<id>.json`: a dead starter's final snapshot and epitaph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemorialRecord {
    pub version: u32,
    pub buried_at: Timestamp,
    pub buried_by: Actor,
    pub epitaph: Option<String>,
    pub starter: StarterFile,
}

/// `flakes/<id>.json`: a dried backup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlakeRecord {
    pub version: u32,
    pub id: String,
    /// Name of the starter the flakes were dried from; a revived starter takes it.
    pub name: String,
    pub keeper: Actor,
    pub from_starter: String,
    pub jar: FlakeJar,
}

impl FlakeRecord {
    pub fn is_ready(&self, now: Timestamp) -> bool {
        now >= self.jar.ready_at
    }
}

/// `bakes/<starter-id>.json`: the one bake in progress for a starter, saved as
/// a snapshot valid at `bake.as_of` and fast-forwarded by every reader, like
/// the starter itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BakeFile {
    pub version: u32,
    /// The starter the levain came from; also the file name.
    pub starter_id: String,
    pub starter_name: String,
    /// The starter's keeper when the bake started; permissions follow it.
    pub keeper: Actor,
    pub started_by: Actor,
    /// The environment in force from `bake.as_of` onwards (as for a starter).
    pub env: Env,
    pub bake: Bake,
    pub last_actor: Option<Actor>,
    pub last_event_at: Option<Timestamp>,
    /// Actors other than the keeper who have worked on the dough.
    #[serde(default)]
    pub carers: BTreeSet<Actor>,
    /// When `starter agent hint` last mentioned this dough.
    #[serde(default)]
    pub hinted_at: Option<Timestamp>,
}

/// The body of a breadbox document for a loaf baked here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoafRecord {
    /// 1, 2, 3... per starter.
    pub number: u32,
    pub starter_id: String,
    pub starter_name: String,
    pub keeper: Actor,
    /// Who sliced it.
    pub baker: Actor,
    /// Everyone else who worked on the dough.
    #[serde(default)]
    pub carers: Vec<Actor>,
    /// The shareable `SD1-` loaf code.
    pub code: String,
    pub recipe: Recipe,
    pub times: BakeTimes,
    pub loaf: Loaf,
}

/// A JSON document in `breadbox/`, wrapping a caller-defined body (the loaf type
/// lives in the bake code).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Doc<T> {
    pub version: u32,
    pub id: String,
    pub saved_at: Timestamp,
    pub body: T,
}

/// One line of `starters/<id>.log.jsonl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub version: u32,
    /// 1, 2, 3... in the order events were written; matches `StarterFile::seq`.
    pub seq: u64,
    pub at: Timestamp,
    pub actor: Actor,
    pub event: EventKind,
}

impl Event {
    pub(crate) fn new(seq: u64, at: Timestamp, actor: &Actor, event: EventKind) -> Event {
        Event {
            version: FORMAT_VERSION,
            seq,
            at,
            actor: actor.clone(),
            event,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum EventKind {
    Created {
        name: String,
        keeper: Actor,
    },
    Adopted {
        name: String,
        parent: Option<String>,
        generation: u32,
    },
    Revived {
        name: String,
        flake_id: String,
    },
    Action {
        action: Action,
        outcome: Box<Outcome>,
    },
    /// The flakes from a `Dry` action, stored as `flakes/<flake_id>.json`.
    Dried {
        flake_id: String,
    },
    Died {
        died_at: Timestamp,
    },
    Renamed {
        from: String,
        to: String,
    },
    Journal {
        text: String,
    },
    Buried {
        epitaph: Option<String>,
    },
    /// A bake began with levain from this starter (the `TakeLevain` action is
    /// logged just before it).
    BakeStarted {
        recipe: Recipe,
    },
    /// A step of the bake.
    Bake {
        action: BakeAction,
        outcome: Box<BakeOutcome>,
    },
    /// The bake became a loaf, stored as `breadbox/<loaf_id>.json`.
    Baked {
        loaf_id: String,
        number: u32,
        code: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEntry {
    pub seq: u64,
    pub at: Timestamp,
    pub actor: Actor,
    pub text: String,
}

/// Why an operation succeeded without doing anything (`"noop": true`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoopReason {
    /// A second feed within 20 minutes.
    AlreadyFed,
    /// This actor has written the daily number of journal entries already.
    JournalDailyLimit,
    /// This agent already keeps as many living starters as it is allowed.
    StarterLimit,
}

impl NoopReason {
    pub fn message(self) -> &'static str {
        match self {
            NoopReason::AlreadyFed => "already fed in the last 20 minutes",
            NoopReason::JournalDailyLimit => {
                "that is today's journal entries used up; more tomorrow"
            }
            NoopReason::StarterLimit => "already keeping a starter; look after that one",
        }
    }
}

/// Result of `Store::act`.
#[derive(Debug, Clone, PartialEq)]
pub struct ActResult {
    /// The starter after the action (or, for a no-op or refusal, as of `now`).
    pub file: StarterFile,
    pub outcome: Outcome,
    pub noop: Option<NoopReason>,
    /// The flake jar stored by a successful `Dry`.
    pub flakes: Option<FlakeRecord>,
    /// The log sequence number of this action, if it was recorded.
    pub seq: Option<u64>,
}

/// Result of creating, adopting or reviving a starter.
#[derive(Debug, Clone, PartialEq)]
pub struct Created {
    pub file: StarterFile,
    /// `Some` when nothing was created and `file` is an existing starter.
    pub noop: Option<NoopReason>,
}

/// Result of `Store::bake_start`.
#[derive(Debug, Clone, PartialEq)]
pub struct BakeStarted {
    pub bake: BakeFile,
    /// The starter after the levain was taken.
    pub starter: StarterFile,
}

/// Result of `Store::bake_act`.
#[derive(Debug, Clone, PartialEq)]
pub struct BakeActResult {
    /// The bake after the step, as of `now`. Still returned once finished (sliced
    /// or abandoned), though it is then no longer on disk.
    pub bake: BakeFile,
    pub outcome: BakeOutcome,
    /// The loaf in the breadbox, after `Slice`.
    pub loaf: Option<Doc<LoafRecord>>,
    /// Whether the bake is over and its file removed.
    pub finished: bool,
}

/// Result of `Store::journal_add`.
#[derive(Debug, Clone, PartialEq)]
pub struct JournalResult {
    pub entry: Option<JournalEntry>,
    pub noop: Option<NoopReason>,
}
