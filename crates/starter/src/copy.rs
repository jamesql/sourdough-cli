//! Every user-facing word the binary says, in one place (03-tui §5).
//!
//! The voice is a microbe colony with a sense of humour: warm, a little smug
//! at peak, self-deprecating when neglected, never guilt-tripping. Phrases are
//! picked deterministically from the starter's seed and the day, so they do
//! not flicker between frames or between runs.
//!
//! Prose describing the jar comes from `sourdough_sim::describe`, which is
//! built from the same observation as the picture.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use sourdough_sim::{FlourMix, Mood, Note, Phase, Refusal, Storage};

use crate::due::Reason;

// ----------------------------------------------------------------- labels

pub fn phase_label(p: Phase) -> &'static str {
    match p {
        Phase::Newborn => "newborn",
        Phase::FalseRise => "false rise",
        Phase::Quiet => "quiet",
        Phase::Rising => "rising",
        Phase::Peak => "peak",
        Phase::Falling => "falling",
        Phase::Hungry => "hungry",
        Phase::Hooch => "hooch",
        Phase::Sluggish => "sluggish",
        Phase::Sour => "sour",
        Phase::Spoiling => "spoiling",
        Phase::Dead => "dead",
        Phase::Chilled => "chilled",
        Phase::Dried => "dried",
    }
}

pub fn mood_label(m: Mood) -> &'static str {
    match m {
        Mood::Sleepy => "sleepy",
        Mood::Bubbly => "bubbly",
        Mood::Proud => "proud",
        Mood::Deflated => "deflated",
        Mood::Hangry => "hangry",
        Mood::Sulking => "sulking",
        Mood::Chilly => "chilly",
        Mood::Groggy => "groggy",
    }
}

pub fn storage_label(s: Storage) -> &'static str {
    match s {
        Storage::Counter => "on the counter",
        Storage::Fridge => "in the fridge",
        Storage::Dried => "dried to flakes",
    }
}

pub fn storage_word(s: Storage) -> &'static str {
    match s {
        Storage::Counter => "counter",
        Storage::Fridge => "fridge",
        Storage::Dried => "dried",
    }
}

pub fn note_word(n: Note) -> &'static str {
    match n {
        Note::Floury => "floury",
        Note::Funky => "funky",
        Note::GymSock => "gym sock",
        Note::Fruity => "fruity",
        Note::GreenApple => "green apple",
        Note::Yoghurty => "yoghurty",
        Note::Beery => "beery",
        Note::Tangy => "tangy",
        Note::Vinegar => "vinegar",
        Note::Acetone => "nail-polish remover",
        Note::Cheesy => "cheesy",
        Note::Rotten => "rotten",
    }
}

