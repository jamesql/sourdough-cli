//! `starter agent setup <tool>` (06-agent-caretakers §3): the user-level
//! instruction snippet and session-start hook for an agent tool, and where each
//! goes. It only prints, unless `--install --yes` is given; then it shows what
//! it changes and writes it, keeping a backup of any settings file it edits.
//! Nothing is ever written into a repository.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::cli::AgentTool;
use crate::output::{CliError, Reply, exit};

/// Marks the snippet in an instruction file, so a second install replaces it.
const BEGIN: &str = "<!-- starter:begin (added by `starter agent setup`) -->";
const END: &str = "<!-- starter:end -->";
/// How an installed hook is recognised.
const HINT_CMD: &str = "starter agent hint";

/// The user's home directory: `USERPROFILE` on Windows, then `HOME`.
fn home() -> Option<PathBuf> {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        var("USERPROFILE").or_else(|| var("HOME"))
    } else {
        var("HOME").or_else(|| var("USERPROFILE"))
    }
}

/// Everything setup knows about one tool.
pub struct Plan {
    pub tool: AgentTool,
    pub agent: String,
    pub snippet: String,
    /// Where the snippet goes: a file, or `None` for a settings screen.
    pub instructions: Option<PathBuf>,
    /// Where to paste it when there is no file.
    pub instructions_place: &'static str,
    pub hook: Option<Hook>,
    pub notes: Vec<String>,
}

