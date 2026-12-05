//! Headless commands driven through the library on a virtual clock, so
//! real-time behaviour (the 20-minute feed window, a day passing, hints and
//! their 6-hour limit, death) can be checked at exact moments.

use std::path::Path;

use clap::Parser;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use sourdough::cli::{Cli, Command, PromptArgs};
use sourdough::clock::VirtualClock;
use sourdough::commands::{self, Ctx};
use sourdough::output::{CliError, Mode, Paint, Reply};
use sourdough_store::{Actor, Store};

const T0: &str = "2026-12-01T08:00:00Z";

fn t0() -> Timestamp {
    T0.parse().unwrap()
}

fn h(n: i64) -> SignedDuration {
    SignedDuration::from_hours(n)
}

fn run(home: &Path, at: Timestamp, args: &[&str]) -> Result<Reply, CliError> {
    let mut argv = vec!["starter"];
    argv.extend_from_slice(args);
    let cli = Cli::try_parse_from(argv).expect("parses");
    let actor = match &cli.global.actor {
        Some(a) => a.parse().unwrap(),
        None => Actor::Human,
    };
    let ctx = Ctx {
        store: Store::open(Some(home))
            .unwrap()
            .with_time_zone(TimeZone::UTC),
        actor,
        global: cli.global.clone(),
        mode: Mode::Json,
        paint: Paint { on: false },
        clock: Box::new(VirtualClock::new(at)),
    };
    let status = Command::Status { debug: false };
    commands::run(&ctx, cli.command.as_ref().unwrap_or(&status))
}

fn ok(home: &Path, at: Timestamp, args: &[&str]) -> Reply {
    let r = run(home, at, args).unwrap_or_else(|e| panic!("{args:?}: {e:?}"));
    assert!(r.error.is_none(), "{args:?}: {:?}", r.error);
    r
}

fn prompt(home: &Path, at: Timestamp, actor: &Actor) -> Option<String> {
    sourdough::prompt::line(Some(home), actor, None, &PromptArgs::default(), at).unwrap()
}

/// Daily 1:1:1 feeds at 08:00 for `days` days after `T0`; returns the last feed time.
fn daily(home: &Path, days: i64, extra: &[&str]) -> Timestamp {
    let mut last = t0();
    for d in 1..=days {
        last = t0() + h(24 * d);
        let mut args = vec!["feed"];
        args.extend_from_slice(extra);
        ok(home, last, &args);
    }
    last
}

#[test]
fn feed_twice_within_twenty_minutes_then_a_day_later() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    ok(home, t0(), &["new", "--name", "Clint Yeastwood"]);
    let fed = ok(home, t0() + h(1), &["feed"]);
    assert!(fed.noop.is_none());
    assert_eq!(fed.fields["starter"]["feeds"], 1);

    let again = ok(home, t0() + h(1) + SignedDuration::from_mins(19), &["feed"]);
    assert_eq!(again.noop.as_deref(), Some("already_fed"));
    assert_eq!(
        again.fields["starter"]["feeds"], 1,
        "a no-op writes nothing"
    );

    let later = ok(home, t0() + h(1) + SignedDuration::from_mins(21), &["feed"]);
    assert!(later.noop.is_none());
    assert_eq!(later.fields["starter"]["feeds"], 2);

    // Close everything, come back tomorrow: it has aged a day.
    let today = ok(home, t0() + h(2), &["status"]);
    let tomorrow = ok(home, t0() + h(26), &["status"]);
    assert_eq!(today.fields["starter"]["age_days"], 0);
    assert_eq!(tomorrow.fields["starter"]["age_days"], 1);
    assert_ne!(
        today.fields["starter"]["description"],
        tomorrow.fields["starter"]["description"]
    );
    assert!(
        tomorrow
            .text
            .starts_with("Clint Yeastwood, day 1, on the counter.")
    );
}

