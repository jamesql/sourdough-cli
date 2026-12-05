//! The bake in the kitchen: the dough beside the jar, the bake screen, the
//! slice reveal and verdict, and the breadbox. State and keys; drawing is in
//! `view_bake`.

use std::path::PathBuf;
use std::time::SystemTime;

use jiff::{SignedDuration, Timestamp};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use sourdough_render::BakeView;
use sourdough_sim::{
    BakeAction, BakeOutcome, BakeRefusal, BakeStage, Loaf, Place, Recipe, ScorePattern, Shape,
    bake_advance, bake_apply, bake_forecast, bake_observe, bake_poke,
};
use sourdough_store::{BakeFile, Doc, LoafRecord};

use crate::bakeinfo::{self, BakeInfo, Step};
use crate::card;
use crate::copy;
use crate::tui::app::{App, Confirm, Overlay, Screen, loaves_of, store_error_note};

/// The slice reveal: a beat on the whole loaf, the knife, then the crumb.
pub const KNIFE_WAIT: f64 = 1.2;
pub const SLICE_SECS: f64 = 6.5;
/// The crumb alone before the words come.
pub const CRUMB_HOLD: f64 = 1.5;
/// Each meter fills in this long.
pub const METER_SECS: f64 = 0.45;
/// Each cause appears after this long.
pub const CAUSE_SECS: f64 = 1.1;
/// The tasting note types at this many seconds a letter.
pub const NOTE_LETTER: f64 = 0.035;
/// The number of meters on the verdict.
pub const METERS: usize = 6;

/// The bake in progress with the live starter.
pub struct LiveBake {
    pub info: BakeInfo,
    /// Draws the dough (beside the jar, and full size on the bake screen).
    pub view: BakeView,
    /// The loaf this dough will become, once it is in the oven (it sets the
    /// oven spring and ear the oven scene grows towards).
    pub preview: Option<(BakeStage, Loaf)>,
    pub mtime: Option<SystemTime>,
}

impl LiveBake {
    pub fn new(file: BakeFile) -> LiveBake {
        let mut b = LiveBake {
            info: BakeInfo::new(file),
            view: BakeView::new(),
            preview: None,
            mtime: None,
        };
        b.refresh_preview();
        b
    }

    pub fn seed(&self) -> u64 {
        self.info.file.bake.seed
    }

    /// Advances the dough to `now` in memory. `full` also refreshes the
    /// forecast (a look ahead of up to five days, so not every second).
    pub fn advance(&mut self, now: Timestamp, full: bool) {
        let f = &mut self.info.file;
        f.bake = bake_advance(&f.bake, now, &f.env);
        self.info.obs = bake_observe(&f.bake, &f.env);
        self.info.poke = bake_poke(&f.bake).filter(|_| f.bake.shape.is_some());
        let stage_changed = self.info.forecast.stage != f.bake.stage;
        if full || stage_changed {
            self.info.forecast = bake_forecast(&f.bake, &f.env);
            self.info.next = bakeinfo::next_step(f, &self.info.forecast);
        }
        if stage_changed {
            self.refresh_preview();
        }
    }

    fn refresh_preview(&mut self) {
        let b = &self.info.file.bake;
        let stage = b.stage;
        if self.preview.as_ref().is_some_and(|(s, _)| *s == stage) {
            return;
        }
        self.preview = preview_loaf(&self.info.file).map(|l| (stage, l));
    }

    pub fn preview(&self) -> Option<&Loaf> {
        self.preview.as_ref().map(|(_, l)| l)
    }
}

