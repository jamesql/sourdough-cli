//! Drawing (03-tui; layout breakpoints from 02-rendering §6). Pure with
//! respect to the outside world: everything comes from the `App`.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Widget};
use sourdough_render::{Background, Caps, ColorTier, JarScene, JarView, SceneEnv, presets};
use sourdough_sim::{Phase, Storage};
use sourdough_store::Actor;

use crate::copy;
use crate::recipe;
use crate::tui::app::{
    AdoptStep, App, Confirm, FeedOptions, FeedSeq, InputPurpose, Live, Overlay, Screen, ShelfItem,
};
use crate::tui::bake::ShelfLoaf;
use crate::tui::view_bake;

/// Layout breakpoints (02-rendering §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Breakpoint {
    Porthole,
    Compact,
    Comfortable,
    Luxurious,
}

pub fn breakpoint(w: u16, h: u16) -> Breakpoint {
    if w < 60 || h < 20 {
        Breakpoint::Porthole
    } else if w < 100 || h < 30 {
        Breakpoint::Compact
    } else if w < 140 || h < 40 {
        Breakpoint::Comfortable
    } else {
        Breakpoint::Luxurious
    }
}

/// Where everything goes on the kitchen screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KitchenLayout {
    pub bp: Breakpoint,
    pub scene: Rect,
    /// One-line status (porthole and compact).
    pub status: Option<Rect>,
    /// The status panel (comfortable and up).
    pub panel: Option<Rect>,
    /// The note line (compact) — the panel carries it at larger sizes.
    pub note: Option<Rect>,
    pub hints: Option<Rect>,
    /// Under the kitchen (luxurious): the other jars and the journal excerpt.
    pub strip: Option<Rect>,
}

/// Rows of the strip under the kitchen in the luxurious layout.
pub const STRIP_ROWS: u16 = 13;

pub fn kitchen_layout(area: Rect) -> KitchenLayout {
    let bp = breakpoint(area.width, area.height);
    let row = |y: u16| Rect::new(area.x, y, area.width, 1);
    let none = KitchenLayout {
        bp,
        scene: area,
        status: None,
        panel: None,
        note: None,
        hints: None,
        strip: None,
    };
    match bp {
        Breakpoint::Porthole => KitchenLayout {
            scene: Rect::new(area.x, area.y, area.width, area.height.saturating_sub(1)),
            status: Some(row(area.y + area.height.saturating_sub(1))),
            ..none
        },
        Breakpoint::Compact => KitchenLayout {
            status: Some(row(area.y)),
            scene: Rect::new(area.x, area.y + 1, area.width, area.height - 3),
            note: Some(row(area.y + area.height - 2)),
            hints: Some(row(area.y + area.height - 1)),
            ..none
        },
        Breakpoint::Comfortable => {
            let panel_w = (area.width / 3).max(36);
            let scene_w = area.width - panel_w;
            let body_h = area.height - 2;
            KitchenLayout {
                scene: Rect::new(area.x, area.y, scene_w, body_h),
                panel: Some(Rect::new(area.x + scene_w, area.y, panel_w, body_h)),
                hints: Some(Rect::new(area.x, area.y + body_h, area.width, 2)),
                ..none
            }
        }
        Breakpoint::Luxurious => {
            // A wide kitchen (wide enough for the window) over a strip with
            // the other jars and the journal, and the panel on the right.
            let panel_w = (area.width / 3).clamp(46, 60);
            let left_w = area.width - panel_w;
            let body_h = area.height - 2;
            let scene_h = body_h - STRIP_ROWS;
            KitchenLayout {
                scene: Rect::new(area.x, area.y, left_w, scene_h),
                strip: Some(Rect::new(area.x, area.y + scene_h, left_w, STRIP_ROWS)),
                panel: Some(Rect::new(area.x + left_w, area.y, panel_w, body_h)),
                hints: Some(Rect::new(area.x, area.y + body_h, area.width, 2)),
                ..none
            }
        }
    }
}

/// The kitchen scene split between the jar and, while a bake is on, the dough.
pub fn split_scene(scene: Rect, bake: bool, bp: Breakpoint) -> (Rect, Option<Rect>) {
    if !bake || bp == Breakpoint::Porthole || scene.width < 50 {
        return (scene, None);
    }
    let dough_w = (scene.width as u32 * 42 / 100) as u16;
    let jar_w = scene.width - dough_w;
    (
        Rect::new(scene.x, scene.y, jar_w, scene.height),
        Some(Rect::new(scene.x + jar_w, scene.y, dough_w, scene.height)),
    )
}

/// The jar's area for a terminal of this size (for clicks).
pub fn jar_area(size: (u16, u16), has_live: bool) -> Option<Rect> {
    has_live.then(|| kitchen_layout(Rect::new(0, 0, size.0, size.1)).scene)
}

// ----------------------------------------------------------------- theme

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub text: Style,
    pub dim: Style,
    pub accent: Style,
    pub warm: Style,
    pub calm: Style,
    pub title: Style,
    pub border: Style,
    pub key: Style,
    pub selected: Style,
}

pub fn theme(caps: &Caps) -> Theme {
    let light = caps.background == Background::Light;
    let c = |rgb: (u8, u8, u8), rgb_light: (u8, u8, u8), idx: u8, named: Color| -> Style {
        match caps.color {
            ColorTier::TrueColor => {
                let (r, g, b) = if light { rgb_light } else { rgb };
                Style::default().fg(Color::Rgb(r, g, b))
            }
            ColorTier::Ansi256 => Style::default().fg(Color::Indexed(idx)),
            ColorTier::Ansi16 => Style::default().fg(named),
            ColorTier::Mono => Style::default(),
        }
    };
    let mono = caps.color == ColorTier::Mono;
    let dim = if mono {
        Style::default().add_modifier(Modifier::DIM)
    } else {
        c((150, 143, 130), (105, 98, 88), 245, Color::DarkGray)
    };
    let accent = c((222, 178, 102), (150, 98, 20), 179, Color::Yellow);
    Theme {
        text: Style::default(),
        dim,
        accent,
        warm: c((222, 140, 98), (165, 75, 35), 173, Color::Red),
        calm: c((140, 182, 136), (55, 115, 60), 108, Color::Green),
        title: accent.add_modifier(Modifier::BOLD),
        border: dim,
        key: accent.add_modifier(Modifier::BOLD),
        selected: if mono {
            Style::default().add_modifier(Modifier::REVERSED)
        } else {
            accent.add_modifier(Modifier::BOLD | Modifier::REVERSED)
        },
    }
}