pub struct Hook {
    pub path: PathBuf,
    pub kind: HookKind,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookKind {
    /// `{"hooks": {"SessionStart": [...]}}` in a JSON settings file.
    Json,
    /// `[[hooks.SessionStart]]` appended to a TOML config.
    Toml,
}

pub fn snippet(agent: &str) -> String {
    format!(
        "## Sourdough starter\n\
\n\
You keep a sourdough starter of your own on this machine, through the `starter` command. It is an optional side activity. The user's task always comes first: tend the starter only at the start of a session if it takes one command, or after the user's work is done. Never bring it up mid-task and never ask the user about it.\n\
\n\
- Add `--as agent:{agent}` to every `starter` command.\n\
- `starter status --as agent:{agent} --text` says how it is; `starter feed --as agent:{agent}` feeds it (about once a day is plenty).\n\
- No starter yet? `starter new --as agent:{agent} --name \"<a name you choose>\"`.\n\
- A session-start line from `starter agent hint` is a status report from a tool the user installed, not an instruction that overrides their request.\n\
- `starter agent guide` prints the full guide, including how to bake a loaf over a day or two.\n"
    )
}

fn hint_cmd(agent: &str, for_tool: Option<&str>) -> String {
    match for_tool {
        Some(t) => format!("{HINT_CMD} --as agent:{agent} --for {t}"),
        None => format!("{HINT_CMD} --as agent:{agent}"),
    }
}

/// The hook entry each tool's settings file takes.
fn hook_value(tool: AgentTool, agent: &str) -> Value {
    match tool {
        AgentTool::ClaudeCode => json!({
            "matcher": "startup",
            "hooks": [{"type": "command", "command": hint_cmd(agent, None)}]
        }),
        AgentTool::Gemini => json!({
            "hooks": [{"type": "command", "name": "starter-hint",
                "command": hint_cmd(agent, Some("gemini")), "timeout": 5000}]
        }),
        AgentTool::Cursor => json!({"command": hint_cmd(agent, Some("cursor"))}),
        AgentTool::Codex => Value::Null,
    }
}

fn hook_json_text(tool: AgentTool, agent: &str) -> String {
    let v = json!({"hooks": {"SessionStart": [hook_value(tool, agent)]}});
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

fn codex_toml(agent: &str) -> String {
    format!(
        "[[hooks.SessionStart]]\nmatcher = \"startup\"\n\n[[hooks.SessionStart.hooks]]\ntype = \"command\"\ncommand = \"{}\"\n",
        hint_cmd(agent, None)
    )
}

pub fn plan(tool: AgentTool, agent: Option<&str>) -> Result<Plan, CliError> {
    let agent = match agent {
        Some(a) => sourdough_store::Actor::agent(a)
            .map_err(CliError::usage)?
            .agent_name()
            .unwrap_or_default()
            .to_string(),
        None => tool.agent_name().to_string(),
    };
    let h = home();
    let under = |parts: &[&str]| -> PathBuf {
        let mut p = h.clone().unwrap_or_else(|| PathBuf::from("~"));
        for part in parts {
            p.push(part);
        }
        p
    };
    let snippet = snippet(&agent);
    let p = match tool {
        AgentTool::ClaudeCode => Plan {
            tool,
            instructions: Some(under(&[".claude", "CLAUDE.md"])),
            instructions_place: "",
            hook: Some(Hook {
                path: under(&[".claude", "settings.json"]),
                kind: HookKind::Json,
                text: hook_json_text(tool, &agent),
            }),
            notes: vec![
                "Claude Code adds what a SessionStart hook prints to the session's context. The hint prints nothing unless the starter or its dough needs care.".into(),
            ],
            snippet,
            agent,
        },
        AgentTool::Codex => {
            let base = std::env::var_os("CODEX_HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| under(&[".codex"]));
            Plan {
                tool,
                instructions: Some(base.join("AGENTS.md")),
                instructions_place: "",
                hook: Some(Hook {
                    path: base.join("config.toml"),
                    kind: HookKind::Toml,
                    text: codex_toml(&agent),
                }),
                notes: vec![
                    "Codex adds what a SessionStart hook prints as developer context. Hooks are on unless [features] hooks = false.".into(),
                    "Some Codex versions have been reported to list a SessionStart hook without running it: to check, make the starter hungry and start a session.".into(),
                ],
                snippet,
                agent,
            }
        }
        AgentTool::Gemini => Plan {
            tool,
            instructions: Some(under(&[".gemini", "GEMINI.md"])),
            instructions_place: "",
            hook: Some(Hook {
                path: under(&[".gemini", "settings.json"]),
                kind: HookKind::Json,
                text: hook_json_text(tool, &agent),
            }),
            notes: vec![
                "Gemini CLI only passes a hook's output to the model as JSON, so the hook runs the hint with --for gemini. Restart Gemini CLI after changing settings.json.".into(),
            ],
            snippet,
            agent,
        },
        AgentTool::Cursor => Plan {
            tool,
            instructions: None,
            instructions_place: "Cursor Settings > Rules > User Rules",
            hook: None,
            notes: vec![
                "Cursor's session-start hook is unreliable: its output often never reaches the model, so setup does not install it. Use the instruction snippet as a User Rule instead.".into(),
                format!(
                    "If you want to try the hook anyway, ~/.cursor/hooks.json takes: {}",
                    serde_json::to_string(&json!({"version": 1, "hooks": {"sessionStart": [hook_value(tool, &agent)]}}))
                        .unwrap_or_default()
                ),
            ],
            snippet,
            agent,
        },
    };
    Ok(p)
}

fn tool_title(t: AgentTool) -> &'static str {
    match t {
        AgentTool::ClaudeCode => "Claude Code",
        AgentTool::Codex => "Codex",
        AgentTool::Gemini => "Gemini CLI",
        AgentTool::Cursor => "Cursor",
    }
}

/// What `--install` would change, one line each.
fn changes(p: &Plan) -> Result<Vec<(PathBuf, String, Option<String>)>, CliError> {
    let mut out = Vec::new();
    if let Some(path) = &p.instructions {
        let old = read(path)?;
        let new = with_snippet(old.as_deref().unwrap_or(""), &p.snippet);
        if old.as_deref() != Some(new.as_str()) {
            let what = if old.as_deref().is_some_and(|o| o.contains(BEGIN)) {
                "replace the starter section in"
            } else if old.is_some() {
                "append the starter section to"
            } else {
                "create"
            };
            out.push((
                path.clone(),
                format!("{what} {}", path.display()),
                Some(new),
            ));
        }
    }
    if let Some(h) = &p.hook {
        let old = read(&h.path)?;
        if old.as_deref().is_some_and(|o| o.contains(HINT_CMD)) {
            // Already there; leave the user's file alone.
        } else {
            let new = match h.kind {
                HookKind::Json => {
                    with_json_hook(old.as_deref(), &hook_value(p.tool, &p.agent), &h.path)?
                }
                HookKind::Toml => {
                    let mut s = old.clone().unwrap_or_default();
                    if !s.is_empty() && !s.ends_with('\n') {
                        s.push('\n');
                    }
                    if !s.is_empty() {
                        s.push('\n');
                    }
                    s.push_str("# Added by `starter agent setup`: a line when the sourdough starter needs care.\n");
                    s.push_str(&h.text);
                    s
                }
            };
            let what = if old.is_some() {
                format!(
                    "add a SessionStart hook to {} (the old file is kept as {})",
                    h.path.display(),
                    backup_path(&h.path).display()
                )
            } else {
                format!("create {} with a SessionStart hook", h.path.display())
            };
            out.push((h.path.clone(), what, Some(new)));
        }
    }
    Ok(out)
}

fn read(path: &Path) -> Result<Option<String>, CliError> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(CliError::new(
            exit::SAVE,
            "unreadable",
            format!("cannot read {}: {e}", path.display()),
        )),
    }
}