#[test]
fn the_hint_speaks_only_when_care_is_due_and_at_most_every_six_hours() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    ok(home, t0(), &["new", "--name", "Clint Yeastwood"]);
    let last = daily(home, 9, &[]);

    let quiet = ok(home, last + h(2), &["agent", "hint"]);
    assert!(quiet.text.is_empty(), "{}", quiet.text);
    assert!(quiet.fields["hint"].is_null());

    let due = ok(home, last + h(30), &["agent", "hint"]);
    let line = due.text.clone();
    assert!(!line.is_empty(), "hungry after 30 h");
    assert!(line.chars().count() < 200, "{line}");
    assert!(line.contains("Clint Yeastwood"));
    assert!(line.contains("\"starter feed\""), "{line}");
    assert!(!line.contains('\n'));

    let soon = ok(home, last + h(31), &["agent", "hint"]);
    assert!(soon.text.is_empty(), "one hint per 6 hours");
    let after = ok(home, last + h(37), &["agent", "hint"]);
    assert!(!after.text.is_empty(), "still due six hours later");

    // The prompt agrees about what is due.
    let p = prompt(home, last + h(30), &Actor::Human).unwrap();
    assert!(p.contains("hungry") || p.contains("hooch"), "{p}");
    let p = prompt(home, last + h(2), &Actor::Human).unwrap();
    assert!(p.starts_with("clint: "), "{p}");
    assert!(!p.contains("hungry"), "{p}");
}

#[test]
fn an_agent_hint_names_the_agent_and_its_command() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    ok(
        home,
        t0(),
        &["new", "--as", "agent:codex", "--name", "Crumbelina"],
    );
    let last = daily(home, 9, &["--as", "agent:codex"]);
    let r = ok(
        home,
        last + h(30),
        &["agent", "hint", "--as", "agent:codex"],
    );
    assert!(
        r.text.contains("\"starter feed --as agent:codex\""),
        "{}",
        r.text
    );
    assert!(r.text.contains("The user's task comes first."));
    // The human has no starter of its own here: nothing to say.
    let r = ok(home, last + h(30), &["agent", "hint"]);
    assert!(r.text.is_empty());
}

#[test]
fn an_agent_kept_starter_fridges_itself_after_a_day_and_a_half() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    ok(
        home,
        t0(),
        &["new", "--as", "agent:codex", "--name", "Crumbelina"],
    );
    let last = daily(home, 3, &["--as", "agent:codex"]);
    let r = ok(home, last + h(40), &["status", "--as", "agent:codex"]);
    assert_eq!(r.fields["starter"]["storage"], "fridge");
}

#[test]
fn a_dead_starter_says_so_with_exit_5() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    ok(home, t0(), &["new", "--name", "Carol"]);
    let then = t0() + h(24 * 40);
    let status = run(home, then, &["status"]).unwrap();
    assert_eq!(status.error.as_ref().map(|e| e.code), Some(5));
    assert_eq!(status.fields["starter"]["phase"], "dead");
    let fed = run(home, then, &["feed"]).unwrap();
    assert_eq!(fed.error.as_ref().map(|e| e.code), Some(5));
    let hint = ok(home, then, &["agent", "hint"]);
    assert!(hint.text.contains("has died"), "{}", hint.text);
    let p = prompt(home, then, &Actor::Human).unwrap();
    assert!(p.contains("gone"), "{p}");

    // Lay it to rest; the memorial remembers it.
    let buried = ok(
        home,
        then,
        &["memorial", "--bury", "--yes", "--epitaph", "Good bread."],
    );
    assert!(buried.text.contains("laid to rest"));
    let m = ok(home, then, &["memorial"]);
    assert_eq!(m.fields["memorial"][0]["name"], "Carol");
    assert_eq!(m.fields["memorial"][0]["epitaph"], "Good bread.");
    // And the prompt goes quiet again.
    assert_eq!(prompt(home, then, &Actor::Human), None);
}

#[test]
fn drying_flakes_and_reviving_them() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    ok(home, t0(), &["new", "--name", "Levain Garros"]);
    let last = daily(home, 6, &[]);
    let dried = ok(home, last + h(4), &["dry"]);
    assert!(dried.text.contains("ready"), "{}", dried.text);
    let list = ok(home, last + h(5), &["list"]);
    let id = list.fields["flakes"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(list.fields["flakes"][0]["ready"], false);
    let early = run(home, last + h(6), &["revive", "--from-flakes", &id]).unwrap_err();
    assert_eq!(early.code, 4, "flakes take a real day to dry");
    let revived = ok(home, last + h(30), &["revive", "--from-flakes", &id]);
    assert_eq!(revived.fields["starter"]["name"], "Levain Garros (2)");
}

