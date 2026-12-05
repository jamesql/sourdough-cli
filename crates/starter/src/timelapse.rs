//! `starter timelapse` (07-features §3): the real kitchen, played against a
//! throwaway store in a temporary directory with a `VirtualClock` and a
//! script of actions. The only place time is compressed, and it says so
//! across the top of the screen the whole time. It never reads or writes
//! the real saves.
//!
//! A script is a starter's story: actions at simulated times (adopt, feed,
//! leave it alone), plus a little judgement while it plays (bake when the
//! starter is ready, take each bake step when it is due). How fast simulated
//! time runs depends on what is on screen: days fly by, a bake slows to
//! hours, the oven to minutes, and the slice reveal plays in real time. The
//! same script and seed always give the same frames.

use std::time::Duration;

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use sourdough_render::Caps;
use sourdough_sim::{Action, BakeStage, FlourMix, NewStarter, Phase};
use sourdough_store::{Actor, Store};
use tempfile::TempDir;

use crate::cli::{ScriptArg, TimelapseArgs};
use crate::clock::{Clock, VirtualClock};
use crate::copy;
use crate::output::{Mode, exit};
use crate::recipe::Recipe;
use crate::tui::app::{App, Msg, Overlay, Screen};
use crate::tui::bake::VerdictView;

/// Every sandbox story starts here (a Saturday morning).
pub const T0: &str = "2026-12-05T08:00:00Z";
/// One simulated day in this many real seconds, unless `--speed` says otherwise.
pub const DEFAULT_DAY_SECS: f64 = 20.0;
/// Seconds of real time the script waits after it ends before finishing.
const OUTRO: f64 = 3.0;

/// Parses `1d=20s`, `1h=2s`, `30m=1s`: simulated seconds per real second.
pub fn parse_speed(s: &str) -> Result<f64, String> {
    let bad = || copy::bad_speed(s);
    let (sim, real) = s.split_once('=').ok_or_else(bad)?;
    let secs = |t: &str| -> Option<f64> {
        let t = t.trim().to_ascii_lowercase();
        let (num, unit) = t.split_at(t.find(|c: char| c.is_ascii_alphabetic())?);
        let n: f64 = num.trim().parse().ok()?;
        let k = match unit.trim() {
            "s" | "sec" | "secs" => 1.0,
            "m" | "min" | "mins" => 60.0,
            "h" | "hr" | "hour" | "hours" => 3600.0,
            "d" | "day" | "days" => 86_400.0,
            _ => return None,
        };
        (n.is_finite() && n > 0.0).then_some(n * k)
    };
    let (a, b) = (secs(sim).ok_or_else(bad)?, secs(real).ok_or_else(bad)?);
    Ok(a / b)
}

