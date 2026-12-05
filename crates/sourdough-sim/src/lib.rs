//! Sourdough starter simulation. Pure and deterministic: no clock, no I/O.
//! Design: docs/architecture/01-simulation.md
//!
//! ```
//! use jiff::{SignedDuration, Timestamp};
//! use sourdough_sim::*;
//!
//! let born: Timestamp = "2026-12-05T08:00:00Z".parse().unwrap();
//! let env = Env::fixed(21.0);
//! let s = Starter::new(born, &NewStarter::king_arthur(7, FlourMix::WHOLEMEAL));
//! let s = advance(&s, born + SignedDuration::from_hours(24), &env);
//! let (s, _) = apply(&s, s.as_of, Action::feed_ratio(50.0, 1.0, FlourMix::WHOLEMEAL), &env);
//! let o = observe(&s, &env);
//! assert!(o.rise >= 1.0);
//! ```

pub mod describe;
pub mod env;
pub mod forecast;
pub mod genome;
pub mod loaf;
pub mod model;
pub mod observation;
pub mod observe;
pub mod scenario;
pub mod sim;
pub mod state;

pub use describe::{DescribeContext, describe};
pub use env::{Env, Kitchen, Policy};
pub use forecast::{Forecast, PhaseChange, forecast};
pub use genome::{FlourMix, Genome, Lineage, Personality, Traits};
pub use loaf::*;
pub use observation::*;
pub use observe::{observe, phase};
pub use sim::{
    Action, FlakeJar, LevainSnapshot, Observed, Outcome, Place, Refusal, advance, apply,
};
pub use state::{CareRecord, Cycle, NewStarter, Starter, State};
