//! `starter bake ...`: the real-time bake, one step per command (04-bake §2,
//! "Headless bake"). Every step echoes the dough as it now is and what is due
//! next; `slice` prints the verdict. Nothing is sped up: a step is taken at
//! the moment the command runs.

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use sourdough_sim::{
    BakeAction, BakeOutcome, BakeRefusal, FlourMix, Loaf, Place, Recipe, ScorePattern, Shape,
    recipe_text,
};
use sourdough_store::{BakeFile, Doc, KitchenMode, LoafRecord, LoafRef};

use crate::bakeinfo::{self, BakeInfo, Step};
use crate::cli::{BakeArgs, BakeCmd, ScoreArg, ShapeArg};
use crate::commands::Ctx;
use crate::copy;
use crate::output::{CliError, Mode, Paint, Reply, exit};
use crate::report::ts;

/// A `slice` repeated this soon after the loaf was sliced is a no-op that
/// shows the verdict again.
const SLICE_RETRY: SignedDuration = SignedDuration::from_hours(2);

pub fn run(ctx: &Ctx, args: &BakeArgs) -> Result<Reply, CliError> {
    match &args.step {
        None if args.recipe => recipe(ctx, args.hydration, args.blend.as_deref()),
        None | Some(BakeCmd::Status) => status(ctx),
        Some(BakeCmd::Start { hydration, blend }) => start(
            ctx,
            hydration.or(args.hydration),
            blend.as_deref().or(args.blend.as_deref()),
        ),
        Some(BakeCmd::Mix) => step(ctx, Step::Mix, BakeAction::Mix),
        Some(BakeCmd::Levain) => step(ctx, Step::Levain, BakeAction::AddLevain),
        Some(BakeCmd::Fold) => step(ctx, Step::Fold, BakeAction::Fold),
        Some(BakeCmd::Shape { shape, skill }) => step(
            ctx,
            Step::Shape,
            BakeAction::Shape {
                shape: shape_of(*shape),
                skill: *skill,
            },
        ),
        Some(BakeCmd::Proof { retard }) => {
            let (s, place) = if *retard {
                (Step::Retard, Place::Fridge)
            } else {
                (Step::Proof, Place::Counter)
            };
            step(ctx, s, BakeAction::Proof { place })
        }
        Some(BakeCmd::Score { pattern, skill }) => step(
            ctx,
            Step::Score,
            BakeAction::Score {
                pattern: pattern_of(*pattern),
                skill: *skill,
            },
        ),
        Some(BakeCmd::Oven) => step(ctx, Step::Oven, BakeAction::Oven),
        Some(BakeCmd::Lid) => step(ctx, Step::Lid, BakeAction::LidOff),
        Some(BakeCmd::Out) => step(ctx, Step::Out, BakeAction::TakeOut),
        Some(BakeCmd::Slice) => step(ctx, Step::Slice, BakeAction::Slice),
        Some(BakeCmd::Abandon { yes }) => abandon(ctx, *yes),
    }
}

pub fn shape_of(s: ShapeArg) -> Shape {
    match s {
        ShapeArg::Boule => Shape::Boule,
        ShapeArg::Batard => Shape::Batard,
    }
}

pub fn pattern_of(p: ScoreArg) -> ScorePattern {
    match p {
        ScoreArg::Single => ScorePattern::SingleSlash,
        ScoreArg::Cross => ScorePattern::Cross,
        ScoreArg::Wheat => ScorePattern::Wheat,
        ScoreArg::Spiral => ScorePattern::Spiral,
        ScoreArg::Square => ScorePattern::Square,
        ScoreArg::None => ScorePattern::None,
    }
}

/// The dough recipe: the country loaf, with `--hydration` and `--blend` applied.
pub fn dough_recipe(hydration: Option<f64>, blend: Option<&str>) -> Result<Recipe, CliError> {
    let mut r = Recipe::country_loaf();
    if let Some(h) = hydration {
        if !(h.is_finite() && (50.0..=100.0).contains(&h)) {
            return Err(CliError::usage(copy::bad_hydration(h)));
        }
        r.water_g = (r.flour_g * h / 100.0).round();
    }
    if let Some(b) = blend {
        r.flour = crate::recipe::parse_blend(b, FlourMix::WHITE).map_err(CliError::usage)?;
    }
    Ok(r)
}

