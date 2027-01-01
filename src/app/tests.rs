use super::*;

#[test]
fn test_navigation_bounds() {
    let mut app = App {
        current_dir: PathBuf::from("/test-directory"),
        entries: vec!["one.txt".into(), "two.txt".into(), "three.txt".into()],
        marked: Default::default(),
        selected: 0,
        show_hidden: false,
        status: None,
        logo_path: None,
        input_mode: None,
        input: String::new(),
        delete_confirmation: false,
        preview_focused: false,
        clipboard: None,
        context_menu: None,
        list_offset: 0,
        dragging_file: None,
        drag_over_waifu: false,
        move_state: None,
    };

    for _ in 0..5 {
        app.move_selection(true);
    }
    assert!(app.selected < app.entries.len());
    assert_eq!(app.selected, 2);

    for _ in 0..5 {
        app.move_selection(false);
    }
    assert_eq!(app.selected, 0);
}

#[test]
fn test_change_directory() {
    let root = PathBuf::from(std::path::MAIN_SEPARATOR.to_string());
    let mut app = App {
        current_dir: root.clone(),
        entries: Vec::new(),
        marked: Default::default(),
        selected: 0,
        show_hidden: false,
        status: None,
        logo_path: None,
        input_mode: None,
        input: String::new(),
        delete_confirmation: false,
        preview_focused: false,
        clipboard: None,
        context_menu: None,
        list_offset: 0,
        dragging_file: None,
        drag_over_waifu: false,
        move_state: None,
    };

    app.go_parent()
        .expect("moving up from the root should succeed");

    assert_eq!(app.current_dir, root);
}

#[test]
fn context_menu_opens_moves_and_closes() {
    let mut app = App::new(std::env::temp_dir(), None).expect("temp dir is readable");
    app.open_context_menu((12, 7));
    assert_eq!(app.context_menu().map(|menu| menu.selected_item), Some(0));
    app.move_context_menu(true);
    assert_eq!(app.context_menu().map(|menu| menu.selected_item), Some(1));
    app.close_context_menu();
    assert_eq!(app.context_menu(), None);
}

#[test]
fn image_extension_validation_is_case_insensitive() {
    for name in ["art.png", "art.PNG", "art.jpg", "art.JPG", "art.jpeg"] {
        assert!(super::supported_image_path(Path::new(name)));
    }
    for name in ["art.txt", "art"] {
        assert!(!super::supported_image_path(Path::new(name)));
    }
}

#[test]
fn drag_tracks_file_hover_and_cancellation() {
    let mut app = App {
        current_dir: PathBuf::from("/tmp"),
        entries: vec!["logo.jpeg".into()],
        marked: Default::default(),
        selected: 0,
        show_hidden: false,
        status: None,
        logo_path: None,
        input_mode: None,
        input: String::new(),
        delete_confirmation: false,
        preview_focused: false,
        clipboard: None,
        context_menu: None,
        list_offset: 0,
        dragging_file: None,
        drag_over_waifu: false,
        move_state: None,
    };
    app.start_drag(0);
    assert_eq!(app.dragging_file(), Some(Path::new("/tmp/logo.jpeg")));
    app.set_drag_over_waifu(true);
    assert!(app.drag_over_waifu());
    assert_eq!(
        app.complete_drag(true),
        Some(PathBuf::from("/tmp/logo.jpeg"))
    );
    assert!(!app.drag_over_waifu());
    app.start_drag(0);
    assert_eq!(app.complete_drag(false), None);
    assert_eq!(app.dragging_file(), None);
    app.start_drag(0);
    app.cancel_drag();
    assert_eq!(app.dragging_file(), None);
}

struct MoveTestDirectory(PathBuf);

impl MoveTestDirectory {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "babel-app-move-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("test directory should be created");
        Self(path)
    }
}

impl Drop for MoveTestDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn move_test_app(root: &Path) -> App {
    std::fs::write(root.join("origin.txt"), b"payload").expect("source should be written");
    let mut app = App::new(root.to_path_buf(), None).expect("test directory should load");
    let source_index = app
        .entries()
        .iter()
        .position(|name| name == "origin.txt")
        .expect("source should be listed");
    app.select_entry(source_index);
    app
}

#[test]
fn move_mode_opens_and_escape_cancels_without_changes() {
    let root = MoveTestDirectory::new();
    let mut app = move_test_app(&root.0);
    app.begin_move();
    assert!(app.move_mode_active());
    app.cancel_move();
    assert!(!app.move_mode_active());
    assert_eq!(
        std::fs::read(root.0.join("origin.txt")).expect("source should remain"),
        b"payload"
    );
}

#[test]
fn move_destination_list_can_enter_a_subdirectory() {
    let root = MoveTestDirectory::new();
    let child = root.0.join("child");
    std::fs::create_dir(&child).expect("child directory should be created");
    let mut app = move_test_app(&root.0);
    app.begin_move();
    app.move_destination_selection_to(1);
    app.enter_move_destination();
    assert_eq!(
        app.move_state()
            .map(|state| state.destination_dir.as_path()),
        Some(child.as_path())
    );
    app.cancel_move();
}

