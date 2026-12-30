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
    let destination_metadata =
        fs::metadata(dest_dir).map_err(|error| io_error("inspect destination", dest_dir, error))?;
    if !destination_metadata.is_dir() {
        return Err(MoveError::InvalidDestination(dest_dir.to_path_buf()));
    }
    if is_protected_folder(dest_dir) {
        return Err(MoveError::SimilarFolderExists(dest_dir.to_path_buf()));
    }
    let source_metadata =
        fs::symlink_metadata(src).map_err(|error| io_error("inspect source", src, error))?;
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
mod tests {
    use super::{is_forbidden_path, move_path, MoveError, MoveOutcome};
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
    };

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "babel-move-test-{}-{}",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("test directory should be created");
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn same_directory_is_no_op() {
        let root = TestDirectory::new();
        let source = root.path().join("item.txt");
        fs::write(&source, b"kept").expect("source should be written");
        assert_eq!(
            move_path(&source, root.path()).expect("same directory should be accepted"),
            MoveOutcome::AlreadyThere
        );
        assert_eq!(fs::read(source).expect("source should remain"), b"kept");
    }

    #[test]
    fn invalid_destination_returns_error() {
        let root = TestDirectory::new();
        let missing = root.path().join("missing");
        assert!(matches!(
            move_path(Path::new("source"), &missing),
            Err(MoveError::Io { .. })
        ));
    }

    #[test]
    fn occupied_destination_needs_confirmation_without_changes() {
        let root = TestDirectory::new();
        let source = root.path().join("source");
        let dest = root.path().join("destination");
        fs::create_dir(&dest).expect("destination should be created");
        fs::write(&source, b"source").expect("source should be written");
        fs::write(dest.join("source"), b"existing").expect("existing entry should be written");
        assert_eq!(
            move_path(&source, &dest).expect("collision should be reported"),
            MoveOutcome::NeedsConfirmation
        );
        assert!(source.exists());
        assert_eq!(
            fs::read(dest.join("source")).expect("destination should remain"),
            b"existing"
        );
    }

    #[test]
    fn directory_cannot_move_into_itself() {
        let root = TestDirectory::new();
        let source = root.path().join("folder");
        let nested = source.join("nested");
        fs::create_dir_all(&nested).expect("nested destination should be created");
        assert!(matches!(
            move_path(&source, &nested),
            Err(MoveError::MoveIntoSelf)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn symlink_move_preserves_link_and_target() {
        use std::os::unix::fs::symlink;
        let root = TestDirectory::new();
        let target = root.path().join("target");
        let source = root.path().join("link");
        let dest = root.path().join("destination");
        fs::create_dir(&dest).expect("destination should be created");
        fs::write(&target, b"target").expect("target should be written");
        symlink(&target, &source).expect("link should be created");
        assert_eq!(
            move_path(&source, &dest).expect("link should move"),
            MoveOutcome::Moved
        );
        assert!(!source.exists());
        assert_eq!(
            fs::read_link(dest.join("link")).expect("moved link should be readable"),
            target
        );
        assert_eq!(fs::read(target).expect("target should remain"), b"target");
    }

    #[test]
    fn valid_destination_moves_file() {
        let root = TestDirectory::new();
        let source = root.path().join("source");
        let dest = root.path().join("destination");
        fs::create_dir(&dest).expect("destination should be created");
        fs::write(&source, b"payload").expect("source should be written");
        assert_eq!(
            move_path(&source, &dest).expect("move should succeed"),
            MoveOutcome::Moved
        );
        assert!(!source.exists());
        assert_eq!(
            fs::read(dest.join("source")).expect("destination file should exist"),
            b"payload"
        );
    }

    #[test]
    fn staged_cross_device_copy_moves_directory_contents() {
        let root = TestDirectory::new();
        let source = root.path().join("source");
        let dest = root.path().join("destination");
        let moved = dest.join("source");
        fs::create_dir(&source).expect("source directory should be created");
        fs::write(source.join("item.txt"), b"payload").expect("child should be written");
        fs::create_dir(&dest).expect("destination should be created");
        let metadata = fs::symlink_metadata(&source).expect("source metadata should be readable");
        super::copy_then_remove(&source, &moved, &metadata).expect("staged copy should succeed");
        assert!(!source.exists());
        assert_eq!(
            fs::read(moved.join("item.txt")).expect("copied child should be readable"),
            b"payload"
        );
    }

    #[test]
    fn protected_similar_folder_requires_confirmation() {
        let root = TestDirectory::new();
        let source = root.path().join("source");
        let dest = root.path().join("TRASH");
        fs::create_dir(&dest).expect("destination should be created");
        fs::write(&source, b"kept").expect("source should be written");
        assert!(matches!(
            move_path(&source, &dest),
            Err(MoveError::SimilarFolderExists(_))
        ));
        assert!(source.exists());
        assert!(!dest.join("source").exists());
    }

    #[test]
    fn forbidden_path_guard_matches_system_roots_and_descendants() {
        for path in ["/", "/etc", "/usr/bin", "/proc/self", "/bin/tool"] {
            assert!(
                is_forbidden_path(Path::new(path)),
                "{path} should be forbidden"
            );
        }
        for path in ["/home/near/foo", "/tmp/foo", "relative/path", "etc/config"] {
            assert!(
                !is_forbidden_path(Path::new(path)),
                "{path} should be allowed"
            );
        }
    }

    #[test]
    fn move_rejects_forbidden_source_and_destination_without_changes() {
        let root = TestDirectory::new();
        let source = root.path().join("source.txt");
        let destination = root.path().join("destination");
        fs::create_dir(&destination).expect("destination should be created");
        fs::write(&source, b"preserved").expect("source should be written");

        assert!(matches!(
            move_path(Path::new("/etc"), &destination),
            Err(MoveError::ForbiddenPath(path)) if path == Path::new("/etc")
        ));
        assert!(matches!(
            move_path(&source, Path::new("/usr")),
            Err(MoveError::ForbiddenPath(path)) if path == Path::new("/usr")
        ));
        assert_eq!(
            fs::read(&source).expect("source should remain"),
            b"preserved"
        );
        assert!(!destination.join("source.txt").exists());
    }
}
