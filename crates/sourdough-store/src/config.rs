//! `config.toml`: typed settings with defaults for anything absent
//! (05-cli-and-data §6), and the simulation `Env` built from them.

use std::path::Path;

use jiff::Timestamp;
use jiff::civil::Time;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use sourdough_sim::{Env, Kitchen, Policy, env::DEFAULT_FRIDGE_C};
use toml_edit::DocumentMut;

use crate::actor::Actor;
use crate::error::{Result, StoreError};
use crate::fsutil;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub kitchen: KitchenConfig,
    pub display: DisplayConfig,
    pub care: CareConfig,
    pub agents: AgentConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum KitchenMode {
    #[default]
    Fixed,
    DayNight,
}

/// The kitchen as the keeper reports it. Day and night switch times are local
/// wall-clock times ("07:00"); they are converted to UTC for the simulation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KitchenConfig {
    pub mode: KitchenMode,
    /// Used when `mode = "fixed"`.
    pub celsius: f64,
    pub day_c: f64,
    pub night_c: f64,
    pub day_from: Time,
    pub night_from: Time,
    pub fridge_c: f64,
}

impl Default for KitchenConfig {
    fn default() -> KitchenConfig {
        KitchenConfig {
            mode: KitchenMode::Fixed,
            celsius: 21.0,
            day_c: 22.0,
            night_c: 18.0,
            day_from: Time::constant(7, 0, 0, 0),
            night_from: Time::constant(22, 0, 0, 0),
            fridge_c: DEFAULT_FRIDGE_C,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Units {
    #[default]
    Metric,
    Imperial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    /// Follow the terminal and OS reduced-motion signals.
    #[default]
    Auto,
    Full,
    Reduced,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColorOverride {
    /// Detect from the terminal (and `NO_COLOR`).
    #[default]
    Auto,
    Never,
    Ansi16,
    Ansi256,
    Truecolor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayConfig {
    pub units: Units,
    pub motion: Motion,
    pub color: ColorOverride,
    /// Draw the starter's face.
    pub face: bool,
}

impl Default for DisplayConfig {
    fn default() -> DisplayConfig {
        DisplayConfig {
            units: Units::Metric,
            motion: Motion::Auto,
            color: ColorOverride::Auto,
            face: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CareConfig {
    /// Opt-in auto-fridge for human-kept starters after this many hours without care.
    pub auto_fridge_hours: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentConfig {
    /// Global switch for agent actions (`starter agent on|off`).
    pub enabled: bool,
    /// Lets agents do routine care (feed, stir, pour, journal) on human-kept starters.
    pub shared: bool,
    /// Lets agents export gift codes and adopt from them.
    pub gifts: bool,
    /// Living starters one agent name may keep; a further `new` is a no-op.
    pub max_starters: u32,
}

impl Default for AgentConfig {
    fn default() -> AgentConfig {
        AgentConfig {
            enabled: true,
            shared: false,
            gifts: false,
            max_starters: 1,
        }
    }
}

impl Config {
    /// Loads `config.toml`, or the defaults if it does not exist.
    pub fn load(path: &Path) -> Result<Config> {
        match std::fs::read_to_string(path) {
            Ok(text) => Config::parse(&text).map_err(|e| StoreError::unreadable(path, e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(StoreError::unreadable(path, e)),
        }
    }

    pub fn parse(text: &str) -> Result<Config, String> {
        let cfg: Config = toml_edit::de::from_str(text).map_err(|e| e.to_string())?;
        cfg.validate()?;
        Ok(cfg)
    }

    fn validate(&self) -> Result<(), String> {
        let k = &self.kitchen;
        for (name, v) in [
            ("celsius", k.celsius),
            ("day_c", k.day_c),
            ("night_c", k.night_c),
            ("fridge_c", k.fridge_c),
        ] {
            if !(v.is_finite() && (-10.0..=50.0).contains(&v)) {
                return Err(format!(
                    "kitchen.{name} = {v} is not a believable temperature"
                ));
            }
        }
        if let Some(h) = self.care.auto_fridge_hours {
            if !(h.is_finite() && h > 0.0) {
                return Err(format!(
                    "care.auto_fridge_hours = {h} must be a positive number of hours"
                ));
            }
        }
        Ok(())
    }

    /// The simulation environment for a starter kept by `keeper`, as of `at`.
    ///
    /// Day/night switch times are local; they are converted to UTC with the
    /// offset in force at `at`, so across a daylight-saving change the schedule
    /// is an hour out until the starter is next written.
    pub fn env_for(&self, keeper: &Actor, tz: &TimeZone, at: Timestamp) -> Env {
        let k = &self.kitchen;
        let kitchen = match k.mode {
            KitchenMode::Fixed => Kitchen::Fixed { celsius: k.celsius },
            KitchenMode::DayNight => {
                let offset_min = tz.to_offset(at).seconds() / 60;
                let to_utc = |t: Time| {
                    let local = i32::from(t.hour()) * 60 + i32::from(t.minute());
                    (local - offset_min).rem_euclid(1440) as u16
                };
                Kitchen::DayNight {
                    day_c: k.day_c,
                    night_c: k.night_c,
                    day_from_utc_min: to_utc(k.day_from),
                    night_from_utc_min: to_utc(k.night_from),
                }
            }
        };
        let policy = match keeper {
            Actor::Agent(_) => Policy::Agent,
            Actor::Human => Policy::Human {
                auto_fridge_hours: self.care.auto_fridge_hours,
            },
        };
        Env {
            kitchen,
            fridge_c: k.fridge_c,
            policy,
        }
    }
}

/// Edits `config.toml` in place, keeping the user's comments and layout, then
/// writes it atomically. The edited result must still parse as a `Config`.
pub(crate) fn edit(path: &Path, f: impl FnOnce(&mut DocumentMut)) -> Result<Config> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(StoreError::unreadable(path, e)),
    };
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| StoreError::unreadable(path, e))?;
    f(&mut doc);
    let out = doc.to_string();
    let cfg = Config::parse(&out).map_err(StoreError::Invalid)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| StoreError::unwritable(dir, e))?;
    }
    fsutil::write_atomic(path, out.as_bytes())?;
    Ok(cfg)
}

/// Writes a kitchen section into a TOML document.
pub(crate) fn write_kitchen(doc: &mut DocumentMut, k: &KitchenConfig) {
    let mode = match k.mode {
        KitchenMode::Fixed => "fixed",
        KitchenMode::DayNight => "day_night",
    };
    let t = &mut doc["kitchen"];
    if !t.is_table() {
        *t = toml_edit::table();
    }
    t["mode"] = toml_edit::value(mode);
    t["celsius"] = toml_edit::value(k.celsius);
    t["day_c"] = toml_edit::value(k.day_c);
    t["night_c"] = toml_edit::value(k.night_c);
    t["day_from"] = toml_edit::value(format!(
        "{:02}:{:02}",
        k.day_from.hour(),
        k.day_from.minute()
    ));
    t["night_from"] = toml_edit::value(format!(
        "{:02}:{:02}",
        k.night_from.hour(),
        k.night_from.minute()
    ));
    t["fridge_c"] = toml_edit::value(k.fridge_c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_empty() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn parses_full_file() {
        let cfg = Config::parse(
            r#"
            # my kitchen
            [kitchen]
            mode = "day_night"
            day_c = 23.5
            night_c = 17
            day_from = "06:30"
            night_from = "23:00"
            [display]
            units = "imperial"
            motion = "reduced"
            color = "never"
            face = false
            [care]
            auto_fridge_hours = 48
            [agents]
            enabled = false
            shared = true
            "#,
        )
        .unwrap();
        assert_eq!(cfg.kitchen.mode, KitchenMode::DayNight);
        assert_eq!(cfg.kitchen.night_c, 17.0);
        assert_eq!(cfg.kitchen.day_from, Time::constant(6, 30, 0, 0));
        assert_eq!(cfg.display.units, Units::Imperial);
        assert!(!cfg.display.face);
        assert_eq!(cfg.care.auto_fridge_hours, Some(48.0));
        assert!(!cfg.agents.enabled && cfg.agents.shared && !cfg.agents.gifts);
        assert_eq!(cfg.kitchen.celsius, 21.0, "absent keys keep defaults");
    }

    #[test]
    fn rejects_nonsense() {
        assert!(Config::parse("[kitchen]\ncelsius = 400").is_err());
        assert!(Config::parse("[kitchen]\nmode = \"oven\"").is_err());
        assert!(Config::parse("[care]\nauto_fridge_hours = -1").is_err());
    }

    #[test]
    fn env_from_config() {
        let mut cfg = Config::default();
        let at: Timestamp = "2026-07-01T12:00:00Z".parse().unwrap();
        let utc = TimeZone::UTC;
        let e = cfg.env_for(&Actor::Human, &utc, at);
        assert_eq!(e.kitchen, Kitchen::Fixed { celsius: 21.0 });
        assert_eq!(
            e.policy,
            Policy::Human {
                auto_fridge_hours: None
            }
        );
        assert_eq!(
            cfg.env_for(&Actor::Agent("x".into()), &utc, at).policy,
            Policy::Agent
        );

        cfg.kitchen.mode = KitchenMode::DayNight;
        let plus2 = TimeZone::fixed(jiff::tz::offset(2));
        match cfg.env_for(&Actor::Human, &plus2, at).kitchen {
            Kitchen::DayNight {
                day_from_utc_min,
                night_from_utc_min,
                ..
            } => {
                assert_eq!(day_from_utc_min, 5 * 60);
                assert_eq!(night_from_utc_min, 20 * 60);
            }
            k => panic!("{k:?}"),
        }
    }
}
