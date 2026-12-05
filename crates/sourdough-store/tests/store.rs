mod common;

use common::*;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use sourdough_sim::{Action, Env, Outcome, Place, Refusal, Starter, advance};
use sourdough_store::*;

#[test]
fn fresh_install_reads_nothing_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    assert!(s.load_active(&Actor::Human, t0()).unwrap().is_none());
    assert!(s.list().unwrap().is_empty());
    assert_eq!(s.load("clint", t0()).unwrap_err().exit_code(), 3);
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        0,
        "reads must not create files"
    );
}

#[test]
fn create_list_load_and_active() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let c = s
        .create_with(&Actor::Human, "  Clint Yeastwood ", mix(7), t0())
        .unwrap();
    assert!(c.noop.is_none());
    let f = c.file;
    assert_eq!(f.name, "Clint Yeastwood");
    assert_eq!(f.keeper, Actor::Human);
    assert_eq!(f.seq, 1);
    assert_eq!(f.version, FORMAT_VERSION);
    assert!(s.paths().starter_file(&f.id).is_file());
    assert!(s.paths().starter_log(&f.id).is_file());

    // Load by id, by name in any case, and as the active starter; fast-forwarded to now.
    let later = t0() + hours(30);
    let by_name = s.load("clint yeastwood", later).unwrap();
    assert_eq!(by_name.id, f.id);
    assert_eq!(by_name.starter.as_of, later);
    assert_eq!(s.load(&f.id, later).unwrap(), by_name);
    assert_eq!(
        s.load_active(&Actor::Human, later).unwrap().unwrap(),
        by_name
    );
    assert_eq!(by_name.starter, advance(&f.starter, later, &f.env));
    // Loading wrote nothing.
    assert_eq!(s.load(&f.id, t0()).unwrap().starter.as_of, t0());

    assert!(matches!(
        s.create_with(&Actor::Human, "CLINT YEASTWOOD", mix(8), t0()),
        Err(StoreError::Invalid(_))
    ));
    assert!(matches!(
        s.create_with(&Actor::Human, "   ", mix(8), t0()),
        Err(StoreError::Invalid(_))
    ));
    assert!(matches!(
        s.create_with(&Actor::Human, &"x".repeat(41), mix(8), t0()),
        Err(StoreError::Invalid(_))
    ));

    let second = s
        .create_with(&Actor::Human, "Bread Pitt", mix(9), t0() + hours(1))
        .unwrap()
        .file;
    let names: Vec<_> = s.list().unwrap().into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["Clint Yeastwood", "Bread Pitt"]);
    assert_eq!(s.active_id(&Actor::Human).unwrap(), Some(second.id.clone()));
    s.switch(&Actor::Human, "clint yeastwood").unwrap();
    assert_eq!(s.active_id(&Actor::Human).unwrap(), Some(f.id.clone()));
}

#[test]
fn each_actor_has_its_own_active_starter() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let human = s
        .create_with(&Actor::Human, "Clint", mix(1), t0())
        .unwrap()
        .file;
    let codex = agent("codex");
    let mine = s
        .create_with(&codex, "Crumbelina", mix(2), t0())
        .unwrap()
        .file;
    assert_eq!(mine.keeper, codex);
    assert_eq!(mine.env.policy, sourdough_sim::Policy::Agent);
    assert_eq!(
        s.active_id(&Actor::Human).unwrap(),
        Some(human.id.clone()),
        "the agent did not move the human's pointer"
    );
    assert_eq!(s.active_id(&codex).unwrap(), Some(mine.id.clone()));
    assert_eq!(s.active_id(&agent("other")).unwrap(), None);

    // One kept starter per agent by default: a second `new` is a no-op returning the first.
    let again = s.create_with(&codex, "Another", mix(3), t0()).unwrap();
    assert_eq!(again.noop, Some(NoopReason::StarterLimit));
    assert_eq!(again.file.id, mine.id);
    assert_eq!(s.list().unwrap().len(), 2);
}

