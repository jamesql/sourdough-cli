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