pub fn smell_list(notes: &[Note]) -> String {
    if notes.is_empty() {
        return "of not much".into();
    }
    notes
        .iter()
        .map(|n| note_word(*n))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A flour mix in words: `white`, `wholewheat`, `70% white, 30% rye`.
pub fn flour_label(f: &FlourMix) -> String {
    let parts = [
        (f.white, "white"),
        (f.wholemeal, "wholewheat"),
        (f.rye, "rye"),
    ];
    if let Some((_, name)) = parts.iter().find(|(v, _)| *v > 0.995) {
        return (*name).to_string();
    }
    parts
        .iter()
        .filter(|(v, _)| *v >= 0.005)
        .map(|(v, name)| format!("{}% {name}", (v * 100.0).round() as i64))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn grams(v: f64) -> String {
    format!("{} g", crate::recipe::short(v))
}

pub fn celsius(v: f64) -> String {
    format!("{} \u{b0}C", crate::recipe::short(v))
}

/// Celsius in plain ASCII, for `--text` and prompts.
pub fn celsius_ascii(v: f64) -> String {
    format!("{} C", crate::recipe::short(v))
}

// ----------------------------------------------------------------- time

/// `6 h 10 m`, `1 day 3 h`, `4 days`.
pub fn duration(secs: i64) -> String {
    let mins = (secs.max(0) + 30) / 60;
    let (d, h, m) = (mins / 1440, (mins % 1440) / 60, mins % 60);
    if d >= 2 {
        if h >= 12 {
            format!("{} days", d + 1)
        } else {
            format!("{d} days")
        }
    } else if d == 1 {
        format!("1 day {h} h")
    } else if h > 0 {
        format!("{h} h {m} m")
    } else {
        format!("{m} m")
    }
}

/// `2h`, `45m`, `3d`: the compact form for prompts.
pub fn duration_compact(secs: i64) -> String {
    let mins = (secs.max(0) + 30) / 60;
    if mins >= 2 * 1440 {
        format!("{}d", (mins + 720) / 1440)
    } else if mins >= 90 {
        format!("{}h", (mins + 30) / 60)
    } else {
        format!("{mins}m")
    }
}

fn rounded(t: Timestamp) -> Timestamp {
    // Forecasts are not precise to the minute; show ten-minute steps.
    Timestamp::from_second((t.as_second() + 300).div_euclid(600) * 600).unwrap_or(t)
}

/// `today 15:10`, `tomorrow 07:20`, `Sat 14:00`, `Sat 12 Dec`.
pub fn when(t: Timestamp, now: Timestamp, tz: &TimeZone) -> String {
    let local = rounded(t).to_zoned(tz.clone());
    let today = now.to_zoned(tz.clone()).date();
    let days = (local.date() - today).get_days();
    let hm = local.strftime("%H:%M");
    match days {
        i32::MIN..=-1 => format!("{} {hm}", local.strftime("%a %-d %b")),
        0 => format!("today {hm}"),
        1 => format!("tomorrow {hm}"),
        2..=6 => format!("{} {hm}", local.strftime("%a")),
        _ => local.strftime("%a %-d %b").to_string(),
    }
}

/// Always with a date: `Sat 12 Dec, 14:00`.
pub fn when_dated(t: Timestamp, tz: &TimeZone) -> String {
    rounded(t)
        .to_zoned(tz.clone())
        .strftime("%a %-d %b, %H:%M")
        .to_string()
}

pub fn date(t: Timestamp, tz: &TimeZone) -> String {
    t.to_zoned(tz.clone()).strftime("%-d %b %Y").to_string()
}

pub fn clock(t: Timestamp, tz: &TimeZone) -> String {
    t.to_zoned(tz.clone()).strftime("%a %H:%M").to_string()
}

pub fn ago(secs: i64) -> String {
    format!("{} ago", duration(secs))
}

pub fn day_n(age_days: f64) -> String {
    format!("day {}", age_days.max(0.0).floor() as i64)
}

// ----------------------------------------------------------------- quips

fn pick<'a>(bank: &'a [&'a str], seed: u64, day: i64) -> &'a str {
    if bank.is_empty() {
        return "";
    }
    let mut h = seed ^ (day as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    bank[(h % bank.len() as u64) as usize]
}

/// A line in the colony's own voice, stable for a day.
pub fn quip(phase: Phase, seed: u64, day: i64) -> &'static str {
    let bank: &[&str] = match phase {
        Phase::Newborn => &[
            "Just flour and water for now. We are working on it.",
            "Nothing to see yet. Someone is unpacking.",
            "Day one. Mostly paste, a lot of potential.",
        ],
        Phase::FalseRise => &[
            "Look at us go! (It is mostly bacteria showing off.)",
            "Big bubbles, big talk. The yeast are not here yet.",
            "An early burst. Enjoy it; a lull follows.",
        ],
        Phase::Quiet => &[
            "Quiet is normal around now. We are reorganising.",
            "Not dead, just thinking. Keep feeding.",
            "The loud ones moved out. The good ones are moving in.",
        ],
        Phase::Rising => &[
            "Climbing. Do not watch, it makes us nervous.",
            "Up we go, one bubble at a time.",
            "Busy. Very busy. Extremely, wonderfully busy.",
        ],
        Phase::Peak => &[
            "Peak form. We would like to thank the flour.",
            "Domed, bubbly and frankly magnificent.",
            "This is our good side.",
        ],
        Phase::Falling => &[
            "We peaked. It was lovely. Snack?",
            "Sinking gently, like a soufflé with feelings.",
            "Past our best for today, but still fond of you.",
        ],
        Phase::Hungry => &[
            "Out of food. We are being very brave about it.",
            "Peckish. Quite peckish. Hint, hint.",
            "The cupboard is bare and so, frankly, are we.",
        ],
        Phase::Hooch => &[
            "We made a little hooch. It happens to the best of us.",
            "There is a puddle on top. We call it a mood.",
            "Hooch: our way of saying lunch would be nice.",
        ],
        Phase::Sluggish => &[
            "A bit sluggish. A few feeds and we will be ourselves.",
            "Running on fumes. Nothing a few meals cannot fix.",
            "Slow today. We will get there.",
        ],
        Phase::Sour => &[
            "Sour and sorry for ourselves. Daily feeds bring us back.",
            "We have been better. We have also been worse? No.",
            "Tangy in the wrong way. Keep at it; we are tough.",
        ],
        Phase::Spoiling => &[
            "Something pink moved in. We are not thrilled either.",
            "This is getting serious. Feed us and we will fight.",
            "Not our finest hour. Still in there, though.",
        ],
        Phase::Chilled => &[
            "Chilling. A weekly snack keeps us happy in here.",
            "It is cold and dark and we are fine with it.",
            "On holiday in the fridge. Send flour.",
        ],
        Phase::Dried => &[
            "Dried and dreaming. Add water to resume.",
            "Flakes in a jar, waiting patiently.",
        ],
        Phase::Dead => &[
            "Gone to the great proving basket.",
            "We had a good run. Thank you for the flour.",
        ],
    };
    pick(bank, seed, day)
}

// ----------------------------------------------------------------- actions

pub fn created(name: &str, flour: &FlourMix) -> String {
    format!(
        "Mixed 113 g of {} flour with 113 g of water. Say hello to {name}.",
        flour_label(flour)
    )
}

pub fn already_keeping(name: &str) -> String {
    format!("Already keeping {name}; look after that one.")
}

pub fn fed(name: &str, recipe_grams: &str, ratio: &str, discarded: f64) -> String {
    if discarded > 0.5 {
        format!(
            "Fed {name} {ratio} ({recipe_grams}), after discarding {}. Back level with the rubber band.",
            grams(discarded)
        )
    } else {
        format!("Fed {name} {ratio} ({recipe_grams}). Back level with the rubber band.")
    }
}

pub fn already_fed(name: &str, secs_ago: i64) -> String {
    format!(
        "{name} was fed {}; that counts. Nothing more to do.",
        ago(secs_ago)
    )
}

pub fn stirred(name: &str) -> String {
    format!("Stirred {name}. It sighed and settled a little.")
}

pub fn discarded(name: &str, keep: f64) -> String {
    format!("Discarded {name} down to {}.", grams(keep))
}

pub fn poured(name: &str) -> String {
    format!("Poured the hooch off {name}. Much better.")
}

pub fn moved(name: &str, to: Storage) -> String {
    match to {
        Storage::Fridge => {
            format!("{name} is in the fridge now. A feed about once a week will do.")
        }
        Storage::Counter => {
            format!("{name} is back on the counter. Groggy for a cycle or so, then itself again.")
        }
        Storage::Dried => format!("{name} is dried."),
    }
}

pub fn already_there(name: &str, at: Storage) -> String {
    format!("{name} is already {}.", storage_label(at))
}

pub fn drying(name: &str, flake_id: &str, ready: &str) -> String {
    format!(
        "Spread a spoonful of {name} out to dry. The flakes (jar {flake_id}) are ready {ready}. {name} itself carries on as usual."
    )
}

pub fn synced(name: &str, change: f64) -> String {
    let how = if change > 1.02 {
        "a little livelier than we thought"
    } else if change < 0.98 {
        "a little slower than we thought"
    } else {
        "about where we thought"
    };
    format!("Thanks. {name} is {how}; the twin has been adjusted.")
}

pub fn revived(name: &str) -> String {
    format!(
        "Woke {name} from flakes with 50 g of flour and 50 g of water. Give it a few days of feeds."
    )
}

pub fn adopted(name: &str, parent: Option<&str>) -> String {
    match parent {
        Some(p) => {
            format!("Adopted {name}, a daughter of {p}. It will need a few days of feeds to wake.")
        }
        None => format!("Adopted {name}. It will need a few days of feeds to wake."),
    }
}

pub fn renamed(from: &str, to: &str) -> String {
    format!("{from} is now called {to}. It seems pleased.")
}

pub fn switched(name: &str) -> String {
    format!("{name} is your active starter now.")
}

pub fn journal_added(name: &str) -> String {
    format!("Added to {name}'s journal.")
}

pub fn journal_empty(name: &str) -> String {
    format!("{name}'s journal is empty so far.")
}

pub fn kitchen_set(desc: &str) -> String {
    format!("Noted: the kitchen is {desc}. Applies from now on.")
}

pub fn kitchen_fixed(c: f64) -> String {
    format!("held at {}", celsius_ascii(c))
}

pub fn kitchen_day_night(day: f64, night: f64, from: &str, to: &str) -> String {
    format!(
        "{} by day ({from} to {to}) and {} at night",
        celsius_ascii(day),
        celsius_ascii(night)
    )
}

pub fn agents_switched(on: bool) -> &'static str {
    if on {
        "Agents may look after their starters again."
    } else {
        "Agent care is off. Agents can still look, but not touch."
    }
}

pub fn gift_intro(name: &str) -> String {
    format!("A gift code for a daughter of {name}. Anyone can adopt it with: starter adopt <code>")
}

pub fn buried(name: &str) -> String {
    format!("{name} has been laid to rest in the memorial.")
}

pub fn memorial_empty() -> &'static str {
    "The memorial is empty. Long may it stay that way."
}

pub fn no_starters() -> &'static str {
    "No starters yet. starter new mixes one."
}

