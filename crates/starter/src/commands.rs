//! The headless commands (05-cli-and-data §1–2). Each returns a `Reply` (or a
//! `CliError`); `output::Printer` turns that into text, prose or JSON and an
//! exit code. Nothing here needs a TTY and nothing prompts.

use jiff::civil::Time;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use sourdough_sim::{Action, FlourMix, Observed, Outcome, Place, Refusal};
use sourdough_store::{
    ActResult, Actor, Config, KitchenConfig, KitchenMode, NoopReason, StarterFile, Store,
};

use crate::cli::{AgentCmd, AgentTool, Command, FeedArgs, FlourArg, Global, JournalCmd, SyncArgs};
use crate::clock::Clock;
use crate::copy;
use crate::output::{CliError, Mode, Paint, Reply, exit};
use crate::recipe::{self, Recipe};
use crate::report::{Report, ts};

/// The keeper's guide, shipped inside the binary (06 §3).
pub const AGENTS_GUIDE: &str = include_str!("../../../agents/AGENTS.md");

/// At most one hint per starter in this window (06 §3).
pub const HINT_EVERY: SignedDuration = SignedDuration::from_hours(6);

pub struct Ctx {
    pub store: Store,
    pub actor: Actor,
    pub global: Global,
    pub mode: Mode,
    pub paint: Paint,
    pub clock: Box<dyn Clock>,
}

impl Ctx {
    pub fn now(&self) -> Timestamp {
        self.clock.now()
    }

    pub fn tz(&self) -> &TimeZone {
        self.store.time_zone()
    }

    /// `--starter`, or the actor's active starter.
    pub fn target_id(&self) -> Result<String, CliError> {
        if let Some(name) = &self.global.starter {
            return Ok(self.store.resolve(name)?);
        }
        match self.store.active_id(&self.actor)? {
            Some(id) => Ok(id),
            None => Err(CliError::from(sourdough_store::StoreError::NotFound {
                what: "starter",
                name: String::new(),
            })),
        }
    }

    pub fn report(&self, file: StarterFile, now: Timestamp) -> Report {
        let events = self.store.events(&file.id).unwrap_or_default();
        Report::new(file, now, Some(&events), self.tz())
    }

    fn load_report(&self) -> Result<Report, CliError> {
        let id = self.target_id()?;
        self.load_report_for(&id)
    }

    pub fn load_report_for(&self, id: &str) -> Result<Report, CliError> {
        let now = self.now();
        let file = self.store.load(id, now)?;
        Ok(self.report(file, now))
    }
}

