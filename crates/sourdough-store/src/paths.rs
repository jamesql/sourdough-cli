//! Where things live on disk (05-cli-and-data §6).

use std::path::{Path, PathBuf};

use crate::actor::Actor;
use crate::error::{Result, StoreError};

/// Overrides the data directory, and puts `config.toml` inside it.
pub const HOME_ENV: &str = "STARTER_HOME";

/// Resolved locations of the data directory and the config file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub data: PathBuf,
    pub config_file: PathBuf,
}

impl Paths {
    /// Resolves, in order: an explicit directory (`--home`), `STARTER_HOME`, then the
    /// platform data and config directories. With an explicit or environment home,
    /// everything, including `config.toml`, lives in that one directory.
    pub fn resolve(explicit: Option<&Path>) -> Result<Paths> {
        if let Some(home) = explicit {
            return Ok(Paths::at(home));
        }
        if let Some(home) = std::env::var_os(HOME_ENV).filter(|v| !v.is_empty()) {
            return Ok(Paths::at(PathBuf::from(home)));
        }
        let dirs = directories::ProjectDirs::from("", "", "sourdough").ok_or_else(|| {
            StoreError::unreadable(
                PathBuf::from("~"),
                format!("no home directory found; set {HOME_ENV}"),
            )
        })?;
        Ok(Paths {
            data: dirs.data_dir().to_path_buf(),
            config_file: dirs.config_dir().join("config.toml"),
        })
    }

    /// Everything under one directory (tests, the time-lapse sandbox, `--home`).
    pub fn at(home: impl Into<PathBuf>) -> Paths {
        let data = home.into();
        let config_file = data.join("config.toml");
        Paths { data, config_file }
    }

    pub fn starters(&self) -> PathBuf {
        self.data.join("starters")
    }
    pub fn starter_file(&self, id: &str) -> PathBuf {
        self.starters().join(format!("{id}.json"))
    }
    pub fn starter_log(&self, id: &str) -> PathBuf {
        self.starters().join(format!("{id}.log.jsonl"))
    }
    pub fn bakes(&self) -> PathBuf {
        self.data.join("bakes")
    }
    pub fn bake_file(&self, starter_id: &str) -> PathBuf {
        self.bakes().join(format!("{starter_id}.json"))
    }
    pub fn breadbox(&self) -> PathBuf {
        self.data.join("breadbox")
    }
    pub fn flakes(&self) -> PathBuf {
        self.data.join("flakes")
    }
    pub fn memorial(&self) -> PathBuf {
        self.data.join("memorial")
    }
    pub fn memorial_file(&self, id: &str) -> PathBuf {
        self.memorial().join(format!("{id}.json"))
    }
    pub fn memorial_log(&self, id: &str) -> PathBuf {
        self.memorial().join(format!("{id}.log.jsonl"))
    }
    pub fn lock_file(&self) -> PathBuf {
        self.data.join("lock")
    }

    /// The active-starter pointer for an actor: `active` for the human,
    /// `active.agent-<name>` for each agent (06 §2: each actor has its own).
    pub fn active_file(&self, actor: &Actor) -> PathBuf {
        match actor {
            Actor::Human => self.data.join("active"),
            Actor::Agent(name) => self.data.join(format!("active.agent-{name}")),
        }
    }
}
