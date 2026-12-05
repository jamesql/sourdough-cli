//! The three output modes, the JSON envelope (05-cli-and-data §4) and exit
//! codes (§3).

use std::io::{IsTerminal, Write};

use serde_json::{Map, Value, json};
use sourdough_store::StoreError;

use crate::copy;

/// The envelope's schema number; bumped only on breaking changes.
pub const SCHEMA: u32 = 1;

pub mod exit {
    pub const OK: i32 = 0;
    pub const UNEXPECTED: i32 = 1;
    pub const USAGE: i32 = 2;
    pub const NOT_FOUND: i32 = 3;
    pub const NOT_POSSIBLE: i32 = 4;
    pub const DEAD: i32 = 5;
    pub const LOCKED: i32 = 6;
    pub const NOT_PERMITTED: i32 = 7;
    pub const SAVE: i32 = 8;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Default: human text, coloured only on a TTY without `NO_COLOR`.
    Human,
    /// Plain prose, no colour or art.
    Text,
    /// One JSON document on stdout.
    Json,
}

/// Whether stdout should get colour.
pub fn color_enabled() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
}

/// ANSI styling for human output; a no-op when colour is off.
#[derive(Debug, Clone, Copy)]
pub struct Paint {
    pub on: bool,
}

impl Paint {
    fn wrap(&self, s: &str, code: &str) -> String {
        if self.on {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    pub fn bold(&self, s: &str) -> String {
        self.wrap(s, "1")
    }
    pub fn dim(&self, s: &str) -> String {
        self.wrap(s, "2")
    }
    pub fn accent(&self, s: &str) -> String {
        self.wrap(s, "38;5;179")
    }
    pub fn calm(&self, s: &str) -> String {
        self.wrap(s, "38;5;108")
    }
    pub fn warm(&self, s: &str) -> String {
        self.wrap(s, "38;5;173")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CliError {
    pub code: i32,
    pub kind: String,
    pub message: String,
    pub hint: Option<String>,
}

impl CliError {
    pub fn new(code: i32, kind: &str, message: impl Into<String>) -> CliError {
        CliError {
            code,
            kind: kind.to_string(),
            message: message.into(),
            hint: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> CliError {
        self.hint = Some(hint.into());
        self
    }

    pub fn problem(code: i32, p: copy::Problem) -> CliError {
        CliError {
            code,
            kind: p.kind.to_string(),
            message: p.message,
            hint: p.hint,
        }
    }

    pub fn usage(message: impl Into<String>) -> CliError {
        CliError::new(exit::USAGE, "usage", message)
    }

    pub fn unexpected(e: &dyn std::fmt::Display) -> CliError {
        CliError::new(exit::UNEXPECTED, "unexpected", copy::unexpected(e))
    }

    pub fn json(&self) -> Value {
        json!({
            "code": self.code,
            "kind": self.kind,
            "message": self.message,
            "hint": self.hint,
        })
    }
}

impl From<StoreError> for CliError {
    fn from(e: StoreError) -> CliError {
        let hint = match &e {
            StoreError::NotFound { what, name } if *what == "starter" && name.is_empty() => {
                Some(copy::no_starter_hint().to_string())
            }
            StoreError::Locked { .. } => Some(copy::locked_hint().to_string()),
            _ => None,
        };
        CliError {
            code: e.exit_code(),
            kind: e.kind().to_string(),
            message: e.to_string(),
            hint,
        }
    }
}

impl From<std::io::Error> for CliError {
    fn from(e: std::io::Error) -> CliError {
        CliError::unexpected(&e)
    }
}

/// What a command produced.
#[derive(Debug, Clone, Default)]
pub struct Reply {
    /// Set for a successful no-op: the reason code.
    pub noop: Option<String>,
    /// Extra top-level fields for the JSON envelope.
    pub fields: Map<String, Value>,
    /// `--text` output.
    pub text: String,
    /// Default output.
    pub human: String,
    /// A failure that still carries output (a dead starter's status).
    pub error: Option<CliError>,
}

impl Reply {
    pub fn new() -> Reply {
        Reply::default()
    }

    /// The same words for `--text` and the default mode.
    pub fn say(mut self, s: impl Into<String>) -> Reply {
        let s = s.into();
        self.text = s.clone();
        self.human = s;
        self
    }

    pub fn field(mut self, k: &str, v: Value) -> Reply {
        self.fields.insert(k.to_string(), v);
        self
    }

    pub fn fields(mut self, m: Map<String, Value>) -> Reply {
        self.fields.extend(m);
        self
    }

    pub fn noop(mut self, code: &str) -> Reply {
        self.noop = Some(code.to_string());
        self
    }
}

pub struct Printer {
    pub mode: Mode,
    pub quiet: bool,
    pub command: String,
    pub actor: String,
}

impl Printer {
    fn envelope(&self, ok: bool, noop: Option<&str>) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("schema".into(), json!(SCHEMA));
        m.insert("ok".into(), json!(ok));
        m.insert("command".into(), json!(self.command));
        m.insert("noop".into(), json!(noop.is_some()));
        if let Some(code) = noop {
            m.insert(
                "noop_reason".into(),
                json!({"code": code, "message": copy::noop_reason(code)}),
            );
        }
        m.insert("actor".into(), json!(self.actor));
        m
    }

    fn print_json(&self, v: &Map<String, Value>) {
        let mut out = std::io::stdout().lock();
        let _ = serde_json::to_writer_pretty(&mut out, v);
        let _ = writeln!(out);
    }

    fn print_err(&self, e: &CliError) {
        let mut err = std::io::stderr().lock();
        let _ = writeln!(err, "starter: {}", e.message);
        if let Some(h) = &e.hint {
            let _ = writeln!(err, "  ({h})");
        }
    }

    fn print_body(&self, r: &Reply) {
        if self.quiet {
            return;
        }
        let body = match self.mode {
            Mode::Text => &r.text,
            _ => &r.human,
        };
        if !body.is_empty() {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{}", body.trim_end());
        }
    }

    /// Prints the result and returns the exit code.
    pub fn finish(&self, res: Result<Reply, CliError>) -> i32 {
        match res {
            Ok(r) => {
                let ok = r.error.is_none();
                if self.mode == Mode::Json {
                    let mut env = self.envelope(ok, r.noop.as_deref());
                    if let Some(e) = &r.error {
                        env.insert("error".into(), e.json());
                    }
                    env.extend(r.fields.clone());
                    self.print_json(&env);
                    if let Some(e) = &r.error {
                        self.print_err(e);
                    }
                } else {
                    self.print_body(&r);
                    if let Some(e) = &r.error {
                        self.print_err(e);
                    }
                }
                r.error.map(|e| e.code).unwrap_or(exit::OK)
            }
            Err(e) => {
                if self.mode == Mode::Json {
                    let mut env = self.envelope(false, None);
                    env.remove("noop");
                    env.insert("error".into(), e.json());
                    self.print_json(&env);
                }
                self.print_err(&e);
                e.code
            }
        }
    }
}
