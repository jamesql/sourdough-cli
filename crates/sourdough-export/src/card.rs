//! The loaf card: one layout, five encoders.
//!
//! The layout is the art (exterior and crumb side by side) above a block of
//! text lines. The text encoders (ANSI, plain text, HTML) lay both out on an
//! 80-column cell grid; the image encoders (PNG, GIF) draw the same lines in
//! the bitmap font under a larger rendering of the same art.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use sourdough_render::bake::{BakeShot, BakeView, paint_card_art};
use sourdough_render::quantize::{color_rgb, pack, quantize};
use sourdough_render::{ColorTier, Lin, PixelCanvas, SceneEnv};
use sourdough_sim::genome::FlourMix;
use sourdough_sim::verdict::tasting_note;
use sourdough_sim::{CrumbType, Loaf};

use crate::font;
use crate::gifenc::{self, GifFrame, GifOptions};
use crate::raster::{Image, Rgb8, hex};
use crate::{CardOptions, ExportError};

/// Card width in terminal columns, borders included.
pub const CARD_COLS: usize = 80;
/// Width of the content between the borders and their one-column padding.
const INNER: usize = CARD_COLS - 4;
/// Art size on the cell grid: columns and rows (two pixels per row).
const ART_ROWS: usize = 12;
/// Art canvas size for the image formats, in canvas pixels.
pub const PNG_ART_W: usize = 152;
pub const PNG_ART_H: usize = 54;
const METER_SEGMENTS: usize = 10;
const BRAND: &str = " sourdough ";

// ---------------------------------------------------------------- palette

const BG: Rgb8 = hex(0x1a1714);
const BORDER: Rgb8 = hex(0x4d443a);
const TITLE: Rgb8 = hex(0xf7ecd6);
const INK: Rgb8 = hex(0xe4d9c6);
const SOFT: Rgb8 = hex(0x9a8e7c);
const NOTE: Rgb8 = hex(0xeab874);
const METER_ON: Rgb8 = hex(0xe2a656);
const METER_OFF: Rgb8 = hex(0x463d34);
const TAG_FG: Rgb8 = hex(0x14181a);
const TAG_BG: Rgb8 = hex(0x8cc4d6);
const CODE: Rgb8 = hex(0xd9c7a2);
const BRAND_INK: Rgb8 = hex(0x7a6e5e);

/// What a run of text is, which decides its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Title,
    Ink,
    Soft,
    Note,
    MeterOn,
    MeterOff,
    Tag,
    Code,
    Border,
    Brand,
}

impl Role {
    fn fg(self) -> Rgb8 {
        match self {
            Role::Title => TITLE,
            Role::Ink => INK,
            Role::Soft => SOFT,
            Role::Note => NOTE,
            Role::MeterOn => METER_ON,
            Role::MeterOff => METER_OFF,
            Role::Tag => TAG_FG,
            Role::Code => CODE,
            Role::Border => BORDER,
            Role::Brand => BRAND_INK,
        }
    }

    fn bg(self) -> Rgb8 {
        match self {
            Role::Tag => TAG_BG,
            _ => BG,
        }
    }

    fn bold(self) -> bool {
        matches!(self, Role::Title)
    }
}

/// Colours every exported card uses, so GIF palettes keep them exact.
pub fn ui_colours() -> Vec<Rgb8> {
    vec![
        BG, BORDER, TITLE, INK, SOFT, NOTE, METER_ON, METER_OFF, TAG_FG, TAG_BG, CODE, BRAND_INK,
    ]
}

// ---------------------------------------------------------------- facts and words