/// The loaf a dough in the oven (or cooling) will become if it is taken out
/// when the forecast says and sliced after an hour and a half: worked out on
/// a copy, so nothing is decided for the baker.
pub fn preview_loaf(f: &BakeFile) -> Option<Loaf> {
    let b = &f.bake;
    if !matches!(
        b.stage,
        BakeStage::OvenLidOn | BakeStage::OvenLidOff | BakeStage::Cooling
    ) {
        return None;
    }
    let env = &f.env;
    let mut c = b.clone();
    if c.stage == BakeStage::OvenLidOn {
        let off = c
            .times
            .oven_at
            .map(|o| o + SignedDuration::from_mins(20))
            .unwrap_or(c.as_of)
            .max(c.as_of);
        c = bake_apply(&c, off, BakeAction::LidOff, env).0;
    }
    if c.stage == BakeStage::OvenLidOff {
        let out = bake_forecast(&c, env)
            .ready_at
            .unwrap_or(c.as_of + SignedDuration::from_mins(22))
            .max(c.as_of);
        c = bake_apply(&c, out, BakeAction::TakeOut, env).0;
    }
    let slice = c.times.out_at.unwrap_or(c.as_of) + SignedDuration::from_mins(90);
    let (done, outcome) = bake_apply(&c, slice.max(c.as_of), BakeAction::Slice, env);
    match outcome {
        BakeOutcome::Sliced { loaf } => Some(*loaf),
        _ => done.loaf,
    }
}

/// Which side panel the bake screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BakePanel {
    Steps,
    Recipe,
}

pub struct BakeScreen {
    pub panel: BakePanel,
    pub sel: usize,
}

/// A step the bake screen offers now.
#[derive(Debug, Clone)]
pub struct Choice {
    pub step: Step,
    pub action: BakeAction,
    pub label: String,
}

/// Every step that makes sense at this stage, the due one first.
pub fn choices(info: &BakeInfo) -> Vec<Choice> {
    use BakeStage as S;
    let b = &info.file.bake;
    let c = |step: Step, action: BakeAction, label: &str| Choice {
        step,
        action,
        label: label.to_string(),
    };
    let shape = |s: Shape| BakeAction::shape(s);
    let score = |p: ScorePattern| BakeAction::score(p);
    let counter = BakeAction::Proof {
        place: Place::Counter,
    };
    let fridge = BakeAction::Proof {
        place: Place::Fridge,
    };
    let mut v = match b.stage {
        S::Levain => vec![
            c(Step::Mix, BakeAction::Mix, "mix the flour and water"),
            c(
                Step::Levain,
                BakeAction::AddLevain,
                "add the levain straight away",
            ),
        ],
        S::Autolyse => vec![c(
            Step::Levain,
            BakeAction::AddLevain,
            "add the levain and salt",
        )],
        S::Bulk => vec![
            c(Step::Fold, BakeAction::Fold, "stretch and fold"),
            c(Step::Shape, shape(Shape::Batard), "shape a batard"),
            c(Step::Shape, shape(Shape::Boule), "shape a boule"),
            c(Step::Retard, fridge, "chill it unshaped (bulk retard)"),
        ],
        S::BenchRest => vec![
            c(Step::Proof, counter, "banneton, on the counter"),
            c(Step::Retard, fridge, "banneton, in the fridge overnight"),
        ],
        S::Retard if b.shape.is_none() => vec![
            c(
                Step::Shape,
                shape(Shape::Batard),
                "shape a batard from cold",
            ),
            c(Step::Shape, shape(Shape::Boule), "shape a boule from cold"),
            c(Step::Proof, counter, "back onto the counter"),
        ],
        S::Proof | S::Retard => {
            let mut v = Vec::new();
            if b.score_pattern.is_none() {
                v.push(c(
                    Step::Score,
                    score(ScorePattern::SingleSlash),
                    "score: one long slash",
                ));
                v.push(c(Step::Score, score(ScorePattern::Cross), "score: a cross"));
                v.push(c(
                    Step::Score,
                    score(ScorePattern::Wheat),
                    "score: wheat ear",
                ));
            }
            v.push(c(Step::Oven, BakeAction::Oven, "into the oven"));
            if b.stage == S::Proof {
                v.push(c(Step::Retard, fridge, "into the fridge"));
            } else {
                v.push(c(Step::Proof, counter, "out onto the counter"));
            }
            v
        }
        S::OvenLidOn => vec![
            c(Step::Lid, BakeAction::LidOff, "take the lid off"),
            c(Step::Out, BakeAction::TakeOut, "take it out now"),
        ],
        S::OvenLidOff => vec![c(Step::Out, BakeAction::TakeOut, "take it out")],
        S::Cooling => vec![c(Step::Slice, BakeAction::Slice, "slice it")],
        S::Sliced | S::Lost => Vec::new(),
    };
    // The due step first.
    if let Some(n) = info.next {
        if let Some(i) = v.iter().position(|x| x.step == n.step) {
            let x = v.remove(i);
            v.insert(0, x);
        }
    }
    v
}

