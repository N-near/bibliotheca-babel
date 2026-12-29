//! Application state and file manager actions.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Converts I/O errors into interface messages without exposing paths or
/// operating system details.
///
/// The `action` describes the operation that failed and is included in the
/// fallback message for error kinds without a dedicated translation.
pub fn friendly_io_error(error: &io::Error, action: &str) -> String {
    match error.kind() {
        io::ErrorKind::PermissionDenied => "Error: Permiso denegado".into(),
        io::ErrorKind::NotFound => "Error: No se encontró el archivo o directorio".into(),
        io::ErrorKind::AlreadyExists => "Error: Ya existe un elemento con ese nombre".into(),
        _ => format!("Error: No se pudo {action}"),
    }
}

/// Returns whether a path has a supported PNG or JPEG file extension.
pub fn supported_image_path(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("png" | "jpg" | "jpeg")
    )
}

/// State and actions for the file manager application.
pub struct App {
    current_dir: PathBuf,
    entries: Vec<String>,
    selected: usize,
    show_hidden: bool,
    status: Option<(String, Instant)>,
    logo_path: Option<String>,
    input_mode: Option<InputMode>,
    input: String,
    delete_confirmation: bool,
    preview_focused: bool,
    clipboard: Option<(PathBuf, bool)>,
    context_menu: Option<ContextMenu>,
    list_offset: usize,
    dragging_file: Option<PathBuf>,
    drag_over_waifu: bool,
}

/// An action that can be selected from the context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    /// Opens the selected entry.
    Open,
    /// Copies the selected entry to the internal clipboard.
    Copy,
    /// Marks the selected entry for moving.
    Cut,
    /// Pastes the internal clipboard into the current directory.
    Paste,
    /// Renames the selected entry.
    Rename,
    /// Deletes the selected entry.
    Delete,
    /// Creates a directory in the current directory.
    NewDirectory,
    /// Closes the context menu without an action.
    Cancel,
}

/// Position and selection state for the context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextMenu {
    /// Screen coordinates where the menu is anchored.
    pub anchor: (u16, u16),
    /// Index of the currently selected menu item.
    pub selected_item: usize,
}

/// Kind of text input currently requested by the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputMode {
    /// Requests a name for a new directory.
    CreateDirectory,
    /// Requests a replacement name for the selected entry.
    Rename,
}

impl App {
    /// Creates application state for the given directory and optional logo.
    ///
    /// Returns an I/O error if the directory entries cannot be read.
    pub fn new(current_dir: PathBuf, logo_path: Option<String>) -> io::Result<Self> {
        let entries = Self::read_entries(&current_dir, false)?;
        Ok(Self {
            current_dir,
            entries,
            selected: 0,
            show_hidden: false,
            status: None,
            logo_path,
            input_mode: None,
            input: String::new(),
            delete_confirmation: false,
            preview_focused: false,
            clipboard: None,
            context_menu: None,
            list_offset: 0,
            dragging_file: None,
            drag_over_waifu: false,
        })
    }

    /// Reads, filters, and sorts the entries in a directory.
    ///
    /// Returns an I/O error if the directory or any entry cannot be read.
    fn read_entries(path: &Path, show_hidden: bool) -> io::Result<Vec<String>> {
        let mut entries: Vec<String> = fs::read_dir(path)?
            .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
            .filter(|entry| {
                show_hidden || entry.as_ref().map_or(true, |name| !name.starts_with('.'))
            })
            .collect::<io::Result<_>>()?;
        entries.sort_unstable();
        Ok(entries)
    }

    /// Loads a directory and replaces the current navigation state on success.
    fn change_dir(&mut self, path: PathBuf) -> io::Result<()> {
        // Keep the current state intact if reading the destination fails.
        let entries = Self::read_entries(&path, self.show_hidden)?;
        self.current_dir = path;
        self.entries = entries;
        self.selected = 0;
        self.status = None;
        Ok(())
    }

    /// Returns the entries currently displayed in the file list.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Returns the current directory.
    pub fn current_dir(&self) -> &Path {
        &self.current_dir
    }

