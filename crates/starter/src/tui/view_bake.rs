//! Drawing the bake: the dough beside the jar, the bake screen, the slice
//! reveal with its verdict, and the breadbox. Everything on screen comes from
//! the simulation's own observation of the dough or the loaf.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Widget};
use sourdough_render::{BakeShot, Caps, SceneEnv};
use sourdough_sim::{BakeStage, Loaf, Recipe};

use crate::copy;
use crate::tui::app::{App, Confirm, Overlay, Screen};
use crate::tui::bake::{
    BakePanel, CAUSE_SECS, KNIFE_WAIT, LiveBake, METER_SECS, NOTE_LETTER, SLICE_SECS, VerdictView,
    choices,
};
use crate::tui::view::{Breakpoint, Theme, breakpoint, caption, screen_frame, wrap};

/// A whole-second duration in words.
fn dur(secs: f64) -> String {
    copy::duration(secs as i64)
}

/// The dough's picture beside the jar in the kitchen, with a one-line label.
#[allow(clippy::too_many_arguments)]
pub fn draw_dough_beside(
    b: &mut LiveBake,
    r: Rect,
    buf: &mut Buffer,
    th: &Theme,
    env: &SceneEnv,
    caps: &Caps,
    anim_t: f64,
    tz: &TimeZone,
) {
    let preview = b.preview.as_ref().map(|(_, l)| l);
    let shot = BakeShot::Dough {
        dough: &b.info.obs,
        loaf: preview,
        seed: b.info.file.bake.seed,
        time: anim_t as f32,
    };
    b.view.render(&shot, env, caps, r, buf);
    if r.height < 4 {
        return;
    }
    let now = b.info.now();
    let mut label = format!(
        " {}: {}",
        copy::LABEL_DOUGH,
        copy::bake_stage_label(b.info.stage())
    );
    if let Some(n) = b.info.next {
        let when = match n.at {
            Some(t) if t > now => copy::when(t, now, tz),
            _ => copy::due_now().to_string(),
        };
        let more = format!(" \u{b7} {} {when}", copy::step_phrase(n.step));
        if label.chars().count() + more.chars().count() <= r.width as usize {
            label.push_str(&more);
        } else {
            label = format!(" {} {when}", copy::step_phrase(n.step));
        }
    }
    let y = r.y + r.height - 1;
    Clear.render(Rect::new(r.x, y, r.width, 1), buf);
    buf.set_stringn(r.x, y, label, r.width as usize, th.accent);
}

fn scene_and_panel(area: Rect, bp: Breakpoint) -> (Rect, Option<Rect>, Rect) {
    let hints_h = if bp >= Breakpoint::Comfortable { 2 } else { 1 };
    let body = Rect::new(
        area.x,
        area.y,
        area.width,
        area.height.saturating_sub(hints_h),
    );
    let hints = Rect::new(area.x, area.y + body.height, area.width, hints_h);
    if bp == Breakpoint::Porthole {
        return (body, None, hints);
    }
    let panel_w = match bp {
        Breakpoint::Compact => 34,
        Breakpoint::Comfortable => (area.width * 2 / 5).max(38),
        _ => (area.width * 2 / 5).clamp(46, 60),
    };
    let scene = Rect::new(body.x, body.y, body.width - panel_w, body.height);
    let panel = Rect::new(body.x + scene.width, body.y, panel_w, body.height);
    (scene, Some(panel), hints)
}

fn panel_block<'a>(th: &Theme, title: &'a str) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(th.border)
        .title(Span::styled(format!(" {title} "), th.title))
}

/// A meter as cells: `▰▰▰▱▱`, `fill` of the way to `v`.
fn meter_spans(v: f32, fill: f32, width: usize, th: &Theme) -> Vec<Span<'static>> {
    let shown = v.clamp(0.0, 1.0) * fill.clamp(0.0, 1.0);
    let n = ((shown * width as f32).round() as usize).min(width);
    vec![
        Span::styled("\u{25b0}".repeat(n), th.accent),
        Span::styled("\u{25b1}".repeat(width - n), th.dim),
    ]
}

/// A label short enough for a narrow panel.
fn short_label(l: &str) -> &str {
    match l {
        copy::LABEL_SPRING => "Spring",
        copy::LABEL_SOUR => "Sour",
        other => other,
    }
}

