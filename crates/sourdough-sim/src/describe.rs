//! Prose for `starter status --text`, screen readers and agents
//! (05-cli-and-data §2). Built only from the `Observation` (plus names and
//! times the caller supplies), so the words always agree with the picture.

use jiff::Timestamp;
use jiff::tz::{Offset, TimeZone};

use crate::forecast::Forecast;
use crate::observation::{Note, Observation, Phase, Storage};

/// Context the observation does not carry.
#[derive(Debug, Clone, Copy)]
pub struct DescribeContext<'a> {
    pub name: &'a str,
    pub age_days: f64,
    pub keeper: Option<&'a str>,
    pub now: Timestamp,
    pub fed_at: Option<Timestamp>,
    pub forecast: Option<&'a Forecast>,
    /// The keeper's UTC offset, for clock times ("around 22:00 today"). The
    /// caller works it out; this crate never looks at local time. `None` gives
    /// relative times ("in about 5 h").
    pub utc_offset: Option<Offset>,
}

fn note_word(n: Note) -> &'static str {
    match n {
        Note::Floury => "floury",
        Note::Funky => "funky",
        Note::GymSock => "like a gym sock",
        Note::Fruity => "fruity",
        Note::GreenApple => "of green apple",
        Note::Yoghurty => "yoghurty",
        Note::Beery => "beery",
        Note::Tangy => "tangy",
        Note::Vinegar => "of vinegar",
        Note::Acetone => "of nail-polish remover",
        Note::Cheesy => "cheesy",
        Note::Rotten => "rotten",
    }
}

fn join(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [a] => (*a).to_string(),
        [a, b] => format!("{a} and {b}"),
        _ => {
            let (last, rest) = words.split_last().unwrap_or((&"", &[]));
            format!("{} and {last}", rest.join(", "))
        }
    }
}

fn duration(secs: i64) -> String {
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

fn when(t: Timestamp, ctx: &DescribeContext) -> String {
    let Some(offset) = ctx.utc_offset else {
        return format!("in about {}", duration(t.as_second() - ctx.now.as_second()));
    };
    let tz = TimeZone::fixed(offset);
    // Round to the nearest ten minutes: forecasts are not that precise.
    let rounded = Timestamp::from_second((t.as_second() + 300).div_euclid(600) * 600).unwrap_or(t);
    let local = rounded.to_zoned(tz.clone());
    let today = ctx.now.to_zoned(tz).date();
    let days = (local.date() - today).get_days();
    let part = match local.hour() {
        5..=11 => "morning",
        12..=16 => "afternoon",
        17..=21 => "evening",
        _ => "night",
    };
    match days {
        0 => format!("around {} today", local.strftime("%H:%M")),
        1 => format!("tomorrow {part}"),
        2..=6 => format!("on {} {part}", local.strftime("%A")),
        _ => format!("around {}", local.strftime("%a %-d %b")),
    }
}

fn dome_phrase(o: &Observation) -> &'static str {
    let near_top = o.rise >= o.high_water - 0.1;
    if o.dome > 0.5 {
        "a domed surface, still climbing"
    } else if o.dome > 0.15 {
        "a gently domed surface"
    } else if o.dome >= -0.15 && o.rise > 1.3 && near_top {
        "a full dome that is just starting to flatten"
    } else if o.dome < -0.15 {
        "a sunken, concave surface"
    } else {
        "a flat surface"
    }
}

fn bubbles(o: &Observation) -> &'static str {
    if o.activity > 0.5 && o.bubble_size > 0.5 {
        "many large bubbles"
    } else if o.activity > 0.3 {
        "plenty of bubbles"
    } else if o.activity > 0.08 {
        "a few bubbles"
    } else if o.activity > 0.02 {
        "an occasional bubble"
    } else {
        "hardly a bubble"
    }
}

fn advice(o: &Observation) -> &'static str {
    match o.phase {
        Phase::Newborn => "Just flour and water so far; often nothing shows on the first day.",
        Phase::FalseRise => {
            "This early burst is bacteria, not yet yeast: the false rise. Keep feeding."
        }
        Phase::Quiet => "Quiet is normal around now. Keep feeding.",
        Phase::Rising => "Still climbing.",
        Phase::Peak => "This is close to peak: a good time to feed or bake.",
        Phase::Falling => "Past its peak and starting to fall; feed it soon.",
        Phase::Hungry => "It has run out of food: time to feed.",
        Phase::Hooch => "Hungry. Pour off or stir in the hooch, then feed.",
        Phase::Sluggish => "Sluggish after a long wait; it will take several feeds to bounce back.",
        Phase::Sour => "Sour and weak. Daily feeds can still bring it back.",
        Phase::Spoiling => "Feed it now; it may still recover, but it is close to the end.",
        Phase::Chilled => "Resting in the fridge; it needs a feed about once a week.",
        Phase::Dead => "Mould has taken the jar.",
        Phase::Dried => "Dried to flakes, dormant until revived.",
    }
}

