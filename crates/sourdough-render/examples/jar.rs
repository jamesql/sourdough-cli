//! See the jar.
//!
//! Interactive:   cargo run -p sourdough-render --example jar
//! One PNG:       cargo run -p sourdough-render --example jar -- --dump out.png --preset peak --size 100x30 --time 3.5
//! A sequence:    ... --dump out.png --frames 24 --fps 12      (writes out_000.png ...)
//! Contact sheet: ... --sheet sheet.png --size 80x26           (every preset in one image)
//!
//! Options: --tier truecolor|256|16|mono  --seed N  --name NAME  --hour H  --scale PX  --no-glow
//!
//! Keys: left/right (or n/b) change preset, 1-9 0 - = jump to preset, r/R rise, a/A activity,
//! d/D dome, h/H hooch depth, k/K hooch darkness, s/S spoilage, c colour tier, p poke,
//! t/T hour of day, g glow, m reduced motion, f 30/60 fps, q or Esc quit.

use std::io::{self, Write};
use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};
use ratatui::crossterm::{cursor, execute, queue};
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use sourdough_render::presets::{PRESET_PHASES, parse_phase, phase_name, preset};
use sourdough_render::{Caps, ColorTier, JarScene, JarView, Motion, SceneEnv};
use sourdough_sim::{Observation, Phase};

mod common;
use common::{Image, buffer_image, crop_buffer, write_png};