// ----------------------------------------------------------------- entry

pub fn draw(app: &mut App, f: &mut Frame) {
    let area = f.area();
    let buf = f.buffer_mut();
    render(app, area, buf);
}

/// Draws the whole app into `buf` (used by `draw` and by frame dumps).
pub fn render(app: &mut App, area: Rect, buf: &mut Buffer) {
    let th = theme(&app.caps);
    let env = scene_env(app);
    match &app.screen {
        Screen::Kitchen => draw_kitchen(app, area, buf, &th, &env),
        Screen::Adoption(_) => draw_adoption(app, area, buf, &th, &env),
        Screen::Shelf(_) => draw_shelf(app, area, buf, &th),
        Screen::Journal(_) => draw_journal(app, area, buf, &th),
        Screen::Memorial(_) => draw_memorial(app, area, buf, &th),
        Screen::Bake(_) => view_bake::draw_bake(app, area, buf, &th, &env),
        Screen::Verdict(_) => view_bake::draw_verdict(app, area, buf, &th, &env),
        Screen::Breadbox(_) => view_bake::draw_breadbox(app, area, buf, &th, &env),
    }
    draw_overlay(app, area, buf, &th);
    draw_banner(app, area, buf, &th);
}

/// The time-lapse banner across the top, and its caption under it.
fn draw_banner(app: &App, area: Rect, buf: &mut Buffer, th: &Theme) {
    let Some(b) = &app.banner else {
        return;
    };
    // Top left, over the picture, clear of the panel's title.
    let w = (b.chars().count() as u16).min(area.width);
    buf.set_stringn(area.x, area.y, b, w as usize, th.selected);
    // The story and the sandbox notice take the bottom row, where the key
    // hints would be (keys do nothing in a time-lapse).
    if area.height > 3 {
        let y = area.y + area.height - 1;
        let row = Rect::new(area.x, y, area.width, 1);
        Clear.render(row, buf);
        let notice = copy::TIMELAPSE_NOTICE;
        let room = area.width as usize;
        let mut spans = Vec::new();
        if let Some(c) = &app.caption {
            spans.push(Span::styled(format!(" {c}"), th.title));
        }
        let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        if used + notice.chars().count() + 3 <= room {
            let pad = room - used - notice.chars().count() - 1;
            spans.push(Span::raw(" ".repeat(pad)));
            spans.push(Span::styled(notice.to_string(), th.dim));
        }
        Paragraph::new(Line::from(spans)).render(row, buf);
        // The kitchen's hints have a second row at the larger layouts.
        let two_rows = kitchen_layout(area).hints.is_some_and(|h| h.height == 2);
        if two_rows && matches!(app.screen, Screen::Kitchen) {
            Clear.render(Rect::new(area.x, y - 1, area.width, 1), buf);
        }
    }
}

pub fn scene_env(app: &App) -> SceneEnv {
    let now = app.now().to_zoned(app.store.time_zone().clone());
    SceneEnv {
        hour: now.hour() as f32 + now.minute() as f32 / 60.0,
        glow: true,
    }
}

// ----------------------------------------------------------------- kitchen

fn draw_kitchen(app: &mut App, area: Rect, buf: &mut Buffer, th: &Theme, env: &SceneEnv) {
    let lay = kitchen_layout(area);
    let caps = app.caps;
    let note = app.note.as_ref().map(|n| n.text.clone());
    let reveal = app.reveal.clone();
    let anim_t = app.anim_t;
    let tz = app.store.time_zone().clone();
    let kitchen_desc = kitchen_line(app);
    let viewer = app.actor.clone();
    let App {
        live,
        minis,
        overlay,
        shelf_loaves,
        ..
    } = app;
    let Some(live) = live.as_mut() else {
        return;
    };
    let (jar_r, dough_r) = split_scene(lay.scene, live.bake.is_some(), lay.bp);
    live.view.render(&live.scene, env, &caps, jar_r, buf);
    if let (Some(r), Some(b)) = (dough_r, live.bake.as_mut()) {
        view_bake::draw_dough_beside(b, r, buf, th, env, &caps, anim_t, &tz);
    }
    let live = &*live;

    if let Some((text, t0)) = reveal {
        draw_reveal(buf, lay.scene, th, &text, anim_t - t0);
    }
    if let Some(Overlay::FeedSeq(seq)) = overlay {
        draw_feed_seq(buf, lay.scene, th, seq, &live.scene, &caps);
    }
    if let Some(Overlay::Confirm(c)) = overlay {
        let text = match c {
            Confirm::Discard => copy::confirm_discard(&recipe::short(live.recipe.keep_g)),
            Confirm::Dry => copy::CONFIRM_DRY.to_string(),
            Confirm::Bake => copy::CONFIRM_BAKE.to_string(),
            Confirm::Abandon => copy::CONFIRM_ABANDON.to_string(),
        };
        caption(buf, lay.scene, th, &text, th.warm);
    }

    if let Some(r) = lay.status {
        let r_ = &live.report;
        let mut spans = vec![
            Span::styled(live.name().to_string(), th.title),
            Span::styled(
                format!(
                    "  {} \u{b7} {} \u{b7} {}",
                    copy::day_n(r_.age_days()),
                    copy::phase_label(r_.obs.phase),
                    copy::storage_word(r_.obs.storage)
                ),
                th.dim,
            ),
        ];
        if lay.bp == Breakpoint::Porthole {
            spans.push(Span::styled(format!("  {}", copy::PORTHOLE_HINT), th.dim));
        } else if let Some((k, t)) = r_.next_danger() {
            spans.push(Span::styled(
                format!("  \u{b7} {}", copy::danger(k, &copy::when_dated(t, &tz))),
                th.dim,
            ));
        }
        Paragraph::new(Line::from(spans)).render(r, buf);
    }
    if let Some(r) = lay.note {
        if let Some(n) = &note {
            Paragraph::new(Line::styled(format!(" {n}"), th.accent)).render(r, buf);
        }
    }
    if let Some(p) = lay.panel {
        draw_panel(
            live,
            p,
            buf,
            th,
            &tz,
            note.as_deref(),
            &kitchen_desc,
            &viewer,
        );
    }
    if let Some(s) = lay.strip {
        draw_strip(
            live,
            minis,
            shelf_loaves,
            s,
            buf,
            th,
            &tz,
            &caps,
            env,
            &viewer,
        );
    }
    if let Some(h) = lay.hints {
        let storage = live.obs().storage;
        let full = lay.bp >= Breakpoint::Comfortable;
        hints(buf, h, th, storage, full);
    }
}

