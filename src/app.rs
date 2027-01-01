//! Application state and file manager actions.

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use bibliotheca_babel::file_move::{move_path, MoveError, MoveOutcome};

/// Supported image filename extensions, stored in lowercase.
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg"];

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
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            IMAGE_EXTENSIONS
                .iter()
                .any(|supported| extension.eq_ignore_ascii_case(supported))
        })
}

/// State and actions for the file manager application.
pub struct App {
    current_dir: PathBuf,
    entries: Vec<String>,
    marked: BTreeSet<usize>,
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
    move_state: Option<MoveState>,
}

/// Navigation and confirmation state for the file move modal.
pub struct MoveState {
    sources: Vec<PathBuf>,
    source_index: usize,
    batch: bool,
    destination_dir: PathBuf,
    destinations: Vec<PathBuf>,
    selected_destination: usize,
    confirmation: Option<MoveConfirmation>,
    manual_input: bool,
    manual_path: String,
    dragging: bool,
    drag_target: Option<usize>,
    moved: Vec<MovedEntry>,
    failed: Vec<String>,
}

#[derive(Clone, Debug)]
enum MoveConfirmation {
    Directory(PathBuf),
    Collision,
}

/// A completed move recorded for the current move-mode session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovedEntry {
    /// Path where the entry was located before this move.
    pub original: PathBuf,
    /// Path where the entry was located after this move.
    pub current: PathBuf,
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
            marked: Default::default(),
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
            move_state: None,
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
        self.clear_marks();
        self.selected = 0;
        self.status = None;
        Ok(())
    }

    /// Returns the entries currently displayed in the file list.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Marks or unmarks the entry under the cursor.
    pub fn toggle_mark(&mut self) {
        if self.selected < self.entries.len() && !self.marked.remove(&self.selected) {
            self.marked.insert(self.selected);
        }
    }

    /// Returns the number of marked entries.
    pub fn marked_count(&self) -> usize {
        self.marked.len()
    }

    /// Returns whether the entry at `index` is marked.
    pub fn is_marked(&self, index: usize) -> bool {
        self.marked.contains(&index)
    }

    /// Clears all marked entries.
    pub fn clear_marks(&mut self) {
        self.marked.clear();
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

    /// Returns whether the move modal is active.
    pub fn move_mode_active(&self) -> bool {
        self.move_state.is_some()
    }

    /// Returns the active move state for rendering and hit testing.
    pub fn move_state(&self) -> Option<&MoveState> {
        self.move_state.as_ref()
    }

    /// Opens the move modal for the selected entry and loads destination folders.
    pub fn begin_move(&mut self) {
        if self.move_mode_active() {
            return;
        }
        let batch = !self.marked.is_empty();
        let sources: Vec<PathBuf> = if self.marked.is_empty() {
            self.selected_path().into_iter().collect()
        } else {
            self.marked
                .iter()
                .filter_map(|index| self.entries.get(*index))
                .map(|name| self.current_dir.join(name))
                .collect()
        };
        if sources.is_empty() {
            self.set_status("No hay elemento seleccionado".into());
            return;
        }
        match Self::read_move_destinations(&self.current_dir) {
            Ok(destinations) => {
                self.context_menu = None;
                self.move_state = Some(MoveState {
                    sources,
                    source_index: 0,
                    batch,
                    destination_dir: self.current_dir.clone(),
                    destinations,
                    selected_destination: 0,
                    confirmation: None,
                    manual_input: false,
                    manual_path: String::new(),
                    dragging: false,
                    drag_target: None,
                    moved: Vec::new(),
                    failed: Vec::new(),
                });
            }
            Err(error) => self.set_status(friendly_io_error(&error, "listar destinos")),
        }
    }

    /// Closes move mode and discards its pending input or drag gesture.
    pub fn cancel_move(&mut self) {
        self.move_state = None;
    }

    /// Returns the current source path for the active move operation.
    pub fn move_source(&self) -> Option<&Path> {
        self.move_state
            .as_ref()
            .and_then(|state| state.sources.get(state.source_index).map(PathBuf::as_path))
    }

    /// Returns the directory currently browsed by the move modal.
    pub fn move_destination_dir(&self) -> Option<&Path> {
        self.move_state
            .as_ref()
            .map(|state| state.destination_dir.as_path())
    }

    /// Returns destination folder paths displayed by the move modal.
    pub fn move_destinations(&self) -> &[PathBuf] {
        self.move_state
            .as_ref()
            .map_or(&[], |state| state.destinations.as_slice())
    }

    /// Returns the selected destination index in the move modal.
    pub fn move_selected_destination(&self) -> usize {
        self.move_state
            .as_ref()
            .map_or(0, |state| state.selected_destination)
    }

    /// Returns whether the move confirmation prompt is active.
    pub fn move_confirmation_pending(&self) -> bool {
        self.move_state
            .as_ref()
            .is_some_and(|state| state.confirmation.is_some())
    }

    /// Returns whether the active confirmation protects a directory move.
    pub fn move_confirmation_is_directory(&self) -> bool {
        self.move_state
            .as_ref()
            .is_some_and(|state| matches!(state.confirmation, Some(MoveConfirmation::Directory(_))))
    }

    /// Returns moves completed during this move-mode session.
    pub fn moved_entries(&self) -> &[MovedEntry] {
        self.move_state
            .as_ref()
            .map_or(&[], |state| state.moved.as_slice())
    }

    /// Returns whether the manual destination path input is active.
    pub fn move_manual_input(&self) -> bool {
        self.move_state
            .as_ref()
            .is_some_and(|state| state.manual_input)
    }

    /// Returns the manual destination path input buffer.
    pub fn move_manual_path(&self) -> &str {
        self.move_state
            .as_ref()
            .map_or("", |state| state.manual_path.as_str())
    }

    /// Returns the destination index currently under the move drag cursor.
    pub fn move_drag_target(&self) -> Option<usize> {
        self.move_state.as_ref().and_then(|state| state.drag_target)
    }

    /// Moves the destination selection within the displayed folder list.
    pub fn move_destination_selection(&mut self, down: bool) {
        if let Some(state) = self.move_state.as_mut() {
            if state.destinations.is_empty() {
                state.selected_destination = 0;
            } else if down {
                state.selected_destination =
                    (state.selected_destination + 1).min(state.destinations.len() - 1);
            } else {
                state.selected_destination = state.selected_destination.saturating_sub(1);
            }
        }
    }

    /// Selects a destination row when it exists.
    pub fn move_destination_selection_to(&mut self, index: usize) {
        if let Some(state) = self
            .move_state
            .as_mut()
            .filter(|state| index < state.destinations.len())
        {
            state.selected_destination = index;
        }
    }

    /// Enters the selected destination folder for further browsing.
    pub fn enter_move_destination(&mut self) {
        let Some(state) = self.move_state.as_mut() else {
            return;
        };
        let Some(path) = state.destinations.get(state.selected_destination).cloned() else {
            return;
        };
        match Self::read_move_destinations(&path) {
            Ok(destinations) => {
                state.destination_dir = path;
                state.destinations = destinations;
                state.selected_destination = 0;
            }
            Err(error) => self.set_status(friendly_io_error(&error, "abrir el destino")),
        }
    }

    /// Moves the destination browser to its parent directory.
    pub fn move_destination_parent(&mut self) {
        let Some(state) = self.move_state.as_mut() else {
            return;
        };
        let Some(parent) = state.destination_dir.parent().map(Path::to_path_buf) else {
            return;
        };
        match Self::read_move_destinations(&parent) {
            Ok(destinations) => {
                state.destination_dir = parent;
                state.destinations = destinations;
                state.selected_destination = 0;
            }
            Err(error) => self.set_status(friendly_io_error(&error, "abrir el destino")),
        }
    }

    /// Selects a destination folder and attempts the guarded move.
    pub fn confirm_move_destination(&mut self, index: usize) {
        let destination = self
            .move_state
            .as_ref()
            .and_then(|state| state.destinations.get(index))
            .cloned();
        if let Some(destination) = destination {
            self.perform_move(&destination, false);
        }
    }

    /// Opens the manual destination path input.
    pub fn begin_move_path_input(&mut self) {
        if let Some(state) = self.move_state.as_mut() {
            state.manual_input = true;
            state.manual_path.clear();
        }
    }

    /// Adds a character to the manual destination path input.
    pub fn edit_move_path(&mut self, character: char) {
        if let Some(state) = self.move_state.as_mut().filter(|state| state.manual_input) {
            state.manual_path.push(character);
        }
    }

    /// Removes the last character from the manual destination path input.
    pub fn backspace_move_path(&mut self) {
        if let Some(state) = self.move_state.as_mut().filter(|state| state.manual_input) {
            state.manual_path.pop();
        }
    }

    /// Cancels manual destination input while keeping the move modal open.
    pub fn cancel_move_path_input(&mut self) {
        if let Some(state) = self.move_state.as_mut() {
            state.manual_input = false;
            state.manual_path.clear();
        }
    }

    /// Validates and attempts the move to the manually entered destination.
    pub fn submit_move_path(&mut self) {
        let Some(state) = self.move_state.as_mut() else {
            return;
        };
        let path = PathBuf::from(state.manual_path.trim());
        state.manual_input = false;
        state.manual_path.clear();
        if !path.is_dir() {
            self.set_status("La ruta de destino no es un directorio válido".into());
            return;
        }
        self.perform_move(&path, false);
    }

    /// Starts the move modal's independent drag gesture.
    pub fn start_move_drag(&mut self) {
        if let Some(state) = self.move_state.as_mut() {
            state.dragging = true;
            state.drag_target = None;
        }
    }

    /// Updates the destination highlighted by the move modal's drag gesture.
    pub fn update_move_drag(&mut self, target: Option<usize>) {
        if let Some(state) = self.move_state.as_mut().filter(|state| state.dragging) {
            state.drag_target = target.filter(|index| *index < state.destinations.len());
        }
    }

    /// Completes the move modal's drag gesture over a destination folder.
    pub fn finish_move_drag(&mut self, target: Option<usize>) {
        let destination = self.move_state.as_mut().and_then(|state| {
            let index = target.or(state.drag_target);
            state.dragging = false;
            state.drag_target = None;
            index
                .and_then(|index| state.destinations.get(index))
                .cloned()
        });
        if let Some(destination) = destination {
            self.perform_move(&destination, false);
        }
    }

    /// Cancels the active move drag while keeping move mode open.
    pub fn cancel_move_drag(&mut self) {
        if let Some(state) = self.move_state.as_mut() {
            state.dragging = false;
            state.drag_target = None;
        }
    }

    /// Answers a pending name collision; overwrite remains unavailable in the move service.
    pub fn answer_move_confirmation(&mut self, yes: bool) {
        let confirmation = self
            .move_state
            .as_mut()
            .and_then(|state| state.confirmation.take());
        let Some(confirmation) = confirmation else {
            return;
        };
        match (confirmation, yes) {
            (MoveConfirmation::Directory(destination), true) => {
                self.perform_move(&destination, true)
            }
            (MoveConfirmation::Collision, true) => {
                self.record_move_failure(
                    "No se puede sobrescribir: el servicio de movimiento no permite reemplazos"
                        .into(),
                );
                self.set_status(
                    "No se puede sobrescribir: el servicio de movimiento no permite reemplazos"
                        .into(),
                );
                self.advance_batch();
            }
            (_, false) => {
                self.record_move_failure("cancelado por el usuario".into());
                self.advance_batch();
            }
        }
    }

    fn read_move_destinations(path: &Path) -> io::Result<Vec<PathBuf>> {
        let mut destinations = vec![path.to_path_buf()];
        let mut children = fs::read_dir(path)?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                // Hidden folders stay out of this modal regardless of the main list toggle.
                if entry.file_name().to_string_lossy().starts_with('.') {
                    return None;
                }
                entry
                    .file_type()
                    .ok()
                    .filter(|kind| kind.is_dir())
                    .map(|_| entry.path())
            })
            .collect::<Vec<_>>();
        children.sort_unstable();
        destinations.extend(children);
        Ok(destinations)
    }

    fn perform_move(&mut self, destination: &Path, directory_confirmed: bool) {
        if let Some(state) = self.move_state.as_mut() {
            state.destination_dir = destination.to_path_buf();
        }
        let Some(source) = self
            .move_state
            .as_ref()
            .and_then(|state| state.sources.get(state.source_index).cloned())
        else {
            self.set_status("No hay otro elemento para mover".into());
            return;
        };
        if !directory_confirmed {
            match fs::symlink_metadata(&source) {
                Ok(metadata) if metadata.is_dir() => {
                    if let Some(state) = self.move_state.as_mut() {
                        state.confirmation =
                            Some(MoveConfirmation::Directory(destination.to_path_buf()));
                    }
                    return;
                }
                Ok(_) => {}
                Err(error) => {
                    self.set_status(friendly_io_error(&error, "inspeccionar el origen"));
                    return;
                }
            }
        }
        match move_path(&source, destination) {
            Ok(MoveOutcome::NeedsConfirmation) => {
                if let Some(state) = self.move_state.as_mut() {
                    state.confirmation = Some(MoveConfirmation::Collision);
                }
            }
            Ok(MoveOutcome::AlreadyThere) => {
                self.record_move_failure("ya estaba en el destino".into());
                self.advance_batch();
            }
            Ok(MoveOutcome::Moved | MoveOutcome::MovedCrossDevice) => {
                let name = source.file_name().map(PathBuf::from);
                let destination_entries = Self::read_move_destinations(destination);
                if let Some(state) = self.move_state.as_mut() {
                    if let Some(name) = name {
                        state.moved.push(MovedEntry {
                            original: source.clone(),
                            current: destination.join(name),
                        });
                    }
                    state.confirmation = None;
                    if let Ok(destinations) = destination_entries {
                        state.destination_dir = destination.to_path_buf();
                        state.destinations = destinations;
                        state.selected_destination = 0;
                    }
                }
                match Self::read_entries(&self.current_dir, self.show_hidden) {
                    Ok(entries) => {
                        self.entries = entries;
                        self.selected = self.selected.min(self.entries.len().saturating_sub(1));
                        self.set_status("Archivo movido correctamente".into());
                        self.advance_batch();
                    }
                    Err(error) => self.set_status(friendly_io_error(&error, "actualizar la lista")),
                }
            }
            Err(error) => {
                let message = match error {
                    MoveError::MoveIntoSelf => {
                        "No se puede mover una carpeta dentro de sí misma".into()
                    }
                    MoveError::SimilarFolderExists(path) => {
                        format!("El destino requiere confirmación: {}", path.display())
                    }
                    other => other.to_string(),
                };
                self.record_move_failure(message);
                self.advance_batch();
            }
        }
    }

    fn record_move_failure(&mut self, reason: String) {
        if let Some(state) = self.move_state.as_mut() {
            state.failed.push(reason);
        }
    }

    fn advance_batch(&mut self) {
        let next = if let Some(state) = self.move_state.as_mut() {
            state.source_index += 1;
            state.sources.get(state.source_index).is_some()
        } else {
            false
        };
        if next {
            let destination = self
                .move_state
                .as_ref()
                .map(|state| state.destination_dir.clone());
            if let Some(destination) = destination {
                self.perform_move(&destination, false);
            } else {
                self.set_status("No se pudo leer el destino del movimiento".into());
            }
        } else if self.move_state.as_ref().is_some_and(|state| !state.batch) {
            if let Some(source) = self.selected_path() {
                if let Some(state) = self.move_state.as_mut() {
                    state.sources = vec![source];
                    state.source_index = 0;
                }
            }
        } else if let Some(state) = self.move_state.as_ref() {
            let moved = state.moved.len();
            let failed = state.failed.len();
            let reasons = state.failed.join("; ");
            let summary = if failed == 0 {
                format!("Movidos: {moved}, fallidos: 0")
            } else {
                format!("Movidos: {moved}, fallidos: {failed} ({reasons})")
            };
            self.clear_marks();
            self.set_status(summary);
        }
    }

    /// Returns whether a move drag gesture is active.
    pub fn move_dragging(&self) -> bool {
        self.move_state.as_ref().is_some_and(|state| state.dragging)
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
        self.clear_marks();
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
mod tests;