/// The slice reveal and the verdict, for a loaf just sliced or replayed from
/// the breadbox.
pub struct VerdictView {
    pub doc: Doc<LoafRecord>,
    /// Animation time the reveal started.
    pub t0: f64,
    pub view: BakeView,
    /// Came from the breadbox (esc goes back there).
    pub from_breadbox: bool,
    /// Lines scrolled down, once everything has appeared (short panels).
    pub scroll: usize,
}

impl VerdictView {
    pub fn new(doc: Doc<LoafRecord>, t0: f64, from_breadbox: bool) -> VerdictView {
        VerdictView {
            doc,
            t0,
            view: BakeView::new(),
            from_breadbox,
            scroll: 0,
        }
    }

    /// When the words start, after the reveal and the hold.
    pub fn words_at() -> f64 {
        KNIFE_WAIT + SLICE_SECS + CRUMB_HOLD
    }

    /// Seconds until everything has appeared.
    pub fn total(&self) -> f64 {
        let l = &self.doc.body.loaf;
        Self::words_at()
            + METER_SECS * METERS as f64
            + CAUSE_SECS * l.causes.len() as f64
            + NOTE_LETTER * l.tasting_note.chars().count() as f64
            + 0.5
    }

    pub fn finished(&self, anim_t: f64) -> bool {
        anim_t - self.t0 >= self.total()
    }
}

/// A recent loaf on the luxurious shelf, with its own picture cache.
pub struct ShelfLoaf {
    pub id: String,
    pub number: u32,
    pub loaf: Loaf,
    pub view: BakeView,
}

pub struct BreadboxView {
    /// Newest first.
    pub loaves: Vec<Doc<LoafRecord>>,
    pub sel: usize,
    /// Show the crumb instead of the turning loaf.
    pub crumb: bool,
    pub view: BakeView,
}

impl App {
    // ----------------------------------------------------------- kitchen

    /// `b` in the kitchen with no bake in progress.
    pub(crate) fn bake_key_in_kitchen(&mut self, ready: bool) {
        if ready {
            self.overlay = Some(Overlay::Confirm(Confirm::Bake));
        } else {
            self.say(copy::bake_not_yet(false));
        }
    }

    pub(crate) fn start_bake(&mut self) {
        let Some(id) = self.live.as_ref().map(|l| l.id().to_string()) else {
            return;
        };
        let now = self.now();
        match self
            .store
            .bake_start(&id, &self.actor, &Recipe::country_loaf(), now)
        {
            Ok(started) => {
                let name = started.starter.name.clone();
                self.replace_file(started.starter);
                if let Some(live) = self.live.as_mut() {
                    live.bake = Some(LiveBake::new(started.bake));
                }
                self.open_bake();
                self.say(copy::bake_started_note(&name));
            }
            Err(e) => self.say(store_error_note(&e)),
        }
    }

    pub(crate) fn open_bake(&mut self) {
        if self.live.as_ref().is_some_and(|l| l.bake.is_some()) {
            self.screen = Screen::Bake(BakeScreen {
                panel: BakePanel::Steps,
                sel: 0,
            });
        }
    }

    /// Re-reads the bake from disk (someone else may have taken a step).
    pub(crate) fn reload_bake(&mut self) {
        let now = self.now();
        let Some(live) = self.live.as_mut() else {
            return;
        };
        let fresh = self.store.bake(live.id(), now).ok().flatten();
        match (fresh, live.bake.as_mut()) {
            (Some(f), Some(b)) => {
                let view = std::mem::take(&mut b.view);
                let mut nb = LiveBake::new(f);
                nb.view = view;
                *b = nb;
            }
            (Some(f), None) => live.bake = Some(LiveBake::new(f)),
            (None, _) => live.bake = None,
        }
        live.loaves = loaves_of(&self.store, &live.report.file.id);
        if live.bake.is_none() && matches!(self.screen, Screen::Bake(_)) {
            self.screen = Screen::Kitchen;
        }
    }

    // ----------------------------------------------------------- bake screen

