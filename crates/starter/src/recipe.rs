//! Feed recipes in real grams: the last one used, parsing of `--keep 50g`,
//! `--ratio 1:5:5` and `--blend rye:30`, and the presets the TUI offers.

use serde::Serialize;
use sourdough_sim::{Action, FlourMix, Outcome};
use sourdough_store::{Event, EventKind, StarterFile};

use crate::copy;

/// Starter kept, in grams, when there is no previous feed to copy.
pub const DEFAULT_KEEP_G: f64 = 50.0;

/// One feed: how much starter is kept and how much flour and water go in.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Recipe {
    pub keep_g: f64,
    pub flour_g: f64,
    pub water_g: f64,
    pub flour: FlourMix,
}

impl Recipe {
    /// 1:1:1 with the flour the starter was born on.
    pub fn default_for(file: &StarterFile) -> Recipe {
        Recipe {
            keep_g: DEFAULT_KEEP_G,
            flour_g: DEFAULT_KEEP_G,
            water_g: DEFAULT_KEEP_G,
            flour: file.starter.genome.birth_flour,
        }
    }

    /// The most recent successful feed in the log, if any.
    pub fn last_in(events: &[Event]) -> Option<Recipe> {
        events.iter().rev().find_map(|e| match &e.event {
            EventKind::Action { action, outcome } => match (action, outcome.as_ref()) {
                (
                    Action::Feed {
                        keep_g,
                        flour_g,
                        water_g,
                        flour,
                    },
                    Outcome::Fed { .. },
                ) => Some(Recipe {
                    keep_g: *keep_g,
                    flour_g: *flour_g,
                    water_g: *water_g,
                    flour: *flour,
                }),
                _ => None,
            },
            _ => None,
        })
    }

    /// The last recipe, or the default for this starter.
    pub fn last_or_default(file: &StarterFile, events: &[Event]) -> Recipe {
        Recipe::last_in(events).unwrap_or_else(|| Recipe::default_for(file))
    }

    pub fn action(&self) -> Action {
        Action::Feed {
            keep_g: self.keep_g,
            flour_g: self.flour_g,
            water_g: self.water_g,
            flour: self.flour,
        }
    }

    /// Ratio of fresh flour to starter kept (1.0 for 1:1:1).
    pub fn ratio(&self) -> f64 {
        if self.keep_g > 0.0 {
            self.flour_g / self.keep_g
        } else {
            0.0
        }
    }

    /// Water to flour, percent.
    pub fn hydration_pct(&self) -> f64 {
        if self.flour_g > 0.0 {
            self.water_g / self.flour_g * 100.0
        } else {
            0.0
        }
    }

    /// `1:1:1`, `1:5:5`, `1:2:1.6`: keep : flour : water, relative to the keep.
    pub fn ratio_label(&self) -> String {
        if self.keep_g <= 0.0 {
            return "0:0:0".into();
        }
        format!(
            "1:{}:{}",
            short(self.flour_g / self.keep_g),
            short(self.water_g / self.keep_g)
        )
    }

    /// `50 g : 50 g : 50 g`.
    pub fn grams_label(&self) -> String {
        format!(
            "{} g : {} g : {} g",
            short(self.keep_g),
            short(self.flour_g),
            short(self.water_g)
        )
    }

    /// Sets the flour and water from a ratio applied to the current keep.
    pub fn with_ratio(mut self, r: Ratio) -> Recipe {
        self.flour_g = round_g(self.keep_g * r.flour / r.keep);
        self.water_g = round_g(self.keep_g * r.water / r.keep);
        self
    }

    /// Keeps the flour, sets the water for a hydration in percent.
    pub fn with_hydration(mut self, pct: f64) -> Recipe {
        self.water_g = round_g(self.flour_g * pct / 100.0);
        self
    }
}

/// A number without a trailing `.0`, to one decimal place.
pub fn short(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if (r - r.round()).abs() < 1e-9 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r:.1}")
    }
}

fn round_g(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// keep : flour : water.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ratio {
    pub keep: f64,
    pub flour: f64,
    pub water: f64,
}

/// The ratios offered in the TUI's feed options (03-tui §1).
pub const PRESET_RATIOS: [Ratio; 3] = [
    Ratio {
        keep: 1.0,
        flour: 1.0,
        water: 1.0,
    },
    Ratio {
        keep: 1.0,
        flour: 2.0,
        water: 2.0,
    },
    Ratio {
        keep: 1.0,
        flour: 5.0,
        water: 5.0,
    },
];

/// `50`, `50g`, `50 g`, `1.5kg`, `2oz`. Ounces are converted to grams.
pub fn parse_grams(s: &str) -> Result<f64, String> {
    let t = s.trim().to_ascii_lowercase();
    let (num, mult) = if let Some(n) = t.strip_suffix("kg") {
        (n, 1000.0)
    } else if let Some(n) = t.strip_suffix("oz") {
        (n, 28.349_523_125)
    } else if let Some(n) = t.strip_suffix('g') {
        (n, 1.0)
    } else {
        (t.as_str(), 1.0)
    };
    let v: f64 = num.trim().parse().map_err(|_| copy::bad_grams(s))?;
    if !v.is_finite() || v < 0.0 {
        return Err(copy::bad_grams(s));
    }
    Ok(v * mult)
}

