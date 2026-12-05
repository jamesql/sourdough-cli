//! Who may do what (06-agent-caretakers §2, D14).
//!
//! The human may do anything. An agent may do anything to starters it keeps,
//! only read starters kept by the human (unless `agents.shared` lets it do the
//! routine care: feed, stir, pour off hooch, journal), and nothing to starters
//! kept by another agent beyond reading. `agents.enabled = false` turns off every
//! agent action at once; reading stays allowed.

use std::fmt;

use serde::Serialize;
use sourdough_sim::Action;

use crate::actor::Actor;
use crate::config::AgentConfig;

/// An operation to be checked.
#[derive(Debug, Clone, Copy)]
pub enum Op<'a> {
    /// Look at a starter: status, list, journal read.
    Read,
    /// A simulation action on an existing starter.
    Act(&'a Action),
    /// Add a journal entry.
    Journal,
    Rename,
    /// Export a gift code.
    Gift,
    /// Move a dead starter to the memorial.
    Bury,
    /// Create a new starter.
    Create,
    /// Create a daughter from a gift code.
    Adopt,
    /// Start a starter from a flake jar.
    Revive,
    /// Start a bake or take a step of one (not routine care: an agent may bake
    /// only with starters it keeps).
    Bake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DenyReason {
    /// `starter agent off` is in effect.
    AgentsDisabled,
    /// The starter is kept by the human and `agents.shared` is off (or the action
    /// is not routine care, which is all `agents.shared` allows).
    HumanKeeps,
    /// The starter is kept by a different agent.
    OtherAgentKeeps,
    /// Gift codes are off for agents (`agents.gifts`).
    GiftsDisabled,
}

impl fmt::Display for DenyReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DenyReason::AgentsDisabled => "agent care is switched off (starter agent on turns it back on)",
            DenyReason::HumanKeeps => {
                "this starter is kept by the human; agents may only look at it unless agents.shared = true allows feeding"
            }
            DenyReason::OtherAgentKeeps => "this starter is kept by another agent",
            DenyReason::GiftsDisabled => "gift codes are off for agents (agents.gifts in config.toml)",
        })
    }
}

/// Whether `actor` may perform `op` on a starter kept by `keeper` (`None` for
/// operations that create a starter).
pub fn check(
    actor: &Actor,
    keeper: Option<&Actor>,
    op: Op<'_>,
    agents: &AgentConfig,
) -> Result<(), DenyReason> {
    if !actor.is_agent() || matches!(op, Op::Read) {
        return Ok(());
    }
    if !agents.enabled {
        return Err(DenyReason::AgentsDisabled);
    }
    if matches!(op, Op::Gift | Op::Adopt) && !agents.gifts {
        return Err(DenyReason::GiftsDisabled);
    }
    match keeper {
        None => Ok(()),
        Some(k) if k == actor => Ok(()),
        Some(Actor::Human) => {
            let routine = match op {
                Op::Act(a) => matches!(a, Action::Feed { .. } | Action::Stir | Action::PourHooch),
                Op::Journal => true,
                _ => false,
            };
            if agents.shared && routine {
                Ok(())
            } else {
                Err(DenyReason::HumanKeeps)
            }
        }
        Some(Actor::Agent(_)) => Err(DenyReason::OtherAgentKeeps),
    }
}
