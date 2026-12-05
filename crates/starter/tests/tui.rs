//! The TUI driven through `update` and `view` with scripted input, ratatui's
//! `TestBackend` and a virtual clock. Snapshots cover the chrome (panel,
//! status line, hints, overlays), not the jar's pixels, which belong to the
//! renderer's own tests.

use std::path::PathBuf;

use jiff::SignedDuration;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use sourdough::clock::Clock;
use sourdough::tui::app::{App, Cmd, Msg, Overlay, Screen};
use sourdough::tui::{dump, fixture, view};
use sourdough_render::{Caps, ColorTier};
use sourdough_sim::{Action, FlourMix};
use sourdough_store::{Actor, Store};

fn caps() -> Caps {
    Caps::default()
}

fn draw(app: &mut App, size: (u16, u16)) -> Buffer {
    let mut term = Terminal::new(TestBackend::new(size.0, size.1)).unwrap();
    term.draw(|f| view::draw(app, f)).unwrap();
    term.backend().buffer().clone()
}

/// The text in `r`, with the jar's block glyphs blanked out.
fn text(buf: &Buffer, r: Rect) -> String {
    let mut out = String::new();
    for y in r.y..r.y + r.height {
        let mut row = String::new();
        for x in r.x..r.x + r.width {
            let s = buf[(x, y)].symbol();
            let blank = s.chars().all(|c| ('\u{2580}'..='\u{259f}').contains(&c));
            row.push_str(if blank { " " } else { s });
        }
        out.push_str(row.trim_end());
        out.push('\n');
    }
    out
}

fn all_text(buf: &Buffer) -> String {
    text(buf, buf.area)
}

fn press(app: &mut App, code: KeyCode) -> Vec<Cmd> {
    app.update(fixture::key(code))
}

#[test]
fn adoption_names_and_mixes_a_starter() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, clock) = fixture::app(dir.path(), "empty", (100, 30), caps()).unwrap();
    assert!(matches!(app.screen, Screen::Adoption(_)));
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(screen.contains("Which flour?"), "{screen}");
    press(&mut app, KeyCode::Down); // rye
    press(&mut app, KeyCode::Enter);
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(screen.contains("What will you call it?"), "{screen}");
    for _ in 0..40 {
        press(&mut app, KeyCode::Backspace);
    }
    fixture::type_str(&mut app, "Rye-an Gosling");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.screen, Screen::Kitchen));
    let live = app.live.as_ref().unwrap();
    assert_eq!(live.name(), "Rye-an Gosling");
    assert_eq!(live.report.file.starter.genome.birth_flour, FlourMix::RYE);
    assert!(app.reveal.is_some(), "the name reveal plays");
    fixture::settle(&mut app, &clock, 1.0);
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(screen.contains("Welcome, Rye-an"), "{screen}");
    // It is really saved.
    let store = Store::open(Some(dir.path())).unwrap();
    assert_eq!(store.list().unwrap().len(), 1);
}

#[test]
fn feeding_plays_the_sequence_and_a_second_feed_is_a_no_op() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, clock) = fixture::app(dir.path(), "hungry", (100, 30), caps()).unwrap();
    let feeds = app.live.as_ref().unwrap().report.file.starter.state.feeds;
    press(&mut app, KeyCode::Char('f'));
    assert!(matches!(app.overlay, Some(Overlay::FeedSeq(_))));
    let mid = all_text(&draw(&mut app, (100, 30)));
    assert!(mid.contains("Pouring off the discard"), "{mid}");
    fixture::settle(&mut app, &clock, 1.0);
    let flour = all_text(&draw(&mut app, (100, 30)));
    assert!(flour.contains("In goes the flour"), "{flour}");
    fixture::settle(&mut app, &clock, 4.0);
    assert!(app.overlay.is_none(), "about four seconds, then done");
    assert!(
        app.note
            .as_ref()
            .unwrap()
            .text
            .starts_with("Fed Clint Yeastwood")
    );
    assert_eq!(
        app.live.as_ref().unwrap().report.file.starter.state.feeds,
        feeds + 1
    );

    press(&mut app, KeyCode::Char('f'));
    assert!(app.overlay.is_none());
    assert!(app.note.as_ref().unwrap().text.contains("that counts"));

    // Skippable: any key ends the sequence.
    clock.advance(SignedDuration::from_mins(30));
    press(&mut app, KeyCode::Char('f'));
    assert!(matches!(app.overlay, Some(Overlay::FeedSeq(_))));
    press(&mut app, KeyCode::Char('x'));
    assert!(app.overlay.is_none());
}

