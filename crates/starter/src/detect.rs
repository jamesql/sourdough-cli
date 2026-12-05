//! Terminal capability detection for `starter doctor` and (later) the TUI.
//!
//! Detection never blocks for long: terminal queries use a 100 ms timeout and
//! are skipped entirely when stdout or stdin is not a TTY.

use std::io::{self, IsTerminal, Read, Write};
use std::time::{Duration, Instant};

use crossterm::event::{self, Event};
use crossterm::terminal::{self, disable_raw_mode, enable_raw_mode};
use serde::Serialize;

const QUERY_TIMEOUT: Duration = Duration::from_millis(100);

/// Colour depth the terminal appears to support.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorTier {
    Mono,
    Truecolor,
    #[serde(rename = "256")]
    Ansi256,
    #[serde(rename = "16")]
    Ansi16,
}

impl ColorTier {
    pub fn as_str(self) -> &'static str {
        match self {
            ColorTier::Mono => "mono",
            ColorTier::Truecolor => "truecolor",
            ColorTier::Ansi256 => "256",
            ColorTier::Ansi16 => "16",
        }
    }
}

/// Result of a terminal inquiry that may time out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Inquiry {
    Yes,
    No,
    Unknown,
}

impl Inquiry {
    pub fn as_str(self) -> &'static str {
        match self {
            Inquiry::Yes => "yes",
            Inquiry::No => "no",
            Inquiry::Unknown => "unknown",
        }
    }
}

/// Light or dark terminal background, if detectable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Background {
    Light,
    Dark,
    Unknown,
}

impl Background {
    pub fn as_str(self) -> &'static str {
        match self {
            Background::Light => "light",
            Background::Dark => "dark",
            Background::Unknown => "unknown",
        }
    }
}

/// Plain detection snapshot. Other crates can map this into their own caps types.
#[derive(Debug, Clone, Serialize)]
pub struct Detect {
    /// Whether stdout is attached to a terminal.
    pub stdout_tty: bool,
    /// Whether stdin is attached to a terminal.
    pub stdin_tty: bool,
    /// Terminal width in columns, if known.
    pub cols: Option<u16>,
    /// Terminal height in rows, if known.
    pub rows: Option<u16>,
    /// Detected colour tier.
    pub color: ColorTier,
    /// Best-effort terminal identity from environment variables.
    pub terminal: String,
    /// Whether synchronized output (DEC mode 2026) is supported.
    pub synchronized_output: Inquiry,
    /// Terminal background lightness from OSC 11, if answered in time.
    pub background: Background,
    /// Whether reduced motion was requested via `STARTER_REDUCED_MOTION`.
    pub reduced_motion: bool,
}

impl Detect {
    /// Inspect the current process environment and, when both stdio streams are
    /// TTYs, briefly query the terminal for sync support and background colour.
    pub fn probe() -> Self {
        let stdout_tty = io::stdout().is_terminal();
        let stdin_tty = io::stdin().is_terminal();
        let (cols, rows) = terminal_size();
        let color = detect_color();
        let terminal = detect_terminal_name();
        let reduced_motion = reduced_motion_pref();

        let (synchronized_output, background) = if stdout_tty && stdin_tty {
            query_terminal()
        } else {
            (Inquiry::Unknown, Background::Unknown)
        };

        Self {
            stdout_tty,
            stdin_tty,
            cols,
            rows,
            color,
            terminal,
            synchronized_output,
            background,
            reduced_motion,
        }
    }
}

fn terminal_size() -> (Option<u16>, Option<u16>) {
    match terminal::size() {
        Ok((cols, rows)) => (Some(cols), Some(rows)),
        Err(_) => (None, None),
    }
}