pub fn run(ctx: &Ctx, cmd: &Command) -> Result<Reply, CliError> {
    match cmd {
        Command::New { name, flour } => new(ctx, name.as_deref(), *flour),
        Command::Status { debug } => status(ctx, *debug),
        Command::Feed(args) => feed(ctx, args),
        Command::Stir => act_simple(ctx, Action::Stir, |r| copy::stirred(&r.file.name)),
        Command::Discard { keep, yes } => discard(ctx, *keep, *yes),
        Command::Pour => act_simple(ctx, Action::PourHooch, |r| copy::poured(&r.file.name)),
        Command::Fridge => act_simple(ctx, Action::Move { to: Place::Fridge }, |r| {
            copy::moved(&r.file.name, sourdough_sim::Storage::Fridge)
        }),
        Command::Counter => act_simple(ctx, Action::Move { to: Place::Counter }, |r| {
            copy::moved(&r.file.name, sourdough_sim::Storage::Counter)
        }),
        Command::Dry => dry(ctx),
        Command::Revive { from_flakes } => revive(ctx, from_flakes),
        Command::Sync(args) => sync(ctx, args),
        Command::Kitchen { temp, day, night } => kitchen(ctx, *temp, *day, *night),
        Command::Name { name } => rename(ctx, name),
        Command::List => list(ctx),
        Command::Switch { name } => switch(ctx, name),
        Command::Gift { from } => gift(ctx, from.as_deref()),
        Command::Adopt { code, name } => adopt(ctx, code, name.as_deref()),
        Command::Journal { action, limit } => match action {
            None => journal(ctx, *limit),
            Some(JournalCmd::Add { text }) => journal_add(ctx, text),
        },
        Command::Memorial { bury, epitaph, yes } => memorial(ctx, *bury, epitaph.as_deref(), *yes),
        Command::Bake(args) => crate::bakecmd::run(ctx, args),
        Command::Breadbox { limit } => crate::loafcmd::breadbox(ctx, *limit),
        Command::Card(args) => crate::loafcmd::card(ctx, args),
        Command::Loaf { code } => crate::loafcmd::loaf(ctx, code),
        Command::Agent { cmd } => match cmd {
            AgentCmd::Hint { for_tool } => Ok(hook_shaped(agent_hint(ctx), *for_tool)),
            AgentCmd::Guide => Ok(Reply::new()
                .say(AGENTS_GUIDE)
                .field("guide", json!(AGENTS_GUIDE))),
            AgentCmd::Setup {
                tool,
                install,
                yes,
                name,
            } => crate::agentsetup::setup(*tool, name.as_deref(), *install, *yes),
            AgentCmd::On => agents_switch(ctx, true),
            AgentCmd::Off => agents_switch(ctx, false),
        },
        Command::Schema => {
            let s = crate::schema::schema();
            let pretty = serde_json::to_string_pretty(&s).unwrap_or_default();
            Ok(Reply::new().say(pretty).field("schemas", s))
        }
        // Handled before dispatch: they write their own output.
        Command::Prompt(_)
        | Command::Completions { .. }
        | Command::Doctor
        | Command::Timelapse(_) => Err(CliError::usage("not a headless reply command")),
    }
}

// ----------------------------------------------------------------- status

/// Default-mode status: a header, the colony's line of the day, then the prose.
pub fn status_human(r: &Report, tz: &TimeZone, paint: Paint) -> String {
    let mut out = String::new();
    let head = format!(
        "{}  {}",
        paint.bold(r.name()),
        paint.dim(&format!(
            "{} \u{b7} {} \u{b7} {} ({})",
            copy::day_n(r.age_days()),
            copy::storage_word(r.obs.storage),
            copy::phase_label(r.obs.phase),
            copy::mood_label(r.obs.mood)
        ))
    );
    out.push_str(&head);
    out.push('\n');
    let day = r.age_days().floor() as i64;
    let quip = copy::quip(r.obs.phase, r.file.starter.genome.seed, day);
    out.push_str(&paint.accent(&format!("  \u{201c}{quip}\u{201d}")));
    out.push('\n');
    let prose = r.describe(Some(tz));
    for line in prose.lines().skip(1) {
        out.push_str(line);
        out.push('\n');
    }
    if !r.is_dead() {
        let danger = match r.next_danger() {
            Some((k, t)) => copy::danger(k, &copy::when_dated(t, tz)),
            None => copy::DANGER_NONE.to_string(),
        };
        out.push_str(&paint.dim(&format!("{}: {danger}.", copy::LABEL_DANGER)));
        out.push('\n');
    }
    out
}

fn status(ctx: &Ctx, debug: bool) -> Result<Reply, CliError> {
    let r = ctx.load_report()?;
    let tz = ctx.tz();
    let mut reply = Reply::new().fields(r.fields(Some(tz)));
    if debug {
        reply = reply.field("debug", r.debug_json());
    }
    reply.text = r.describe(Some(tz));
    reply.human = status_human(&r, tz, ctx.paint);
    // A dough in progress is part of the picture.
    if let Ok(Some(bf)) = ctx.store.bake(&r.file.id, ctx.now()) {
        let info = crate::bakeinfo::BakeInfo::new(bf);
        let (human, text) = crate::bakecmd::bake_words(&info, tz, ctx.paint);
        reply.text.push_str(&format!("\n{text}"));
        reply.human.push_str(&format!("\n{human}"));
        reply = reply.field("bake", info.json());
    }
    if let Some((from, at, text)) = handoff(ctx, &r) {
        let line = copy::handoff_note(&from, &copy::date(at, tz), &text);
        reply.text.push_str(&format!("\n{line}"));
        reply
            .human
            .push_str(&format!("\n{}", ctx.paint.accent(&line)));
        reply = reply.field("handoff", json!({"from": from, "at": ts(at), "text": text}));
    }
    if r.is_dead() {
        reply.error = Some(CliError::problem(exit::DEAD, copy::dead(r.name())));
    }
    Ok(reply)
}

