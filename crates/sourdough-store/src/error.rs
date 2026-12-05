//! The one error type for the store, with the CLI exit code each variant maps to
//! (05-cli-and-data §3).

use std::fmt;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use crate::actor::Actor;
use crate::gift::GiftError;
use crate::perms::DenyReason;

#[derive(Debug)]
pub enum StoreError {
    /// No such starter, loaf or flake jar, or no starter exists yet. Exit 3.
    NotFound { what: &'static str, name: String },
    /// Bad input from the caller: an empty or overlong name or journal entry,
    /// a duplicate name, an unknown actor. Exit 2.
    Invalid(String),
    /// A gift code that does not decode. Exit 2.
    BadGiftCode(GiftError),
    /// A loaf code that does not decode. Exit 2.
    BadLoafCode(GiftError),
    /// Not possible in the current state (bury a living starter, revive unready flakes). Exit 4.
    NotPossible(String),
    /// The actor is not permitted to do this (agent permissions, 06 §2). Exit 7.
    Denied { actor: Actor, reason: DenyReason },
    /// Another process held the lock for longer than the timeout. Safe to retry. Exit 6.
    Locked { path: PathBuf, waited: Duration },
    /// A save file that cannot be read or parsed. Exit 8.
    Unreadable { path: PathBuf, reason: String },
    /// A save file or directory that cannot be written. Exit 8.
    Unwritable { path: PathBuf, source: io::Error },
    /// A save file written by a newer version of the program. Refused so it is not damaged. Exit 8.
    NewerVersion {
        path: PathBuf,
        found: u32,
        supported: u32,
    },
}

impl StoreError {
    /// The process exit code the CLI should use (05-cli-and-data §3).
    pub fn exit_code(&self) -> i32 {
        match self {
            StoreError::Invalid(_) | StoreError::BadGiftCode(_) | StoreError::BadLoafCode(_) => 2,
            StoreError::NotFound { .. } => 3,
            StoreError::NotPossible(_) => 4,
            StoreError::Locked { .. } => 6,
            StoreError::Denied { .. } => 7,
            StoreError::Unreadable { .. }
            | StoreError::Unwritable { .. }
            | StoreError::NewerVersion { .. } => 8,
        }
    }

    /// A short machine-readable kind for the JSON error envelope.
    pub fn kind(&self) -> &'static str {
        match self {
            StoreError::NotFound { .. } => "not_found",
            StoreError::Invalid(_) => "invalid",
            StoreError::BadGiftCode(_) => "bad_gift_code",
            StoreError::BadLoafCode(_) => "bad_loaf_code",
            StoreError::NotPossible(_) => "not_possible",
            StoreError::Denied { .. } => "not_permitted",
            StoreError::Locked { .. } => "locked",
            StoreError::Unreadable { .. } => "save_unreadable",
            StoreError::Unwritable { .. } => "save_unwritable",
            StoreError::NewerVersion { .. } => "save_too_new",
        }
    }

    pub(crate) fn unreadable(path: impl Into<PathBuf>, reason: impl fmt::Display) -> StoreError {
        StoreError::Unreadable {
            path: path.into(),
            reason: reason.to_string(),
        }
    }

    pub(crate) fn unwritable(path: impl Into<PathBuf>, source: io::Error) -> StoreError {
        StoreError::Unwritable {
            path: path.into(),
            source,
        }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::NotFound { what, name } if name.is_empty() => write!(f, "no {what} found"),
            StoreError::NotFound { what, name } => write!(f, "no {what} called \"{name}\""),
            StoreError::Invalid(msg) => f.write_str(msg),
            StoreError::BadGiftCode(e) => write!(f, "that gift code does not work: {e}"),
            StoreError::BadLoafCode(e) => write!(f, "that loaf code does not work: {e}"),
            StoreError::NotPossible(msg) => f.write_str(msg),
            StoreError::Denied { actor, reason } => write!(f, "{actor} may not do that: {reason}"),
            StoreError::Locked { path, waited } => write!(
                f,
                "the save is busy (locked by another process for over {:.1} s: {}); try again",
                waited.as_secs_f64(),
                path.display()
            ),
            StoreError::Unreadable { path, reason } => {
                write!(f, "cannot read {}: {reason}", path.display())
            }
            StoreError::Unwritable { path, source } => {
                write!(f, "cannot write {}: {source}", path.display())
            }
            StoreError::NewerVersion {
                path,
                found,
                supported,
            } => write!(
                f,
                "{} was saved by a newer version (format {found}; this program understands up to {supported}); upgrade to use it",
                path.display()
            ),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StoreError::Unwritable { source, .. } => Some(source),
            StoreError::BadGiftCode(e) | StoreError::BadLoafCode(e) => Some(e),
            _ => None,
        }
    }
}

impl From<GiftError> for StoreError {
    fn from(e: GiftError) -> StoreError {
        StoreError::BadGiftCode(e)
    }
}

pub type Result<T, E = StoreError> = std::result::Result<T, E>;
