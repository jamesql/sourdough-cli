//! A new starter's first week as a time-lapse, driven by the real simulation.
//!
//! cargo run -p sourdough-render --example week -- [options]
//!
//!   --speed S      real seconds per simulated day (default 20)
//!   --days N       days to run (default 8)
//!   --seed N       genome seed (default 1)
//!   --temp C       kitchen temperature, degrees C (default 21)
//!   --flour F      wholemeal | white | rye (default wholemeal)
//!   --name NAME    name on the label (default Doughbert)
//!   --tier T       truecolor | 256 | 16 | mono
//!   --dump P.png   render offscreen instead: --size WxH --time T (real seconds from start)
//!                  --frames N --fps F (or --every-hours H, or --at-days 2.2,6.9,...)
//!                  --strip --crop x,y,w,h --scale PX
//!
//! Keys: space pause, + / - faster or slower, c colour tier, q or Esc quit.

use std::io::{self, Write};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};
use ratatui::crossterm::{cursor, execute, queue};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use sourdough_render::presets::phase_name;
use sourdough_render::quantize::quantize;
use sourdough_render::{Caps, ColorTier, JarScene, JarView, Lin, PixelCanvas, SceneEnv};
use sourdough_sim::scenario::{Schedule, at_hours};
use sourdough_sim::{
    Env, FlourMix, NewStarter, Note, Observation, Outcome, Starter, advance, apply, observe,
};

mod common;

/// Real seconds per animation step when rendering offscreen.
const DUMP_DT: f64 = 1.0 / 30.0;
/// The starter is mixed at 08:00 on day 0.
const MIXED_AT_HOUR: f64 = 8.0;