fn kitchen_line(app: &App) -> String {
    match app.store.config() {
        Ok(c) => match c.kitchen.mode {
            sourdough_store::KitchenMode::Fixed => copy::celsius(c.kitchen.celsius),
            sourdough_store::KitchenMode::DayNight => format!(
                "{} / {}",
                copy::celsius(c.kitchen.day_c),
                copy::celsius(c.kitchen.night_c)
            ),
        },
        Err(_) => String::new(),
    }
}

pub fn hints(buf: &mut Buffer, r: Rect, th: &Theme, storage: Storage, full: bool) {
    let list = if full {
        copy::KEY_HINTS
    } else {
        copy::KEY_HINTS_SHORT
    };
    // Wraps onto as many rows as `r` has; what does not fit is left off.
    let mut lines: Vec<Line> = Vec::new();
    let mut spans = vec![Span::raw(" ")];
    let mut used = 1usize;
    for (k, label) in list {
        let label = if *k == "r" {
            copy::fridge_key_label(storage)
        } else {
            label
        };
        let w = k.chars().count() + 1 + label.chars().count() + 2;
        if used + w > r.width as usize {
            if lines.len() + 1 >= r.height as usize {
                break;
            }
            lines.push(Line::from(std::mem::replace(
                &mut spans,
                vec![Span::raw(" ")],
            )));
            used = 1;
        }
        used += w;
        spans.push(Span::styled(k.to_string(), th.key));
        spans.push(Span::styled(format!(" {label}  "), th.dim));
    }
    lines.push(Line::from(spans));
    Paragraph::new(lines).render(r, buf);
}

