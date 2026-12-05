//! Write a loaf card in every format.
//!
//! cargo run --release -p sourdough-export --example card -- [preset] [out-dir] [scale]
//!
//! Presets: great week-old fools-crumb collapsed dense pale burnt blistered rye gummy.

use sourdough_export::{CardFormat, CardOptions, render_card};
use sourdough_render::loaf_presets::{LoafPreset, loaf};

fn main() {
    let mut args = std::env::args().skip(1);
    let preset = args.next().unwrap_or_else(|| "great".into());
    let dir = args.next().unwrap_or_else(|| "target/cards".into());
    let scale = args.next().and_then(|s| s.parse().ok()).unwrap_or(6);
    let Some(p) = LoafPreset::parse(&preset) else {
        eprintln!("unknown preset {preset}");
        std::process::exit(2);
    };
    let l = loaf(p);
    let opts = CardOptions {
        loaf_number: Some(12),
        code: Some("SD1-7KQ2-M9XA".into()),
        scale,
        ..CardOptions::default()
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("{dir}: {e}");
        std::process::exit(1);
    }
    for f in CardFormat::ALL {
        let path = format!("{dir}/{}.{}", p.name(), f.extension());
        match render_card(&l, f, &opts).map(|b| std::fs::write(&path, &b).map(|_| b.len())) {
            Ok(Ok(n)) => println!("{path}  {n} bytes"),
            Ok(Err(e)) => eprintln!("{path}: {e}"),
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
}