/// Keep user-supplied text to characters that are one column wide and
/// harmless in every format: control characters become spaces, wide ones `?`.
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() {
                ' '
            } else if is_wide(c) {
                '?'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

fn is_wide(c: char) -> bool {
    let u = c as u32;
    matches!(u,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE10..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F000..=0x1FAFF
        | 0x20000..=0x3FFFD)
        || matches!(u, 0x200B..=0x200F | 0xFE00..=0xFE0F)
}

/// "14 Dec 2026" from Unix seconds, UTC.
pub fn format_date(unix: i64) -> String {
    // days since 1970-01-01 to a civil date (H. Hinnant's algorithm)
    let z = unix.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{d} {} {y}", MONTHS[(m - 1) as usize])
}

fn spring_words(l: &Loaf) -> String {
    let a = &l.attrs;
    let base = match a.spring {
        s if s >= 0.8 => "tall, with a proud dome",
        s if s >= 0.6 => "a good rise",
        s if s >= 0.4 => "a modest rise",
        s if s >= 0.2 => "low",
        _ => "flat",
    };
    let why = if a.proof <= -0.4 {
        ", underproofed"
    } else if a.proof >= 0.4 {
        ", overproofed"
    } else {
        ""
    };
    format!("{base}{why}")
}

fn ear_words(l: &Loaf) -> String {
    let a = &l.attrs;
    let base = match a.ear {
        e if e >= 0.75 => "a bold ear",
        e if e >= 0.5 => "a clear ear",
        e if e >= 0.25 => "a small ear",
        e if e >= 0.1 => "a hint of an ear",
        _ => "no ear to speak of",
    };
    if a.blowout >= 0.4 {
        format!("{base}, burst at the side")
    } else {
        base.to_string()
    }
}

/// The crumb type in words.
pub fn crumb_words(l: &Loaf) -> String {
    let a = &l.attrs;
    let base = match a.crumb_type {
        CrumbType::OpenEven if a.crumb_open >= 0.7 => "open and glossy",
        CrumbType::OpenEven if a.crumb_open >= 0.45 => "open, even holes",
        CrumbType::OpenEven => "soft, modest holes",
        CrumbType::Tight => "tight and even",
        CrumbType::FoolsCrumb => "fool's crumb: tunnels up top",
        CrumbType::Collapsed => "collapsed, dense at the base",
        CrumbType::Dense => "dense, a brick",
    };
    if a.gummy >= 0.5 && a.crumb_type != CrumbType::Dense {
        format!("{base}, gummy")
    } else if a.gummy >= 0.5 {
        format!("{base} and gummy")
    } else {
        base.to_string()
    }
}

/// The crust in words.
pub fn crust_words(l: &Loaf) -> String {
    let a = &l.attrs;
    let colour = match a.crust_colour {
        c if c < 0.15 => "pale cream",
        c if c < 0.3 => "pale golden",
        c if c < 0.45 => "golden",
        c if c < 0.72 => "deep golden",
        c if c < 0.88 => "mahogany",
        c if c < 0.95 => "nearly burnt",
        _ => "burnt",
    };
    let blisters = match a.blisters {
        b if b >= 0.7 => " · blistered all over",
        b if b >= 0.25 => " · blistered",
        _ => "",
    };
    format!("{colour}{blisters}")
}

fn flour_words(l: &Loaf) -> String {
    let mut parts = Vec::new();
    for (k, name) in [
        (l.flour_white, "white"),
        (l.flour_wholemeal, "wholemeal"),
        (l.flour_rye, "rye"),
    ] {
        let pct = (k * 100.0).round() as i32;
        if pct > 0 {
            parts.push(format!("{pct}% {name}"));
        }
    }
    format!(
        "{} · {:.0}% water",
        parts.join(", "),
        l.hydration.clamp(0.0, 999.0)
    )
}

/// The crumb meter: openness, held back when the structure went wrong.
fn crumb_score(l: &Loaf) -> f32 {
    let a = &l.attrs;
    let k = match a.crumb_type {
        CrumbType::OpenEven => 1.0,
        CrumbType::Tight => 0.95,
        CrumbType::FoolsCrumb => 0.55,
        CrumbType::Collapsed => 0.5,
        CrumbType::Dense => 0.6,
    };
    (a.crumb_open * k * (1.0 - 0.4 * a.gummy)).clamp(0.0, 1.0)
}

fn note_text(l: &Loaf) -> String {
    let n = clean(&l.tasting_note);
    if !n.is_empty() {
        return n;
    }
    let flour = FlourMix {
        white: l.flour_white as f64,
        wholemeal: l.flour_wholemeal as f64,
        rye: l.flour_rye as f64,
    };
    tasting_note(&l.attrs, flour, l.starter.age_days as f64)
}

/// Keepers from the display form: "sam", "agent:codex", or several joined
/// with "+" or "," for mixed custody.
fn keepers(k: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for part in k.split(['+', ',']) {
        let p = clean(part);
        if p.is_empty() {
            continue;
        }
        if let Some(name) = p.strip_prefix("agent:") {
            let name = name.trim();
            out.push((
                if name.is_empty() { "an agent" } else { name }.to_string(),
                true,
            ));
        } else if p.eq_ignore_ascii_case("human") {
            out.push(("a human".to_string(), false));
        } else {
            out.push((p, false));
        }
    }
    if out.is_empty() {
        out.push(("someone".to_string(), false));
    }
    out
}

// ---------------------------------------------------------------- layout

#[derive(Clone, Debug, Default)]
struct Line {
    left: Vec<(String, Role)>,
    right: Vec<(String, Role)>,
}

impl Line {
    fn of(spans: Vec<(String, Role)>) -> Self {
        Self {
            left: spans,
            right: Vec::new(),
        }
    }
}

fn s(t: impl Into<String>, r: Role) -> (String, Role) {
    (t.into(), r)
}

fn meter(v: f32) -> Vec<(String, Role)> {
    let on = (v.clamp(0.0, 1.0) * METER_SEGMENTS as f32).round() as usize;
    vec![
        s("\u{25b0}".repeat(on), Role::MeterOn),
        s("\u{25b1}".repeat(METER_SEGMENTS - on), Role::MeterOff),
    ]
}

/// Word-wrap to `width` columns, at most `max` lines.
fn wrap(text: &str, width: usize, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let word: String = if word.chars().count() > width {
            word.chars().take(width).collect()
        } else {
            word.to_string()
        };
        let need = if cur.is_empty() { 0 } else { 1 } + word.chars().count();
        if cur.chars().count() + need > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(&word);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.len() > max {
        lines.truncate(max);
        let last = lines.last_mut().expect("max >= 1");
        while last.chars().count() + 1 > width {
            last.pop();
        }
        last.push('\u{2026}');
    }
    lines
}

/// The text block of the card, shared by every format. `plain` swaps
/// coloured marks for bracketed words, for the formats without colour.
fn lines(loaf: &Loaf, opts: &CardOptions, plain: bool) -> Vec<Line> {
    let name = clean(&loaf.starter.name);
    let name = if name.is_empty() {
        "A starter".to_string()
    } else {
        name
    };
    let mut out = Vec::new();

    let mut title = vec![s(name.clone(), Role::Title)];
    match opts.loaf_number {
        Some(n) => {
            title.push(s(" · ", Role::Soft));
            title.push(s(format!("loaf #{n}"), Role::Ink));
        }
        None => title.push(s("'s loaf", Role::Ink)),
    }
    out.push(Line {
        left: title,
        right: vec![
            s("baked ", Role::Soft),
            s(format_date(loaf.baked_at_unix), Role::Ink),
        ],
    });

    let days = loaf.starter.age_days;
    let mut age = vec![
        s("starter age ", Role::Soft),
        s(
            format!("{days} {}", if days == 1 { "day" } else { "days" }),
            Role::Ink,
        ),
    ];
    if loaf.starter.generation > 1 {
        age.push(s(" · ", Role::Soft));
        age.push(s(
            format!("generation {}", loaf.starter.generation),
            Role::Ink,
        ));
    }
    out.push(Line::of(age));
    out.push(Line::default());

    let row = |label: &str, m: Option<f32>, words: String| {
        let mut v = vec![s(format!("{label:<7}"), Role::Soft)];
        if let Some(m) = m {
            v.extend(meter(m));
            v.push(s("  ", Role::Ink));
        }
        v.push(s(words, Role::Ink));
        Line::of(v)
    };
    out.push(row("spring", Some(loaf.attrs.spring), spring_words(loaf)));
    out.push(row("ear", Some(loaf.attrs.ear), ear_words(loaf)));
    out.push(row("crumb", Some(crumb_score(loaf)), crumb_words(loaf)));
    out.push(row("crust", None, crust_words(loaf)));
    out.push(row("flour", None, flour_words(loaf)));
    out.push(Line::default());

    let note = format!("\u{201c}{}\u{201d}", note_text(loaf));
    for l in wrap(&note, INNER - 2, 2) {
        out.push(Line::of(vec![s(l, Role::Note)]));
    }
    out.push(Line::default());

    let mut kept = vec![s("kept by ", Role::Soft)];
    for (i, (who, agent)) in keepers(&loaf.starter.keeper).into_iter().enumerate() {
        if i > 0 {
            kept.push(s(" and ", Role::Soft));
        }
        kept.push(s(who, Role::Ink));
        if agent {
            if plain {
                kept.push(s(" [agent]", Role::Soft));
            } else {
                kept.push(s(" ", Role::Ink));
                kept.push(s(" agent ", Role::Tag));
            }
        }
    }
    let code = opts.code.as_deref().map(clean).filter(|c| !c.is_empty());
    out.push(Line {
        left: kept,
        right: match code {
            Some(c) => vec![s("code ", Role::Soft), s(c, Role::Code)],
            None => Vec::new(),
        },
    });
    out
}

/// A line laid out on `width` cells: left part from column 1, right part
/// ending one column before the edge. The left part is cut short if the two
/// would collide.
fn layout(line: &Line, width: usize) -> Vec<(char, Role)> {
    let mut cells = vec![(' ', Role::Ink); width];
    let right: Vec<(char, Role)> = line
        .right
        .iter()
        .flat_map(|(t, r)| t.chars().map(move |c| (c, *r)))
        .collect();
    let right_start = width.saturating_sub(1 + right.len());
    let left_end = if right.is_empty() {
        width - 1
    } else {
        right_start.saturating_sub(2)
    };
    let mut x = 1;
    for (t, r) in &line.left {
        for c in t.chars() {
            if x >= left_end {
                break;
            }
            cells[x] = (c, *r);
            x += 1;
        }
    }
    for (i, cr) in right.into_iter().enumerate() {
        if right_start + i < width {
            cells[right_start + i] = cr;
        }
    }
    cells
}

// ---------------------------------------------------------------- the cell grid

/// One terminal cell of the card.
#[derive(Clone, Debug, PartialEq)]
struct GCell {
    sym: String,
    fg: Color,
    bg: Color,
    bold: bool,
}

/// A flat colour for card chrome and text: exact in true colour, and the
/// same palette entry everywhere in the lower tiers (no dither pattern, so
/// runs of text share one escape sequence).
fn ui_colour(c: Rgb8, tier: ColorTier) -> Color {
    match tier {
        ColorTier::TrueColor => Color::Rgb(c[0], c[1], c[2]),
        _ => quantize(Lin::srgb(c[0], c[1], c[2]), tier, 0, 0),
    }
}

fn role_cell(c: char, r: Role, tier: ColorTier, _x: usize, _y: usize) -> GCell {
    let (fg, bg) = if tier == ColorTier::Mono {
        (Color::Reset, Color::Reset)
    } else {
        (ui_colour(r.fg(), tier), ui_colour(r.bg(), tier))
    };
    GCell {
        sym: c.to_string(),
        fg,
        bg,
        bold: r.bold() && tier != ColorTier::Mono,
    }
}

fn text_row(cells: &[(char, Role)], tier: ColorTier, y: usize) -> Vec<GCell> {
    let mut row = Vec::with_capacity(CARD_COLS);
    let b = |c: char, x: usize| role_cell(c, Role::Border, tier, x, y);
    row.push(b('\u{2502}', 0));
    row.push(b(' ', 1));
    for (i, &(c, r)) in cells.iter().enumerate() {
        row.push(role_cell(c, r, tier, i + 2, y));
    }
    row.push(b(' ', CARD_COLS - 2));
    row.push(b('\u{2502}', CARD_COLS - 1));
    row
}

fn grid(loaf: &Loaf, opts: &CardOptions, tier: ColorTier) -> Vec<Vec<GCell>> {
    let plain = tier == ColorTier::Mono;
    let mut rows: Vec<Vec<GCell>> = Vec::new();

    // top border
    let mut top = String::from("\u{256d}");
    top.push_str(&"\u{2500}".repeat(CARD_COLS - 2));
    top.push('\u{256e}');
    rows.push(
        top.chars()
            .enumerate()
            .map(|(x, c)| role_cell(c, Role::Border, tier, x, 0))
            .collect(),
    );

    // art
    let mut canvas = PixelCanvas::new(INNER, ART_ROWS * 2);
    paint_card_art(&mut canvas, loaf);
    let area = Rect::new(0, 0, INNER as u16, ART_ROWS as u16);
    let mut buf = Buffer::empty(area);
    pack(&canvas, &mut buf, area, tier);
    for ay in 0..ART_ROWS {
        let y = rows.len();
        let blank = vec![(' ', Role::Ink); INNER];
        let mut row = text_row(&blank, tier, y);
        for ax in 0..INNER {
            let c = &buf[(ax as u16, ay as u16)];
            row[ax + 2] = GCell {
                sym: c.symbol().to_string(),
                fg: c.fg,
                bg: c.bg,
                bold: c.modifier.contains(Modifier::BOLD),
            };
        }
        rows.push(row);
    }

    // text
    let blank = Line::default();
    let mut text = vec![blank.clone()];
    text.extend(lines(loaf, opts, plain));
    for l in &text {
        let y = rows.len();
        rows.push(text_row(&layout(l, INNER), tier, y));
    }

    // bottom border with the project name
    let y = rows.len();
    let mut bottom: Vec<GCell> = Vec::new();
    bottom.push(role_cell('\u{2570}', Role::Border, tier, 0, y));
    let dash_n = CARD_COLS - 2 - BRAND.chars().count() - 2;
    for x in 0..dash_n {
        bottom.push(role_cell('\u{2500}', Role::Border, tier, x + 1, y));
    }
    for (i, c) in BRAND.chars().enumerate() {
        bottom.push(role_cell(c, Role::Brand, tier, dash_n + 1 + i, y));
    }
    for _ in 0..2 {
        let x = bottom.len();
        bottom.push(role_cell('\u{2500}', Role::Border, tier, x, y));
    }
    bottom.push(role_cell('\u{256f}', Role::Border, tier, CARD_COLS - 1, y));
    rows.push(bottom);
    rows
}

// ---------------------------------------------------------------- text encoders

fn sgr_colour(c: Color, bg: bool) -> Option<String> {
    let base = if bg { 40 } else { 30 };
    let bright = if bg { 100 } else { 90 };
    Some(match c {
        Color::Reset => return None,
        Color::Rgb(r, g, b) => format!("{};2;{r};{g};{b}", base + 8),
        Color::Indexed(i) => format!("{};5;{i}", base + 8),
        Color::Black => format!("{base}"),
        Color::Red => format!("{}", base + 1),
        Color::Green => format!("{}", base + 2),
        Color::Yellow => format!("{}", base + 3),
        Color::Blue => format!("{}", base + 4),
        Color::Magenta => format!("{}", base + 5),
        Color::Cyan => format!("{}", base + 6),
        Color::Gray => format!("{}", base + 7),
        Color::DarkGray => format!("{bright}"),
        Color::LightRed => format!("{}", bright + 1),
        Color::LightGreen => format!("{}", bright + 2),
        Color::LightYellow => format!("{}", bright + 3),
        Color::LightBlue => format!("{}", bright + 4),
        Color::LightMagenta => format!("{}", bright + 5),
        Color::LightCyan => format!("{}", bright + 6),
        Color::White => format!("{}", bright + 7),
    })
}

/// SGR-coloured text. Every style change is a full `ESC[0;...m` so each
/// sequence stands alone; every line ends with `ESC[0m`.
pub fn ansi(loaf: &Loaf, opts: &CardOptions) -> Vec<u8> {
    let mut out = String::new();
    for row in grid(loaf, opts, opts.color) {
        let mut cur: Option<(Color, Color, bool)> = None;
        for c in &row {
            let st = (c.fg, c.bg, c.bold);
            if cur != Some(st) {
                let mut codes = vec!["0".to_string()];
                if c.bold {
                    codes.push("1".into());
                }
                codes.extend(sgr_colour(c.fg, false));
                codes.extend(sgr_colour(c.bg, true));
                out.push_str(&format!("\x1b[{}m", codes.join(";")));
                cur = Some(st);
            }
            out.push_str(&c.sym);
        }
        out.push_str("\x1b[0m\n");
    }
    out.into_bytes()
}

/// Plain Unicode: density glyphs for the art, no colour, no escapes.
pub fn txt(loaf: &Loaf, opts: &CardOptions) -> Vec<u8> {
    let mut out = String::new();
    for row in grid(loaf, opts, ColorTier::Mono) {
        let line: String = row.iter().map(|c| c.sym.as_str()).collect();
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out.into_bytes()
}

fn html_escape(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
}

fn css(c: Rgb8) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// A standalone HTML page holding one `<pre>` of coloured spans. The `<pre>`
/// carries its own inline styles, so it can be lifted out as is.
pub fn html(loaf: &Loaf, opts: &CardOptions) -> Vec<u8> {
    let rows = grid(loaf, opts, ColorTier::TrueColor);
    let mut body = String::new();
    for (y, row) in rows.iter().enumerate() {
        // half-block art rows must touch; text rows get room for descenders
        let lh = if (1..=ART_ROWS).contains(&y) {
            "1"
        } else {
            "1.2"
        };
        body.push_str(&format!("<span style=\"display:block;line-height:{lh}\">"));
        let mut i = 0;
        while i < row.len() {
            let st = (row[i].fg, row[i].bg, row[i].bold);
            let mut text = String::new();
            while i < row.len() && (row[i].fg, row[i].bg, row[i].bold) == st {
                text.push_str(&row[i].sym);
                i += 1;
            }
            let fg = css(color_rgb(st.0, INK));
            let bg = css(color_rgb(st.1, BG));
            let weight = if st.2 { ";font-weight:bold" } else { "" };
            body.push_str(&format!(
                "<span style=\"color:{fg};background:{bg}{weight}\">"
            ));
            html_escape(&text, &mut body);
            body.push_str("</span>");
        }
        body.push_str("\n</span>");
    }
    let mut title = String::new();
    html_escape(&clean(&loaf.starter.name), &mut title);
    let n = opts
        .loaf_number
        .map(|n| format!(" \u{00b7} loaf #{n}"))
        .unwrap_or_default();
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}{n}</title>\n</head>\n\
         <body style=\"margin:0;padding:24px;background:#0e0d0c\">\n\
         <pre style=\"display:inline-block;margin:0;padding:0;background:{bg};color:{ink};\
         font-family:'Cascadia Mono','JetBrains Mono','DejaVu Sans Mono',Menlo,Consolas,ui-monospace,monospace;\
         font-size:14px;line-height:1.2;letter-spacing:0\">\n{body}</pre>\n</body>\n</html>\n",
        bg = css(BG),
        ink = css(INK),
    )
    .into_bytes()
}