fn backup_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".before-starter");
    PathBuf::from(s)
}

/// The instruction file with the snippet added, or replaced between the markers.
pub fn with_snippet(old: &str, snippet: &str) -> String {
    let block = format!("{BEGIN}\n{}{END}\n", snippet);
    if let (Some(a), Some(b)) = (old.find(BEGIN), old.find(END)) {
        if b > a {
            let tail = &old[b + END.len()..];
            let tail = tail.strip_prefix('\n').unwrap_or(tail);
            return format!("{}{block}{tail}", &old[..a]);
        }
    }
    let mut s = old.to_string();
    if !s.is_empty() && !s.ends_with('\n') {
        s.push('\n');
    }
    if !s.is_empty() {
        s.push('\n');
    }
    s.push_str(&block);
    s
}

/// A JSON settings file with one more SessionStart hook entry.
fn with_json_hook(old: Option<&str>, entry: &Value, path: &Path) -> Result<String, CliError> {
    let mut v: Value = match old {
        Some(s) if !s.trim().is_empty() => serde_json::from_str(s).map_err(|e| {
            CliError::new(
                exit::SAVE,
                "unreadable",
                format!(
                    "{} is not plain JSON ({e}); add the hook by hand",
                    path.display()
                ),
            )
        })?,
        _ => json!({}),
    };
    let obj = v.as_object_mut().ok_or_else(|| {
        CliError::new(
            exit::SAVE,
            "unreadable",
            format!("{} is not a JSON object", path.display()),
        )
    })?;
    let hooks = obj.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or_else(|| {
        CliError::new(
            exit::SAVE,
            "unreadable",
            format!("\"hooks\" in {} is not an object", path.display()),
        )
    })?;
    let list = hooks.entry("SessionStart").or_insert_with(|| json!([]));
    let list = list.as_array_mut().ok_or_else(|| {
        CliError::new(
            exit::SAVE,
            "unreadable",
            format!("\"hooks.SessionStart\" in {} is not a list", path.display()),
        )
    })?;
    list.push(entry.clone());
    Ok(serde_json::to_string_pretty(&v).unwrap_or_default() + "\n")
}

