//! See the bake: loaves, crumb, the slice reveal, the oven and the dough.
//!
//! Interactive:   cargo run -p sourdough-render --example loaf
//! One PNG:       cargo run -p sourdough-render --example loaf -- --dump out.png --preset great --view crumb --size 140x40
//! A sequence:    ... --dump out.png --view slice --frames 8 --fps 1.2 [--strip]
//! Contact sheet: ... --sheet sheet.png --view crumb --size 70x24   (every preset loaf in one image)
//!
//! Options: --tier truecolor|256|16|mono  --time SECONDS  --hour H  --scale PX  --no-glow
//! Views: exterior three-quarter crumb slice oven rotating card levain autolyse bulk bench-rest
//!        proof retard score cooling lost
//!
//! Keys: left/right (or n/b) change loaf, up/down (or v/V) change view, 1-9 0 jump to loaf,
//! space pause, , and . scrub, c colour tier, t/T hour, g glow, q or Esc quit.

use std::io::{self, Write};
use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};
use ratatui::crossterm::{cursor, execute, queue};
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use sourdough_render::bake::{BakeShot, BakeView, ExteriorAngle};
use sourdough_render::loaf_presets::{self, LOAF_PRESETS, LoafPreset};
use sourdough_render::{Caps, ColorTier, SceneEnv};
use sourdough_sim::{BakeStage, DoughObservation, Loaf};

mod common;
use common::{Image, buffer_image, crop_buffer, write_png};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Exterior,
    ThreeQuarter,
    Crumb,
    Slice,
    Oven,
    Rotating,
    Card,
    Stage(BakeStage),
    Score,
}

const VIEWS: [View; 16] = [
    View::Exterior,
    View::ThreeQuarter,
    View::Crumb,
    View::Slice,
    View::Oven,
    View::Rotating,
    View::Card,
    View::Stage(BakeStage::Levain),
    View::Stage(BakeStage::Autolyse),
    View::Stage(BakeStage::Bulk),
    View::Stage(BakeStage::BenchRest),
    View::Stage(BakeStage::Proof),
    View::Stage(BakeStage::Retard),
    View::Score,
    View::Stage(BakeStage::Cooling),
    View::Stage(BakeStage::Lost),
];

fn view_name(v: View) -> &'static str {
    match v {
        View::Exterior => "exterior",
        View::ThreeQuarter => "three-quarter",
        View::Crumb => "crumb",
        View::Slice => "slice",
        View::Oven => "oven",
        View::Rotating => "rotating",
        View::Card => "card",
        View::Score => "score",
        View::Stage(s) => loaf_presets::stage_name(s),
    }
}

fn parse_view(s: &str) -> Option<View> {
    let s = s.to_ascii_lowercase();
    VIEWS.iter().copied().find(|&v| view_name(v) == s)
}

/// Seconds a playing view takes before it loops.
const SLICE_SECS: f32 = 6.0;
const OVEN_SECS: f32 = 16.0;
const STAGE_SECS: f32 = 10.0;