#[test]
fn act_feeds_writes_and_logs() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let f = s
        .create_with(&Actor::Human, "Clint", mix(7), t0())
        .unwrap()
        .file;
    let at = t0() + hours(24);
    let r = s.act("clint", &Actor::Human, feed(), at).unwrap();
    assert!(matches!(r.outcome, Outcome::Fed { .. }), "{:?}", r.outcome);
    assert_eq!(r.noop, None);
    assert_eq!(r.seq, Some(2));
    assert_eq!(r.file.seq, 2);
    assert_eq!(r.file.starter.state.fed_at, Some(at));
    assert_eq!(r.file.last_actor, Some(Actor::Human));
    assert_eq!(
        s.load(&f.id, at).unwrap(),
        r.file,
        "what act returns is what was saved"
    );

    // A repeat feed within 20 minutes is a successful no-op that writes nothing.
    let again = s
        .act(
            "clint",
            &Actor::Human,
            feed(),
            at + hours(0) + jiff::SignedDuration::from_mins(5),
        )
        .unwrap();
    assert_eq!(again.noop, Some(NoopReason::AlreadyFed));
    assert_eq!(again.seq, None);
    assert_eq!(s.load(&f.id, at).unwrap().seq, 2);

    // A refusal is an outcome, not an error, and writes nothing.
    let refused = s
        .act(
            "clint",
            &Actor::Human,
            Action::Move { to: Place::Counter },
            at + hours(1),
        )
        .unwrap();
    assert_eq!(
        refused.outcome,
        Outcome::Refused {
            reason: Refusal::AlreadyThere
        }
    );
    assert_eq!(s.load(&f.id, at).unwrap().seq, 2);

    let moved = s
        .act(
            "clint",
            &Actor::Human,
            Action::Move { to: Place::Fridge },
            at + hours(2),
        )
        .unwrap();
    assert!(matches!(moved.outcome, Outcome::Moved { .. }));

    let events = s.events("clint").unwrap();
    assert_eq!(events.len(), 3);
    assert_eq!(events.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2, 3]);
    assert!(matches!(events[0].event, EventKind::Created { .. }));
    assert!(
        matches!(&events[1].event, EventKind::Action { action: Action::Feed { .. }, outcome } if matches!(**outcome, Outcome::Fed { .. }))
    );
    assert_eq!(events[2].at, at + hours(2));
}

#[test]
fn save_load_advance_is_bit_identical() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    s.create_with(&Actor::Human, "Clint", mix(42), t0())
        .unwrap();
    let mut in_memory = None;
    for day in 1..=6 {
        let r = s
            .act(
                "clint",
                &Actor::Human,
                feed(),
                t0() + hours(24 * day) + jiff::SignedDuration::from_mins(7),
            )
            .unwrap();
        in_memory = Some(r.file);
    }
    let in_memory = in_memory.unwrap();
    let as_of = in_memory.starter.as_of;
    let from_disk = s.load("clint", as_of).unwrap();
    assert_eq!(from_disk.starter, in_memory.starter);

    let env = in_memory.env;
    let later = as_of + hours(24 * 9) + jiff::SignedDuration::from_secs(1234);
    let direct = advance(&in_memory.starter, later, &env);
    let round_trip = advance(&from_disk.starter, later, &env);
    assert_eq!(direct, round_trip);
    // Compare the bits, not just `==` (which would equate 0.0 and -0.0).
    assert_eq!(
        serde_json::to_string(&direct).unwrap(),
        serde_json::to_string(&round_trip).unwrap()
    );
    assert_eq!(
        direct.state.yeast.to_bits(),
        round_trip.state.yeast.to_bits()
    );
    assert_eq!(
        s.load("clint", later).unwrap().starter,
        direct,
        "load does the same fast-forward"
    );

    // And a raw JSON round trip of a starter with awkward floats.
    let st = advance(
        &Starter::new(t0(), &mix(3)),
        t0() + hours(77),
        &Env::fixed(23.7),
    );
    let back: Starter = serde_json::from_str(&serde_json::to_string(&st).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_string(&back).unwrap(),
        serde_json::to_string(&st).unwrap()
    );
}

#[test]
fn rename_and_switch() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let f = s
        .create_with(&Actor::Human, "Clint", mix(1), t0())
        .unwrap()
        .file;
    s.create_with(&Actor::Human, "Bread Pitt", mix(2), t0())
        .unwrap();
    let r = s
        .rename("clint", &Actor::Human, "Clint Yeastwood", t0() + hours(1))
        .unwrap();
    assert_eq!(r.id, f.id);
    assert_eq!(r.name, "Clint Yeastwood");
    assert_eq!(s.load("clint yeastwood", t0()).unwrap().id, f.id);
    assert_eq!(s.load("clint", t0()).unwrap_err().exit_code(), 3);
    assert!(matches!(
        s.rename("clint yeastwood", &Actor::Human, "bread pitt", t0()),
        Err(StoreError::Invalid(_))
    ));
    let ev = s.events(&f.id).unwrap();
    assert!(
        matches!(&ev.last().unwrap().event, EventKind::Renamed { from, to } if from == "Clint" && to == "Clint Yeastwood")
    );

    assert_eq!(
        s.switch(&Actor::Human, "nobody").unwrap_err().exit_code(),
        3
    );
}

