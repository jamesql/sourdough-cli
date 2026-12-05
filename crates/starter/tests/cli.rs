//! Transcript tests of the headless commands against a temp `--home`
//! (05-cli-and-data §1–5): output modes, the JSON envelope and exit codes.
//! These run the real binary on the real clock, so they assert shape and
//! behaviour rather than exact times; `scripted.rs` drives a virtual clock.

use assert_cmd::Command;
use serde_json::Value;
use tempfile::TempDir;

struct Kitchen {
    home: TempDir,
}

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Out {
    fn json(&self) -> Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|e| panic!("not one JSON document ({e}):\n{}", self.stdout))
    }
}

impl Kitchen {
    fn new() -> Kitchen {
        Kitchen {
            home: tempfile::tempdir().unwrap(),
        }
    }

    fn run_env(&self, args: &[&str], env: &[(&str, &str)]) -> Out {
        let mut cmd = Command::cargo_bin("starter").unwrap();
        cmd.arg("--home").arg(self.home.path());
        cmd.args(args);
        cmd.env("TZ", "UTC");
        cmd.env_remove("STARTER_ACTOR");
        cmd.env_remove("STARTER_HOME");
        cmd.env("NO_COLOR", "1");
        for (k, v) in env {
            cmd.env(k, v);
        }
        let o = cmd.output().unwrap();
        Out {
            code: o.status.code().unwrap_or(-1),
            stdout: String::from_utf8(o.stdout).unwrap(),
            stderr: String::from_utf8(o.stderr).unwrap(),
        }
    }

    fn run(&self, args: &[&str]) -> Out {
        self.run_env(args, &[])
    }
}

fn envelope(v: &Value, command: &str, ok: bool) {
    assert_eq!(v["schema"], 1, "{v:#}");
    assert_eq!(v["ok"], ok, "{v:#}");
    assert_eq!(v["command"], command, "{v:#}");
    assert!(v["actor"].is_string(), "{v:#}");
}