/// What a script does at a simulated moment.
#[derive(Debug, Clone)]
enum Ev {
    /// Mix the sandbox starter.
    Adopt {
        flour: FlourMix,
    },
    /// Feed 1:1:1 (`show` plays the feed sequence on the jar).
    Feed {
        show: bool,
    },
    Journal(&'static str),
}

/// A played story.
pub struct Player {
    pub app: App,
    pub clock: VirtualClock,
    pub script: ScriptArg,
    t0: Timestamp,
    events: Vec<(SignedDuration, Ev)>,
    next_ev: usize,
    /// Simulated seconds per real second for the starter's days.
    day_speed: f64,
    /// When the story's simulated part ends (neglect, rescue).
    end_at: Option<Timestamp>,
    /// Real seconds played.
    pub real: f64,
    /// Real time at which the story ended, if it has.
    ended_at: Option<f64>,
    bake_wanted: bool,
    /// Real seconds held still at the start (the adoption beat).
    intro: f64,
    pub seed: u64,
    _home: TempDir,
}

impl Player {
    pub fn new(args: &TimelapseArgs, size: (u16, u16), caps: Caps) -> Result<Player, String> {
        let home = tempfile::tempdir().map_err(|e| e.to_string())?;
        let store = Store::open(Some(home.path()))
            .map_err(|e| e.to_string())?
            .with_time_zone(TimeZone::UTC);
        let t0: Timestamp = T0.parse().map_err(|e: jiff::Error| e.to_string())?;
        let day_speed = match &args.speed {
            Some(s) => parse_speed(s)?,
            None => 86_400.0 / DEFAULT_DAY_SECS,
        };
        let seed = args.seed;
        let human = Actor::Human;
        let name = copy::suggest_name(seed).to_string();
        let h = SignedDuration::from_hours;
        let mut events: Vec<(SignedDuration, Ev)> = Vec::new();
        let mut start = t0;
        let mut end_at = None;
        let mut bake_wanted = false;
        let mut intro = 0.0;
        // A starter kept well for `days` before the story starts, fed twice a
        // day: set up on the sandbox store at its real timestamps.
        let mature = |days: i64| -> Result<Timestamp, String> {
            let born = t0 - h(24 * days);
            store
                .create_with(
                    &human,
                    &name,
                    NewStarter::king_arthur(seed, FlourMix::WHOLEMEAL),
                    born,
                )
                .map_err(|e| e.to_string())?;
            let mut last = born;
            for d in 0..days {
                for hh in [1, 13] {
                    let at = born + h(24 * d + hh);
                    if at < t0 {
                        store
                            .act(&name, &human, feed_action(), at)
                            .map_err(|e| e.to_string())?;
                        last = at;
                    }
                }
            }
            Ok(last)
        };
        match args.script {
            ScriptArg::Week | ScriptArg::Demo => {
                events.push((
                    SignedDuration::ZERO,
                    Ev::Adopt {
                        flour: FlourMix::WHOLEMEAL,
                    },
                ));
                let days = args.days.unwrap_or(21).clamp(2, 60) as i64;
                for d in 0..days {
                    for (hh, show) in [(1, d == 0 || d == 6), (13, false)] {
                        events.push((h(24 * d + hh), Ev::Feed { show }));
                    }
                }
                events.push((
                    h(26),
                    Ev::Journal("Bubbles already! Smells a bit like old socks."),
                ));
                events.push((
                    h(24 * 3 + 2),
                    Ev::Journal("Nothing happening. Is it dead? The guide says keep going."),
                ));
                bake_wanted = true;
                intro = 1.5;
            }
            ScriptArg::Bake => {
                let last = mature(14)?;
                start = last + h(1);
                bake_wanted = true;
            }
            ScriptArg::Neglect => {
                mature(30)?;
                // It ends when the starter dies (about two weeks on the
                // counter), or after this many days.
                let days = args.days.unwrap_or(40).clamp(2, 90) as i64;
                end_at = Some(t0 + h(24 * days));
                events.push((
                    h(2),
                    Ev::Journal("Off on holiday. It will be fine on the counter, surely."),
                ));
            }
            ScriptArg::Rescue => {
                let last = mature(30)?;
                let idle = 9;
                let days = args.days.unwrap_or(16).clamp(idle as u32 + 2, 60) as i64;
                let back = last + h(24 * idle);
                let off = back.duration_since(t0);
                events.push((
                    off,
                    Ev::Journal("Home. There is hooch on top and it smells of nail varnish."),
                ));
                for d in 0..(days - idle) {
                    for (hh, show) in [(0, d == 0), (12, false)] {
                        events.push((off + h(24 * d + hh), Ev::Feed { show }));
                    }
                }
                end_at = Some(t0 + h(24 * days));
            }
        }
        events.sort_by_key(|(t, _)| *t);
        let clock = VirtualClock::new(start);
        let mut app = App::new(store, human, None, Box::new(clock.clone()), caps, size);
        app.allow_timelapse = false;
        app.throttle = 0.4;
        let mut p = Player {
            app,
            clock,
            script: args.script,
            t0,
            events,
            next_ev: 0,
            day_speed,
            end_at,
            real: 0.0,
            ended_at: None,
            bake_wanted,
            intro,
            seed,
            _home: home,
        };
        p.update_banner();
        Ok(p)
    }

    pub fn done(&self) -> bool {
        self.ended_at.is_some_and(|t| self.real - t >= OUTRO)
    }