    /// Returns the index of the selected entry.
    pub fn selected(&self) -> usize {
        self.selected
    }
    /// Returns the current context menu state, if one is open.
    pub fn context_menu(&self) -> Option<ContextMenu> {
        self.context_menu
    }
    /// Opens the context menu at the given screen coordinates.
    pub fn open_context_menu(&mut self, anchor: (u16, u16)) {
        self.context_menu = Some(ContextMenu {
            anchor,
            selected_item: 0,
        });
    }
    /// Closes the context menu.
    pub fn close_context_menu(&mut self) {
        self.context_menu = None;
    }
    /// Moves the context menu selection up or down, clamping it to valid items.
    pub fn move_context_menu(&mut self, down: bool) {
        if let Some(menu) = self.context_menu.as_mut() {
            menu.selected_item = if down {
                (menu.selected_item + 1).min(9)
            } else {
                menu.selected_item.saturating_sub(1)
            };
        }
    }
    /// Sets the first visible entry index in the file list.
    pub fn set_list_offset(&mut self, offset: usize) {
        self.list_offset = offset;
    }
    /// Returns the first visible entry index in the file list.
    pub fn list_offset(&self) -> usize {
        self.list_offset
    }
    /// Returns whether the internal clipboard contains an entry.
    pub fn can_paste(&self) -> bool {
        self.clipboard.is_some()
    }
    /// Starts dragging the entry at `index`, if it exists.
    pub fn start_drag(&mut self, index: usize) {
        self.dragging_file = self
            .entries
            .get(index)
            .map(|name| self.current_dir.join(name));
        self.drag_over_waifu = false;
    }
    /// Returns the path currently being dragged, if any.
    pub fn dragging_file(&self) -> Option<&Path> {
        self.dragging_file.as_deref()
    }
    /// Updates whether the current drag is hovering over the Waifu panel.
    pub fn set_drag_over_waifu(&mut self, over: bool) {
        self.drag_over_waifu = over && self.dragging_file.is_some();
    }
    /// Returns whether the active drag is over the Waifu panel.
    pub fn drag_over_waifu(&self) -> bool {
        self.drag_over_waifu
    }
    /// Completes the active drag and returns its path when dropped over Waifu.
    pub fn complete_drag(&mut self, over_waifu: bool) -> Option<PathBuf> {
        let path = self.dragging_file.take();
        self.drag_over_waifu = false;
        over_waifu.then_some(path).flatten()
    }
    /// Cancels the active drag and clears its hover state.
    pub fn cancel_drag(&mut self) {
        self.dragging_file = None;
        self.drag_over_waifu = false;
    }

    /// Returns whether hidden entries are included in the file list.
    pub fn show_hidden(&self) -> bool {
        self.show_hidden
    }

    /// Returns the configured logo path, if one is set.
    pub fn logo_path(&self) -> Option<&str> {
        self.logo_path.as_deref()
    }

    /// Sets the configured logo path in application state.
    pub fn set_logo_path(&mut self, logo_path: Option<String>) {
        self.logo_path = logo_path;
    }

    /// Returns the current status message while it remains active.
    pub fn status_message(&self) -> Option<&str> {
        self.status
            .as_ref()
            .filter(|(_, expires_at)| Instant::now() < *expires_at)
            .map(|(message, _)| message.as_str())
    }

    /// Returns whether the preview panel currently has focus.
    pub fn preview_focused(&self) -> bool {
        self.preview_focused
    }

    #[cfg(feature = "voice")]
    /// Toggles keyboard focus between the file list and preview panel.
    pub fn toggle_preview_focus(&mut self) {
        self.preview_focused = !self.preview_focused;
    }

    /// Returns the active input mode, if the application is accepting text.
    pub fn input_mode(&self) -> Option<InputMode> {
        self.input_mode
    }
    /// Returns the current text input buffer.
    pub fn input(&self) -> &str {
        &self.input
    }
    /// Returns whether a delete confirmation is pending.
    pub fn delete_confirmation(&self) -> bool {
        self.delete_confirmation
    }
    /// Requests deletion confirmation when an entry is selected.
    pub fn request_delete(&mut self) {
        self.delete_confirmation = self.entries.get(self.selected).is_some();
    }
    /// Accepts or rejects a pending delete confirmation.
    pub fn answer_delete(&mut self, yes: bool) {
        if self.delete_confirmation && yes {
            self.delete_selected();
        } else if self.delete_confirmation {
            self.set_status("Borrado cancelado".into());
        }
        self.delete_confirmation = false;
    }

