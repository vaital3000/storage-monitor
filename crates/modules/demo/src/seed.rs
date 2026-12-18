//! The sandbox the demo module cleans, written on its first discovery (phase 2b design,
//! section 9).
//!
//! The marker goes last. An interrupted attempt can fill in missing samples on retry.
//! A finished one is never repeated, which keeps a cleaned item cleaned.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::time::SystemTime;

use chrono::{DateTime, TimeDelta, Utc};
use nix::errno::Errno;
use nix::fcntl::{AtFlags, OFlag, openat};
use nix::sys::stat::{Mode, SFlag, fstatat, mkdirat};

/// Written last. A sandbox without it is one whose seeding did not finish.
pub(crate) const SEEDED: &str = ".seeded";

/// A folder holding a file of this name is marked keep.
pub(crate) const KEEP_MARKER: &str = "KEEP";

/// A folder of the sandbox: its files, and how long ago all of it was last modified.
struct Folder {
    name: &'static str,
    files: &'static [(&'static str, u64)],
    age_days: i64,
    keep: bool,
}

/// A file of the sandbox that stands for an object a tool manages, the way Docker manages an
/// image: removed by a command rather than through the port.
struct Object {
    name: &'static str,
    bytes: u64,
    age_days: i64,
}

/// Chosen so that every part of the module contract the v1 modules need runs at least once:
/// a stale folder and a recent one, a folder marked keep — older than both, because the mark
/// has to win over the age — an old object and a fresh one. The design's table has the
/// reasons.
const FOLDERS: [Folder; 3] = [
    Folder {
        name: "build-cache",
        files: &[
            ("a.o", 500_000),
            ("b.o", 500_000),
            ("c.o", 500_000),
            ("d.o", 500_000),
        ],
        age_days: 45,
        keep: false,
    },
    Folder {
        name: "logs",
        files: &[("app.log", 800_000), ("app.1.log", 400_000)],
        age_days: 3,
        keep: false,
    },
    Folder {
        name: "keepsake",
        files: &[("notes.txt", 500_000)],
        age_days: 200,
        keep: true,
    },
];

const OBJECTS: [Object; 2] = [
    Object {
        name: "old.object",
        bytes: 1_000_000,
        age_days: 60,
    },
    Object {
        name: "fresh.object",
        bytes: 3_000_000,
        age_days: 1,
    },
];

/// Open each component relative to its parent, even on a retry. A symlink in place
/// of the sandbox or a sample folder must never redirect writes to another tree.
fn directory(parent: &File, name: &str) -> io::Result<File> {
    match mkdirat(parent, name, Mode::S_IRWXU) {
        Ok(()) | Err(Errno::EEXIST) => {}
        Err(err) => return Err(err.into()),
    }
    let flags = OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
    Ok(openat(parent, name, flags, Mode::empty())?.into())
}

/// Only reuse a regular, single-link sample of the expected length. A collision
/// leaves the existing entry untouched and the sandbox unmarked.
fn present(parent: &File, name: &str, bytes: u64) -> io::Result<bool> {
    match fstatat(parent, name, AtFlags::AT_SYMLINK_NOFOLLOW) {
        Err(Errno::ENOENT) => Ok(false),
        Err(err) => Err(err.into()),
        Ok(stat)
            if SFlag::from_bits_truncate(stat.st_mode) & SFlag::S_IFMT == SFlag::S_IFREG
                && stat.st_nlink == 1
                && stat.st_size == bytes as i64 =>
        {
            Ok(true)
        }
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("unexpected demo entry {name}"),
        )),
    }
}

/// Writes the sandbox, dated from `now`: the clock of the port, so that a test decides how
/// old everything is.
pub(crate) fn ensure(data_dir: &Path, now: DateTime<Utc>) -> io::Result<()> {
    fs::create_dir_all(data_dir)?;
    let sandbox = directory(&File::open(data_dir)?, super::SANDBOX)?;
    if present(&sandbox, SEEDED, 0)? {
        return Ok(());
    }
    let ago = |days: i64| SystemTime::from(now - TimeDelta::days(days));
    for folder in &FOLDERS {
        let dir = directory(&sandbox, folder.name)?;
        let time = ago(folder.age_days);
        for (name, bytes) in folder.files {
            write(&dir, name, *bytes, time)?;
        }
        if folder.keep {
            write(&dir, KEEP_MARKER, 64, time)?;
        }
        // Last, because creating a file inside a folder moves the folder's own time.
        dir.set_modified(time)?;
    }
    for object in &OBJECTS {
        write(&sandbox, object.name, object.bytes, ago(object.age_days))?;
    }
    write(&sandbox, SEEDED, 0, SystemTime::from(now))
}

/// `bytes` of real data, dated `time`. Real, because a sparse file allocates nothing and
/// would be worth nothing to clean.
fn write(parent: &File, name: &str, bytes: u64, time: SystemTime) -> io::Result<()> {
    if present(parent, name, bytes)? {
        return Ok(());
    }
    let flags = OFlag::O_WRONLY | OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_CLOEXEC;
    let mut file = File::from(openat(parent, name, flags, Mode::S_IRUSR | Mode::S_IWUSR)?);
    let chunk = vec![0u8; 64 * 1024];
    let mut left = bytes;
    while left > 0 {
        let now = left.min(chunk.len() as u64);
        file.write_all(&chunk[..now as usize])?;
        left -= now;
    }
    file.set_modified(time)
}