fn detect_color() -> ColorTier {
    if env_nonempty("NO_COLOR") {
        return ColorTier::Mono;
    }

    // Terminal.app's truecolor story is patchy; prefer the 256-colour path.
    if env_eq_ignore_ascii("TERM_PROGRAM", "Apple_Terminal") {
        return ColorTier::Ansi256;
    }

    if let Ok(colorterm) = std::env::var("COLORTERM") {
        let v = colorterm.to_ascii_lowercase();
        if v == "truecolor" || v == "24bit" {
            return ColorTier::Truecolor;
        }
    }

    // Windows Terminal supports 24-bit colour but does not advertise it.
    if cfg!(windows) {
        return ColorTier::Truecolor;
    }

    if let Ok(term) = std::env::var("TERM") {
        if term.contains("256color") {
            return ColorTier::Ansi256;
        }
    }

    ColorTier::Ansi16
}

fn detect_terminal_name() -> String {
    if std::env::var_os("WT_SESSION").is_some() {
        return "Windows Terminal".to_string();
    }
    if let Ok(program) = std::env::var("TERM_PROGRAM") {
        if !program.is_empty() {
            return program;
        }
    }
    if let Ok(term) = std::env::var("TERM") {
        if !term.is_empty() {
            return term;
        }
    }
    "unknown".to_string()
}

fn reduced_motion_pref() -> bool {
    match std::env::var("STARTER_REDUCED_MOTION") {
        Ok(v) => matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        Err(_) => false,
    }
}

fn env_nonempty(key: &str) -> bool {
    std::env::var_os(key).is_some_and(|v| !v.is_empty())
}

fn env_eq_ignore_ascii(key: &str, expected: &str) -> bool {
    std::env::var(key)
        .map(|v| v.eq_ignore_ascii_case(expected))
        .unwrap_or(false)
}

struct RawModeGuard;

impl RawModeGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
    }
}

fn query_terminal() -> (Inquiry, Background) {
    match query_terminal_inner() {
        Ok(pair) => pair,
        Err(_) => (Inquiry::Unknown, Background::Unknown),
    }
}

fn query_terminal_inner() -> io::Result<(Inquiry, Background)> {
    // Restore cooked/raw state on every exit path, including early returns.
    let _raw = RawModeGuard::enter()?;

    // Drop any pending input so stale keypresses are not mistaken for replies.
    drain_pending_events();

    {
        let mut out = io::stdout();
        // DECRQM for synchronized output (mode 2026), then OSC 11 background.
        out.write_all(b"\x1b[?2026$p\x1b]11;?\x1b\\")?;
        out.flush()?;
    }

    let response = read_response(QUERY_TIMEOUT)?;
    Ok((
        parse_synchronized_output(&response),
        parse_background(&response),
    ))
}

fn drain_pending_events() {
    while event::poll(Duration::ZERO).unwrap_or(false) {
        let _ = event::read();
    }
}

fn read_response(timeout: Duration) -> io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    let deadline = Instant::now() + timeout;
    let mut stdin = io::stdin();

    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if !event::poll(remaining)? {
            break;
        }

        // Input is waiting. Read raw bytes so CSI/OSC replies are not discarded
        // by crossterm's event parser (unknown DECRPM sequences are skipped).
        let mut chunk = [0u8; 512];
        match stdin.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if response_complete(&buf) {
                    break;
                }
            }
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                // Fall back to consuming a parsed event if the OS read is not ready.
                if let Event::Key(key) = event::read()? {
                    // On Windows, ignore key-release duplicates.
                    if key.kind == event::KeyEventKind::Release {
                        continue;
                    }
                    match key.code {
                        event::KeyCode::Char(c) => buf.push(c as u8),
                        event::KeyCode::Esc => buf.push(0x1b),
                        _ => {}
                    }
                }
            }
            Err(err) => return Err(err),
        }
    }

    Ok(buf)
}

fn response_complete(buf: &[u8]) -> bool {
    let has_sync = find_decrpm(buf).is_some();
    let has_bg = find_osc11(buf).is_some();
    has_sync && has_bg
}

fn parse_synchronized_output(buf: &[u8]) -> Inquiry {
    match find_decrpm(buf) {
        Some(0) => Inquiry::No,
        Some(1..=4) => Inquiry::Yes,
        Some(_) => Inquiry::No,
        None => Inquiry::Unknown,
    }
}