/// The kitchen temperature the recipe's timeline is worked out for.
fn kitchen_c(ctx: &Ctx) -> f64 {
    match ctx.store.config() {
        Ok(c) => match c.kitchen.mode {
            KitchenMode::Fixed => c.kitchen.celsius,
            KitchenMode::DayNight => c.kitchen.day_c,
        },
        Err(_) => 21.0,
    }
}

fn recipe(ctx: &Ctx, hydration: Option<f64>, blend: Option<&str>) -> Result<Reply, CliError> {
    let r = dough_recipe(hydration, blend)?;
    let kc = kitchen_c(ctx);
    let text = recipe_text(&r, kc);
    Ok(Reply::new()
        .say(text.trim_end().to_string())
        .field("recipe", bakeinfo::recipe_json(&r))
        .field("kitchen_c", json!(kc))
        .field("text", json!(text)))
}

// ----------------------------------------------------------------- status

/// Default and `--text` output for a bake in progress, as (human, text).
pub fn bake_words(info: &BakeInfo, tz: &TimeZone, paint: Paint) -> (String, String) {
    let now = info.now();
    let stage = copy::bake_stage_label(info.stage());
    let head = format!(
        "{}: {stage}, {} in.",
        copy::dough_title(&info.file.starter_name),
        copy::duration((info.obs.stage_hours as f64 * 3600.0) as i64)
    );
    let mut lines = vec![info.describe()];
    if let Some(p) = info.poke {
        lines.push(format!("{}: {}.", copy::POKE_TITLE, copy::poke_line(p)));
    }
    if let Some(n) = info.next {
        let when =
            n.at.filter(|t| *t > now + SignedDuration::from_mins(1))
                .map(|t| copy::when(t, now, tz));
        let past = n.past.filter(|p| *p > now).map(|p| copy::when(p, now, tz));
        lines.push(copy::next_line(
            copy::step_phrase(n.step),
            &format!("starter bake {}", n.step.word()),
            when.as_deref(),
            past.as_deref(),
        ));
    }
    let text = format!("{head}\n{}", lines.join("\n"));
    let human = format!(
        "{}  {}\n{}\n{}",
        paint.bold(&copy::dough_title(&info.file.starter_name)),
        paint.dim(&format!(
            "{stage} \u{b7} {} in",
            copy::duration((info.obs.stage_hours as f64 * 3600.0) as i64)
        )),
        lines[0],
        lines[1..]
            .iter()
            .map(|l| paint.accent(l))
            .collect::<Vec<_>>()
            .join("\n")
    );
    (human, text)
}

fn bake_reply(ctx: &Ctx, bf: BakeFile, line: Option<String>) -> Reply {
    let info = BakeInfo::new(bf);
    let (human, text) = bake_words(&info, ctx.tz(), ctx.paint);
    let mut r = Reply::new().field("bake", info.json());
    match line {
        Some(l) => {
            r.text = format!("{l}\n{text}");
            r.human = format!("{l}\n{human}");
        }
        None => {
            r.text = text;
            r.human = human;
        }
    }
    r
}

fn status(ctx: &Ctx) -> Result<Reply, CliError> {
    let id = ctx.target_id()?;
    let now = ctx.now();
    if let Some(bf) = ctx.store.bake(&id, now)? {
        return Ok(bake_reply(ctx, bf, None));
    }
    let report = ctx.load_report_for(&id)?;
    let ready = report.obs.ready_to_bake && !report.is_dead();
    let mut lines = vec![copy::no_bake(report.name())];
    if !report.is_dead() {
        lines.push(copy::bake_ready_line(ready).to_string());
    }
    let last = ctx.store.find_loaf(&LoafRef::Latest, Some(&id)).ok();
    let last = last.filter(|d| d.body.starter_id == id);
    if let Some(d) = &last {
        lines.push(format!(
            "Last loaf: #{} on {}, {}.",
            d.body.number,
            copy::date(loaf_time(&d.body.loaf), ctx.tz()),
            copy::crumb_word(d.body.loaf.attrs.crumb_type)
        ));
    }
    Ok(Reply::new()
        .say(lines.join("\n"))
        .field("bake", Value::Null)
        .field(
            "starter",
            json!({"id": report.file.id, "name": report.file.name, "ready_to_bake": ready}),
        )
        .field(
            "last_loaf",
            last.map(|d| json!({"id": d.id, "number": d.body.number, "code": d.body.code}))
                .unwrap_or(Value::Null),
        ))
}