/// The recipe in grams, short enough for a side panel.
pub fn recipe_lines(r: &Recipe) -> Vec<String> {
    let mut v = vec![
        format!(
            "{:>4.0} g flour ({})",
            r.flour_g,
            copy::flour_label(&r.flour)
        ),
        format!("{:>4.0} g water   {:.0} %", r.water_g, r.hydration_pct()),
        format!("{:>4.0} g levain  {:.0} %", r.levain_g, r.levain_pct()),
        format!("{:>4.0} g salt    {:.0} %", r.salt_g, r.salt_pct()),
    ];
    if let Some(b) = r.build {
        v.push(String::new());
        v.push(format!(
            "Levain: {:.0} g starter + {:.0} g flour + {:.0} g water",
            b.starter_g, b.flour_g, b.water_g
        ));
    }
    v.push(String::new());
    v.push("Dutch oven at 250 C: 20 min lid on, about 20 more lid off.".to_string());
    v.push("starter bake --recipe prints the full timeline.".to_string());
    v
}

// ----------------------------------------------------------------- bake screen

pub fn draw_bake(app: &mut App, area: Rect, buf: &mut Buffer, th: &Theme, env: &SceneEnv) {
    let bp = breakpoint(area.width, area.height);
    let (scene, panel, hints) = scene_and_panel(area, bp);
    let caps = app.caps;
    let anim_t = app.anim_t;
    let tz = app.store.time_zone().clone();
    let note = app.note.as_ref().map(|n| n.text.clone());
    let confirm = matches!(app.overlay, Some(Overlay::Confirm(Confirm::Abandon)));
    let (panel_kind, sel) = match &app.screen {
        Screen::Bake(b) => (b.panel, b.sel),
        _ => return,
    };
    let Some(live) = app.live.as_mut() else {
        return;
    };
    let name = live.report.file.name.clone();
    let Some(b) = live.bake.as_mut() else {
        return;
    };
    let preview = b.preview.as_ref().map(|(_, l)| l);
    let shot = BakeShot::Dough {
        dough: &b.info.obs,
        loaf: preview,
        seed: b.info.file.bake.seed,
        time: anim_t as f32,
    };
    if bp != Breakpoint::Porthole {
        b.view.render(&shot, env, &caps, scene, buf);
    }
    if confirm {
        caption(buf, scene, th, copy::CONFIRM_ABANDON, th.warm);
    }
    let info = &b.info;
    let now = info.now();
    let opts = choices(info);

    let mut lines: Vec<Line> = Vec::new();
    let r = match panel {
        Some(p) => p,
        None => scene,
    };
    let title = copy::dough_title(&name);
    let block = panel_block(th, &title);
    let inner = block.inner(r);
    Clear.render(r, buf);
    block.render(r, buf);
    let w = inner.width.saturating_sub(2).max(8) as usize;
    lines.push(Line::styled(
        format!(
            " {} \u{b7} {} in",
            copy::bake_stage_label(info.stage()),
            dur(info.obs.stage_hours as f64 * 3600.0)
        ),
        th.calm,
    ));
    lines.push(Line::raw(""));
    for part in wrap(&info.glance(), w) {
        lines.push(Line::styled(format!(" {part}"), th.text));
    }
    let o = &info.obs;
    if matches!(
        info.stage(),
        BakeStage::OvenLidOn | BakeStage::OvenLidOff | BakeStage::Cooling
    ) {
        let mut spans = vec![Span::styled(format!(" {:<8}", copy::LABEL_CRUST), th.dim)];
        spans.extend(meter_spans(o.crust_colour, 1.0, 10, th));
        spans.push(Span::styled(
            format!(" {}", copy::crust_word(o.crust_colour)),
            th.text,
        ));
        lines.push(Line::from(spans));
        if let Some(oven) = info.file.bake.times.oven_at {
            let mins = (now.as_second() - oven.as_second()) as f64 / 60.0;
            if info.stage() != BakeStage::Cooling {
                lines.push(Line::styled(
                    format!(" {:<8}{:.0} min in", "Oven", mins.max(0.0)),
                    th.dim,
                ));
            }
        }
    } else if info.stage() != BakeStage::Levain && info.stage() != BakeStage::Autolyse {
        let mut spans = vec![Span::styled(format!(" {:<8}", "Rise"), th.dim)];
        spans.extend(meter_spans(((o.rise - 1.0) / 1.2).max(0.0), 1.0, 10, th));
        spans.push(Span::styled(
            format!(" {:.0} %", ((o.rise - 1.0) * 100.0).max(0.0)),
            th.text,
        ));
        lines.push(Line::from(spans));
    }
    if let Some(p) = info.poke {
        lines.push(Line::raw(""));
        for part in wrap(&format!("{}: {}.", copy::POKE_TITLE, copy::poke_line(p)), w) {
            lines.push(Line::styled(format!(" {part}"), th.accent));
        }
    }
    if let Some(n) = info.next {
        lines.push(Line::raw(""));
        let when = match n.at {
            Some(t) if t > now => copy::when(t, now, &tz),
            _ => copy::due_now().to_string(),
        };
        let mut s = format!(
            "{}: {}, {when}",
            copy::LABEL_NEXT,
            copy::step_phrase(n.step)
        );
        if let Some(p) = n.past.filter(|p| *p > now) {
            s.push_str(&format!("; past its best {}", copy::when(p, now, &tz)));
        }
        for part in wrap(&s, w) {
            lines.push(Line::styled(
                format!(" {part}"),
                if n.due(now) { th.title } else { th.text },
            ));
        }
    }
    lines.push(Line::raw(""));
    match panel_kind {
        BakePanel::Steps => {
            for (i, c) in opts.iter().enumerate() {
                let selected = i == sel.min(opts.len().saturating_sub(1));
                lines.push(Line::from(vec![
                    Span::styled(
                        format!(" {} {} ", if selected { ">" } else { " " }, i + 1),
                        th.key,
                    ),
                    Span::styled(
                        c.label.clone(),
                        if selected { th.selected } else { th.text },
                    ),
                ]));
            }
        }
        BakePanel::Recipe => {
            lines.push(Line::styled(format!(" {}", copy::RECIPE_TITLE), th.title));
            for l in recipe_lines(&info.file.bake.recipe) {
                for part in wrap(&l, w) {
                    lines.push(Line::styled(format!(" {part}"), th.text));
                }
            }
        }
    }
    let used = lines.len() as u16;
    Paragraph::new(lines).render(inner, buf);
    if let Some(n) = note {
        let parts = wrap(&n, w);
        let rows = parts.len().min(3) as u16;
        let top = (inner.y + inner.height).saturating_sub(rows);
        if top > inner.y + used {
            for (i, part) in parts.into_iter().take(3).enumerate() {
                buf.set_stringn(inner.x + 1, top + i as u16, part, w, th.accent);
            }
        }
    }
    buf.set_stringn(
        hints.x + 1,
        hints.y,
        copy::BAKE_SCREEN_HELP,
        hints.width.saturating_sub(2) as usize,
        th.dim,
    );
}

