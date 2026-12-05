//! Loaf codes (04-bake §4, 05 §6): the same `SD1-` wrapping as gift codes
//! (Crockford base32 of a deflated, versioned record with a CRC), with record
//! kind 2. A code carries everything that decides a loaf's picture and its
//! card, bit for bit, so a loaf re-rendered from its code on another machine
//! looks exactly like the original.
//!
//! The verdict's causes are left out: they are long sentences, and they belong
//! to the baker's own breadbox. The tasting note is stored as indices into its
//! phrase list when it is made only of known phrases (the usual case), and as
//! text otherwise.

use sourdough_sim::{CrumbType, Loaf, LoafAttrs, Rgb, ScorePattern, Shape, StarterRef};

use crate::gift::{self, GiftError, KIND_LOAF, KIND_STARTER, RECORD_VERSION, Reader};

/// Inflated loaf records larger than this are rejected.
const RECORD_MAX: usize = 2048;
/// Longest tasting note carried as text.
const NOTE_MAX: usize = 400;

/// The phrases `sourdough_sim::verdict::tasting_note` builds notes from.
/// Append only: a code stores positions in this list.
const NOTE_PHRASES: &[&str] = &[
    "mild",
    "gently tangy",
    "tangy",
    "sharply sour",
    "with a vinegar edge",
    "milky",
    "earthy with rye",
    "nutty",
    "wheaty",
    "toasty, with a long finish",
    "a little caramel",
    "a little green apple",
    "and a bitter, charred crust",
    "damp and doughy in the middle",
];

/// What a loaf code carries.
#[derive(Debug, Clone, PartialEq)]
pub struct LoafCode {
    /// The loaf, with `causes` empty.
    pub loaf: Loaf,
    /// Its number in the baker's breadbox, if the code was made from one.
    pub number: Option<u32>,
}

/// Encodes a loaf (and its breadbox number) as an `SD1-` code.
pub fn encode(loaf: &Loaf, number: Option<u32>) -> String {
    let mut rec = Vec::with_capacity(160);
    rec.push(RECORD_VERSION);
    rec.push(KIND_LOAF);
    rec.extend_from_slice(&loaf.seed.to_le_bytes());
    rec.extend_from_slice(&loaf.render_version.to_le_bytes());
    rec.extend_from_slice(&loaf.baked_at_unix.to_le_bytes());
    rec.extend_from_slice(&number.unwrap_or(0).to_le_bytes());
    gift::put_str(&mut rec, &loaf.starter.name);
    rec.extend_from_slice(&loaf.starter.age_days.to_le_bytes());
    rec.extend_from_slice(&loaf.starter.generation.to_le_bytes());
    gift::put_str(&mut rec, &loaf.starter.keeper);
    rec.push(shape_byte(loaf.shape));
    rec.push(score_byte(loaf.score_pattern));
    let a = &loaf.attrs;
    rec.push(crumb_byte(a.crumb_type));
    for v in [
        loaf.flour_white,
        loaf.flour_wholemeal,
        loaf.flour_rye,
        loaf.hydration,
        a.proof,
        a.spring,
        a.ear,
        a.crumb_open,
        a.crumb_irregularity,
        a.crust_colour,
        a.blisters,
        a.sour,
        a.acetic,
        a.depth,
        a.gummy,
        a.blowout,
    ] {
        rec.extend_from_slice(&v.to_le_bytes());
    }
    rec.extend_from_slice(&[a.crumb_colour.0, a.crumb_colour.1, a.crumb_colour.2]);
    match note_indices(&loaf.tasting_note) {
        Some(idx) => {
            rec.push(0);
            rec.push(idx.len() as u8);
            rec.extend(idx);
        }
        None => {
            rec.push(1);
            let note: String = loaf
                .tasting_note
                .chars()
                .filter(|c| !c.is_control())
                .take(NOTE_MAX)
                .collect();
            let bytes = note.as_bytes();
            rec.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
            rec.extend_from_slice(bytes);
        }
    }
    gift::pack(&rec)
}