#[test]
fn journal_limits() {
    let dir = tempfile::tempdir().unwrap();
    // UTC+10: 13:00Z and 15:00Z fall on different local days.
    let s = store(&dir).with_time_zone(TimeZone::fixed(jiff::tz::offset(10)));
    s.create_with(&Actor::Human, "Clint", mix(1), t0()).unwrap();
    let day: Timestamp = "2026-12-06T10:00:00Z".parse().unwrap();

    assert!(matches!(
        s.journal_add("clint", &Actor::Human, "   ", day),
        Err(StoreError::Invalid(_))
    ));
    let long = "é".repeat(281);
    assert_eq!(
        s.journal_add("clint", &Actor::Human, &long, day)
            .unwrap_err()
            .exit_code(),
        2
    );
    assert!(
        s.journal_add("clint", &Actor::Human, &"é".repeat(280), day)
            .unwrap()
            .entry
            .is_some()
    );

    for i in 0..2 {
        let r = s
            .journal_add("clint", &Actor::Human, &format!("note {i}"), day + hours(1))
            .unwrap();
        assert!(r.noop.is_none());
    }
    let r = s
        .journal_add("clint", &Actor::Human, "one too many", day + hours(2))
        .unwrap();
    assert_eq!(r.noop, Some(NoopReason::JournalDailyLimit));
    assert!(r.entry.is_none());

    // 15:00Z is 01:00 the next local day.
    let next = "2026-12-06T15:00:00Z".parse::<Timestamp>().unwrap();
    assert!(
        s.journal_add("clint", &Actor::Human, "new day", next)
            .unwrap()
            .noop
            .is_none()
    );

    let j = s.journal("clint").unwrap();
    assert_eq!(j.len(), 4);
    assert_eq!(j[1].text, "note 0");
    assert_eq!(j[3].text, "new day");
    assert!(j.windows(2).all(|w| w[0].seq < w[1].seq));
}

#[test]
fn journal_limit_is_per_actor() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    write_config(&dir, "[agents]\nshared = true\n");
    s.create_with(&Actor::Human, "Clint", mix(1), t0()).unwrap();
    for i in 0..3 {
        assert!(
            s.journal_add("clint", &Actor::Human, &format!("h{i}"), t0())
                .unwrap()
                .noop
                .is_none()
        );
    }
    assert!(
        s.journal_add("clint", &agent("codex"), "hello from codex", t0())
            .unwrap()
            .noop
            .is_none()
    );
    assert!(
        s.journal_add("clint", &Actor::Human, "h3", t0())
            .unwrap()
            .noop
            .is_some()
    );
}

fn kill(s: &Store, name: &str) -> Timestamp {
    s.act(name, &Actor::Human, feed(), t0() + hours(24))
        .unwrap();
    let late = t0() + hours(24 * 90);
    assert!(
        s.load(name, late).unwrap().is_dead(),
        "unfed for three months on the counter should be dead"
    );
    late
}

#[test]
fn bury_moves_to_memorial() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let f = s
        .create_with(&Actor::Human, "Clint", mix(1), t0())
        .unwrap()
        .file;
    s.journal_add("clint", &Actor::Human, "first day", t0())
        .unwrap();
    assert_eq!(
        s.bury("clint", &Actor::Human, None, t0() + hours(48))
            .unwrap_err()
            .exit_code(),
        4
    );

    let late = kill(&s, "clint");
    let rec = s
        .bury("clint", &Actor::Human, Some("A good starter."), late)
        .unwrap();
    assert_eq!(rec.epitaph.as_deref(), Some("A good starter."));
    assert!(rec.starter.is_dead());
    assert!(!s.paths().starter_file(&f.id).exists());
    assert!(!s.paths().starter_log(&f.id).exists());
    assert!(s.paths().memorial_file(&f.id).is_file());
    assert!(s.list().unwrap().is_empty());
    assert_eq!(s.active_id(&Actor::Human).unwrap(), None);
    assert!(s.load_active(&Actor::Human, late).unwrap().is_none());

    let m = s.memorial().unwrap();
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].starter.name, "Clint");
    // History is kept, and readable by id.
    assert_eq!(s.journal(&f.id).unwrap()[0].text, "first day");
    assert!(matches!(
        s.events(&f.id).unwrap().last().unwrap().event,
        EventKind::Buried { .. }
    ));
    // The name is free again.
    s.create_with(&Actor::Human, "Clint", mix(2), late).unwrap();
}

