//! `starter prompt`: one line for a shell prompt (05-cli-and-data §5).
//!
//! Its own fast path: read the active pointer and one snapshot, fast-forward
//! in memory, print, exit. No lock, no write, no terminal queries, no config,
//! no time zone lookup. Prints nothing (and exits 0) when there is no starter.
//! Never prints to stderr: a prompt that complains on every draw is worse than
//! a prompt that says nothing.

use std::io::Write;
use std::path::Path;

use jiff::Timestamp;
use sourdough_sim::{Phase, Storage, forecast, observe};
use sourdough_store::{Actor, Store};

use crate::cli::{Glyphs, PromptArgs, PromptFormat, QuietUntil};
use crate::copy;
use crate::due::{self, Care, Reason};

/// Escalation level, in rising order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Fine,
    Hungry,
    Hooch,
    NeedsYou,
}

/// Builds the line, or `None` when there is nothing to print.
pub fn line(
    home: Option<&Path>,
    actor: &Actor,
    starter: Option<&str>,
    args: &PromptArgs,
    now: Timestamp,
) -> Result<Option<String>, sourdough_store::StoreError> {
    let store = Store::open(home)?;
    let file = match starter {
        Some(name) => store.load(name, now)?,
        None => match store.load_active(actor, now)? {
            Some(f) => f,
            None => return Ok(None),
        },
    };
    let obs = observe(&file.starter, &file.env);
    let due = due::due(&file, &obs, now);
    let level = match (due.care, due.reason) {
        (Care::Dead | Care::Urgent, _) => Level::NeedsYou,
        (_, Some(Reason::Hooch)) => Level::Hooch,
        (Care::Feed, _) => Level::Hungry,
        _ => Level::Fine,
    };
    if let Some(q) = args.quiet_until {
        let min = match q {
            QuietUntil::Hungry => Level::Hungry,
            QuietUntil::Hooch => Level::Hooch,
            QuietUntil::NeedsYou => Level::NeedsYou,
        };
        if level < min {
            return Ok(None);
        }
    }

    let first = file.name.split_whitespace().next().unwrap_or("");
    let mut name: String = first
        .chars()
        .filter(|c| args.glyphs == Glyphs::Unicode || c.is_ascii_graphic())
        .collect::<String>()
        .to_lowercase();
    if name.is_empty() {
        name = copy::PROMPT_FALLBACK_NAME.to_string();
    }

    let mut text = format!("{name}: {}", copy::prompt_word(due.reason, obs.mood));
    if level == Level::Fine {
        match obs.phase {
            Phase::Peak => text.push_str(&format!(", {}", copy::prompt_at_peak())),
            Phase::Rising | Phase::FalseRise => {
                // Only worth a forecast while it is climbing.
                if let Some(p) = forecast(&file.starter, &file.env).peak_at {
                    let secs = p.as_second() - now.as_second();
                    if secs > 0 {
                        let c = copy::duration_compact(secs);
                        text.push_str(&format!(", {}", copy::prompt_peak_in(&c)));
                    }
                }
            }
            _ if obs.storage == Storage::Fridge => {
                text.push_str(&format!(", {}", copy::prompt_chilled()))
            }
            _ => {}
        }
    }

    let unicode = args.glyphs == Glyphs::Unicode;
    let marker = if unicode { "\u{25cf}" } else { "*" };
    // xterm-256 colours: sage, wheat, amber, plum. A single marker changes
    // colour; the rest of the line stays the terminal's own (never a red wall).
    let colour = match level {
        Level::Fine => 108,
        Level::Hungry => 179,
        Level::Hooch => 172,
        Level::NeedsYou => 139,
    };
    let out = match args.format {
        PromptFormat::Plain if unicode => format!("{marker} {text}"),
        PromptFormat::Plain => text,
        PromptFormat::Starship | PromptFormat::Posh => {
            format!("\x1b[38;5;{colour}m{marker}\x1b[39m {text}")
        }
        PromptFormat::Tmux => format!("#[fg=colour{colour}]{marker}#[default] {text}"),
    };
    Ok(Some(out))
}

/// Runs the prompt command and returns the exit code.
pub fn run(
    home: Option<&Path>,
    actor: &Actor,
    starter: Option<&str>,
    args: &PromptArgs,
    now: Timestamp,
) -> i32 {
    match line(home, actor, starter, args, now) {
        Ok(Some(l)) => {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{l}");
            0
        }
        Ok(None) => 0,
        // An explicitly named starter that does not exist is still silent, but says so in the code.
        Err(e) => e.exit_code(),
    }
}