#[test]
fn feed_options_change_the_recipe_and_it_is_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _clock) = fixture::app(dir.path(), "hungry", (100, 30), caps()).unwrap();
    press(&mut app, KeyCode::Char('F'));
    let panel = all_text(&draw(&mut app, (100, 30)));
    assert!(
        panel.contains("Ratio") && panel.contains("Hydration"),
        "{panel}"
    );
    press(&mut app, KeyCode::Right); // 1:2:2
    press(&mut app, KeyCode::Right); // 1:5:5
    press(&mut app, KeyCode::Down);
    for _ in 0..6 {
        press(&mut app, KeyCode::Left); // keep 20 g
    }
    press(&mut app, KeyCode::Enter);
    let r = app.live.as_ref().unwrap().recipe;
    assert_eq!((r.keep_g, r.flour_g, r.water_g), (20.0, 100.0, 100.0));
    // A fresh app reads the last recipe from the log.
    let store = Store::open(Some(dir.path())).unwrap();
    let id = app.live.as_ref().unwrap().id().to_string();
    let events = store.events(&id).unwrap();
    let file = store.load(&id, app.now()).unwrap();
    let last = sourdough::recipe::Recipe::last_or_default(&file, &events);
    assert_eq!(last.ratio_label(), "1:5:5");
}

#[test]
fn small_actions_rename_and_journal() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, clock) = fixture::app(dir.path(), "day3", (100, 30), caps()).unwrap();
    press(&mut app, KeyCode::Char('s'));
    assert!(app.note.as_ref().unwrap().text.starts_with("Stirred"));
    press(&mut app, KeyCode::Char('h'));
    assert!(app.note.as_ref().unwrap().text.contains("no hooch"));
    press(&mut app, KeyCode::Char('d'));
    assert!(matches!(app.overlay, Some(Overlay::Confirm(_))));
    let confirm = all_text(&draw(&mut app, (100, 30)));
    assert!(confirm.contains("Press d again"), "{confirm}");
    press(&mut app, KeyCode::Char('d'));
    assert!(app.note.as_ref().unwrap().text.starts_with("Discarded"));
    press(&mut app, KeyCode::Char('r'));
    assert!(app.note.as_ref().unwrap().text.contains("fridge"));
    press(&mut app, KeyCode::Char('r'));
    assert!(
        app.note
            .as_ref()
            .unwrap()
            .text
            .contains("back on the counter")
    );
    press(&mut app, KeyCode::Char('b'));
    assert!(app.note.as_ref().unwrap().text.contains("bake"));
    press(&mut app, KeyCode::Char(' '));

    press(&mut app, KeyCode::Char('n'));
    for _ in 0..40 {
        press(&mut app, KeyCode::Backspace);
    }
    fixture::type_str(&mut app, "Clint Eastwood");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.live.as_ref().unwrap().name(), "Clint Eastwood");

    press(&mut app, KeyCode::Char('j'));
    assert!(matches!(app.screen, Screen::Journal(_)));
    press(&mut app, KeyCode::Char('a'));
    fixture::type_str(&mut app, "Smells like apples and ambition.");
    press(&mut app, KeyCode::Enter);
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(
        screen.contains("Smells like apples and ambition."),
        "{screen}"
    );
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.screen, Screen::Kitchen));

    press(&mut app, KeyCode::Char('?'));
    let help = all_text(&draw(&mut app, (100, 30)));
    assert!(help.contains("feed with the last recipe"), "{help}");
    press(&mut app, KeyCode::Char('z'));
    assert!(app.overlay.is_none());
    fixture::settle(&mut app, &clock, 0.1);
}

