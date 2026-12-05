//! Many writers at once, in threads and in separate processes, with readers
//! looping throughout. Afterwards the snapshot must parse, every recorded event
//! must be in the log exactly once and in order, and no reader may ever have
//! failed to parse what it read.

mod common;

use std::collections::BTreeSet;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use common::*;
use sourdough_sim::Outcome;
use sourdough_store::*;

const CHILD_HOME: &str = "SOURDOUGH_STORE_TEST_CHILD_HOME";
const CHILD_INDEX: &str = "SOURDOUGH_STORE_TEST_CHILD_INDEX";
const FEEDS: i64 = 12;

/// Stress tests contend hard for the lock; wait rather than fail with `Locked`.
fn patient(store: Store) -> Store {
    store.with_lock_timeout(Duration::from_secs(60))
}

fn setup(dir: &tempfile::TempDir) -> String {
    write_config(dir, "[agents]\nshared = true\n");
    store(dir)
        .create_with(&Actor::Human, "Clint", mix(5), t0())
        .unwrap()
        .file
        .id
}

/// One writer's work: feeds at distinct times, three journal entries. Returns
/// the log sequence numbers of everything it recorded.
fn work(s: &Store, id: &str, actor: &Actor, index: i64) -> Vec<u64> {
    let mut seqs = Vec::new();
    for k in 0..FEEDS {
        // Distinct hours, more than the 20-minute feed window apart, and close
        // enough together that the starter stays alive whatever order they land in.
        let now = t0() + hours(24 + index * FEEDS + k);
        let r = s.act(id, actor, feed(), now).expect("act");
        if let Some(seq) = r.seq {
            seqs.push(seq);
        }
        assert!(
            matches!(r.outcome, Outcome::Fed { .. } | Outcome::AlreadyFed { .. }),
            "{actor}: {:?}",
            r.outcome
        );
        if k % 4 == 0 {
            let text = format!("{actor} note {k}");
            let j = s
                .journal_add(id, actor, &text, t0() + hours(30))
                .expect("journal");
            seqs.push(j.entry.expect("within the daily limit").seq);
        }
    }
    seqs
}

/// Loops lock-free reads until told to stop; panics on any failure.
fn reader(
    s: Store,
    id: String,
    stop: Arc<AtomicBool>,
    reads: Arc<AtomicU64>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut i = 0i64;
        while !stop.load(Ordering::Relaxed) {
            let f = s
                .load(&id, t0() + hours(24 * 30 + i % 7))
                .unwrap_or_else(|e| panic!("reader failed to load: {e}"));
            assert_eq!(f.id, id);
            s.journal(&id)
                .unwrap_or_else(|e| panic!("reader failed to read the journal: {e}"));
            assert!(
                !s.list()
                    .unwrap_or_else(|e| panic!("reader failed to list: {e}"))
                    .is_empty()
            );
            reads.fetch_add(1, Ordering::Relaxed);
            i += 1;
        }
    })
}

fn check_log(s: &Store, id: &str, recorded: &[(Actor, u64)], journal_entries: usize) {
    let file = s.load(id, t0() + hours(24 * 40)).unwrap();
    let events = s.events(id).unwrap();
    assert_eq!(
        file.seq as usize,
        events.len(),
        "every event in the snapshot's count is in the log"
    );
    for (i, e) in events.iter().enumerate() {
        assert_eq!(
            e.seq,
            i as u64 + 1,
            "log is in order with no gaps or duplicates"
        );
    }
    let unique: BTreeSet<u64> = recorded.iter().map(|(_, s)| *s).collect();
    assert_eq!(
        unique.len(),
        recorded.len(),
        "no two writers were given the same sequence number"
    );
    for (actor, seq) in recorded {
        assert_eq!(
            &events[*seq as usize - 1].actor,
            actor,
            "event {seq} belongs to {actor}"
        );
    }
    let switches = events
        .windows(2)
        .filter(|w| w[0].actor != w[1].actor)
        .count();
    println!("{} events, {switches} changes of writer", events.len());
    // Created + everything the writers recorded.
    assert_eq!(events.len(), 1 + recorded.len(), "no event lost");
    assert_eq!(s.journal(id).unwrap().len(), journal_entries);
    // Nothing left behind but whole files.
    for entry in std::fs::read_dir(s.paths().starters()).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().to_string();
        assert!(!name.ends_with(".tmp"), "temp file left behind: {name}");
    }
}

