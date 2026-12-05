//! Who is acting: the human or a named agent (06-agent-caretakers §2).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Environment variable an agent may set instead of passing `--as`.
pub const ACTOR_ENV: &str = "STARTER_ACTOR";

/// Longest accepted agent name.
pub const AGENT_NAME_MAX: usize = 40;

/// Written as `human` or `agent:<name>`. Agent names are lowercased so that
/// `agent:Codex` and `agent:codex` are the same keeper on case-insensitive
/// file systems, and are limited to `a-z 0-9 . _ -`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Actor {
    Human,
    Agent(String),
}

impl Actor {
    /// An agent actor from a bare name (`"claude-code"`), validated and lowercased.
    pub fn agent(name: &str) -> Result<Actor, String> {
        let name = name.trim().to_ascii_lowercase();
        if name.is_empty() {
            return Err("an agent needs a name, as in agent:claude-code".into());
        }
        if name.chars().count() > AGENT_NAME_MAX {
            return Err(format!(
                "agent names are at most {AGENT_NAME_MAX} characters"
            ));
        }
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Err("agent names may only use letters, digits, '.', '_' and '-'".into());
        }
        Ok(Actor::Agent(name))
    }

    pub fn is_agent(&self) -> bool {
        matches!(self, Actor::Agent(_))
    }

    pub fn agent_name(&self) -> Option<&str> {
        match self {
            Actor::Agent(n) => Some(n),
            Actor::Human => None,
        }
    }
}

impl fmt::Display for Actor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Actor::Human => f.write_str("human"),
            Actor::Agent(n) => write!(f, "agent:{n}"),
        }
    }
}

impl FromStr for Actor {
    type Err = String;

    fn from_str(s: &str) -> Result<Actor, String> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("human") {
            return Ok(Actor::Human);
        }
        match s.split_once(':') {
            Some((kind, name)) if kind.eq_ignore_ascii_case("agent") => Actor::agent(name),
            _ => Err(format!("unknown actor \"{s}\"; use human or agent:<name>")),
        }
    }
}

impl Serialize for Actor {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Actor {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Actor, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints() {
        assert_eq!("human".parse::<Actor>().unwrap(), Actor::Human);
        assert_eq!(
            "agent:Claude-Code".parse::<Actor>().unwrap(),
            Actor::Agent("claude-code".into())
        );
        assert_eq!(Actor::Agent("codex".into()).to_string(), "agent:codex");
        for bad in [
            "",
            "agent:",
            "agent:has space",
            "robot:x",
            "agent:../x",
            &format!("agent:{}", "a".repeat(41)),
        ] {
            assert!(bad.parse::<Actor>().is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn serde_as_string() {
        let a = Actor::Agent("codex".into());
        let j = serde_json::to_string(&a).unwrap();
        assert_eq!(j, "\"agent:codex\"");
        assert_eq!(serde_json::from_str::<Actor>(&j).unwrap(), a);
    }
}