pub fn flakes_heading() -> &'static str {
    "Flake jars"
}

pub fn flakes_ready(id: &str, name: &str) -> String {
    format!("{id}  {name}, ready to revive")
}

pub fn flakes_drying(id: &str, name: &str, ready: &str) -> String {
    format!("{id}  {name}, drying until {ready}")
}

pub fn ready_to_bake(ready: bool) -> &'static str {
    if ready { "yes" } else { "not yet" }
}

pub fn bake_not_yet(ready: bool) -> &'static str {
    if ready {
        "Ready to bake! The oven is still being built; baking arrives in a later version."
    } else {
        "Not ready to bake yet: it needs to double within about 8 hours of a feed, twice running."
    }
}

pub fn not_built(what: &str) -> String {
    format!("The {what} is still being built.")
}

pub fn noop_reason(code: &str) -> &'static str {
    match code {
        "already_fed" => "already fed in the last 20 minutes",
        "journal_daily_limit" => "that is today's journal entries used up; more tomorrow",
        "starter_limit" => "already keeping a starter; look after that one",
        "already_there" => "it is already there",
        _ => "nothing to do",
    }
}

pub fn journal_limit() -> &'static str {
    "That is today's journal entries used up; more tomorrow."
}

// ----------------------------------------------------------------- errors