    /// Simulated seconds per real second for what is on screen now.
    pub fn speed(&self) -> f64 {
        let demo = self.script == ScriptArg::Demo;
        if self.real < self.intro {
            return 0.0;
        }
        if self.ended_at.is_some() {
            return 0.0;
        }
        match &self.app.screen {
            Screen::Verdict(_) | Screen::Memorial(_) => return 0.0,
            Screen::Adoption(_) => return 0.0,
            _ => {}
        }
        if matches!(self.app.overlay, Some(Overlay::FeedSeq(_))) {
            return 600.0;
        }
        if self.app.reveal.is_some() {
            return 1800.0;
        }
        let live = self.app.live.as_ref();
        if let Some(b) = live.and_then(|l| l.bake.as_ref()) {
            return match b.info.stage() {
                // The oven in minutes: about ten seconds for forty minutes.
                BakeStage::OvenLidOn | BakeStage::OvenLidOff => 330.0,
                BakeStage::Cooling => 7200.0,
                _ if demo => 10_800.0,
                _ => 3600.0,
            };
        }
        if demo {
            // The first days slowly enough to see the false rise and the
            // quiet; after that, briskly to the real rise.
            let age = live.map(|l| l.report.age_days()).unwrap_or(0.0);
            return if age < 5.0 {
                86_400.0 / 2.6
            } else {
                86_400.0 / 1.2
            };
        }
        self.day_speed
    }

    /// Plays `dt` real seconds.
    pub fn step(&mut self, dt: f64) {
        let speed = self.speed();
        self.real += dt;
        if speed > 0.0 {
            self.clock
                .advance(SignedDuration::from_secs_f64(dt * speed));
        }
        let now = self.clock.now();
        while let Some((at, ev)) = self.events.get(self.next_ev).cloned() {
            if self.t0 + at > now {
                break;
            }
            self.next_ev += 1;
            self.run(ev, now);
        }
        self.drive_bake(now);
        self.app.update(Msg::Tick(Duration::from_secs_f64(dt)));
        self.check_end(now);
        self.update_banner();
    }

    fn run(&mut self, ev: Ev, now: Timestamp) {
        let human = Actor::Human;
        match ev {
            Ev::Adopt { flour } => {
                let name = copy::suggest_name(self.seed).to_string();
                if let Ok(c) = self.app.store.create_with(
                    &human,
                    &name,
                    NewStarter::king_arthur(self.seed, flour),
                    now,
                ) {
                    let id = c.file.id.clone();
                    self.app.open(&id);
                    self.app.reveal = Some((copy::reveal(&c.file.name), self.app.anim_t));
                    self.app.refresh_minis();
                }
            }
            Ev::Feed { show } => {
                // Feeds wait while a bake has the kitchen.
                let Some(live) = self.app.live.as_ref() else {
                    return;
                };
                if live.bake.is_some() || live.report.is_dead() {
                    return;
                }
                let r = Recipe {
                    keep_g: 50.0,
                    flour_g: 50.0,
                    water_g: 50.0,
                    flour: FlourMix::WHOLEMEAL,
                };
                if show && matches!(self.app.screen, Screen::Kitchen) && self.app.overlay.is_none()
                {
                    self.app.feed(r);
                } else {
                    let id = live.id().to_string();
                    if let Ok(res) = self.app.store.act(&id, &human, r.action(), now) {
                        self.app.replace_file(res.file);
                    }
                }
            }
            Ev::Journal(text) => {
                if let Some(id) = self.app.live.as_ref().map(|l| l.id().to_string()) {
                    let _ = self.app.store.journal_add(&id, &human, text, now);
                    if let Ok(f) = self.app.store.load(&id, now) {
                        self.app.replace_file(f);
                    }
                }
            }
        }
    }

    /// Bakes when the starter is ready, and takes each step when it is due.
    fn drive_bake(&mut self, now: Timestamp) {
        if !self.bake_wanted || self.app.overlay.is_some() {
            return;
        }
        let Some(live) = self.app.live.as_ref() else {
            return;
        };
        match &live.bake {
            None => {
                let ready = live.obs().ready_to_bake && !live.report.is_dead();
                if ready && live.loaves.is_empty() && matches!(self.app.screen, Screen::Kitchen) {
                    self.app.start_bake();
                }
            }
            Some(b) => {
                let next = b.info.next;
                if !matches!(self.app.screen, Screen::Bake(_)) {
                    self.app.open_bake();
                }
                let Some(n) = next else {
                    return;
                };
                // Act a little into each window, as a baker watching would.
                let at = match (n.at, n.past) {
                    (Some(a), Some(p)) if p > a => {
                        a + SignedDuration::from_secs((p.as_second() - a.as_second()) / 5)
                    }
                    (Some(a), _) => a,
                    _ => now,
                };
                if now >= at {
                    self.app.bake_step(n.step, n.step.action());
                }
            }
        }
    }

