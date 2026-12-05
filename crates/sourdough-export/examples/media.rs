//! The README media, generated from the real renderer and simulation so it
//! can be regenerated whenever the art changes.
//!
//! cargo run --release -p sourdough-export --example media [-- NAME ...] [--out DIR]
//!
//! Names: hero week bake cards states crumbs (default: all). Files go to
//! docs/media/ at the repository root unless --out says otherwise.

use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use sourdough_export::card::card_image;
use sourdough_export::gifenc::{self, GifFrame, GifOptions};
use sourdough_export::raster::{Image, Rgb8, hex, scene_image, terminal_frame};
use sourdough_export::{CardOptions, font};
use sourdough_render::bake::{BakeShot, BakeView};
use sourdough_render::jar::STEP;
use sourdough_render::loaf_presets::{self, LOAF_PRESETS, LoafPreset};
use sourdough_render::presets::{phase_name, preset};
use sourdough_render::quantize::quantize;
use sourdough_render::{Caps, ColorTier, JarScene, JarView, Lin, PixelCanvas, SceneEnv};
use sourdough_sim::scenario::{Schedule, at_hours};
use sourdough_sim::{
    Env, FlourMix, NewStarter, Note, Observation, Outcome, Phase, Starter, advance, apply, observe,
};

const NAMES: [&str; 6] = ["hero", "week", "bake", "cards", "states", "crumbs"];
/// Backdrop for the image grids.
const SHEET_BG: Rgb8 = hex(0x0e0d0c);
const LABEL: Rgb8 = hex(0xe4d9c6);

fn main() {
    let mut want: Vec<String> = Vec::new();
    let mut out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/media");
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--out" => match args.next() {
                Some(d) => out = PathBuf::from(d),
                None => fail("--out needs a directory"),
            },
            "-h" | "--help" => {
                println!(
                    "{}",
                    include_str!("media.rs")
                        .lines()
                        .take(7)
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                return;
            }
            n if NAMES.contains(&n) => want.push(n.to_string()),
            other => fail(&format!("unknown argument {other}")),
        }
    }
    if want.is_empty() {
        want = NAMES.iter().map(|s| s.to_string()).collect();
    }
    if let Err(e) = std::fs::create_dir_all(&out) {
        fail(&format!("{}: {e}", out.display()));
    }
    for name in want {
        let res = match name.as_str() {
            "hero" => hero(&out),
            "week" => week(&out),
            "bake" => bake(&out),
            "cards" => cards(&out),
            "states" => states(&out),
            "crumbs" => crumbs(&out),
            _ => unreachable!(),
        };
        if let Err(e) = res {
            fail(&format!("{name}: {e}"));
        }
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(1);
}

fn save(dir: &Path, name: &str, bytes: &[u8], what: &str) -> io::Result<()> {
    let p = dir.join(name);
    std::fs::write(&p, bytes)?;
    println!("{:<12} {:>9} bytes  {what}", name, bytes.len());
    Ok(())
}

fn save_png(dir: &Path, name: &str, img: &Image) -> io::Result<()> {
    let bytes = img.to_png().map_err(io::Error::other)?;
    save(dir, name, &bytes, &format!("{}x{}", img.w, img.h))
}

fn save_gif(dir: &Path, name: &str, frames: &[GifFrame], opts: &GifOptions) -> io::Result<()> {
    let bytes = gifenc::encode(frames, opts).map_err(io::Error::other)?;
    let secs: u32 = frames.iter().map(|f| f.delay_cs as u32).sum();
    let (w, h) = (frames[0].image.w, frames[0].image.h);
    save(
        dir,
        name,
        &bytes,
        &format!(
            "{w}x{h}, {} frames, {:.1} s",
            frames.len(),
            secs as f32 / 100.0
        ),
    )
}

/// Frame colours, so every GIF keeps its border exact.
fn frame_colours() -> Vec<Rgb8> {
    vec![hex(0x0e0e10), hex(0x2c2b2e)]
}