// ----------------------------------------------------------------- start

fn start(ctx: &Ctx, hydration: Option<f64>, blend: Option<&str>) -> Result<Reply, CliError> {
    let recipe = dough_recipe(hydration, blend)?;
    let id = ctx.target_id()?;
    let now = ctx.now();
    if let Some(bf) = ctx.store.bake(&id, now)? {
        let name = bf.starter_name.clone();
        return Ok(
            bake_reply(ctx, bf, Some(copy::bake_in_progress(&name))).noop("bake_in_progress")
        );
    }
    let report = ctx.load_report_for(&id)?;
    // Permission first: an agent should hear "not yours", not "not ready".
    let cfg = ctx.store.config()?;
    if let Err(reason) = sourdough_store::perms::check(
        &ctx.actor,
        Some(&report.file.keeper),
        sourdough_store::Op::Bake,
        &cfg.agents,
    ) {
        return Err(CliError::from(sourdough_store::StoreError::Denied {
            actor: ctx.actor.clone(),
            reason,
        }));
    }
    if report.is_dead() {
        return Err(CliError::problem(exit::DEAD, copy::dead(report.name())));
    }
    if !report.obs.ready_to_bake {
        return Err(CliError::problem(
            exit::NOT_POSSIBLE,
            copy::not_ready_problem(report.name()),
        ));
    }
    let started = ctx.store.bake_start(&id, &ctx.actor, &recipe, now)?;
    let line = copy::bake_started(
        &started.starter.name,
        recipe.starter_needed_g(),
        recipe.build.is_some(),
    );
    Ok(bake_reply(ctx, started.bake, Some(line)).field("recipe", bakeinfo::recipe_json(&recipe)))
}

// ----------------------------------------------------------------- steps

fn step(ctx: &Ctx, s: Step, action: BakeAction) -> Result<Reply, CliError> {
    let id = ctx.target_id()?;
    let now = ctx.now();
    let Some(bf) = ctx.store.bake(&id, now)? else {
        if s == Step::Slice {
            if let Some(r) = recent_slice(ctx, &id, now) {
                return Ok(r);
            }
        }
        let name = ctx
            .store
            .load(&id, now)
            .map(|f| f.name)
            .unwrap_or_else(|_| id.clone());
        return Err(CliError::problem(
            exit::NOT_POSSIBLE,
            copy::no_bake_problem(&name),
        ));
    };
    if bakeinfo::already_done(&bf, &action) {
        let line = copy::already_done_line(copy::bake_stage_label(bf.bake.stage));
        return Ok(bake_reply(ctx, bf, Some(line)).noop("already_done"));
    }
    let res = ctx.store.bake_act(&id, &ctx.actor, action, now)?;
    let request = json!({"request": action, "outcome": res.outcome});
    match &res.outcome {
        BakeOutcome::Refused { reason } => {
            let info = BakeInfo::new(res.bake.clone());
            let p = match reason {
                BakeRefusal::NotShaped => copy::not_shaped(),
                _ => {
                    let next = info.next.map(|n| {
                        (
                            copy::step_phrase(n.step),
                            format!("starter bake {}", n.step.word()),
                        )
                    });
                    copy::wrong_stage(
                        copy::bake_stage_label(info.stage()),
                        next.as_ref().map(|(a, b)| (*a, b.as_str())),
                    )
                }
            };
            let mut r = bake_reply(ctx, res.bake, None);
            r.error = Some(CliError::problem(exit::NOT_POSSIBLE, p));
            Ok(r.field("action", request))
        }
        BakeOutcome::Sliced { .. } => {
            let doc = res
                .loaf
                .ok_or_else(|| CliError::unexpected(&"the loaf was not saved"))?;
            Ok(verdict_reply(ctx, &doc, false).field("action", request))
        }
        outcome => {
            let line = match (s, outcome) {
                (_, BakeOutcome::BulkEnded { rise, target, .. }) if s == Step::Shape => {
                    format!(
                        "{} {}",
                        copy::step_done(s, res.bake.bake.folds),
                        copy::bulk_ended(*rise, *target)
                    )
                }
                (_, BakeOutcome::BulkEnded { rise, target, .. }) => format!(
                    "{} {}",
                    copy::step_done(Step::Retard, 0),
                    copy::bulk_ended(*rise, *target)
                ),
                (Step::Proof, _) if res.bake.bake.times.retard_at.is_some() => {
                    copy::proof_back_on_counter().to_string()
                }
                (Step::Fold, BakeOutcome::Folded { folds, .. }) => copy::step_done(s, *folds),
                _ => copy::step_done(s, res.bake.bake.folds),
            };
            if res.finished {
                let name = res.bake.starter_name.clone();
                return Ok(Reply::new()
                    .say(copy::bake_abandoned(&name))
                    .field("bake", Value::Null)
                    .field("action", request));
            }
            Ok(bake_reply(ctx, res.bake, Some(line)).field("action", request))
        }
    }
}