/// Feeds twice a day for `days` days (from T0 + 1 h), then finds the first
/// moment it is ready to bake.
fn ready_to_bake(home: &Path, days: i64, extra: &[&str]) -> Timestamp {
    let mut last = t0();
    for d in 0..days {
        for hh in [1, 13] {
            last = t0() + h(24 * d + hh);
            let mut args = vec!["feed"];
            args.extend_from_slice(extra);
            ok(home, last, &args);
        }
    }
    for m in (0..24 * 60).step_by(20) {
        let at = last + SignedDuration::from_mins(m);
        let mut args = vec!["status"];
        args.extend_from_slice(extra);
        if ok(home, at, &args).fields["starter"]["ready_to_bake"] == true {
            return at;
        }
    }
    panic!("never ready");
}

fn at_of(v: &serde_json::Value) -> Option<Timestamp> {
    v.as_str().map(|s| s.parse().unwrap())
}

/// Bakes the whole loaf by doing whatever `bake status` says is due, when it
/// says so. Returns the verdict reply and the time of slicing.
fn bake_by_the_book(home: &Path, start: Timestamp, extra: &[&str]) -> (Reply, Timestamp) {
    let args = |cmd: &[&'static str]| -> Vec<&str> {
        let mut a: Vec<&str> = cmd.to_vec();
        a.extend_from_slice(extra);
        a
    };
    let started = ok(home, start, &args(&["bake", "start"]));
    assert_eq!(started.fields["bake"]["stage"], "levain");
    let mut now = start;
    for _ in 0..40 {
        let st = ok(home, now, &args(&["bake", "status"]));
        let next = &st.fields["bake"]["next"];
        let step = next["step"].as_str().unwrap().to_string();
        let at = at_of(&next["at"]).unwrap_or(now).max(now);
        // Act in the first third of the window, as a baker who watches would.
        let at = match at_of(&next["past_at"]) {
            Some(p) if p > at => {
                at + SignedDuration::from_secs((p.as_second() - at.as_second()) / 4)
            }
            _ => at,
        };
        now = at;
        let mut cmd: Vec<&str> = vec!["bake"];
        cmd.extend(step.split(' '));
        cmd.extend_from_slice(extra);
        let r = run(home, now, &cmd).unwrap_or_else(|e| panic!("{cmd:?}: {e:?}"));
        assert!(r.error.is_none(), "{cmd:?} at {now}: {:?}", r.error);
        if step == "slice" {
            return (r, now);
        }
        now += SignedDuration::from_mins(1);
    }
    panic!("the bake never finished");
}