// ---------------------------------------------------------------- image encoders

/// Where things go on the image card.
struct ImgLayout {
    scale: usize,
    fpx: usize,
    cw: usize,
    ch: usize,
    w: usize,
    h: usize,
    art_x: usize,
    art_y: usize,
    text_x: usize,
    text_y: usize,
}

fn img_layout(scale: u32, n_lines: usize) -> ImgLayout {
    let scale = scale.clamp(1, 32) as usize;
    let fpx = (scale / 3).max(1);
    let (cw, ch) = (font::CELL_W * fpx, font::CELL_H * fpx);
    let art_w = PNG_ART_W * scale;
    let art_h = PNG_ART_H * scale;
    let text_w = INNER * cw;
    let content_w = art_w.max(text_w);
    let pad = 2 * cw;
    let w = content_w + 2 * pad;
    let art_y = pad;
    let text_y = art_y + art_h + ch;
    let h = text_y + n_lines * ch + pad;
    ImgLayout {
        scale,
        fpx,
        cw,
        ch,
        w,
        h,
        art_x: pad + (content_w - art_w) / 2,
        art_y,
        text_x: pad + (content_w - text_w) / 2,
        text_y,
    }
}

/// The card without its art: background, border and text.
fn image_base(loaf: &Loaf, opts: &CardOptions) -> (Image, ImgLayout) {
    let ls = lines(loaf, opts, false);
    let lay = img_layout(opts.scale, ls.len());
    let mut img = Image::new(lay.w, lay.h, BG);
    // a thin border inset from the edge, with softened corners
    let (t, inset) = (lay.fpx, lay.cw * 3 / 4);
    let (bw, bh) = (lay.w - 2 * inset, lay.h - 2 * inset);
    img.frame(inset, inset, bw, bh, t, BORDER);
    for (cx, cy) in [
        (inset, inset),
        (inset + bw - t, inset),
        (inset, inset + bh - t),
        (inset + bw - t, inset + bh - t),
    ] {
        img.rect(cx, cy, t, t, BG);
    }
    // the project name sits on the bottom border
    let bx = inset + bw - lay.cw * (BRAND.chars().count() + 2);
    let by = (inset + bh - t).saturating_sub(5 * lay.fpx);
    img.rect(bx, by, Image::text_width(BRAND, lay.fpx), lay.ch, BG);
    img.text(bx, by, lay.fpx, BRAND, BRAND_INK);

    for (i, l) in ls.iter().enumerate() {
        let y = lay.text_y + i * lay.ch;
        let cells = layout(l, INNER);
        let mut x = 0;
        while x < cells.len() {
            let (c, r) = cells[x];
            let px = lay.text_x + x * lay.cw;
            if r.bg() != BG {
                // a pill behind the run, a little shorter than the line
                let mut end = x;
                while end < cells.len() && cells[end].1 == r {
                    end += 1;
                }
                img.rect(
                    px,
                    y + lay.fpx,
                    (end - x) * lay.cw - lay.fpx,
                    lay.ch - 2 * lay.fpx,
                    r.bg(),
                );
                for (k, &(c, _)) in cells[x..end].iter().enumerate() {
                    let gx = lay.text_x + (x + k) * lay.cw;
                    font::draw_char(c, gx, y + lay.fpx / 2, lay.fpx, &mut |xx, yy| {
                        img.put(xx, yy, r.fg())
                    });
                }
                x = end;
                continue;
            }
            font::draw_char(c, px, y, lay.fpx, &mut |xx, yy| img.put(xx, yy, r.fg()));
            if r.bold() {
                // faux bold: one font pixel to the right
                font::draw_char(c, px + lay.fpx.div_ceil(2), y, lay.fpx, &mut |xx, yy| {
                    img.put(xx, yy, r.fg())
                });
            }
            x += 1;
        }
    }
    (img, lay)
}

