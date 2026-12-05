//! The TUI's state and its `update` (03-tui §3): a small Elm-style loop.
//!
//! `update` takes a `Msg` and returns `Cmd`s for the terminal side (quit, set
//! the window title). Store operations happen inside `update`, synchronously:
//! they are a lock, a read and an atomic rename, so they are fast, and doing
//! them here keeps the whole app drivable from tests with a temp `--home`, a
//! `VirtualClock` and ratatui's `TestBackend`.
//!
//! Adding a screen: add a `Screen` variant with its own state struct, a
//! `*_key` function dispatched from `App::key`, and a `draw_*` in `view`. The
//! bake's state and keys live in `tui::bake`; its dough beside the jar is part
//! of `Live`.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use jiff::{SignedDuration, Timestamp};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use sourdough_render::{Caps, JarScene, JarView, Motion};
use sourdough_sim::{
    Action, FlourMix, Observation, Outcome, Phase, Place, Storage, advance, forecast, observe,
};
use sourdough_store::{
    ActResult, Actor, Doc, FlakeRecord, JournalEntry, LoafRecord, MemorialRecord, StarterFile,
    Store, StoreError,
};

use crate::tui::bake::{BreadboxView, LiveBake, ShelfLoaf, VerdictView};

use crate::clock::Clock;
use crate::copy;
use crate::due;
use crate::recipe::{self, PRESET_RATIOS, Ratio, Recipe};
use crate::report::Report;

/// The in-memory simulation advances this often (03-tui §3).
pub const SIM_EVERY: SignedDuration = SignedDuration::from_secs(1);
/// The save file's modification time is checked this often.
pub const POLL_EVERY: SignedDuration = SignedDuration::from_secs(2);
/// State is written this often while the TUI is open, besides on actions and exit.
pub const SAVE_EVERY: SignedDuration = SignedDuration::from_mins(5);
/// The forecast (a long look ahead) and streak are refreshed this often.
pub const FORECAST_EVERY: SignedDuration = SignedDuration::from_secs(60);
/// The other jars on the shelf are re-read this often.
pub const SHELF_EVERY: SignedDuration = SignedDuration::from_secs(30);
/// How long a note stays up, in seconds of animation time.
pub const NOTE_SECS: f64 = 7.0;
/// Each step of the feed sequence, in seconds.
pub const FEED_STEP_SECS: f32 = 0.8;
/// How long the name reveal plays.
pub const REVEAL_SECS: f64 = 4.0;