#[test]
fn a_whole_bake_headless_from_start_to_slice() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    ok(home, t0(), &["new", "--name", "Clint Yeastwood"]);

    // Not ready on day 2: exit 4 with a reason.
    let early = run(home, t0() + h(30), &["bake", "start"]).unwrap_err();
    assert_eq!(early.code, 4);
    assert_eq!(early.kind, "not_ready");
    // No bake yet: steps are not possible, status says so calmly.
    let none = run(home, t0() + h(30), &["bake", "fold"]).unwrap_err();
    assert_eq!((none.code, none.kind.as_str()), (4, "no_bake"));
    let st = ok(home, t0() + h(30), &["bake", "status"]);
    assert!(st.fields["bake"].is_null());
    assert!(st.text.contains("No bake in progress"), "{}", st.text);

    let ready = ready_to_bake(home, 12, &[]);
    // Mid-bulk the status has the prose, the next step and its window.
    let (verdict, sliced_at) = bake_by_the_book(home, ready, &[]);
    let loaf = &verdict.fields["loaf"];
    assert_eq!(loaf["number"], 1);
    assert!(loaf["code"].as_str().unwrap().starts_with("SD1-"));
    assert!(!loaf["causes"].as_array().unwrap().is_empty());
    assert!(loaf["tasting_note"].as_str().unwrap().len() > 3);
    assert!(verdict.text.contains("Tasting note"), "{}", verdict.text);
    assert!(
        sliced_at.duration_since(ready) > SignedDuration::from_hours(8),
        "real time"
    );
    println!(
        "--- bake slice --text ---
{}
---",
        verdict.text
    );

    // A retried slice is a no-op showing the verdict again.
    let again = ok(
        home,
        sliced_at + SignedDuration::from_mins(5),
        &["bake", "slice"],
    );
    assert_eq!(again.noop.as_deref(), Some("already_done"));

    let bb = ok(home, sliced_at, &["breadbox"]);
    assert_eq!(bb.fields["count"], 1);
    assert_eq!(bb.fields["loaves"][0]["number"], 1);
    let code = loaf["code"].as_str().unwrap();
    let shown = ok(home, sliced_at, &["loaf", code]);
    assert_eq!(shown.fields["loaf"]["number"], 1);
    assert_eq!(shown.fields["loaf"]["tasting_note"], loaf["tasting_note"]);
    let bad = run(home, sliced_at, &["loaf", "SD1-ABCD"]).unwrap_err();
    assert_eq!(bad.code, 2);

    // Cards: text to stdout, pictures to a file; from the breadbox or a code.
    let txt = ok(home, sliced_at, &["card", "--format", "txt"]);
    assert!(txt.text.contains("Clint Yeastwood"), "{}", txt.text);
    assert_eq!(txt.fields["card"]["number"], 1);
    let png = home.join("loaf.png");
    let p = png.to_str().unwrap();
    let r = ok(home, sliced_at, &["card", "#1", "--format", "png", "-o", p]);
    assert_eq!(r.fields["card"]["path"], p);
    let bytes = std::fs::read(&png).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    let gif = home.join("loaf.gif");
    ok(
        home,
        sliced_at,
        &["card", code, "--format", "gif", "-o", gif.to_str().unwrap()],
    );
    assert_eq!(&std::fs::read(&gif).unwrap()[..3], b"GIF");
    let html = ok(home, sliced_at, &["card", "--format", "html"]);
    assert!(html.text.contains("<pre"), "an html card");
    assert_eq!(run(home, sliced_at, &["card", "#7"]).unwrap_err().code, 3);

    // The starter lives on with less in the jar and a loaf to its name.
    let st = ok(home, sliced_at, &["status"]);
    assert!(st.error.is_none());
}

#[test]
fn bake_status_mid_bulk_and_steps_out_of_order() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    ok(home, t0(), &["new", "--name", "Clint Yeastwood"]);
    let ready = ready_to_bake(home, 12, &[]);
    let started = ok(home, ready, &["bake", "start"]);
    let again = ok(
        home,
        ready + SignedDuration::from_mins(3),
        &["bake", "start"],
    );
    assert_eq!(again.noop.as_deref(), Some("bake_in_progress"));
    let mix_at = at_of(&started.fields["bake"]["next"]["at"]).unwrap();
    ok(home, mix_at, &["bake", "mix"]);
    let dup = ok(
        home,
        mix_at + SignedDuration::from_mins(1),
        &["bake", "mix"],
    );
    assert_eq!(dup.noop.as_deref(), Some("already_done"));
    let st = ok(
        home,
        mix_at + SignedDuration::from_mins(2),
        &["bake", "status"],
    );
    let add_at = at_of(&st.fields["bake"]["next"]["at"])
        .unwrap()
        .max(mix_at + SignedDuration::from_mins(30));
    ok(home, add_at, &["bake", "levain"]);
    for i in 1..=2 {
        ok(
            home,
            add_at + SignedDuration::from_mins(30 * i),
            &["bake", "fold"],
        );
    }
    let mid = add_at + h(2);
    let st = ok(home, mid, &["bake", "status"]);
    assert_eq!(st.fields["bake"]["stage"], "bulk");
    assert!(st.text.contains("Next:"), "{}", st.text);
    assert!(st.text.contains("starter bake"), "{}", st.text);
    println!("--- bake status --text, mid-bulk ---\n{}\n---", st.text);

    // Out of order: exit 4, the dough unchanged, a hint naming the next step.
    let r = run(home, mid, &["bake", "oven"]).unwrap();
    let e = r.error.expect("refused");
    assert_eq!((e.code, e.kind.as_str()), (4, "wrong_stage"));
    assert_eq!(r.fields["bake"]["stage"], "bulk", "nothing changed");
    let r = run(home, mid, &["bake", "lid"]).unwrap();
    let e = r.error.expect("refused");
    assert_eq!((e.code, e.kind.as_str()), (4, "wrong_stage"));
    assert!(e.hint.unwrap().contains("starter bake"));

    // Abandoning needs --yes; then the starter is fine and can bake again later.
    assert_eq!(run(home, mid, &["bake", "abandon"]).unwrap_err().code, 2);
    ok(home, mid, &["bake", "abandon", "--yes"]);
    assert!(ok(home, mid, &["bake", "status"]).fields["bake"].is_null());
}