#[test]
fn the_shelf_switches_starters() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _clock) = fixture::app(dir.path(), "day3", (100, 30), caps()).unwrap();
    press(&mut app, KeyCode::Tab);
    let shelf = all_text(&draw(&mut app, (100, 30)));
    assert!(shelf.contains("Clint Yeastwood"), "{shelf}");
    assert!(shelf.contains("kept by agent:claude-code"), "{shelf}");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.screen, Screen::Kitchen));
    assert_eq!(app.live.as_ref().unwrap().name(), "Crumbelina");
    let panel = all_text(&draw(&mut app, (100, 30)));
    assert!(panel.contains("kept by agent:claude-code"), "{panel}");
}

#[test]
fn quitting_saves_and_tomorrow_it_has_aged_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, clock) = fixture::app(dir.path(), "day3", (100, 30), caps()).unwrap();
    let age = app.live.as_ref().unwrap().report.age_days();
    let cmds = press(&mut app, KeyCode::Char('q'));
    assert!(cmds.contains(&Cmd::Quit));
    assert!(app.persist());
    let store = Store::open(Some(dir.path())).unwrap();
    let saved = store.list().unwrap();
    let clint = saved.iter().find(|f| f.name == "Clint Yeastwood").unwrap();
    assert_eq!(
        clint.starter.as_of,
        clock.now(),
        "saved as of quitting time"
    );

    clock.advance(SignedDuration::from_hours(24));
    let next = App::new(
        Store::open(Some(dir.path())).unwrap(),
        Actor::Human,
        None,
        Box::new(clock.clone()),
        caps(),
        (100, 30),
    );
    let later = next.live.as_ref().unwrap().report.age_days();
    assert!((later - age - 1.0).abs() < 0.01, "{age} -> {later}");

    // Ctrl+C quits too.
    let mut app = next;
    let cmds = app.update(Msg::Key(KeyEvent::new(
        KeyCode::Char('c'),
        KeyModifiers::CONTROL,
    )));
    assert!(cmds.contains(&Cmd::Quit));
}

#[test]
fn the_sim_ticks_each_second_and_saves_every_five_minutes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, clock) = fixture::app(dir.path(), "day3", (100, 30), caps()).unwrap();
    let store = Store::open(Some(dir.path())).unwrap();
    let as_of = |s: &Store| {
        s.list()
            .unwrap()
            .into_iter()
            .find(|f| f.name == "Clint Yeastwood")
            .unwrap()
            .starter
            .as_of
    };
    let before = as_of(&store);
    let shown = app.live.as_ref().unwrap().report.now;
    fixture::settle(&mut app, &clock, 3.0);
    assert!(
        app.live.as_ref().unwrap().report.now > shown,
        "advanced in memory"
    );
    assert_eq!(as_of(&store), before, "but not written yet");
    clock.advance(SignedDuration::from_mins(5));
    fixture::settle(&mut app, &clock, 0.1);
    assert!(as_of(&store) > before, "written after five minutes");
    // Our own save is not mistaken for someone else's care.
    fixture::settle(&mut app, &clock, 3.0);
    assert!(app.overlay.is_none());
}

#[test]
fn an_outside_feed_plays_with_a_note_saying_who() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config.toml"), "[agents]\nshared = true\n").unwrap();
    let (mut app, clock) = fixture::app(dir.path(), "hungry", (100, 30), caps()).unwrap();
    // Another process: an agent feeding the human's starter.
    let other = Store::open(Some(dir.path())).unwrap();
    let agent = Actor::agent("codex").unwrap();
    other
        .act(
            "Clint Yeastwood",
            &agent,
            Action::feed_ratio(50.0, 1.0, FlourMix::WHOLEMEAL),
            clock.now(),
        )
        .unwrap();
    // File times can be coarse; make sure the change is visible.
    std::thread::sleep(std::time::Duration::from_millis(20));
    fixture::settle(&mut app, &clock, 2.5);
    match &app.overlay {
        Some(Overlay::FeedSeq(seq)) => assert_eq!(seq.by.as_deref(), Some("agent:codex")),
        _ => panic!("expected the feed sequence, note: {:?}", app.note),
    }
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(screen.contains("fed by agent:codex"), "{screen}");
}