struct Args {
    dump: Option<String>,
    sheet: Option<String>,
    preset: LoafPreset,
    view: View,
    size: (u16, u16),
    time: f32,
    frames: u32,
    fps: f32,
    tier: ColorTier,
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
        preset: LoafPreset::Great,
        view: View::Exterior,
        size: (100, 30),
        time: 3.0,
        frames: 1,
        fps: 12.0,
        tier: ColorTier::TrueColor,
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
                a.preset = LoafPreset::parse(&v).ok_or_else(|| format!("unknown preset {v}"))?;
            }
            "--view" => {
                let v = val()?;
                a.view = parse_view(&v).ok_or_else(|| format!("unknown view {v}"))?;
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
                    include_str!("loaf.rs")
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

/// The dough observation a view shows at scene time `time`.
fn dough_for(loaf: &Loaf, view: View, time: f32) -> Option<DoughObservation> {
    match view {
        View::Oven => Some(loaf_presets::oven_at(
            loaf,
            (time % (OVEN_SECS + 2.0)) / OVEN_SECS,
        )),
        View::Score => Some(loaf_presets::scored(loaf)),
        View::Stage(s) => {
            let t = (time % (STAGE_SECS + 2.0)) / STAGE_SECS;
            Some(loaf_presets::dough_at(loaf, s, t))
        }
        _ => None,
    }
}

/// Draw one frame of `view` for `loaf` at scene time `time`.
fn draw(
    view: &mut BakeView,
    loaf: &Loaf,
    v: View,
    time: f32,
    args: &Args,
    buf: &mut Buffer,
    area: Rect,
) {
    let env = SceneEnv {
        hour: args.hour,
        glow: args.glow,
    };
    let caps = Caps::default().with_color(args.tier);
    let dough = dough_for(loaf, v, time);
    let shot = match v {
        View::Exterior => BakeShot::Exterior(loaf, ExteriorAngle::Side),
        View::ThreeQuarter => BakeShot::Exterior(loaf, ExteriorAngle::ThreeQuarter),
        View::Crumb => BakeShot::Crumb(loaf),
        View::Slice => BakeShot::Slice(loaf, ((time % (SLICE_SECS + 1.5)) / SLICE_SECS).min(1.0)),
        View::Rotating => BakeShot::Rotating(loaf, time * 0.5),
        View::Card => BakeShot::Card(loaf),
        View::Oven | View::Score | View::Stage(_) => BakeShot::Dough {
            dough: dough.as_ref().expect("dough view"),
            loaf: Some(loaf),
            seed: loaf.seed,
            time,
        },
    };
    view.render(&shot, &env, &caps, area, buf);
}

fn render_buffer(
    view: &mut BakeView,
    loaf: &Loaf,
    v: View,
    time: f32,
    args: &Args,
) -> (Buffer, Duration) {
    let area = Rect::new(0, 0, args.size.0, args.size.1);
    let mut buf = Buffer::empty(area);
    let t0 = Instant::now();
    draw(view, loaf, v, time, args, &mut buf, area);
    (buf, t0.elapsed())
}

fn image(args: &Args, buf: &Buffer) -> Image {
    match args.crop {
        Some(c) => buffer_image(&crop_buffer(buf, c), args.scale),
        None => buffer_image(buf, args.scale),
    }
}

fn dump(args: &Args, path: &str) -> io::Result<()> {
    let loaf = loaf_presets::loaf(args.preset);
    let mut view = BakeView::new();
    let frames = args.frames.max(1);
    let mut strip: Vec<Image> = Vec::new();
    for f in 0..frames {
        let time = args.time + f as f32 / args.fps.max(0.01);
        let (buf, took) = render_buffer(&mut view, &loaf, args.view, time, args);
        if args.strip {
            strip.push(image(args, &buf));
            println!(
                "frame {f} t={time:.2}s render {:.2} ms",
                took.as_secs_f64() * 1e3
            );
            continue;
        }
        let out = if frames == 1 {
            path.to_string()
        } else {
            let (stem, ext) = path.rsplit_once('.').unwrap_or((path, "png"));
            format!("{stem}_{f:03}.{ext}")
        };
        write_png(&out, &image(args, &buf))?;
        println!(
            "{out}  ({}x{} cells, render {:.2} ms)",
            args.size.0,
            args.size.1,
            took.as_secs_f64() * 1e3
        );
    }
    if !strip.is_empty() {
        let img = common::strip(&strip, args.scale as usize);
        write_png(path, &img)?;
        println!("{path}  ({} frames)", strip.len());
    }
    Ok(())
}

fn dump_sheet(args: &Args, path: &str) -> io::Result<()> {
    let cols = 5usize;
    let rows = LOAF_PRESETS.len().div_ceil(cols);
    let mut tiles = Vec::new();
    for &p in LOAF_PRESETS.iter() {
        let loaf = loaf_presets::loaf(p);
        let mut view = BakeView::new();
        let (mut buf, _) = render_buffer(&mut view, &loaf, args.view, args.time, args);
        buf.set_string(
            1,
            0,
            p.name().to_uppercase(),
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
    let mut li = LOAF_PRESETS
        .iter()
        .position(|&p| p == args.preset)
        .unwrap_or(0);
    let mut vi = VIEWS.iter().position(|&v| v == args.view).unwrap_or(0);
    let mut loaf = loaf_presets::loaf(LOAF_PRESETS[li]);
    let mut view = BakeView::new();
    let mut a = Args { ..clone_args(args) };
    let mut time = 0.0f32;
    let mut paused = false;
    let mut last = Instant::now();
    let mut render_ms = 0.0f32;
    loop {
        let now = Instant::now();
        let dt = (now - last).as_secs_f32();
        last = now;
        if !paused {
            time += dt;
        }
        queue!(terminal.backend_mut(), BeginSynchronizedUpdate)?;
        terminal.draw(|f| {
            let area = f.area();
            let t0 = Instant::now();
            draw(&mut view, &loaf, VIEWS[vi], time, &a, f.buffer_mut(), area);
            render_ms = render_ms * 0.9 + t0.elapsed().as_secs_f32() * 1e3 * 0.1;
            hud(f.buffer_mut(), area, li, vi, &a, time, render_ms, paused);
        })?;
        execute!(terminal.backend_mut(), EndSynchronizedUpdate)?;
        terminal.backend_mut().flush()?;

        let deadline = now + Duration::from_secs_f32(1.0 / 30.0);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if !event::poll(left)? {
                break;
            }
            match event::read()? {
                Event::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Right | KeyCode::Char('n') => {
                        li = (li + 1) % LOAF_PRESETS.len();
                        loaf = loaf_presets::loaf(LOAF_PRESETS[li]);
                    }
                    KeyCode::Left | KeyCode::Char('b') => {
                        li = (li + LOAF_PRESETS.len() - 1) % LOAF_PRESETS.len();
                        loaf = loaf_presets::loaf(LOAF_PRESETS[li]);
                    }
                    KeyCode::Down | KeyCode::Char('v') => {
                        vi = (vi + 1) % VIEWS.len();
                        time = 0.0;
                    }
                    KeyCode::Up | KeyCode::Char('V') => {
                        vi = (vi + VIEWS.len() - 1) % VIEWS.len();
                        time = 0.0;
                    }
                    KeyCode::Char(ch @ ('1'..='9' | '0')) => {
                        let i = if ch == '0' {
                            9
                        } else {
                            ch as usize - '1' as usize
                        };
                        if i < LOAF_PRESETS.len() {
                            li = i;
                            loaf = loaf_presets::loaf(LOAF_PRESETS[li]);
                        }
                    }
                    KeyCode::Char(' ') => paused = !paused,
                    KeyCode::Char(',') => time = (time - 0.25).max(0.0),
                    KeyCode::Char('.') => time += 0.25,
                    KeyCode::Char('c') => a.tier = a.tier.next(),
                    KeyCode::Char('t') => a.hour = (a.hour - 1.0).rem_euclid(24.0),
                    KeyCode::Char('T') => a.hour = (a.hour + 1.0).rem_euclid(24.0),
                    KeyCode::Char('g') => a.glow = !a.glow,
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

fn clone_args(a: &Args) -> Args {
    Args {
        dump: None,
        sheet: None,
        preset: a.preset,
        view: a.view,
        size: a.size,
        time: a.time,
        frames: a.frames,
        fps: a.fps,
        tier: a.tier,
        hour: a.hour,
        scale: a.scale,
        glow: a.glow,
        crop: a.crop,
        strip: a.strip,
    }
}

#[allow(clippy::too_many_arguments)]
fn hud(
    buf: &mut Buffer,
    area: Rect,
    li: usize,
    vi: usize,
    a: &Args,
    time: f32,
    ms: f32,
    paused: bool,
) {
    let st = Style::default()
        .fg(Color::Rgb(230, 226, 214))
        .bg(Color::Rgb(20, 22, 24));
    let dim = Style::default()
        .fg(Color::Rgb(150, 150, 140))
        .bg(Color::Rgb(20, 22, 24));
    let line = format!(
        " [{}/{}] {}  view: {}  {:>5.2} ms  {}  t {:.1}s{} ",
        li + 1,
        LOAF_PRESETS.len(),
        LOAF_PRESETS[li].name(),
        view_name(VIEWS[vi]),
        ms,
        a.tier.name(),
        time,
        if paused { " paused" } else { "" }
    );
    if area.width > 10 && area.height > 2 {
        buf.set_stringn(area.x, area.y, &line, area.width as usize, st);
        let keys =
            " <-/-> loaf  up/down view  space pause  ,/. scrub  c tier  t/T hour  g glow  q quit ";
        buf.set_stringn(
            area.x,
            area.y + area.height - 1,
            keys,
            area.width as usize,
            dim,
        );
    }
}
