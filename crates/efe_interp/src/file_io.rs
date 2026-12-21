//! Exact-byte file access and same-directory replacement for the G4 APIs.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) enum ReadError {
    Io(io::Error),
    InvalidUtf8(usize),
}

pub(crate) fn read_text(path: &str) -> Result<String, ReadError> {
    let bytes = fs::read(path).map_err(ReadError::Io)?;
    String::from_utf8(bytes).map_err(|err| ReadError::InvalidUtf8(err.utf8_error().valid_up_to()))
}

pub(crate) fn error_kind(path: &str, err: &io::Error) -> &'static str {
    use io::ErrorKind;

    match err.kind() {
        ErrorKind::NotFound => "NotFound",
        ErrorKind::IsADirectory => "IsDirectory",
        // Windows can report access denied when the target is a directory.
        // Inspect it only on failure so ordinary access keeps its semantics.
        _ if fs::metadata(path).is_ok_and(|metadata| metadata.is_dir()) => "IsDirectory",
        ErrorKind::PermissionDenied => "PermissionDenied",
        _ => "Other",
    }
}

/// Writes beside the destination and closes the temporary before replacing
/// it. A failed write or rename leaves the original in place. The file
/// and the directory are not synced to disk.
pub(crate) fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    let Some(destination) = path.file_name() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a file path",
        ));
    };
    let parent = path.parent().unwrap_or(Path::new(""));
    let (mut file, temp) = Temporary::create(parent, destination)?;
    let written = file.write_all(data);
    drop(file);
    written?;
    temp.publish(path)
}

struct Temporary {
    path: PathBuf,
    armed: bool,
}

impl Temporary {
    fn create(parent: &Path, destination: &std::ffi::OsStr) -> io::Result<(File, Self)> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let seq = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!(".efe-write-{}-{seq}.tmp", std::process::id());
            if destination
                .to_str()
                .is_some_and(|dest| dest.eq_ignore_ascii_case(&name))
            {
                continue;
            }
            let path = parent.join(name);
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return Ok((file, Self { path, armed: true })),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
                Err(err) => return Err(err),
            }
        }
    }

    fn publish(mut self, destination: &Path) -> io::Result<()> {
        fs::rename(&self.path, destination)?;
        self.armed = false;
        Ok(())
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}