fn hooch_sentence(o: &Observation) -> Option<String> {
    if o.hooch_depth < 0.012 {
        return None;
    }
    let colour = match o.hooch_darkness {
        d if d < 0.2 => "clear",
        d if d < 0.45 => "amber",
        d if d < 0.75 => "dark",
        _ => "near-black",
    };
    let size = if o.hooch_depth > 0.06 {
        "a thick"
    } else {
        "a thin"
    };
    Some(format!("There is {size} layer of {colour} hooch on top."))
}

fn spoilage_sentence(o: &Observation) -> Option<&'static str> {
    match o.spoilage {
        s if s < 0.05 => None,
        s if s < 0.3 => Some("There is a pink streak in it."),
        s if s < 0.7 => Some("Pink streaks and specks of mould are spreading."),
        _ => Some("Fuzzy mould covers most of the surface."),
    }
}

/// A short paragraph like the `starter status --text` example in 05-cli-and-data §2.
pub fn describe(o: &Observation, ctx: &DescribeContext) -> String {
    let mut lines: Vec<String> = Vec::new();
    let day = ctx.age_days.max(0.0).floor() as i64;
    let place = match o.storage {
        Storage::Counter => "on the counter",
        Storage::Fridge => "in the fridge",
        Storage::Dried => "dried to flakes",
    };
    let keeper = ctx
        .keeper
        .map(|k| format!(" Kept by {k}."))
        .unwrap_or_default();
    if o.phase == Phase::Dead {
        lines.push(format!("{}, day {day}. It has died.{keeper}", ctx.name));
    } else {
        lines.push(format!("{}, day {day}, {place}.{keeper}", ctx.name));
    }

    if o.phase != Phase::Dead && o.phase != Phase::Dried {
        let mut look = if o.rise < 1.08 {
            format!(
                "Level with the rubber band, with {}; {}",
                dome_phrase(o),
                bubbles(o)
            )
        } else {
            format!(
                "Risen to about {:.1}x with {}; {}",
                o.rise,
                dome_phrase(o),
                bubbles(o)
            )
        };
        if o.high_water - o.rise > 0.2 {
            look.push_str(&format!(
                ". Streaks on the glass show it reached {:.1}x",
                o.high_water
            ));
        }
        look.push('.');
        if let Some(h) = hooch_sentence(o) {
            look.push(' ');
            look.push_str(&h);
        }
        lines.push(look);
    }
    if let Some(s) = spoilage_sentence(o) {
        lines.push(s.to_string());
    }

    let words: Vec<&str> = o.smell.iter().map(|n| note_word(*n)).collect();
    let smell = if words.is_empty() {
        String::new()
    } else {
        format!("Smells {}. ", join(&words))
    };
    lines.push(format!("{smell}{}", advice(o)));

    if o.phase != Phase::Dead {
        let fed = match ctx.fed_at {
            Some(t) => format!("Fed {} ago.", duration(ctx.now.as_second() - t.as_second())),
            None => "Not fed yet.".to_string(),
        };
        let mut next: Vec<String> = Vec::new();
        if let Some(f) = ctx.forecast {
            let mut soon: Vec<(Timestamp, &str)> = [
                (f.peak_at, "peak"),
                (f.hungry_at, "will be hungry"),
                (f.hooch_at, "hooch"),
            ]
            .into_iter()
            .filter_map(|(t, what)| t.map(|t| (t, what)))
            .collect();
            soon.sort_by_key(|(t, _)| *t);
            next = soon
                .iter()
                .take(2)
                .map(|(t, what)| format!("{what} {}", when(*t, ctx)))
                .collect();
            if next.len() < 2 {
                if let Some(t) = f.spoiling_at {
                    next.push(format!("will start to spoil {}", when(t, ctx)));
                } else if let Some(t) = f.dies_at {
                    next.push(format!("will die {}", when(t, ctx)));
                }
            }
        }
        if next.is_empty() {
            lines.push(fed);
        } else {
            lines.push(format!("{fed} Next: {}.", next.join("; ")));
        }
        let ready = match (o.ready_to_bake, o.phase) {
            (false, _) => "not yet",
            (true, Phase::Hungry | Phase::Hooch | Phase::Falling) => {
                "yes, once fed and risen again"
            }
            (true, _) => "yes",
        };
        lines.push(format!("Ready to bake: {ready}."));
    }
    lines.join("\n")
}