/// `1:5:5` (keep : flour : water) or `1:5` (water equal to flour).
pub fn parse_ratio(s: &str) -> Result<Ratio, String> {
    let parts: Vec<&str> = s.split(':').map(str::trim).collect();
    let nums: Result<Vec<f64>, _> = parts.iter().map(|p| p.parse::<f64>()).collect();
    let bad = || copy::bad_ratio(s);
    let nums = nums.map_err(|_| bad())?;
    let r = match nums.as_slice() {
        [k, f] => Ratio {
            keep: *k,
            flour: *f,
            water: *f,
        },
        [k, f, w] => Ratio {
            keep: *k,
            flour: *f,
            water: *w,
        },
        _ => return Err(bad()),
    };
    if !(r.keep > 0.0 && r.flour >= 0.0 && r.water >= 0.0)
        || !(r.keep.is_finite() && r.flour.is_finite() && r.water.is_finite())
    {
        return Err(bad());
    }
    Ok(r)
}

/// A flour type by name.
pub fn parse_flour(s: &str) -> Option<FlourMix> {
    match s.trim().to_ascii_lowercase().as_str() {
        "white" | "bread" | "ap" | "plain" => Some(FlourMix::WHITE),
        "wholewheat" | "whole-wheat" | "wholemeal" | "whole" | "ww" => Some(FlourMix::WHOLEMEAL),
        "rye" => Some(FlourMix::RYE),
        _ => None,
    }
}

/// `rye` (all rye), `rye:30` (30 % rye, the rest `base`), or
/// `white:70,rye:30`. Parts are percentages and are normalised.
pub fn parse_blend(s: &str, base: FlourMix) -> Result<FlourMix, String> {
    let bad = |why: &str| copy::bad_blend(s, why);
    let mut parts: Vec<(FlourMix, f64)> = Vec::new();
    for item in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (name, pct) = match item.split_once(':') {
            Some((n, p)) => {
                let pct: f64 = p
                    .trim()
                    .trim_end_matches('%')
                    .parse()
                    .map_err(|_| bad("percentages are numbers"))?;
                (n, pct)
            }
            None => (item, 100.0),
        };
        let flour = parse_flour(name).ok_or_else(|| bad("flours are white, wholewheat and rye"))?;
        if !(pct.is_finite() && pct >= 0.0) {
            return Err(bad("percentages are positive"));
        }
        parts.push((flour, pct));
    }
    if parts.is_empty() {
        return Err(bad("it is empty"));
    }
    let total: f64 = parts.iter().map(|(_, p)| p).sum();
    let (mut w, mut m, mut r) = (0.0, 0.0, 0.0);
    for (f, p) in &parts {
        w += f.white * p;
        m += f.wholemeal * p;
        r += f.rye * p;
    }
    if total < 100.0 && parts.len() == 1 && s.contains(':') {
        let rest = 100.0 - total;
        w += base.white * rest;
        m += base.wholemeal * rest;
        r += base.rye * rest;
    }
    if w + m + r <= 0.0 {
        return Err(bad("it adds up to nothing"));
    }
    Ok(FlourMix::blend(w, m, r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grams() {
        assert_eq!(parse_grams("50g").unwrap(), 50.0);
        assert_eq!(parse_grams(" 25 ").unwrap(), 25.0);
        assert_eq!(parse_grams("1kg").unwrap(), 1000.0);
        assert!(parse_grams("lots").is_err());
        assert!(parse_grams("-5g").is_err());
    }

    #[test]
    fn ratios() {
        let r = parse_ratio("1:5:5").unwrap();
        assert_eq!((r.keep, r.flour, r.water), (1.0, 5.0, 5.0));
        let r = parse_ratio("1:2").unwrap();
        assert_eq!(r.water, 2.0);
        assert!(parse_ratio("0:1:1").is_err());
        assert!(parse_ratio("a:b").is_err());
        let rec = Recipe {
            keep_g: 20.0,
            flour_g: 20.0,
            water_g: 20.0,
            flour: FlourMix::WHITE,
        }
        .with_ratio(r);
        assert_eq!((rec.flour_g, rec.water_g), (40.0, 40.0));
        assert_eq!(rec.ratio_label(), "1:2:2");
    }

    #[test]
    fn blends() {
        let b = parse_blend("rye:30", FlourMix::WHITE).unwrap();
        assert!((b.rye - 0.3).abs() < 1e-9 && (b.white - 0.7).abs() < 1e-9);
        let b = parse_blend("white:70,rye:30", FlourMix::WHOLEMEAL).unwrap();
        assert!((b.white - 0.7).abs() < 1e-9 && b.wholemeal == 0.0);
        assert_eq!(parse_blend("rye", FlourMix::WHITE).unwrap(), FlourMix::RYE);
        assert!(parse_blend("spelt:20", FlourMix::WHITE).is_err());
        assert_eq!(copy::flour_label(&FlourMix::RYE), "rye");
        assert_eq!(
            copy::flour_label(&FlourMix::blend(70.0, 0.0, 30.0)),
            "70% white, 30% rye"
        );
    }
}