/// Render a jar scene as a terminal of `cols` x `rows` would show it.
fn jar_image(
    view: &mut JarView,
    scene: &JarScene,
    env: &SceneEnv,
    cols: u16,
    rows: u16,
    scale: usize,
) -> Image {
    let area = Rect::new(0, 0, cols, rows);
    let mut buf = Buffer::empty(area);
    view.render(scene, env, &Caps::default(), area, &mut buf);
    scene_image(view.canvas(), &buf, scale)
}

fn bake_image(view: &mut BakeView, shot: &BakeShot, cols: u16, rows: u16, scale: usize) -> Image {
    let c = view.paint(
        shot,
        &SceneEnv::default(),
        ColorTier::TrueColor,
        cols as usize,
        rows as usize * 2,
    );
    canvas_image(c, scale)
}

fn canvas_image(c: &PixelCanvas, scale: usize) -> Image {
    let mut img = Image::new(c.width() * scale, c.height() * scale, [0, 0, 0]);
    img.canvas(c, 0, 0, scale);
    img
}

// ---------------------------------------------------------------- hero

/// The jar at peak, bubbling and popping, as a seamless loop: the last
/// second of a longer take dissolves into the first.
fn hero(dir: &Path) -> io::Result<()> {
    const COLS: u16 = 110;
    const ROWS: u16 = 32;
    const SCALE: usize = 7;
    const FPS: usize = 20;
    const LOOP: usize = FPS * 6;
    const FADE: usize = FPS;
    let obs = preset(Phase::Peak);
    let mut scene = JarScene::new(7, &obs);
    scene.set_name("Doughbert");
    // let it settle into a steady bubbling state
    for _ in 0..(4.0 / STEP) as usize {
        scene.update(&obs, STEP);
    }
    let env = SceneEnv::default();
    let mut view = JarView::new();
    let steps = (1.0 / FPS as f32 / STEP).round() as usize;
    let mut take = Vec::with_capacity(LOOP + FADE);
    for _ in 0..LOOP + FADE {
        take.push(jar_image(&mut view, &scene, &env, COLS, ROWS, SCALE));
        for _ in 0..steps {
            scene.update(&obs, STEP);
        }
    }
    let frames: Vec<GifFrame> = (0..LOOP)
        .map(|i| {
            let img = if i < FADE {
                let t = i as f32 / FADE as f32;
                take[LOOP + i].mix(&take[i], t * t * (3.0 - 2.0 * t))
            } else {
                take[i].clone()
            };
            GifFrame {
                image: terminal_frame(&img, 14),
                delay_cs: (100 / FPS) as u16,
            }
        })
        .collect();
    save_gif(
        dir,
        "hero.gif",
        &frames,
        &GifOptions {
            pinned: frame_colours(),
            ..GifOptions::default()
        },
    )
}

// ---------------------------------------------------------------- week

/// The week example's time-lapse: the real simulation on a virtual clock,
/// fed twice a day on the standard schedule.
struct Lapse {
    env: Env,
    schedule: Schedule,
    born: Timestamp,
    feeds: Vec<f64>,
    next_feed: usize,
    starter: Starter,
    sim_h: f64,
    end_h: f64,
    /// Real seconds per simulated day.
    speed: f64,
    real_t: f64,
    obs: Observation,
    fed_at_real: Option<f64>,
    feeds_done: usize,
    ready_at_h: Option<f64>,
    peak_this_cycle: f32,
}

const MIXED_AT_HOUR: f64 = 8.0;