struct Args {
    dump: Option<String>,
    sheet: Option<String>,
    preset: Phase,
    size: (u16, u16),
    time: f32,
    frames: u32,
    fps: f32,
    tier: ColorTier,
    seed: u64,
    name: String,
    hour: f32,
    scale: u32,
    glow: bool,
    crop: Option<(u16, u16, u16, u16)>,
    strip: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        dump: None,
        sheet: None,
        preset: Phase::Peak,
        size: (100, 30),
        time: 3.0,
        frames: 1,
        fps: 12.0,
        tier: ColorTier::TrueColor,
        seed: 7,
        name: "Doughbert".into(),
        hour: 10.5,
        scale: 6,
        glow: true,
        crop: None,
        strip: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut val = || it.next().ok_or_else(|| format!("{k} needs a value"));
        match k.as_str() {
            "--dump" => a.dump = Some(val()?),
            "--sheet" => a.sheet = Some(val()?),
            "--preset" => {
                let v = val()?;
                a.preset = parse_phase(&v).ok_or_else(|| format!("unknown preset {v}"))?;
            }
            "--size" => {
                let v = val()?;
                let (w, h) = v.split_once('x').ok_or("size is WxH")?;
                a.size = (
                    w.parse().map_err(|_| "bad width")?,
                    h.parse().map_err(|_| "bad height")?,
                );
            }
            "--time" => a.time = val()?.parse().map_err(|_| "bad time")?,
            "--frames" => a.frames = val()?.parse().map_err(|_| "bad frames")?,
            "--fps" => a.fps = val()?.parse().map_err(|_| "bad fps")?,
            "--tier" => {
                let v = val()?;
                a.tier = ColorTier::parse(&v).ok_or_else(|| format!("unknown tier {v}"))?;
            }
            "--seed" => a.seed = val()?.parse().map_err(|_| "bad seed")?,
            "--name" => a.name = val()?,
            "--hour" => a.hour = val()?.parse().map_err(|_| "bad hour")?,
            "--scale" => a.scale = val()?.parse().map_err(|_| "bad scale")?,
            "--no-glow" => a.glow = false,
            "--strip" => a.strip = true,
            "--crop" => {
                let v = val()?;
                let n: Vec<u16> = v.split(',').filter_map(|t| t.parse().ok()).collect();
                if n.len() != 4 {
                    return Err("crop is x,y,w,h in cells".into());
                }
                a.crop = Some((n[0], n[1], n[2], n[3]));
            }
            "-h" | "--help" => {
                println!(
                    "{}",
                    include_str!("jar.rs")
                        .lines()
                        .take(14)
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
    let res = if let Some(path) = args.sheet.clone() {
        dump_sheet(&args, &path)
    } else if let Some(path) = args.dump.clone() {
        dump(&args, &path)
    } else {
        run_tui(&args)
    };
    if let Err(e) = res {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------- offscreen

/// Render one frame of `scene` into a buffer of the given size.
fn render_buffer(
    scene: &JarScene,
    view: &mut JarView,
    args: &Args,
    size: (u16, u16),
) -> (Buffer, Duration) {
    let area = Rect::new(0, 0, size.0, size.1);
    let mut buf = Buffer::empty(area);
    let env = SceneEnv {
        hour: args.hour,
        glow: args.glow,
    };
    let caps = Caps::default().with_color(args.tier);
    let t0 = Instant::now();
    view.render(scene, &env, &caps, area, &mut buf);
    (buf, t0.elapsed())
}

fn new_scene(args: &Args, phase: Phase) -> (JarScene, Observation) {
    let obs = preset(phase);
    let mut scene = JarScene::new(args.seed, &obs);
    scene.set_name(args.name.clone());
    (scene, obs)
}

fn advance(scene: &mut JarScene, obs: &Observation, seconds: f32) {
    let steps = (seconds * 60.0).round() as u32;
    for _ in 0..steps {
        scene.update(obs, 1.0 / 60.0);
    }
}

fn dump(args: &Args, path: &str) -> io::Result<()> {
    let (mut scene, obs) = new_scene(args, args.preset);
    let mut view = JarView::new();
    advance(&mut scene, &obs, args.time);
    let frames = args.frames.max(1);
    let mut strip: Vec<Image> = Vec::new();
    for f in 0..frames {
        if f > 0 {
            advance(&mut scene, &obs, 1.0 / args.fps.max(0.1));
        }
        let (buf, took) = render_buffer(&scene, &mut view, args, args.size);
        if args.strip {
            strip.push(match args.crop {
                Some(c) => buffer_image(&crop_buffer(&buf, c), args.scale),
                None => buffer_image(&buf, args.scale),
            });
            continue;
        }
        let out = if frames == 1 {
            path.to_string()
        } else {
            let (stem, ext) = path.rsplit_once('.').unwrap_or((path, "png"));
            format!("{stem}_{f:03}.{ext}")
        };
        let img = match args.crop {
            Some(c) => buffer_image(&crop_buffer(&buf, c), args.scale),
            None => buffer_image(&buf, args.scale),
        };
        write_png(&out, &img)?;
        println!(
            "{out}  ({}x{} cells, render {:.2} ms)",
            args.size.0,
            args.size.1,
            took.as_secs_f64() * 1e3
        );
    }
    if !strip.is_empty() {
        let (tw, th) = (strip[0].w, strip[0].h);
        let gap = args.scale as usize;
        let mut img = Image::new(strip.len() * (tw + gap) + gap, th + 2 * gap, [10, 10, 12]);
        for (i, t) in strip.iter().enumerate() {
            img.blit(t, gap + i * (tw + gap), gap);
        }
        write_png(path, &img)?;
        println!("{path}  ({} frames)", strip.len());
    }
    Ok(())
}

fn dump_sheet(args: &Args, path: &str) -> io::Result<()> {
    let cols = 4usize;
    let rows = PRESET_PHASES.len().div_ceil(cols);
    let mut tiles = Vec::new();
    for &phase in PRESET_PHASES.iter() {
        let (mut scene, obs) = new_scene(args, phase);
        advance(&mut scene, &obs, args.time);
        let mut view = JarView::new();
        let (mut buf, _) = render_buffer(&scene, &mut view, args, args.size);
        buf.set_string(
            1,
            0,
            phase_name(phase).to_uppercase(),
            Style::default().fg(Color::White).bg(Color::Black),
        );
        tiles.push(buffer_image(&buf, args.scale));
    }
    let (tw, th) = (tiles[0].w, tiles[0].h);
    let gap = args.scale as usize * 2;
    let mut sheet = Image::new(
        cols * tw + (cols + 1) * gap,
        rows * th + (rows + 1) * gap,
        [10, 10, 12],
    );
    for (i, t) in tiles.iter().enumerate() {
        let (cx, cy) = (i % cols, i / cols);
        sheet.blit(t, gap + cx * (tw + gap), gap + cy * (th + gap));
    }
    write_png(path, &sheet)?;
    println!("{path}");
    Ok(())
}

// ---------------------------------------------------------------- terminal

fn run_tui(args: &Args) -> io::Result<()> {
    // Our hook runs after ratatui's (which leaves raw mode and the alternate
    // screen): end any open synchronized update and show the cursor.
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
    let mut idx = PRESET_PHASES
        .iter()
        .position(|&p| p == args.preset)
        .unwrap_or(0);
    let mut obs = preset(PRESET_PHASES[idx]);
    let mut scene = JarScene::new(args.seed, &obs);
    scene.set_name(args.name.clone());
    let mut view = JarView::new();
    let mut env = SceneEnv {
        hour: args.hour,
        glow: args.glow,
    };
    let mut caps = Caps::default().with_color(args.tier);
    let mut fps_target = 30.0f32;
    let mut last = Instant::now();
    let mut fps_avg = 0.0f32;
    let mut render_ms = 0.0f32;
    loop {
        let now = Instant::now();
        let dt = (now - last).as_secs_f32();
        last = now;
        if dt > 0.0 {
            fps_avg = if fps_avg == 0.0 {
                1.0 / dt
            } else {
                fps_avg * 0.92 + (1.0 / dt) * 0.08
            };
        }
        scene.update(&obs, dt);

        queue!(terminal.backend_mut(), BeginSynchronizedUpdate)?;
        terminal.draw(|f| {
            let area = f.area();
            let t0 = Instant::now();
            view.render(&scene, &env, &caps, area, f.buffer_mut());
            let ms = t0.elapsed().as_secs_f32() * 1e3;
            render_ms = render_ms * 0.9 + ms * 0.1;
            hud(
                f.buffer_mut(),
                area,
                &obs,
                idx,
                &caps,
                &env,
                fps_avg,
                render_ms,
                fps_target,
            );
        })?;
        execute!(terminal.backend_mut(), EndSynchronizedUpdate)?;
        terminal.backend_mut().flush()?;

        let frame = Duration::from_secs_f32(1.0 / fps_target);
        let deadline = now + frame;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if !event::poll(left)? {
                break;
            }
            match event::read()? {
                Event::Key(k) if k.kind == KeyEventKind::Press => {
                    let o = &mut obs;
                    match k.code {
                        KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                        KeyCode::Right | KeyCode::Char('n') => {
                            idx = (idx + 1) % PRESET_PHASES.len();
                            *o = preset(PRESET_PHASES[idx]);
                        }
                        KeyCode::Left | KeyCode::Char('b') => {
                            idx = (idx + PRESET_PHASES.len() - 1) % PRESET_PHASES.len();
                            *o = preset(PRESET_PHASES[idx]);
                        }
                        KeyCode::Char(ch @ ('1'..='9' | '0' | '-' | '=')) => {
                            let i = match ch {
                                '0' => 9,
                                '-' => 10,
                                '=' => 11,
                                c => c as usize - '1' as usize,
                            };
                            if i < PRESET_PHASES.len() {
                                idx = i;
                                *o = preset(PRESET_PHASES[idx]);
                            }
                        }
                        KeyCode::Char('r') => set_rise(o, o.rise - 0.1),
                        KeyCode::Char('R') => set_rise(o, o.rise + 0.1),
                        KeyCode::Char('a') => o.activity = (o.activity - 0.1).max(0.0),
                        KeyCode::Char('A') => o.activity = (o.activity + 0.1).min(1.0),
                        KeyCode::Char('d') => o.dome = (o.dome - 0.2).max(-1.0),
                        KeyCode::Char('D') => o.dome = (o.dome + 0.2).min(1.0),
                        KeyCode::Char('h') => o.hooch_depth = (o.hooch_depth - 0.01).max(0.0),
                        KeyCode::Char('H') => o.hooch_depth = (o.hooch_depth + 0.01).min(0.15),
                        KeyCode::Char('k') => o.hooch_darkness = (o.hooch_darkness - 0.1).max(0.0),
                        KeyCode::Char('K') => o.hooch_darkness = (o.hooch_darkness + 0.1).min(1.0),
                        KeyCode::Char('s') => o.spoilage = (o.spoilage - 0.1).max(0.0),
                        KeyCode::Char('S') => o.spoilage = (o.spoilage + 0.1).min(1.0),
                        KeyCode::Char('c') => caps.color = caps.color.next(),
                        KeyCode::Char('p') => scene.poke(1.0),
                        KeyCode::Char('t') => env.hour = (env.hour - 1.0).rem_euclid(24.0),
                        KeyCode::Char('T') => env.hour = (env.hour + 1.0).rem_euclid(24.0),
                        KeyCode::Char('g') => env.glow = !env.glow,
                        KeyCode::Char('m') => {
                            caps.motion = if caps.motion == Motion::Full {
                                Motion::Reduced
                            } else {
                                Motion::Full
                            };
                            scene.set_reduced_motion(caps.motion == Motion::Reduced);
                        }
                        KeyCode::Char('f') => {
                            fps_target = if fps_target > 45.0 { 30.0 } else { 60.0 }
                        }
                        _ => {}
                    }
                }
                Event::Resize(_, _) => {
                    terminal.autoresize()?;
                    terminal.clear()?;
                }
                _ => {}
            }
        }
    }
}

fn set_rise(o: &mut Observation, rise: f32) {
    o.rise = rise.clamp(0.8, 3.0);
    o.fill = (o.feed_level * o.rise).min(0.95);
    o.high_water = o.high_water.max(o.rise);
}

#[allow(clippy::too_many_arguments)]
fn hud(
    buf: &mut Buffer,
    area: Rect,
    obs: &Observation,
    idx: usize,
    caps: &Caps,
    env: &SceneEnv,
    fps: f32,
    ms: f32,
    target: f32,
) {
    let st = Style::default()
        .fg(Color::Rgb(230, 226, 214))
        .bg(Color::Rgb(20, 22, 24));
    let dim = Style::default()
        .fg(Color::Rgb(150, 150, 140))
        .bg(Color::Rgb(20, 22, 24));
    let line1 = format!(
        " {:>4.0} fps  {:>5.2} ms  {}  [{}/{}] {}  {:02.0}:00 ",
        fps,
        ms,
        caps.color.name(),
        idx + 1,
        PRESET_PHASES.len(),
        phase_name(obs.phase),
        env.hour.floor()
    );
    let line2 = format!(
        " rise {:.2}  act {:.1}  dome {:+.1}  hooch {:.2}/{:.1}  spoil {:.1}  target {:.0} ",
        obs.rise, obs.activity, obs.dome, obs.hooch_depth, obs.hooch_darkness, obs.spoilage, target
    );
    if area.width > 10 && area.height > 2 {
        buf.set_stringn(area.x, area.y, &line1, area.width as usize, st);
        if area.height > 12 {
            buf.set_stringn(area.x, area.y + 1, &line2, area.width as usize, dim);
        }
        let keys = " <-/-> preset  r/R rise  a/A act  d/D dome  h/H hooch  s/S spoil  c tier  p poke  t/T hour  q quit ";
        buf.set_stringn(
            area.x,
            area.y + area.height - 1,
            keys,
            area.width as usize,
            dim,
        );
    }
}
