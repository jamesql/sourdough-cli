//! Bakes in progress and the breadbox (04-bake-and-loaf §2, §4).
//!
//! A starter has at most one bake in progress, saved in `bakes/<starter-id>.json`
//! as a snapshot at a timestamp, exactly like the starter: readers take no lock
//! and fast-forward it in memory; writers take the lock, re-read, advance,
//! check permissions, apply, write atomically and log the event to the
//! starter's log with its actor. When the bake is sliced its `Loaf` goes into
//! the breadbox with the next loaf number for that starter, and the bake file
//! is removed.

use jiff::{SignedDuration, Timestamp};
use sourdough_sim::{
    Action, BakeAction, BakeOutcome, BakeStage, Outcome, Recipe, advance, apply, bake_advance,
    bake_apply, bake_start, observe,
};

use crate::actor::Actor;
use crate::config::Config;
use crate::error::{Result, StoreError};
use crate::fsutil::{self, FORMAT_VERSION};
use crate::loaf_code;
use crate::perms::{self, Op};
use crate::records::*;
use crate::store::{Store, deny, json_files};

/// At most one hint about a dough per this window. Shorter than the starter's
/// six hours: bake steps are an hour or two apart, and missing one costs the loaf.
pub const BAKE_HINT_EVERY: SignedDuration = SignedDuration::from_hours(1);

/// Which loaf a caller means: `latest` (or nothing), `#3` / `3`, or a loaf id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoafRef {
    Latest,
    Number(u32),
    Id(String),
}

impl LoafRef {
    pub fn parse(s: &str) -> LoafRef {
        let t = s.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("latest") || t.eq_ignore_ascii_case("last") {
            return LoafRef::Latest;
        }
        let n = t.trim_start_matches('#');
        if let Ok(v) = n.parse::<u32>() {
            return LoafRef::Number(v);
        }
        LoafRef::Id(t.to_ascii_lowercase())
    }
}

impl Store {
    // ----- reading (lock-free) -----

    /// The bake in progress for a starter, fast-forwarded to `now` in memory.
    pub fn bake(&self, name_or_id: &str, now: Timestamp) -> Result<Option<BakeFile>> {
        let id = self.resolve(name_or_id)?;
        Ok(self.read_bake(&id)?.map(|mut f| {
            f.bake = bake_advance(&f.bake, now, &f.env);
            f
        }))
    }

    /// Every bake in progress, fast-forwarded to `now`, oldest first.
    pub fn bakes(&self, now: Timestamp) -> Result<Vec<BakeFile>> {
        let mut out = Vec::new();
        for path in json_files(&self.paths().bakes())? {
            if let Some(mut f) = fsutil::read_versioned::<BakeFile>(&path)? {
                f.bake = bake_advance(&f.bake, now, &f.env);
                out.push(f);
            }
        }
        out.sort_by_key(|f| f.bake.started_at);
        Ok(out)
    }