/// The hand-off note (06 §5): the first time an agent looks at a starter it
/// has never tended, the previous agent keeper's last journal entry.
fn handoff(ctx: &Ctx, r: &Report) -> Option<(String, Timestamp, String)> {
    if !ctx.actor.is_agent() || r.file.handed_off.contains(&ctx.actor) {
        return None;
    }
    let events = ctx.store.events(&r.file.id).ok()?;
    if events.iter().any(|e| e.actor == ctx.actor) {
        return None;
    }
    let last = events.iter().rev().find_map(|e| match &e.event {
        sourdough_store::EventKind::Journal { text } if e.actor.is_agent() => {
            Some((e.actor.to_string(), e.at, text.clone()))
        }
        _ => None,
    })?;
    // Shown once: if it cannot be recorded, it is not shown either.
    ctx.store.mark_handed_off(&r.file.id, &ctx.actor).ok()?;
    Some(last)
}

/// An action's reply: its own line, then the resulting state (05 §1.3).
fn echo(ctx: &Ctx, r: &Report, line: String) -> Reply {
    let tz = ctx.tz();
    let mut reply = Reply::new().fields(r.fields(Some(tz)));
    reply.text = format!("{line}\n{}", r.describe(Some(tz)));
    let short: Vec<String> = r
        .describe(Some(tz))
        .lines()
        .skip(1)
        .take(1)
        .map(String::from)
        .collect();
    reply.human = format!("{line}\n{}", ctx.paint.dim(&short.join(" ")));
    reply
}

// ----------------------------------------------------------------- actions

fn act(ctx: &Ctx, action: Action, line: impl Fn(&ActResult) -> String) -> Result<Reply, CliError> {
    let id = ctx.target_id()?;
    let now = ctx.now();
    let res = ctx.store.act(&id, &ctx.actor, action.clone(), now)?;
    let report = ctx.report(res.file.clone(), now);
    let name = res.file.name.clone();
    let mut reply = match &res.outcome {
        Outcome::Dead => {
            let mut r = echo(ctx, &report, copy::dead(&name).message);
            r.error = Some(CliError::problem(exit::DEAD, copy::dead(&name)));
            return Ok(r.field("action", action_json(&action, &res)));
        }
        Outcome::Refused {
            reason: Refusal::AlreadyThere,
        } => {
            echo(ctx, &report, copy::already_there(&name, report.obs.storage)).noop("already_there")
        }
        Outcome::Refused { reason } => {
            let p = copy::refusal(*reason, &name, res.file.starter.state.mass_g);
            let mut r = echo(ctx, &report, p.message.clone());
            r.error = Some(CliError::problem(exit::NOT_POSSIBLE, p));
            r
        }
        Outcome::AlreadyFed { fed_at } => echo(
            ctx,
            &report,
            copy::already_fed(&name, now.as_second() - fed_at.as_second()),
        )
        .noop("already_fed"),
        _ => echo(ctx, &report, line(&res)),
    };
    if res.noop == Some(NoopReason::AlreadyFed) && reply.noop.is_none() {
        reply = reply.noop("already_fed");
    }
    Ok(reply.field("action", action_json(&action, &res)))
}

fn act_simple(
    ctx: &Ctx,
    action: Action,
    line: impl Fn(&ActResult) -> String,
) -> Result<Reply, CliError> {
    act(ctx, action, line)
}

fn action_json(action: &Action, res: &ActResult) -> Value {
    json!({
        "request": action,
        "outcome": res.outcome,
        "seq": res.seq,
    })
}