#[test]
fn many_threads_feed_and_journal_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let id = setup(&dir);
    let stop = Arc::new(AtomicBool::new(false));
    let reads = Arc::new(AtomicU64::new(0));
    let readers: Vec<_> = (0..2)
        .map(|_| reader(store(&dir), id.clone(), stop.clone(), reads.clone()))
        .collect();

    let writers: Vec<_> = (0..8)
        .map(|i| {
            let s = patient(store(&dir));
            let id = id.clone();
            thread::spawn(move || {
                let actor = if i == 0 {
                    Actor::Human
                } else {
                    agent(&format!("w{i}"))
                };
                work(&s, &id, &actor, i)
                    .into_iter()
                    .map(|q| (actor.clone(), q))
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let recorded: Vec<(Actor, u64)> = writers
        .into_iter()
        .flat_map(|w| w.join().expect("writer panicked"))
        .collect();
    stop.store(true, Ordering::Relaxed);
    for r in readers {
        r.join().expect("reader panicked");
    }
    assert!(reads.load(Ordering::Relaxed) > 0);
    check_log(&store(&dir), &id, &recorded, 8 * 3);
}

/// Run by `many_processes_feed_and_journal_at_once` in child processes; does
/// nothing when run as an ordinary test.
#[test]
fn child_worker() {
    let (Ok(home), Ok(index)) = (std::env::var(CHILD_HOME), std::env::var(CHILD_INDEX)) else {
        return;
    };
    let index: i64 = index.parse().unwrap();
    // Start together with the others, so the writes really interleave.
    let go = std::path::Path::new(&home).join("go");
    while !go.exists() {
        thread::sleep(Duration::from_millis(1));
    }
    let s = patient(Store::at(Paths::at(&home)).with_time_zone(jiff::tz::TimeZone::UTC));
    let actor = agent(&format!("p{index}"));
    let seqs = work(&s, "clint", &actor, index);
    let list: Vec<String> = seqs.iter().map(u64::to_string).collect();
    println!(
        "
SEQS {actor} {}",
        list.join(",")
    );
}

#[test]
fn many_processes_feed_and_journal_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let id = setup(&dir);
    let stop = Arc::new(AtomicBool::new(false));
    let reads = Arc::new(AtomicU64::new(0));
    let rd = reader(store(&dir), id.clone(), stop.clone(), reads.clone());

    let exe = std::env::current_exe().unwrap();
    let children: Vec<_> = (0..4)
        .map(|i| {
            Command::new(&exe)
                .args(["child_worker", "--exact", "--nocapture", "--test-threads=1"])
                .env(CHILD_HOME, dir.path())
                .env(CHILD_INDEX, (i + 1).to_string())
                .output_spawn()
        })
        .collect();
    std::fs::write(dir.path().join("go"), "").unwrap();
    // This process writes too, as the human, while the children run.
    let mine: Vec<(Actor, u64)> = work(&patient(store(&dir)), &id, &Actor::Human, 0)
        .into_iter()
        .map(|q| (Actor::Human, q))
        .collect();

    let mut recorded = mine;
    for child in children {
        let out = child.wait_with_output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "child failed:\n{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let line = stdout
            .lines()
            .find_map(|l| l.split_once("SEQS ").map(|(_, rest)| rest))
            .unwrap_or_else(|| panic!("no result:\n{stdout}"));
        let (actor, seqs) = line.split_once(' ').unwrap();
        let actor: Actor = actor.parse().unwrap();
        recorded.extend(
            seqs.split(',')
                .filter(|s| !s.is_empty())
                .map(|s| (actor.clone(), s.parse().unwrap())),
        );
    }
    stop.store(true, Ordering::Relaxed);
    rd.join().expect("reader panicked");
    assert!(reads.load(Ordering::Relaxed) > 0);
    check_log(&store(&dir), &id, &recorded, 5 * 3);
}

trait SpawnPiped {
    fn output_spawn(&mut self) -> std::process::Child;
}

impl SpawnPiped for Command {
    fn output_spawn(&mut self) -> std::process::Child {
        self.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    }
}
