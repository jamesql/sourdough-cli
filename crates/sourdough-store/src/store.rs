//! The `Store`: every operation on the save directory.
//!
//! Reads take no lock and never write: they read one snapshot (which atomic
//! renames guarantee is whole) and fast-forward it in memory. Writes take the
//! exclusive lock, re-read, advance, check permissions and limits, apply, write
//! atomically, append to the event log and release.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::Serialize;
use serde::de::DeserializeOwned;
use sourdough_sim::{Action, FlourMix, NewStarter, Outcome, Starter, advance, apply};

use crate::actor::Actor;
use crate::config::{self, Config, KitchenConfig};
use crate::error::{Result, StoreError};
use crate::fsutil::{self, FORMAT_VERSION, LockGuard};
use crate::gift::{self, Gift};
use crate::paths::Paths;
use crate::perms::{self, Op};
use crate::records::*;

/// How long a writer waits for the lock before giving up with exit 6.
pub const LOCK_TIMEOUT: Duration = Duration::from_secs(2);
/// Longest starter name, in characters.
pub const NAME_MAX: usize = 40;
/// Longest journal entry, in characters (06 §4).
pub const JOURNAL_MAX: usize = 280;
/// Journal entries per actor per local calendar day (06 §4).
pub const JOURNAL_PER_DAY: u32 = 3;
/// Flour and water, in grams each, for the first feed of an adopted or revived starter.
pub const FIRST_FEED_G: f64 = 50.0;

#[derive(Debug, Clone)]
pub struct Store {
    paths: Paths,
    /// Looked up on first use: the prompt path never needs it, and finding the
    /// system zone costs a few milliseconds.
    tz: OnceLock<TimeZone>,
    lock_timeout: Duration,
}

impl Store {
    /// Opens the store at `--home` / `STARTER_HOME` / the platform directories.
    /// Creates nothing: a fresh install stays untouched until the first write.
    pub fn open(home: Option<&Path>) -> Result<Store> {
        Ok(Store::at(Paths::resolve(home)?))
    }

    /// A store at explicit paths, using the system time zone for local days.
    pub fn at(paths: Paths) -> Store {
        Store {
            paths,
            tz: OnceLock::new(),
            lock_timeout: LOCK_TIMEOUT,
        }
    }

    /// The time zone used for local calendar days and day/night kitchen times.
    pub fn with_time_zone(mut self, tz: TimeZone) -> Store {
        self.tz = OnceLock::from(tz);
        self
    }