impl Lapse {
    fn new(seed: u64, days: f64, speed: f64) -> Self {
        let born: Timestamp = "2026-01-05T08:00:00Z".parse().expect("valid timestamp");
        let env = Env::fixed(21.0);
        let flour = FlourMix::WHOLEMEAL;
        let schedule = Schedule::standard(flour);
        let end_h = days * 24.0;
        let starter = Starter::new(born, &NewStarter::king_arthur(seed, flour));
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
            speed,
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

/// Text over the scene on a darkened copy of what is behind it.
struct Pen<'a> {
    buf: &'a mut Buffer,
    area: Rect,
    canvas: &'a PixelCanvas,
}

impl Pen<'_> {
    fn text(&mut self, x: i32, y: i32, s: &str, fg: Lin, dim: f32) {
        for (i, ch) in s.chars().enumerate() {
            self.cell(x + i as i32, y, ch, fg, None, dim);
        }
    }

    fn cell(&mut self, x: i32, y: i32, ch: char, fg: Lin, bg: Option<Lin>, dim: f32) {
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
        let bg = bg.unwrap_or(behind * dim + Lin::new(0.004, 0.005, 0.006));
        let cell = &mut self.buf[(self.area.x + x as u16, self.area.y + y as u16)];
        cell.set_char(ch);
        cell.set_fg(flat(fg));
        cell.set_bg(flat(bg));
    }
}

/// Exact colour, no dither: overlay panels should be flat.
fn flat(c: Lin) -> Color {
    match quantize(c, ColorTier::TrueColor, 0, 0) {
        Color::Rgb(..) => {
            let [r, g, b] = c.tonemap().to_srgb8();
            Color::Rgb(r, g, b)
        }
        other => other,
    }
}