    pub(crate) fn bake_key(&mut self, k: KeyEvent) {
        let Some(info) = self
            .live
            .as_ref()
            .and_then(|l| l.bake.as_ref())
            .map(|b| b.info.clone())
        else {
            self.screen = Screen::Kitchen;
            return;
        };
        let options = choices(&info);
        let Screen::Bake(bs) = &mut self.screen else {
            return;
        };
        match k.code {
            KeyCode::Esc | KeyCode::Char('b') => self.screen = Screen::Kitchen,
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('r') => {
                bs.panel = match bs.panel {
                    BakePanel::Steps => BakePanel::Recipe,
                    BakePanel::Recipe => BakePanel::Steps,
                }
            }
            KeyCode::Up | KeyCode::Char('k') if !options.is_empty() => {
                bs.sel = (bs.sel + options.len() - 1) % options.len()
            }
            KeyCode::Down | KeyCode::Char('j') if !options.is_empty() => {
                bs.sel = (bs.sel + 1) % options.len()
            }
            KeyCode::Enter => {
                if let Some(c) = options.get(bs.sel.min(options.len().saturating_sub(1))) {
                    let (step, action) = (c.step, c.action);
                    self.bake_step(step, action);
                }
            }
            KeyCode::Char(d @ '1'..='9') => {
                let i = d as usize - '1' as usize;
                if let Some(c) = options.get(i) {
                    let (step, action) = (c.step, c.action);
                    self.bake_step(step, action);
                }
            }
            KeyCode::Char('p') => match info.poke {
                Some(p) => self.say(format!("{}: {}.", copy::POKE_TITLE, copy::poke_line(p))),
                None => self.say(info.glance()),
            },
            KeyCode::Char('x') => self.overlay = Some(Overlay::Confirm(Confirm::Abandon)),
            _ => {}
        }
    }

    /// Takes a step of the bake through the store.
    pub fn bake_step(&mut self, step: Step, action: BakeAction) {
        let Some(id) = self.live.as_ref().map(|l| l.id().to_string()) else {
            return;
        };
        let now = self.now();
        let res = match self.store.bake_act(&id, &self.actor, action, now) {
            Ok(r) => r,
            Err(e) => {
                self.say(store_error_note(&e));
                return;
            }
        };
        match &res.outcome {
            BakeOutcome::Refused { reason } => {
                let p = match reason {
                    BakeRefusal::NotShaped => copy::not_shaped(),
                    _ => copy::wrong_stage(copy::bake_stage_label(res.bake.bake.stage), None),
                };
                self.say(p.message);
                return;
            }
            BakeOutcome::Sliced { .. } => {
                if let Some(live) = self.live.as_mut() {
                    live.bake = None;
                    live.loaves = loaves_of(&self.store, &id);
                }
                if let Ok(f) = self.store.load(&id, now) {
                    self.replace_file(f);
                }
                self.refresh_shelf_loaves();
                if let Some(doc) = res.loaf {
                    self.screen =
                        Screen::Verdict(Box::new(VerdictView::new(doc, self.anim_t, false)));
                }
                return;
            }
            _ => {}
        }
        let line = match &res.outcome {
            BakeOutcome::BulkEnded { rise, target, .. } => format!(
                "{} {}",
                copy::step_done(step, res.bake.bake.folds),
                copy::bulk_ended(*rise, *target)
            ),
            BakeOutcome::Folded { folds, .. } => copy::step_done(Step::Fold, *folds),
            _ => copy::step_done(step, res.bake.bake.folds),
        };
        if let Ok(f) = self.store.load(&id, now) {
            self.replace_file(f);
        }
        if res.finished {
            if let Some(live) = self.live.as_mut() {
                live.bake = None;
            }
            let name = self.live_name();
            self.screen = Screen::Kitchen;
            self.say(copy::bake_abandoned(&name));
            return;
        }
        if let Some(live) = self.live.as_mut() {
            match live.bake.as_mut() {
                Some(b) => {
                    let view = std::mem::take(&mut b.view);
                    let mut nb = LiveBake::new(res.bake);
                    nb.view = view;
                    *b = nb;
                }
                None => live.bake = Some(LiveBake::new(res.bake)),
            }
        }
        if let Screen::Bake(bs) = &mut self.screen {
            bs.sel = 0;
        }
        self.say(line);
    }