// ----------------------------------------------------------------- verdict

/// The verdict panel's lines at `e` seconds into the reveal.
fn verdict_lines(
    l: &Loaf,
    number: u32,
    e: f64,
    w: usize,
    th: &Theme,
    tz: &TimeZone,
) -> Vec<Line<'static>> {
    let a = &l.attrs;
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::styled(
        format!(" {}", copy::verdict_title(&l.starter.name, number)),
        th.title,
    ));
    let baked = copy::baked_line(
        &copy::date(
            Timestamp::from_second(l.baked_at_unix).unwrap_or(Timestamp::UNIX_EPOCH),
            tz,
        ),
        l.starter.age_days,
        &l.starter.keeper,
    );
    for part in wrap(&baked, w) {
        lines.push(Line::styled(format!(" {part}"), th.dim));
    }
    lines.push(Line::raw(""));
    let words_at = VerdictView::words_at();
    if e < words_at {
        let t = if e < KNIFE_WAIT { copy::SLICE_WAIT } else { "" };
        lines.push(Line::styled(format!(" {t}"), th.accent));
        return lines;
    }
    let mut crust = copy::crust_word(a.crust_colour).to_string();
    if a.blisters > 0.35 {
        crust.push_str(", blistered");
    }
    let meters: [(&str, f32, String); 6] = [
        (
            copy::LABEL_SPRING,
            a.spring,
            copy::spring_word(a.spring).into(),
        ),
        (copy::LABEL_EAR, a.ear, copy::ear_word(a.ear).into()),
        (
            copy::LABEL_CRUMB,
            a.crumb_open,
            copy::crumb_word(a.crumb_type).into(),
        ),
        (copy::LABEL_CRUST, a.crust_colour, crust),
        (copy::LABEL_SOUR, a.sour, copy::sour_word(a.sour).into()),
        (copy::LABEL_DEPTH, a.depth, copy::depth_word(a.depth).into()),
    ];
    let bar = if w >= 40 { 10 } else { 6 };
    let lw = if w >= 40 { 12 } else { 8 };
    for (i, (label, v, words)) in meters.iter().enumerate() {
        let start = words_at + i as f64 * METER_SECS;
        if e < start {
            break;
        }
        let fill = ((e - start) / METER_SECS) as f32;
        let label = if lw < 12 { short_label(label) } else { label };
        let mut spans = vec![Span::styled(format!(" {label:<lw$}"), th.dim)];
        spans.extend(meter_spans(*v, fill, bar, th));
        let room = w.saturating_sub(lw + 2 + bar);
        let words: String = words.chars().take(room).collect();
        spans.push(Span::styled(format!(" {words}"), th.text));
        lines.push(Line::from(spans));
    }
    let meters_done = words_at + METER_SECS * meters.len() as f64;
    if e >= meters_done {
        lines.push(Line::from(vec![
            Span::styled(format!(" {:<lw$}", copy::LABEL_PROOF), th.dim),
            Span::styled(copy::proof_word(a.proof).to_string(), th.text),
        ]));
        lines.push(Line::raw(""));
    }
    let mut t = meters_done;
    if !l.causes.is_empty() && e >= t {
        lines.push(Line::styled(format!(" {}", copy::LABEL_WHY), th.dim));
    }
    for c in &l.causes {
        if e < t {
            break;
        }
        for (j, part) in wrap(&c.text, w.saturating_sub(2)).into_iter().enumerate() {
            let lead = if j == 0 { "\u{b7} " } else { "  " };
            lines.push(Line::styled(format!(" {lead}{part}"), th.text));
        }
        t += CAUSE_SECS;
    }
    if e >= t {
        let n = (((e - t) / NOTE_LETTER) as usize).min(l.tasting_note.chars().count());
        let shown: String = l.tasting_note.chars().take(n).collect();
        lines.push(Line::raw(""));
        lines.push(Line::styled(format!(" {}", copy::LABEL_TASTING), th.dim));
        for part in wrap(&format!("\u{201c}{shown}\u{201d}"), w) {
            lines.push(Line::styled(
                format!(" {part}"),
                th.accent.add_modifier(Modifier::ITALIC),
            ));
        }
    }
    lines
}

