//! Loaf cards and README media for the sourdough starter.
//!
//! A baked [`Loaf`] becomes a shareable card in one of five formats with
//! [`render_card`]. The same layout drives every format: the loaf exterior
//! and crumb side by side above the starter's name, the loaf number, bake
//! date and starter age, meters for spring, ear and crumb, the crust and
//! crumb in words, the tasting note, the keeper and the share code.
//!
//! Output is a pure function of the loaf and the options: no clock, no
//! unseeded randomness, so the same call always returns the same bytes.
//!
//! ```
//! use sourdough_export::{CardFormat, CardOptions, render_card};
//! use sourdough_render::loaf_presets::{LoafPreset, loaf};
//!
//! let opts = CardOptions { loaf_number: Some(12), ..CardOptions::default() };
//! let txt = render_card(&loaf(LoafPreset::Great), CardFormat::Txt, &opts).unwrap();
//! assert!(String::from_utf8(txt).unwrap().contains("loaf #12"));
//! ```
//!
//! Design: docs/architecture/04-bake-and-loaf.md section 6.

use std::fmt;

use sourdough_render::ColorTier;
use sourdough_sim::Loaf;

pub mod card;
pub mod font;
pub mod gifenc;
pub mod raster;

/// The card's output format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardFormat {
    /// SGR-coloured text in the chosen colour tier; pastes into a terminal.
    Ansi,
    /// Plain Unicode with no colour: density glyphs for the art.
    Txt,
    /// A standalone page holding a `<pre>` of coloured spans on a dark background.
    Html,
    /// A PNG image with the art at `scale` and text in a bitmap font.
    Png,
    /// An animated GIF: the slice reveal, ending on the crumb.
    Gif,
}

impl CardFormat {
    pub const ALL: [CardFormat; 5] = [
        CardFormat::Ansi,
        CardFormat::Txt,
        CardFormat::Html,
        CardFormat::Png,
        CardFormat::Gif,
    ];

    /// Lowercase name, as on the command line.
    pub fn name(self) -> &'static str {
        match self {
            CardFormat::Ansi => "ansi",
            CardFormat::Txt => "txt",
            CardFormat::Html => "html",
            CardFormat::Png => "png",
            CardFormat::Gif => "gif",
        }
    }

    /// The usual file extension.
    pub fn extension(self) -> &'static str {
        match self {
            CardFormat::Ansi => "ans",
            CardFormat::Txt => "txt",
            CardFormat::Html => "html",
            CardFormat::Png => "png",
            CardFormat::Gif => "gif",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "ansi" | "ans" => Some(CardFormat::Ansi),
            "txt" | "text" => Some(CardFormat::Txt),
            "html" | "htm" => Some(CardFormat::Html),
            "png" => Some(CardFormat::Png),
            "gif" => Some(CardFormat::Gif),
            _ => None,
        }
    }

    /// Whether the output is text (UTF-8) rather than binary.
    pub fn is_text(self) -> bool {
        matches!(self, CardFormat::Ansi | CardFormat::Txt | CardFormat::Html)
    }
}

/// What to put on the card besides the loaf, and how to draw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardOptions {
    /// Shown as "loaf #12" next to the starter's name.
    pub loaf_number: Option<u32>,
    /// A shareable loaf code printed on the card.
    pub code: Option<String>,
    /// Colour tier for the ANSI format. Other formats ignore it.
    pub color: ColorTier,
    /// Output pixels per canvas pixel for PNG and GIF. Text is drawn at a
    /// third of this (at least one pixel per font pixel).
    pub scale: u32,
}

impl Default for CardOptions {
    fn default() -> Self {
        Self {
            loaf_number: None,
            code: None,
            color: ColorTier::TrueColor,
            scale: 6,
        }
    }
}

/// Why a card could not be produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    /// The PNG or GIF encoder failed.
    Encode(String),
    /// The options make no sense, e.g. a zero scale.
    BadOptions(String),
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExportError::Encode(e) => write!(f, "could not encode the card: {e}"),
            ExportError::BadOptions(e) => write!(f, "bad card options: {e}"),
        }
    }
}

impl std::error::Error for ExportError {}

/// Render `loaf` as a card in `format`. Text formats return UTF-8.
pub fn render_card(
    loaf: &Loaf,
    format: CardFormat,
    opts: &CardOptions,
) -> Result<Vec<u8>, ExportError> {
    if matches!(format, CardFormat::Png | CardFormat::Gif) && !(1..=16).contains(&opts.scale) {
        return Err(ExportError::BadOptions(format!(
            "scale must be 1 to 16, not {}",
            opts.scale
        )));
    }
    match format {
        CardFormat::Ansi => Ok(card::ansi(loaf, opts)),
        CardFormat::Txt => Ok(card::txt(loaf, opts)),
        CardFormat::Html => Ok(card::html(loaf, opts)),
        CardFormat::Png => card::png(loaf, opts),
        CardFormat::Gif => card::gif(loaf, opts),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sourdough_render::loaf_presets::{LoafPreset, loaf};

    #[test]
    fn dates() {
        assert_eq!(card::format_date(0), "1 Jan 1970");
        assert_eq!(card::format_date(1_797_235_200), "14 Dec 2026");
        assert_eq!(card::format_date(951_782_400), "29 Feb 2000");
        assert_eq!(card::format_date(-86_400), "31 Dec 1969");
    }

    #[test]
    fn agent_keepers_get_a_mark() {
        let mut l = loaf(LoafPreset::Great);
        l.starter.keeper = "agent:codex".into();
        let lines = card::plain_lines(&l, &CardOptions::default());
        let kept = lines.iter().find(|s| s.contains("kept by")).unwrap();
        assert!(kept.contains("codex [agent]"), "{kept}");
        l.starter.keeper = "sam+agent:codex".into();
        let lines = card::plain_lines(&l, &CardOptions::default());
        let kept = lines.iter().find(|s| s.contains("kept by")).unwrap();
        assert!(kept.contains("sam and codex [agent]"), "{kept}");
    }

    #[test]
    fn hostile_text_stays_in_its_box() {
        let mut l = loaf(LoafPreset::Great);
        l.starter.name = "Bad\x1b[31mName\u{1F35E}".into();
        l.tasting_note = "x".repeat(400);
        let out = render_card(&l, CardFormat::Txt, &CardOptions::default()).unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(!s.contains('\x1b'));
        for line in s.lines() {
            assert!(line.chars().count() <= card::CARD_COLS, "{line}");
        }
    }
}