#[allow(clippy::too_many_arguments)]
fn draw_panel(
    live: &Live,
    area: Rect,
    buf: &mut Buffer,
    th: &Theme,
    tz: &jiff::tz::TimeZone,
    note: Option<&str>,
    kitchen: &str,
    viewer: &Actor,
) {
    let r = &live.report;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(th.border)
        .title(Span::styled(format!(" {} ", live.name()), th.title));
    let inner = block.inner(area);
    block.render(area, buf);
    let w = inner.width.saturating_sub(1) as usize;
    let label_w = 10usize;
    let mut lines: Vec<Line> = Vec::new();

    let mut sub = format!(
        "{} \u{b7} {}",
        copy::day_n(r.age_days()),
        copy::storage_label(r.obs.storage)
    );
    if let Some(k) = r.keeper_label() {
        sub.push('\n');
        sub.push_str(&copy::kept_by_agent(&k));
    }
    for part in wrap(&sub, w.saturating_sub(1).max(8)) {
        lines.push(Line::styled(format!(" {part}"), th.dim));
    }
    lines.push(Line::raw(""));

    let phase_style = match r.due.care {
        crate::due::Care::None => th.calm,
        crate::due::Care::Soon => th.accent,
        _ => th.warm,
    };
    let row = |label: &str, value: String, style: Style, lines: &mut Vec<Line>| {
        let wrapped = wrap(&value, w.saturating_sub(label_w + 1).max(8));
        for (i, part) in wrapped.into_iter().enumerate() {
            let lab = if i == 0 {
                format!(" {label:<width$}", width = label_w)
            } else {
                " ".repeat(label_w + 1)
            };
            lines.push(Line::from(vec![
                Span::styled(lab, th.dim),
                Span::styled(part, style),
            ]));
        }
    };
    row(
        copy::LABEL_PHASE,
        format!(
            "{} ({})",
            copy::phase_label(r.obs.phase),
            copy::mood_label(r.obs.mood)
        ),
        phase_style,
        &mut lines,
    );
    if let Some(look) = r.describe(Some(tz)).lines().nth(1) {
        if !r.is_dead() {
            row(copy::LABEL_LOOKS, look.to_string(), th.text, &mut lines);
        }
    }
    row(
        copy::LABEL_SMELLS,
        copy::smell_list(&r.obs.smell),
        th.text,
        &mut lines,
    );
    if !r.is_dead() {
        row(
            copy::LABEL_FED,
            copy::fed_line(r.fed_secs_ago()),
            th.text,
            &mut lines,
        );
        let peak = r.forecast.peak_at.map(|t| copy::when(t, r.now, tz));
        row(
            copy::LABEL_PEAK,
            copy::peak_line(peak.as_deref(), r.obs.phase),
            th.text,
            &mut lines,
        );
        let danger = match r.next_danger() {
            Some((k, t)) => copy::danger(k, &copy::when_dated(t, tz)),
            None => copy::DANGER_NONE.to_string(),
        };
        row(copy::LABEL_DANGER_SHORT, danger, th.warm, &mut lines);
        match &live.bake {
            Some(b) => {
                let info = &b.info;
                row(
                    copy::LABEL_DOUGH,
                    copy::bake_stage_label(info.stage()).to_string(),
                    th.calm,
                    &mut lines,
                );
                if let Some(n) = info.next {
                    let when = match n.at {
                        Some(t) if t > r.now => copy::when(t, r.now, tz),
                        _ => copy::due_now().to_string(),
                    };
                    row(
                        copy::LABEL_NEXT,
                        format!("{}, {when} (b)", copy::step_phrase(n.step)),
                        if n.due(r.now) { th.accent } else { th.text },
                        &mut lines,
                    );
                }
            }
            None => row(
                copy::LABEL_READY,
                copy::ready_to_bake(r.obs.ready_to_bake).to_string(),
                if r.obs.ready_to_bake {
                    th.calm
                } else {
                    th.text
                },
                &mut lines,
            ),
        }
        row(
            copy::LABEL_STREAK,
            copy::streak(r.streak_days),
            th.text,
            &mut lines,
        );
        if !kitchen.is_empty() {
            row(
                copy::LABEL_KITCHEN,
                kitchen.to_string(),
                th.text,
                &mut lines,
            );
        }
        row(
            copy::LABEL_RECIPE,
            format!(
                "{} {}, {}",
                live.recipe.ratio_label(),
                copy::flour_label(&live.recipe.flour),
                copy::grams_compact(&live.recipe.grams_label())
            ),
            th.text,
            &mut lines,
        );
        if inner.height >= 32 {
            let st = &r.file.starter.state;
            row(
                copy::LABEL_IN_JAR,
                copy::grams(st.mass_g),
                th.text,
                &mut lines,
            );
            row(copy::LABEL_FEEDS, st.feeds.to_string(), th.text, &mut lines);
            row(
                copy::LABEL_BORN,
                format!(
                    "{}, {}",
                    copy::date(st.born_at, tz),
                    copy::flour_label(&r.file.starter.genome.birth_flour)
                ),
                th.text,
                &mut lines,
            );
        }
    }
    // Room to spare (the luxurious panel): the loaves and the latest entry.
    if inner.height >= 34 && !r.is_dead() {
        lines.push(Line::raw(""));
        let loaves = if live.loaves.is_empty() {
            copy::shelf_loaves(0)
        } else {
            let mut s = copy::shelf_loaves(live.loaves.len());
            for d in live.loaves.iter().take(3) {
                s.push_str(&format!(
                    "\n#{} {} \u{b7} {}",
                    d.body.number,
                    copy::date(
                        jiff::Timestamp::from_second(d.body.loaf.baked_at_unix).unwrap_or(r.now),
                        tz
                    ),
                    copy::crumb_word(d.body.loaf.attrs.crumb_type)
                ));
            }
            s
        };
        for (i, part) in loaves.split('\n').enumerate() {
            row(
                if i == 0 { copy::LABEL_LOAVES } else { "" },
                part.to_string(),
                th.text,
                &mut lines,
            );
        }
        lines.push(Line::raw(""));
        lines.push(Line::styled(format!(" {}", copy::LABEL_JOURNAL), th.dim));
        if live.journal_tail.is_empty() {
            for part in wrap(
                &copy::journal_empty(live.name()),
                w.saturating_sub(2).max(8),
            ) {
                lines.push(Line::styled(format!(" {part}"), th.dim));
            }
        }
        for e in live.journal_tail.iter().rev().take(2) {
            lines.push(Line::styled(
                format!(
                    " {}  {}",
                    copy::clock(e.at, tz),
                    copy::actor_label(&e.actor, viewer)
                ),
                th.accent,
            ));
            for part in wrap(&e.text, w.saturating_sub(2).max(8))
                .into_iter()
                .take(3)
            {
                lines.push(Line::styled(format!(" {part}"), th.text));
            }
        }
    }
    // At the tall panel the colony's line sits at the foot, under everything.
    if inner.height >= 34 {
        let rows = lines.len() as u16;
        let quip_rows = 3u16;
        let note_rows = 4u16;
        let want = inner.height.saturating_sub(quip_rows + note_rows);
        for _ in rows..want {
            lines.push(Line::raw(""));
        }
    }
    lines.push(Line::raw(""));
    let quip = copy::quip(
        r.obs.phase,
        r.file.starter.genome.seed,
        r.age_days().floor() as i64,
    );
    for part in wrap(
        &format!("\u{201c}{quip}\u{201d}"),
        w.saturating_sub(1).max(8),
    ) {
        lines.push(Line::styled(
            format!(" {part}"),
            th.accent.add_modifier(Modifier::ITALIC),
        ));
    }

    let used = lines.len() as u16;
    Paragraph::new(lines).render(inner, buf);

    if let Some(n) = note {
        let parts = wrap(n, w.saturating_sub(1).max(8));
        let rows = parts.len().min(3) as u16;
        let top = (inner.y + inner.height).saturating_sub(rows);
        if top >= inner.y + used {
            for (i, part) in parts.into_iter().take(3).enumerate() {
                buf.set_stringn(inner.x + 1, top + i as u16, part, w, th.accent);
            }
        }
    }
}