#[derive(Debug, Clone)]
pub enum Msg {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize(u16, u16),
    Focus(bool),
    /// Animation time passed (real elapsed time between frames).
    Tick(Duration),
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cmd {
    Quit,
    /// Set the terminal window title.
    Title(String),
    /// Redraw everything (after a resize).
    Clear,
    /// Play the sandbox time-lapse, then come back.
    Timelapse,
}

/// The starter on screen: its file fast-forwarded in memory, what can be seen,
/// and the animated jar.
pub struct Live {
    pub report: Report,
    pub scene: JarScene,
    pub view: JarView,
    pub recipe: Recipe,
    pub journal_tail: Vec<JournalEntry>,
    /// The log sequence number we last saw; a higher one on disk means
    /// someone else acted.
    pub known_seq: u64,
    pub mtime: Option<SystemTime>,
    pub forecast_at: Timestamp,
    /// Animation time of the last forecast refresh (time-lapse jumps fast).
    pub forecast_anim: f64,
    pub death_shown: bool,
    /// The bake in progress with this starter, if any.
    pub bake: Option<LiveBake>,
    /// Loaves from this starter, newest first.
    pub loaves: Vec<Doc<LoafRecord>>,
}

impl Live {
    pub fn id(&self) -> &str {
        &self.report.file.id
    }
    pub fn name(&self) -> &str {
        &self.report.file.name
    }
    pub fn obs(&self) -> &Observation {
        &self.report.obs
    }
}

/// A smaller jar on the shelf (luxurious layout).
pub struct Mini {
    pub id: String,
    pub name: String,
    pub keeper: Actor,
    pub obs: Observation,
    pub scene: JarScene,
    pub view: JarView,
}

#[derive(Debug, Clone)]
pub enum AdoptStep {
    Flour { sel: usize },
    Name { flour: usize, input: String },
}

#[derive(Debug, Clone)]
pub struct Adoption {
    pub step: AdoptStep,
}

#[derive(Debug, Clone)]
pub enum ShelfItem {
    Starter {
        id: String,
        name: String,
        keeper: Actor,
        phase: Phase,
        storage: Storage,
        age_days: f64,
        active: bool,
    },
    Flakes {
        id: String,
        name: String,
        ready: bool,
        ready_at: Timestamp,
    },
}

#[derive(Debug, Clone)]
pub struct Shelf {
    pub sel: usize,
    pub items: Vec<ShelfItem>,
}

#[derive(Debug, Clone)]
pub struct JournalView {
    pub name: String,
    pub entries: Vec<JournalEntry>,
    /// Lines scrolled up from the newest entry.
    pub scroll: usize,
}

#[derive(Debug, Clone)]
pub struct MemorialView {
    pub records: Vec<MemorialRecord>,
    /// The starter that has just died, waiting to be laid to rest.
    pub dead: Option<(String, String)>,
    pub scroll: usize,
}

pub enum Screen {
    Adoption(Adoption),
    Kitchen,
    Shelf(Shelf),
    Journal(JournalView),
    Memorial(MemorialView),
    /// The current step of the bake, full size.
    Bake(crate::tui::bake::BakeScreen),
    /// The slice reveal and the verdict.
    Verdict(Box<VerdictView>),
    /// Every loaf.
    Breadbox(Box<BreadboxView>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputPurpose {
    Rename,
    JournalAdd,
    Epitaph,
}

#[derive(Debug, Clone)]
pub struct Input {
    pub purpose: InputPurpose,
    pub text: String,
    pub max: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    Discard,
    Dry,
    /// Take levain and start a bake.
    Bake,
    /// Give up the dough.
    Abandon,
}

/// The feed options panel (03-tui §1).
#[derive(Debug, Clone)]
pub struct FeedOptions {
    pub field: usize,
    pub ratios: Vec<(String, Ratio)>,
    pub ratio: usize,
    pub keep_g: f64,
    pub flours: Vec<(String, FlourMix)>,
    pub flour: usize,
    pub hydration: f64,
}

impl FeedOptions {
    pub const FIELDS: usize = 4;

    pub fn from_recipe(r: &Recipe) -> FeedOptions {
        let keep = r.keep_g.max(1.0);
        let mut ratios: Vec<(String, Ratio)> = PRESET_RATIOS
            .iter()
            .map(|p| {
                (
                    format!("1:{}:{}", recipe::short(p.flour), recipe::short(p.water)),
                    *p,
                )
            })
            .collect();
        let last = r.flour_g / keep;
        let ratio = match PRESET_RATIOS
            .iter()
            .position(|p| (p.flour - last).abs() < 0.05)
        {
            Some(i) => i,
            None => {
                ratios.push((
                    format!("1:{}:{}", recipe::short(last), recipe::short(last)),
                    Ratio {
                        keep: 1.0,
                        flour: last,
                        water: last,
                    },
                ));
                ratios.len() - 1
            }
        };
        let mut flours: Vec<(String, FlourMix)> = vec![
            (copy::flour_label(&FlourMix::WHITE), FlourMix::WHITE),
            (copy::flour_label(&FlourMix::WHOLEMEAL), FlourMix::WHOLEMEAL),
            (copy::flour_label(&FlourMix::RYE), FlourMix::RYE),
        ];
        for mix in [
            FlourMix::blend(80.0, 0.0, 20.0),
            FlourMix::blend(50.0, 50.0, 0.0),
        ] {
            flours.push((copy::flour_label(&mix), mix));
        }
        let flour = match flours.iter().position(|(_, f)| same_flour(f, &r.flour)) {
            Some(i) => i,
            None => {
                flours.push((copy::flour_label(&r.flour), r.flour));
                flours.len() - 1
            }
        };
        FeedOptions {
            field: 0,
            ratios,
            ratio,
            keep_g: r.keep_g,
            flours,
            flour,
            hydration: (r.hydration_pct() / 5.0).round() * 5.0,
        }
    }

    pub fn recipe(&self) -> Recipe {
        let r = self.ratios[self.ratio].1;
        let flour_g = ((self.keep_g * r.flour / r.keep) * 10.0).round() / 10.0;
        Recipe {
            keep_g: self.keep_g,
            flour_g,
            water_g: ((flour_g * self.hydration / 100.0) * 10.0).round() / 10.0,
            flour: self.flours[self.flour].1,
        }
    }

    fn change(&mut self, dir: i32) {
        let step = |i: usize, n: usize| ((i as i32 + dir).rem_euclid(n as i32)) as usize;
        match self.field {
            0 => self.ratio = step(self.ratio, self.ratios.len()),
            1 => self.keep_g = (self.keep_g + 5.0 * dir as f64).clamp(5.0, 300.0),
            2 => self.flour = step(self.flour, self.flours.len()),
            _ => self.hydration = (self.hydration + 5.0 * dir as f64).clamp(50.0, 150.0),
        }
    }
}

fn same_flour(a: &FlourMix, b: &FlourMix) -> bool {
    (a.white - b.white).abs() < 0.01
        && (a.wholemeal - b.wholemeal).abs() < 0.01
        && (a.rye - b.rye).abs() < 0.01
}

/// The short feed sequence played on the jar (03-tui §1, "Feed").
#[derive(Debug, Clone)]
pub struct FeedSeq {
    pub t: f32,
    /// Shown when the sequence finishes (or is skipped).
    pub line: String,
    /// Someone else fed it ("fed by agent:codex").
    pub by: Option<String>,
    pub poked: bool,
}

impl FeedSeq {
    pub fn step(&self) -> usize {
        ((self.t / FEED_STEP_SECS) as usize).min(copy::FEED_STEPS.len() - 1)
    }
    pub fn done(&self) -> bool {
        self.t >= FEED_STEP_SECS * copy::FEED_STEPS.len() as f32
    }
}

pub enum Overlay {
    Help,
    Feed(FeedOptions),
    Input(Input),
    Confirm(Confirm),
    FeedSeq(FeedSeq),
}

#[derive(Debug, Clone)]
pub struct Note {
    pub text: String,
    pub until: f64,
}

pub struct App {
    pub store: Store,
    pub actor: Actor,
    pub clock: Box<dyn Clock>,
    pub caps: Caps,
    pub screen: Screen,
    pub overlay: Option<Overlay>,
    pub live: Option<Live>,
    pub minis: Vec<Mini>,
    pub note: Option<Note>,
    /// (text, start time in animation seconds)
    pub reveal: Option<(String, f64)>,
    pub size: (u16, u16),
    pub focused: bool,
    /// Animation seconds since start.
    pub anim_t: f64,
    pub quit: bool,
    pub title: String,
    /// Shown across the top in a time-lapse, so it is never mistaken for real time.
    pub banner: Option<String>,
    /// A caption under the banner (the time-lapse's story so far).
    pub caption: Option<String>,
    /// Ask for the time-lapse (the terminal loop plays it).
    pub want_timelapse: bool,
    /// Whether `t` may start a time-lapse (not from inside one).
    pub allow_timelapse: bool,
    /// Small pictures of recent loaves for the luxurious shelf.
    pub shelf_loaves: Vec<ShelfLoaf>,
    /// Minimum animation seconds between expensive refreshes (the forecast,
    /// checkpoints); raised in a time-lapse, where the clock runs fast.
    pub throttle: f64,
    last_save_anim: f64,
    pub(crate) last_sim: Timestamp,
    last_poll: Timestamp,
    last_save: Timestamp,
    last_shelf: Timestamp,
}

impl App {
    /// Opens on `starter` (a name or id), else the actor's active starter, else
    /// the adoption flow.
    pub fn new(
        store: Store,
        actor: Actor,
        starter: Option<&str>,
        clock: Box<dyn Clock>,
        caps: Caps,
        size: (u16, u16),
    ) -> App {
        let now = clock.now();
        let mut app = App {
            store,
            actor,
            clock,
            caps,
            screen: Screen::Kitchen,
            overlay: None,
            live: None,
            minis: Vec::new(),
            note: None,
            reveal: None,
            size,
            focused: true,
            anim_t: 0.0,
            quit: false,
            title: String::new(),
            banner: None,
            caption: None,
            want_timelapse: false,
            allow_timelapse: true,
            shelf_loaves: Vec::new(),
            throttle: 0.0,
            last_save_anim: 0.0,
            last_sim: now,
            last_poll: now,
            last_save: now,
            last_shelf: now,
        };
        let id = match starter {
            Some(n) => match app.store.resolve(n) {
                Ok(id) => Some(id),
                Err(e) => {
                    app.say(e.to_string());
                    None
                }
            },
            None => app.store.active_id(&app.actor).ok().flatten(),
        };
        match id {
            Some(id) => app.open(&id),
            None => app.screen = app.adoption_or_shelf(),
        }
        app.refresh_minis();
        app.refresh_shelf_loaves();
        app
    }

    pub fn now(&self) -> Timestamp {
        self.clock.now()
    }

    /// How long the loop may wait before the next frame.
    pub fn frame_interval(&self) -> Duration {
        if self.caps.motion == Motion::Reduced {
            Duration::from_secs(1)
        } else if matches!(self.overlay, Some(Overlay::FeedSeq(_))) {
            Duration::from_millis(16)
        } else if !self.focused {
            Duration::from_millis(100)
        } else {
            Duration::from_millis(33)
        }
    }

    pub(crate) fn say(&mut self, text: impl Into<String>) {
        self.note = Some(Note {
            text: text.into(),
            until: self.anim_t + NOTE_SECS,
        });
    }

    fn adoption_or_shelf(&self) -> Screen {
        Screen::Adoption(Adoption {
            step: AdoptStep::Flour { sel: 0 },
        })
    }

    // ----------------------------------------------------------- loading

    /// Loads a starter onto the kitchen.
    pub fn open(&mut self, id: &str) {
        let now = self.now();
        match self.store.load(id, now) {
            Ok(file) => {
                let events = self.store.events(&file.id).unwrap_or_default();
                let recipe = Recipe::last_or_default(&file, &events);
                let journal_tail = tail_journal(&self.store, &file.id);
                let mtime = mtime(&self.store.paths().starter_file(&file.id));
                let known_seq = file.seq;
                let report = Report::new(file, now, Some(&events), self.store.time_zone());
                let mut scene = JarScene::new(report.file.starter.genome.seed, &report.obs);
                scene.set_name(report.file.name.clone());
                scene.set_reduced_motion(self.caps.motion == Motion::Reduced);
                let dead = report.is_dead();
                let bake = self
                    .store
                    .bake(&report.file.id, now)
                    .ok()
                    .flatten()
                    .map(LiveBake::new);
                let loaves = loaves_of(&self.store, &report.file.id);
                self.live = Some(Live {
                    report,
                    scene,
                    view: JarView::new(),
                    recipe,
                    journal_tail,
                    known_seq,
                    mtime,
                    forecast_at: now,
                    forecast_anim: self.anim_t,
                    death_shown: false,
                    bake,
                    loaves,
                });
                self.screen = Screen::Kitchen;
                if dead {
                    self.show_death();
                }
            }
            Err(e) => {
                self.say(e.to_string());
                self.live = None;
                self.screen = self.adoption_or_shelf();
            }
        }
    }

    /// Replaces the live file after an action or an outside change, keeping
    /// the animated jar.
    pub(crate) fn replace_file(&mut self, file: StarterFile) {
        let now = self.now();
        let store = &self.store;
        let Some(live) = self.live.as_mut() else {
            return;
        };
        let events = store.events(&file.id).unwrap_or_default();
        live.known_seq = file.seq;
        live.mtime = mtime(&store.paths().starter_file(&file.id));
        live.journal_tail = tail_journal(store, &file.id);
        if live.report.file.name != file.name {
            live.scene.set_name(file.name.clone());
        }
        live.report = Report::new(file, now, Some(&events), store.time_zone());
        live.forecast_at = now;
        self.last_sim = now;
    }

    /// Advances the live starter (and its dough) to now, in memory only.
    pub(crate) fn advance_live(&mut self, now: Timestamp) {
        let tz = self.store.time_zone().clone();
        let mut full = false;
        let anim = self.anim_t;
        let throttle = self.throttle;
        if let Some(live) = self.live.as_mut() {
            let r = &mut live.report;
            r.file.starter = advance(&r.file.starter, now, &r.file.env);
            r.now = now;
            r.obs = observe(&r.file.starter, &r.file.env);
            r.due = due::due(&r.file, &r.obs, now);
            if now.duration_since(live.forecast_at) >= FORECAST_EVERY
                && anim - live.forecast_anim >= throttle
            {
                full = true;
                live.forecast_anim = anim;
            }
            if let Some(b) = live.bake.as_mut() {
                b.advance(now, full);
            }
        }
        if full {
            let events = self
                .live
                .as_ref()
                .and_then(|l| self.store.events(l.id()).ok())
                .unwrap_or_default();
            if let Some(live) = self.live.as_mut() {
                let r = &mut live.report;
                r.forecast = forecast(&r.file.starter, &r.file.env);
                r.streak_days = crate::report::streak_days(&r.file, &events, now, &tz);
                live.forecast_at = now;
            }
        }
        if let Some(live) = &self.live {
            if live.report.is_dead() && !live.death_shown {
                self.show_death();
            }
        }
    }

    fn show_death(&mut self) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        live.death_shown = true;
        let dead = Some((live.id().to_string(), live.name().to_string()));
        self.overlay = None;
        self.screen = Screen::Memorial(MemorialView {
            records: self.store.memorial().unwrap_or_default(),
            dead,
            scroll: 0,
        });
    }

    /// Checks whether another process changed the save (06 §7: "fed by agent:codex").
    fn poll_outside(&mut self) {
        let now = self.now();
        let Some(live) = self.live.as_ref() else {
            return;
        };
        let path = self.store.paths().starter_file(live.id());
        let m = mtime(&path);
        if m == live.mtime {
            return;
        }
        let id = live.id().to_string();
        let known = live.known_seq;
        let file = match self.store.load(&id, now) {
            Ok(f) => f,
            Err(StoreError::NotFound { .. }) => {
                // Buried or gone: someone else moved it on.
                self.live = None;
                match self.store.active_id(&self.actor).ok().flatten() {
                    Some(next) => self.open(&next),
                    None => self.screen = self.adoption_or_shelf(),
                }
                self.say(copy::reloaded_note());
                return;
            }
            Err(_) => return,
        };
        if file.seq <= known {
            // Our own checkpoint, or a save with nothing new in it.
            if let Some(live) = self.live.as_mut() {
                live.mtime = m;
            }
            return;
        }
        let events = self.store.events(&id).unwrap_or_default();
        let fresh: Vec<_> = events.iter().filter(|e| e.seq > known).collect();
        let fed_by = fresh.iter().rev().find_map(|e| match &e.event {
            sourdough_store::EventKind::Action { action, outcome }
                if matches!(action, Action::Feed { .. })
                    && matches!(outcome.as_ref(), Outcome::Fed { .. }) =>
            {
                Some(e.actor.to_string())
            }
            _ => None,
        });
        let other = fresh.last().map(|e| e.actor.to_string());
        let name = file.name.clone();
        self.replace_file(file);
        if let Some(live) = self.live.as_mut() {
            live.recipe = Recipe::last_or_default(&live.report.file, &events);
        }
        self.reload_bake();
        match fed_by {
            Some(by) => {
                self.overlay = Some(Overlay::FeedSeq(FeedSeq {
                    t: 0.0,
                    line: format!("{} {}", copy::fed_by(&by), copy::fed_by_tail(&name)),
                    by: Some(by),
                    poked: false,
                }))
            }
            None => match other {
                Some(a) => self.say(copy::changed_by(&a)),
                None => self.say(copy::reloaded_note()),
            },
        }
    }

    /// Writes every starter's state as of now (03-tui §3: every 5 minutes and
    /// on exit). The state is a pure function of the save and the time, so a
    /// failed write here loses nothing; it is retried next time.
    pub fn persist(&mut self) -> bool {
        let now = self.now();
        self.last_save = now;
        self.last_save_anim = self.anim_t;
        let ok = self.store.checkpoint(now).is_ok();
        if let Some(live) = self.live.as_mut() {
            live.mtime = mtime(&self.store.paths().starter_file(&live.report.file.id));
        }
        ok
    }

    pub(crate) fn refresh_minis(&mut self) {
        let now = self.now();
        self.last_shelf = now;
        let current = self.live.as_ref().map(|l| l.id().to_string());
        let files = self.store.list().unwrap_or_default();
        let mut next: Vec<Mini> = Vec::new();
        for f in files
            .into_iter()
            .rev()
            .filter(|f| Some(&f.id) != current.as_ref())
            .take(2)
        {
            let starter = advance(&f.starter, now, &f.env);
            let obs = observe(&starter, &f.env);
            let old = self.minis.iter().position(|m| m.id == f.id);
            let (scene, view) = match old {
                Some(i) => {
                    let m = self.minis.swap_remove(i);
                    (m.scene, m.view)
                }
                None => {
                    let mut s = JarScene::new(starter.genome.seed, &obs);
                    // Too small for a label to be read: the name goes underneath.
                    s.set_name(String::new());
                    s.set_reduced_motion(self.caps.motion == Motion::Reduced);
                    (s, JarView::new())
                }
            };
            next.push(Mini {
                id: f.id,
                name: f.name,
                keeper: f.keeper,
                obs,
                scene,
                view,
            });
        }
        self.minis = next;
    }

    fn update_title(&mut self) -> Option<Cmd> {
        let t = match &self.live {
            Some(l) => {
                let soon = l
                    .report
                    .forecast
                    .peak_at
                    .map(|p| {
                        let s = p.as_second() - l.report.now.as_second();
                        (0..3600).contains(&s)
                    })
                    .unwrap_or(false);
                copy::window_title(l.name(), l.obs().phase, soon)
            }
            None => copy::APP_TITLE.to_string(),
        };
        if t != self.title {
            self.title = t.clone();
            Some(Cmd::Title(t))
        } else {
            None
        }
    }

    // ----------------------------------------------------------- update

    pub fn update(&mut self, msg: Msg) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        match msg {
            Msg::Quit => self.quit = true,
            Msg::Resize(w, h) => {
                self.size = (w, h);
                cmds.push(Cmd::Clear);
            }
            Msg::Focus(f) => self.focused = f,
            Msg::Tick(dt) => self.tick(dt),
            Msg::Mouse(m) => self.mouse(m),
            Msg::Key(k) => self.key(k),
        }
        if let Some(c) = self.update_title() {
            cmds.push(c);
        }
        if self.want_timelapse {
            self.want_timelapse = false;
            cmds.push(Cmd::Timelapse);
        }
        if self.quit {
            cmds.push(Cmd::Quit);
        }
        cmds
    }