fn week_overlay(buf: &mut Buffer, area: Rect, canvas: &PixelCanvas, l: &Lapse) {
    let mut pen = Pen { buf, area, canvas };
    let ink = Lin::hex(0xf2ead8);
    let soft = Lin::hex(0xb9b2a2);
    let warm = Lin::hex(0xf0b45a);
    let green = Lin::hex(0x9fd58a);
    let o = &l.obs;

    let day = (l.sim_h / 24.0).floor() as i64;
    let hod = l.hour_of_day();
    let when = format!(
        " Day {day}  {:02}:{:02} ",
        hod.floor() as i64,
        (hod.fract() * 60.0).floor() as i64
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
    let width = 30.max(
        [&when, &phase, &rise, &smell]
            .iter()
            .map(|s| s.chars().count())
            .max()
            .unwrap_or(0),
    );
    let pad = |s: &str| format!("{s:<width$}");
    pen.text(1, 1, &pad(&when), ink, 0.3);
    pen.text(1, 2, &pad(&phase), warm, 0.3);
    pen.text(1, 3, &pad(&rise), ink, 0.3);
    pen.text(1, 4, &pad(&smell), soft, 0.3);
    if let Some(r) = l.ready_at_h {
        pen.text(
            1,
            5,
            &pad(&format!(" ready to bake since day {:.1} ", r / 24.0)),
            green,
            0.3,
        );
    }

    // a feed: a short warm banner at the top right
    if let Some(t) = l.fed_at_real {
        let age = l.real_t - t;
        if age < 0.35 {
            let msg = format!(
                "  FED #{}  keep {:.0} g, add {:.0} g flour, {:.0} g water  ",
                l.feeds_done,
                l.schedule.keep_g,
                l.schedule.keep_g * l.schedule.ratio,
                l.schedule.keep_g * l.schedule.ratio
            );
            let x = area.width as i32 - msg.chars().count() as i32 - 1;
            for (i, ch) in msg.chars().enumerate() {
                pen.cell(x + i as i32, 1, ch, Lin::hex(0x2a1d0e), Some(warm), 0.3);
            }
        }
    }

    // bottom: the days with feeds marked
    let y = area.height as i32 - 2;
    let (x0, x1) = (2i32, area.width as i32 - 3);
    let span = (x1 - x0).max(1) as f64;
    let to_x = |h: f64| x0 + ((h / l.end_h) * span).round() as i32;
    for x in x0..=x1 {
        pen.cell(x, y, '\u{2501}', Lin::hex(0x6e6a60), None, 0.35);
        pen.cell(x, y + 1, ' ', ink, None, 0.35);
    }
    let now_x = to_x(l.sim_h);
    for x in x0..now_x.min(x1 + 1) {
        pen.cell(x, y, '\u{2501}', Lin::hex(0xcdbf9c), None, 0.35);
    }
    for d in 0..=(l.end_h / 24.0).floor() as i64 {
        let x = to_x(d as f64 * 24.0);
        pen.cell(x, y, '\u{2502}', soft, None, 0.35);
        if x + 1 < x1 {
            pen.text(x + 1, y + 1, &format!("{d}"), soft, 0.35);
        }
    }
    for &h in &l.feeds {
        let past = h <= l.sim_h;
        let c = if past { warm } else { Lin::hex(0x7a6a50) };
        pen.cell(to_x(h), y, '\u{25b2}', c, None, 0.35);
    }
    pen.cell(now_x, y, '\u{25cf}', ink, None, 0.35);
    if l.finished() {
        let msg = match l.ready_at_h {
            Some(r) => format!(
                "  day {:.0}: ready to bake since day {:.1}  ",
                l.end_h / 24.0,
                r / 24.0
            ),
            None => format!("  day {:.0}: not ready yet, keep feeding  ", l.end_h / 24.0),
        };
        let x = (area.width as i32 - msg.chars().count() as i32) / 2;
        pen.text(x, area.height as i32 - 4, &msg, ink, 0.25);
    }
}

/// A new starter's first week, driven by the simulation: the false rise on
/// day one or two, the quiet days, then real rises after each feed.
fn week(dir: &Path) -> io::Result<()> {
    const COLS: u16 = 100;
    const ROWS: u16 = 30;
    const SCALE: usize = 6;
    const DAYS: f64 = 8.0;
    const SECS_PER_DAY: f64 = 2.4;
    const FPS: f64 = 10.0;
    const SCENE_SPEED: f32 = 3.0;
    let mut lapse = Lapse::new(1, DAYS, SECS_PER_DAY);
    let mut scene = JarScene::new(1, &lapse.obs);
    scene.set_name("Doughbert");
    let mut view = JarView::new();
    let area = Rect::new(0, 0, COLS, ROWS);
    let dt = 1.0 / 30.0;
    let per_frame = (30.0 / FPS).round() as usize;
    let mut frames = Vec::new();
    let total = (DAYS * SECS_PER_DAY * FPS).round() as usize;
    for f in 0..=total {
        let env = SceneEnv {
            hour: lapse.hour_of_day() as f32,
            glow: true,
        };
        let mut buf = Buffer::empty(area);
        view.render(&scene, &env, &Caps::default(), area, &mut buf);
        week_overlay(&mut buf, area, view.canvas(), &lapse);
        let img = scene_image(view.canvas(), &buf, SCALE);
        if std::env::var_os("MEDIA_DEBUG").is_some() {
            println!(
                "{f:3} day {:.2} {:?} rise {:.2}",
                lapse.sim_h / 24.0,
                lapse.obs.phase,
                lapse.obs.rise
            );
        }
        let delay = if f == 0 {
            120
        } else if f == total {
            400
        } else {
            (100.0 / FPS) as u16
        };
        frames.push(GifFrame {
            image: terminal_frame(&img, 14),
            delay_cs: delay,
        });
        for _ in 0..per_frame {
            if lapse.tick(dt) {
                scene.poke(0.8);
            }
            // scene time runs faster than playback so the jar keeps up with
            // a day every couple of seconds (its easing is tuned for real time)
            scene.update(&lapse.obs, dt as f32 * SCENE_SPEED);
        }
    }
    let mut pinned = frame_colours();
    for c in [
        0xf2ead8, 0xb9b2a2, 0xf0b45a, 0x9fd58a, 0x2a1d0e, 0x6e6a60, 0xcdbf9c,
    ] {
        pinned.push(hex(c));
    }
    save_gif(
        dir,
        "week.gif",
        &frames,
        &GifOptions {
            pinned,
            ..GifOptions::default()
        },
    )
}

// ---------------------------------------------------------------- bake

/// The oven: lid on, the lid lifts, the loaf springs and browns; then the
/// knife, the halves parting, and the crumb.
fn bake(dir: &Path) -> io::Result<()> {
    const COLS: u16 = 110;
    const ROWS: u16 = 32;
    const SCALE: usize = 7;
    const FPS: f32 = 12.5;
    let loaf = loaf_presets::loaf(LoafPreset::Great);
    let mut view = BakeView::new();
    let delay = (100.0 / FPS) as u16;
    let mut frames: Vec<GifFrame> = Vec::new();
    let mut push = |img: &Image, d: u16| {
        frames.push(GifFrame {
            image: terminal_frame(img, 14),
            delay_cs: d,
        })
    };

    let oven_secs = 7.0;
    let n = (oven_secs * FPS) as usize;
    let mut last = Image::new(1, 1, [0, 0, 0]);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let dough = loaf_presets::oven_at(&loaf, t);
        let shot = BakeShot::Oven {
            dough: &dough,
            loaf: Some(&loaf),
            seed: loaf.seed,
            time: i as f32 / FPS,
        };
        last = bake_image(&mut view, &shot, COLS, ROWS, SCALE);
        push(&last, if i == n { 60 } else { delay });
    }
    let first_slice = bake_image(&mut view, &BakeShot::Slice(&loaf, 0.0), COLS, ROWS, SCALE);
    for i in 1..6 {
        let t = i as f32 / 6.0;
        push(&last.mix(&first_slice, t), 6);
    }
    push(&first_slice, 60);
    let n = (3.6 * FPS) as usize;
    for i in 1..=n {
        let t = i as f32 / n as f32;
        last = bake_image(&mut view, &BakeShot::Slice(&loaf, t), COLS, ROWS, SCALE);
        push(&last, delay);
    }
    let crumb = bake_image(&mut view, &BakeShot::Crumb(&loaf), COLS, ROWS, SCALE);
    for i in 1..6 {
        let t = i as f32 / 6.0;
        push(&last.mix(&crumb, t), 6);
    }
    push(&crumb, 350);
    save_gif(
        dir,
        "bake.gif",
        &frames,
        &GifOptions {
            pinned: frame_colours(),
            ..GifOptions::default()
        },
    )
}