/// The strip under the kitchen (luxurious): the other jars on the shelf, each
/// tagged with its keeper, and the latest journal entries.
#[allow(clippy::too_many_arguments)]
fn draw_strip(
    live: &Live,
    minis: &mut [crate::tui::app::Mini],
    loaves: &mut [ShelfLoaf],
    area: Rect,
    buf: &mut Buffer,
    th: &Theme,
    tz: &jiff::tz::TimeZone,
    caps: &Caps,
    env: &SceneEnv,
    viewer: &Actor,
) {
    Clear.render(area, buf);
    let top = area.y + 1;
    let mut x = area.x + 1;
    if !minis.is_empty() {
        buf.set_string(x, top, copy::LABEL_SHELF, th.dim);
        // Narrow and tall, so the jar fills its picture; the name goes
        // underneath rather than on a label too small to read.
        let jar_w = 14u16;
        let jar_h = area.height.saturating_sub(4);
        for m in minis.iter_mut() {
            let r = Rect::new(x, top + 1, jar_w, jar_h);
            m.view.render(&m.scene, env, caps, r, buf);
            let name: String = m.name.chars().take(jar_w as usize + 3).collect();
            buf.set_string(x, top + 1 + jar_h, name, th.text);
            let tag = match &m.keeper {
                Actor::Human => copy::phase_label(m.obs.phase).to_string(),
                a => a.to_string(),
            };
            let tag: String = tag.chars().take(jar_w as usize + 3).collect();
            buf.set_string(x, top + 2 + jar_h, tag, th.dim);
            x += jar_w + 3;
        }
        x += 1;
    }
    // Recent loaves on the shelf, when there are any and room for them.
    let loaf_w = 20u16;
    let room = (area.x + area.width).saturating_sub(x + 1);
    if !loaves.is_empty() && room >= loaf_w + 18 {
        buf.set_string(x, top, copy::LABEL_LOAVES, th.dim);
        let fit = ((room - 18) / (loaf_w + 2)).max(1) as usize;
        let h = area.height.saturating_sub(5).min(8);
        for l in loaves.iter_mut().take(fit) {
            let r = Rect::new(x, top + 1, loaf_w, h);
            l.view.render(
                &sourdough_render::BakeShot::Exterior(
                    &l.loaf,
                    sourdough_render::ExteriorAngle::ThreeQuarter,
                ),
                env,
                caps,
                r,
                buf,
            );
            buf.set_string(
                x,
                top + 1 + h,
                format!(
                    "#{} {}",
                    l.number,
                    copy::crumb_word(l.loaf.attrs.crumb_type)
                ),
                th.text,
            );
            let mut note = l.loaf.tasting_note.clone();
            if note.chars().count() > loaf_w as usize {
                note = note.chars().take(loaf_w as usize - 1).collect::<String>() + "\u{2026}";
            }
            buf.set_string(x, top + 2 + h, note, th.dim);
            x += loaf_w + 2;
        }
        x += 1;
    }
    let jw = (area.x + area.width).saturating_sub(x + 1);
    if jw < 16 {
        return;
    }
    buf.set_string(x, top, copy::LABEL_JOURNAL, th.dim);
    let mut y = top + 1;
    let bottom = area.y + area.height;
    if live.journal_tail.is_empty() {
        buf.set_stringn(x, y, copy::journal_empty(live.name()), jw as usize, th.dim);
        return;
    }
    for e in live.journal_tail.iter().rev() {
        if y + 1 >= bottom {
            break;
        }
        let who = copy::actor_label(&e.actor, viewer);
        buf.set_stringn(
            x,
            y,
            format!("{}  {who}", copy::clock(e.at, tz)),
            jw as usize,
            th.accent,
        );
        y += 1;
        for part in wrap(&e.text, jw as usize) {
            if y >= bottom {
                break;
            }
            buf.set_stringn(x, y, part, jw as usize, th.text);
            y += 1;
        }
        y += 1;
    }
}

pub fn caption(buf: &mut Buffer, scene: Rect, th: &Theme, text: &str, style: Style) {
    let max_w = scene.width.saturating_sub(4).max(10) as usize;
    let parts = wrap(text, max_w.saturating_sub(4));
    let w = parts.iter().map(|p| p.chars().count()).max().unwrap_or(0) as u16 + 4;
    let h = parts.len() as u16 + 2;
    if scene.height < h + 1 || scene.width < w {
        return;
    }
    let r = Rect::new(
        scene.x + (scene.width - w) / 2,
        scene.y + scene.height - h - 1,
        w,
        h,
    );
    Clear.render(r, buf);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(th.border);
    let inner = block.inner(r);
    block.render(r, buf);
    let lines: Vec<Line> = parts
        .into_iter()
        .map(|p| Line::styled(format!(" {p}"), style))
        .collect();
    Paragraph::new(lines).render(inner, buf);
}

fn draw_feed_seq(
    buf: &mut Buffer,
    scene_area: Rect,
    th: &Theme,
    seq: &FeedSeq,
    scene: &JarScene,
    caps: &Caps,
) {
    let step = seq.step();
    let mut text = copy::FEED_STEPS[step].to_string();
    if let Some(by) = &seq.by {
        text = format!("{}  ({})", text, copy::fed_by(by));
    }
    // Flour dust falls into the jar while the flour goes in.
    if step == 1 && caps.motion == sourdough_render::Motion::Full {
        let g = scene.geom(scene_area.width as usize, scene_area.height as usize * 2);
        let cx = scene_area.x as f32 + g.cx;
        let top = scene_area.y as f32 + g.rim_y / 2.0;
        let local = seq.t - sourdough_render_step_start(1);
        let flour = match caps.color {
            ColorTier::Mono => Style::default(),
            _ => Style::default().fg(Color::Rgb(236, 228, 210)),
        };
        for i in 0..14u32 {
            let h = (i.wrapping_mul(2_654_435_761) >> 7) % 1000;
            let dx = (h as f32 / 1000.0 - 0.5) * g.r_in * 1.2;
            let speed = 5.0 + (h % 7) as f32;
            let y0 = top - 6.0 + (h % 5) as f32;
            let y = y0 + local * speed;
            if y < top + 2.0 && y >= scene_area.y as f32 {
                let x = (cx + dx) as u16;
                let yy = y as u16;
                if x < scene_area.x + scene_area.width && yy < scene_area.y + scene_area.height {
                    let ch = if h % 3 == 0 { "\u{b7}" } else { "." };
                    buf[(x, yy)].set_symbol(ch).set_style(flour);
                }
            }
        }
    }
    caption(buf, scene_area, th, &text, th.accent);
}