pub struct Problem {
    pub kind: &'static str,
    pub message: String,
    pub hint: Option<String>,
}

pub fn refusal(r: Refusal, name: &str, mass_g: f64) -> Problem {
    let (kind, message, hint) = match r {
        Refusal::Spoiling => (
            "spoiling",
            format!("{name} has mould on it; flakes from a spoiling starter would carry it."),
            Some("feed it back to health first".to_string()),
        ),
        Refusal::NotEnoughStarter => (
            "not_enough_starter",
            format!(
                "There is only about {} of {name} in the jar.",
                grams(mass_g.max(0.0))
            ),
            Some("keep less, for example --keep 20g".to_string()),
        ),
        Refusal::AlreadyThere => ("already_there", format!("{name} is already there."), None),
        Refusal::NoHooch => (
            "no_hooch",
            format!("There is no hooch on {name} to pour off."),
            None,
        ),
        Refusal::WouldOverflow => (
            "would_overflow",
            "That feed would not fit in the jar.".to_string(),
            Some("keep less starter, or use a smaller ratio".to_string()),
        ),
        Refusal::TooYoung => (
            "too_young",
            format!("{name} is still raw flour and water; there is nothing alive to dry yet."),
            Some("feed it for a few days first".to_string()),
        ),
    };
    Problem {
        kind,
        message,
        hint,
    }
}