// ---------------------------------------------------------------- stills

/// Tiles in a grid with a label under each.
fn sheet(tiles: &[(Image, String)], cols: usize, gap: usize, label_px: usize) -> Image {
    let (tw, th) = (tiles[0].0.w, tiles[0].0.h);
    let label_h = if label_px > 0 {
        font::CELL_H * label_px + gap / 2
    } else {
        0
    };
    let rows = tiles.len().div_ceil(cols);
    let w = cols * tw + (cols + 1) * gap;
    let h = rows * (th + label_h) + (rows + 1) * gap;
    let mut img = Image::new(w, h, SHEET_BG);
    for (i, (t, label)) in tiles.iter().enumerate() {
        let (c, r) = (i % cols, i / cols);
        // centre a short last row
        let in_row = if r == rows - 1 {
            tiles.len() - r * cols
        } else {
            cols
        };
        let offset = (cols - in_row) * (tw + gap) / 2;
        let x = offset + gap + c * (tw + gap);
        let y = gap + r * (th + label_h + gap);
        img.blit(t, x, y);
        if label_px > 0 {
            let lw = Image::text_width(label, label_px);
            img.text(
                x + (tw.saturating_sub(lw)) / 2,
                y + th + gap / 3,
                label_px,
                label,
                LABEL,
            );
        }
    }
    img
}