/// The recipe a `feed` will use: the last one, with any flags applied on top.
pub fn feed_recipe(file: &StarterFile, last: Recipe, args: &FeedArgs) -> Result<Recipe, CliError> {
    let mut r = last;
    if let Some(k) = args.keep {
        r.keep_g = k;
    }
    if let Some(s) = &args.ratio {
        let ratio = recipe::parse_ratio(s).map_err(CliError::usage)?;
        r = r.with_ratio(ratio);
    }
    if let Some(f) = args.flour {
        r.flour_g = f;
    }
    if let Some(w) = args.water {
        r.water_g = w;
    }
    if let Some(b) = &args.blend {
        let base = if r.flour.white > 0.99 || r.flour.wholemeal > 0.99 || r.flour.rye > 0.99 {
            r.flour
        } else {
            file.starter.genome.birth_flour
        };
        r.flour = recipe::parse_blend(b, base).map_err(CliError::usage)?;
    }
    Ok(r)
}

fn feed(ctx: &Ctx, args: &FeedArgs) -> Result<Reply, CliError> {
    // Bad flags are a usage error whatever state the save is in.
    if let Some(s) = &args.ratio {
        recipe::parse_ratio(s).map_err(CliError::usage)?;
    }
    if let Some(b) = &args.blend {
        recipe::parse_blend(b, FlourMix::WHITE).map_err(CliError::usage)?;
    }
    let id = ctx.target_id()?;
    let file = ctx.store.load(&id, ctx.now())?;
    let events = ctx.store.events(&id).unwrap_or_default();
    let last = Recipe::last_or_default(&file, &events);
    let r = feed_recipe(&file, last, args)?;
    let reply = act(ctx, r.action(), |res| match &res.outcome {
        Outcome::Fed { discarded_g, .. } => copy::fed(
            &res.file.name,
            &r.grams_label(),
            &r.ratio_label(),
            *discarded_g,
        ),
        _ => String::new(),
    })?;
    Ok(reply.field(
        "recipe",
        json!({
            "keep_g": r.keep_g, "flour_g": r.flour_g, "water_g": r.water_g,
            "flour": copy::flour_label(&r.flour), "ratio": r.ratio_label(),
            "hydration_pct": (r.hydration_pct() * 10.0).round() / 10.0,
        }),
    ))
}

fn discard(ctx: &Ctx, keep: Option<f64>, yes: bool) -> Result<Reply, CliError> {
    let keep = match keep {
        Some(k) => k,
        None => {
            let id = ctx.target_id()?;
            let file = ctx.store.load(&id, ctx.now())?;
            let events = ctx.store.events(&id).unwrap_or_default();
            Recipe::last_or_default(&file, &events).keep_g
        }
    };
    if keep <= 0.0 && !yes {
        return Err(CliError::problem(
            exit::USAGE,
            copy::discard_all_needs_yes(),
        ));
    }
    act(ctx, Action::Discard { keep_g: keep }, |r| {
        copy::discarded(&r.file.name, r.file.starter.state.mass_g)
    })
}

fn dry(ctx: &Ctx) -> Result<Reply, CliError> {
    let tz = ctx.tz().clone();
    let now = ctx.now();
    let reply = act(ctx, Action::Dry, |res| match &res.flakes {
        Some(f) => copy::drying(&res.file.name, &f.id, &copy::when(f.jar.ready_at, now, &tz)),
        None => String::new(),
    })?;
    Ok(reply)
}

fn sync(ctx: &Ctx, a: &SyncArgs) -> Result<Reply, CliError> {
    let observed = if let (Some(times), Some(hours)) = (a.rise, a.hours) {
        Observed::Rise {
            times,
            hours_after_feed: hours,
        }
    } else if a.no_rise {
        Observed::NoRise
    } else if a.hooch {
        Observed::Hooch
    } else {
        return Err(CliError::problem(exit::USAGE, copy::sync_needs_something()));
    };
    act(ctx, Action::Sync { observed }, |res| match &res.outcome {
        Outcome::Synced { vigour_change } => copy::synced(&res.file.name, *vigour_change),
        _ => String::new(),
    })
}

// ----------------------------------------------------------------- starters