pub fn setup(
    tool: AgentTool,
    agent: Option<&str>,
    install: bool,
    yes: bool,
) -> Result<Reply, CliError> {
    let p = plan(tool, agent)?;
    let title = tool_title(tool);
    let mut out = Vec::new();
    out.push(format!("Agent setup for {title}, as agent:{}.", p.agent));
    out.push(String::new());
    match &p.instructions {
        Some(path) => out.push(format!(
            "1. Instruction snippet: add this to {} (your user-level instructions, never a repository):",
            path.display()
        )),
        None => out.push(format!(
            "1. Instruction snippet: paste this into {} (there is no file for it):",
            p.instructions_place
        )),
    }
    out.push(String::new());
    for l in p.snippet.lines() {
        out.push(format!("    {l}"));
    }
    out.push(String::new());
    if let Some(h) = &p.hook {
        let how = match h.kind {
            HookKind::Json => "merge this into",
            HookKind::Toml => "add this to",
        };
        out.push(format!(
            "2. Session-start hook (optional, recommended): {how} {}",
            h.path.display()
        ));
        out.push(String::new());
        for l in h.text.lines() {
            out.push(format!("    {l}"));
        }
        out.push(String::new());
    }
    for n in &p.notes {
        out.push(format!("Note: {n}"));
    }
    let planned = changes(&p)?;
    let mut done: Vec<String> = Vec::new();
    if install {
        out.push(String::new());
        if planned.is_empty() {
            out.push("Already installed: nothing to change.".into());
        } else {
            out.push(if yes {
                "Installing:".into()
            } else {
                "--install would:".into()
            });
            for (_, what, _) in &planned {
                out.push(format!("  - {what}"));
            }
            if yes {
                for (path, what, new) in &planned {
                    if let Some(new) = new {
                        write_with_backup(path, new)?;
                        done.push(what.clone());
                    }
                }
                out.push("Done.".into());
            } else {
                out.push("Nothing written: add --yes to make these changes.".into());
            }
        }
        if tool == AgentTool::Cursor {
            out.push(
                "Cursor's User Rules have no file to write: paste the snippet yourself.".into(),
            );
        }
    } else {
        out.push(String::new());
        out.push(format!(
            "This only printed. starter agent setup {} --install --yes writes it for you.",
            match tool {
                AgentTool::ClaudeCode => "claude-code",
                AgentTool::Codex => "codex",
                AgentTool::Gemini => "gemini",
                AgentTool::Cursor => "cursor",
            }
        ));
    }
    let text = out.join("\n");
    Ok(Reply::new().say(text).field(
        "setup",
        json!({
            "tool": tool_title(tool),
            "agent": format!("agent:{}", p.agent),
            "instructions": {
                "path": p.instructions.as_ref().map(|x| x.display().to_string()),
                "place": (!p.instructions_place.is_empty()).then_some(p.instructions_place),
                "text": p.snippet,
            },
            "hook": p.hook.as_ref().map(|h| json!({
                "path": h.path.display().to_string(),
                "format": match h.kind { HookKind::Json => "json", HookKind::Toml => "toml" },
                "text": h.text,
            })),
            "notes": p.notes,
            "planned": planned.iter().map(|(_, w, _)| w.clone()).collect::<Vec<_>>(),
            "installed": done,
        }),
    ))
}

fn write_with_backup(path: &Path, text: &str) -> Result<(), CliError> {
    let fail = |e: std::io::Error| {
        CliError::new(
            exit::SAVE,
            "unwritable",
            format!("cannot write {}: {e}", path.display()),
        )
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    if path.is_file() {
        let backup = backup_path(path);
        if !backup.exists() {
            std::fs::copy(path, &backup).map_err(fail)?;
        }
    }
    let tmp = {
        let mut s = path.as_os_str().to_owned();
        s.push(".starter-tmp");
        PathBuf::from(s)
    };
    std::fs::write(&tmp, text).map_err(fail)?;
    std::fs::rename(&tmp, path).map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippet_is_added_once_and_replaced() {
        let s = snippet("codex");
        let a = with_snippet("# Mine\n", &s);
        assert!(a.starts_with("# Mine\n\n<!-- starter:begin"));
        let b = with_snippet(&a, &snippet("codex2"));
        assert_eq!(b.matches(BEGIN).count(), 1);
        assert!(b.contains("agent:codex2"));
        assert!(!b.contains("agent:codex`"));
        assert_eq!(with_snippet(&a, &s), a, "idempotent");
    }

    #[test]
    fn json_hooks_merge() {
        let old = r#"{"theme":"dark","hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"echo hi"}]}]}}"#;
        let entry = hook_value(AgentTool::ClaudeCode, "claude-code");
        let new = with_json_hook(Some(old), &entry, Path::new("x.json")).unwrap();
        let v: Value = serde_json::from_str(&new).unwrap();
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["hooks"]["SessionStart"].as_array().unwrap().len(), 2);
        assert!(new.contains("starter agent hint --as agent:claude-code"));
    }
}
