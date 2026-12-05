//! Atomic writes, retries for transient Windows sharing violations, the advisory
//! lock, versioned JSON reading and log appends.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::error::{Result, StoreError};

/// The format version of every JSON file this build writes.
pub const FORMAT_VERSION: u32 = 1;

/// How many times a rename or read is retried on a transient error, and the pause.
const RETRIES: u32 = 10;
const RETRY_PAUSE: Duration = Duration::from_millis(15);

/// Errors that antivirus scanners, indexers and other readers cause briefly on
/// Windows (sharing violations surface as `PermissionDenied`).
fn transient(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
    ) || matches!(e.raw_os_error(), Some(32 | 33)) // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
}

fn with_retry<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut tries = 0;
    loop {
        match f() {
            Err(e) if transient(&e) && tries < RETRIES => {
                tries += 1;
                sleep(RETRY_PAUSE * tries);
            }
            r => return r,
        }
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Writes `bytes` to `path` atomically: a temp file in the same directory, flushed
/// to disk, then renamed over the original. Readers see the old or the new file,
/// never a partial one.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.{}.{n}.tmp", std::process::id()));
    let result = (|| -> io::Result<()> {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        with_retry(|| fs::rename(&tmp, path))
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(StoreError::unwritable(path, e));
    }
    Ok(())
}

/// True when a read failed because there is nothing at the path. Unix reports a path whose
/// parent is a file as "not a directory"; Windows reports the same case as "not found".
pub fn absent(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// Reads a whole file, retrying transient errors. `Ok(None)` if it does not exist.
pub fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match with_retry(|| fs::read(path)) {
        Ok(b) => Ok(Some(b)),
        Err(e) if absent(&e) => Ok(None),
        Err(e) => Err(StoreError::unreadable(path, e)),
    }
}

/// Renames with retries (used to move files into the memorial).
pub fn rename(from: &Path, to: &Path) -> Result<()> {
    with_retry(|| fs::rename(from, to)).map_err(|e| StoreError::unwritable(to, e))
}

/// Removes a file with retries; a missing file is fine.
pub fn remove(path: &Path) -> Result<()> {
    match with_retry(|| fs::remove_file(path)) {
        Ok(()) => Ok(()),
        Err(e) if absent(&e) => Ok(()),
        Err(e) => Err(StoreError::unwritable(path, e)),
    }
}

pub fn ensure_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(|e| StoreError::unwritable(path, e))
}

#[derive(Deserialize)]
struct Header {
    version: Option<u32>,
}

/// Parses a versioned JSON document. Older versions go through `migrate`; newer
/// ones are refused. The migrated document is rewritten on the next save simply
/// because every save writes `FORMAT_VERSION`.
pub fn parse_versioned<T: DeserializeOwned>(path: &Path, bytes: &[u8]) -> Result<T> {
    let header: Header =
        serde_json::from_slice(bytes).map_err(|e| StoreError::unreadable(path, e))?;
    let version = header
        .version
        .ok_or_else(|| StoreError::unreadable(path, "no \"version\" field"))?;
    if version > FORMAT_VERSION {
        return Err(StoreError::NewerVersion {
            path: path.to_path_buf(),
            found: version,
            supported: FORMAT_VERSION,
        });
    }
    if version == FORMAT_VERSION {
        return serde_json::from_slice(bytes).map_err(|e| StoreError::unreadable(path, e));
    }
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| StoreError::unreadable(path, e))?;
    let value = migrate(value, version).map_err(|e| StoreError::unreadable(path, e))?;
    serde_json::from_value(value).map_err(|e| StoreError::unreadable(path, e))
}

/// The migration hook: brings a document of version `from` up to `FORMAT_VERSION`
/// one step at a time. Version 1 is the first format, so there is nothing older to
/// upgrade yet; when format 2 arrives, add an arm `1 => { reshape; set version 2 }`
/// and loop until the version is current.
fn migrate(value: serde_json::Value, from: u32) -> std::result::Result<serde_json::Value, String> {
    match from {
        FORMAT_VERSION => Ok(value),
        v => Err(format!(
            "format version {v} is not one this program can read"
        )),
    }
}

/// Reads and parses a versioned JSON file; `Ok(None)` if it does not exist.
pub fn read_versioned<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match read_optional(path)? {
        None => Ok(None),
        Some(bytes) => parse_versioned(path, &bytes).map(Some),
    }
}

/// Serialises and writes a JSON document atomically.
pub fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| StoreError::unwritable(path, io::Error::other(e)))?;
    bytes.push(b'\n');
    write_atomic(path, &bytes)
}

/// Appends one line to a JSON-lines log. If a previous append was cut short (no
/// trailing newline), a newline is written first so the new line stays intact.
pub fn append_line(path: &Path, line: &str) -> Result<()> {
    let r = (|| -> io::Result<()> {
        let mut f = with_retry(|| {
            OpenOptions::new()
                .create(true)
                .read(true)
                .append(true)
                .open(path)
        })?;
        let len = f.metadata()?.len();
        let mut buf = Vec::with_capacity(line.len() + 2);
        if len > 0 {
            let mut last = [0u8; 1];
            f.seek(SeekFrom::Start(len - 1))?;
            f.read_exact(&mut last)?;
            if last[0] != b'\n' {
                buf.push(b'\n');
            }
        }
        buf.extend_from_slice(line.as_bytes());
        buf.push(b'\n');
        f.write_all(&buf)
    })();
    r.map_err(|e| StoreError::unwritable(path, e))
}

/// The exclusive advisory lock on `<data>/lock`, released on drop.
#[derive(Debug)]
pub struct LockGuard {
    _file: File,
}

/// Takes the exclusive lock, polling until `timeout`.
pub fn lock(path: &Path, timeout: Duration) -> Result<LockGuard> {
    let file = with_retry(|| {
        OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)
    })
    .map_err(|e| StoreError::unwritable(path, e))?;
    let start = Instant::now();
    let mut pause = Duration::from_millis(1);
    loop {
        match fs4::fs_std::FileExt::try_lock_exclusive(&file) {
            Ok(true) => return Ok(LockGuard { _file: file }),
            Ok(false) => {}
            Err(e) if transient(&e) => {}
            Err(e) => return Err(StoreError::unwritable(path, e)),
        }
        let waited = start.elapsed();
        if waited >= timeout {
            return Err(StoreError::Locked {
                path: path.to_path_buf(),
                waited,
            });
        }
        sleep(pause.min(timeout - waited));
        pause = (pause * 2).min(Duration::from_millis(20));
    }
}