pub fn draw_verdict(app: &mut App, area: Rect, buf: &mut Buffer, th: &Theme, env: &SceneEnv) {
    let bp = breakpoint(area.width, area.height);
    let (full_scene, full_panel, hints) = scene_and_panel(area, bp);
    let caps = app.caps;
    let anim_t = app.anim_t;
    let tz = app.store.time_zone().clone();
    let note = app.note.as_ref().map(|n| n.text.clone());
    let Screen::Verdict(v) = &mut app.screen else {
        return;
    };
    let e = anim_t - v.t0;
    let loaf = v.doc.body.loaf.clone();
    let number = v.doc.body.number;
    // The reveal has the whole width; the verdict slides in once it is cut.
    let slide_from = KNIFE_WAIT + SLICE_SECS;
    let k = ((e - slide_from) / (VerdictView::words_at() - slide_from)).clamp(0.0, 1.0);
    let k = k * k * (3.0 - 2.0 * k);
    let (scene, panel) = match full_panel {
        Some(p) => {
            let w = (p.width as f64 * k).round() as u16;
            let scene = Rect::new(
                full_scene.x,
                full_scene.y,
                full_scene.width + p.width - w,
                full_scene.height,
            );
            let panel = (w >= 12).then(|| Rect::new(p.x + p.width - w, p.y, w, p.height));
            (scene, panel)
        }
        None => (full_scene, None),
    };
    // The knife waits a beat over the whole loaf, then sweeps; the crumb holds.
    let shot = if e < KNIFE_WAIT {
        BakeShot::Slice(&loaf, 0.0)
    } else if e < KNIFE_WAIT + SLICE_SECS {
        BakeShot::Slice(&loaf, ((e - KNIFE_WAIT) / SLICE_SECS) as f32)
    } else {
        BakeShot::Crumb(&loaf)
    };
    if bp != Breakpoint::Porthole {
        v.view.render(&shot, env, &caps, scene, buf);
    }
    if bp != Breakpoint::Porthole && e < slide_from {
        // The loaf's name over the picture while the knife does its work.
        let t = copy::verdict_title(&loaf.starter.name, number);
        let w = t.chars().count() as u16 + 2;
        if scene.width > w {
            let x = scene.x + (scene.width - w) / 2;
            Clear.render(Rect::new(x, scene.y + 1, w, 1), buf);
            buf.set_string(x + 1, scene.y + 1, t, th.title);
        }
        if e < KNIFE_WAIT {
            caption(buf, scene, th, copy::SLICE_WAIT, th.accent);
        }
    }
    let r = match (panel, bp) {
        (Some(p), _) => p,
        (None, Breakpoint::Porthole) => scene,
        (None, _) => Rect::default(),
    };
    if !r.is_empty() {
        Clear.render(r, buf);
        let block = panel_block(th, copy::VERDICT_TITLE);
        let inner = block.inner(r);
        block.render(r, buf);
        let w = inner.width.saturating_sub(2).max(8) as usize;
        let mut lines = verdict_lines(&loaf, number, e, w, th, &tz);
        if v.finished(anim_t) {
            lines.push(Line::raw(""));
            lines.push(Line::styled(
                format!(" {} {}", copy::LABEL_CODE, v.doc.body.code),
                th.dim,
            ));
        }
        // The title stays. While the words arrive the newest stay in view;
        // once all are there it shows from the top and up/down scroll.
        let h = inner.height as usize;
        let head = lines.len().min(3);
        let body: Vec<Line> = lines.split_off(head);
        let room = h.saturating_sub(head);
        let max = body.len().saturating_sub(room);
        let skip = if v.finished(anim_t) {
            v.scroll.min(max)
        } else {
            max
        };
        if v.finished(anim_t) && max > 0 && room > 1 {
            let more = body.len() > skip + room;
            lines.extend(body.into_iter().skip(skip).take(room - 1));
            lines.push(Line::styled(
                if more {
                    " \u{2193} more: up/down"
                } else {
                    " \u{2191} up/down"
                },
                th.dim,
            ));
        } else {
            lines.extend(body.into_iter().skip(skip));
        }
        Paragraph::new(lines).render(inner, buf);
    }
    let help = match note {
        Some(n) => n,
        None => copy::VERDICT_HELP.to_string(),
    };
    buf.set_stringn(
        hints.x + 1,
        hints.y,
        help,
        hints.width.saturating_sub(2) as usize,
        th.dim,
    );
}