#[test]
fn death_goes_to_the_memorial_and_laying_to_rest_works() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _clock) = fixture::app(dir.path(), "dead", (100, 30), caps()).unwrap();
    assert!(matches!(app.screen, Screen::Memorial(_)));
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(screen.contains("Clint Yeastwood has died."), "{screen}");
    assert!(screen.contains("not a verdict on you"), "{screen}");
    press(&mut app, KeyCode::Enter);
    fixture::type_str(&mut app, "Brave to the last.");
    press(&mut app, KeyCode::Enter);
    assert!(app.live.is_none());
    let store = Store::open(Some(dir.path())).unwrap();
    let m = store.memorial().unwrap();
    assert_eq!(m[0].epitaph.as_deref(), Some("Brave to the last."));
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(screen.contains("Brave to the last."), "{screen}");
    press(&mut app, KeyCode::Esc);
    // The agent's starter is not the human's; with none of its own, adoption.
    assert!(matches!(app.screen, Screen::Adoption(_)));
}

#[test]
fn every_screen_draws_at_every_size_without_panicking() {
    let sizes = [
        (1, 1),
        (20, 8),
        (40, 15),
        (59, 19),
        (60, 20),
        (80, 24),
        (99, 29),
        (100, 30),
        (120, 35),
        (140, 40),
        (200, 60),
    ];
    for scenario in fixture::SCENARIOS {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _clock) = fixture::app(dir.path(), scenario, (100, 30), caps()).unwrap();
        for keys in [
            &[][..],
            &[KeyCode::Char('?')],
            &[KeyCode::Char('F')],
            &[KeyCode::Char('n')],
            &[KeyCode::Char('d')],
            &[KeyCode::Tab],
            &[KeyCode::Char('j')],
            &[KeyCode::Char('m')],
        ] {
            for k in keys {
                press(&mut app, *k);
            }
            for &(w, h) in &sizes {
                app.update(Msg::Resize(w, h));
                draw(&mut app, (w, h));
            }
            press(&mut app, KeyCode::Esc);
            if matches!(app.screen, Screen::Adoption(_)) && *scenario != "empty" {
                break;
            }
        }
    }
}

#[test]
fn every_colour_tier_draws() {
    for tier in ColorTier::ALL {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _clock) = fixture::app(
            dir.path(),
            "peak",
            (100, 30),
            Caps::default().with_color(tier),
        )
        .unwrap();
        let buf = draw(&mut app, (100, 30));
        assert!(all_text(&buf).contains("Clint Yeastwood"));
    }
}

// ----------------------------------------------------------------- snapshots

#[test]
fn snapshot_comfortable_panel() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _clock) = fixture::app(dir.path(), "peak", (100, 30), caps()).unwrap();
    let buf = draw(&mut app, (100, 30));
    let lay = view::kitchen_layout(buf.area);
    let mut s = text(&buf, lay.panel.unwrap());
    s.push_str(&text(&buf, lay.hints.unwrap()));
    insta::assert_snapshot!("comfortable_panel_peak", s);
}

#[test]
fn snapshot_compact_chrome() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _clock) = fixture::app(dir.path(), "hooch", (80, 24), caps()).unwrap();
    let buf = draw(&mut app, (80, 24));
    let lay = view::kitchen_layout(buf.area);
    let mut s = text(&buf, lay.status.unwrap());
    s.push_str(&text(&buf, lay.hints.unwrap()));
    insta::assert_snapshot!("compact_chrome_hooch", s);
}

