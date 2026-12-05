//! Loaf cards: the one place the card exporter (`sourdough-export`) is called.

use sourdough_export::{CardFormat, CardOptions, render_card};
use sourdough_render::ColorTier;
use sourdough_sim::Loaf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Ansi,
    Txt,
    Html,
    Png,
    Gif,
}

impl Format {
    fn export(self) -> CardFormat {
        match self {
            Format::Ansi => CardFormat::Ansi,
            Format::Txt => CardFormat::Txt,
            Format::Html => CardFormat::Html,
            Format::Png => CardFormat::Png,
            Format::Gif => CardFormat::Gif,
        }
    }

    pub fn ext(self) -> &'static str {
        self.export().extension()
    }

    pub fn name(self) -> &'static str {
        self.export().name()
    }

    /// Text a terminal can show, rather than a picture.
    pub fn is_text(self) -> bool {
        self.export().is_text()
    }
}

/// What goes on the card besides the loaf.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub number: Option<u32>,
    pub code: Option<String>,
    pub color: ColorTier,
    pub scale: u32,
}

/// Renders a card. The error is a one-line reason.
pub fn render(loaf: &Loaf, format: Format, spec: &Spec) -> Result<Vec<u8>, String> {
    let opts = CardOptions {
        loaf_number: spec.number,
        code: spec.code.clone(),
        color: spec.color,
        scale: spec.scale,
    };
    render_card(loaf, format.export(), &opts).map_err(|e| e.to_string())
}