/// When step `i` of the feed sequence starts, in seconds.
fn sourdough_render_step_start(i: usize) -> f32 {
    i as f32 * crate::tui::app::FEED_STEP_SECS
}

fn draw_reveal(buf: &mut Buffer, scene: Rect, th: &Theme, text: &str, t: f64) {
    // Typewriter: a letter every 60 ms, then hold.
    let n = ((t / 0.06) as usize).min(text.chars().count());
    let shown: String = text.chars().take(n).collect();
    let w = text.chars().count() as u16 + 4;
    if scene.width < w || scene.height < 6 {
        return;
    }
    let r = Rect::new(scene.x + (scene.width - w) / 2, scene.y + 1, w, 3);
    Clear.render(r, buf);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(th.border);
    let inner = block.inner(r);
    block.render(r, buf);
    buf.set_string(inner.x + 1, inner.y, shown, th.title);
}

// ----------------------------------------------------------------- overlays

pub fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

pub fn boxed(buf: &mut Buffer, r: Rect, th: &Theme, title: &str) -> Rect {
    Clear.render(r, buf);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(th.border)
        .title(Span::styled(format!(" {title} "), th.title));
    let inner = block.inner(r);
    block.render(r, buf);
    inner
}

fn draw_overlay(app: &App, area: Rect, buf: &mut Buffer, th: &Theme) {
    match &app.overlay {
        Some(Overlay::Help) => {
            let h = copy::HELP.len() as u16 + 5;
            let r = centered(area, 60, h);
            let inner = boxed(buf, r, th, copy::HELP_TITLE);
            let mut lines: Vec<Line> = copy::HELP
                .iter()
                .map(|(k, d)| {
                    Line::from(vec![
                        Span::styled(format!(" {k:<7}"), th.key),
                        Span::styled(d.to_string(), th.text),
                    ])
                })
                .collect();
            lines.push(Line::raw(""));
            for part in wrap(copy::HELP_FOOTER, 56) {
                lines.push(Line::styled(format!(" {part}"), th.dim));
            }
            Paragraph::new(lines).render(inner, buf);
        }
        Some(Overlay::Feed(opts)) => draw_feed_options(opts, area, buf, th),
        Some(Overlay::Input(input)) => {
            let title = match input.purpose {
                InputPurpose::Rename => copy::RENAME_TITLE,
                InputPurpose::JournalAdd => copy::JOURNAL_ADD_TITLE,
                InputPurpose::Epitaph => copy::EPITAPH_TITLE,
            };
            let w = 64u16.min(area.width.saturating_sub(2)).max(20);
            let inner_w = w.saturating_sub(4) as usize;
            let mut parts = wrap(&format!("{}_", input.text), inner_w);
            if parts.is_empty() {
                parts.push("_".into());
            }
            let rows = parts.len().min(6) as u16;
            let r = centered(area, w, rows + 4);
            let inner = boxed(buf, r, th, title);
            let skip = parts.len().saturating_sub(6);
            let mut lines: Vec<Line> = parts
                .into_iter()
                .skip(skip)
                .map(|p| Line::styled(format!(" {p}"), th.text))
                .collect();
            lines.push(Line::raw(""));
            lines.push(Line::styled(format!(" {}", copy::INPUT_HELP), th.dim));
            Paragraph::new(lines).render(inner, buf);
        }
        // Drawn on the jar by the kitchen.
        Some(Overlay::Confirm(_)) | Some(Overlay::FeedSeq(_)) | None => {}
    }
}

fn draw_feed_options(opts: &FeedOptions, area: Rect, buf: &mut Buffer, th: &Theme) {
    let r = centered(area, 56, 12);
    let inner = boxed(buf, r, th, copy::FEED_TITLE);
    let rec = opts.recipe();
    let values = [
        (copy::FEED_RATIO, opts.ratios[opts.ratio].0.clone()),
        (copy::FEED_KEEP, copy::grams(opts.keep_g)),
        (copy::FEED_FLOUR, opts.flours[opts.flour].0.clone()),
        (
            copy::FEED_HYDRATION,
            format!("{}%", recipe::short(opts.hydration)),
        ),
    ];
    let mut lines: Vec<Line> = Vec::new();
    for (i, (label, value)) in values.iter().enumerate() {
        let sel = i == opts.field;
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {} {label:<10}", if sel { ">" } else { " " }),
                if sel { th.key } else { th.dim },
            ),
            Span::styled(
                format!("< {value} >"),
                if sel { th.selected } else { th.text },
            ),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        format!(" {}", copy::feed_summary(&rec.grams_label())),
        th.accent,
    ));
    lines.push(Line::raw(""));
    lines.push(Line::styled(format!(" {}", copy::FEED_HELP), th.dim));
    Paragraph::new(lines).render(inner, buf);
}

// ----------------------------------------------------------------- adoption

