//! A whole bake through the store, on chosen timestamps: levain to loaf, the
//! breadbox, loaf numbers and codes, permissions and old files.

mod common;

use common::*;
use jiff::{SignedDuration, Timestamp};
use sourdough_sim::{
    BakeAction, BakeOutcome, BakeStage, Place, Recipe, ScorePattern, Shape, bake_forecast,
};
use sourdough_store::{Actor, LoafRef, Store, loaf_code};

fn mins(m: i64) -> SignedDuration {
    SignedDuration::from_mins(m)
}

/// A starter fed 1:1:1 twice a day for two weeks, then once a day; returns the
/// first moment after `days` days at which it is ready to bake.
fn ready_starter(s: &Store, who: &Actor, name: &str, days: i64) -> Timestamp {
    s.create_with(who, name, mix(7), t0()).unwrap();
    let mut t = t0();
    for d in 0..days {
        for h in [0, 12] {
            if d < 14 || h == 0 {
                t = t0() + hours(24 * d + h + 1);
                s.act(name, who, feed(), t).unwrap();
            }
        }
    }
    // Look for readiness in the hours after the last feed.
    for m in (0..24 * 60).step_by(20) {
        let at = t + mins(m);
        let f = s.load(name, at).unwrap();
        if sourdough_sim::observe(&f.starter, &f.env).ready_to_bake {
            return at;
        }
    }
    panic!("{name} never became ready");
}

/// The time to take the current step: the middle of its window.
fn due(s: &Store, name: &str, now: Timestamp) -> Timestamp {
    let bf = s.bake(name, now).unwrap().expect("a bake");
    let f = bake_forecast(&bf.bake, &bf.env);
    match (f.ready_at, f.past_at) {
        (Some(r), Some(p)) if p > r => {
            r + SignedDuration::from_secs((p.as_second() - r.as_second()) / 3)
        }
        (Some(r), _) => r,
        _ => now,
    }
    .max(now)
}

#[test]
fn a_bake_from_levain_to_loaf() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let human = Actor::Human;
    let ready = ready_starter(&s, &human, "Clint", 12);
    let mass_before = s.load("clint", ready).unwrap().starter.state.mass_g;

    let started = s
        .bake_start("clint", &human, &Recipe::country_loaf(), ready)
        .unwrap();
    assert_eq!(started.bake.bake.stage, BakeStage::Levain);
    assert_eq!(started.bake.bake.starter.name, "Clint");
    assert!(
        (mass_before - started.starter.starter.state.mass_g - 25.0).abs() < 1e-6,
        "the levain build takes 25 g from the jar"
    );
    // A second start is refused while one is in progress.
    let again = s
        .bake_start("clint", &human, &Recipe::country_loaf(), ready + mins(5))
        .unwrap_err();
    assert_eq!(again.exit_code(), 4);

    // Lock-free reads fast-forward the bake.
    let later = s.bake("clint", ready + hours(3)).unwrap().unwrap();
    assert_eq!(later.bake.as_of, ready + hours(3));
    // The file on disk is still the snapshot at the start.
    let raw: sourdough_store::BakeFile = serde_json::from_slice(
        &std::fs::read(s.paths().bake_file(&started.bake.starter_id)).unwrap(),
    )
    .unwrap();
    assert_eq!(raw.bake.as_of, ready);

    let mut now = due(&s, "clint", ready);
    let step = |a: BakeAction, at: Timestamp| {
        let r = s.bake_act("clint", &human, a, at).unwrap();
        assert!(
            !matches!(r.outcome, BakeOutcome::Refused { .. }),
            "{a:?} at {at}: {:?}",
            r.outcome
        );
        r
    };
    step(BakeAction::Mix, now - mins(45));
    step(BakeAction::AddLevain, now);
    for _ in 0..4 {
        now += mins(30);
        step(BakeAction::Fold, now);
    }
    // A step out of order is refused and writes nothing.
    let r = s
        .bake_act("clint", &human, BakeAction::Slice, now + mins(1))
        .unwrap();
    assert!(matches!(r.outcome, BakeOutcome::Refused { .. }));

    now = due(&s, "clint", now);
    let shaped = step(BakeAction::shape(Shape::Batard), now);
    assert!(matches!(shaped.outcome, BakeOutcome::BulkEnded { .. }));
    now += mins(25);
    step(
        BakeAction::Proof {
            place: Place::Counter,
        },
        now,
    );
    now = due(&s, "clint", now);
    step(BakeAction::score(ScorePattern::SingleSlash), now - mins(2));
    step(BakeAction::Oven, now);
    now += mins(20);
    step(BakeAction::LidOff, now);
    now = due(&s, "clint", now);
    step(BakeAction::TakeOut, now);
    now += mins(90);
    let sliced = step(BakeAction::Slice, now);
    assert!(sliced.finished);
    let doc = sliced.loaf.expect("a loaf in the breadbox");
    assert_eq!(doc.body.number, 1);
    assert_eq!(doc.body.starter_name, "Clint");
    assert!(doc.body.code.starts_with("SD1-"));
    assert!(s.bake("clint", now).unwrap().is_none(), "the bake is over");
    assert!(!s.paths().bake_file(&started.bake.starter_id).exists());

    // The breadbox has it, by number and as the latest.
    let all = s.breadbox().unwrap();
    assert_eq!(all.len(), 1);
    let id = started.bake.starter_id.clone();
    let found = s.find_loaf(&LoafRef::Number(1), Some(&id)).unwrap();
    assert_eq!(found.id, doc.id);
    assert_eq!(s.find_loaf(&LoafRef::Latest, None).unwrap().id, doc.id);
    assert_eq!(
        s.find_loaf(&LoafRef::Number(9), None)
            .unwrap_err()
            .exit_code(),
        3
    );

    // The code re-creates the loaf bit for bit, apart from the causes.
    let back = loaf_code::decode(&doc.body.code).unwrap();
    let mut expected = doc.body.loaf.clone();
    expected.causes.clear();
    assert_eq!(back.loaf, expected);
    assert_eq!(back.number, Some(1));
    // A loaf code is not a gift code, and says so.
    let e = s.adopt(&doc.body.code, &human, None, now).unwrap_err();
    assert!(e.to_string().contains("loaf code"), "{e}");

    // The log has the whole story with the actor.
    let events = s.events("clint").unwrap();
    let kinds: Vec<String> = events
        .iter()
        .filter_map(|e| match &e.event {
            sourdough_store::EventKind::BakeStarted { .. } => Some("start".to_string()),
            sourdough_store::EventKind::Bake { action, .. } => Some(format!("{action:?}")),
            sourdough_store::EventKind::Baked { number, .. } => Some(format!("loaf {number}")),
            _ => None,
        })
        .collect();
    assert_eq!(kinds.first().map(String::as_str), Some("start"));
    assert_eq!(kinds.last().map(String::as_str), Some("loaf 1"));
    assert_eq!(s.load("clint", now).unwrap().loaves, 1);

    // The next bake makes loaf number 2.
    let t = now + hours(24);
    s.act("clint", &human, feed(), t).unwrap();
    let mut next = None;
    for m in (0..24 * 60).step_by(20) {
        let at = t + mins(m);
        if s.bake_start("clint", &human, &Recipe::country_loaf(), at)
            .is_ok()
        {
            next = Some(at);
            break;
        }
    }
    let at = next.expect("ready again");
    s.bake_act("clint", &human, BakeAction::Abandon, at + hours(1))
        .unwrap();
    assert!(s.bake("clint", at + hours(2)).unwrap().is_none());
}