pub fn dead(name: &str) -> Problem {
    Problem {
        kind: "dead",
        message: format!("{name} has died. Nothing brings it back."),
        hint: Some("starter memorial --bury lays it to rest; starter new mixes another".into()),
    }
}

pub fn no_starter_hint() -> &'static str {
    "starter new --name \"<a name>\" mixes one"
}

pub fn locked_hint() -> &'static str {
    "another starter command is busy with the save; try again in a moment"
}

pub fn agent_cannot_switch() -> Problem {
    Problem {
        kind: "not_permitted",
        message: "Only the human can switch agent care on or off.".into(),
        hint: None,
    }
}

pub fn agent_cannot_set_kitchen() -> Problem {
    Problem {
        kind: "not_permitted",
        message: "Only the human can change the kitchen settings.".into(),
        hint: None,
    }
}

pub fn discard_all_needs_yes() -> Problem {
    Problem {
        kind: "needs_confirmation",
        message: "Discarding all of it leaves nothing to feed.".into(),
        hint: Some("add --yes if you really mean it".into()),
    }
}

pub fn bury_needs_yes() -> Problem {
    Problem {
        kind: "needs_confirmation",
        message: "Laying a starter to rest cannot be undone.".into(),
        hint: Some("add --yes to confirm".into()),
    }
}

pub fn sync_needs_something() -> Problem {
    Problem {
        kind: "invalid",
        message: "Tell it what your real jar did: --rise 2x --hours 5, --no-rise or --hooch."
            .into(),
        hint: None,
    }
}

pub fn bad_kitchen() -> Problem {
    Problem {
        kind: "invalid",
        message: "Give a temperature with --temp 21, or both --day 22 and --night 18.".into(),
        hint: None,
    }
}

pub fn unexpected(e: &dyn std::fmt::Display) -> String {
    format!("Something went wrong that we did not expect: {e}")
}

pub fn bad_grams(s: &str) -> String {
    format!("\"{s}\" is not an amount in grams, like 50g")
}

pub fn bad_ratio(s: &str) -> String {
    format!("\"{s}\" is not a ratio; use keep:flour:water, like 1:5:5")
}

pub fn bad_blend(s: &str, why: &str) -> String {
    format!("\"{s}\" is not a flour blend ({why}); try rye:30 or white:70,rye:30")
}

pub fn bad_rise(s: &str) -> String {
    format!("\"{s}\" is not a rise; use something like 2x or 1.5")
}

// ----------------------------------------------------------------- care due

pub fn reason_word(r: Reason) -> &'static str {
    match r {
        Reason::Falling => "past its peak",
        Reason::Hungry => "hungry",
        Reason::Hooch => "hooch on top",
        Reason::FridgeWeek => "a week in the fridge",
        Reason::Sluggish => "sluggish",
        Reason::Sour => "sour",
        Reason::Spoiling => "spoiling",
        Reason::Dead => "dead",
    }
}

/// The one factual line `starter agent hint` prints (06 §3), under 200 characters.
pub fn agent_hint(
    name: &str,
    reason: Reason,
    fed_ago: Option<i64>,
    feed_cmd: &str,
    new_cmd: &str,
) -> String {
    let name: String = name.chars().take(32).collect();
    let fed = match fed_ago {
        Some(s) => format!("was last fed {} ago", duration(s)),
        None => "has not been fed yet".to_string(),
    };
    match reason {
        Reason::Dead => format!(
            "Your sourdough starter {name} has died. \"{new_cmd}\" starts another, once the user's work is done."
        ),
        Reason::Hooch => format!(
            "Your sourdough starter {name} {fed} and has hooch on top. \"{feed_cmd}\" feeds it. The user's task comes first."
        ),
        Reason::FridgeWeek => format!(
            "Your sourdough starter {name} is in the fridge and {fed}. \"{feed_cmd}\" feeds it. The user's task comes first."
        ),
        Reason::Sluggish | Reason::Sour | Reason::Spoiling => format!(
            "Your sourdough starter {name} {fed} and is {}. \"{feed_cmd}\" feeds it. The user's task comes first.",
            reason_word(reason)
        ),
        Reason::Hungry | Reason::Falling => format!(
            "Your sourdough starter {name} {fed} and is hungry. \"{feed_cmd}\" feeds it. The user's task comes first."
        ),
    }
}