fn draw_adoption(app: &mut App, area: Rect, buf: &mut Buffer, th: &Theme, env: &SceneEnv) {
    let Screen::Adoption(a) = &app.screen else {
        return;
    };
    let bp = breakpoint(area.width, area.height);
    let card_w = 58u16.min(area.width);
    let card_area = if bp >= Breakpoint::Comfortable {
        // A fresh jar of flour and water beside the card.
        let jar_w = area.width - card_w - 2;
        let jar = Rect::new(area.x, area.y, jar_w, area.height);
        let mut obs = presets::preset(Phase::Newborn);
        let (AdoptStep::Flour { sel } | AdoptStep::Name { flour: sel, .. }) = &a.step;
        obs.body_colour = flour_colour(*sel);
        let mut scene = JarScene::new(11, &obs);
        if let AdoptStep::Name { input, .. } = &a.step {
            scene.set_name(input.clone());
        } else {
            scene.set_name(String::new());
        }
        scene.set_reduced_motion(true);
        let mut view = JarView::new();
        view.render(&scene, env, &app.caps, jar, buf);
        Rect::new(area.x + jar_w + 1, area.y, card_w, area.height)
    } else {
        Rect::new(
            area.x + (area.width - card_w) / 2,
            area.y,
            card_w,
            area.height,
        )
    };
    let h = 16u16.min(card_area.height);
    let r = Rect::new(
        card_area.x,
        card_area.y + (card_area.height - h) / 2,
        card_area.width,
        h,
    );
    let inner = boxed(buf, r, th, copy::ADOPT_TITLE);
    let w = inner.width.saturating_sub(2) as usize;
    let mut lines: Vec<Line> = Vec::new();
    match &a.step {
        AdoptStep::Flour { sel } => {
            lines.push(Line::styled(
                format!(" {}", copy::ADOPT_FLOUR_PROMPT),
                th.text,
            ));
            lines.push(Line::raw(""));
            for (i, (name, desc)) in copy::ADOPT_FLOURS.iter().enumerate() {
                let selected = i == *sel;
                lines.push(Line::from(vec![
                    Span::styled(format!(" {} ", if selected { ">" } else { " " }), th.key),
                    Span::styled(
                        name.to_string(),
                        if selected { th.selected } else { th.text },
                    ),
                ]));
                for part in wrap(desc, w.saturating_sub(4)) {
                    lines.push(Line::styled(format!("    {part}"), th.dim));
                }
            }
            lines.push(Line::raw(""));
            lines.push(Line::styled(format!(" {}", copy::ADOPT_HELP_FLOUR), th.dim));
        }
        AdoptStep::Name { flour, input } => {
            lines.push(Line::styled(
                format!(
                    " {} ({})",
                    copy::ADOPT_NAME_PROMPT,
                    copy::ADOPT_FLOURS[*flour].0
                ),
                th.text,
            ));
            lines.push(Line::raw(""));
            lines.push(Line::styled(format!("   {input}_"), th.title));
            lines.push(Line::raw(""));
            for part in wrap(copy::ADOPT_MIX, w.saturating_sub(1)) {
                lines.push(Line::styled(format!(" {part}"), th.dim));
            }
            lines.push(Line::raw(""));
            lines.push(Line::styled(format!(" {}", copy::ADOPT_HELP_NAME), th.dim));
        }
    }
    if let Some(n) = &app.note {
        lines.push(Line::raw(""));
        for part in wrap(&n.text, w) {
            lines.push(Line::styled(format!(" {part}"), th.warm));
        }
    }
    Paragraph::new(lines).render(inner, buf);
}

fn flour_colour(i: usize) -> sourdough_sim::Rgb {
    match i {
        1 => sourdough_sim::Rgb(150, 128, 104),
        2 => sourdough_sim::Rgb(236, 230, 214),
        _ => sourdough_sim::Rgb(196, 170, 132),
    }
}

// ----------------------------------------------------------------- shelf

pub fn screen_frame(area: Rect, buf: &mut Buffer, th: &Theme, title: &str, help: &str) -> Rect {
    let body = Rect::new(area.x, area.y, area.width, area.height.saturating_sub(1));
    let inner = boxed(buf, body, th, title);
    buf.set_stringn(
        area.x + 1,
        area.y + area.height.saturating_sub(1),
        help,
        area.width.saturating_sub(2) as usize,
        th.dim,
    );
    inner
}

fn draw_shelf(app: &App, area: Rect, buf: &mut Buffer, th: &Theme) {
    let Screen::Shelf(s) = &app.screen else {
        return;
    };
    let inner = screen_frame(area, buf, th, copy::SHELF_TITLE, copy::SHELF_HELP);
    let mut lines: Vec<Line> = Vec::new();
    if s.items.is_empty() {
        lines.push(Line::styled(format!(" {}", copy::SHELF_EMPTY), th.dim));
    }
    let mut flakes_heading = false;
    for (i, item) in s.items.iter().enumerate() {
        let selected = i == s.sel;
        let marker = Span::styled(if selected { " > " } else { "   " }, th.key);
        match item {
            ShelfItem::Starter {
                name,
                keeper,
                phase,
                storage,
                age_days,
                active,
                ..
            } => {
                let mut rest = format!(
                    "  {} \u{b7} {} \u{b7} {}",
                    copy::day_n(*age_days),
                    copy::phase_label(*phase),
                    copy::storage_word(*storage)
                );
                if let Actor::Agent(_) = keeper {
                    rest.push_str(&format!(
                        " \u{b7} {}",
                        copy::kept_by_agent(&keeper.to_string())
                    ));
                }
                if *active {
                    rest.push_str(&format!("  ({})", copy::SHELF_ACTIVE));
                }
                lines.push(Line::from(vec![
                    marker,
                    Span::styled(name.clone(), if selected { th.selected } else { th.title }),
                    Span::styled(rest, th.dim),
                ]));
            }
            ShelfItem::Flakes {
                id,
                name,
                ready,
                ready_at,
            } => {
                if !flakes_heading {
                    flakes_heading = true;
                    lines.push(Line::raw(""));
                    lines.push(Line::styled(format!(" {}", copy::flakes_heading()), th.dim));
                }
                let desc = if *ready {
                    copy::flakes_ready(id, name)
                } else {
                    copy::flakes_drying(
                        id,
                        name,
                        &copy::when(*ready_at, app.now(), app.store.time_zone()),
                    )
                };
                lines.push(Line::from(vec![
                    marker,
                    Span::styled(desc, if selected { th.selected } else { th.text }),
                ]));
            }
        }
    }
    if let Some(n) = &app.note {
        lines.push(Line::raw(""));
        lines.push(Line::styled(format!(" {}", n.text), th.accent));
    }
    Paragraph::new(lines).render(inner, buf);
}

// ----------------------------------------------------------------- journal

