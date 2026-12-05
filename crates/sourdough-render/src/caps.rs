//! Terminal capabilities the renderer adapts to. Detection lives elsewhere;
//! callers construct a [`Caps`] and pass it in.

/// How many colours the terminal can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ColorTier {
    /// 24-bit colour: the full pipeline.
    #[default]
    TrueColor,
    /// xterm 256-colour palette: nearest colour in OKLab with ordered dithering.
    Ansi256,
    /// The 16 ANSI colours: a hand-chosen mapping, no gradients.
    Ansi16,
    /// No colour (`NO_COLOR`): density glyphs and half blocks only.
    Mono,
}

impl ColorTier {
    pub const ALL: [ColorTier; 4] = [
        ColorTier::TrueColor,
        ColorTier::Ansi256,
        ColorTier::Ansi16,
        ColorTier::Mono,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ColorTier::TrueColor => "truecolor",
            ColorTier::Ansi256 => "256",
            ColorTier::Ansi16 => "16",
            ColorTier::Mono => "mono",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "truecolor" | "24bit" | "true" | "rgb" => Some(ColorTier::TrueColor),
            "256" | "ansi256" => Some(ColorTier::Ansi256),
            "16" | "ansi16" => Some(ColorTier::Ansi16),
            "mono" | "none" | "no_color" => Some(ColorTier::Mono),
            _ => None,
        }
    }

    /// The next tier, wrapping, for cycling in demos.
    pub fn next(self) -> Self {
        match self {
            ColorTier::TrueColor => ColorTier::Ansi256,
            ColorTier::Ansi256 => ColorTier::Ansi16,
            ColorTier::Ansi16 => ColorTier::Mono,
            ColorTier::Mono => ColorTier::TrueColor,
        }
    }
}

/// Which block glyphs the renderer may emit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum GlyphTier {
    /// `▀ ▄ █` only (plus `░▒▓` in mono). The baseline and design target.
    Half,
    /// Adds quadrants U+2596..U+259F for the detail overlay.
    #[default]
    Quad,
    /// Sextants, octants, braille. Never required by anything.
    Fine,
}

/// Terminal background, for chrome text legibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Background {
    #[default]
    Dark,
    Light,
}

/// Motion preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Motion {
    #[default]
    Full,
    /// No particles or shimmer; the caller redraws about once a second.
    Reduced,
}

/// Everything the renderer needs to know about the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Caps {
    pub color: ColorTier,
    pub glyphs: GlyphTier,
    pub background: Background,
    pub motion: Motion,
}

impl Caps {
    pub fn with_color(mut self, color: ColorTier) -> Self {
        self.color = color;
        self
    }
}