    /// Begins collecting text for the specified input operation.
    pub fn begin_input(&mut self, mode: InputMode) {
        self.input_mode = Some(mode);
        self.input.clear();
    }

    /// Appends a character to the active input buffer.
    pub fn edit_input(&mut self, key: char) {
        self.input.push(key);
    }

    /// Removes the last character from the active input buffer.
    pub fn backspace_input(&mut self) {
        self.input.pop();
    }

    /// Cancels text input and clears its buffer.
    pub fn cancel_input(&mut self) {
        self.input_mode = None;
        self.input.clear();
    }

    /// Applies the current input as a directory name or replacement name.
    ///
    /// Empty input is rejected with a status message; filesystem errors are
    /// reported through the application status.
    pub fn submit_input(&mut self) {
        let Some(mode) = self.input_mode else {
            return;
        };
        let name = self.input.trim().to_string();
        self.cancel_input();
        if name.is_empty() {
            self.set_status("El nombre no puede estar vacío".into());
            return;
        }
        let result = match mode {
            InputMode::CreateDirectory => fs::create_dir(self.current_dir.join(&name)),
            InputMode::Rename => self.rename_selected(&name),
        };
        self.finish_file_operation(result);
    }

    /// Renames the selected entry, rejecting an existing destination.
    fn rename_selected(&self, new_name: &str) -> io::Result<()> {
        let Some(source) = self.selected_path() else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "No hay elemento seleccionado",
            ));
        };
        let destination = self.current_dir.join(new_name);
        if source != destination && destination.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Ya existe un elemento con ese nombre",
            ));
        }
        fs::rename(source, destination)
    }

    /// Copies or marks the selected entry for moving via the internal clipboard.
    pub fn copy_selected_to_clipboard(&mut self, copy: bool) {
        let Some(path) = self.selected_path() else {
            self.set_status("No hay elemento seleccionado".into());
            return;
        };
        self.clipboard = Some((path, copy));
        self.set_status(if copy {
            "Copiado al portapapeles".into()
        } else {
            "Listo para mover".into()
        });
    }

    /// Pastes the internal clipboard into the current directory.
    ///
    /// Existing destinations are rejected and filesystem errors are reported
    /// through the application status.
    pub fn paste_clipboard(&mut self) {
        let Some((source, copy)) = self.clipboard.clone() else {
            self.set_status("El portapapeles está vacío".into());
            return;
        };
        let Some(name) = source.file_name() else {
            self.set_status("No se pudo determinar el nombre del archivo".into());
            return;
        };
        let destination = self.current_dir.join(name);
        let result = if destination.exists() {
            Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Ya existe un elemento con ese nombre",
            ))
        } else if copy {
            fs::copy(&source, &destination).map(|_| ())
        } else {
            fs::rename(&source, &destination)
        };

        let succeeded = result.is_ok();
        self.finish_file_operation(result);
        if succeeded && !copy {
            self.clipboard = None;
        }
    }

    /// Deletes the selected file or directory and refreshes the file list.
    pub fn delete_selected(&mut self) {
        let Some(name) = self.entries.get(self.selected).cloned() else {
            return;
        };
        let path = self.current_dir.join(name);
        let result = match fs::metadata(&path) {
            Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
            Ok(_) => fs::remove_file(path),
            Err(error) => Err(error),
        };
        self.finish_file_operation(result);
    }

    /// Builds the path for the selected entry, if one exists.
    fn selected_path(&self) -> Option<PathBuf> {
        self.entries
            .get(self.selected)
            .map(|name| self.current_dir.join(name))
    }

    /// Stores a status message with the standard expiration time.
    fn set_status(&mut self, message: String) {
        self.status = Some((message, Instant::now() + Duration::from_secs(5)));
    }

    /// Displays a status message for the standard status duration.
    pub fn show_status(&mut self, message: String) {
        self.set_status(message);
    }

    /// Processes a recognized voice command.
    ///
    /// Returns `true` when the command requests that the application close.
    #[cfg(feature = "voice")]
    pub fn process_voice_command(&mut self, command: &str) -> bool {
        let command = command.to_lowercase();
        if command.contains("vista") || command.contains("preview") {
            self.toggle_preview_focus();
            return false;
        }
        if command.contains("salir") {
            return true;
        }
        let result = if command.contains("atrás") || command.contains("atras") {
            self.go_parent()
        } else if command.contains("entrar") {
            self.enter_selected()
        } else {
            return false;
        };
        if let Err(error) = result {
            self.set_status(friendly_io_error(&error, "navegar al directorio"));
        }
        false
    }

    /// Refreshes the file list after an operation and reports its outcome.
    fn finish_file_operation(&mut self, result: io::Result<()>) {
        match result {
            Ok(()) => match Self::read_entries(&self.current_dir, self.show_hidden) {
                Ok(entries) => {
                    self.entries = entries;
                    self.selected = self.selected.min(self.entries.len().saturating_sub(1));
                    self.set_status("Operación completada".into());
                }
                Err(error) => self.set_status(friendly_io_error(&error, "actualizar la lista")),
            },
            Err(error) => self.set_status(friendly_io_error(&error, "completar la operación")),
        }
    }

    /// Returns whether the named entry is a directory.
    pub fn is_dir(&self, name: &str) -> bool {
        fs::metadata(self.current_dir.join(name)).is_ok_and(|metadata| metadata.is_dir())
    }

    /// Toggles hidden entry visibility and reloads the current directory.
    ///
    /// Returns an I/O error if the directory cannot be read with the new setting.
    pub fn toggle_hidden(&mut self) -> io::Result<()> {
        let show_hidden = !self.show_hidden;
        let entries = Self::read_entries(&self.current_dir, show_hidden)?;
        self.show_hidden = show_hidden;
        self.entries = entries;
        self.selected = 0;
        Ok(())
    }

    /// Moves the selected entry one position up or down, within list bounds.
    pub fn move_selection(&mut self, down: bool) {
        if self.entries.is_empty() {
            self.selected = 0;
        } else if down {
            self.selected = (self.selected + 1).min(self.entries.len() - 1);
        } else {
            self.selected = self.selected.saturating_sub(1);
        }
    }

    /// Enters the selected directory, or reports that the selection is a file.
    ///
    /// Returns an I/O error if the selected path metadata or destination entries
    /// cannot be read.
    pub fn enter_selected(&mut self) -> io::Result<()> {
        // Clone the name so `entries` is not borrowed while mutating `self`.
        let Some(name) = self.entries.get(self.selected).cloned() else {
            return Ok(());
        };
        let path = self.current_dir.join(name);
        if fs::metadata(&path)?.is_dir() {
            self.change_dir(path)?;
        } else {
            self.status = Some((
                "No se puede entrar a un archivo".to_string(),
                Instant::now() + Duration::from_secs(3),
            ));
        }
        Ok(())
    }

    /// Selects and opens the entry at `index` when it is a directory.
    ///
    /// Returns an I/O error if opening the directory fails. Out-of-range indices
    /// are ignored.
    pub fn open_entry(&mut self, index: usize) -> io::Result<()> {
        if index >= self.entries.len() {
            return Ok(());
        }
        self.select_entry(index);
        if self.is_dir(&self.entries[index]) {
            self.enter_selected()?;
        }
        Ok(())
    }

    /// Selects the entry at `index` when it is within the file list.
    pub fn select_entry(&mut self, index: usize) {
        if index < self.entries.len() {
            self.selected = index;
        }
    }

    /// Changes to the parent directory when one exists.
    ///
    /// Returns an I/O error if the parent directory cannot be read.
    pub fn go_parent(&mut self) -> io::Result<()> {
        if let Some(parent) = self.current_dir.parent() {
            self.change_dir(parent.to_path_buf())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::App;
    use std::path::{Path, PathBuf};

    #[test]
    fn test_navigation_bounds() {
        let mut app = App {
            current_dir: PathBuf::from("/test-directory"),
            entries: vec!["one.txt".into(), "two.txt".into(), "three.txt".into()],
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
}