    fn tick(&mut self, dt: Duration) {
        let dt_s = dt.as_secs_f32().min(0.25);
        self.anim_t += dt_s as f64;
        let now = self.now();
        if now.duration_since(self.last_sim) >= SIM_EVERY {
            self.last_sim = now;
            self.advance_live(now);
        }
        if now.duration_since(self.last_poll) >= POLL_EVERY {
            self.last_poll = now;
            self.poll_outside();
        }
        if now.duration_since(self.last_save) >= SAVE_EVERY
            && self.anim_t - self.last_save_anim >= self.throttle * 4.0
        {
            self.persist();
        }
        if now.duration_since(self.last_shelf) >= SHELF_EVERY {
            self.refresh_minis();
        }
        if let Some(live) = self.live.as_mut() {
            live.scene.update(&live.report.obs, dt_s);
        }
        for m in &mut self.minis {
            m.scene.update(&m.obs, dt_s);
        }
        let mut finished = None;
        if let Some(Overlay::FeedSeq(seq)) = self.overlay.as_mut() {
            seq.t += dt_s;
            if seq.step() >= 3 && !seq.poked {
                seq.poked = true;
                if let Some(live) = self.live.as_mut() {
                    live.scene.poke(0.6);
                }
            }
            if seq.done() {
                finished = Some(seq.line.clone());
            }
        }
        if let Some(line) = finished {
            self.overlay = None;
            self.say(line);
        }
        if self.note.as_ref().is_some_and(|n| self.anim_t > n.until) {
            self.note = None;
        }
        if self
            .reveal
            .as_ref()
            .is_some_and(|(_, t0)| self.anim_t - t0 > REVEAL_SECS)
        {
            self.reveal = None;
        }
    }