fn flour_of(f: FlourArg) -> FlourMix {
    match f {
        FlourArg::White => FlourMix::WHITE,
        FlourArg::Wholewheat => FlourMix::WHOLEMEAL,
        FlourArg::Rye => FlourMix::RYE,
    }
}

fn new(ctx: &Ctx, name: Option<&str>, flour: FlourArg) -> Result<Reply, CliError> {
    let now = ctx.now();
    let flour = flour_of(flour);
    let name = match name {
        Some(n) => n.to_string(),
        None => copy::suggest_name(now.as_nanosecond() as u64 ^ fastseed()).to_string(),
    };
    let created = ctx.store.create(&ctx.actor, &name, flour, now)?;
    let file = ctx.store.load(&created.file.id, now)?;
    let report = ctx.report(file, now);
    if created.noop.is_some() {
        return Ok(echo(ctx, &report, copy::already_keeping(report.name())).noop("starter_limit"));
    }
    Ok(echo(ctx, &report, copy::created(report.name(), &flour)))
}

fn fastseed() -> u64 {
    std::process::id() as u64
}

fn revive(ctx: &Ctx, flake_id: &str) -> Result<Reply, CliError> {
    let now = ctx.now();
    let created = ctx.store.revive(flake_id.trim(), &ctx.actor, now)?;
    let file = ctx.store.load(&created.file.id, now)?;
    let report = ctx.report(file, now);
    if created.noop.is_some() {
        return Ok(echo(ctx, &report, copy::already_keeping(report.name())).noop("starter_limit"));
    }
    Ok(echo(ctx, &report, copy::revived(report.name())))
}

fn adopt(ctx: &Ctx, code: &str, name: Option<&str>) -> Result<Reply, CliError> {
    let now = ctx.now();
    let created = ctx.store.adopt(code, &ctx.actor, name, now)?;
    let file = ctx.store.load(&created.file.id, now)?;
    let parent = file.starter.genome.lineage.parent.clone();
    let report = ctx.report(file, now);
    if created.noop.is_some() {
        return Ok(echo(ctx, &report, copy::already_keeping(report.name())).noop("starter_limit"));
    }
    Ok(echo(
        ctx,
        &report,
        copy::adopted(report.name(), parent.as_deref()),
    ))
}

fn rename(ctx: &Ctx, new_name: &str) -> Result<Reply, CliError> {
    let id = ctx.target_id()?;
    let now = ctx.now();
    let before = ctx.store.load(&id, now)?.name;
    let file = ctx.store.rename(&id, &ctx.actor, new_name, now)?;
    let file = ctx.store.load(&file.id, now)?;
    let report = ctx.report(file, now);
    Ok(echo(ctx, &report, copy::renamed(&before, report.name())))
}

fn switch(ctx: &Ctx, name: &str) -> Result<Reply, CliError> {
    let now = ctx.now();
    let file = ctx.store.switch(&ctx.actor, name)?;
    let file = ctx.store.load(&file.id, now)?;
    let report = ctx.report(file, now);
    Ok(echo(ctx, &report, copy::switched(report.name())))
}

fn gift(ctx: &Ctx, from: Option<&str>) -> Result<Reply, CliError> {
    let id = ctx.target_id()?;
    let now = ctx.now();
    let code = ctx.store.gift(&id, &ctx.actor, from, now)?;
    let file = ctx.store.load(&id, now)?;
    let mut reply = Reply::new().field("code", json!(code));
    reply.human = format!("{}\n{}", ctx.paint.dim(&copy::gift_intro(&file.name)), code);
    reply.text = code;
    Ok(reply.field("starter", json!({"id": file.id, "name": file.name})))
}

