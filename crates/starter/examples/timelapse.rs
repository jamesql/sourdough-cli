//! Play a time-lapse offscreen and dump frames along it, to check the story
//! without a terminal.
//!
//!   cargo run -p sourdough --example timelapse -- --script demo --every 2 --out frames/demo.png
//!
//! Options: --script week|neglect|rescue|bake|demo  --seed 7  --size 100x30
//!          --every SECS (a frame every SECS of real time; 0 for none)  --fps 30
//!          --speed 1d=20s  --days N  --max SECS  --scale 8

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use sourdough::cli::{ScriptArg, TimelapseArgs};
use sourdough::clock::Clock;
use sourdough::timelapse::run_offscreen;
use sourdough::tui::app::Screen;
use sourdough::tui::{dump, view};
use sourdough_render::Caps;

fn main() {
    let mut args = TimelapseArgs {
        script: ScriptArg::Demo,
        seed: 7,
        ..Default::default()
    };
    let mut size = (100u16, 30u16);
    let mut every = 2.0f64;
    let mut fps = 30.0f64;
    let mut max = 600.0f64;
    let mut out = "timelapse.png".to_string();
    let mut scale = 8usize;
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let v = it.next().unwrap_or_default();
        match k.as_str() {
            "--script" => {
                args.script = match v.as_str() {
                    "week" => ScriptArg::Week,
                    "neglect" => ScriptArg::Neglect,
                    "rescue" => ScriptArg::Rescue,
                    "bake" => ScriptArg::Bake,
                    "demo" => ScriptArg::Demo,
                    other => panic!("unknown script {other}"),
                }
            }
            "--seed" => args.seed = v.parse().expect("seed"),
            "--speed" => args.speed = Some(v),
            "--days" => args.days = Some(v.parse().expect("days")),
            "--size" => {
                let (w, h) = v.split_once('x').expect("size is WxH");
                size = (w.parse().expect("width"), h.parse().expect("height"));
            }
            "--every" => every = v.parse().expect("seconds"),
            "--fps" => fps = v.parse().expect("fps"),
            "--max" => max = v.parse().expect("seconds"),
            "--out" => out = v,
            "--scale" => scale = v.parse().expect("scale"),
            other => panic!("unknown argument {other}"),
        }
    }
    let (stem, ext) = out.rsplit_once('.').unwrap_or((&out, "png"));
    let (stem, ext) = (stem.to_string(), ext.to_string());
    let mut next_shot = 0.0f64;
    let mut n = 0u32;
    let mut last_line = String::new();
    let p = run_offscreen(&args, size, Caps::default(), fps, max, |p| {
        let screen = match &p.app.screen {
            Screen::Kitchen => "kitchen",
            Screen::Adoption(_) => "adoption",
            Screen::Bake(_) => "bake",
            Screen::Verdict(_) => "verdict",
            Screen::Breadbox(_) => "breadbox",
            Screen::Memorial(_) => "memorial",
            Screen::Shelf(_) => "shelf",
            Screen::Journal(_) => "journal",
        };
        let caption = p.app.caption.clone().unwrap_or_default();
        let line = format!("{screen:<8} {caption}");
        if line != last_line {
            println!(
                "{:6.1}s  {}  {line}",
                p.real,
                p.clock.now().strftime("%a %d %b %H:%M")
            );
            last_line = line;
        }
        if every > 0.0 && p.real >= next_shot {
            next_shot += every;
            let area = Rect::new(0, 0, size.0, size.1);
            let mut buf = Buffer::empty(area);
            view::render(&mut p.app, area, &mut buf);
            let img = dump::buffer_image(&buf, scale);
            let path = format!("{stem}_{n:03}.{ext}");
            write_png(&path, &img);
            n += 1;
        }
    })
    .expect("time-lapse");
    let loaves = p.app.store.breadbox().map(|b| b.len()).unwrap_or(0);
    println!(
        "finished: {:.1} s real, done = {}, loaves = {loaves}, frames = {n}",
        p.real,
        p.done()
    );
}

fn write_png(path: &str, img: &dump::Image) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.w as u32, img.h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("png header");
    w.write_image_data(&img.px).expect("png data");
}
