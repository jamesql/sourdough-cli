//! `starter breadbox`, `starter card` and `starter loaf`: the loaves after the bake.

use std::io::{IsTerminal, Write};
use std::path::PathBuf;

use jiff::Timestamp;
use serde_json::{Value, json};
use sourdough_render::ColorTier;
use sourdough_sim::Loaf;
use sourdough_store::{LoafRef, StoreError, loaf_code};

use crate::bakecmd::{loaf_json, record_json, verdict_text};
use crate::card::{self, Format};
use crate::cli::{CardArgs, CardFormatArg};
use crate::commands::Ctx;
use crate::copy;
use crate::output::{CliError, Mode, Paint, Reply, exit};

pub fn breadbox(ctx: &Ctx, limit: Option<usize>) -> Result<Reply, CliError> {
    let all = ctx.store.breadbox()?;
    let tz = ctx.tz();
    let shown: Vec<_> = all.iter().rev().take(limit.unwrap_or(usize::MAX)).collect();
    let rows: Vec<Value> = shown.iter().map(|d| record_json(d)).collect();
    let lines: Vec<String> = if shown.is_empty() {
        vec![copy::BREADBOX_EMPTY.to_string()]
    } else {
        shown
            .iter()
            .map(|d| {
                let l = &d.body.loaf;
                copy::breadbox_row(
                    d.body.number,
                    &d.body.starter_name,
                    &copy::date(baked(l), tz),
                    copy::crumb_word(l.attrs.crumb_type),
                    &l.tasting_note,
                )
            })
            .collect()
    };
    let mut r = Reply::new()
        .say(lines.join("\n"))
        .field("loaves", Value::Array(rows))
        .field("count", json!(all.len()));
    if !shown.is_empty() {
        r.human = shown
            .iter()
            .zip(&lines)
            .map(|(d, line)| {
                format!(
                    "{line}\n      {}",
                    ctx.paint
                        .dim(&format!("{} {}", copy::LABEL_CODE, d.body.code))
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    Ok(r)
}

fn baked(l: &Loaf) -> Timestamp {
    Timestamp::from_second(l.baked_at_unix).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// A loaf named on the command line: a code, `#n`, an id, or the latest.
pub struct Picked {
    pub loaf: Loaf,
    pub number: Option<u32>,
    pub code: String,
    pub id: Option<String>,
}

pub fn pick(ctx: &Ctx, which: Option<&str>) -> Result<Picked, CliError> {
    let w = which.unwrap_or("").trim();
    if w.len() >= 4 && w[..4].eq_ignore_ascii_case("sd1-") {
        let c = loaf_code::decode(w).map_err(|e| CliError::from(StoreError::BadLoafCode(e)))?;
        return Ok(Picked {
            loaf: c.loaf,
            number: c.number,
            code: w.to_string(),
            id: None,
        });
    }
    // Loaf numbers are per starter: prefer the target starter's when there is one.
    let starter = ctx.target_id().ok();
    let d = ctx
        .store
        .find_loaf(&LoafRef::parse(w), starter.as_deref())?;
    Ok(Picked {
        loaf: d.body.loaf,
        number: Some(d.body.number),
        code: d.body.code,
        id: Some(d.id),
    })
}

fn format_of(f: CardFormatArg) -> Format {
    match f {
        CardFormatArg::Ansi => Format::Ansi,
        CardFormatArg::Txt => Format::Txt,
        CardFormatArg::Html => Format::Html,
        CardFormatArg::Png => Format::Png,
        CardFormatArg::Gif => Format::Gif,
    }
}

pub fn card(ctx: &Ctx, a: &CardArgs) -> Result<Reply, CliError> {
    let p = pick(ctx, a.loaf.as_deref())?;
    let format = match a.format {
        Some(f) => format_of(f),
        None if ctx.mode == Mode::Human && ctx.paint.on => Format::Ansi,
        None => Format::Txt,
    };
    if a.copy && !matches!(format, Format::Ansi | Format::Txt) {
        return Err(CliError::problem(exit::USAGE, copy::card_copy_text_only()));
    }
    let out: Option<PathBuf> = match (&a.out, format.is_text()) {
        (Some(o), _) => Some(o.clone()),
        (None, true) => None,
        (None, false) => Some(PathBuf::from(format!(
            "loaf-{}.{}",
            p.number.unwrap_or(1),
            format.ext()
        ))),
    };
    let spec = card::Spec {
        number: p.number,
        code: Some(p.code.clone()),
        color: ColorTier::TrueColor,
        scale: a.scale.clamp(1, 16),
    };
    let bytes = card::render(&p.loaf, format, &spec)
        .map_err(|why| CliError::problem(exit::UNEXPECTED, copy::card_unavailable(&why)))?;
    let mut r = Reply::new().field(
        "card",
        json!({"format": format.name(), "number": p.number, "code": p.code, "id": p.id, "bytes": bytes.len()}),
    );
    if a.copy {
        osc52(&bytes);
    }
    match out {
        Some(path) => {
            std::fs::write(&path, &bytes).map_err(|e| {
                CliError::new(
                    exit::UNEXPECTED,
                    "unwritable",
                    format!("cannot write {}: {e}", path.display()),
                )
            })?;
            let shown = path.display().to_string();
            r = r.say(copy::card_written(&shown, format.name()));
            if let Value::Object(m) = r.fields.get_mut("card").expect("just set") {
                m.insert("path".into(), json!(shown));
            }
        }
        None => {
            let text = String::from_utf8_lossy(&bytes).to_string();
            if let Value::Object(m) = r.fields.get_mut("card").expect("just set") {
                m.insert("text".into(), json!(text));
            }
            r = r.say(text);
            if a.copy {
                r.human = copy::card_copied().to_string();
                r.text = copy::card_copied().to_string();
            }
        }
    }
    Ok(r)
}

/// Puts text on the clipboard with OSC 52, through whichever stream is a terminal.
fn osc52(bytes: &[u8]) {
    let seq = format!("\x1b]52;c;{}\x07", base64(bytes));
    if std::io::stderr().is_terminal() {
        let _ = std::io::stderr().write_all(seq.as_bytes());
    } else if std::io::stdout().is_terminal() {
        let _ = std::io::stdout().write_all(seq.as_bytes());
    }
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                s.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

pub fn loaf(ctx: &Ctx, code: &str) -> Result<Reply, CliError> {
    let c = loaf_code::decode(code).map_err(|e| CliError::from(StoreError::BadLoafCode(e)))?;
    let tz = ctx.tz();
    let human = verdict_text(&c.loaf, c.number, None, tz, ctx.paint, true);
    let text = verdict_text(&c.loaf, c.number, None, tz, Paint { on: false }, false);
    let mut v = loaf_json(&c.loaf);
    if let Value::Object(m) = &mut v {
        m.insert("number".into(), json!(c.number));
        m.insert("code".into(), json!(code.trim()));
    }
    let mut r = Reply::new().field("loaf", v);
    r.human = format!("{human}\n{}", ctx.paint.dim(copy::loaf_from_code_note()));
    r.text = format!("{text}\n{}", copy::loaf_from_code_note());
    Ok(r)
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
    }
}