fn list(ctx: &Ctx) -> Result<Reply, CliError> {
    let now = ctx.now();
    let active = ctx.store.active_id(&ctx.actor)?;
    let mut rows = Vec::new();
    let mut lines = Vec::new();
    for f in ctx.store.list()? {
        let file = ctx.store.load(&f.id, now)?;
        let r = Report::new(file, now, None, ctx.tz());
        let is_active = active.as_deref() == Some(r.file.id.as_str());
        rows.push(json!({
            "id": r.file.id,
            "name": r.file.name,
            "keeper": r.file.keeper.to_string(),
            "active": is_active,
            "age_days": r.age_days().max(0.0).floor() as i64,
            "storage": r.obs.storage,
            "phase": r.obs.phase,
            "due": r.due.care,
        }));
        let keeper = r
            .keeper_label()
            .map(|k| format!("  ({})", copy::kept_by_agent(&k)))
            .unwrap_or_default();
        lines.push(format!(
            "{} {}  {}, {}, {}{keeper}",
            if is_active { "*" } else { " " },
            r.file.name,
            copy::day_n(r.age_days()),
            copy::phase_label(r.obs.phase),
            copy::storage_label(r.obs.storage),
        ));
    }
    let flakes = ctx.store.flakes()?;
    let mut flake_rows = Vec::new();
    if !flakes.is_empty() {
        lines.push(String::new());
        lines.push(copy::flakes_heading().to_string());
        for f in &flakes {
            let ready = f.is_ready(now);
            flake_rows.push(json!({
                "id": f.id, "name": f.name, "keeper": f.keeper.to_string(),
                "ready": ready, "ready_at": ts(f.jar.ready_at),
            }));
            lines.push(if ready {
                format!("  {}", copy::flakes_ready(&f.id, &f.name))
            } else {
                format!(
                    "  {}",
                    copy::flakes_drying(&f.id, &f.name, &copy::when(f.jar.ready_at, now, ctx.tz()))
                )
            });
        }
    }
    let memorial = ctx.store.memorial()?.len();
    if rows.is_empty() && flake_rows.is_empty() {
        lines.push(copy::no_starters().to_string());
    }
    Ok(Reply::new()
        .say(lines.join("\n"))
        .field("starters", Value::Array(rows))
        .field("flakes", Value::Array(flake_rows))
        .field("memorial_count", json!(memorial)))
}

// ----------------------------------------------------------------- journal

