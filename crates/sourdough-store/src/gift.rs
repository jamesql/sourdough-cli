//! Gift codes (05-cli-and-data §6): `SD1-` followed by Crockford base32 of a
//! deflate-compressed, versioned binary record, followed by a CRC-32 of the
//! compressed bytes. The CRC covers exactly what is typed, so any mistyped
//! character is caught (deflate alone ignores some header bits), and the last
//! base32 character's unused bits must be zero for the same reason.
//!
//! Traits are omitted when they are exactly what the seed gives (the usual case),
//! which keeps codes about a third shorter; a starter whose stored traits differ
//! from its seed's, for instance after a model update, carries them in full.
//!
//! A code carries the genome, maturity, current flour, the giver's name and
//! lineage, and optionally a keeper display name the giver chose to include.
//! Nothing about the machine or user.

use std::fmt;
use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use sourdough_sim::{FlourMix, Genome, Lineage, Personality, Traits};

use crate::records::StarterFile;

pub const PREFIX: &str = "SD1-";
/// Version byte at the start of the record.
pub(crate) const RECORD_VERSION: u8 = 1;
/// Record kind: a starter gift.
pub(crate) const KIND_STARTER: u8 = 1;
/// Record kind: a loaf (`crate::loaf_code`).
pub(crate) const KIND_LOAF: u8 = 2;
/// Longest text field in a code, in characters.
pub(crate) const TEXT_MAX: usize = 60;
/// Inflated records larger than this are rejected (a guard against crafted codes).
const RECORD_MAX: usize = 1024;

/// In place of a personality byte: traits and personality are those the seed gives.
const FROM_SEED: u8 = 0xFF;

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// What a gift code carries.
#[derive(Debug, Clone, PartialEq)]
pub struct Gift {
    /// The giver's name, which becomes the daughter's `lineage.parent`.
    pub name: String,
    /// The giver's genome, including its lineage.
    pub genome: Genome,
    pub maturity: f64,
    /// The giver's current flour mix.
    pub flour: FlourMix,
    /// An optional display name for the giver's keeper.
    pub keeper: Option<String>,
}

impl Gift {
    pub fn from_starter(file: &StarterFile, keeper_label: Option<&str>) -> Gift {
        Gift {
            name: truncate(&file.name),
            genome: file.starter.genome.clone(),
            maturity: file.starter.state.maturity,
            flour: file.starter.state.flour,
            keeper: keeper_label.map(truncate).filter(|s| !s.is_empty()),
        }
    }

    /// Lineage of a daughter of this gift.
    pub fn daughter_lineage(&self) -> Lineage {
        Lineage {
            parent: Some(self.name.clone()),
            generation: self.genome.lineage.generation.saturating_add(1),
        }
    }
}

fn truncate(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(TEXT_MAX)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GiftError {
    /// Does not start with `SD1-`.
    Prefix,
    /// A character that is not Crockford base32.
    Character(char),
    /// The compressed data is damaged.
    Inflate,
    /// The checksum does not match: a typo or a truncated code.
    Checksum,
    /// A record version or kind this program does not know.
    Version(u8),
    /// Well-formed but with impossible contents.
    Malformed(&'static str),
    /// A loaf code where a gift code was expected.
    LoafCode,
    /// A gift code where a loaf code was expected.
    GiftCode,
}

impl fmt::Display for GiftError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GiftError::Prefix => write!(f, "gift codes start with {PREFIX}"),
            GiftError::Character(c) => write!(f, "'{c}' cannot appear in a gift code"),
            GiftError::Inflate | GiftError::Checksum => {
                f.write_str("it looks mistyped or cut short")
            }
            GiftError::Version(v) => write!(f, "it was made by a newer version (record {v})"),
            GiftError::Malformed(why) => write!(f, "its contents are invalid ({why})"),
            GiftError::LoafCode => {
                f.write_str("that is a loaf code (starter loaf <code> shows the loaf)")
            }
            GiftError::GiftCode => {
                f.write_str("that is a gift code (starter adopt <code> adopts a daughter starter)")
            }
        }
    }
}

impl std::error::Error for GiftError {}

/// Encodes a gift as an `SD1-` code.
pub fn encode(gift: &Gift) -> String {
    let mut rec = Vec::with_capacity(200);
    rec.push(RECORD_VERSION);
    rec.push(KIND_STARTER);
    let g = &gift.genome;
    rec.extend_from_slice(&g.seed.to_le_bytes());
    put_flour(&mut rec, g.birth_flour);
    let derived = Genome::from_seed(g.seed, g.birth_flour, g.lineage.clone());
    if derived.personality == g.personality && derived.traits == g.traits {
        rec.push(FROM_SEED);
    } else {
        rec.push(match g.personality {
            Personality::Dramatic => 0,
            Personality::Stoic => 1,
            Personality::Greedy => 2,
            Personality::NightOwl => 3,
        });
        let t = &g.traits;
        for v in [
            t.yeast_load,
            t.lab_load,
            t.bloom_load,
            t.yeast_rate,
            t.lab_rate,
            t.settle_rate,
            t.aab_cap,
            t.hardiness,
        ] {
            rec.extend_from_slice(&v.to_le_bytes());
        }
    }
    rec.extend_from_slice(&g.lineage.generation.to_le_bytes());
    put_str(&mut rec, g.lineage.parent.as_deref().unwrap_or(""));
    put_str(&mut rec, &gift.name);
    rec.extend_from_slice(&gift.maturity.to_le_bytes());
    put_flour(&mut rec, gift.flour);
    put_str(&mut rec, gift.keeper.as_deref().unwrap_or(""));
    pack(&rec)
}