#[test]
fn snapshot_luxurious_strip_and_help() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _clock) = fixture::app(dir.path(), "fridge", (140, 40), caps()).unwrap();
    let buf = draw(&mut app, (140, 40));
    let lay = view::kitchen_layout(buf.area);
    let mut s = text(&buf, lay.panel.unwrap());
    let strip = lay.strip.unwrap();
    // The journal half of the strip (the jars are pixels).
    s.push_str(&text(
        &buf,
        Rect::new(strip.x + 19, strip.y, strip.width - 19, strip.height),
    ));
    insta::assert_snapshot!("luxurious_panel_fridge", s);
    press(&mut app, KeyCode::Char('?'));
    let buf = draw(&mut app, (140, 40));
    insta::assert_snapshot!("help_overlay", text(&buf, Rect::new(40, 8, 60, 22)));
}

// ----------------------------------------------------------------- frames

fn frames_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("frames");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_png(path: &std::path::Path, img: &dump::Image) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.w as u32, img.h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(&img.px)
        .unwrap();
}

/// Writes kitchen frames at the three reference sizes to
/// `target/tmp/frames/` for eyeballing.
#[test]
fn dump_kitchen_frames() {
    let dir = frames_dir();
    for scenario in ["peak", "hooch", "fridge", "fresh"] {
        for size in [(80u16, 24u16), (100, 30), (140, 40)] {
            let home = tempfile::tempdir().unwrap();
            let (mut app, _clock) = fixture::app(home.path(), scenario, size, caps()).unwrap();
            let area = Rect::new(0, 0, size.0, size.1);
            let mut buf = Buffer::empty(area);
            view::render(&mut app, area, &mut buf);
            let img = dump::buffer_image(&buf, 12);
            assert_eq!(img.w, size.0 as usize * 12);
            write_png(
                &dir.join(format!("{scenario}_{}x{}.png", size.0, size.1)),
                &img,
            );
        }
    }
}

// ----------------------------------------------------------------- the bake

#[test]
fn b_says_why_not_until_ready_then_starts_a_bake() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _clock) = fixture::app(dir.path(), "day3", (100, 30), caps()).unwrap();
    press(&mut app, KeyCode::Char('b'));
    assert!(app.note.as_ref().unwrap().text.contains("Not ready"));
    assert!(matches!(app.screen, Screen::Kitchen));

    let dir = tempfile::tempdir().unwrap();
    let (mut app, clock) = fixture::app(dir.path(), "ready", (100, 30), caps()).unwrap();
    press(&mut app, KeyCode::Char('b'));
    assert!(
        matches!(app.overlay, Some(Overlay::Confirm(_))),
        "asks first"
    );
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(screen.contains("Press b again"), "{screen}");
    press(&mut app, KeyCode::Char('b'));
    assert!(matches!(app.screen, Screen::Bake(_)));
    let live = app.live.as_ref().unwrap();
    assert_eq!(
        live.bake.as_ref().unwrap().info.stage(),
        sourdough_sim::BakeStage::Levain
    );
    fixture::settle(&mut app, &clock, 1.0);
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(screen.contains("Clint Yeastwood's dough"), "{screen}");
    assert!(screen.contains("levain building"), "{screen}");
    assert!(screen.contains("mix the flour and water"), "{screen}");
    // The recipe is a key away.
    press(&mut app, KeyCode::Char('r'));
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(screen.contains("500 g flour"), "{screen}");
    // Back in the kitchen the dough sits beside the jar, with what is next.
    press(&mut app, KeyCode::Esc);
    let buf = draw(&mut app, (100, 30));
    let lay = view::kitchen_layout(buf.area);
    let panel = text(&buf, lay.panel.unwrap());
    assert!(panel.contains("Dough"), "{panel}");
    assert!(panel.contains("levain building"), "{panel}");
    assert!(panel.contains("Next"), "{panel}");
    let (_, dough) = view::split_scene(lay.scene, true, lay.bp);
    let dough = dough.expect("a dough area beside the jar");
    assert!(
        text(&buf, dough).contains("mix the flour"),
        "{}",
        text(&buf, dough)
    );
    // It is really saved: a bake file, and the levain out of the jar.
    let store = Store::open(Some(dir.path())).unwrap();
    assert!(
        store
            .bake("clint yeastwood", clock.now())
            .unwrap()
            .is_some()
    );
}