    /// Every loaf in the breadbox, oldest first. Documents that are not loaves
    /// baked here (or cannot be read) are skipped.
    pub fn breadbox(&self) -> Result<Vec<Doc<LoafRecord>>> {
        let mut out: Vec<Doc<LoafRecord>> = Vec::new();
        for path in json_files(&self.paths().breadbox())? {
            if let Ok(Some(d)) = fsutil::read_versioned::<Doc<LoafRecord>>(&path) {
                out.push(d);
            }
        }
        out.sort_by(|a, b| {
            a.body
                .loaf
                .baked_at_unix
                .cmp(&b.body.loaf.baked_at_unix)
                .then_with(|| a.saved_at.cmp(&b.saved_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }

    /// Finds a loaf in the breadbox. A number is looked up among the loaves of
    /// `starter_id` when given (loaf numbers are per starter), otherwise among
    /// all loaves, newest first.
    pub fn find_loaf(&self, which: &LoafRef, starter_id: Option<&str>) -> Result<Doc<LoafRecord>> {
        let all = self.breadbox()?;
        let not_found = |name: String| StoreError::NotFound { what: "loaf", name };
        let mine = |d: &&Doc<LoafRecord>| starter_id.is_none_or(|s| d.body.starter_id == s);
        let hit = match which {
            LoafRef::Latest => all.iter().rev().find(mine).or_else(|| all.last()).cloned(),
            LoafRef::Number(n) => all
                .iter()
                .rev()
                .filter(mine)
                .find(|d| d.body.number == *n)
                .or_else(|| all.iter().rev().find(|d| d.body.number == *n))
                .cloned(),
            LoafRef::Id(id) => all.iter().find(|d| &d.id == id).cloned(),
        };
        hit.ok_or_else(|| {
            not_found(match which {
                LoafRef::Latest => String::new(),
                LoafRef::Number(n) => format!("#{n}"),
                LoafRef::Id(id) => id.clone(),
            })
        })
    }

    // ----- writing (under the lock) -----

    /// Starts a bake: takes the recipe's levain from the starter (which must be
    /// alive, ready to bake and not already baking) and saves the bake.
    pub fn bake_start(
        &self,
        name_or_id: &str,
        actor: &Actor,
        recipe: &Recipe,
        now: Timestamp,
    ) -> Result<BakeStarted> {
        if !recipe.is_valid() {
            return Err(StoreError::Invalid(
                "that recipe does not make a dough".into(),
            ));
        }
        let _lock = self.lock()?;
        let cfg = self.config()?;
        let id = self.resolve(name_or_id)?;
        let mut file = self.read_starter(&id)?;
        let take = Action::TakeLevain {
            grams: recipe.starter_needed_g(),
        };
        deny(
            actor,
            perms::check(actor, Some(&file.keeper), Op::Bake, &cfg.agents),
        )?;
        if self.read_bake(&id)?.is_some() {
            return Err(StoreError::NotPossible(format!(
                "there is already a bake in progress with {}",
                file.name
            )));
        }
        let caught_up = advance(&file.starter, now, &file.env);
        if caught_up.state.is_dead() {
            return Err(StoreError::NotPossible(format!(
                "{} has died; there is nothing to bake with",
                file.name
            )));
        }
        if !observe(&caught_up, &file.env).ready_to_bake {
            return Err(StoreError::NotPossible(format!(
                "{} is not ready to bake yet",
                file.name
            )));
        }
        let env = cfg.env_for(&file.keeper, self.time_zone(), now);
        let (next, outcome) = apply(&caught_up, now, take.clone(), &env);
        let snapshot = match &outcome {
            Outcome::LevainTaken { snapshot } => snapshot.clone(),
            _ => {
                return Err(StoreError::NotPossible(format!(
                    "there is only about {:.0} g of {} in the jar; the recipe takes {:.0} g",
                    caught_up.state.mass_g.max(0.0),
                    file.name,
                    recipe.starter_needed_g()
                )));
            }
        };
        let mut bake = bake_start(&snapshot, recipe, now);
        bake.starter.name = file.name.clone();
        bake.starter.keeper = keeper_label(&file.keeper, &file.carers);
        let bf = BakeFile {
            version: FORMAT_VERSION,
            starter_id: id.clone(),
            starter_name: file.name.clone(),
            keeper: file.keeper.clone(),
            started_by: actor.clone(),
            env,
            bake,
            last_actor: Some(actor.clone()),
            last_event_at: Some(now),
            carers: if actor != &file.keeper {
                [actor.clone()].into_iter().collect()
            } else {
                Default::default()
            },
            hinted_at: None,
        };
        fsutil::ensure_dir(&self.paths().bakes())?;
        self.write_bake(&bf)?;
        file.starter = next;
        file.env = env;
        if actor != &file.keeper {
            file.carers.insert(actor.clone());
        }
        self.commit(
            &mut file,
            actor,
            now,
            vec![
                EventKind::Action {
                    action: take,
                    outcome: Box::new(outcome),
                },
                EventKind::BakeStarted { recipe: *recipe },
            ],
        )?;
        Ok(BakeStarted {
            bake: bf,
            starter: file,
        })
    }

    /// Takes one step of the bake as `actor` at `now`. A refused step writes
    /// nothing. Slicing stores the loaf in the breadbox; slicing or abandoning
    /// removes the bake file.
    pub fn bake_act(
        &self,
        name_or_id: &str,
        actor: &Actor,
        action: BakeAction,
        now: Timestamp,
    ) -> Result<BakeActResult> {
        let _lock = self.lock()?;
        let cfg = self.config()?;
        let id = self.resolve(name_or_id)?;
        let mut bf = self.read_bake(&id)?.ok_or_else(|| {
            StoreError::NotPossible(format!("there is no bake in progress with {id}"))
        })?;
        deny(
            actor,
            perms::check(actor, Some(&bf.keeper), Op::Bake, &cfg.agents),
        )?;
        // Time already passed runs on the environment in force then.
        let caught_up = bake_advance(&bf.bake, now, &bf.env);
        let env = cfg.env_for(&bf.keeper, self.time_zone(), now);
        let (next, outcome) = bake_apply(&caught_up, now, action, &env);
        if matches!(outcome, BakeOutcome::Refused { .. }) {
            bf.bake = next;
            return Ok(BakeActResult {
                bake: bf,
                outcome,
                loaf: None,
                finished: false,
            });
        }
        bf.bake = next;
        bf.env = env;
        bf.last_actor = Some(actor.clone());
        bf.last_event_at = Some(now);
        if actor != &bf.keeper {
            bf.carers.insert(actor.clone());
        }
        let mut events = vec![EventKind::Bake {
            action,
            outcome: Box::new(outcome.clone()),
        }];
        let mut starter = self.read_starter(&id).ok();
        let mut loaf_doc = None;
        let finished = matches!(bf.bake.stage, BakeStage::Sliced | BakeStage::Lost);
        if let BakeOutcome::Sliced { loaf } = &outcome {
            let existing = self
                .breadbox()?
                .iter()
                .filter(|d| d.body.starter_id == id)
                .map(|d| d.body.number)
                .max()
                .unwrap_or(0);
            let number = existing.max(starter.as_ref().map(|s| s.loaves).unwrap_or(0)) + 1;
            let code = loaf_code::encode(loaf, Some(number));
            let dir = self.paths().breadbox();
            fsutil::ensure_dir(&dir)?;
            let loaf_id = self.fresh_id(&dir)?;
            let mut carers: Vec<Actor> = bf.carers.iter().cloned().collect();
            carers.retain(|a| a != actor);
            if actor != &bf.started_by && bf.started_by != bf.keeper {
                carers.push(bf.started_by.clone());
            }
            carers.sort();
            carers.dedup();
            let doc = Doc {
                version: FORMAT_VERSION,
                id: loaf_id.clone(),
                saved_at: now,
                body: LoafRecord {
                    number,
                    starter_id: id.clone(),
                    starter_name: bf.starter_name.clone(),
                    keeper: bf.keeper.clone(),
                    baker: actor.clone(),
                    carers,
                    code: code.clone(),
                    recipe: bf.bake.recipe,
                    times: bf.bake.times.clone(),
                    loaf: (**loaf).clone(),
                },
            };
            fsutil::write_json(&dir.join(format!("{loaf_id}.json")), &doc)?;
            events.push(EventKind::Baked {
                loaf_id,
                number,
                code,
            });
            if let Some(s) = starter.as_mut() {
                s.loaves = number;
            }
            loaf_doc = Some(doc);
        }
        if finished {
            // The loaf (if any) is saved first: a crash here leaves a stale bake
            // file beside the loaf, never a lost loaf.
            fsutil::remove(&self.paths().bake_file(&id))?;
        } else {
            self.write_bake(&bf)?;
        }
        if let Some(mut s) = starter {
            if actor != &s.keeper {
                s.carers.insert(actor.clone());
            }
            self.commit(&mut s, actor, now, events)?;
        }
        Ok(BakeActResult {
            bake: bf,
            outcome,
            loaf: loaf_doc,
            finished,
        })
    }

    /// Records that `starter agent hint` mentioned this starter's dough at `now`.
    pub fn mark_bake_hinted(&self, name_or_id: &str, now: Timestamp) -> Result<()> {
        let _lock = self.lock()?;
        let id = self.resolve(name_or_id)?;
        if let Some(mut bf) = self.read_bake(&id)? {
            bf.hinted_at = Some(now);
            self.write_bake(&bf)?;
        }
        Ok(())
    }

    /// Records that `actor` has been shown the hand-off note for this starter.
    pub fn mark_handed_off(&self, name_or_id: &str, actor: &Actor) -> Result<()> {
        let _lock = self.lock()?;
        let id = self.resolve(name_or_id)?;
        let mut file = self.read_starter(&id)?;
        if file.handed_off.insert(actor.clone()) {
            self.write_starter(&file)?;
        }
        Ok(())
    }

    /// Brings every bake up to `now` under its stored environment and switches
    /// it to the one config now gives (the kitchen changed).
    pub(crate) fn checkpoint_bakes_locked(&self, cfg: &Config, now: Timestamp) -> Result<()> {
        for path in json_files(&self.paths().bakes())? {
            if let Some(mut bf) = fsutil::read_versioned::<BakeFile>(&path)? {
                bf.bake = bake_advance(&bf.bake, now, &bf.env);
                bf.env = cfg.env_for(&bf.keeper, self.time_zone(), now);
                self.write_bake(&bf)?;
            }
        }
        Ok(())
    }

    fn read_bake(&self, starter_id: &str) -> Result<Option<BakeFile>> {
        fsutil::read_versioned(&self.paths().bake_file(starter_id))
    }

    fn write_bake(&self, bf: &BakeFile) -> Result<()> {
        let mut bf = bf.clone();
        bf.version = FORMAT_VERSION;
        fsutil::write_json(&self.paths().bake_file(&bf.starter_id), &bf)
    }
}

/// How a loaf names who kept its starter: the keeper, then anyone who shared
/// the care, joined with `+` ("human+agent:codex"), as loaf cards read it.
fn keeper_label(keeper: &Actor, carers: &std::collections::BTreeSet<Actor>) -> String {
    let mut s = keeper.to_string();
    for c in carers.iter().filter(|c| *c != keeper) {
        s.push('+');
        s.push_str(&c.to_string());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loaf_refs_parse() {
        assert_eq!(LoafRef::parse(""), LoafRef::Latest);
        assert_eq!(LoafRef::parse("latest"), LoafRef::Latest);
        assert_eq!(LoafRef::parse("#3"), LoafRef::Number(3));
        assert_eq!(LoafRef::parse("12"), LoafRef::Number(12));
        assert_eq!(LoafRef::parse("ab12cd"), LoafRef::Id("ab12cd".into()));
    }
}