fn abandon(ctx: &Ctx, yes: bool) -> Result<Reply, CliError> {
    if !yes {
        return Err(CliError::problem(exit::USAGE, copy::abandon_needs_yes()));
    }
    let id = ctx.target_id()?;
    let now = ctx.now();
    if ctx.store.bake(&id, now)?.is_none() {
        let name = ctx
            .store
            .load(&id, now)
            .map(|f| f.name)
            .unwrap_or(id.clone());
        return Err(CliError::problem(
            exit::NOT_POSSIBLE,
            copy::no_bake_problem(&name),
        ));
    }
    let res = ctx
        .store
        .bake_act(&id, &ctx.actor, BakeAction::Abandon, now)?;
    Ok(Reply::new()
        .say(copy::bake_abandoned(&res.bake.starter_name))
        .field("bake", Value::Null)
        .field(
            "action",
            json!({"request": BakeAction::Abandon, "outcome": res.outcome}),
        ))
}

/// A `slice` retried just after slicing: the verdict again, as a no-op.
fn recent_slice(ctx: &Ctx, id: &str, now: Timestamp) -> Option<Reply> {
    let doc = ctx.store.find_loaf(&LoafRef::Latest, Some(id)).ok()?;
    if doc.body.starter_id != id || now.duration_since(doc.saved_at) > SLICE_RETRY {
        return None;
    }
    Some(verdict_reply(ctx, &doc, false).noop("already_done"))
}

// ----------------------------------------------------------------- verdict

fn loaf_time(l: &Loaf) -> Timestamp {
    Timestamp::from_second(l.baked_at_unix).unwrap_or(Timestamp::UNIX_EPOCH)
}

fn r2(v: f32) -> f64 {
    ((v as f64) * 100.0).round() / 100.0
}

/// A loaf as JSON (the verdict, `breadbox`, `loaf`).
pub fn loaf_json(l: &Loaf) -> Value {
    let a = &l.attrs;
    json!({
        "baked_at": ts(loaf_time(l)),
        "starter": {"name": l.starter.name, "age_days": l.starter.age_days,
            "generation": l.starter.generation, "keeper": l.starter.keeper},
        "shape": l.shape,
        "score_pattern": l.score_pattern,
        "flour": {"white": r2(l.flour_white), "wholemeal": r2(l.flour_wholemeal), "rye": r2(l.flour_rye)},
        "hydration_pct": r2(l.hydration),
        "attrs": {
            "proof": r2(a.proof), "spring": r2(a.spring), "ear": r2(a.ear),
            "crumb_open": r2(a.crumb_open), "crumb_irregularity": r2(a.crumb_irregularity),
            "crumb_type": a.crumb_type, "crust_colour": r2(a.crust_colour),
            "blisters": r2(a.blisters), "sour": r2(a.sour), "acetic": r2(a.acetic),
            "depth": r2(a.depth), "gummy": r2(a.gummy), "blowout": r2(a.blowout),
        },
        "words": {
            "spring": copy::spring_word(a.spring), "ear": copy::ear_word(a.ear),
            "crumb": copy::crumb_word(a.crumb_type), "crust": copy::crust_word(a.crust_colour),
            "proof": copy::proof_word(a.proof),
        },
        "causes": l.causes.iter().map(|c| json!({"about": c.about, "text": c.text})).collect::<Vec<_>>(),
        "tasting_note": l.tasting_note,
    })
}