#[test]
fn baking_needs_a_ready_starter_and_follows_the_keeper_rules() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let human = Actor::Human;
    let codex = agent("codex");
    s.create_with(&human, "Young", mix(3), t0()).unwrap();
    let e = s
        .bake_start("young", &human, &Recipe::country_loaf(), t0() + hours(2))
        .unwrap_err();
    assert_eq!(e.exit_code(), 4, "a day-old starter is not ready");

    let ready = ready_starter(&s, &codex, "Crumbelina", 12);
    // The human's starter is not the agent's to bake with...
    let e = s
        .bake_start("young", &codex, &Recipe::country_loaf(), ready)
        .unwrap_err();
    assert_eq!(e.exit_code(), 7);
    // ...but its own is.
    let b = s
        .bake_start("crumbelina", &codex, &Recipe::country_loaf(), ready)
        .unwrap();
    assert_eq!(b.bake.keeper, codex);
    assert_eq!(b.bake.bake.starter.keeper, "agent:codex");
    // Another agent may not touch the dough.
    let e = s
        .bake_act(
            "crumbelina",
            &agent("gemini"),
            BakeAction::Mix,
            ready + hours(1),
        )
        .unwrap_err();
    assert_eq!(e.exit_code(), 7);
    // The human may (the human may do anything).
    s.bake_act("crumbelina", &human, BakeAction::Mix, ready + hours(1))
        .unwrap();

    // An agent's untended dough moves itself to the fridge at the end of bulk.
    let add = due(&s, "crumbelina", ready + hours(1));
    let r = s
        .bake_act("crumbelina", &codex, BakeAction::AddLevain, add)
        .unwrap();
    assert_eq!(r.bake.bake.stage, BakeStage::Bulk);
    let later = s.bake("crumbelina", add + hours(30)).unwrap().unwrap();
    assert_eq!(later.bake.stage, BakeStage::Retard);
    assert!(later.bake.auto_fridged);
}

#[test]
fn old_starter_files_load_with_the_new_fields_defaulted() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let c = s.create_with(&Actor::Human, "Old", mix(5), t0()).unwrap();
    let path = s.paths().starter_file(&c.file.id);
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let m = v.as_object_mut().unwrap();
    m.remove("loaves");
    m.remove("handed_off");
    std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
    let f = s.load("old", t0() + hours(1)).unwrap();
    assert_eq!(f.loaves, 0);
    assert!(f.handed_off.is_empty());
}