/// Decodes an `SD1-` loaf code. Case, spaces and hyphens are ignored.
pub fn decode(code: &str) -> Result<LoafCode, GiftError> {
    let rec = gift::unpack(code, RECORD_MAX)?;
    let mut r = Reader(&rec);
    let version = r.u8()?;
    if version != RECORD_VERSION {
        return Err(GiftError::Version(version));
    }
    match r.u8()? {
        KIND_LOAF => {}
        KIND_STARTER => return Err(GiftError::GiftCode),
        other => return Err(GiftError::Version(other)),
    }
    let seed = r.u64()?;
    let render_version = u16::from_le_bytes(r.take(2)?.try_into().expect("2 bytes"));
    let baked_at_unix = r.u64()? as i64;
    let number = r.u32()?;
    let name = r.str()?;
    let age_days = r.u32()?;
    let generation = r.u32()?;
    let keeper = r.str()?;
    let shape = match r.u8()? {
        0 => Shape::Boule,
        1 => Shape::Batard,
        _ => return Err(GiftError::Malformed("shape")),
    };
    let score_pattern = score_from(r.u8()?).ok_or(GiftError::Malformed("score"))?;
    let crumb_type = crumb_from(r.u8()?).ok_or(GiftError::Malformed("crumb"))?;
    let mut f = [0f32; 16];
    for v in &mut f {
        *v = f32::from_le_bytes(r.take(4)?.try_into().expect("4 bytes"));
        if !v.is_finite() {
            return Err(GiftError::Malformed("number"));
        }
    }
    let c = r.take(3)?;
    let crumb_colour = Rgb(c[0], c[1], c[2]);
    let tasting_note = match r.u8()? {
        0 => {
            let n = r.u8()? as usize;
            let idx = r.take(n)?;
            let mut parts = Vec::with_capacity(n);
            for &i in idx {
                parts.push(
                    *NOTE_PHRASES
                        .get(i as usize)
                        .ok_or(GiftError::Malformed("tasting note"))?,
                );
            }
            parts.join(", ")
        }
        1 => {
            let n = u16::from_le_bytes(r.take(2)?.try_into().expect("2 bytes")) as usize;
            let s = std::str::from_utf8(r.take(n)?)
                .map_err(|_| GiftError::Malformed("tasting note"))?;
            if s.chars().any(char::is_control) {
                return Err(GiftError::Malformed("tasting note"));
            }
            s.to_string()
        }
        _ => return Err(GiftError::Malformed("tasting note")),
    };
    if !r.0.is_empty() {
        return Err(GiftError::Malformed("trailing data"));
    }
    if name.trim().is_empty() {
        return Err(GiftError::Malformed("no name"));
    }
    let [
        flour_white,
        flour_wholemeal,
        flour_rye,
        hydration,
        proof,
        spring,
        ear,
        crumb_open,
        crumb_irregularity,
        crust_colour,
        blisters,
        sour,
        acetic,
        depth,
        gummy,
        blowout,
    ] = f;
    Ok(LoafCode {
        loaf: Loaf {
            seed,
            render_version,
            baked_at_unix,
            starter: StarterRef {
                name,
                age_days,
                generation,
                keeper,
            },
            shape,
            score_pattern,
            flour_white,
            flour_wholemeal,
            flour_rye,
            hydration,
            attrs: LoafAttrs {
                proof,
                spring,
                ear,
                crumb_open,
                crumb_irregularity,
                crumb_type,
                crust_colour,
                blisters,
                sour,
                acetic,
                depth,
                gummy,
                blowout,
                crumb_colour,
            },
            causes: Vec::new(),
            tasting_note,
        },
        number: (number > 0).then_some(number),
    })
}

/// The note as phrase indices, if it is made only of known phrases.
fn note_indices(note: &str) -> Option<Vec<u8>> {
    let mut rest = note;
    let mut out = Vec::new();
    while !rest.is_empty() {
        // Longest first, so "toasty, with a long finish" wins over shorter ones.
        let (i, p) = NOTE_PHRASES
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                rest.starts_with(**p) && {
                    let after = &rest[p.len()..];
                    after.is_empty() || after.starts_with(", ")
                }
            })
            .max_by_key(|(_, p)| p.len())?;
        out.push(i as u8);
        rest = &rest[p.len()..];
        rest = rest.strip_prefix(", ").unwrap_or(rest);
        if out.len() > 32 {
            return None;
        }
    }
    (!out.is_empty()).then_some(out)
}

fn shape_byte(s: Shape) -> u8 {
    match s {
        Shape::Boule => 0,
        Shape::Batard => 1,
    }
}

fn score_byte(s: ScorePattern) -> u8 {
    match s {
        ScorePattern::SingleSlash => 0,
        ScorePattern::Cross => 1,
        ScorePattern::Wheat => 2,
        ScorePattern::Spiral => 3,
        ScorePattern::Square => 4,
        ScorePattern::None => 5,
    }
}

fn score_from(b: u8) -> Option<ScorePattern> {
    Some(match b {
        0 => ScorePattern::SingleSlash,
        1 => ScorePattern::Cross,
        2 => ScorePattern::Wheat,
        3 => ScorePattern::Spiral,
        4 => ScorePattern::Square,
        5 => ScorePattern::None,
        _ => return None,
    })
}

fn crumb_byte(c: CrumbType) -> u8 {
    match c {
        CrumbType::OpenEven => 0,
        CrumbType::Tight => 1,
        CrumbType::FoolsCrumb => 2,
        CrumbType::Collapsed => 3,
        CrumbType::Dense => 4,
    }
}

fn crumb_from(b: u8) -> Option<CrumbType> {
    Some(match b {
        0 => CrumbType::OpenEven,
        1 => CrumbType::Tight,
        2 => CrumbType::FoolsCrumb,
        3 => CrumbType::Collapsed,
        4 => CrumbType::Dense,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_become_indices() {
        assert_eq!(
            note_indices("tangy, wheaty, toasty, with a long finish"),
            Some(vec![2, 8, 9])
        );
        assert_eq!(
            note_indices("mild, milky, nutty, a little green apple, and a bitter, charred crust"),
            Some(vec![0, 5, 7, 11, 12])
        );
        assert_eq!(note_indices("tangy, and something new"), None);
        assert_eq!(note_indices(""), None);
    }
}
