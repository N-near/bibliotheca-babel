//! Safe filesystem move operations with collision and self-containment guards.

use std::{
    error::Error,
    fmt, fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// Result of a move request that completed or needs user confirmation.
#[derive(Debug, PartialEq, Eq)]
pub enum MoveOutcome {
    /// The source already has the requested parent directory.
    AlreadyThere,
    /// The destination name is occupied and must not be overwritten.
    NeedsConfirmation,
    /// The move completed through a verified copy after a cross-device rename failure.
    MovedCrossDevice,
    /// The source was moved with a same-filesystem rename.
    Moved,
}

/// Failure from validating or performing a guarded move.
#[derive(Debug)]
pub enum MoveError {
    /// The destination does not exist or is not a directory.
    InvalidDestination(PathBuf),
    /// The source directory cannot be moved into itself or a descendant.
    MoveIntoSelf,
    /// A destination directory matches a protected conventional folder name.
    SimilarFolderExists(PathBuf),
    /// The source or destination is a critical system path.
    ForbiddenPath(PathBuf),
    /// An I/O operation failed, with its action and path retained for display.
    Io {
        action: &'static str,
        path: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for MoveError {
    /// Formats the guard or I/O failure with the relevant path context.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDestination(path) => write!(
                formatter,
                "invalid destination directory: {}",
                path.display()
            ),
            Self::MoveIntoSelf => {
                formatter.write_str("cannot move a directory into itself or a descendant")
            }
            Self::SimilarFolderExists(path) => write!(
                formatter,
                "destination folder requires confirmation: {}",
                path.display()
            ),
            Self::ForbiddenPath(path) => {
                write!(
                    formatter,
                    "moving through a critical system path is forbidden: {}",
                    path.display()
                )
            }
            Self::Io {
                action,
                path,
                source,
            } => write!(formatter, "{action} {}: {source}", path.display()),
        }
    }
}

impl Error for MoveError {
    /// Returns the underlying I/O error when the failure came from the filesystem.
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Moves `src` into `dest_dir` without overwriting an existing entry.
///
/// Existing conventional destination folders (`Trash`, `Papelera`, `inbox`,
/// and `dest`, compared case-insensitively) are treated as protected targets
/// and require a caller to obtain confirmation before retrying elsewhere.
/// Cross-device moves are staged beside the destination, verified, then
/// published atomically; the source is removed only after publication.
///
/// Returns `AlreadyThere` for a source whose parent equals `dest_dir`, and
/// `NeedsConfirmation` when the destination name is already occupied.
/// Filesystem failures include the relevant action and path in `MoveError::Io`.
pub fn move_path(src: &Path, dest_dir: &Path) -> Result<MoveOutcome, MoveError> {
    if is_forbidden_path(src) {
        return Err(MoveError::ForbiddenPath(src.to_path_buf()));
    }
    if is_forbidden_path(dest_dir) {
        return Err(MoveError::ForbiddenPath(dest_dir.to_path_buf()));
    }
    if src.parent() == Some(dest_dir) {
        return Ok(MoveOutcome::AlreadyThere);
    }
    let source_metadata =
        fs::symlink_metadata(src).map_err(|error| io_error("inspect source", src, error))?;
    let resolved_source = resolve_guard_path(src, !source_metadata.file_type().is_symlink())
        .map_err(|error| io_error("resolve source", src, error))?;
    if is_forbidden_path(&resolved_source) {
        return Err(MoveError::ForbiddenPath(resolved_source));
    }
    let resolved_destination = resolve_guard_path(dest_dir, true)
        .map_err(|error| io_error("resolve destination", dest_dir, error))?;
    if is_forbidden_path(&resolved_destination) {
        return Err(MoveError::ForbiddenPath(resolved_destination));
    }
    let destination_metadata =
        fs::metadata(dest_dir).map_err(|error| io_error("inspect destination", dest_dir, error))?;
    if !destination_metadata.is_dir() {
        return Err(MoveError::InvalidDestination(dest_dir.to_path_buf()));
    }
    if is_protected_folder(dest_dir) {
        return Err(MoveError::SimilarFolderExists(dest_dir.to_path_buf()));
    }
    if source_metadata.is_dir() && is_same_or_descendant(src, dest_dir)? {
        return Err(MoveError::MoveIntoSelf);
    }
    let name = src.file_name().ok_or_else(|| MoveError::Io {
        action: "resolve source name",
        path: src.to_path_buf(),
        source: io::Error::new(io::ErrorKind::InvalidInput, "source has no file name"),
    })?;
    let destination = dest_dir.join(name);
    if fs::symlink_metadata(&destination).is_ok() {
        return Ok(MoveOutcome::NeedsConfirmation);
    }
    match fs::rename(src, &destination) {
        Ok(()) => Ok(MoveOutcome::Moved),
        Err(error) if is_cross_device(&error) => {
            copy_then_remove(src, &destination, &source_metadata)?;
            Ok(MoveOutcome::MovedCrossDevice)
        }
        Err(error) => Err(io_error("move source", src, error)),
    }
}

fn resolve_guard_path(path: &Path, follow_final_symlink: bool) -> io::Result<PathBuf> {
    if follow_final_symlink {
        match fs::canonicalize(path) {
            Ok(resolved) => return Ok(resolved),
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            Err(_) => {}
        }
    }
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "path has no final component")
    })?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Ok(fs::canonicalize(parent)?.join(name))
}