#[test]
fn steps_from_the_bake_screen_and_the_dough_in_the_kitchen() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, clock) = fixture::app(dir.path(), "bulk", (100, 30), caps()).unwrap();
    let buf = draw(&mut app, (100, 30));
    let panel = text(&buf, view::kitchen_layout(buf.area).panel.unwrap());
    assert!(panel.contains("bulk fermentation"), "{panel}");
    press(&mut app, KeyCode::Char('b'));
    assert!(matches!(app.screen, Screen::Bake(_)));
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(screen.contains("shape a batard"), "{screen}");
    assert!(screen.contains("Rise"), "{screen}");
    // Enter takes the selected (due) step: shaping ends bulk.
    press(&mut app, KeyCode::Enter);
    let stage = app
        .live
        .as_ref()
        .unwrap()
        .bake
        .as_ref()
        .unwrap()
        .info
        .stage();
    assert_eq!(stage, sourdough_sim::BakeStage::BenchRest);
    assert!(app.note.as_ref().unwrap().text.contains("Bulk ended"));
    // A step out of order is not offered; a number picks from the list.
    fixture::settle(&mut app, &clock, 0.5);
    press(&mut app, KeyCode::Char('1'));
    let stage = app
        .live
        .as_ref()
        .unwrap()
        .bake
        .as_ref()
        .unwrap()
        .info
        .stage();
    assert_eq!(stage, sourdough_sim::BakeStage::Proof);
    // Giving up asks twice.
    press(&mut app, KeyCode::Char('x'));
    assert!(matches!(app.overlay, Some(Overlay::Confirm(_))));
    press(&mut app, KeyCode::Char('n'));
    assert!(app.live.as_ref().unwrap().bake.is_some());
}

#[test]
fn slicing_plays_the_reveal_and_lands_on_the_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, clock) = fixture::app(dir.path(), "cooling", (140, 40), caps()).unwrap();
    press(&mut app, KeyCode::Char('b'));
    press(&mut app, KeyCode::Enter); // slice it
    assert!(matches!(app.screen, Screen::Verdict(_)));
    assert!(app.live.as_ref().unwrap().bake.is_none());
    // The knife: the loaf's name over the picture, no verdict yet.
    fixture::settle(&mut app, &clock, 0.5);
    let screen = all_text(&draw(&mut app, (140, 40)));
    assert!(screen.contains("Loaf #1 from Clint Yeastwood"), "{screen}");
    assert!(screen.contains("The knife goes in"), "{screen}");
    assert!(!screen.contains("Oven spring"));
    // Halfway through the words: the meters, not yet the tasting note.
    fixture::settle(&mut app, &clock, 9.5);
    let screen = all_text(&draw(&mut app, (140, 40)));
    assert!(screen.contains("Oven spring"), "{screen}");
    assert!(!screen.contains("Tasting note"), "{screen}");
    // The end: causes in plain words, the tasting note, the code.
    fixture::settle(&mut app, &clock, 12.0);
    let screen = all_text(&draw(&mut app, (140, 40)));
    for want in ["Why", "Tasting note", "Code SD1-", "Proof"] {
        assert!(screen.contains(want), "{want}: {screen}");
    }
    // Enter replays from the knife; esc goes home; the loaf is in the breadbox.
    press(&mut app, KeyCode::Enter);
    fixture::settle(&mut app, &clock, 0.3);
    let screen = all_text(&draw(&mut app, (140, 40)));
    assert!(screen.contains("The knife goes in"), "{screen}");
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.screen, Screen::Kitchen));
    assert_eq!(app.live.as_ref().unwrap().loaves.len(), 1);
    let screen = all_text(&draw(&mut app, (140, 40)));
    assert!(
        screen.contains("#1 open") || screen.contains("#1 "),
        "{screen}"
    );
}