/// Deflates a record, appends the CRC and writes it as an `SD1-` code.
pub(crate) fn pack(rec: &[u8]) -> String {
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::best());
    enc.write_all(rec).expect("writing to a Vec cannot fail");
    let mut packed = enc.finish().expect("writing to a Vec cannot fail");
    let crc = crc32fast::hash(&packed);
    packed.extend_from_slice(&crc.to_le_bytes());
    format!("{PREFIX}{}", base32_encode(&packed))
}

/// The record inside an `SD1-` code, checked and inflated (at most `max` bytes).
pub(crate) fn unpack(code: &str, max: usize) -> Result<Vec<u8>, GiftError> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let body = match code.get(..PREFIX.len()) {
        Some(p) if p.eq_ignore_ascii_case(PREFIX) => &code[PREFIX.len()..],
        _ => return Err(GiftError::Prefix),
    };
    let bytes = base32_decode(body)?;
    if bytes.len() < 5 {
        return Err(GiftError::Checksum);
    }
    let (packed, crc) = bytes.split_at(bytes.len() - 4);
    if crc32fast::hash(packed).to_le_bytes() != crc {
        return Err(GiftError::Checksum);
    }
    let mut rec = Vec::new();
    DeflateDecoder::new(packed)
        .take(max as u64 + 1)
        .read_to_end(&mut rec)
        .map_err(|_| GiftError::Inflate)?;
    if rec.len() > max {
        return Err(GiftError::Inflate);
    }
    Ok(rec)
}

/// Decodes an `SD1-` code. Case, spaces and hyphens are ignored, and the
/// look-alike letters O, I and L are read as 0, 1 and 1.
pub fn decode(code: &str) -> Result<Gift, GiftError> {
    let rec = unpack(code, RECORD_MAX)?;
    let mut r = Reader(&rec);
    let version = r.u8()?;
    if version != RECORD_VERSION {
        return Err(GiftError::Version(version));
    }
    let kind = r.u8()?;
    if kind == KIND_LOAF {
        return Err(GiftError::LoafCode);
    }
    if kind != KIND_STARTER {
        return Err(GiftError::Version(kind));
    }
    let seed = r.u64()?;
    let birth_flour = r.flour()?;
    let personality = match r.u8()? {
        FROM_SEED => None,
        0 => Some(Personality::Dramatic),
        1 => Some(Personality::Stoic),
        2 => Some(Personality::Greedy),
        3 => Some(Personality::NightOwl),
        _ => return Err(GiftError::Malformed("personality")),
    };
    let explicit = match personality {
        None => None,
        Some(p) => {
            let mut t = [0f64; 8];
            for v in &mut t {
                *v = r.f64()?;
            }
            Some((p, t))
        }
    };
    let generation = r.u32()?;
    let parent = r.str()?;
    let name = r.str()?;
    let maturity = r.f64()?;
    let flour = r.flour()?;
    let keeper = r.str()?;
    if !r.0.is_empty() {
        return Err(GiftError::Malformed("trailing data"));
    }
    if name.trim().is_empty() {
        return Err(GiftError::Malformed("no name"));
    }
    if !(maturity.is_finite() && maturity >= 0.0) {
        return Err(GiftError::Malformed("maturity"));
    }
    let lineage = Lineage {
        parent: (!parent.is_empty()).then_some(parent),
        generation,
    };
    let genome = match explicit {
        None => Genome::from_seed(seed, birth_flour, lineage),
        Some((personality, t)) => {
            let [
                yeast_load,
                lab_load,
                bloom_load,
                yeast_rate,
                lab_rate,
                settle_rate,
                aab_cap,
                hardiness,
            ] = t;
            if t.iter().any(|v| !v.is_finite())
                || [yeast_rate, lab_rate, settle_rate, aab_cap, hardiness]
                    .iter()
                    .any(|v| *v <= 0.0)
            {
                return Err(GiftError::Malformed("traits"));
            }
            let traits = Traits {
                yeast_load,
                lab_load,
                bloom_load,
                yeast_rate,
                lab_rate,
                settle_rate,
                aab_cap,
                hardiness,
            };
            Genome {
                seed,
                personality,
                lineage,
                birth_flour,
                traits,
            }
        }
    };
    Ok(Gift {
        name,
        genome,
        maturity,
        flour,
        keeper: (!keeper.is_empty()).then_some(keeper),
    })
}

pub(crate) fn put_flour(rec: &mut Vec<u8>, f: FlourMix) {
    for v in [f.white, f.wholemeal, f.rye] {
        rec.extend_from_slice(&v.to_le_bytes());
    }
}