fn art_image(canvas: &PixelCanvas, scale: usize) -> Image {
    let mut a = Image::new(canvas.width() * scale, canvas.height() * scale, BG);
    a.canvas(canvas, 0, 0, scale);
    a
}

/// Pixel size of the PNG and GIF card for this loaf and these options.
pub fn image_size(loaf: &Loaf, opts: &CardOptions) -> (usize, usize) {
    let lay = img_layout(opts.scale, lines(loaf, opts, false).len());
    (lay.w, lay.h)
}

pub fn png(loaf: &Loaf, opts: &CardOptions) -> Result<Vec<u8>, ExportError> {
    card_image(loaf, opts).to_png()
}

/// The finished card as an image (the PNG before encoding).
pub fn card_image(loaf: &Loaf, opts: &CardOptions) -> Image {
    let (mut img, lay) = image_base(loaf, opts);
    let mut canvas = PixelCanvas::new(PNG_ART_W, PNG_ART_H);
    paint_card_art(&mut canvas, loaf);
    img.blit(&art_image(&canvas, lay.scale), lay.art_x, lay.art_y);
    img
}

/// Slice reveal frames and their delays: the whole loaf, the knife, the
/// halves parting, then a dissolve into the card art, held.
pub fn gif_frames(loaf: &Loaf, opts: &CardOptions) -> Vec<GifFrame> {
    const SLICE_FRAMES: usize = 44;
    const FADE_FRAMES: usize = 8;
    let (base, lay) = image_base(loaf, opts);
    let mut view = BakeView::new();
    let env = SceneEnv::default();
    let mut paint = |shot: BakeShot| -> Image {
        let c = view.paint(&shot, &env, ColorTier::TrueColor, PNG_ART_W, PNG_ART_H);
        art_image(c, lay.scale)
    };
    let frame = |art: &Image, delay: u16| {
        let mut img = base.clone();
        img.blit(art, lay.art_x, lay.art_y);
        GifFrame {
            image: img,
            delay_cs: delay,
        }
    };
    let mut frames = Vec::new();
    let first = paint(BakeShot::Slice(loaf, 0.0));
    frames.push(frame(&first, 90));
    let mut last = first;
    for i in 1..=SLICE_FRAMES {
        let t = i as f32 / SLICE_FRAMES as f32;
        last = paint(BakeShot::Slice(loaf, t));
        let delay = if i == SLICE_FRAMES { 80 } else { 7 };
        frames.push(frame(&last, delay));
    }
    let card = paint(BakeShot::Card(loaf));
    for i in 1..FADE_FRAMES {
        let t = i as f32 / FADE_FRAMES as f32;
        let k = t * t * (3.0 - 2.0 * t);
        frames.push(frame(&last.mix(&card, k), 6));
    }
    frames.push(frame(&card, 400));
    frames
}

pub fn gif(loaf: &Loaf, opts: &CardOptions) -> Result<Vec<u8>, ExportError> {
    let frames = gif_frames(loaf, opts);
    gifenc::encode(
        &frames,
        &GifOptions {
            pinned: ui_colours(),
            dither: 0.0,
            palette_frames: 24,
        },
    )
}

/// The text of the card's lines, for tests and debugging.
#[cfg(test)]
pub(crate) fn plain_lines(loaf: &Loaf, opts: &CardOptions) -> Vec<String> {
    lines(loaf, opts, true)
        .iter()
        .map(|l| layout(l, INNER).iter().map(|c| c.0).collect())
        .collect()
}