// ----------------------------------------------------------------- breadbox

pub fn draw_breadbox(app: &mut App, area: Rect, buf: &mut Buffer, th: &Theme, env: &SceneEnv) {
    let caps = app.caps;
    let anim_t = app.anim_t;
    let tz = app.store.time_zone().clone();
    let note = app.note.as_ref().map(|n| n.text.clone());
    let Screen::Breadbox(b) = &mut app.screen else {
        return;
    };
    let inner = screen_frame(area, buf, th, copy::BREADBOX_TITLE, copy::BREADBOX_HELP);
    if b.loaves.is_empty() {
        let w = inner.width.saturating_sub(2) as usize;
        let lines: Vec<Line> = wrap(copy::BREADBOX_EMPTY, w)
            .into_iter()
            .map(|p| Line::styled(format!(" {p}"), th.dim))
            .collect();
        Paragraph::new(lines).render(inner, buf);
        return;
    }
    let sel = b.sel.min(b.loaves.len() - 1);
    // The list down the left.
    let list_w = if inner.width >= 120 { 34 } else { 26 }.min(inner.width / 3);
    let mut lines: Vec<Line> = Vec::new();
    for (i, d) in b.loaves.iter().enumerate() {
        let selected = i == sel;
        let date = copy::date(
            Timestamp::from_second(d.body.loaf.baked_at_unix).unwrap_or(Timestamp::UNIX_EPOCH),
            &tz,
        );
        let name: String = d
            .body
            .starter_name
            .chars()
            .take(list_w.saturating_sub(8) as usize)
            .collect();
        lines.push(Line::from(vec![
            Span::styled(if selected { " > " } else { "   " }, th.key),
            Span::styled(
                format!("#{} {name}", d.body.number),
                if selected { th.selected } else { th.title },
            ),
        ]));
        lines.push(Line::styled(format!("     {date}"), th.dim));
    }
    let lh = inner.height as usize;
    let skip = (sel * 2 + 2).saturating_sub(lh);
    let shown: Vec<Line> = lines.into_iter().skip(skip).collect();
    Paragraph::new(shown).render(Rect::new(inner.x, inner.y, list_w, inner.height), buf);

    // The picture and the words for the selected loaf.
    let right = Rect::new(
        inner.x + list_w + 1,
        inner.y,
        inner.width.saturating_sub(list_w + 1),
        inner.height,
    );
    let d = b.loaves[sel].clone();
    let l = &d.body.loaf;
    let wide = right.width >= 90;
    let (pic, words) = if wide {
        let pw = right.width * 11 / 20;
        (
            Rect::new(right.x, right.y, pw, right.height),
            Rect::new(
                right.x + pw + 1,
                right.y,
                right.width - pw - 1,
                right.height,
            ),
        )
    } else {
        let ph = (right.height * 9 / 20).max(6);
        (
            Rect::new(right.x, right.y, right.width, ph),
            Rect::new(right.x, right.y + ph, right.width, right.height - ph),
        )
    };
    let shot = if b.crumb {
        BakeShot::Crumb(l)
    } else {
        BakeShot::Rotating(l, (anim_t * 0.6) as f32)
    };
    b.view.render(&shot, env, &caps, pic, buf);
    let w = words.width.saturating_sub(2).max(8) as usize;
    let a = &l.attrs;
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::styled(
        format!(
            " {}",
            copy::verdict_title(&d.body.starter_name, d.body.number)
        ),
        th.title,
    ));
    let baked = copy::baked_line(
        &copy::date(
            Timestamp::from_second(l.baked_at_unix).unwrap_or(Timestamp::UNIX_EPOCH),
            &tz,
        ),
        l.starter.age_days,
        &l.starter.keeper,
    );
    for part in wrap(&baked, w) {
        lines.push(Line::styled(format!(" {part}"), th.dim));
    }
    let bar = if w >= 40 { 10 } else { 6 };
    let mut crust = copy::crust_word(a.crust_colour).to_string();
    if a.blisters > 0.35 {
        crust.push_str(", blistered");
    }
    for (label, v, words) in [
        (
            copy::LABEL_SPRING,
            a.spring,
            copy::spring_word(a.spring).to_string(),
        ),
        (copy::LABEL_EAR, a.ear, copy::ear_word(a.ear).to_string()),
        (
            copy::LABEL_CRUMB,
            a.crumb_open,
            copy::crumb_word(a.crumb_type).to_string(),
        ),
        (copy::LABEL_CRUST, a.crust_colour, crust),
    ] {
        let mut spans = vec![Span::styled(format!(" {label:<12}"), th.dim)];
        spans.extend(meter_spans(v, 1.0, bar, th));
        let words: String = words.chars().take(w.saturating_sub(14 + bar)).collect();
        spans.push(Span::styled(format!(" {words}"), th.text));
        lines.push(Line::from(spans));
    }
    lines.push(Line::raw(""));
    for c in l.causes.iter().take(4) {
        for (j, part) in wrap(&c.text, w.saturating_sub(2)).into_iter().enumerate() {
            let lead = if j == 0 { "\u{b7} " } else { "  " };
            lines.push(Line::styled(format!(" {lead}{part}"), th.text));
        }
    }
    lines.push(Line::raw(""));
    for part in wrap(&format!("\u{201c}{}\u{201d}", l.tasting_note), w) {
        lines.push(Line::styled(
            format!(" {part}"),
            th.accent.add_modifier(Modifier::ITALIC),
        ));
    }
    if let Some(n) = note {
        lines.push(Line::raw(""));
        for part in wrap(&n, w) {
            lines.push(Line::styled(format!(" {part}"), th.accent));
        }
    }
    Paragraph::new(lines).render(words, buf);
}