/// A grid of loaf cards from different care histories.
fn cards(dir: &Path) -> io::Result<()> {
    let picks: [(LoafPreset, &str, u32, u32, &str); 6] = [
        (LoafPreset::Great, "Clint Yeastwood", 12, 94, "sam"),
        (LoafPreset::FoolsCrumb, "Doughbert", 3, 21, "priya"),
        (LoafPreset::Collapsed, "Bread Pitt", 7, 40, "agent:hopper"),
        (LoafPreset::Dense, "Yeastie Boy", 1, 9, "jo"),
        (
            LoafPreset::Blistered,
            "Mother Dough",
            31,
            210,
            "sam+agent:hopper",
        ),
        (LoafPreset::Rye, "Rye Gosling", 5, 63, "lena"),
    ];
    let tiles: Vec<(Image, String)> = picks
        .iter()
        .map(|&(p, name, n, age, keeper)| {
            let mut l = loaf_presets::loaf(p);
            l.starter.name = name.into();
            l.starter.age_days = age;
            l.starter.keeper = keeper.into();
            let opts = CardOptions {
                loaf_number: Some(n),
                ..CardOptions::default()
            };
            (card_image(&l, &opts), String::new())
        })
        .collect();
    // cards differ in height when a note wraps; pad them to the tallest
    let h = tiles.iter().map(|t| t.0.h).max().unwrap_or(0);
    let tiles: Vec<(Image, String)> = tiles
        .into_iter()
        .map(|(t, s)| {
            let mut img = Image::new(t.w, h, SHEET_BG);
            img.blit(&t, 0, 0);
            (img, s)
        })
        .collect();
    save_png(dir, "cards.png", &sheet(&tiles, 3, 32, 0))
}

/// The jar in eight states, side by side.
fn states(dir: &Path) -> io::Result<()> {
    const COLS: u16 = 56;
    const ROWS: u16 = 30;
    const SCALE: usize = 6;
    let fed = {
        let mut o = preset(Phase::Rising);
        o.rise = 1.0;
        o.high_water = 1.0;
        o.fill = o.feed_level;
        o.dome = 0.0;
        o.activity = 0.12;
        o.bubble_size = 0.2;
        o
    };
    let list: Vec<(&str, Observation)> = vec![
        ("fed", fed),
        ("rising", preset(Phase::Rising)),
        ("peak", preset(Phase::Peak)),
        ("fallen", preset(Phase::Falling)),
        ("hooch", preset(Phase::Hooch)),
        ("sluggish", preset(Phase::Sluggish)),
        ("spoiling", preset(Phase::Spoiling)),
        ("fridge", preset(Phase::Chilled)),
    ];
    let mut tiles = Vec::new();
    for (i, (label, obs)) in list.into_iter().enumerate() {
        let mut scene = JarScene::new(11 + i as u64, &obs);
        scene.set_name("Doughbert");
        for _ in 0..(3.0 / STEP) as usize {
            scene.update(&obs, STEP);
        }
        let mut view = JarView::new();
        let img = jar_image(&mut view, &scene, &SceneEnv::default(), COLS, ROWS, SCALE);
        tiles.push((img, label.to_string()));
    }
    save_png(dir, "states.png", &sheet(&tiles, 4, 24, 2))
}

/// The crumb of every preset loaf.
fn crumbs(dir: &Path) -> io::Result<()> {
    const COLS: u16 = 64;
    const ROWS: u16 = 26;
    const SCALE: usize = 5;
    let mut view = BakeView::new();
    let tiles: Vec<(Image, String)> = LOAF_PRESETS
        .iter()
        .map(|&p| {
            let l = loaf_presets::loaf(p);
            let img = bake_image(&mut view, &BakeShot::Crumb(&l), COLS, ROWS, SCALE);
            let label = match p {
                LoafPreset::FoolsCrumb => "fool's crumb".to_string(),
                p => p.name().replace('-', " "),
            };
            (img, label)
        })
        .collect();
    save_png(dir, "crumbs.png", &sheet(&tiles, 5, 24, 2))
}