    pub fn with_lock_timeout(mut self, timeout: Duration) -> Store {
        self.lock_timeout = timeout;
        self
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    /// The time zone for local days: the one set with `with_time_zone`, or the system's.
    pub fn time_zone(&self) -> &TimeZone {
        self.tz.get_or_init(TimeZone::system)
    }

    pub fn config(&self) -> Result<Config> {
        Config::load(&self.paths.config_file)
    }

    /// The simulation environment config gives a starter kept by `keeper` at `now`.
    pub fn env_for(&self, keeper: &Actor, now: Timestamp) -> Result<sourdough_sim::Env> {
        Ok(self.config()?.env_for(keeper, self.time_zone(), now))
    }

    // ----- reading (lock-free) -----

    /// Every living starter as last saved (not fast-forwarded), oldest first.
    pub fn list(&self) -> Result<Vec<StarterFile>> {
        let mut out: Vec<StarterFile> = Vec::new();
        for path in json_files(&self.paths.starters())? {
            if let Some(f) = fsutil::read_versioned::<StarterFile>(&path)? {
                out.push(f);
            }
        }
        out.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }

    /// The id of the living starter with this id or name (names match ignoring case).
    pub fn resolve(&self, name_or_id: &str) -> Result<String> {
        let key = name_or_id.trim();
        if is_id(key) && self.paths.starter_file(key).is_file() {
            return Ok(key.to_string());
        }
        let lower = key.to_lowercase();
        self.list()?
            .into_iter()
            .find(|f| f.name.to_lowercase() == lower)
            .map(|f| f.id)
            .ok_or_else(|| StoreError::NotFound {
                what: "starter",
                name: key.to_string(),
            })
    }

    /// The actor's active starter: its pointer if that starter still lives,
    /// otherwise the newest living starter it keeps. `None` if there is none.
    pub fn active_id(&self, actor: &Actor) -> Result<Option<String>> {
        if let Some(bytes) = fsutil::read_optional(&self.paths.active_file(actor))? {
            let id = String::from_utf8_lossy(&bytes).trim().to_string();
            if is_id(&id) && self.paths.starter_file(&id).is_file() {
                return Ok(Some(id));
            }
        }
        Ok(self
            .list()?
            .into_iter()
            .rev()
            .find(|f| &f.keeper == actor)
            .map(|f| f.id))
    }

    /// Loads a starter and fast-forwards it to `now` in memory. Takes no lock and
    /// writes nothing; this is the `starter prompt` and `status` path.
    pub fn load(&self, name_or_id: &str, now: Timestamp) -> Result<StarterFile> {
        let id = self.resolve(name_or_id)?;
        let mut f = self.read_starter(&id)?;
        f.starter = advance(&f.starter, now, &f.env);
        Ok(f)
    }

    /// `load` for the actor's active starter; `Ok(None)` when there is none, so
    /// a fresh install prints nothing in a prompt.
    pub fn load_active(&self, actor: &Actor, now: Timestamp) -> Result<Option<StarterFile>> {
        match self.active_id(actor)? {
            None => Ok(None),
            Some(id) => {
                let mut f = self.read_starter(&id)?;
                f.starter = advance(&f.starter, now, &f.env);
                Ok(Some(f))
            }
        }
    }

    /// The starter's event log, oldest first. Works for buried starters too.
    pub fn events(&self, name_or_id: &str) -> Result<Vec<Event>> {
        let key = name_or_id.trim();
        let path = match self.resolve(key) {
            Ok(id) => self.paths.starter_log(&id),
            Err(e) => {
                if is_id(key) && self.paths.memorial_file(key).is_file() {
                    self.paths.memorial_log(key)
                } else {
                    return Err(e);
                }
            }
        };
        read_log(&path)
    }

    /// Journal entries, oldest first.
    pub fn journal(&self, name_or_id: &str) -> Result<Vec<JournalEntry>> {
        Ok(self
            .events(name_or_id)?
            .into_iter()
            .filter_map(|e| match e.event {
                EventKind::Journal { text } => Some(JournalEntry {
                    seq: e.seq,
                    at: e.at,
                    actor: e.actor,
                    text,
                }),
                _ => None,
            })
            .collect())
    }

    /// Dead starters in the memorial, in the order they were buried.
    pub fn memorial(&self) -> Result<Vec<MemorialRecord>> {
        let mut out: Vec<MemorialRecord> = read_all(&self.paths.memorial())?;
        out.sort_by_key(|m| m.buried_at);
        Ok(out)
    }

    /// Stored flake jars, oldest first.
    pub fn flakes(&self) -> Result<Vec<FlakeRecord>> {
        let mut out: Vec<FlakeRecord> = read_all(&self.paths.flakes())?;
        out.sort_by_key(|f| f.jar.started_at);
        Ok(out)
    }

    /// Exports a gift code for a starter, as of `now`.
    pub fn gift(
        &self,
        name_or_id: &str,
        actor: &Actor,
        keeper_label: Option<&str>,
        now: Timestamp,
    ) -> Result<String> {
        let cfg = self.config()?;
        let f = self.load(name_or_id, now)?;
        deny(
            actor,
            perms::check(actor, Some(&f.keeper), Op::Gift, &cfg.agents),
        )?;
        if f.is_dead() {
            return Err(StoreError::NotPossible(format!(
                "{} has died; there is nothing left to give",
                f.name
            )));
        }
        Ok(gift::encode(&Gift::from_starter(&f, keeper_label)))
    }

    // ----- writing (under the lock) -----

    /// Creates a starter, kept by `actor`, from a random seed, and makes it the
    /// actor's active starter. An agent that already keeps its allowance of
    /// starters gets a no-op returning the one it has.
    pub fn create(
        &self,
        actor: &Actor,
        name: &str,
        flour: FlourMix,
        now: Timestamp,
    ) -> Result<Created> {
        self.create_with(
            actor,
            name,
            NewStarter::king_arthur(fastrand::u64(..), flour),
            now,
        )
    }

    /// `create` with an explicit mix and seed (time-lapse scripts and tests).
    pub fn create_with(
        &self,
        actor: &Actor,
        name: &str,
        mix: NewStarter,
        now: Timestamp,
    ) -> Result<Created> {
        let name = valid_name(name)?;
        let cfg = self.config()?;
        deny(actor, perms::check(actor, None, Op::Create, &cfg.agents))?;
        let _lock = self.lock()?;
        let live = self.list()?;
        if let Some(existing) = at_starter_limit(actor, &live, &cfg) {
            return Ok(Created {
                file: existing,
                noop: Some(NoopReason::StarterLimit),
            });
        }
        if live
            .iter()
            .any(|f| f.name.to_lowercase() == name.to_lowercase())
        {
            return Err(StoreError::Invalid(format!(
                "there is already a starter called \"{name}\""
            )));
        }
        let starter = Starter::new(now, &mix);
        let event = EventKind::Created {
            name: name.clone(),
            keeper: actor.clone(),
        };
        self.insert_new(actor, name, starter, &cfg, now, event)
            .map(|file| Created { file, noop: None })
    }

    /// Creates a daughter starter from a gift code: a new birth at `now`, the
    /// giver's genome and maturity, `lineage.parent` set to the giver and a
    /// generation suffix on the name ("Clint Yeastwood II") unless `name` is given.
    /// It arrives as dried flakes would, and takes a few days of feeding to wake.
    pub fn adopt(
        &self,
        code: &str,
        actor: &Actor,
        name: Option<&str>,
        now: Timestamp,
    ) -> Result<Created> {
        let gift = gift::decode(code)?;
        let cfg = self.config()?;
        deny(actor, perms::check(actor, None, Op::Adopt, &cfg.agents))?;
        let lineage = gift.daughter_lineage();
        let wanted = match name {
            Some(n) => valid_name(n)?,
            None => gift::daughter_name(&gift.name, lineage.generation, NAME_MAX),
        };
        let _lock = self.lock()?;
        let live = self.list()?;
        if let Some(existing) = at_starter_limit(actor, &live, &cfg) {
            return Ok(Created {
                file: existing,
                noop: Some(NoopReason::StarterLimit),
            });
        }
        let name = unique_name(&wanted, &live);
        let mut genome = gift.genome.clone();
        genome.lineage = lineage.clone();
        let jar = sourdough_sim::FlakeJar {
            genome,
            maturity: gift.maturity,
            flour: gift.flour,
            started_at: now,
            ready_at: now,
        };
        let starter = Starter::from_flakes(&jar, now, FIRST_FEED_G, FIRST_FEED_G);
        let event = EventKind::Adopted {
            name: name.clone(),
            parent: lineage.parent,
            generation: lineage.generation,
        };
        self.insert_new(actor, name, starter, &cfg, now, event)
            .map(|file| Created { file, noop: None })
    }

    /// Starts a starter from a stored flake jar, which is used up. The new starter
    /// takes the flakes' name (with a number if that name is in use).
    pub fn revive(&self, flake_id: &str, actor: &Actor, now: Timestamp) -> Result<Created> {
        let cfg = self.config()?;
        let not_found = || StoreError::NotFound {
            what: "flake jar",
            name: flake_id.to_string(),
        };
        if !is_id(flake_id) {
            return Err(not_found());
        }
        let _lock = self.lock()?;
        let path = self.paths.flakes().join(format!("{flake_id}.json"));
        let rec: FlakeRecord = fsutil::read_versioned(&path)?.ok_or_else(not_found)?;
        deny(
            actor,
            perms::check(actor, Some(&rec.keeper), Op::Revive, &cfg.agents),
        )?;
        if !rec.is_ready(now) {
            return Err(StoreError::NotPossible(format!(
                "these flakes are still drying; they are ready at {}",
                rec.jar.ready_at
            )));
        }
        let live = self.list()?;
        if let Some(existing) = at_starter_limit(actor, &live, &cfg) {
            return Ok(Created {
                file: existing,
                noop: Some(NoopReason::StarterLimit),
            });
        }
        let name = unique_name(&rec.name, &live);
        let starter = Starter::from_flakes(&rec.jar, now, FIRST_FEED_G, FIRST_FEED_G);
        let event = EventKind::Revived {
            name: name.clone(),
            flake_id: rec.id.clone(),
        };
        let file = self.insert_new(actor, name, starter, &cfg, now, event)?;
        fsutil::remove(&path)?;
        Ok(Created { file, noop: None })
    }

    /// Applies a simulation action as `actor` at `now`, transactionally.
    ///
    /// A no-op (a repeat feed within 20 minutes) or a refusal writes nothing.
    /// `Outcome::Refused` and `Outcome::Dead` are results, not errors: the CLI
    /// maps them to exit 4 and 5.
    pub fn act(
        &self,
        name_or_id: &str,
        actor: &Actor,
        action: Action,
        now: Timestamp,
    ) -> Result<ActResult> {
        let _lock = self.lock()?;
        let cfg = self.config()?;
        let id = self.resolve(name_or_id)?;
        let mut file = self.read_starter(&id)?;
        deny(
            actor,
            perms::check(actor, Some(&file.keeper), Op::Act(&action), &cfg.agents),
        )?;

        let was_dead = file.is_dead();
        // Time already passed runs on the environment in force then; the action
        // and everything after it on the environment config gives now.
        let caught_up = advance(&file.starter, now, &file.env);
        let env = cfg.env_for(&file.keeper, self.time_zone(), now);
        let (next, outcome) = apply(&caught_up, now, action.clone(), &env);
        let at = next.as_of;

        let recorded = !matches!(
            outcome,
            Outcome::Refused { .. } | Outcome::AlreadyFed { .. } | Outcome::Dead
        );
        let died = !was_dead && next.state.is_dead();
        let noop = matches!(outcome, Outcome::AlreadyFed { .. }).then_some(NoopReason::AlreadyFed);
        file.starter = next;
        if !recorded && !died {
            return Ok(ActResult {
                file,
                outcome,
                noop,
                flakes: None,
                seq: None,
            });
        }

        file.env = env;
        let mut events = Vec::new();
        let mut flakes = None;
        let mut seq = None;
        if recorded {
            if actor != &file.keeper {
                file.carers.insert(actor.clone());
            }
            events.push(EventKind::Action {
                action,
                outcome: Box::new(outcome.clone()),
            });
            seq = Some(file.seq + 1);
            if let Outcome::Drying { flakes: jar } = &outcome {
                let rec = FlakeRecord {
                    version: FORMAT_VERSION,
                    id: self.fresh_id(&self.paths.flakes())?,
                    name: file.name.clone(),
                    keeper: file.keeper.clone(),
                    from_starter: file.id.clone(),
                    jar: jar.clone(),
                };
                fsutil::ensure_dir(&self.paths.flakes())?;
                fsutil::write_json(&self.paths.flakes().join(format!("{}.json", rec.id)), &rec)?;
                events.push(EventKind::Dried {
                    flake_id: rec.id.clone(),
                });
                flakes = Some(rec);
            }
        }
        if let (true, Some(died_at)) = (died, file.starter.state.died_at) {
            events.push(EventKind::Died { died_at });
        }
        self.commit(&mut file, actor, at, events)?;
        Ok(ActResult {
            file,
            outcome,
            noop,
            flakes,
            seq,
        })
    }

    /// Adds a journal entry (at most 280 characters; 3 per actor per local day,
    /// after which it is a no-op).
    pub fn journal_add(
        &self,
        name_or_id: &str,
        actor: &Actor,
        text: &str,
        now: Timestamp,
    ) -> Result<JournalResult> {
        let text = text.trim();
        if text.is_empty() {
            return Err(StoreError::Invalid(
                "a journal entry needs some text".into(),
            ));
        }
        let n = text.chars().count();
        if n > JOURNAL_MAX {
            return Err(StoreError::Invalid(format!(
                "journal entries are at most {JOURNAL_MAX} characters (this is {n})"
            )));
        }
        let _lock = self.lock()?;
        let cfg = self.config()?;
        let id = self.resolve(name_or_id)?;
        let mut file = self.read_starter(&id)?;
        deny(
            actor,
            perms::check(actor, Some(&file.keeper), Op::Journal, &cfg.agents),
        )?;
        let day = now.to_zoned(self.time_zone().clone()).date();
        let key = actor.to_string();
        let count = match file.journal_quota.get(&key) {
            Some(q) if q.day == day => q.count,
            _ => 0,
        };
        if count >= JOURNAL_PER_DAY {
            return Ok(JournalResult {
                entry: None,
                noop: Some(NoopReason::JournalDailyLimit),
            });
        }
        // Drop other actors' quotas from earlier days so the map stays small.
        file.journal_quota.retain(|_, q| q.day >= day);
        file.journal_quota.insert(
            key,
            Quota {
                day,
                count: count + 1,
            },
        );
        self.commit(
            &mut file,
            actor,
            now,
            vec![EventKind::Journal {
                text: text.to_string(),
            }],
        )?;
        let entry = JournalEntry {
            seq: file.seq,
            at: now,
            actor: actor.clone(),
            text: text.to_string(),
        };
        Ok(JournalResult {
            entry: Some(entry),
            noop: None,
        })
    }

    pub fn rename(
        &self,
        name_or_id: &str,
        actor: &Actor,
        new_name: &str,
        now: Timestamp,
    ) -> Result<StarterFile> {
        let new_name = valid_name(new_name)?;
        let _lock = self.lock()?;
        let cfg = self.config()?;
        let id = self.resolve(name_or_id)?;
        let mut file = self.read_starter(&id)?;
        deny(
            actor,
            perms::check(actor, Some(&file.keeper), Op::Rename, &cfg.agents),
        )?;
        if file.name == new_name {
            return Ok(file);
        }
        let lower = new_name.to_lowercase();
        if self
            .list()?
            .iter()
            .any(|f| f.id != id && f.name.to_lowercase() == lower)
        {
            return Err(StoreError::Invalid(format!(
                "there is already a starter called \"{new_name}\""
            )));
        }
        let from = std::mem::replace(&mut file.name, new_name.clone());
        self.commit(
            &mut file,
            actor,
            now,
            vec![EventKind::Renamed { from, to: new_name }],
        )?;
        Ok(file)
    }

    /// Makes a starter the actor's active one. Any actor may point at any starter
    /// (looking is always allowed); acting on it is checked separately.
    pub fn switch(&self, actor: &Actor, name_or_id: &str) -> Result<StarterFile> {
        let _lock = self.lock()?;
        let id = self.resolve(name_or_id)?;
        let file = self.read_starter(&id)?;
        fsutil::write_atomic(&self.paths.active_file(actor), format!("{id}\n").as_bytes())?;
        Ok(file)
    }

    /// Moves a dead starter, with its log, to the memorial.
    pub fn bury(
        &self,
        name_or_id: &str,
        actor: &Actor,
        epitaph: Option<&str>,
        now: Timestamp,
    ) -> Result<MemorialRecord> {
        let epitaph = epitaph
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(String::from);
        if let Some(e) = &epitaph {
            if e.chars().count() > JOURNAL_MAX {
                return Err(StoreError::Invalid(format!(
                    "an epitaph is at most {JOURNAL_MAX} characters"
                )));
            }
        }
        let _lock = self.lock()?;
        let cfg = self.config()?;
        let id = self.resolve(name_or_id)?;
        let mut file = self.read_starter(&id)?;
        deny(
            actor,
            perms::check(actor, Some(&file.keeper), Op::Bury, &cfg.agents),
        )?;
        file.starter = advance(&file.starter, now, &file.env);
        if !file.is_dead() {
            return Err(StoreError::NotPossible(format!(
                "{} is still alive",
                file.name
            )));
        }
        fsutil::ensure_dir(&self.paths.memorial())?;
        file.seq += 1;
        file.last_actor = Some(actor.clone());
        file.last_event_at = Some(now);
        let event = Event::new(
            file.seq,
            now,
            actor,
            EventKind::Buried {
                epitaph: epitaph.clone(),
            },
        );
        let rec = MemorialRecord {
            version: FORMAT_VERSION,
            buried_at: now,
            buried_by: actor.clone(),
            epitaph,
            starter: file,
        };
        // Memorial first, then remove the original: a crash in between leaves a
        // duplicate, never a loss.
        fsutil::write_json(&self.paths.memorial_file(&id), &rec)?;
        let log = self.paths.starter_log(&id);
        if log.is_file() {
            fsutil::rename(&log, &self.paths.memorial_log(&id))?;
        }
        append_event(&self.paths.memorial_log(&id), &event)?;
        fsutil::remove(&self.paths.starter_file(&id))?;
        self.clear_active_pointers(&id)?;
        Ok(rec)
    }

    /// Records that `starter agent hint` mentioned this starter at `now`.
    pub fn mark_hinted(&self, name_or_id: &str, now: Timestamp) -> Result<()> {
        let _lock = self.lock()?;
        let id = self.resolve(name_or_id)?;
        let mut file = self.read_starter(&id)?;
        file.hinted_at = Some(now);
        self.write_starter(&file)
    }

    /// `starter agent on|off`: the global switch for agent actions.
    pub fn set_agents_enabled(&self, enabled: bool) -> Result<Config> {
        let _lock = self.lock()?;
        config::edit(&self.paths.config_file, |doc| {
            doc["agents"]["enabled"] = toml_edit::value(enabled)
        })
    }

    /// Records a new kitchen setting from `now` on: every living starter is first
    /// brought up to `now` under the old setting, so the change is never applied
    /// to time that has already passed.
    pub fn set_kitchen(&self, kitchen: &KitchenConfig, now: Timestamp) -> Result<Config> {
        let _lock = self.lock()?;
        let cfg = config::edit(&self.paths.config_file, |doc| {
            config::write_kitchen(doc, kitchen)
        })?;
        self.checkpoint_locked(&cfg, now)?;
        Ok(cfg)
    }

    /// Brings every living starter up to `now` under its stored environment and
    /// switches it to the environment the current config gives. Call after
    /// changing `config.toml` by other means, so the change takes effect from now.
    pub fn checkpoint(&self, now: Timestamp) -> Result<()> {
        let _lock = self.lock()?;
        let cfg = self.config()?;
        self.checkpoint_locked(&cfg, now)
    }

    /// Saves a document (a loaf) in `breadbox/` and returns its id.
    pub fn save_loaf<T: Serialize>(&self, body: &T, now: Timestamp) -> Result<String> {
        let dir = self.paths.breadbox();
        fsutil::ensure_dir(&dir)?;
        let _lock = self.lock()?;
        let id = self.fresh_id(&dir)?;
        let doc = Doc {
            version: FORMAT_VERSION,
            id: id.clone(),
            saved_at: now,
            body,
        };
        fsutil::write_json(&dir.join(format!("{id}.json")), &doc)?;
        Ok(id)
    }

    /// Every document in `breadbox/`, oldest first.
    pub fn loaves<T: DeserializeOwned>(&self) -> Result<Vec<Doc<T>>> {
        let mut out: Vec<Doc<T>> = read_all(&self.paths.breadbox())?;
        out.sort_by(|a, b| a.saved_at.cmp(&b.saved_at).then_with(|| a.id.cmp(&b.id)));
        Ok(out)
    }

    pub fn loaf<T: DeserializeOwned>(&self, id: &str) -> Result<Doc<T>> {
        let not_found = || StoreError::NotFound {
            what: "loaf",
            name: id.to_string(),
        };
        if !is_id(id) {
            return Err(not_found());
        }
        fsutil::read_versioned(&self.paths.breadbox().join(format!("{id}.json")))?
            .ok_or_else(not_found)
    }

    // ----- internals -----

    pub(crate) fn lock(&self) -> Result<LockGuard> {
        fsutil::ensure_dir(&self.paths.data)?;
        fsutil::lock(&self.paths.lock_file(), self.lock_timeout)
    }

    pub(crate) fn read_starter(&self, id: &str) -> Result<StarterFile> {
        fsutil::read_versioned(&self.paths.starter_file(id))?.ok_or_else(|| StoreError::NotFound {
            what: "starter",
            name: id.to_string(),
        })
    }

    pub(crate) fn write_starter(&self, file: &StarterFile) -> Result<()> {
        fsutil::write_json(&self.paths.starter_file(&file.id), file)
    }

    /// Writes the snapshot, then appends its events. The snapshot is authoritative;
    /// if the process dies between the two, only history is lost.
    pub(crate) fn commit(
        &self,
        file: &mut StarterFile,
        actor: &Actor,
        at: Timestamp,
        kinds: Vec<EventKind>,
    ) -> Result<()> {
        let first = file.seq + 1;
        file.seq += kinds.len() as u64;
        if !kinds.is_empty() {
            file.last_actor = Some(actor.clone());
            file.last_event_at = Some(at);
        }
        file.version = FORMAT_VERSION;
        self.write_starter(file)?;
        let log = self.paths.starter_log(&file.id);
        for (i, kind) in kinds.into_iter().enumerate() {
            append_event(&log, &Event::new(first + i as u64, at, actor, kind))?;
        }
        Ok(())
    }

    fn insert_new(
        &self,
        actor: &Actor,
        name: String,
        starter: Starter,
        cfg: &Config,
        now: Timestamp,
        event: EventKind,
    ) -> Result<StarterFile> {
        fsutil::ensure_dir(&self.paths.starters())?;
        let mut file = StarterFile {
            version: FORMAT_VERSION,
            id: self.fresh_id(&self.paths.starters())?,
            name,
            keeper: actor.clone(),
            created_at: now,
            env: cfg.env_for(actor, self.time_zone(), now),
            starter,
            seq: 0,
            last_actor: None,
            last_event_at: None,
            hinted_at: None,
            carers: Default::default(),
            journal_quota: Default::default(),
            loaves: 0,
            handed_off: Default::default(),
        };
        self.commit(&mut file, actor, now, vec![event])?;
        fsutil::write_atomic(
            &self.paths.active_file(actor),
            format!("{}\n", file.id).as_bytes(),
        )?;
        Ok(file)
    }

    fn checkpoint_locked(&self, cfg: &Config, now: Timestamp) -> Result<()> {
        for mut file in self.list()? {
            file.starter = advance(&file.starter, now, &file.env);
            file.env = cfg.env_for(&file.keeper, self.time_zone(), now);
            self.write_starter(&file)?;
        }
        self.checkpoint_bakes_locked(cfg, now)
    }

    fn clear_active_pointers(&self, id: &str) -> Result<()> {
        let entries = match std::fs::read_dir(&self.paths.data) {
            Ok(e) => e,
            Err(_) => return Ok(()),
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == "active" || name.starts_with("active.agent-") {
                let path = entry.path();
                if let Some(bytes) = fsutil::read_optional(&path)? {
                    if String::from_utf8_lossy(&bytes).trim() == id {
                        fsutil::remove(&path)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// A random id not already used in `dir` (or in the memorial, for starters).
    pub(crate) fn fresh_id(&self, dir: &Path) -> Result<String> {
        const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
        loop {
            let id: String = (0..10)
                .map(|_| ALPHABET[fastrand::usize(..ALPHABET.len())] as char)
                .collect();
            if !dir.join(format!("{id}.json")).exists() && !self.paths.memorial_file(&id).exists() {
                return Ok(id);
            }
        }
    }
}

pub(crate) fn deny(actor: &Actor, r: std::result::Result<(), perms::DenyReason>) -> Result<()> {
    r.map_err(|reason| StoreError::Denied {
        actor: actor.clone(),
        reason,
    })
}

/// For an agent at its allowance of living starters, the newest one it keeps.
fn at_starter_limit(actor: &Actor, live: &[StarterFile], cfg: &Config) -> Option<StarterFile> {
    if !actor.is_agent() {
        return None;
    }
    let kept: Vec<&StarterFile> = live.iter().filter(|f| &f.keeper == actor).collect();
    (kept.len() >= cfg.agents.max_starters.max(1) as usize).then(|| kept[kept.len() - 1].clone())
}

/// Ids are lowercase letters and digits only, which also keeps them safe as file names.
pub(crate) fn is_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn valid_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(StoreError::Invalid("a starter needs a name".into()));
    }
    if name.chars().any(char::is_control) {
        return Err(StoreError::Invalid(
            "names cannot contain control characters".into(),
        ));
    }
    if name.chars().count() > NAME_MAX {
        return Err(StoreError::Invalid(format!(
            "names are at most {NAME_MAX} characters"
        )));
    }
    Ok(name.to_string())
}

fn unique_name(wanted: &str, live: &[StarterFile]) -> String {
    let taken = |n: &str| {
        live.iter()
            .any(|f| f.name.to_lowercase() == n.to_lowercase())
    };
    if !taken(wanted) {
        return wanted.to_string();
    }
    (2..)
        .map(|i| {
            let suffix = format!(" ({i})");
            let base: String = wanted.chars().take(NAME_MAX - suffix.len()).collect();
            format!("{}{suffix}", base.trim_end())
        })
        .find(|n| !taken(n))
        .expect("an unused name exists")
}

fn append_event(path: &Path, event: &Event) -> Result<()> {
    let line = serde_json::to_string(event)
        .map_err(|e| StoreError::unwritable(path, std::io::Error::other(e)))?;
    fsutil::append_line(path, &line)
}

/// Reads a JSON-lines log. A line cut short by a crash is skipped; a line from a
/// newer version is refused like any other newer file.
fn read_log(path: &Path) -> Result<Vec<Event>> {
    let Some(bytes) = fsutil::read_optional(path)? else {
        return Ok(Vec::new());
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match fsutil::parse_versioned::<Event>(path, line.as_bytes()) {
            Ok(e) => out.push(e),
            Err(e @ StoreError::NewerVersion { .. }) => return Err(e),
            Err(_) => continue,
        }
    }
    Ok(out)
}

/// `*.json` files in a directory, skipping temp files and logs. A missing directory is empty.
pub(crate) fn json_files(dir: &Path) -> Result<Vec<std::path::PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(StoreError::unreadable(dir, e)),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| StoreError::unreadable(dir, e))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with('.') && name.ends_with(".json") {
            out.push(entry.path());
        }
    }
    out.sort();
    Ok(out)
}

pub(crate) fn read_all<T: DeserializeOwned>(dir: &Path) -> Result<Vec<T>> {
    let mut out = Vec::new();
    for path in json_files(dir)? {
        // A file removed between listing and reading is simply gone.
        if let Some(v) = fsutil::read_versioned(&path)? {
            out.push(v);
        }
    }
    Ok(out)
}