#[test]
fn move_destination_list_excludes_hidden_directories() {
    let root = MoveTestDirectory::new();
    std::fs::create_dir(root.0.join("visible")).expect("visible directory should be created");
    std::fs::create_dir(root.0.join(".hidden")).expect("hidden directory should be created");
    let mut app = move_test_app(&root.0);
    app.begin_move();
    let destinations = app.move_destinations();
    assert_eq!(
        destinations.first().map(PathBuf::as_path),
        Some(root.0.as_path())
    );
    assert!(destinations.iter().any(|path| path.ends_with("visible")));
    assert!(!destinations.iter().any(|path| path.ends_with(".hidden")));
    app.cancel_move();
}

#[test]
fn manual_move_path_accepts_valid_and_rejects_invalid_destinations() {
    let root = MoveTestDirectory::new();
    let destination = root.0.join("destination");
    std::fs::create_dir(&destination).expect("destination should be created");
    let mut app = move_test_app(&root.0);
    app.begin_move();
    app.begin_move_path_input();
    for character in destination.to_string_lossy().chars() {
        app.edit_move_path(character);
    }
    app.submit_move_path();
    assert!(app.move_mode_active());
    assert!(destination.join("origin.txt").is_file());
    assert_eq!(app.moved_entries().len(), 1);
    assert_eq!(
        app.moved_entries()[0].current,
        destination.join("origin.txt")
    );
    app.cancel_move();

    let mut invalid_app = move_test_app(&root.0);
    invalid_app.begin_move();
    invalid_app.begin_move_path_input();
    for character in root.0.join("missing").to_string_lossy().chars() {
        invalid_app.edit_move_path(character);
    }
    invalid_app.submit_move_path();
    assert!(invalid_app.move_mode_active());
    assert!(root.0.join("origin.txt").is_file());
}

#[test]
fn collision_confirmation_no_keeps_both_entries_unchanged() {
    let root = MoveTestDirectory::new();
    let destination = root.0.join("destination");
    std::fs::create_dir(&destination).expect("destination should be created");
    std::fs::write(destination.join("origin.txt"), b"existing")
        .expect("collision entry should be written");
    let mut app = move_test_app(&root.0);
    app.begin_move();
    app.confirm_move_destination(1);
    assert!(app.move_confirmation_pending());
    app.answer_move_confirmation(false);
    assert!(app.move_mode_active());
    assert_eq!(
        std::fs::read(root.0.join("origin.txt")).expect("source should remain"),
        b"payload"
    );
    assert_eq!(
        std::fs::read(destination.join("origin.txt")).expect("destination should remain"),
        b"existing"
    );
    app.cancel_move();
}

#[test]
fn collision_confirmation_yes_reports_unsupported_overwrite() {
    let root = MoveTestDirectory::new();
    let destination = root.0.join("destination");
    std::fs::create_dir(&destination).expect("destination should be created");
    std::fs::write(destination.join("origin.txt"), b"existing")
        .expect("collision entry should be written");
    let mut app = move_test_app(&root.0);
    app.begin_move();
    app.confirm_move_destination(1);
    app.answer_move_confirmation(true);
    assert!(app.move_mode_active());
    assert_eq!(
        std::fs::read(root.0.join("origin.txt")).expect("source should remain"),
        b"payload"
    );
    assert_eq!(
        std::fs::read(destination.join("origin.txt")).expect("destination should remain"),
        b"existing"
    );
    assert!(app
        .status_message()
        .is_some_and(|message| message.contains("no permite reemplazos")));
    app.cancel_move();
}

#[test]
fn directory_move_requires_confirmation_and_no_keeps_files_unchanged() {
    let root = MoveTestDirectory::new();
    let source = root.0.join("folder");
    let destination = root.0.join("destination");
    std::fs::create_dir(&source).expect("source directory should be created");
    std::fs::create_dir(&destination).expect("destination should be created");
    let mut app = App::new(root.0.clone(), None).expect("test directory should load");
    let source_index = app
        .entries()
        .iter()
        .position(|name| name == "folder")
        .expect("folder should be listed");
    app.select_entry(source_index);
    app.begin_move();
    app.confirm_move_destination(1);
    assert!(app.move_confirmation_pending());
    assert!(app.move_confirmation_is_directory());
    app.answer_move_confirmation(false);
    assert!(app.move_mode_active());
    assert!(source.is_dir());
    assert!(!destination.join("folder").exists());
    assert!(app.moved_entries().is_empty());
    app.cancel_move();
}