#[test]
fn a_whole_first_session() {
    let k = Kitchen::new();

    // Nothing yet: status says so with exit 3; the prompt stays silent.
    let o = k.run(&["status"]);
    assert_eq!(o.code, 3, "{}", o.stderr);
    assert!(o.stdout.is_empty());
    assert!(o.stderr.contains("starter new"));
    let o = k.run(&["status", "--json"]);
    assert_eq!(o.code, 3);
    let v = o.json();
    envelope(&v, "status", false);
    assert_eq!(v["error"]["code"], 3);
    assert_eq!(v["error"]["kind"], "not_found");
    let o = k.run(&["prompt"]);
    assert_eq!((o.code, o.stdout.as_str(), o.stderr.as_str()), (0, "", ""));
    let o = k.run(&["agent", "hint"]);
    assert_eq!((o.code, o.stdout.as_str()), (0, ""));

    // new
    let o = k.run(&["new", "--name", "Clint Yeastwood", "--json"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let v = o.json();
    envelope(&v, "new", true);
    assert_eq!(v["noop"], false);
    assert_eq!(v["starter"]["name"], "Clint Yeastwood");
    assert_eq!(v["starter"]["keeper"], "human");
    assert_eq!(v["starter"]["age_days"], 0);
    assert_eq!(v["starter"]["phase"], "newborn");
    assert!(v["forecast"].is_object());
    assert_eq!(v["due"]["care"], "none");

    // status in three modes
    let o = k.run(&["status"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.starts_with("Clint Yeastwood"), "{}", o.stdout);
    assert!(o.stdout.contains("Next danger:"), "{}", o.stdout);
    assert!(!o.stdout.contains('\x1b'), "no colour off a TTY");
    let o = k.run(&["status", "--text"]);
    assert_eq!(o.code, 0);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(lines[0], "Clint Yeastwood, day 0, on the counter.");
    assert!(lines.last().unwrap().starts_with("Ready to bake:"));
    let o = k.run(&["status", "--json"]);
    let v = o.json();
    envelope(&v, "status", true);
    for key in [
        "name",
        "keeper",
        "age_days",
        "storage",
        "phase",
        "mood",
        "rise",
        "hooch",
        "ready_to_bake",
        "fed_at",
        "streak_days",
        "smell",
        "description",
    ] {
        assert!(v["starter"].get(key).is_some(), "starter.{key} missing");
    }
    for key in ["peak_at", "hungry_at", "spoiling_at", "dies_at"] {
        assert!(v["forecast"].get(key).is_some(), "forecast.{key} missing");
    }
    assert!(
        v["starter"].get("yeast").is_none(),
        "hidden state stays hidden"
    );

    // feed, then feed again within 20 minutes: a successful no-op
    let o = k.run(&["feed"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.starts_with("Fed Clint Yeastwood 1:1:1"),
        "{}",
        o.stdout
    );
    let o = k.run(&["feed", "--json"]);
    assert_eq!(o.code, 0);
    let v = o.json();
    envelope(&v, "feed", true);
    assert_eq!(v["noop"], true);
    assert_eq!(v["noop_reason"]["code"], "already_fed");
    assert_eq!(v["starter"]["feeds"], 1);
    let o = k.run(&["feed", "--text"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("that counts"), "{}", o.stdout);

    // journal add, in all three modes
    let o = k.run(&["journal", "add", "Mixed it at the kitchen table."]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("journal"));
    let o = k.run(&["journal", "add", "--json", "Second note."]);
    let v = o.json();
    envelope(&v, "journal add", true);
    assert_eq!(v["entry"]["text"], "Second note.");
    assert_eq!(v["entry"]["actor"], "human");
    let o = k.run(&["journal", "add", "--text", "Third."]);
    assert_eq!(o.code, 0);
    // a fourth today is a no-op, not an error
    let o = k.run(&["journal", "add", "--json", "Fourth."]);
    assert_eq!(o.code, 0);
    let v = o.json();
    assert_eq!(v["noop"], true);
    assert_eq!(v["noop_reason"]["code"], "journal_daily_limit");
    let o = k.run(&["journal", "--json"]);
    assert_eq!(o.json()["entries"].as_array().unwrap().len(), 3);
    let o = k.run(&["journal", "--text"]);
    assert!(o.stdout.contains("Mixed it at the kitchen table."));

    // prompt: one ASCII line
    let o = k.run(&["prompt"]);
    assert_eq!(o.code, 0);
    let line = o.stdout.trim_end();
    assert!(line.starts_with("clint: "), "{line}");
    assert!(line.is_ascii());
    assert_eq!(o.stdout.lines().count(), 1);
    let o = k.run(&["prompt", "--glyphs", "unicode"]);
    assert!(o.stdout.starts_with('\u{25cf}'));
    let o = k.run(&["prompt", "--format", "tmux"]);
    assert!(o.stdout.starts_with("#[fg=colour"), "{}", o.stdout);
    let o = k.run(&["prompt", "--quiet-until", "hungry"]);
    assert_eq!((o.code, o.stdout.as_str()), (0, ""));

    // agent hint: just fed, nothing due
    let o = k.run(&["agent", "hint"]);
    assert_eq!((o.code, o.stdout.as_str()), (0, ""));
    let o = k.run(&["agent", "hint", "--json"]);
    let v = o.json();
    envelope(&v, "agent hint", true);
    assert!(v["hint"].is_null());
    let o = k.run(&["agent", "hint", "--text"]);
    assert_eq!((o.code, o.stdout.as_str()), (0, ""));
}

#[test]
fn care_actions_and_their_refusals() {
    let k = Kitchen::new();
    k.run(&["new", "--name", "Doughbert", "--flour", "rye"]);
    // An unfed paste cannot be dried, and there is no hooch to pour.
    let o = k.run(&["dry", "--json"]);
    assert_eq!(o.code, 4, "{}", o.stdout);
    assert_eq!(o.json()["error"]["kind"], "too_young");
    let o = k.run(&["pour"]);
    assert_eq!(o.code, 4);
    assert!(o.stderr.contains("no hooch"), "{}", o.stderr);
    let o = k.run(&["stir"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.starts_with("Stirred Doughbert"));

    let o = k.run(&["fridge", "--json"]);
    assert_eq!(o.code, 0);
    assert_eq!(o.json()["starter"]["storage"], "fridge");
    let o = k.run(&["fridge", "--json"]);
    assert_eq!(o.code, 0, "moving where it already is is a no-op");
    assert_eq!(o.json()["noop"], true);
    let o = k.run(&["counter"]);
    assert_eq!(o.code, 0);

    // feed with the ratio shorthand, then the next feed defaults to that recipe
    let o = k.run(&["feed", "--keep", "20g", "--ratio", "1:5:5", "--json"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let v = o.json();
    assert_eq!(v["recipe"]["keep_g"], 20.0);
    assert_eq!(v["recipe"]["flour_g"], 100.0);
    assert_eq!(v["recipe"]["ratio"], "1:5:5");
    assert_eq!(v["recipe"]["flour"], "rye");
    let o = k.run(&["feed", "--json"]);
    assert_eq!(o.json()["recipe"]["ratio"], "1:5:5");

    let o = k.run(&["discard"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let o = k.run(&["discard", "--keep", "0"]);
    assert_eq!(o.code, 2, "discarding everything needs --yes");

    let o = k.run(&["sync", "--rise", "2x", "--hours", "5", "--json"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let o = k.run(&["sync"]);
    assert_eq!(o.code, 2);

    let o = k.run(&["kitchen", "--temp", "19", "--json"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(o.json()["kitchen"]["celsius"], 19.0);
    let o = k.run(&["kitchen", "--text"]);
    assert!(o.stdout.contains("19 C"), "{}", o.stdout);

    let o = k.run(&["name", "Doughbert II"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("now called Doughbert II"));
}

#[test]
fn starters_gifts_and_the_memorial() {
    let k = Kitchen::new();
    k.run(&["new", "--name", "Bread Pitt"]);
    k.run(&["new", "--name", "Rye-an Gosling", "--flour", "rye"]);
    let o = k.run(&["list", "--json"]);
    let v = o.json();
    let starters = v["starters"].as_array().unwrap();
    assert_eq!(starters.len(), 2);
    assert_eq!(starters[1]["active"], true);
    let o = k.run(&["switch", "bread pitt"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let o = k.run(&["status", "--json"]);
    assert_eq!(o.json()["starter"]["name"], "Bread Pitt");
    let o = k.run(&["switch", "nobody"]);
    assert_eq!(o.code, 3);

    let o = k.run(&["gift", "--text"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let code = o.stdout.trim().to_string();
    assert!(code.starts_with("SD1-"), "{code}");
    let o = k.run(&["adopt", &code, "--json"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(o.json()["starter"]["name"], "Bread Pitt II");
    let o = k.run(&["adopt", "SD1-NOPE"]);
    assert_eq!(o.code, 2);

    let o = k.run(&["memorial"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("empty"));
    let o = k.run(&["memorial", "--bury", "--yes"]);
    assert_eq!(o.code, 4, "a living starter cannot be buried");
    let o = k.run(&["revive", "--from-flakes", "nothing"]);
    assert_eq!(o.code, 3);
    let o = k.run(&["--starter", "Nobody", "status"]);
    assert_eq!(o.code, 3);
}

#[test]
fn agents_keep_their_own_and_only_look_at_ours() {
    let k = Kitchen::new();
    k.run(&["new", "--name", "Clint Yeastwood"]);
    let o = k.run(&[
        "new",
        "--as",
        "agent:claude-code",
        "--name",
        "Crumbelina",
        "--json",
    ]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let v = o.json();
    assert_eq!(v["actor"], "agent:claude-code");
    assert_eq!(v["starter"]["keeper"], "agent:claude-code");
    // The agent's own active starter, not the human's.
    let o = k.run_env(
        &["status", "--json"],
        &[("STARTER_ACTOR", "agent:claude-code")],
    );
    assert_eq!(o.json()["starter"]["name"], "Crumbelina");
    let o = k.run(&["status", "--json"]);
    assert_eq!(o.json()["starter"]["name"], "Clint Yeastwood");
    // A second starter for the same agent is a no-op.
    let o = k.run(&[
        "new",
        "--as",
        "agent:claude-code",
        "--name",
        "Another",
        "--json",
    ]);
    assert_eq!(o.code, 0);
    assert_eq!(o.json()["noop"], true);
    // Looking at the human's starter is fine; feeding it is not permitted.
    let o = k.run(&[
        "--as",
        "agent:claude-code",
        "--starter",
        "Clint Yeastwood",
        "status",
    ]);
    assert_eq!(o.code, 0);
    let o = k.run(&[
        "--as",
        "agent:claude-code",
        "--starter",
        "Clint Yeastwood",
        "feed",
        "--json",
    ]);
    assert_eq!(o.code, 7);
    assert_eq!(o.json()["error"]["kind"], "not_permitted");
    // Its own, it may feed.
    let o = k.run(&["feed", "--as", "agent:claude-code"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    // agent off stops agent actions; an agent may switch it off but never on.
    let o = k.run(&["agent", "off"]);
    assert_eq!(o.code, 0);
    let o = k.run(&["stir", "--as", "agent:claude-code"]);
    assert_eq!(o.code, 7);
    let o = k.run(&["agent", "on", "--as", "agent:claude-code"]);
    assert_eq!(o.code, 7);
    let o = k.run(&["agent", "on", "--json"]);
    assert_eq!(o.json()["agents"]["enabled"], true);
    let o = k.run(&["--as", "robot", "status"]);
    assert_eq!(o.code, 2);
}

#[test]
fn usage_guide_schema_and_completions() {
    let k = Kitchen::new();
    let o = k.run(&["feed", "--ratio", "lots"]);
    assert_eq!(o.code, 2);
    let o = k.run(&["frobnicate", "--json"]);
    assert_eq!(o.code, 2);
    let v = o.json();
    assert_eq!(v["ok"], false);
    assert_eq!(v["error"]["code"], 2);
    let o = k.run(&["--help"]);
    assert_eq!(o.code, 0);
    let o = k.run(&["prompt", "--help"]);
    assert!(o.stdout.contains("[custom.starter]"));

    let o = k.run(&["agent", "guide"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("Keeping a sourdough starter"));
    assert_eq!(o.stdout, include_str!("../../../agents/AGENTS.md"));
    let o = k.run(&["agent", "guide", "--json"]);
    assert!(o.json()["guide"].as_str().unwrap().contains("The one rule"));

    let o = k.run(&["schema"]);
    assert_eq!(o.code, 0);
    let v: Value = serde_json::from_str(&o.stdout).unwrap();
    assert!(v["$defs"]["envelope"].is_object());
    let o = k.run(&["schema", "--json"]);
    assert!(o.json()["schemas"]["commands"]["status"].is_object());

    let o = k.run(&["completions", "bash"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("starter"));
    let o = k.run(&["doctor", "--json"]);
    assert_eq!(o.code, 0);
    let v = o.json();
    assert_eq!(v["command"], "doctor");
    assert!(v["color"].is_string());

    // No subcommand off a TTY behaves as status.
    let o = k.run(&[]);
    assert_eq!(o.code, 3);
    k.run(&["new", "--name", "Carol"]);
    let o = k.run(&["--text"]);
    assert!(o.stdout.starts_with("Carol, day 0"), "{}", o.stdout);
    let o = k.run(&["--quiet", "stir"]);
    assert_eq!((o.code, o.stdout.as_str()), (0, ""));
}

#[test]
fn an_unwritable_save_is_exit_8_and_the_hint_stays_quiet() {
    let k = Kitchen::new();
    k.run(&["new", "--name", "Carol"]);
    // A newer save format than this binary understands is refused, not damaged.
    let dir = k.home.path().join("starters");
    let file = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "json"))
        .unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["version"] = Value::from(999);
    std::fs::write(&file, serde_json::to_string(&v).unwrap()).unwrap();
    let o = k.run(&["status", "--json"]);
    assert_eq!(o.code, 8);
    assert_eq!(o.json()["error"]["kind"], "save_too_new");
    let o = k.run(&["agent", "hint"]);
    assert_eq!((o.code, o.stdout.as_str(), o.stderr.as_str()), (0, "", ""));
    let o = k.run(&["prompt"]);
    assert_eq!(o.stdout, "");
}

#[test]
fn agent_setup_prints_and_only_installs_with_yes() {
    let k = Kitchen::new();
    let fake = tempfile::tempdir().unwrap();
    let home = fake.path().to_str().unwrap();
    let env = [("HOME", home), ("USERPROFILE", home), ("CODEX_HOME", "")];
    let claude = fake.path().join(".claude");

    let o = k.run_env(&["agent", "setup", "claude-code"], &env);
    assert_eq!(o.code, 0, "{}", o.stderr);
    for want in [
        "CLAUDE.md",
        "settings.json",
        "SessionStart",
        "starter agent hint --as agent:claude-code",
        "--as agent:claude-code",
        "only printed",
    ] {
        assert!(o.stdout.contains(want), "{want}:\n{}", o.stdout);
    }
    assert!(!claude.exists(), "printing writes nothing");

    let o = k.run_env(&["agent", "setup", "claude-code", "--install"], &env);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("add --yes"), "{}", o.stdout);
    assert!(!claude.exists(), "--install alone writes nothing");

    // An existing settings file keeps what it had.
    std::fs::create_dir_all(&claude).unwrap();
    std::fs::write(claude.join("settings.json"), r#"{"theme": "dark"}"#).unwrap();
    let o = k.run_env(
        &["agent", "setup", "claude-code", "--install", "--yes"],
        &env,
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("Done."), "{}", o.stdout);
    let md = std::fs::read_to_string(claude.join("CLAUDE.md")).unwrap();
    assert!(
        md.contains("starter status --as agent:claude-code --text"),
        "{md}"
    );
    let settings: Value =
        serde_json::from_str(&std::fs::read_to_string(claude.join("settings.json")).unwrap())
            .unwrap();
    assert_eq!(settings["theme"], "dark");
    assert_eq!(
        settings["hooks"]["SessionStart"][0]["hooks"][0]["command"],
        "starter agent hint --as agent:claude-code"
    );
    assert!(
        claude.join("settings.json.before-starter").exists(),
        "a backup"
    );
    let again = k.run_env(
        &["agent", "setup", "claude-code", "--install", "--yes"],
        &env,
    );
    assert!(
        again.stdout.contains("Already installed"),
        "{}",
        again.stdout
    );

    // Gemini reads JSON from its hook; Cursor's hook is not relied on.
    let o = k.run_env(&["agent", "setup", "gemini"], &env);
    assert!(o.stdout.contains("--for gemini"), "{}", o.stdout);
    assert!(o.stdout.contains("GEMINI.md"));
    let o = k.run_env(&["agent", "setup", "cursor", "--json"], &env);
    let v = o.json();
    envelope(&v, "agent setup", true);
    assert!(v["setup"]["hook"].is_null());
    assert!(
        v["setup"]["instructions"]["place"]
            .as_str()
            .unwrap()
            .contains("User Rules")
    );
    assert!(
        v["setup"]["notes"][0]
            .as_str()
            .unwrap()
            .contains("unreliable")
    );
    let o = k.run_env(&["agent", "setup", "codex"], &env);
    assert!(o.stdout.contains("[[hooks.SessionStart]]"), "{}", o.stdout);
    assert!(o.stdout.contains("AGENTS.md"));
}

#[test]
fn bake_breadbox_card_and_loaf_before_there_is_anything() {
    let k = Kitchen::new();
    let o = k.run(&["bake", "status"]);
    assert_eq!(o.code, 3, "no starter yet");
    let o = k.run(&["bake", "--recipe"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("500 g"), "{}", o.stdout);
    assert!(o.stdout.contains("Timeline at 21"), "{}", o.stdout);
    let o = k.run(&["bake", "--recipe", "--hydration", "200"]);
    assert_eq!(o.code, 2);
    k.run(&["new", "--name", "Clint Yeastwood"]);
    let o = k.run(&["bake", "start", "--json"]);
    assert_eq!(o.code, 4);
    let v = o.json();
    envelope(&v, "bake start", false);
    assert_eq!(v["error"]["kind"], "not_ready");
    let o = k.run(&["bake", "--json"]);
    assert_eq!(o.code, 0);
    assert!(o.json()["bake"].is_null());
    let o = k.run(&["breadbox"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("empty"), "{}", o.stdout);
    assert_eq!(k.run(&["card"]).code, 3);
    assert_eq!(k.run(&["loaf", "SD1-NOPE"]).code, 2);
    let o = k.run(&["timelapse"]);
    assert_eq!(o.code, 4, "needs a terminal: {}", o.stderr);
    assert!(o.stderr.contains("terminal"));
    let o = k.run(&["timelapse", "--speed", "fast"]);
    assert_eq!(o.code, 2);
}