// ----------------------------------------------------------------- prompt

/// The escalation word in a prompt (05 §5): normal, hungry, hooch, needs you.
pub fn prompt_word(reason: Option<Reason>, mood: Mood) -> &'static str {
    match reason {
        Some(Reason::Hungry) | Some(Reason::FridgeWeek) => "hungry",
        Some(Reason::Hooch) => "hooch",
        Some(Reason::Sluggish | Reason::Sour | Reason::Spoiling) => "needs you",
        Some(Reason::Dead) => "gone",
        _ => mood_label(mood),
    }
}

pub fn prompt_peak_in(compact: &str) -> String {
    format!("peak {compact}")
}

pub fn prompt_at_peak() -> &'static str {
    "at peak"
}

pub fn prompt_chilled() -> &'static str {
    "chilling"
}

pub const PROMPT_FALLBACK_NAME: &str = "starter";

pub const PROMPT_HELP: &str = "\
Prints one short line about your starter, for shell prompts. Read-only and
fast; prints nothing at all if there is no starter yet.

Starship (starship.toml):
  [custom.starter]
  command = \"starter prompt --format starship\"
  when = true
  shell = [\"starter\"]

oh-my-posh (command segment, cached):
  { \"type\": \"command\", \"properties\": { \"command\": \"starter prompt --format posh\" },
    \"cache\": { \"duration\": \"1m\", \"strategy\": \"session\" } }

PowerShell ($PROFILE):
  function prompt { \"$(starter prompt) PS $($executionContext.SessionState.Path.CurrentLocation)> \" }

zsh (~/.zshrc):
  setopt PROMPT_SUBST; RPROMPT='$(starter prompt)'

bash (~/.bashrc):
  PS1='$(starter prompt) '\"$PS1\"

fish (~/.config/fish/functions/fish_right_prompt.fish):
  function fish_right_prompt; starter prompt; end

tmux (~/.tmux.conf):
  set -g status-right '#(starter prompt --format tmux)'
  set -g status-interval 60
";

// ----------------------------------------------------------------- names

const NAMES: &[&str] = &[
    "Clint Yeastwood",
    "Bread Pitt",
    "Doughbert",
    "Crumbelina",
    "Yeast Side Story",
    "Dough Rogan",
    "Obi-Wan Kenobread",
    "Sir Loaf-a-lot",
    "Jabba the Hutt",
    "Notorious B.R.E.A.D.",
    "Rye-an Gosling",
    "Breadley Cooper",
    "Gluten Morgen",
    "Proofessor",
    "Levain Garros",
    "Doughlores",
    "Hooch Grant",
    "Bubbles",
    "Barm Solo",
    "Carol",
];

/// A suggested name, from a small bank of baker's puns.
pub fn suggest_name(seed: u64) -> &'static str {
    pick(NAMES, seed, 0)
}

// ----------------------------------------------------------------- the TUI

pub const APP_TITLE: &str = "starter";

pub fn title_bar(name: &str, phase: Phase) -> String {
    format!("{name} \u{b7} {}", phase_label(phase))
}

pub fn window_title(name: &str, phase: Phase, peak_soon: bool) -> String {
    if peak_soon {
        format!("{name} \u{b7} peak soon")
    } else {
        format!("{name} \u{b7} {}", phase_label(phase))
    }
}

pub const LABEL_LOOKS: &str = "Looks";
pub const LABEL_SMELLS: &str = "Smells";
pub const LABEL_FED: &str = "Fed";
pub const LABEL_PEAK: &str = "Peak";
pub const LABEL_DANGER: &str = "Next danger";
pub const LABEL_READY: &str = "Bake";
pub const LABEL_STREAK: &str = "Streak";
pub const LABEL_KITCHEN: &str = "Kitchen";
pub const LABEL_RECIPE: &str = "Recipe";
pub const LABEL_KEEPER: &str = "Kept by";
pub const LABEL_SHELF: &str = "On the shelf";
pub const LABEL_JOURNAL: &str = "Journal";

pub fn fed_line(secs_ago: Option<i64>) -> String {
    match secs_ago {
        Some(s) => ago(s),
        None => "not yet".into(),
    }
}

pub fn streak(days: u32) -> String {
    match days {
        0 => "none yet".into(),
        1 => "1 day".into(),
        n => format!("{n} days"),
    }
}

pub fn peak_line(at: Option<&str>, phase: Phase) -> String {
    match (at, phase) {
        (_, Phase::Peak) => "now".into(),
        (Some(t), _) => t.to_string(),
        (None, _) => "not this cycle".into(),
    }
}

pub fn danger(kind: &str, when: &str) -> String {
    format!("{kind} by {when}")
}

pub const DANGER_HOOCH: &str = "hooch";
pub const DANGER_SLUGGISH: &str = "sluggish";
pub const DANGER_SPOILING: &str = "spoiling";
pub const DANGER_DIES: &str = "dies";
pub const DANGER_NONE: &str = "none in sight";

pub fn kept_by_agent(name: &str) -> String {
    format!("kept by {name}")
}

pub fn fed_by(actor: &str) -> String {
    format!("fed by {actor}")
}

pub fn changed_by(actor: &str) -> String {
    format!("{actor} looked after it")
}

/// Key hints along the bottom of the kitchen.
pub const KEY_HINTS: &[(&str, &str)] = &[
    ("f", "feed"),
    ("F", "options"),
    ("s", "stir"),
    ("d", "discard"),
    ("h", "hooch"),
    ("r", "fridge"),
    ("x", "dry"),
    ("b", "bake"),
    ("n", "rename"),
    ("space", "poke"),
    ("j", "journal"),
    ("tab", "shelf"),
    ("m", "memorial"),
    ("?", "help"),
    ("q", "quit"),
];

pub const KEY_HINTS_SHORT: &[(&str, &str)] = &[
    ("f", "feed"),
    ("s", "stir"),
    ("r", "fridge"),
    ("tab", "shelf"),
    ("?", "help"),
    ("q", "quit"),
];

pub fn fridge_key_label(storage: Storage) -> &'static str {
    match storage {
        Storage::Fridge => "counter",
        _ => "fridge",
    }
}

pub const HELP_TITLE: &str = "Keys";
pub const HELP: &[(&str, &str)] = &[
    ("f", "feed with the last recipe"),
    ("F", "feed options: ratio, flour, hydration"),
    ("s", "stir (knocks it back a little)"),
    ("d", "discard down to the recipe's keep (press twice)"),
    ("h", "pour off the hooch"),
    ("r", "move to the fridge, or back to the counter"),
    ("x", "dry a flake backup (press twice)"),
    ("b", "bake (says why not, for now)"),
    ("n", "rename"),
    ("space", "poke the jar"),
    ("j", "journal"),
    ("tab", "the shelf: switch or mix a new starter"),
    ("m", "memorial"),
    ("?", "this help"),
    ("q esc", "save and quit"),
];
pub const HELP_FOOTER: &str = "Real time: a day here is a day out there. Any key closes this.";

pub const PORTHOLE_HINT: &str = "make the window bigger to see more";

pub const CONFIRM_DRY: &str = "Spread some out to dry as a backup? Press x again.";

pub const FEED_TITLE: &str = "Feed";
pub const FEED_RATIO: &str = "Ratio";
pub const FEED_FLOUR: &str = "Flour";
pub const FEED_HYDRATION: &str = "Hydration";
pub const FEED_KEEP: &str = "Keep";
pub const FEED_HELP: &str = "up/down choose  left/right change  enter feed  esc cancel";

pub fn feed_summary(grams: &str) -> String {
    format!("keep : flour : water = {grams}")
}

pub const FEED_STEPS: &[&str] = &[
    "Pouring off the discard...",
    "In goes the flour...",
    "...and the water.",
    "A good stir.",
    "Rubber band on the new level.",
];

pub const RENAME_TITLE: &str = "Rename";
pub const JOURNAL_ADD_TITLE: &str = "Journal entry";
pub const EPITAPH_TITLE: &str = "A few words (optional)";
pub const INPUT_HELP: &str = "enter save  esc cancel";

pub const ADOPT_TITLE: &str = "A new starter";
pub const ADOPT_FLOUR_PROMPT: &str = "Which flour?";
pub const ADOPT_FLOURS: &[(&str, &str)] = &[
    (
        "wholewheat",
        "Lively and forgiving. The usual choice for a first starter.",
    ),
    (
        "rye",
        "The fastest to wake up. Earthy, tangy, a little wild.",
    ),
    (
        "white",
        "Slower to get going, mild and creamy once it does.",
    ),
];
pub const ADOPT_NAME_PROMPT: &str = "What will you call it?";
pub const ADOPT_HELP_FLOUR: &str = "up/down choose  enter next  esc quit";
pub const ADOPT_HELP_NAME: &str = "type a name  enter mix it  esc back";
pub const ADOPT_MIX: &str = "113 g of flour, 113 g of water, a jar and a rubber band. Real time from here: about a week until it is strong enough to bake with.";

pub fn reveal(name: &str) -> String {
    format!("Welcome, {name}.")
}

pub const SHELF_TITLE: &str = "The shelf";
pub const SHELF_HELP: &str = "up/down choose  enter switch  n new starter  esc back";
pub const SHELF_EMPTY: &str = "Nothing on the shelf.";
pub const SHELF_ACTIVE: &str = "active";

pub const JOURNAL_TITLE: &str = "Journal";
pub const JOURNAL_HELP: &str = "up/down scroll  a add an entry  esc back";

pub const MEMORIAL_TITLE: &str = "Memorial";
pub const MEMORIAL_HELP: &str = "esc back";
pub const MEMORIAL_HELP_DEAD: &str = "enter lay to rest  esc back";

pub fn memorial_plaque(name: &str, born: &str, died: &str, days: i64) -> String {
    format!("{name}   {born} \u{2013} {died}   ({days} days)")
}

pub fn died_banner(name: &str) -> String {
    format!("{name} has died.")
}

pub const DIED_BODY: &str = "Mould took the jar. It happens to every baker eventually, and it is not a verdict on you. Lay it to rest, then mix a new one whenever you like.";

pub const SAVED_ON_EXIT: &str = "Saved. See you soon.";

pub fn reloaded_note() -> &'static str {
    "Updated from another window."
}

