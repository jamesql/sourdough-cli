//! The `starter` binary as a library: the command line, the headless
//! commands, the prompt fast path and the full-screen kitchen.
//!
//! Design: docs/architecture/03-tui.md, 05-cli-and-data.md and
//! 06-agent-caretakers.md.
//!
//! Where things go:
//! - a headless command: a variant in `cli::Command`, a function in `commands`
//!   returning a `Reply`, and its JSON shape in `schema`;
//! - a TUI screen: a variant in `tui::Screen`, its keys in `tui::update`, its
//!   drawing in `tui::view`;
//! - words: `copy`, always.

pub mod agentsetup;
pub mod bakecmd;
pub mod bakeinfo;
pub mod card;
pub mod cli;
pub mod clock;
pub mod commands;
pub mod copy;
pub mod detect;
pub mod doctor;
pub mod due;
pub mod loafcmd;
pub mod output;
pub mod prompt;
pub mod recipe;
pub mod report;
pub mod schema;
pub mod timelapse;
pub mod tui;

mod entry;

pub use entry::run;