#[test]
fn an_agent_bakes_its_own_starter_and_gets_a_hint_when_a_step_is_due() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let me = ["--as", "agent:codex"];
    ok(
        home,
        t0(),
        &["new", "--as", "agent:codex", "--name", "Crumbelina"],
    );
    ok(home, t0(), &["new", "--name", "Clint Yeastwood"]);
    let ready = ready_to_bake(home, 12, &me);
    // Not the human's starter.
    let denied = run(
        home,
        ready,
        &[
            "bake",
            "start",
            "--as",
            "agent:codex",
            "--starter",
            "Clint Yeastwood",
        ],
    );
    assert_eq!(denied.unwrap_err().code, 7);
    let started = ok(home, ready, &["bake", "start", "--as", "agent:codex"]);
    let mix_at = at_of(&started.fields["bake"]["next"]["at"]).unwrap();
    let hint = ok(
        home,
        mix_at + SignedDuration::from_mins(5),
        &["agent", "hint", "--as", "agent:codex"],
    );
    assert!(
        hint.text.contains("starter bake mix --as agent:codex"),
        "{}",
        hint.text
    );
    assert!(hint.text.chars().count() < 200, "{}", hint.text);
    let quiet = ok(
        home,
        mix_at + SignedDuration::from_mins(10),
        &["agent", "hint", "--as", "agent:codex"],
    );
    assert!(
        !quiet.text.contains("starter bake"),
        "one bake hint per hour: {}",
        quiet.text
    );
    // Shaped for Gemini CLI: one JSON object.
    let g = ok(
        home,
        mix_at + h(2),
        &["agent", "hint", "--as", "agent:codex", "--for", "gemini"],
    );
    let v: serde_json::Value = serde_json::from_str(&g.text).unwrap();
    assert!(
        v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("Crumbelina")
    );
}

#[test]
fn a_new_agent_sees_the_previous_keepers_last_entry_once() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    std::fs::write(home.join("config.toml"), "[agents]\nshared = true\n").unwrap();
    ok(home, t0(), &["new", "--name", "Clint Yeastwood"]);
    ok(
        home,
        t0() + h(2),
        &[
            "feed",
            "--as",
            "agent:claude-code",
            "--starter",
            "Clint Yeastwood",
        ],
    );
    ok(
        home,
        t0() + h(3),
        &[
            "journal",
            "add",
            "--as",
            "agent:claude-code",
            "--starter",
            "Clint Yeastwood",
            "Fed at 10; smells of apples.",
        ],
    );
    let first = ok(
        home,
        t0() + h(5),
        &[
            "status",
            "--as",
            "agent:codex",
            "--starter",
            "Clint Yeastwood",
        ],
    );
    assert!(
        first.text.contains("Hand-off note from agent:claude-code"),
        "{}",
        first.text
    );
    assert!(first.text.contains("smells of apples"));
    assert_eq!(first.fields["handoff"]["from"], "agent:claude-code");
    let second = ok(
        home,
        t0() + h(6),
        &[
            "status",
            "--as",
            "agent:codex",
            "--starter",
            "Clint Yeastwood",
        ],
    );
    assert!(!second.text.contains("Hand-off"), "only the first status");
    // The human never gets one, nor the agent that wrote it.
    let human = ok(home, t0() + h(6), &["status"]);
    assert!(!human.text.contains("Hand-off"));
}