#[test]
fn act_on_dead_starter_records_death_once() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    s.create_with(&Actor::Human, "Clint", mix(1), t0()).unwrap();
    let late = kill(&s, "clint");
    let r = s.act("clint", &Actor::Human, feed(), late).unwrap();
    assert_eq!(r.outcome, Outcome::Dead);
    assert!(matches!(
        s.events("clint").unwrap().last().unwrap().event,
        EventKind::Died { .. }
    ));
    let n = s.events("clint").unwrap().len();
    s.act("clint", &Actor::Human, feed(), late + hours(1))
        .unwrap();
    assert_eq!(
        s.events("clint").unwrap().len(),
        n,
        "death is recorded once"
    );
}

#[test]
fn dry_store_and_revive_flakes() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    s.create_with(&Actor::Human, "Clint", mix(1), t0()).unwrap();
    s.act("clint", &Actor::Human, feed(), t0() + hours(24))
        .unwrap();
    let dried = s
        .act("clint", &Actor::Human, Action::Dry, t0() + hours(30))
        .unwrap();
    let flakes = dried.flakes.expect("a flake jar is stored");
    assert!(matches!(dried.outcome, Outcome::Drying { .. }));
    assert_eq!(flakes.name, "Clint");
    assert_eq!(s.flakes().unwrap(), vec![flakes.clone()]);
    assert!(
        matches!(&s.events("clint").unwrap().last().unwrap().event, EventKind::Dried { flake_id } if *flake_id == flakes.id)
    );

    assert_eq!(
        s.revive(&flakes.id, &Actor::Human, t0() + hours(31))
            .unwrap_err()
            .exit_code(),
        4
    );
    assert_eq!(
        s.revive("nope", &Actor::Human, t0() + hours(60))
            .unwrap_err()
            .exit_code(),
        3
    );
    let revived = s
        .revive(&flakes.id, &Actor::Human, t0() + hours(60))
        .unwrap()
        .file;
    assert_eq!(
        revived.name, "Clint (2)",
        "the original is still alive, so the name gets a number"
    );
    assert_eq!(revived.starter.genome, flakes.jar.genome);
    assert!(
        s.flakes().unwrap().is_empty(),
        "a flake jar is used up by reviving"
    );
}

#[test]
fn breadbox_documents() {
    #[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
    struct Loaf {
        crumb: f64,
        name: String,
    }
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let a = s
        .save_loaf(
            &Loaf {
                crumb: 0.1 + 0.2,
                name: "first".into(),
            },
            t0(),
        )
        .unwrap();
    let b = s
        .save_loaf(
            &Loaf {
                crumb: 0.5,
                name: "second".into(),
            },
            t0() + hours(1),
        )
        .unwrap();
    let all: Vec<Doc<Loaf>> = s.loaves().unwrap();
    assert_eq!(
        all.iter().map(|d| d.id.clone()).collect::<Vec<_>>(),
        [a.clone(), b]
    );
    assert_eq!(all[0].body.crumb, 0.1 + 0.2);
    assert_eq!(s.loaf::<Loaf>(&a).unwrap().body.name, "first");
    assert_eq!(s.loaf::<Loaf>("zzzz").unwrap_err().exit_code(), 3);
}

#[test]
fn newer_or_damaged_files_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let f = s
        .create_with(&Actor::Human, "Clint", mix(1), t0())
        .unwrap()
        .file;
    let path = s.paths().starter_file(&f.id);
    let good = std::fs::read_to_string(&path).unwrap();

    let newer = good.replacen(
        &format!("\"version\": {FORMAT_VERSION}"),
        "\"version\": 99",
        1,
    );
    assert_ne!(newer, good);
    std::fs::write(&path, &newer).unwrap();
    let e = s.load(&f.id, t0()).unwrap_err();
    assert!(
        matches!(e, StoreError::NewerVersion { found: 99, .. }),
        "{e}"
    );
    assert_eq!(e.exit_code(), 8);
    // A write is refused too, and the file is left alone.
    assert_eq!(
        s.act(&f.id, &Actor::Human, feed(), t0() + hours(24))
            .unwrap_err()
            .exit_code(),
        8
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);

    std::fs::write(
        &path,
        good.replacen(&format!("\"version\": {FORMAT_VERSION},"), "", 1),
    )
    .unwrap();
    assert!(matches!(
        s.load(&f.id, t0()),
        Err(StoreError::Unreadable { .. })
    ));
    std::fs::write(&path, "{ not json").unwrap();
    assert_eq!(s.load(&f.id, t0()).unwrap_err().exit_code(), 8);
    std::fs::write(&path, &good[..good.len() / 2]).unwrap();
    assert_eq!(s.load(&f.id, t0()).unwrap_err().exit_code(), 8);
    std::fs::write(&path, &good).unwrap();
    assert!(s.load(&f.id, t0()).is_ok());

    std::fs::write(dir.path().join("config.toml"), "[kitchen\n").unwrap();
    assert_eq!(
        s.act(&f.id, &Actor::Human, feed(), t0() + hours(24))
            .unwrap_err()
            .exit_code(),
        8
    );
}

