use super::*;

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

#[cfg(unix)]
#[test]
fn move_rejects_destination_symlink_into_forbidden_directory() {
    use std::os::unix::fs::symlink;

    let root = TestDirectory::new();
    let source = root.path().join("source.txt");
    let destination = root.path().join("protected-link");
    fs::write(&source, b"preserved").expect("source should be written");
    symlink("/etc", &destination).expect("destination symlink should be created");

    assert!(matches!(
        move_path(&source, &destination),
        Err(MoveError::ForbiddenPath(path)) if path == Path::new("/etc")
    ));
    assert_eq!(
        fs::read(&source).expect("source should remain"),
        b"preserved"
    );
}

#[cfg(unix)]
#[test]
fn move_allows_destination_symlink_into_temporary_directory() {
    use std::os::unix::fs::symlink;

    let root = TestDirectory::new();
    let source = root.path().join("source.txt");
    let real_destination = root.path().join("real-destination");
    let destination_link = root.path().join("temporary-link");
    fs::write(&source, b"payload").expect("source should be written");
    fs::create_dir(&real_destination).expect("destination directory should be created");
    symlink(&real_destination, &destination_link).expect("destination symlink should be created");

    assert_eq!(
        move_path(&source, &destination_link).expect("temporary destination should be allowed"),
        MoveOutcome::Moved
    );
    assert_eq!(
        fs::read(real_destination.join("source.txt")).expect("moved file should exist"),
        b"payload"
    );
}