    pub(crate) fn abandon_bake(&mut self) {
        self.bake_step(Step::Mix, BakeAction::Abandon);
    }

    // ----------------------------------------------------------- verdict

    pub(crate) fn verdict_key(&mut self, k: KeyEvent) {
        let anim = self.anim_t;
        let Screen::Verdict(v) = &mut self.screen else {
            return;
        };
        match k.code {
            KeyCode::Enter | KeyCode::Char(' ') => {
                if v.finished(anim) {
                    v.t0 = anim;
                    v.scroll = 0;
                } else {
                    // Straight to the end.
                    v.t0 = anim - v.total();
                }
            }
            KeyCode::Up | KeyCode::Char('k') => v.scroll = v.scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => v.scroll = v.scroll.saturating_add(1),
            KeyCode::Char('c') => {
                let doc = v.doc.clone();
                self.export_card(&doc);
            }
            KeyCode::Char('l') => self.open_breadbox(),
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Esc => {
                if v.from_breadbox {
                    self.open_breadbox();
                } else {
                    self.home();
                }
            }
            _ => {}
        }
    }

    // ----------------------------------------------------------- breadbox

    pub(crate) fn open_breadbox(&mut self) {
        let mut loaves = self.store.breadbox().unwrap_or_default();
        loaves.reverse();
        self.screen = Screen::Breadbox(Box::new(BreadboxView {
            loaves,
            sel: 0,
            crumb: false,
            view: BakeView::new(),
        }));
    }

    pub(crate) fn breadbox_key(&mut self, k: KeyEvent) {
        let anim = self.anim_t;
        let Screen::Breadbox(b) = &mut self.screen else {
            return;
        };
        let n = b.loaves.len();
        match k.code {
            KeyCode::Esc | KeyCode::Char('l') => self.home(),
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Left | KeyCode::Up | KeyCode::Char('k') | KeyCode::Char('h') if n > 0 => {
                b.sel = (b.sel + n - 1) % n
            }
            KeyCode::Right | KeyCode::Down | KeyCode::Char('j') if n > 0 => b.sel = (b.sel + 1) % n,
            KeyCode::Char('v') => b.crumb = !b.crumb,
            KeyCode::Enter if n > 0 => {
                let doc = b.loaves[b.sel].clone();
                self.screen = Screen::Verdict(Box::new(VerdictView::new(doc, anim, true)));
            }
            KeyCode::Char('c') if n > 0 => {
                let doc = b.loaves[b.sel].clone();
                self.export_card(&doc);
            }
            _ => {}
        }
    }

    /// Writes a PNG card for a loaf into the current directory.
    pub(crate) fn export_card(&mut self, doc: &Doc<LoafRecord>) {
        let spec = card::Spec {
            number: Some(doc.body.number),
            code: Some(doc.body.code.clone()),
            color: sourdough_render::ColorTier::TrueColor,
            scale: 4,
        };
        let path = PathBuf::from(format!("loaf-{}.png", doc.body.number));
        match card::render(&doc.body.loaf, card::Format::Png, &spec) {
            Ok(bytes) => match std::fs::write(&path, bytes) {
                Ok(()) => {
                    let shown = std::fs::canonicalize(&path)
                        .unwrap_or(path)
                        .display()
                        .to_string();
                    self.say(copy::card_written(&shown, "png"));
                }
                Err(e) => self.say(e.to_string()),
            },
            Err(why) => self.say(copy::card_unavailable(&why).message),
        }
    }

    /// Recent loaves for the luxurious shelf, keeping their picture caches.
    pub(crate) fn refresh_shelf_loaves(&mut self) {
        let mut all = self.store.breadbox().unwrap_or_default();
        all.reverse();
        let mut next = Vec::new();
        for d in all.into_iter().take(3) {
            let view = match self.shelf_loaves.iter().position(|s| s.id == d.id) {
                Some(i) => self.shelf_loaves.swap_remove(i).view,
                None => BakeView::new(),
            };
            next.push(ShelfLoaf {
                id: d.id,
                number: d.body.number,
                loaf: d.body.loaf,
                view,
            });
        }
        self.shelf_loaves = next;
    }
}