#[test]
fn the_breadbox_shows_every_loaf_and_replays_the_slice() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, clock) = fixture::app(dir.path(), "baked", (100, 30), caps()).unwrap();
    press(&mut app, KeyCode::Char('l'));
    assert!(matches!(app.screen, Screen::Breadbox(_)));
    fixture::settle(&mut app, &clock, 0.5);
    let screen = all_text(&draw(&mut app, (100, 30)));
    for want in [
        "The breadbox",
        "#1 Clint Yeastwood",
        "starter age",
        "kept by human",
        "Oven spring",
    ] {
        assert!(screen.contains(want), "{want}: {screen}");
    }
    press(&mut app, KeyCode::Char('v')); // the crumb instead of the turning loaf
    draw(&mut app, (100, 30));
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.screen, Screen::Verdict(_)));
    press(&mut app, KeyCode::Esc);
    assert!(
        matches!(app.screen, Screen::Breadbox(_)),
        "back to the breadbox"
    );
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.screen, Screen::Kitchen));

    // An empty breadbox says how to fill it.
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _clock) = fixture::app(dir.path(), "peak", (100, 30), caps()).unwrap();
    press(&mut app, KeyCode::Char('l'));
    let screen = all_text(&draw(&mut app, (100, 30)));
    assert!(screen.contains("The breadbox is empty"), "{screen}");
}

#[test]
fn every_bake_screen_draws_at_every_size_without_panicking() {
    let sizes = [
        (40u16, 12u16),
        (60, 20),
        (80, 24),
        (100, 30),
        (140, 40),
        (220, 60),
    ];
    let dir = tempfile::tempdir().unwrap();
    for scenario in fixture::BAKE_SCENARIOS.iter().chain(["baked"].iter()) {
        let home = dir.path().join(scenario);
        let (mut app, clock) = fixture::app(&home, scenario, (100, 30), caps()).unwrap();
        for size in sizes {
            app.update(Msg::Resize(size.0, size.1));
            draw(&mut app, size);
        }
        press(
            &mut app,
            KeyCode::Char(if *scenario == "baked" { 'l' } else { 'b' }),
        );
        for size in sizes {
            app.update(Msg::Resize(size.0, size.1));
            draw(&mut app, size);
        }
        if *scenario == "cooling" {
            press(&mut app, KeyCode::Enter);
            for t in [0.2f32, 4.0, 6.0, 14.0] {
                fixture::settle(&mut app, &clock, t);
                for size in sizes {
                    draw(&mut app, size);
                }
            }
        }
    }
}

#[test]
fn the_demo_timelapse_bakes_a_loaf_deterministically_in_a_sandbox() {
    use sourdough::cli::{ScriptArg, TimelapseArgs};
    let args = TimelapseArgs {
        script: ScriptArg::Demo,
        seed: 7,
        ..Default::default()
    };
    let mut seen = Vec::new();
    let mut shots: Vec<String> = Vec::new();
    let p = sourdough::timelapse::run_offscreen(&args, (100, 30), caps(), 15.0, 200.0, |p| {
        let name = match &p.app.screen {
            Screen::Kitchen => "kitchen",
            Screen::Bake(_) => "bake",
            Screen::Verdict(_) => "verdict",
            _ => "other",
        };
        if seen.last() != Some(&name) {
            seen.push(name);
        }
        if (p.real * 15.0).round() as i64 % 150 == 0 {
            shots.push(all_text(&draw(&mut p.app, (100, 30))));
        }
    })
    .unwrap();
    assert!(p.done(), "finished in {:.0} s", p.real);
    assert!(
        (45.0..95.0).contains(&p.real),
        "about a minute, not {:.0} s",
        p.real
    );
    assert_eq!(seen, ["kitchen", "bake", "verdict"]);
    assert_eq!(p.app.store.breadbox().unwrap().len(), 1, "a baked loaf");
    // A sandbox: a temporary directory, never the real saves.
    assert!(p.app.store.paths().data.starts_with(std::env::temp_dir()));
    assert!(
        shots.iter().all(|s| s.contains("TIME-LAPSE")),
        "always labelled"
    );
    // The same seed plays the same frames.
    let mut again: Vec<String> = Vec::new();
    sourdough::timelapse::run_offscreen(&args, (100, 30), caps(), 15.0, 200.0, |p| {
        if (p.real * 15.0).round() as i64 % 150 == 0 {
            again.push(all_text(&draw(&mut p.app, (100, 30))));
        }
    })
    .unwrap();
    assert_eq!(shots, again);
}