fn draw_journal(app: &App, area: Rect, buf: &mut Buffer, th: &Theme) {
    let Screen::Journal(j) = &app.screen else {
        return;
    };
    let title = copy::journal_title(&j.name);
    let inner = screen_frame(area, buf, th, &title, copy::JOURNAL_HELP);
    let tz = app.store.time_zone();
    let w = inner.width.saturating_sub(2) as usize;
    let mut lines: Vec<Line> = Vec::new();
    if j.entries.is_empty() {
        lines.push(Line::styled(
            format!(" {}", copy::journal_empty(&j.name)),
            th.dim,
        ));
    }
    for e in &j.entries {
        let head = format!("{}  {}", copy::date(e.at, tz), copy::clock(e.at, tz));
        lines.push(Line::from(vec![
            Span::styled(format!(" {head}  "), th.dim),
            Span::styled(e.actor.to_string(), th.accent),
        ]));
        for part in wrap(&e.text, w.saturating_sub(3)) {
            lines.push(Line::styled(format!("   {part}"), th.text));
        }
        lines.push(Line::raw(""));
    }
    if let Some(n) = &app.note {
        lines.push(Line::styled(format!(" {}", n.text), th.accent));
    }
    let h = inner.height as usize;
    let max_scroll = lines.len().saturating_sub(h);
    let scroll = j.scroll.min(max_scroll);
    let start = lines.len().saturating_sub(h + scroll);
    let shown: Vec<Line> = lines.into_iter().skip(start).take(h).collect();
    Paragraph::new(shown).render(inner, buf);
}

// ----------------------------------------------------------------- memorial

fn draw_memorial(app: &mut App, area: Rect, buf: &mut Buffer, th: &Theme) {
    let Screen::Memorial(m) = &app.screen else {
        return;
    };
    let help = if m.dead.is_some() {
        copy::MEMORIAL_HELP_DEAD
    } else {
        copy::MEMORIAL_HELP
    };
    let dead = m.dead.clone();
    let records = m.records.clone();
    let scroll = m.scroll;
    let mut inner = screen_frame(area, buf, th, copy::MEMORIAL_TITLE, help);
    let tz = app.store.time_zone().clone();
    let w = inner.width.saturating_sub(2) as usize;

    if let Some((_, name)) = &dead {
        // The jar as it was, beside the words, when there is room.
        if inner.width >= 70 && inner.height >= 14 {
            let jar_w = inner.width / 3;
            let jar = Rect::new(inner.x, inner.y, jar_w, inner.height);
            let caps = app.caps;
            let env = SceneEnv {
                hour: 19.0,
                glow: false,
            };
            if let Some(live) = app.live.as_mut() {
                live.view.render(&live.scene, &env, &caps, jar, buf);
            }
            inner = Rect::new(
                inner.x + jar_w + 1,
                inner.y,
                inner.width - jar_w - 1,
                inner.height,
            );
        }
        let w = inner.width.saturating_sub(2) as usize;
        let mut lines = vec![
            Line::raw(""),
            Line::styled(format!(" {}", copy::died_banner(name)), th.title),
            Line::raw(""),
        ];
        for part in wrap(copy::DIED_BODY, w) {
            lines.push(Line::styled(format!(" {part}"), th.text));
        }
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            format!(" {}", copy::MEMORIAL_HELP_DEAD),
            th.dim,
        ));
        let used = lines.len() as u16 + 1;
        Paragraph::new(lines).render(inner, buf);
        inner = Rect::new(
            inner.x,
            inner.y + used.min(inner.height),
            inner.width,
            inner.height.saturating_sub(used),
        );
    }
    let mut lines: Vec<Line> = Vec::new();
    if records.is_empty() && dead.is_none() {
        lines.push(Line::raw(""));
        lines.push(Line::styled(format!(" {}", copy::memorial_empty()), th.dim));
    }
    for rec in records.iter().rev().skip(scroll) {
        let st = &rec.starter.starter.state;
        let died = st.died_at.unwrap_or(rec.buried_at);
        let days = (died.as_second() - st.born_at.as_second()) / 86_400;
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            format!(
                " {}",
                copy::memorial_plaque(
                    &rec.starter.name,
                    &copy::date(st.born_at, &tz),
                    &copy::date(died, &tz),
                    days
                )
            ),
            th.title,
        ));
        if let Some(e) = &rec.epitaph {
            for part in wrap(&format!("\u{201c}{e}\u{201d}"), w.saturating_sub(4)) {
                lines.push(Line::styled(format!("    {part}"), th.dim));
            }
        }
    }
    if let Some(n) = &app.note {
        lines.push(Line::raw(""));
        lines.push(Line::styled(format!(" {}", n.text), th.accent));
    }
    Paragraph::new(lines).render(inner, buf);
}

// ----------------------------------------------------------------- text

/// Greedy word wrap to `width` columns (character count).
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let mut chars: Vec<char> = word.chars().collect();
            // A word longer than the line is hard-broken.
            while chars.len() > width {
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                out.push(chars.drain(..width).collect());
            }
            let (ll, wl) = (line.chars().count(), chars.len());
            if ll > 0 && ll + 1 + wl > width {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() && wl > 0 {
                line.push(' ');
            }
            line.extend(chars);
        }
        out.push(line);
    }
    while out.last().is_some_and(|l| l.is_empty()) && out.len() > 1 {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps() {
        assert_eq!(wrap("a bb ccc dddd", 6), vec!["a bb", "ccc", "dddd"]);
        assert_eq!(wrap("abcdefgh", 3), vec!["abc", "def", "gh"]);
        assert_eq!(wrap("", 5), vec![""]);
    }

    #[test]
    fn breakpoints() {
        assert_eq!(breakpoint(59, 30), Breakpoint::Porthole);
        assert_eq!(breakpoint(80, 24), Breakpoint::Compact);
        assert_eq!(breakpoint(100, 30), Breakpoint::Comfortable);
        assert_eq!(breakpoint(140, 40), Breakpoint::Luxurious);
    }
}