/// Returns whether `path` is a critical system directory or one of its descendants.
///
/// The filesystem root itself is denied, while ordinary paths such as `/home`
/// and `/tmp` remain available. Relative paths are never considered forbidden.
pub fn is_forbidden_path(path: &Path) -> bool {
    if path == Path::new("/") {
        return true;
    }
    [
        "/bin", "/sbin", "/etc", "/usr", "/var", "/lib", "/lib64", "/boot", "/dev", "/proc", "/sys",
    ]
    .iter()
    .any(|protected| path.starts_with(protected))
}

fn io_error(action: &'static str, path: &Path, source: io::Error) -> MoveError {
    MoveError::Io {
        action,
        path: path.to_path_buf(),
        source,
    }
}

fn is_protected_folder(destination: &Path) -> bool {
    let Some(name) = destination.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    ["trash", "papelera", "inbox", "dest"]
        .iter()
        .any(|protected| name.eq_ignore_ascii_case(protected))
}

fn is_same_or_descendant(src: &Path, dest_dir: &Path) -> Result<bool, MoveError> {
    let source =
        fs::canonicalize(src).map_err(|error| io_error("resolve source directory", src, error))?;
    let destination = fs::canonicalize(dest_dir)
        .map_err(|error| io_error("resolve destination directory", dest_dir, error))?;
    Ok(destination == source || destination.starts_with(source))
}

fn is_cross_device(error: &io::Error) -> bool {
    #[cfg(unix)]
    {
        error.raw_os_error() == Some(18)
    }
    #[cfg(not(unix))]
    {
        error.kind() == io::ErrorKind::CrossesDevices
    }
}

fn copy_then_remove(
    src: &Path,
    destination: &Path,
    metadata: &fs::Metadata,
) -> Result<(), MoveError> {
    let staging = staging_path(destination)?;
    if let Err(error) = copy_entry(src, &staging, metadata) {
        let _ = remove_entry(&staging);
        return Err(io_error("stage cross-device copy", &staging, error));
    }
    let verify = verify_entry(src, &staging)
        .map_err(|error| io_error("verify cross-device copy", &staging, error));
    if let Err(error) = verify {
        let _ = remove_entry(&staging);
        return Err(error);
    }
    if let Err(error) = fs::rename(&staging, destination) {
        let _ = remove_entry(&staging);
        return Err(io_error("publish cross-device copy", destination, error));
    }
    if let Err(error) = remove_entry(src) {
        let _ = remove_entry(destination);
        return Err(io_error("remove moved source", src, error));
    }
    Ok(())
}

fn staging_path(destination: &Path) -> Result<PathBuf, MoveError> {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    let name = destination
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    for _ in 0..100 {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let staging = parent.join(format!(".{name}.babel-move-{}-{id}", std::process::id()));
        if fs::symlink_metadata(&staging).is_err() {
            return Ok(staging);
        }
    }
    Err(io_error(
        "allocate staging path",
        destination,
        io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not find an unused staging name",
        ),
    ))
}

fn copy_entry(src: &Path, destination: &Path, metadata: &fs::Metadata) -> io::Result<()> {
    let file_type = metadata.file_type();
    if file_type.is_symlink() {
        let target = fs::read_link(src)?;
        create_symlink(
            &target,
            destination,
            fs::metadata(src).map(|meta| meta.is_dir()).unwrap_or(false),
        )
    } else if file_type.is_dir() {
        fs::create_dir(destination)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let child_metadata = fs::symlink_metadata(entry.path())?;
            copy_entry(
                &entry.path(),
                &destination.join(entry.file_name()),
                &child_metadata,
            )?;
        }
        fs::set_permissions(destination, metadata.permissions())
    } else {
        fs::copy(src, destination)?;
        fs::set_permissions(destination, metadata.permissions())
    }
}

#[cfg(unix)]
fn create_symlink(target: &Path, destination: &Path, _is_dir: bool) -> io::Result<()> {
    std::os::unix::fs::symlink(target, destination)
}

#[cfg(windows)]
fn create_symlink(target: &Path, destination: &Path, is_dir: bool) -> io::Result<()> {
    if is_dir {
        std::os::windows::fs::symlink_dir(target, destination)
    } else {
        std::os::windows::fs::symlink_file(target, destination)
    }
}

#[cfg(not(any(unix, windows)))]
fn create_symlink(_target: &Path, _destination: &Path, _is_dir: bool) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "symlinks are unsupported on this platform",
    ))
}

fn verify_entry(source: &Path, copied: &Path) -> io::Result<()> {
    let source_metadata = fs::symlink_metadata(source)?;
    let copied_metadata = fs::symlink_metadata(copied)?;
    if source_metadata.file_type().is_symlink() {
        return if fs::read_link(source)? == fs::read_link(copied)? {
            Ok(())
        } else {
            Err(io::Error::other("symlink target differs after copy"))
        };
    }
    if source_metadata.is_dir() {
        if !copied_metadata.is_dir() {
            return Err(io::Error::other("copied entry is not a directory"));
        }
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            verify_entry(&entry.path(), &copied.join(entry.file_name()))?;
        }
        return Ok(());
    }
    if !copied_metadata.is_file() || source_metadata.len() != copied_metadata.len() {
        return Err(io::Error::other("copied file size differs"));
    }
    let source_bytes = fs::read(source)?;
    let copied_bytes = fs::read(copied)?;
    if source_bytes == copied_bytes {
        Ok(())
    } else {
        Err(io::Error::other("copied file contents differ"))
    }
}

fn remove_entry(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

#[cfg(test)]
mod tests;