#[test]
fn the_other_timelapse_scripts_play_to_their_end() {
    use sourdough::cli::{ScriptArg, TimelapseArgs};
    for (script, want) in [
        (ScriptArg::Neglect, "memorial"),
        (ScriptArg::Bake, "verdict"),
        (ScriptArg::Rescue, "kitchen"),
    ] {
        let args = TimelapseArgs {
            script,
            seed: 3,
            speed: Some("1d=2s".into()),
            ..Default::default()
        };
        let p = sourdough::timelapse::run_offscreen(&args, (100, 30), caps(), 10.0, 300.0, |_| {})
            .unwrap();
        assert!(p.done(), "{script:?} ends ({:.0} s)", p.real);
        let end = match &p.app.screen {
            Screen::Memorial(_) => "memorial",
            Screen::Verdict(_) => "verdict",
            Screen::Kitchen => "kitchen",
            _ => "other",
        };
        assert_eq!(end, want, "{script:?}");
    }
}

/// Writes the bake screens, the verdict and the breadbox at the three
/// reference sizes to `target/tmp/frames/`.
#[test]
fn dump_bake_frames() {
    let dir = frames_dir();
    for size in [(80u16, 24u16), (100, 30), (140, 40)] {
        let tag = format!("{}x{}", size.0, size.1);
        let shot = |scenario: &str, keys: &[KeyCode], after: f32, name: &str| {
            let home = tempfile::tempdir().unwrap();
            let (mut app, clock) = fixture::app(home.path(), scenario, size, caps()).unwrap();
            for k in keys {
                press(&mut app, *k);
            }
            fixture::settle(&mut app, &clock, after);
            let area = Rect::new(0, 0, size.0, size.1);
            let mut buf = Buffer::empty(area);
            view::render(&mut app, area, &mut buf);
            write_png(
                &dir.join(format!("{name}_{tag}.png")),
                &dump::buffer_image(&buf, 12),
            );
        };
        for s in fixture::BAKE_SCENARIOS {
            shot(s, &[], 0.5, &format!("kitchen-{s}"));
            shot(s, &[KeyCode::Char('b')], 0.5, &format!("bake-{s}"));
        }
        for (t, n) in [
            (0.6, "knife"),
            (4.5, "slice"),
            (9.5, "crumb"),
            (30.0, "verdict"),
        ] {
            shot(
                "cooling",
                &[KeyCode::Char('b'), KeyCode::Enter],
                t,
                &format!("reveal-{n}"),
            );
        }
        shot("baked", &[KeyCode::Char('l')], 1.0, "breadbox");
        shot(
            "baked",
            &[KeyCode::Char('l'), KeyCode::Char('v')],
            1.0,
            "breadbox-crumb",
        );
        shot("baked", &[], 0.5, "kitchen-baked");
    }
}

#[test]
fn t_in_the_kitchen_asks_for_the_timelapse_but_not_from_inside_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _clock) = fixture::app(dir.path(), "peak", (100, 30), caps()).unwrap();
    assert!(press(&mut app, KeyCode::Char('t')).contains(&Cmd::Timelapse));
    app.allow_timelapse = false;
    assert!(!press(&mut app, KeyCode::Char('t')).contains(&Cmd::Timelapse));
}