#[test]
fn directory_move_yes_completes_and_keeps_mode_open() {
    let root = MoveTestDirectory::new();
    let source = root.0.join("folder");
    let destination = root.0.join("destination");
    std::fs::create_dir(&source).expect("source directory should be created");
    std::fs::create_dir(&destination).expect("destination should be created");
    let mut app = App::new(root.0.clone(), None).expect("test directory should load");
    let source_index = app
        .entries()
        .iter()
        .position(|name| name == "folder")
        .expect("folder should be listed");
    app.select_entry(source_index);
    app.begin_move();
    app.confirm_move_destination(1);
    app.answer_move_confirmation(true);
    assert!(app.move_mode_active());
    assert!(!source.exists());
    assert!(destination.join("folder").is_dir());
    assert_eq!(app.moved_entries().len(), 1);
    assert_eq!(app.moved_entries()[0].original, source);
    assert_eq!(app.moved_entries()[0].current, destination.join("folder"));
    app.cancel_move();
}

#[test]
fn move_mode_stays_open_and_records_multiple_file_moves() {
    let root = MoveTestDirectory::new();
    let destination = root.0.join("destination");
    std::fs::create_dir(&destination).expect("destination should be created");
    std::fs::write(root.0.join("a.txt"), b"a").expect("first source should be written");
    std::fs::write(root.0.join("b.txt"), b"b").expect("second source should be written");
    let mut app = App::new(root.0.clone(), None).expect("test directory should load");
    app.begin_move();
    app.confirm_move_destination(1);
    assert!(app.move_mode_active());
    assert_eq!(app.moved_entries().len(), 1);
    app.begin_move();
    app.confirm_move_destination(0);
    assert!(app.move_mode_active());
    assert_eq!(app.moved_entries().len(), 2);
    assert!(destination.join("a.txt").exists());
    assert!(destination.join("b.txt").exists());
    app.cancel_move();
}

#[test]
fn marks_toggle_count_and_clear() {
    let mut app = App {
        current_dir: PathBuf::from("/test"),
        entries: vec!["a".into(), "b".into()],
        marked: Default::default(),
        selected: 0,
        show_hidden: false,
        status: None,
        logo_path: None,
        input_mode: None,
        input: String::new(),
        delete_confirmation: false,
        preview_focused: false,
        clipboard: None,
        context_menu: None,
        list_offset: 0,
        dragging_file: None,
        drag_over_waifu: false,
        move_state: None,
    };
    app.toggle_mark();
    assert_eq!(app.marked_count(), 1);
    assert!(app.is_marked(0));
    app.toggle_mark();
    assert_eq!(app.marked_count(), 0);
    app.toggle_mark();
    app.clear_marks();
    assert_eq!(app.marked_count(), 0);
}

#[test]
fn marked_batch_moves_all_valid_files() {
    let root = MoveTestDirectory::new();
    let destination = root.0.join("destination");
    std::fs::create_dir(&destination).expect("destination should be created");
    std::fs::write(root.0.join("a.txt"), b"a").expect("first file should be written");
    std::fs::write(root.0.join("b.txt"), b"b").expect("second file should be written");
    let mut app = App::new(root.0.clone(), None).expect("test directory should load");
    app.toggle_mark();
    app.move_selection(true);
    app.toggle_mark();
    app.begin_move();
    app.confirm_move_destination(1);
    assert!(destination.join("a.txt").exists());
    assert!(destination.join("b.txt").exists());
    assert_eq!(app.moved_entries().len(), 2);
    assert_eq!(app.marked_count(), 0);
}

#[test]
fn batch_collision_prompts_and_continues_with_other_files() {
    let root = MoveTestDirectory::new();
    let destination = root.0.join("destination");
    std::fs::create_dir(&destination).expect("destination should be created");
    std::fs::write(root.0.join("a.txt"), b"source").expect("source should be written");
    std::fs::write(destination.join("a.txt"), b"existing").expect("collision should be written");
    std::fs::write(root.0.join("b.txt"), b"b").expect("other source should be written");
    let mut app = App::new(root.0.clone(), None).expect("test directory should load");
    for index in 0..2 {
        app.select_entry(index);
        app.toggle_mark();
    }
    app.begin_move();
    app.confirm_move_destination(1);
    assert!(app.move_confirmation_pending());
    app.answer_move_confirmation(false);
    assert!(root.0.join("a.txt").exists());
    assert_eq!(
        std::fs::read(destination.join("a.txt")).expect("existing file remains"),
        b"existing"
    );
    assert!(destination.join("b.txt").exists());
    assert!(app
        .status_message()
        .is_some_and(|message| message.contains("fallidos: 1")));
}

#[test]
fn changing_directory_clears_marks() {
    let root = MoveTestDirectory::new();
    let child = root.0.join("child");
    std::fs::create_dir(&child).expect("child should be created");
    let mut app = App::new(root.0.clone(), None).expect("test directory should load");
    app.toggle_mark();
    app.select_entry(
        app.entries()
            .iter()
            .position(|name| name == "child")
            .expect("child listed"),
    );
    app.enter_selected().expect("child should open");
    assert_eq!(app.marked_count(), 0);
}

#[test]
fn empty_list_does_not_start_move_mode() {
    let root = MoveTestDirectory::new();
    let app = App::new(root.0.clone(), None).expect("empty test directory should load");
    let mut app = app;
    app.begin_move();
    assert!(!app.move_mode_active());
    assert_eq!(app.marked_count(), 0);
}
