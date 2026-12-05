//! The kitchen the starter lives in and who looks after it.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::observation::Storage;

/// Kitchen temperature as the keeper reports it (01-simulation §1, "Real inputs").
/// There is no invented seasonal drift. A keeper who logs readings over time
/// is modelled by calling `advance` up to each change with the old `Env` and
/// continuing with the new one; `advance` composes exactly, so this is lossless.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Kitchen {
    Fixed {
        celsius: f64,
    },
    /// A day temperature and a night temperature. The switch times are minutes
    /// after midnight **UTC**; the caller converts the keeper's local schedule,
    /// because this crate never looks at local time.
    DayNight {
        day_c: f64,
        night_c: f64,
        day_from_utc_min: u16,
        night_from_utc_min: u16,
    },
}

impl Kitchen {
    pub fn celsius_at(&self, t: Timestamp) -> f64 {
        match *self {
            Kitchen::Fixed { celsius } => celsius,
            Kitchen::DayNight {
                day_c,
                night_c,
                day_from_utc_min,
                night_from_utc_min,
            } => {
                let minute = t.as_second().rem_euclid(86_400) / 60;
                let (d, n) = (
                    i64::from(day_from_utc_min) % 1440,
                    i64::from(night_from_utc_min) % 1440,
                );
                let is_day = if d <= n {
                    minute >= d && minute < n
                } else {
                    minute >= d || minute < n
                };
                if is_day { day_c } else { night_c }
            }
        }
    }
}

/// Who keeps the starter. Changes auto-fridging only (01-simulation §7).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Policy {
    /// A person. `auto_fridge_hours` is the opt-in `care.auto_fridge_hours` setting.
    Human { auto_fridge_hours: Option<f64> },
    /// An agent: the starter goes into the fridge after 36 h with no care (D16).
    Agent,
}

/// Hours without care after which an agent-kept starter is moved to the fridge (D16).
pub const AGENT_AUTO_FRIDGE_HOURS: f64 = 36.0;

/// A typical domestic fridge. UK Food Standards Agency and USDA both advise 5 °C or
/// below; 4 °C is the usual figure in starter guides.
pub const DEFAULT_FRIDGE_C: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Env {
    pub kitchen: Kitchen,
    pub fridge_c: f64,
    pub policy: Policy,
}

impl Env {
    /// A human-kept starter in a kitchen held at one temperature.
    pub fn fixed(celsius: f64) -> Env {
        Env {
            kitchen: Kitchen::Fixed { celsius },
            fridge_c: DEFAULT_FRIDGE_C,
            policy: Policy::Human {
                auto_fridge_hours: None,
            },
        }
    }

    pub fn with_policy(mut self, policy: Policy) -> Env {
        self.policy = policy;
        self
    }

    /// Hours without care before an automatic move to the fridge, if enabled.
    pub fn auto_fridge_hours(&self) -> Option<f64> {
        match self.policy {
            Policy::Agent => Some(AGENT_AUTO_FRIDGE_HOURS),
            Policy::Human { auto_fridge_hours } => {
                auto_fridge_hours.filter(|h| h.is_finite() && *h > 0.0)
            }
        }
    }

    /// Temperature the starter is at, given where it is kept.
    pub fn celsius(&self, storage: Storage, t: Timestamp) -> f64 {
        match storage {
            Storage::Counter => self.kitchen.celsius_at(t),
            Storage::Fridge => self.fridge_c,
            // Dried flakes are dormant; the value is never used for dynamics.
            Storage::Dried => self.kitchen.celsius_at(t),
        }
    }
}