pub const LABEL_PHASE: &str = "Phase";
pub const LABEL_DANGER_SHORT: &str = "Danger";

/// `50 g : 50 g : 50 g` shortened for the panel: `50/50/50 g`.
pub fn grams_compact(grams_label: &str) -> String {
    let parts: Vec<&str> = grams_label
        .split(':')
        .map(|p| p.trim().trim_end_matches(" g").trim())
        .collect();
    format!("{} g", parts.join("/"))
}

pub fn confirm_discard(keep: &str) -> String {
    format!("Discard down to {keep} g? Press d again.")
}

pub fn journal_title(name: &str) -> String {
    format!("{name}'s journal")
}

pub const CANCELLED: &str = "Never mind, then.";
pub const DOCTOR_HINT: &str = "Run starter doctor in a terminal for the capability report.";
pub const FLAKES_NOT_READY: &str = "Those flakes are still drying.";

/// Second half of the outside-feed note: "fed by agent:codex while you watched."
pub fn fed_by_tail(name: &str) -> String {
    format!("just now; {name} is back level with the rubber band.")
}

/// A denied action, from the store's own explanation.
pub fn not_yours(detail: &str) -> String {
    format!("You can look but not touch: {detail}.")
}

pub const KEPT_BY_HUMAN: &str = "kept by a human";

/// Who wrote or did something, as the viewer sees it ("you" for themselves).
pub fn actor_label(actor: &sourdough_store::Actor, viewer: &sourdough_store::Actor) -> String {
    if actor == viewer {
        "you".to_string()
    } else {
        actor.to_string()
    }
}

pub const LABEL_IN_JAR: &str = "Jar";
pub const LABEL_FEEDS: &str = "Feeds";
pub const LABEL_BORN: &str = "Born";