pub(crate) fn put_str(rec: &mut Vec<u8>, s: &str) {
    let s = truncate(s);
    let bytes = s.as_bytes();
    // TEXT_MAX characters of at most 4 bytes each always fits in a u8 length.
    rec.push(bytes.len() as u8);
    rec.extend_from_slice(bytes);
}

pub(crate) struct Reader<'a>(pub(crate) &'a [u8]);

impl Reader<'_> {
    pub(crate) fn take(&mut self, n: usize) -> Result<&[u8], GiftError> {
        if self.0.len() < n {
            return Err(GiftError::Malformed("too short"));
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    pub(crate) fn u8(&mut self) -> Result<u8, GiftError> {
        Ok(self.take(1)?[0])
    }
    pub(crate) fn u32(&mut self) -> Result<u32, GiftError> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }
    pub(crate) fn u64(&mut self) -> Result<u64, GiftError> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }
    pub(crate) fn f64(&mut self) -> Result<f64, GiftError> {
        Ok(f64::from_le_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }
    pub(crate) fn flour(&mut self) -> Result<FlourMix, GiftError> {
        let (w, m, r) = (self.f64()?, self.f64()?, self.f64()?);
        let ok = [w, m, r].iter().all(|v| v.is_finite() && *v >= 0.0)
            && ((w + m + r) - 1.0).abs() < 1e-6;
        if !ok {
            return Err(GiftError::Malformed("flour"));
        }
        Ok(FlourMix {
            white: w,
            wholemeal: m,
            rye: r,
        })
    }
    pub(crate) fn str(&mut self) -> Result<String, GiftError> {
        let n = self.u8()? as usize;
        let s = std::str::from_utf8(self.take(n)?).map_err(|_| GiftError::Malformed("text"))?;
        if s.chars().any(char::is_control) {
            return Err(GiftError::Malformed("text"));
        }
        Ok(s.to_string())
    }
}

fn base32_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 8 / 5 + 1);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &b in bytes {
        acc = (acc << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}

fn base32_decode(s: &str) -> Result<Vec<u8>, GiftError> {
    let mut out = Vec::with_capacity(s.len() * 5 / 8);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.chars() {
        let v = match c.to_ascii_uppercase() {
            '-' => continue,
            'O' => 0,
            'I' | 'L' => 1,
            u => match ALPHABET.iter().position(|&a| a as char == u) {
                Some(p) => p as u32,
                None => return Err(GiftError::Character(c)),
            },
        };
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
        acc &= (1 << bits) - 1;
    }
    // Unused bits in the last character must be zero, so no two codes decode alike.
    if acc != 0 {
        return Err(GiftError::Checksum);
    }
    Ok(out)
}

/// The name for a daughter of `parent_name` in generation `generation`
/// (1 for a daughter of an original): "Clint Yeastwood" → "Clint Yeastwood II",
/// "Clint Yeastwood II" → "Clint Yeastwood III".
pub fn daughter_name(parent_name: &str, generation: u32, max_chars: usize) -> String {
    let base = strip_roman(parent_name.trim(), generation);
    let suffix = roman(generation.saturating_add(1));
    let room = max_chars.saturating_sub(suffix.len() + 1);
    let base: String = base.chars().take(room).collect();
    format!("{} {suffix}", base.trim_end())
}

/// Strips the parent's own generation suffix, which is `roman(generation)` when the
/// daughter is in `generation` (an original, generation 0, has none).
fn strip_roman(name: &str, generation: u32) -> &str {
    if let Some((base, last)) = name.rsplit_once(' ') {
        if generation >= 2 && roman(generation) == last && !base.trim().is_empty() {
            return base.trim_end();
        }
    }
    name
}

fn roman(mut n: u32) -> String {
    const TABLE: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut s = String::new();
    for (v, r) in TABLE {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base32_round_trip() {
        for len in 0..40 {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            assert_eq!(base32_decode(&base32_encode(&bytes)).unwrap(), bytes);
        }
        assert_eq!(base32_decode("og").unwrap(), base32_decode("0G").unwrap());
        assert_eq!(base32_decode("lg").unwrap(), base32_decode("1G").unwrap());
        assert_eq!(base32_decode("ig").unwrap(), vec![0b0000_1100]);
        assert!(
            base32_decode("01").is_err(),
            "non-zero padding bits are refused"
        );
        assert!(matches!(
            base32_decode("AU"),
            Err(GiftError::Character('U'))
        ));
    }

    #[test]
    fn daughter_names() {
        assert_eq!(
            daughter_name("Clint Yeastwood", 1, 40),
            "Clint Yeastwood II"
        );
        assert_eq!(
            daughter_name("Clint Yeastwood II", 2, 40),
            "Clint Yeastwood III"
        );
        assert_eq!(
            daughter_name("Louis XIV", 1, 40),
            "Louis XIV II",
            "an original's name is kept whole"
        );
        assert_eq!(daughter_name("Mix", 9, 40), "Mix X");
        assert!(daughter_name(&"a".repeat(60), 1, 40).chars().count() <= 40);
    }
}