#[test]
fn unwritable_home_is_exit_8() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("not-a-dir");
    std::fs::write(&file, "x").unwrap();
    let s = Store::at(Paths::at(&file));
    let e = s
        .create_with(&Actor::Human, "Clint", mix(1), t0())
        .unwrap_err();
    assert!(matches!(e, StoreError::Unwritable { .. }), "{e}");
    assert_eq!(e.exit_code(), 8);
}

#[test]
fn held_lock_times_out_with_exit_6() {
    use fs4::fs_std::FileExt;
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir).with_lock_timeout(std::time::Duration::from_millis(150));
    s.create_with(&Actor::Human, "Clint", mix(1), t0()).unwrap();
    let held = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(s.paths().lock_file())
        .unwrap();
    assert!(FileExt::try_lock_exclusive(&held).unwrap());
    let started = std::time::Instant::now();
    let e = s
        .act("clint", &Actor::Human, feed(), t0() + hours(24))
        .unwrap_err();
    assert!(matches!(e, StoreError::Locked { .. }), "{e}");
    assert_eq!(e.exit_code(), 6);
    assert!(started.elapsed() >= std::time::Duration::from_millis(150));
    // Reads do not need the lock.
    assert!(s.load("clint", t0() + hours(24)).is_ok());
    drop(held);
    assert!(
        s.act("clint", &Actor::Human, feed(), t0() + hours(24))
            .is_ok()
    );
}

#[test]
fn agents_switch_preserves_config_comments() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    write_config(
        &dir,
        "# my settings\n[kitchen]\ncelsius = 19.5 # cold flat\n",
    );
    let codex = agent("codex");
    s.create_with(&codex, "Crumbelina", mix(1), t0()).unwrap();
    let cfg = s.set_agents_enabled(false).unwrap();
    assert!(!cfg.agents.enabled);
    let text = std::fs::read_to_string(dir.path().join("config.toml")).unwrap();
    assert!(
        text.contains("# my settings") && text.contains("# cold flat"),
        "{text}"
    );
    assert_eq!(s.config().unwrap().kitchen.celsius, 19.5);

    let e = s
        .act("crumbelina", &codex, feed(), t0() + hours(24))
        .unwrap_err();
    assert!(matches!(
        e,
        StoreError::Denied {
            reason: DenyReason::AgentsDisabled,
            ..
        }
    ));
    assert_eq!(e.exit_code(), 7);
    assert!(
        s.load("crumbelina", t0()).is_ok(),
        "reading is still allowed"
    );
    s.set_agents_enabled(true).unwrap();
    assert!(
        s.act("crumbelina", &codex, feed(), t0() + hours(24))
            .is_ok()
    );
}

#[test]
fn kitchen_change_is_not_retroactive() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let f = s
        .create_with(&Actor::Human, "Clint", mix(1), t0())
        .unwrap()
        .file;
    let fed = s
        .act("clint", &Actor::Human, feed(), t0() + hours(24))
        .unwrap()
        .file;
    assert_eq!(fed.env, Env::fixed(21.0));
    let change = t0() + hours(40);
    let warm = KitchenConfig {
        celsius: 27.0,
        ..KitchenConfig::default()
    };
    s.set_kitchen(&warm, change).unwrap();
    let after = t0() + hours(60);
    let expected = advance(
        &advance(&fed.starter, change, &Env::fixed(21.0)),
        after,
        &Env::fixed(27.0),
    );
    let loaded = s.load(&f.id, after).unwrap();
    assert_eq!(loaded.starter, expected);
    assert_eq!(loaded.env, Env::fixed(27.0));
    assert_eq!(s.config().unwrap().kitchen.celsius, 27.0);
}

#[test]
fn auto_fridge_setting_reaches_the_simulation() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    write_config(&dir, "[care]\nauto_fridge_hours = 48\n");
    let f = s
        .create_with(&Actor::Human, "Clint", mix(1), t0())
        .unwrap()
        .file;
    assert_eq!(f.env.auto_fridge_hours(), Some(48.0));
}