fn journal(ctx: &Ctx, limit: usize) -> Result<Reply, CliError> {
    let id = ctx.target_id()?;
    let file = ctx.store.load(&id, ctx.now())?;
    let entries = ctx.store.journal(&id)?;
    let skip = entries.len().saturating_sub(limit);
    let shown = &entries[skip..];
    let rows: Vec<Value> = shown
        .iter()
        .map(
            |e| json!({"seq": e.seq, "at": ts(e.at), "actor": e.actor.to_string(), "text": e.text}),
        )
        .collect();
    let lines: Vec<String> = if shown.is_empty() {
        vec![copy::journal_empty(&file.name)]
    } else {
        shown
            .iter()
            .map(|e| format!("{}  {}  {}", copy::date(e.at, ctx.tz()), e.actor, e.text))
            .collect()
    };
    let mut reply = Reply::new()
        .field("starter", json!({"id": file.id, "name": file.name}))
        .field("entries", Value::Array(rows));
    reply.text = lines.join("\n");
    reply.human = if shown.is_empty() {
        lines.join("\n")
    } else {
        shown
            .iter()
            .map(|e| {
                format!(
                    "{}  {}  {}",
                    ctx.paint.dim(&copy::clock(e.at, ctx.tz())),
                    ctx.paint.accent(&e.actor.to_string()),
                    e.text
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok(reply)
}

fn journal_add(ctx: &Ctx, text: &str) -> Result<Reply, CliError> {
    let id = ctx.target_id()?;
    let now = ctx.now();
    let res = ctx.store.journal_add(&id, &ctx.actor, text, now)?;
    let file = ctx.store.load(&id, now)?;
    let reply = Reply::new().field("starter", json!({"id": file.id, "name": file.name}));
    match res.entry {
        Some(e) => Ok(reply.say(copy::journal_added(&file.name)).field(
            "entry",
            json!({"seq": e.seq, "at": ts(e.at), "actor": e.actor.to_string(), "text": e.text}),
        )),
        None => Ok(reply
            .say(copy::journal_limit())
            .field("entry", Value::Null)
            .noop("journal_daily_limit")),
    }
}

// ----------------------------------------------------------------- memorial

fn memorial(ctx: &Ctx, bury: bool, epitaph: Option<&str>, yes: bool) -> Result<Reply, CliError> {
    let now = ctx.now();
    let mut lead = None;
    if bury {
        if !yes {
            return Err(CliError::problem(exit::USAGE, copy::bury_needs_yes()));
        }
        let id = ctx.target_id()?;
        let rec = ctx.store.bury(&id, &ctx.actor, epitaph, now)?;
        lead = Some(copy::buried(&rec.starter.name));
    }
    let records = ctx.store.memorial()?;
    let tz = ctx.tz();
    let mut lines: Vec<String> = lead.into_iter().collect();
    let mut rows = Vec::new();
    for m in &records {
        let st = &m.starter.starter.state;
        let died = st.died_at.unwrap_or(m.buried_at);
        let days = (died.as_second() - st.born_at.as_second()) / 86_400;
        rows.push(json!({
            "id": m.starter.id, "name": m.starter.name, "keeper": m.starter.keeper.to_string(),
            "born_at": ts(st.born_at), "died_at": ts(died), "buried_at": ts(m.buried_at),
            "days": days, "epitaph": m.epitaph,
        }));
        let mut line = copy::memorial_plaque(
            &m.starter.name,
            &copy::date(st.born_at, tz),
            &copy::date(died, tz),
            days,
        );
        if let Some(e) = &m.epitaph {
            line.push_str(&format!("\n    \u{201c}{e}\u{201d}"));
        }
        lines.push(line);
    }
    if records.is_empty() {
        lines.push(copy::memorial_empty().to_string());
    }
    Ok(Reply::new()
        .say(lines.join("\n"))
        .field("memorial", Value::Array(rows)))
}

// ----------------------------------------------------------------- kitchen

fn kitchen_desc(k: &KitchenConfig) -> String {
    match k.mode {
        KitchenMode::Fixed => copy::kitchen_fixed(k.celsius),
        KitchenMode::DayNight => {
            copy::kitchen_day_night(k.day_c, k.night_c, &hm(k.day_from), &hm(k.night_from))
        }
    }
}

fn hm(t: Time) -> String {
    format!("{:02}:{:02}", t.hour(), t.minute())
}

fn kitchen_json(k: &KitchenConfig) -> Value {
    json!({
        "mode": k.mode, "celsius": k.celsius, "day_c": k.day_c, "night_c": k.night_c,
        "day_from": hm(k.day_from), "night_from": hm(k.night_from), "fridge_c": k.fridge_c,
    })
}

fn kitchen(
    ctx: &Ctx,
    temp: Option<f64>,
    day: Option<f64>,
    night: Option<f64>,
) -> Result<Reply, CliError> {
    let cfg: Config = ctx.store.config()?;
    if temp.is_none() && day.is_none() {
        let desc = kitchen_desc(&cfg.kitchen);
        return Ok(Reply::new()
            .say(format!("{}: {desc}.", copy::LABEL_KITCHEN))
            .field("kitchen", kitchen_json(&cfg.kitchen)));
    }
    if ctx.actor.is_agent() {
        return Err(CliError::problem(
            exit::NOT_PERMITTED,
            copy::agent_cannot_set_kitchen(),
        ));
    }
    let mut k = cfg.kitchen.clone();
    match (temp, day, night) {
        (Some(t), _, _) => {
            k.mode = KitchenMode::Fixed;
            k.celsius = t;
        }
        (None, Some(d), Some(n)) => {
            k.mode = KitchenMode::DayNight;
            k.day_c = d;
            k.night_c = n;
        }
        _ => return Err(CliError::problem(exit::USAGE, copy::bad_kitchen())),
    }
    let cfg = ctx.store.set_kitchen(&k, ctx.now())?;
    Ok(Reply::new()
        .say(copy::kitchen_set(&kitchen_desc(&cfg.kitchen)))
        .field("kitchen", kitchen_json(&cfg.kitchen)))
}

// ----------------------------------------------------------------- agents

fn agents_switch(ctx: &Ctx, on: bool) -> Result<Reply, CliError> {
    if ctx.actor.is_agent() && on {
        return Err(CliError::problem(
            exit::NOT_PERMITTED,
            copy::agent_cannot_switch(),
        ));
    }
    let cfg = ctx.store.set_agents_enabled(on)?;
    Ok(Reply::new()
        .say(copy::agents_switched(cfg.agents.enabled))
        .field(
            "agents",
            json!({"enabled": cfg.agents.enabled, "shared": cfg.agents.shared}),
        ))
}

/// `starter agent hint`: nothing unless care is due, then one factual line,
/// at most once per 6 hours per starter. Silent on every error (06 §6.5).
pub fn agent_hint(ctx: &Ctx) -> Reply {
    let silent = Reply::new().field("hint", Value::Null);
    let line = (|| -> Option<String> {
        let now = ctx.now();
        if ctx.actor.is_agent() && !ctx.store.config().ok()?.agents.enabled {
            return None;
        }
        let id = match &ctx.global.starter {
            Some(n) => ctx.store.resolve(n).ok()?,
            None => ctx.store.active_id(&ctx.actor).ok()??,
        };
        if let Some(line) = bake_hint(ctx, &id, now) {
            return Some(line);
        }
        let file = ctx.store.load(&id, now).ok()?;
        if let Some(h) = file.hinted_at {
            if now.duration_since(h) < HINT_EVERY {
                return None;
            }
        }
        let r = Report::new(file, now, None, ctx.tz());
        if !r.due.worth_a_hint() {
            return None;
        }
        let reason = r.due.reason?;
        let as_flag = match &ctx.actor {
            Actor::Human => String::new(),
            a => format!(" --as {a}"),
        };
        let line = copy::agent_hint(
            r.name(),
            reason,
            r.fed_secs_ago(),
            &format!("starter feed{as_flag}"),
            &format!("starter new{as_flag}"),
        );
        // Record first: if the save cannot be written, stay quiet rather than
        // repeat the hint every session.
        ctx.store.mark_hinted(&r.file.id, now).ok()?;
        Some(line)
    })();
    match line {
        Some(l) => silent.say(l.clone()).field("hint", json!(l)),
        None => silent,
    }
}

/// The hint about a dough whose next step is due (at most one per hour).
fn bake_hint(ctx: &Ctx, id: &str, now: Timestamp) -> Option<String> {
    let bf = ctx.store.bake(id, now).ok()??;
    if bf
        .hinted_at
        .is_some_and(|h| now.duration_since(h) < sourdough_store::BAKE_HINT_EVERY)
    {
        return None;
    }
    let info = crate::bakeinfo::BakeInfo::new(bf);
    let next = info.next?;
    if !next.due(now) {
        return None;
    }
    let as_flag = match &ctx.actor {
        Actor::Human => String::new(),
        a => format!(" --as {a}"),
    };
    let line = copy::bake_hint(
        &info.file.starter_name,
        copy::step_phrase(next.step),
        &format!("starter bake {}{as_flag}", next.step.word()),
    );
    ctx.store.mark_bake_hinted(id, now).ok()?;
    Some(line)
}

/// The hint as a tool's session-start hook wants it: plain for Claude Code and
/// Codex, a JSON object for Gemini CLI and Cursor. Nothing when nothing is due.
fn hook_shaped(mut r: Reply, tool: Option<AgentTool>) -> Reply {
    let Some(line) = r
        .fields
        .get("hint")
        .and_then(|v| v.as_str())
        .map(String::from)
    else {
        return r;
    };
    let shaped = match tool {
        Some(AgentTool::Gemini) => json!({"hookSpecificOutput": {
            "hookEventName": "SessionStart", "additionalContext": line}})
        .to_string(),
        Some(AgentTool::Cursor) => json!({"additional_context": line}).to_string(),
        _ => return r,
    };
    r.text = shaped.clone();
    r.human = shaped;
    r
}