struct Args {
    speed: f64,
    days: f64,
    seed: u64,
    temp: f64,
    flour: FlourMix,
    name: String,
    tier: ColorTier,
    dump: Option<String>,
    size: (u16, u16),
    time: f64,
    frames: u32,
    fps: f64,
    every_hours: Option<f64>,
    at_days: Vec<f64>,
    strip: bool,
    crop: Option<(u16, u16, u16, u16)>,
    scale: u32,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        speed: 20.0,
        days: 8.0,
        seed: 1,
        temp: 21.0,
        flour: FlourMix::WHOLEMEAL,
        name: "Doughbert".into(),
        tier: ColorTier::TrueColor,
        dump: None,
        size: (100, 30),
        time: 0.0,
        frames: 1,
        fps: 2.0,
        every_hours: None,
        at_days: Vec::new(),
        strip: false,
        crop: None,
        scale: 5,
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut val = || it.next().ok_or_else(|| format!("{k} needs a value"));
        let num = |v: String| v.parse::<f64>().map_err(|_| format!("bad number {v}"));
        match k.as_str() {
            "--speed" => a.speed = num(val()?)?.max(0.5),
            "--days" => a.days = num(val()?)?.max(0.1),
            "--seed" => a.seed = num(val()?)? as u64,
            "--temp" => a.temp = num(val()?)?,
            "--flour" => {
                a.flour = match val()?.to_ascii_lowercase().as_str() {
                    "white" => FlourMix::WHITE,
                    "wholemeal" | "wholewheat" | "whole" => FlourMix::WHOLEMEAL,
                    "rye" => FlourMix::RYE,
                    other => return Err(format!("unknown flour {other}")),
                }
            }
            "--name" => a.name = val()?,
            "--tier" => {
                let v = val()?;
                a.tier = ColorTier::parse(&v).ok_or_else(|| format!("unknown tier {v}"))?;
            }
            "--dump" => a.dump = Some(val()?),
            "--size" => {
                let v = val()?;
                let (w, h) = v.split_once('x').ok_or("size is WxH")?;
                a.size = (
                    w.parse().map_err(|_| "bad width")?,
                    h.parse().map_err(|_| "bad height")?,
                );
            }
            "--time" => a.time = num(val()?)?.max(0.0),
            "--frames" => a.frames = num(val()?)?.max(1.0) as u32,
            "--fps" => a.fps = num(val()?)?.max(0.01),
            "--every-hours" => a.every_hours = Some(num(val()?)?.max(0.01)),
            "--strip" => a.strip = true,
            "--at-days" => {
                a.at_days = val()?
                    .split(',')
                    .filter_map(|t| t.trim().parse().ok())
                    .collect();
                a.at_days.sort_by(f64::total_cmp);
            }
            "--crop" => {
                let v = val()?;
                let n: Vec<u16> = v.split(',').filter_map(|t| t.parse().ok()).collect();
                if n.len() != 4 {
                    return Err("crop is x,y,w,h in cells".into());
                }
                a.crop = Some((n[0], n[1], n[2], n[3]));
            }
            "--scale" => a.scale = num(val()?)?.max(1.0) as u32,
            "-h" | "--help" => {
                println!(
                    "{}",
                    include_str!("week.rs")
                        .lines()
                        .take(16)
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(a)
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    let res = match args.dump.clone() {
        Some(path) => dump(&args, &path),
        None => run_tui(&args),
    };
    if let Err(e) = res {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------- the time-lapse

/// The simulation on a virtual clock, plus what the overlay needs to know.
struct Lapse {
    env: Env,
    schedule: Schedule,
    born: Timestamp,
    feeds: Vec<f64>,
    next_feed: usize,
    starter: Starter,
    /// Simulated hours since mixing.
    sim_h: f64,
    end_h: f64,
    /// Real seconds per simulated day.
    speed: f64,
    /// Real clock (seconds of playback, pauses excluded).
    real_t: f64,
    obs: Observation,
    fed_at_real: Option<f64>,
    feeds_done: usize,
    ready_at_h: Option<f64>,
    peak_this_cycle: f32,
}

impl Lapse {
    fn new(args: &Args) -> Self {
        let born: Timestamp = "2026-01-05T08:00:00Z".parse().expect("valid timestamp");
        let env = Env::fixed(args.temp);
        let schedule = Schedule::standard(args.flour);
        let end_h = args.days * 24.0;
        let starter = Starter::new(born, &NewStarter::king_arthur(args.seed, args.flour));
        let obs = observe(&starter, &env);
        Self {
            feeds: schedule.feed_hours(end_h),
            env,
            schedule,
            born,
            next_feed: 0,
            starter,
            sim_h: 0.0,
            end_h,
            speed: args.speed,
            real_t: 0.0,
            obs,
            fed_at_real: None,
            feeds_done: 0,
            ready_at_h: None,
            peak_this_cycle: 1.0,
        }
    }

    /// Advance by `dt` real seconds. Returns true if a feed happened.
    fn tick(&mut self, dt: f64) -> bool {
        self.real_t += dt;
        let target = (self.sim_h + dt / self.speed * 24.0).min(self.end_h);
        if target <= self.sim_h {
            return false;
        }
        let mut fed = false;
        while self.next_feed < self.feeds.len() && self.feeds[self.next_feed] <= target {
            let at = at_hours(self.born, self.feeds[self.next_feed]);
            let s = advance(&self.starter, at, &self.env);
            let (s, outcome) = apply(&s, at, self.schedule.action(), &self.env);
            self.starter = s;
            if matches!(outcome, Outcome::Fed { .. }) {
                fed = true;
                self.feeds_done += 1;
                self.fed_at_real = Some(self.real_t);
                self.peak_this_cycle = 1.0;
            }
            self.next_feed += 1;
        }
        self.starter = advance(&self.starter, at_hours(self.born, target), &self.env);
        self.sim_h = target;
        self.obs = observe(&self.starter, &self.env);
        self.peak_this_cycle = self.peak_this_cycle.max(self.obs.rise);
        if self.ready_at_h.is_none()
            && let Some(r) = self.starter.state.first_ready_at
        {
            self.ready_at_h = Some((r.as_second() - self.born.as_second()) as f64 / 3600.0);
        }
        fed
    }

    fn hour_of_day(&self) -> f64 {
        (MIXED_AT_HOUR + self.sim_h).rem_euclid(24.0)
    }

    fn finished(&self) -> bool {
        self.sim_h >= self.end_h
    }
}

/// Scene, view and simulation stepped together.
struct Show {
    lapse: Lapse,
    scene: JarScene,
    view: JarView,
}

impl Show {
    fn new(args: &Args) -> Self {
        let lapse = Lapse::new(args);
        let mut scene = JarScene::new(args.seed, &lapse.obs);
        scene.set_name(args.name.clone());
        Self {
            lapse,
            scene,
            view: JarView::new(),
        }
    }

    fn tick(&mut self, dt: f64) {
        if self.lapse.tick(dt) {
            // a stir with the spoon when it is fed
            self.scene.poke(0.8);
        }
        self.scene.update(&self.lapse.obs, dt as f32);
    }

    fn env(&self) -> SceneEnv {
        SceneEnv {
            hour: self.lapse.hour_of_day() as f32,
            glow: true,
        }
    }

    fn render(&mut self, buf: &mut Buffer, area: Rect, caps: &Caps, paused: bool) {
        let env = self.env();
        self.view.render(&self.scene, &env, caps, area, buf);
        overlay(
            buf,
            area,
            self.view.canvas(),
            caps.color,
            &self.lapse,
            paused,
        );
    }
}

// ---------------------------------------------------------------- overlay

fn pretty_note(n: Note) -> &'static str {
    match n {
        Note::Floury => "floury",
        Note::Funky => "funky",
        Note::GymSock => "gym sock",
        Note::Fruity => "fruity",
        Note::GreenApple => "green apple",
        Note::Yoghurty => "yoghurty",
        Note::Beery => "beery",
        Note::Tangy => "tangy",
        Note::Vinegar => "vinegar",
        Note::Acetone => "acetone",
        Note::Cheesy => "cheesy",
        Note::Rotten => "rotten",
    }
}

/// Text drawn over the scene on a darkened copy of what is behind it, so it
/// reads as a frosted panel rather than a box.
struct Pen<'a> {
    buf: &'a mut Buffer,
    area: Rect,
    canvas: &'a PixelCanvas,
    tier: ColorTier,
}

impl Pen<'_> {
    fn text(&mut self, x: i32, y: i32, s: &str, fg: Lin, dim: f32) {
        for (i, ch) in s.chars().enumerate() {
            self.cell(x + i as i32, y, ch, fg, dim);
        }
    }

    fn cell(&mut self, x: i32, y: i32, ch: char, fg: Lin, dim: f32) {
        if x < 0 || y < 0 || x >= self.area.width as i32 || y >= self.area.height as i32 {
            return;
        }
        let (px, py) = (x as usize, y as usize * 2);
        if px >= self.canvas.width() || py + 1 >= self.canvas.height() {
            return;
        }
        let behind = self
            .canvas
            .get(px, py)
            .lerp(self.canvas.get(px, py + 1), 0.5);
        let bg = behind * dim + Lin::new(0.004, 0.005, 0.006);
        let cell = &mut self.buf[(self.area.x + x as u16, self.area.y + y as u16)];
        cell.set_char(ch);
        if self.tier == ColorTier::Mono {
            cell.set_fg(Color::Reset);
            cell.set_bg(Color::Reset);
            cell.modifier = Modifier::empty();
        } else {
            cell.set_fg(quantize(fg, self.tier, px, py));
            cell.set_bg(quantize(bg, self.tier, px, py));
            cell.modifier = Modifier::empty();
        }
    }
}

fn overlay(
    buf: &mut Buffer,
    area: Rect,
    canvas: &PixelCanvas,
    tier: ColorTier,
    l: &Lapse,
    paused: bool,
) {
    if area.width < 30 || area.height < 10 {
        return;
    }
    let mut pen = Pen {
        buf,
        area,
        canvas,
        tier,
    };
    let ink = Lin::hex(0xf2ead8);
    let soft = Lin::hex(0xb9b2a2);
    let warm = Lin::hex(0xf0b45a);
    let green = Lin::hex(0x9fd58a);
    let o = &l.obs;

    // top left: when, what, how high, how it smells
    let day = (l.sim_h / 24.0).floor() as i64;
    let hod = l.hour_of_day();
    let when = format!(
        " Day {day}  {:02}:{:02} ",
        hod.floor() as i64,
        ((hod.fract()) * 60.0).floor() as i64
    );
    let phase = format!(" {} ", phase_name(o.phase).replace('-', " "));
    let rise = format!(
        " rise {:.2}x  peak {:.2}x ",
        o.rise,
        l.peak_this_cycle.max(o.rise)
    );
    let notes: Vec<&str> = o.smell.iter().map(|&n| pretty_note(n)).collect();
    let smell = format!(
        " smells {} ",
        if notes.is_empty() {
            "of nothing yet".into()
        } else {
            notes.join(", ")
        }
    );
    let width = [&when, &phase, &rise, &smell]
        .iter()
        .map(|s| s.chars().count())
        .max()
        .unwrap_or(0);
    let pad = |s: &str| format!("{s:<width$}");
    pen.text(1, 1, &pad(&when), ink, 0.3);
    pen.text(1, 2, &pad(&phase), warm, 0.3);
    pen.text(1, 3, &pad(&rise), ink, 0.3);
    pen.text(1, 4, &pad(&smell), soft, 0.3);
    let mut row = 5;
    if let Some(r) = l.ready_at_h {
        pen.text(
            1,
            row,
            &pad(&format!(" ready to bake since day {:.1} ", r / 24.0)),
            green,
            0.3,
        );
        row += 1;
    }
    if paused {
        pen.text(1, row, &pad(" paused "), warm, 0.3);
    }

    // a feed: a banner across the top for a couple of seconds
    if let Some(t) = l.fed_at_real {
        let age = l.real_t - t;
        if age < 3.0 {
            let k = if age < 0.3 {
                1.0
            } else {
                (1.0 - (age - 0.3) / 2.7).max(0.0) as f32
            };
            let msg = format!(
                "  FED  #{}  keep {:.0} g, add {:.0} g flour and {:.0} g water  ",
                l.feeds_done,
                l.schedule.keep_g,
                l.schedule.keep_g * l.schedule.ratio,
                l.schedule.keep_g * l.schedule.ratio
            );
            let x = area.width as i32 - msg.chars().count() as i32 - 1;
            let fg = Lin::hex(0x2a1d0e).lerp(ink, 1.0 - k);
            for (i, ch) in msg.chars().enumerate() {
                let (cx, cy) = (x + i as i32, 1);
                // a warm band that fades out
                if cx >= 0 && (cx as usize) < canvas.width() {
                    pen.cell(cx, cy, ch, if k > 0.5 { fg } else { ink }, 0.3 + 0.0 * k);
                    let c = &mut pen.buf[(area.x + cx as u16, area.y + cy as u16)];
                    if tier != ColorTier::Mono {
                        let behind = canvas
                            .get(cx as usize, 2)
                            .lerp(canvas.get(cx as usize, 3), 0.5)
                            * 0.3;
                        c.set_bg(quantize(behind.lerp(warm, k), tier, cx as usize, 2));
                    } else if k > 0.5 {
                        c.modifier = Modifier::REVERSED;
                    }
                }
            }
        }
    }

    // bottom: a timeline of the days with feeds marked
    let y = area.height as i32 - 2;
    let x0 = 2i32;
    let x1 = area.width as i32 - 3;
    let span = (x1 - x0).max(1) as f64;
    let to_x = |h: f64| x0 + ((h / l.end_h) * span).round() as i32;
    for x in x0..=x1 {
        pen.cell(x, y, '\u{2501}', Lin::hex(0x6e6a60), 0.35);
        pen.cell(x, y + 1, ' ', ink, 0.35);
    }
    let now_x = to_x(l.sim_h);
    for x in x0..now_x.min(x1 + 1) {
        pen.cell(x, y, '\u{2501}', Lin::hex(0xcdbf9c), 0.35);
    }
    for d in 0..=(l.end_h / 24.0).floor() as i64 {
        let x = to_x(d as f64 * 24.0);
        pen.cell(x, y, '\u{2502}', soft, 0.35);
        let label = format!("{d}");
        if x + 1 < x1 {
            pen.text(x + 1, y + 1, &label, soft, 0.35);
        }
    }
    for &h in &l.feeds {
        let x = to_x(h);
        let past = h <= l.sim_h;
        pen.cell(
            x,
            y,
            '\u{25b2}',
            if past { warm } else { Lin::hex(0x7a6a50) },
            0.35,
        );
    }
    if let Some(r) = l.ready_at_h {
        pen.cell(to_x(r), y + 1, '*', green, 0.35);
    }
    pen.cell(now_x, y, '\u{25cf}', ink, 0.35);
    if l.finished() {
        let msg = match l.ready_at_h {
            Some(r) => format!(
                "  day {:.0} done: ready to bake from day {:.1}  ",
                l.end_h / 24.0,
                r / 24.0
            ),
            None => format!(
                "  day {:.0} done: not ready yet, keep feeding  ",
                l.end_h / 24.0
            ),
        };
        let x = (area.width as i32 - msg.chars().count() as i32) / 2;
        pen.text(x, area.height as i32 - 4, &msg, ink, 0.25);
    }
}

// ---------------------------------------------------------------- offscreen

fn dump(args: &Args, path: &str) -> io::Result<()> {
    let mut show = Show::new(args);
    let area = Rect::new(0, 0, args.size.0, args.size.1);
    let caps = Caps::default().with_color(args.tier);
    let spacing = match args.every_hours {
        Some(h) => h / 24.0 * args.speed,
        None => 1.0 / args.fps,
    };
    let mut images = Vec::new();
    let mut t = 0.0;
    let times: Vec<f64> = if args.at_days.is_empty() {
        (0..args.frames.max(1))
            .map(|f| args.time + spacing * f as f64)
            .collect()
    } else {
        args.at_days.iter().map(|d| d * args.speed).collect()
    };
    let n = times.len();
    for (f, &target) in times.iter().enumerate() {
        while t + DUMP_DT * 0.5 < target {
            show.tick(DUMP_DT);
            t += DUMP_DT;
        }
        let mut buf = Buffer::empty(area);
        show.render(&mut buf, area, &caps, false);
        let img = common::image_of(&buf, args.crop, args.scale);
        let l = &show.lapse;
        let label = format!(
            "day {:.2}, {}, rise {:.2}",
            l.sim_h / 24.0,
            phase_name(l.obs.phase),
            l.obs.rise
        );
        if args.strip {
            println!("frame {f}: {label}");
            images.push(img);
        } else {
            let out = if n > 1 {
                let (stem, ext) = path.rsplit_once('.').unwrap_or((path, "png"));
                format!("{stem}_{f:03}.{ext}")
            } else {
                path.to_string()
            };
            common::write_png(&out, &img)?;
            println!("{out}: {label}");
            if std::env::var("WEEK_DEBUG").is_ok() {
                println!("{:?}", l.obs);
            }
        }
    }
    if !images.is_empty() {
        common::write_png(path, &common::strip(&images, args.scale as usize))?;
        println!("{path}");
    }
    Ok(())
}

// ---------------------------------------------------------------- terminal

fn run_tui(args: &Args) -> io::Result<()> {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(io::stdout(), EndSynchronizedUpdate, cursor::Show);
        prev(info);
    }));
    let mut terminal = ratatui::init();
    execute!(io::stdout(), cursor::Hide)?;
    let res = tui_loop(&mut terminal, args);
    ratatui::restore();
    execute!(io::stdout(), cursor::Show)?;
    res
}

