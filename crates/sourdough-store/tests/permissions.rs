mod common;

use common::*;
use sourdough_sim::{Action, FlourMix, Observed, Place};
use sourdough_store::perms::{Op, check};
use sourdough_store::*;

fn actions() -> Vec<(&'static str, Action)> {
    vec![
        ("feed", Action::feed_ratio(50.0, 1.0, FlourMix::WHITE)),
        ("stir", Action::Stir),
        ("pour", Action::PourHooch),
        ("discard", Action::Discard { keep_g: 50.0 }),
        ("move", Action::Move { to: Place::Fridge }),
        ("dry", Action::Dry),
        (
            "sync",
            Action::Sync {
                observed: Observed::NoRise,
            },
        ),
        ("levain", Action::TakeLevain { grams: 20.0 }),
    ]
}

/// The full table: actor × keeper × operation × config → allowed or the reason.
#[test]
fn permission_table() {
    let human = Actor::Human;
    let me = agent("me");
    let other = agent("other");
    let default = AgentConfig::default();
    let shared = AgentConfig {
        shared: true,
        ..AgentConfig::default()
    };
    let off = AgentConfig {
        enabled: false,
        shared: true,
        gifts: true,
        ..AgentConfig::default()
    };
    let gifts = AgentConfig {
        gifts: true,
        ..AgentConfig::default()
    };

    for (name, a) in actions() {
        let op = Op::Act(&a);
        let routine = matches!(name, "feed" | "stir" | "pour");
        // The human may do anything to anything, whatever the agent settings.
        for keeper in [&human, &me] {
            for cfg in [&default, &off] {
                assert_eq!(
                    check(&human, Some(keeper), op, cfg),
                    Ok(()),
                    "human {name} on {keeper}"
                );
            }
        }
        // An agent may do anything to its own starter.
        assert_eq!(check(&me, Some(&me), op, &default), Ok(()), "{name} own");
        // Human-kept: read-only by default; routine care with shared.
        assert_eq!(
            check(&me, Some(&human), op, &default),
            Err(DenyReason::HumanKeeps),
            "{name} human default"
        );
        let with_shared = if routine {
            Ok(())
        } else {
            Err(DenyReason::HumanKeeps)
        };
        assert_eq!(
            check(&me, Some(&human), op, &shared),
            with_shared,
            "{name} human shared"
        );
        // Another agent's starter: never, even with shared.
        assert_eq!(
            check(&me, Some(&other), op, &shared),
            Err(DenyReason::OtherAgentKeeps),
            "{name} other agent"
        );
        // The switch overrides everything.
        assert_eq!(
            check(&me, Some(&me), op, &off),
            Err(DenyReason::AgentsDisabled),
            "{name} off"
        );
    }

    // Reading is always allowed.
    for keeper in [&human, &me, &other] {
        for cfg in [&default, &off] {
            assert_eq!(check(&me, Some(keeper), Op::Read, cfg), Ok(()));
        }
    }

    // Journal follows routine care.
    assert_eq!(check(&me, Some(&me), Op::Journal, &default), Ok(()));
    assert_eq!(
        check(&me, Some(&human), Op::Journal, &default),
        Err(DenyReason::HumanKeeps)
    );
    assert_eq!(check(&me, Some(&human), Op::Journal, &shared), Ok(()));
    assert_eq!(
        check(&me, Some(&other), Op::Journal, &shared),
        Err(DenyReason::OtherAgentKeeps)
    );

    // Rename and bury: keeper only, never via shared.
    for op in [Op::Rename, Op::Bury] {
        assert_eq!(check(&me, Some(&me), op, &default), Ok(()));
        assert_eq!(
            check(&me, Some(&human), op, &shared),
            Err(DenyReason::HumanKeeps)
        );
    }

    // Creating is allowed unless switched off.
    assert_eq!(check(&me, None, Op::Create, &default), Ok(()));
    assert_eq!(
        check(&me, None, Op::Create, &off),
        Err(DenyReason::AgentsDisabled)
    );
    // Reviving is like acting on the flakes' keeper's starter.
    assert_eq!(check(&me, Some(&me), Op::Revive, &default), Ok(()));
    assert_eq!(
        check(&me, Some(&human), Op::Revive, &shared),
        Err(DenyReason::HumanKeeps)
    );

    // Gifts are off for agents by default.
    assert_eq!(
        check(&me, Some(&me), Op::Gift, &default),
        Err(DenyReason::GiftsDisabled)
    );
    assert_eq!(
        check(&me, None, Op::Adopt, &default),
        Err(DenyReason::GiftsDisabled)
    );
    assert_eq!(check(&me, Some(&me), Op::Gift, &gifts), Ok(()));
    assert_eq!(check(&me, None, Op::Adopt, &gifts), Ok(()));
    assert_eq!(
        check(&me, Some(&human), Op::Gift, &gifts),
        Err(DenyReason::HumanKeeps)
    );
    assert_eq!(check(&human, Some(&human), Op::Gift, &default), Ok(()));
}

/// The same rules enforced end to end through the store, with exit code 7.
#[test]
fn store_enforces_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let codex = agent("codex");
    let claude = agent("claude-code");
    s.create_with(&Actor::Human, "Clint", mix(1), t0()).unwrap();
    s.create_with(&codex, "Crumbelina", mix(2), t0()).unwrap();
    let day = t0() + hours(24);

    let e = s.act("clint", &codex, feed(), day).unwrap_err();
    assert_eq!(e.exit_code(), 7);
    assert!(matches!(
        e,
        StoreError::Denied {
            reason: DenyReason::HumanKeeps,
            ..
        }
    ));
    assert_eq!(
        s.journal_add("clint", &codex, "hi", day)
            .unwrap_err()
            .exit_code(),
        7
    );
    assert_eq!(
        s.rename("clint", &codex, "Mine now", day)
            .unwrap_err()
            .exit_code(),
        7
    );
    assert_eq!(
        s.act("crumbelina", &claude, feed(), day)
            .unwrap_err()
            .exit_code(),
        7
    );
    assert_eq!(
        s.gift("crumbelina", &codex, None, day)
            .unwrap_err()
            .exit_code(),
        7
    );
    assert!(s.load("clint", day).is_ok());
    assert!(s.act("crumbelina", &codex, feed(), day).is_ok());
    assert!(s.act("clint", &Actor::Human, feed(), day).is_ok());
    // The human may tend the agent's starter.
    assert!(
        s.act("crumbelina", &Actor::Human, Action::Stir, day + hours(1))
            .is_ok()
    );

    write_config(&dir, "[agents]\nshared = true\n");
    let r = s.act("clint", &codex, feed(), day + hours(12)).unwrap();
    assert!(r.file.carers.contains(&codex), "co-parenting is recorded");
    assert_eq!(r.file.last_actor, Some(codex.clone()));
    assert!(
        s.journal_add("clint", &codex, "fed Clint for you", day + hours(12))
            .unwrap()
            .entry
            .is_some()
    );
    assert_eq!(
        s.act(
            "clint",
            &codex,
            Action::Move { to: Place::Fridge },
            day + hours(13)
        )
        .unwrap_err()
        .exit_code(),
        7
    );
}