    fn mouse(&mut self, m: MouseEvent) {
        if !matches!(self.screen, Screen::Kitchen) || self.overlay.is_some() {
            return;
        }
        if let MouseEventKind::Down(MouseButton::Left) = m.kind {
            if let Some(area) = crate::tui::view::jar_area(self.size, self.live.is_some()) {
                if m.column >= area.x
                    && m.column < area.x + area.width
                    && m.row >= area.y
                    && m.row < area.y + area.height
                {
                    self.poke();
                }
            }
        }
    }

    fn key(&mut self, k: KeyEvent) {
        if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            self.quit = true;
            return;
        }
        if let Some(ov) = self.overlay.take() {
            self.overlay_key(ov, k);
            return;
        }
        match &self.screen {
            Screen::Kitchen => self.kitchen_key(k),
            Screen::Adoption(_) => self.adoption_key(k),
            Screen::Shelf(_) => self.shelf_key(k),
            Screen::Journal(_) => self.journal_key(k),
            Screen::Memorial(_) => self.memorial_key(k),
            Screen::Bake(_) => self.bake_key(k),
            Screen::Verdict(_) => self.verdict_key(k),
            Screen::Breadbox(_) => self.breadbox_key(k),
        }
    }

    fn overlay_key(&mut self, ov: Overlay, k: KeyEvent) {
        match ov {
            Overlay::Help => {}
            Overlay::FeedSeq(seq) => {
                // Skippable: any key jumps to the end.
                self.say(seq.line);
            }
            Overlay::Confirm(c) => {
                let again = matches!(
                    (c, k.code),
                    (Confirm::Discard, KeyCode::Char('d'))
                        | (Confirm::Dry, KeyCode::Char('x'))
                        | (Confirm::Bake, KeyCode::Char('b') | KeyCode::Enter)
                        | (Confirm::Abandon, KeyCode::Char('x'))
                );
                if again {
                    match c {
                        Confirm::Discard => self.discard(),
                        Confirm::Dry => self.dry(),
                        Confirm::Bake => self.start_bake(),
                        Confirm::Abandon => self.abandon_bake(),
                    }
                } else {
                    self.say(copy::CANCELLED);
                }
            }
            Overlay::Feed(mut opts) => match k.code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    let r = opts.recipe();
                    self.feed(r);
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    opts.field = (opts.field + FeedOptions::FIELDS - 1) % FeedOptions::FIELDS;
                    self.overlay = Some(Overlay::Feed(opts));
                }
                KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                    opts.field = (opts.field + 1) % FeedOptions::FIELDS;
                    self.overlay = Some(Overlay::Feed(opts));
                }
                KeyCode::Left | KeyCode::Char('h') | KeyCode::Char('-') => {
                    opts.change(-1);
                    self.overlay = Some(Overlay::Feed(opts));
                }
                KeyCode::Right | KeyCode::Char('l') | KeyCode::Char('+') => {
                    opts.change(1);
                    self.overlay = Some(Overlay::Feed(opts));
                }
                _ => self.overlay = Some(Overlay::Feed(opts)),
            },
            Overlay::Input(mut input) => match k.code {
                KeyCode::Esc => {}
                KeyCode::Enter => self.submit(input),
                KeyCode::Backspace => {
                    input.text.pop();
                    self.overlay = Some(Overlay::Input(input));
                }
                KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                    if input.text.chars().count() < input.max {
                        input.text.push(c);
                    }
                    self.overlay = Some(Overlay::Input(input));
                }
                _ => self.overlay = Some(Overlay::Input(input)),
            },
        }
    }

    fn kitchen_key(&mut self, k: KeyEvent) {
        let Some(live) = self.live.as_ref() else {
            self.screen = self.adoption_or_shelf();
            return;
        };
        let dead = live.report.is_dead();
        let has_bake = live.bake.is_some();
        let storage = live.obs().storage;
        let recipe = live.recipe;
        let ready = live.obs().ready_to_bake;
        match k.code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('?') => self.overlay = Some(Overlay::Help),
            KeyCode::Char(' ') => self.poke(),
            KeyCode::Tab => self.open_shelf(),
            KeyCode::Char('j') => self.open_journal(),
            KeyCode::Char('m') => self.open_memorial(),
            KeyCode::Char('l') => self.open_breadbox(),
            KeyCode::Char('t') if self.allow_timelapse => self.want_timelapse = true,
            KeyCode::Char('D') => self.say(copy::DOCTOR_HINT),
            // The dough is only dough: it can be finished even if the starter died.
            KeyCode::Char('b') if has_bake => self.open_bake(),
            _ if dead => self.say(copy::dead(&self.live_name()).message),
            KeyCode::Char('f') => self.feed(recipe),
            KeyCode::Char('F') => {
                self.overlay = Some(Overlay::Feed(FeedOptions::from_recipe(&recipe)))
            }
            KeyCode::Char('s') => self.act(Action::Stir, |n, _| copy::stirred(n)),
            KeyCode::Char('d') => self.overlay = Some(Overlay::Confirm(Confirm::Discard)),
            KeyCode::Char('h') => self.act(Action::PourHooch, |n, _| copy::poured(n)),
            KeyCode::Char('r') => {
                let to = if storage == Storage::Fridge {
                    Place::Counter
                } else {
                    Place::Fridge
                };
                self.act(Action::Move { to }, |n, res| match res.outcome {
                    Outcome::Moved { to } => copy::moved(n, to),
                    _ => String::new(),
                })
            }
            KeyCode::Char('x') => self.overlay = Some(Overlay::Confirm(Confirm::Dry)),
            KeyCode::Char('b') => self.bake_key_in_kitchen(ready),
            KeyCode::Char('n') => {
                let text = self.live_name();
                self.overlay = Some(Overlay::Input(Input {
                    purpose: InputPurpose::Rename,
                    text,
                    max: sourdough_store::NAME_MAX,
                }))
            }
            _ => {}
        }
    }

    pub(crate) fn live_name(&self) -> String {
        self.live
            .as_ref()
            .map(|l| l.name().to_string())
            .unwrap_or_default()
    }

    fn poke(&mut self) {
        if let Some(live) = self.live.as_mut() {
            live.scene.poke(1.0);
        }
    }

    /// Runs an action through the store and reports the result in a note.
    fn act(&mut self, action: Action, line: impl Fn(&str, &ActResult) -> String) {
        if let Some(res) = self.act_raw(action) {
            let name = res.file.name.clone();
            let text = match &res.outcome {
                Outcome::Done | Outcome::Moved { .. } | Outcome::Drying { .. } => line(&name, &res),
                _ => self.outcome_note(&res),
            };
            self.replace_file(res.file);
            self.say(text);
        }
    }

    fn act_raw(&mut self, action: Action) -> Option<ActResult> {
        let id = self.live.as_ref()?.id().to_string();
        let now = self.now();
        match self.store.act(&id, &self.actor, action, now) {
            Ok(res) => Some(res),
            Err(e) => {
                self.say(store_error_note(&e));
                None
            }
        }
    }

    /// Words for the outcomes every action shares (no-ops, refusals, death).
    fn outcome_note(&self, res: &ActResult) -> String {
        let name = &res.file.name;
        match &res.outcome {
            Outcome::AlreadyFed { fed_at } => copy::already_fed(
                name,
                res.file.starter.as_of.as_second() - fed_at.as_second(),
            ),
            Outcome::Refused {
                reason: sourdough_sim::Refusal::AlreadyThere,
            } => copy::already_there(name, res.file.starter.state.storage),
            Outcome::Refused { reason } => {
                let p = copy::refusal(*reason, name, res.file.starter.state.mass_g);
                match p.hint {
                    Some(h) => format!("{} ({h})", p.message),
                    None => p.message,
                }
            }
            Outcome::Dead => copy::dead(name).message,
            _ => String::new(),
        }
    }

    pub fn feed(&mut self, r: Recipe) {
        let Some(res) = self.act_raw(r.action()) else {
            return;
        };
        let name = res.file.name.clone();
        match &res.outcome {
            Outcome::Fed { discarded_g, .. } => {
                let line = copy::fed(&name, &r.grams_label(), &r.ratio_label(), *discarded_g);
                self.replace_file(res.file);
                if let Some(live) = self.live.as_mut() {
                    live.recipe = r;
                }
                self.overlay = Some(Overlay::FeedSeq(FeedSeq {
                    t: 0.0,
                    line,
                    by: None,
                    poked: false,
                }));
            }
            _ => {
                let text = self.outcome_note(&res);
                self.replace_file(res.file);
                self.say(text);
            }
        }
    }

    fn discard(&mut self) {
        let keep = self.live.as_ref().map(|l| l.recipe.keep_g).unwrap_or(50.0);
        self.act(Action::Discard { keep_g: keep }, |n, res| {
            copy::discarded(n, res.file.starter.state.mass_g)
        });
    }

    fn dry(&mut self) {
        let now = self.now();
        let tz = self.store.time_zone().clone();
        self.act(Action::Dry, |n, res| match &res.flakes {
            Some(f) => copy::drying(n, &f.id, &copy::when(f.jar.ready_at, now, &tz)),
            None => String::new(),
        });
    }

    fn submit(&mut self, input: Input) {
        let now = self.now();
        let text = input.text.trim().to_string();
        match input.purpose {
            InputPurpose::Rename => {
                let Some(id) = self.live.as_ref().map(|l| l.id().to_string()) else {
                    return;
                };
                let before = self.live_name();
                match self.store.rename(&id, &self.actor, &text, now) {
                    Ok(_) => {
                        if let Ok(f) = self.store.load(&id, now) {
                            let after = f.name.clone();
                            self.replace_file(f);
                            self.say(copy::renamed(&before, &after));
                        }
                    }
                    Err(e) => self.say(store_error_note(&e)),
                }
            }
            InputPurpose::JournalAdd => {
                let Some(id) = self.live.as_ref().map(|l| l.id().to_string()) else {
                    return;
                };
                match self.store.journal_add(&id, &self.actor, &text, now) {
                    Ok(r) if r.entry.is_some() => self.say(copy::journal_added(&self.live_name())),
                    Ok(_) => self.say(copy::journal_limit()),
                    Err(e) => self.say(store_error_note(&e)),
                }
                if let Ok(f) = self.store.load(&id, now) {
                    self.replace_file(f);
                }
                if let Screen::Journal(j) = &mut self.screen {
                    j.entries = self.store.journal(&id).unwrap_or_default();
                    j.scroll = 0;
                }
            }
            InputPurpose::Epitaph => {
                let Some(id) = self.live.as_ref().map(|l| l.id().to_string()) else {
                    return;
                };
                let epitaph = (!text.is_empty()).then_some(text.as_str());
                match self.store.bury(&id, &self.actor, epitaph, now) {
                    Ok(rec) => {
                        self.live = None;
                        self.say(copy::buried(&rec.starter.name));
                        self.screen = Screen::Memorial(MemorialView {
                            records: self.store.memorial().unwrap_or_default(),
                            dead: None,
                            scroll: 0,
                        });
                        self.refresh_minis();
                    }
                    Err(e) => self.say(store_error_note(&e)),
                }
            }
        }
    }

    // ----------------------------------------------------------- screens

    fn open_shelf(&mut self) {
        self.screen = Screen::Shelf(Shelf {
            sel: 0,
            items: self.shelf_items(),
        });
    }

    fn shelf_items(&self) -> Vec<ShelfItem> {
        let now = self.now();
        let active = self.live.as_ref().map(|l| l.id().to_string());
        let mut items = Vec::new();
        for f in self.store.list().unwrap_or_default() {
            let starter = advance(&f.starter, now, &f.env);
            let obs = observe(&starter, &f.env);
            items.push(ShelfItem::Starter {
                active: active.as_deref() == Some(f.id.as_str()),
                age_days: starter.age_days(now),
                id: f.id,
                name: f.name,
                keeper: f.keeper,
                phase: obs.phase,
                storage: obs.storage,
            });
        }
        let flakes: Vec<FlakeRecord> = self.store.flakes().unwrap_or_default();
        for f in flakes {
            items.push(ShelfItem::Flakes {
                ready: f.is_ready(now),
                ready_at: f.jar.ready_at,
                id: f.id,
                name: f.name,
            });
        }
        items
    }

    fn open_journal(&mut self) {
        let Some(live) = self.live.as_ref() else {
            return;
        };
        self.screen = Screen::Journal(JournalView {
            name: live.name().to_string(),
            entries: self.store.journal(live.id()).unwrap_or_default(),
            scroll: 0,
        });
    }

    fn open_memorial(&mut self) {
        let dead = self
            .live
            .as_ref()
            .filter(|l| l.report.is_dead())
            .map(|l| (l.id().to_string(), l.name().to_string()));
        self.screen = Screen::Memorial(MemorialView {
            records: self.store.memorial().unwrap_or_default(),
            dead,
            scroll: 0,
        });
    }

    /// Back to the kitchen, or to adoption when there is nothing to show.
    pub(crate) fn home(&mut self) {
        if self.live.is_some() {
            self.screen = Screen::Kitchen;
        } else if let Some(id) = self.store.active_id(&self.actor).ok().flatten() {
            self.open(&id);
        } else {
            self.screen = self.adoption_or_shelf();
        }
    }

    fn adoption_key(&mut self, k: KeyEvent) {
        let Screen::Adoption(a) = &mut self.screen else {
            return;
        };
        let n = copy::ADOPT_FLOURS.len();
        match &mut a.step {
            AdoptStep::Flour { sel } => match k.code {
                KeyCode::Up | KeyCode::Char('k') => *sel = (*sel + n - 1) % n,
                KeyCode::Down | KeyCode::Char('j') => *sel = (*sel + 1) % n,
                KeyCode::Enter => {
                    let seed = self.clock.now().as_nanosecond() as u64 ^ std::process::id() as u64;
                    let flour = *sel;
                    let mut name = copy::suggest_name(seed).to_string();
                    let taken: Vec<String> = self
                        .store
                        .list()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|f| f.name.to_lowercase())
                        .collect();
                    let mut bump = seed;
                    while taken.contains(&name.to_lowercase()) {
                        bump = bump.wrapping_add(1);
                        name = copy::suggest_name(bump).to_string();
                        if bump.wrapping_sub(seed) > 64 {
                            break;
                        }
                    }
                    a.step = AdoptStep::Name { flour, input: name };
                }
                KeyCode::Esc | KeyCode::Char('q') => {
                    if self.live.is_some() || self.store.list().is_ok_and(|l| !l.is_empty()) {
                        self.home();
                        if matches!(self.screen, Screen::Adoption(_)) {
                            self.open_shelf();
                        }
                    } else {
                        self.quit = true;
                    }
                }
                _ => {}
            },
            AdoptStep::Name { flour, input } => match k.code {
                KeyCode::Esc => a.step = AdoptStep::Flour { sel: *flour },
                KeyCode::Backspace => {
                    input.pop();
                }
                KeyCode::Enter => {
                    let name = input.trim().to_string();
                    let flour = adopt_flour(*flour);
                    self.create(&name, flour);
                }
                KeyCode::Char(c)
                    if !k.modifiers.contains(KeyModifiers::CONTROL)
                        && input.chars().count() < sourdough_store::NAME_MAX =>
                {
                    input.push(c);
                }
                _ => {}
            },
        }
    }

    fn create(&mut self, name: &str, flour: FlourMix) {
        let now = self.now();
        match self.store.create(&self.actor, name, flour, now) {
            Ok(c) => {
                let id = c.file.id.clone();
                self.open(&id);
                if c.noop.is_some() {
                    self.say(copy::already_keeping(&c.file.name));
                } else {
                    self.say(copy::created(&c.file.name, &flour));
                    self.reveal = Some((copy::reveal(&c.file.name), self.anim_t));
                }
                self.refresh_minis();
            }
            Err(e) => self.say(store_error_note(&e)),
        }
    }

    fn shelf_key(&mut self, k: KeyEvent) {
        let Screen::Shelf(s) = &mut self.screen else {
            return;
        };
        let n = s.items.len();
        match k.code {
            KeyCode::Esc | KeyCode::Tab => self.home(),
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Up | KeyCode::Char('k') if n > 0 => s.sel = (s.sel + n - 1) % n,
            KeyCode::Down | KeyCode::Char('j') if n > 0 => s.sel = (s.sel + 1) % n,
            KeyCode::Char('n') => {
                self.screen = Screen::Adoption(Adoption {
                    step: AdoptStep::Flour { sel: 0 },
                })
            }
            KeyCode::Enter if n > 0 => match s.items[s.sel].clone() {
                ShelfItem::Starter { id, name, .. } => match self.store.switch(&self.actor, &id) {
                    Ok(_) => {
                        self.open(&id);
                        self.refresh_minis();
                        self.say(copy::switched(&name));
                    }
                    Err(e) => self.say(store_error_note(&e)),
                },
                ShelfItem::Flakes { id, ready, .. } => {
                    if !ready {
                        self.say(copy::FLAKES_NOT_READY);
                        return;
                    }
                    let now = self.now();
                    match self.store.revive(&id, &self.actor, now) {
                        Ok(c) => {
                            let fid = c.file.id.clone();
                            self.open(&fid);
                            self.refresh_minis();
                            self.say(copy::revived(&c.file.name));
                        }
                        Err(e) => self.say(store_error_note(&e)),
                    }
                }
            },
            _ => {}
        }
    }

    fn journal_key(&mut self, k: KeyEvent) {
        let Screen::Journal(j) = &mut self.screen else {
            return;
        };
        match k.code {
            KeyCode::Esc | KeyCode::Char('j') => self.home(),
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Up | KeyCode::Char('k') => j.scroll = j.scroll.saturating_add(1),
            KeyCode::Down => j.scroll = j.scroll.saturating_sub(1),
            KeyCode::PageUp => j.scroll = j.scroll.saturating_add(10),
            KeyCode::PageDown => j.scroll = j.scroll.saturating_sub(10),
            KeyCode::Char('a') => {
                self.overlay = Some(Overlay::Input(Input {
                    purpose: InputPurpose::JournalAdd,
                    text: String::new(),
                    max: sourdough_store::JOURNAL_MAX,
                }))
            }
            _ => {}
        }
    }

    fn memorial_key(&mut self, k: KeyEvent) {
        let Screen::Memorial(m) = &mut self.screen else {
            return;
        };
        match k.code {
            KeyCode::Esc | KeyCode::Char('m') => self.home(),
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Up | KeyCode::Char('k') => m.scroll = m.scroll.saturating_sub(1),
            KeyCode::Down => m.scroll = m.scroll.saturating_add(1),
            KeyCode::Enter if m.dead.is_some() => {
                self.overlay = Some(Overlay::Input(Input {
                    purpose: InputPurpose::Epitaph,
                    text: String::new(),
                    max: sourdough_store::JOURNAL_MAX,
                }))
            }
            KeyCode::Char('n') if m.dead.is_none() && self.live.is_none() => {
                self.screen = Screen::Adoption(Adoption {
                    step: AdoptStep::Flour { sel: 0 },
                })
            }
            _ => {}
        }
    }
}

/// The flour behind each adoption choice, in `copy::ADOPT_FLOURS` order.
pub fn adopt_flour(i: usize) -> FlourMix {
    match i {
        1 => FlourMix::RYE,
        2 => FlourMix::WHITE,
        _ => FlourMix::WHOLEMEAL,
    }
}

/// A starter's loaves, newest first.
pub(crate) fn loaves_of(store: &Store, id: &str) -> Vec<Doc<LoafRecord>> {
    let mut v: Vec<_> = store
        .breadbox()
        .unwrap_or_default()
        .into_iter()
        .filter(|d| d.body.starter_id == id)
        .collect();
    v.reverse();
    v
}

fn tail_journal(store: &Store, id: &str) -> Vec<JournalEntry> {
    let all = store.journal(id).unwrap_or_default();
    let skip = all.len().saturating_sub(3);
    all[skip..].to_vec()
}

fn mtime(path: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

pub(crate) fn store_error_note(e: &StoreError) -> String {
    match e {
        StoreError::Locked { .. } => copy::locked_hint().to_string(),
        StoreError::Denied { .. } => copy::not_yours(&e.to_string()),
        _ => e.to_string(),
    }
}