fn tui_loop(terminal: &mut ratatui::DefaultTerminal, args: &Args) -> io::Result<()> {
    let mut show = Show::new(args);
    let mut caps = Caps::default().with_color(args.tier);
    let mut paused = false;
    let frame = Duration::from_secs_f64(1.0 / 30.0);
    let mut last = Instant::now();
    loop {
        let now = Instant::now();
        let dt = (now - last).as_secs_f64().min(0.25);
        last = now;
        if paused {
            // keep the jar alive while the clock is stopped
            show.scene.update(&show.lapse.obs, dt as f32);
        } else {
            show.tick(dt);
        }

        queue!(terminal.backend_mut(), BeginSynchronizedUpdate)?;
        terminal.draw(|f| {
            let area = f.area();
            show.render(f.buffer_mut(), area, &caps, paused)
        })?;
        execute!(terminal.backend_mut(), EndSynchronizedUpdate)?;
        terminal.backend_mut().flush()?;

        let deadline = now + frame;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if !event::poll(left)? {
                break;
            }
            match event::read()? {
                Event::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Char(' ') => paused = !paused,
                    KeyCode::Char('+') | KeyCode::Char('=') => {
                        show.lapse.speed = (show.lapse.speed / 1.5).max(1.0)
                    }
                    KeyCode::Char('-') => show.lapse.speed = (show.lapse.speed * 1.5).min(600.0),
                    KeyCode::Char('c') => caps.color = caps.color.next(),
                    _ => {}
                },
                Event::Resize(_, _) => {
                    terminal.autoresize()?;
                    terminal.clear()?;
                }
                _ => {}
            }
        }
    }
}
