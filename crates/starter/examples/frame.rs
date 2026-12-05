//! Dump a composed TUI frame to PNG, to look at layouts without a terminal.
//!
//!   cargo run -p sourdough --example frame -- --scenario peak --size 100x30 --out peak.png
//!
//! Options: --scenario fresh|day3|peak|hungry|hooch|fridge|dead|empty|ready|baked
//!                     or a bake stopped partway: levain|autolyse|bulk|bench|proof|retard|oven|lid-off|cooling
//!          --keys "?"   keys to press first (F feed options, f feed, tab shelf, j journal, m memorial, ? help,
//!                       b the bake screen, 1-9 or | a bake step, l the breadbox)
//!          e.g. the slice reveal: --scenario cooling --keys "b|" --after 4
//!          --after 1.0  seconds to let pass after the keys
//!          --tier truecolor|256|16|mono  --scale 12

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use sourdough::tui::{dump, fixture, view};
use sourdough_render::{Caps, ColorTier};

fn main() {
    let mut scenario = "peak".to_string();
    let mut size = (100u16, 30u16);
    let mut out = "frame.png".to_string();
    let mut keys = String::new();
    let mut after = 0.0f32;
    let mut tier = ColorTier::TrueColor;
    let mut scale = 12usize;
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let v = it.next().unwrap_or_default();
        match k.as_str() {
            "--scenario" => scenario = v,
            "--size" => {
                let (w, h) = v.split_once('x').expect("size is WxH");
                size = (w.parse().expect("width"), h.parse().expect("height"));
            }
            "--out" => out = v,
            "--keys" => keys = v,
            "--after" => after = v.parse().expect("seconds"),
            "--tier" => tier = ColorTier::parse(&v).expect("tier"),
            "--scale" => scale = v.parse().expect("scale"),
            other => panic!("unknown argument {other}"),
        }
    }
    let home = tempfile::tempdir().expect("temp dir");
    let caps = Caps::default().with_color(tier);
    let (mut app, clock) = fixture::app(home.path(), &scenario, size, caps).expect("scenario");
    for c in keys.chars() {
        let code = match c {
            '\t' | '~' => KeyCode::Tab,
            '^' => KeyCode::Esc,
            '\n' | '|' => KeyCode::Enter,
            c => KeyCode::Char(c),
        };
        app.update(fixture::key(code));
    }
    fixture::settle(&mut app, &clock, after);
    let area = Rect::new(0, 0, size.0, size.1);
    let mut buf = Buffer::empty(area);
    view::render(&mut app, area, &mut buf);
    if std::env::var_os("FRAME_TEXT").is_some() {
        for y in 0..size.1 {
            let row: String = (0..size.0)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect();
            println!("{row}");
            if y < 2 {
                for x in [64u16, 80, 85, 99] {
                    eprintln!("({x},{y}) {:?}", buf[(x, y)]);
                }
            }
        }
    }
    let img = dump::buffer_image(&buf, scale);
    write_png(&out, &img);
    println!("{out}");
}

fn write_png(path: &str, img: &dump::Image) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.w as u32, img.h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("png header");
    w.write_image_data(&img.px).expect("png data");
}