/// Find `CSI ? 2026 ; Ps $ y` and return Ps.
fn find_decrpm(buf: &[u8]) -> Option<u8> {
    let needle = b"\x1b[?2026;";
    let mut rest = buf;
    while let Some(pos) = find_subslice(rest, needle) {
        let after = &rest[pos + needle.len()..];
        let digits_end = after
            .iter()
            .position(|b| !b.is_ascii_digit())
            .unwrap_or(after.len());
        if digits_end == 0 {
            rest = &after[1..];
            continue;
        }
        let ps: u8 = std::str::from_utf8(&after[..digits_end])
            .ok()?
            .parse()
            .ok()?;
        let tail = &after[digits_end..];
        if tail.starts_with(b"$y") {
            return Some(ps);
        }
        rest = after;
    }
    None
}

fn parse_background(buf: &[u8]) -> Background {
    let Some(rgb) = find_osc11(buf) else {
        return Background::Unknown;
    };
    let (r, g, b) = rgb;
    // Relative luminance (sRGB, Rec. 709). Mid-grey → treat as light so chrome
    // stays dark enough to read.
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if lum > 0.5 {
        Background::Light
    } else {
        Background::Dark
    }
}

/// Parse OSC 11 replies into linear 0..1 RGB.
fn find_osc11(buf: &[u8]) -> Option<(f64, f64, f64)> {
    // Forms: ESC ] 11 ; rgb:RRRR/GGGG/BBBB ST|BEL
    //    and: ESC ] 11 ; rgba:… (alpha ignored)
    let marker = b"\x1b]11;";
    let mut rest = buf;
    while let Some(pos) = find_subslice(rest, marker) {
        let after = &rest[pos + marker.len()..];
        let end = after
            .iter()
            .position(|&b| b == 0x07 || b == 0x1b)
            .unwrap_or(after.len());
        let payload = std::str::from_utf8(&after[..end]).ok()?;
        if let Some(rgb) = parse_osc_colour(payload) {
            return Some(rgb);
        }
        rest = &after[end.saturating_add(1)..];
    }
    None
}

fn parse_osc_colour(payload: &str) -> Option<(f64, f64, f64)> {
    let payload = payload.trim();
    let body = payload
        .strip_prefix("rgb:")
        .or_else(|| payload.strip_prefix("rgba:"))?;
    let mut parts = body.split('/');
    let r = parse_hex_component(parts.next()?)?;
    let g = parse_hex_component(parts.next()?)?;
    let b = parse_hex_component(parts.next()?)?;
    Some((r, g, b))
}

fn parse_hex_component(s: &str) -> Option<f64> {
    if s.is_empty() || s.len() > 4 {
        return None;
    }
    let value = u32::from_str_radix(s, 16).ok()?;
    let max = match s.len() {
        1 => 0xF,
        2 => 0xFF,
        3 => 0xFFF,
        4 => 0xFFFF,
        _ => return None,
    };
    Some(value as f64 / max as f64)
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_decrpm_set() {
        let buf = b"\x1b[?2026;1$y";
        assert_eq!(parse_synchronized_output(buf), Inquiry::Yes);
    }

    #[test]
    fn parses_decrpm_not_recognized() {
        let buf = b"\x1b[?2026;0$y";
        assert_eq!(parse_synchronized_output(buf), Inquiry::No);
    }

    #[test]
    fn parses_osc11_dark() {
        let buf = b"\x1b]11;rgb:1a1a/1a1a/1a1a\x07";
        assert_eq!(parse_background(buf), Background::Dark);
    }

    #[test]
    fn parses_osc11_light() {
        let buf = b"\x1b]11;rgb:eeee/eeee/eeee\x1b\\";
        assert_eq!(parse_background(buf), Background::Light);
    }

    #[test]
    fn color_tier_serde_names() {
        assert_eq!(
            serde_json::to_string(&ColorTier::Ansi256).unwrap(),
            "\"256\""
        );
        assert_eq!(
            serde_json::to_string(&ColorTier::Truecolor).unwrap(),
            "\"truecolor\""
        );
    }
}
