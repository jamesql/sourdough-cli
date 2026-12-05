mod common;

use common::*;
use sourdough_store::gift::{decode, encode};
use sourdough_store::*;

fn grown(s: &Store) -> StarterFile {
    s.create_with(&Actor::Human, "Clint Yeastwood", mix(11), t0())
        .unwrap();
    for day in 1..=10 {
        s.act(
            "clint yeastwood",
            &Actor::Human,
            feed(),
            t0() + hours(24 * day),
        )
        .unwrap();
    }
    s.load("clint yeastwood", t0() + hours(24 * 10 + 6))
        .unwrap()
}

#[test]
fn round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let f = grown(&s);
    let code = s
        .gift(
            "clint yeastwood",
            &Actor::Human,
            Some("sam"),
            f.starter.as_of,
        )
        .unwrap();
    assert!(code.starts_with("SD1-"), "{code}");
    assert!(
        code[4..]
            .chars()
            .all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c)),
        "{code}"
    );
    let g = decode(&code).unwrap();
    assert_eq!(g, Gift::from_starter(&f, Some("sam")));
    assert_eq!(
        g.genome, f.starter.genome,
        "the genome survives bit for bit"
    );
    assert_eq!(g.maturity.to_bits(), f.starter.state.maturity.to_bits());
    assert_eq!(g.keeper.as_deref(), Some("sam"));
    // Case, spaces and hyphens do not matter.
    let messy = format!(
        "sd1-{}",
        code[4..]
            .to_lowercase()
            .chars()
            .collect::<Vec<_>>()
            .chunks(5)
            .map(|c| c.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join(" - ")
    );
    assert_eq!(decode(&messy).unwrap(), g);
    // Without a keeper label nothing personal is included.
    assert_eq!(
        decode(
            &s.gift("clint yeastwood", &Actor::Human, None, f.starter.as_of)
                .unwrap()
        )
        .unwrap()
        .keeper,
        None
    );
}

#[test]
fn corrupted_codes_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let f = grown(&s);
    let code = encode(&Gift::from_starter(&f, None));
    let alphabet: Vec<char> = "0123456789ABCDEFGHJKMNPQRSTVWXYZ".chars().collect();
    let chars: Vec<char> = code.chars().collect();
    let mut rejected = 0;
    for i in 4..chars.len() {
        for shift in [1, 7, 16] {
            let mut c = chars.clone();
            let p = alphabet.iter().position(|&a| a == c[i]).unwrap();
            c[i] = alphabet[(p + shift) % 32];
            let bad: String = c.into_iter().collect();
            assert!(decode(&bad).is_err(), "a change at {i} went unnoticed");
            rejected += 1;
        }
    }
    assert!(rejected > 100);
    for cut in [5, code.len() / 2, code.len() - 1] {
        assert!(decode(&code[..cut]).is_err(), "truncated at {cut}");
    }
    assert!(matches!(decode("SD2-ABC"), Err(GiftError::Prefix)));
    assert!(matches!(decode("hello"), Err(GiftError::Prefix)));
    assert!(matches!(decode("SD1-ABCU"), Err(GiftError::Character('U'))));
    assert!(
        code.len() < 200,
        "codes stay postable: {} characters",
        code.len()
    );
    assert!(decode("SD1-").is_err());
    let e = s.adopt("SD1-0000", &Actor::Human, None, t0()).unwrap_err();
    assert_eq!(e.exit_code(), 2);
}

#[test]
fn traits_that_differ_from_the_seed_travel_in_full() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let f = grown(&s);
    let mut g = Gift::from_starter(&f, None);
    let short = encode(&g);
    g.genome.traits.hardiness += 0.001;
    g.genome.personality = sourdough_sim::Personality::Stoic;
    let long = encode(&g);
    assert!(long.len() > short.len() + 80);
    assert_eq!(decode(&long).unwrap(), g);
    assert_eq!(decode(&short).unwrap(), Gift::from_starter(&f, None));
}

#[test]
fn adopt_creates_a_daughter() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let parent = grown(&s);
    let now = parent.starter.as_of;
    let code = s.gift("clint yeastwood", &Actor::Human, None, now).unwrap();

    let other = tempfile::tempdir().unwrap();
    let friend = store(&other);
    let later = now + hours(72);
    let d = friend
        .adopt(&code, &Actor::Human, None, later)
        .unwrap()
        .file;
    assert_eq!(d.name, "Clint Yeastwood II");
    assert_eq!(d.created_at, later);
    assert_eq!(d.starter.state.born_at, later, "a new birth time");
    assert_eq!(
        d.starter.genome.lineage.parent.as_deref(),
        Some("Clint Yeastwood")
    );
    assert_eq!(d.starter.genome.lineage.generation, 1);
    assert_eq!(d.starter.genome.traits, parent.starter.genome.traits);
    assert_eq!(d.starter.genome.seed, parent.starter.genome.seed);
    assert_eq!(d.starter.state.maturity, parent.starter.state.maturity);
    assert!(!d.is_dead());
    assert!(matches!(
        &friend.events(&d.id).unwrap()[0].event,
        EventKind::Adopted { generation: 1, .. }
    ));
    assert_eq!(friend.active_id(&Actor::Human).unwrap(), Some(d.id.clone()));

    // A granddaughter is generation 2 with the suffix advanced, not appended.
    let code2 = friend
        .gift(&d.id, &Actor::Human, None, later + hours(1))
        .unwrap();
    let g = s
        .adopt(&code2, &Actor::Human, None, later + hours(2))
        .unwrap()
        .file;
    assert_eq!(g.name, "Clint Yeastwood III");
    assert_eq!(g.starter.genome.lineage.generation, 2);
    // Adopting the same code twice gives a numbered name, not an error.
    assert_eq!(
        friend
            .adopt(&code, &Actor::Human, None, later)
            .unwrap()
            .file
            .name,
        "Clint Yeastwood II (2)"
    );
    assert_eq!(
        friend
            .adopt(&code, &Actor::Human, Some("Junior"), later)
            .unwrap()
            .file
            .name,
        "Junior"
    );

    // Agents need agents.gifts.
    assert_eq!(
        friend
            .adopt(&code, &agent("codex"), None, later)
            .unwrap_err()
            .exit_code(),
        7
    );
    write_config(&other, "[agents]\ngifts = true\n");
    assert_eq!(
        friend
            .adopt(&code, &agent("codex"), None, later)
            .unwrap()
            .file
            .keeper,
        agent("codex")
    );
}