    fn check_end(&mut self, now: Timestamp) {
        if self.ended_at.is_some() {
            return;
        }
        let over = match &self.app.screen {
            Screen::Verdict(v) => v.finished(self.app.anim_t),
            Screen::Memorial(_) => true,
            _ => false,
        } || self.end_at.is_some_and(|e| now >= e)
            || self
                .app
                .live
                .as_ref()
                .is_some_and(|l| l.report.obs.phase == Phase::Dead && self.end_at.is_none());
        if over {
            self.ended_at = Some(self.real);
        }
    }

    fn update_banner(&mut self) {
        let speed = self.speed();
        let label = if speed <= 0.0 {
            "real time".to_string()
        } else if speed >= 86_400.0 / 120.0 {
            format!("1 day = {} s", crate::recipe::short(86_400.0 / speed))
        } else if speed >= 60.0 {
            format!("1 h = {} s", crate::recipe::short(3600.0 / speed))
        } else {
            format!("1 min = {} s", crate::recipe::short(60.0 / speed))
        };
        let day = self
            .app
            .live
            .as_ref()
            .map(|l| l.report.age_days().max(0.0).floor() as i64)
            .unwrap_or(0);
        self.app.banner = Some(copy::timelapse_banner(day, &label));
        self.app.caption = self.caption();
    }

    /// The story so far, in one line.
    fn caption(&self) -> Option<String> {
        let live = self.app.live.as_ref()?;
        if let Screen::Verdict(_) = self.app.screen {
            return Some(copy::TL_SLICE.to_string());
        }
        if let Some(b) = &live.bake {
            return Some(copy::tl_bake(copy::bake_stage_label(b.info.stage())));
        }
        let age = live.report.age_days();
        let phase = live.obs().phase;
        Some(
            match (self.script, phase) {
                (_, Phase::Dead) => copy::TL_DEAD,
                (ScriptArg::Neglect | ScriptArg::Rescue, Phase::Hooch | Phase::Hungry) => {
                    copy::TL_NEGLECT
                }
                (
                    ScriptArg::Neglect | ScriptArg::Rescue,
                    Phase::Sluggish | Phase::Sour | Phase::Spoiling,
                ) => copy::TL_DECLINE,
                _ if live.obs().ready_to_bake => copy::TL_READY,
                (_, Phase::Newborn) => copy::TL_DAY0,
                (_, Phase::FalseRise) => copy::TL_FALSE_RISE,
                (_, Phase::Quiet) => copy::TL_QUIET,
                _ if age < 0.4 => copy::TL_DAY0,
                _ if age < 2.6 => copy::TL_FALSE_RISE,
                _ => copy::TL_RISE,
            }
            .to_string(),
        )
    }
}

fn feed_action() -> Action {
    Action::Feed {
        keep_g: 50.0,
        flour_g: 50.0,
        water_g: 50.0,
        flour: FlourMix::WHOLEMEAL,
    }
}

/// Plays a whole script offscreen at `fps`, calling `frame` after every step
/// (for frame dumps and tests). Returns the player at the end, or after
/// `max_secs` of real time.
pub fn run_offscreen(
    args: &TimelapseArgs,
    size: (u16, u16),
    caps: Caps,
    fps: f64,
    max_secs: f64,
    mut frame: impl FnMut(&mut Player),
) -> Result<Player, String> {
    let mut p = Player::new(args, size, caps)?;
    let dt = 1.0 / fps;
    while !p.done() && p.real < max_secs {
        p.step(dt);
        frame(&mut p);
    }
    Ok(p)
}

/// How long the slice reveal and verdict hold the screen (for pacing tests).
pub fn verdict_secs() -> f64 {
    VerdictView::words_at()
}

/// `starter timelapse` from the command line: needs a terminal.
pub fn run_cli(args: &TimelapseArgs, mode: Mode) -> i32 {
    use std::io::IsTerminal;
    if let Some(s) = &args.speed {
        if let Err(e) = parse_speed(s) {
            eprintln!("starter: {e}");
            return exit::USAGE;
        }
    }
    let tty = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if mode != Mode::Human || !tty {
        eprintln!("starter: {}", copy::TIMELAPSE_NEEDS_TTY);
        return exit::NOT_POSSIBLE;
    }
    crate::tui::run_timelapse(args)
}
