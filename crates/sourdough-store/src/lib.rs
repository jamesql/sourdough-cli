//! Persistence for the sourdough starter: save files, the event log, locking,
//! config, actors and permissions, and gift codes.
//! Design: docs/architecture/05-cli-and-data.md §6–7 and 06-agent-caretakers.md §2, §4.
//!
//! Three kinds of process share one save directory: a TUI open for hours, a
//! prompt hook that runs on every prompt, and one-shot agent commands. So reads
//! take no lock and only ever see whole files, writes are serialised by a lock
//! and are atomic, and readers get current state by fast-forwarding the saved
//! snapshot in memory. Callers always pass `now`; nothing here reads the clock
//! for simulation purposes.
//!
//! ```no_run
//! use jiff::Timestamp;
//! use sourdough_sim::{Action, FlourMix};
//! use sourdough_store::{Actor, Store};
//!
//! let store = Store::open(None)?;
//! let now = Timestamp::now();
//! store.create(&Actor::Human, "Clint Yeastwood", FlourMix::WHOLEMEAL, now)?;
//! let fed = store.act("clint yeastwood", &Actor::Human, Action::feed_ratio(50.0, 1.0, FlourMix::WHITE), now)?;
//! println!("{:?}", fed.outcome);
//! if let Some(s) = store.load_active(&Actor::Human, now)? {
//!     println!("{} is {:.1} days old", s.name, s.starter.age_days(now));
//! }
//! # Ok::<(), sourdough_store::StoreError>(())
//! ```

pub mod actor;
mod bakes;
pub mod config;
pub mod error;
mod fsutil;
pub mod gift;
pub mod loaf_code;
pub mod paths;
pub mod perms;
pub mod records;
mod store;

pub use actor::{ACTOR_ENV, Actor};
pub use bakes::{BAKE_HINT_EVERY, LoafRef};
pub use config::{
    AgentConfig, CareConfig, ColorOverride, Config, DisplayConfig, KitchenConfig, KitchenMode,
    Motion, Units,
};
pub use error::{Result, StoreError};
pub use fsutil::FORMAT_VERSION;
pub use gift::{Gift, GiftError};
pub use loaf_code::LoafCode;
pub use paths::{HOME_ENV, Paths};
pub use perms::{DenyReason, Op};
pub use records::{
    ActResult, BakeActResult, BakeFile, BakeStarted, Created, Doc, Event, EventKind, FlakeRecord,
    JournalEntry, JournalResult, LoafRecord, MemorialRecord, NoopReason, Quota, StarterFile,
};
pub use store::{FIRST_FEED_G, JOURNAL_MAX, JOURNAL_PER_DAY, LOCK_TIMEOUT, NAME_MAX, Store};