pub fn record_json(d: &Doc<LoafRecord>) -> Value {
    let mut v = loaf_json(&d.body.loaf);
    if let Value::Object(m) = &mut v {
        m.insert("id".into(), json!(d.id));
        m.insert("number".into(), json!(d.body.number));
        m.insert("code".into(), json!(d.body.code));
        m.insert("baker".into(), json!(d.body.baker.to_string()));
        m.insert(
            "carers".into(),
            json!(
                d.body
                    .carers
                    .iter()
                    .map(|a| a.to_string())
                    .collect::<Vec<_>>()
            ),
        );
    }
    v
}

/// A five-step meter: `▰▰▰▱▱`.
pub fn meter(v: f32) -> String {
    let n = ((v.clamp(0.0, 1.0) * 5.0).round() as usize).min(5);
    format!("{}{}", "\u{25b0}".repeat(n), "\u{25b1}".repeat(5 - n))
}

/// The verdict in words. `art` adds meters (default mode); `--text` has none.
pub fn verdict_text(
    l: &Loaf,
    number: Option<u32>,
    code: Option<&str>,
    tz: &TimeZone,
    paint: Paint,
    art: bool,
) -> String {
    let a = &l.attrs;
    let mut out = Vec::new();
    let title = match number {
        Some(n) => copy::verdict_title(&l.starter.name, n),
        None => l.starter.name.clone(),
    };
    out.push(paint.bold(&title));
    out.push(paint.dim(&copy::baked_line(
        &copy::date(loaf_time(l), tz),
        l.starter.age_days,
        &l.starter.keeper,
    )));
    let row = |label: &str, v: Option<f32>, words: String| -> String {
        match (art, v) {
            (true, Some(v)) => format!("  {label:<13}{}  {words}", paint.accent(&meter(v))),
            _ => format!("  {label}: {words}."),
        }
    };
    out.push(row(
        copy::LABEL_SPRING,
        Some(a.spring),
        copy::spring_word(a.spring).into(),
    ));
    out.push(row(
        copy::LABEL_EAR,
        Some(a.ear),
        copy::ear_word(a.ear).into(),
    ));
    out.push(row(
        copy::LABEL_CRUMB,
        Some(a.crumb_open),
        copy::crumb_word(a.crumb_type).into(),
    ));
    let mut crust = copy::crust_word(a.crust_colour).to_string();
    if a.blisters > 0.35 {
        crust.push_str(", blistered");
    }
    out.push(row(copy::LABEL_CRUST, Some(a.crust_colour), crust));
    out.push(row(
        copy::LABEL_PROOF,
        None,
        copy::proof_word(a.proof).into(),
    ));
    out.push(row(
        copy::LABEL_SOUR,
        Some(a.sour),
        copy::sour_word(a.sour).into(),
    ));
    out.push(row(
        copy::LABEL_DEPTH,
        Some(a.depth),
        copy::depth_word(a.depth).into(),
    ));
    if !l.causes.is_empty() {
        out.push(format!("{}:", copy::LABEL_WHY));
        for c in &l.causes {
            out.push(format!("  {}", c.text));
        }
    }
    out.push(format!(
        "{}: {}",
        copy::LABEL_TASTING,
        paint.accent(&format!("\u{201c}{}\u{201d}", l.tasting_note))
    ));
    if let Some(c) = code {
        out.push(paint.dim(&format!("{}: {c}", copy::LABEL_CODE)));
    }
    out.join("\n")
}

pub fn verdict_reply(ctx: &Ctx, d: &Doc<LoafRecord>, from_code: bool) -> Reply {
    let l = &d.body.loaf;
    let human = verdict_text(
        l,
        Some(d.body.number),
        Some(&d.body.code),
        ctx.tz(),
        ctx.paint,
        true,
    );
    let text = verdict_text(
        l,
        Some(d.body.number),
        Some(&d.body.code),
        ctx.tz(),
        Paint { on: false },
        false,
    );
    let mut r = Reply::new()
        .field("bake", Value::Null)
        .field("loaf", record_json(d));
    let lead = copy::step_done(Step::Slice, 0);
    r.human = if from_code {
        human
    } else {
        format!("{lead}\n{human}")
    };
    r.text = if from_code {
        text
    } else {
        format!("{lead}\n{text}")
    };
    if ctx.mode == Mode::Json {
        r.human.clear();
    }
    r
}
