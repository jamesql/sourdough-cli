//! From `argv` to an exit code: parse, pick the output mode and the actor,
//! then hand off to the prompt fast path, the TUI or a headless command.

use std::io::IsTerminal;

use clap::{CommandFactory, Parser};
use jiff::Timestamp;
use serde_json::Value;
use sourdough_store::{ACTOR_ENV, Actor, Store};

use crate::cli::{Cli, Command, Global};
use crate::clock::SystemClock;
use crate::commands::{self, Ctx};
use crate::output::{self, CliError, Mode, Paint, Printer, exit};

/// Runs the program with the process's arguments and returns the exit code.
pub fn run() -> i32 {
    run_with(std::env::args_os().collect())
}

fn run_with(args: Vec<std::ffi::OsString>) -> i32 {
    let wants_json = args.iter().any(|a| a == "--json");
    let cli = match Cli::try_parse_from(&args) {
        Ok(c) => c,
        Err(e) => return parse_error(e, wants_json),
    };
    let g = cli.global.clone();

    // The prompt runs on every prompt draw: nothing before it but argument parsing.
    if let Some(Command::Prompt(p)) = &cli.command {
        let actor = match actor(&g) {
            Ok(a) => a,
            Err(_) => return exit::USAGE,
        };
        return crate::prompt::run(
            g.home.as_deref(),
            &actor,
            g.starter.as_deref(),
            p,
            Timestamp::now(),
        );
    }

    let mode = if g.json {
        Mode::Json
    } else if g.text {
        Mode::Text
    } else {
        Mode::Human
    };
    let command_name = cli.command.as_ref().map(Command::name).unwrap_or("status");
    let fail = |e: CliError, actor: &str| {
        Printer {
            mode,
            quiet: g.quiet,
            command: command_name.to_string(),
            actor: actor.to_string(),
        }
        .finish(Err(e))
    };

    let actor = match actor(&g) {
        Ok(a) => a,
        Err(msg) => return fail(CliError::usage(msg), "human"),
    };

    match &cli.command {
        Some(Command::Completions { shell }) => {
            let mut cmd = Cli::command();
            clap_complete::generate(*shell, &mut cmd, "starter", &mut std::io::stdout());
            return exit::OK;
        }
        Some(Command::Doctor) => return doctor(mode, &actor),
        Some(Command::Timelapse(t)) => return crate::timelapse::run_cli(t, mode),
        Some(Command::Agent {
            cmd: crate::cli::AgentCmd::Guide,
        }) if mode != Mode::Json => {
            // The guide needs no save directory at all.
            if !g.quiet {
                print!("{}", commands::AGENTS_GUIDE);
            }
            return exit::OK;
        }
        _ => {}
    }

    let store = match Store::open(g.home.as_deref()) {
        Ok(s) => s,
        Err(e) => return fail(e.into(), &actor.to_string()),
    };

    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if cli.command.is_none() && mode == Mode::Human && interactive {
        return crate::tui::run(store, actor, g.starter.clone());
    }

    let ctx = Ctx {
        store,
        actor: actor.clone(),
        global: g.clone(),
        mode,
        paint: Paint {
            on: mode == Mode::Human && output::color_enabled(),
        },
        clock: Box::new(SystemClock),
    };
    let status = Command::Status { debug: false };
    let cmd = cli.command.as_ref().unwrap_or(&status);
    let res = commands::run(&ctx, cmd);
    Printer {
        mode,
        quiet: g.quiet,
        command: command_name.to_string(),
        actor: actor.to_string(),
    }
    .finish(res)
}

/// `--as`, then `STARTER_ACTOR`, then the human.
pub fn actor(g: &Global) -> Result<Actor, String> {
    if let Some(a) = &g.actor {
        return a.parse();
    }
    match std::env::var(ACTOR_ENV) {
        Ok(v) if !v.trim().is_empty() => v.parse(),
        _ => Ok(Actor::Human),
    }
}

fn parse_error(e: clap::Error, json: bool) -> i32 {
    use clap::error::ErrorKind;
    match e.kind() {
        ErrorKind::DisplayHelp
        | ErrorKind::DisplayVersion
        | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            let _ = e.print();
            exit::OK
        }
        _ => {
            if json {
                let msg = e.kind().to_string();
                let detail = e.render().to_string();
                let first = detail
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or(&msg)
                    .trim_start_matches("error: ")
                    .to_string();
                let v = serde_json::json!({
                    "schema": output::SCHEMA,
                    "ok": false,
                    "command": Value::Null,
                    "actor": Value::Null,
                    "error": {"code": exit::USAGE, "kind": "usage", "message": first, "hint": "starter --help lists the commands"},
                });
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            }
            let _ = e.print();
            exit::USAGE
        }
    }
}

fn doctor(mode: Mode, actor: &Actor) -> i32 {
    let detect = crate::detect::Detect::probe();
    if mode == Mode::Json {
        let mut env = serde_json::Map::new();
        env.insert("schema".into(), output::SCHEMA.into());
        env.insert("ok".into(), true.into());
        env.insert("command".into(), "doctor".into());
        env.insert("noop".into(), false.into());
        env.insert("actor".into(), actor.to_string().into());
        if let Ok(Value::Object(m)) = serde_json::to_value(&detect) {
            env.extend(m);
        }
        env.insert(
            "caps".into(),
            serde_json::json!(crate::tui::caps_name(&crate::tui::caps_from(&detect))),
        );
        println!(
            "{}",
            serde_json::to_string_pretty(&Value::Object(env)).unwrap_or_default()
        );
        return exit::OK;
    }
    let draw_card = detect.stdout_tty && mode == Mode::Human;
    match crate::doctor::print_report(&detect, draw_card) {
        Ok(()) => exit::OK,
        Err(e) => {
            eprintln!("starter doctor: {e}");
            exit::UNEXPECTED
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_flag_parses() {
        let g = Global {
            actor: Some("agent:Codex".into()),
            ..Global::default()
        };
        assert_eq!(actor(&g).unwrap(), Actor::Agent("codex".into()));
        let g = Global {
            actor: Some("robot".into()),
            ..Global::default()
        };
        assert!(actor(&g).is_err());
    }
}
