use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Convierte errores de E/S en mensajes aptos para la interfaz, sin rutas ni
/// detalles del sistema operativo.
pub fn friendly_io_error(error: &io::Error, action: &str) -> String {
    match error.kind() {
        io::ErrorKind::PermissionDenied => "Error: Permiso denegado".into(),
        io::ErrorKind::NotFound => "Error: No se encontró el archivo o directorio".into(),
        io::ErrorKind::AlreadyExists => "Error: Ya existe un elemento con ese nombre".into(),
        _ => format!("Error: No se pudo {action}"),
    }
}

pub fn supported_image_path(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("png" | "jpg" | "jpeg")
    )
}

/// Estado del gestor de archivos.
pub struct App {
    current_dir: PathBuf,
    entries: Vec<String>,
    selected: usize,
    mostrar_ocultos: bool,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    Open,
    Copy,
    Cut,
    Paste,
    Rename,
    Delete,
    NewDirectory,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextMenu {
    pub anchor: (u16, u16),
    pub selected_item: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputMode {
    CreateDirectory,
    Rename,
}

impl App {
    pub fn new(current_dir: PathBuf, logo_path: Option<String>) -> io::Result<Self> {
        let entries = Self::read_entries(&current_dir, false)?;
        Ok(Self {
            current_dir,
            entries,
            selected: 0,
            mostrar_ocultos: false,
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

    fn read_entries(path: &Path, mostrar_ocultos: bool) -> io::Result<Vec<String>> {
        let mut entries: Vec<String> = fs::read_dir(path)?
            .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
            .filter(|entry| {
                mostrar_ocultos || entry.as_ref().map_or(true, |name| !name.starts_with('.'))
            })
            .collect::<io::Result<_>>()?;
        entries.sort_unstable();
        Ok(entries)
    }

    fn change_dir(&mut self, path: PathBuf) -> io::Result<()> {
        // Si falla la lectura, el estado actual queda intacto.
        let entries = Self::read_entries(&path, self.mostrar_ocultos)?;
        self.current_dir = path;
        self.entries = entries;
        self.selected = 0;
        self.status = None;
        Ok(())
    }

    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    pub fn current_dir(&self) -> &Path {
        &self.current_dir
    }

    pub fn selected(&self) -> usize {
        self.selected
    }
    pub fn context_menu(&self) -> Option<ContextMenu> {
        self.context_menu
    }
    pub fn open_context_menu(&mut self, anchor: (u16, u16)) {
        self.context_menu = Some(ContextMenu {
            anchor,
            selected_item: 0,
        });
    }
    pub fn close_context_menu(&mut self) {
        self.context_menu = None;
    }
    pub fn move_context_menu(&mut self, down: bool) {
        if let Some(menu) = self.context_menu.as_mut() {
            menu.selected_item = if down {
                (menu.selected_item + 1).min(9)
            } else {
                menu.selected_item.saturating_sub(1)
            };
        }
    }
    pub fn set_list_offset(&mut self, offset: usize) {
        self.list_offset = offset;
    }
    pub fn list_offset(&self) -> usize {
        self.list_offset
    }
    pub fn can_paste(&self) -> bool {
        self.clipboard.is_some()
    }
    pub fn start_drag(&mut self, index: usize) {
        self.dragging_file = self
            .entries
            .get(index)
            .map(|name| self.current_dir.join(name));
        self.drag_over_waifu = false;
    }
    pub fn dragging_file(&self) -> Option<&Path> {
        self.dragging_file.as_deref()
    }
    pub fn set_drag_over_waifu(&mut self, over: bool) {
        self.drag_over_waifu = over && self.dragging_file.is_some();
    }
    pub fn drag_over_waifu(&self) -> bool {
        self.drag_over_waifu
    }
    pub fn complete_drag(&mut self, over_waifu: bool) -> Option<PathBuf> {
        let path = self.dragging_file.take();
        self.drag_over_waifu = false;
        over_waifu.then_some(path).flatten()
    }
    pub fn cancel_drag(&mut self) {
        self.dragging_file = None;
        self.drag_over_waifu = false;
    }

    pub fn mostrar_ocultos(&self) -> bool {
        self.mostrar_ocultos
    }

    pub fn logo_path(&self) -> Option<&str> {
        self.logo_path.as_deref()
    }

    pub fn set_logo_path(&mut self, logo_path: Option<String>) {
        self.logo_path = logo_path;
    }

    pub fn status_message(&self) -> Option<&str> {
        self.status
            .as_ref()
            .filter(|(_, expires_at)| Instant::now() < *expires_at)
            .map(|(message, _)| message.as_str())
    }

    pub fn preview_focused(&self) -> bool {
        self.preview_focused
    }

    #[cfg(feature = "voice")]
    pub fn toggle_preview_focus(&mut self) {
        self.preview_focused = !self.preview_focused;
    }

    pub fn input_mode(&self) -> Option<InputMode> {
        self.input_mode
    }
    pub fn input(&self) -> &str {
        &self.input
    }
    pub fn delete_confirmation(&self) -> bool {
        self.delete_confirmation
    }
    pub fn request_delete(&mut self) {
        self.delete_confirmation = self.entries.get(self.selected).is_some();
    }
    pub fn answer_delete(&mut self, yes: bool) {
        if self.delete_confirmation && yes {
            self.delete_selected();
        } else if self.delete_confirmation {
            self.set_status("Borrado cancelado".into());
        }
        self.delete_confirmation = false;
    }

    pub fn begin_input(&mut self, mode: InputMode) {
        self.input_mode = Some(mode);
        self.input.clear();
    }

    pub fn edit_input(&mut self, key: char) {
        self.input.push(key);
    }

    pub fn backspace_input(&mut self) {
        self.input.pop();
    }

    pub fn cancel_input(&mut self) {
        self.input_mode = None;
        self.input.clear();
    }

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

    fn selected_path(&self) -> Option<PathBuf> {
        self.entries
            .get(self.selected)
            .map(|name| self.current_dir.join(name))
    }

    fn set_status(&mut self, message: String) {
        self.status = Some((message, Instant::now() + Duration::from_secs(5)));
    }

    pub fn show_status(&mut self, message: String) {
        self.set_status(message);
    }

    /// Procesa un comando reconocido. Devuelve `true` cuando debe cerrarse la app.
    #[cfg(feature = "voice")]
    pub fn procesar_comando_voz(&mut self, comando: &str) -> bool {
        let comando = comando.to_lowercase();
        if comando.contains("vista") || comando.contains("preview") {
            self.toggle_preview_focus();
            return false;
        }
        if comando.contains("salir") {
            return true;
        }
        let result = if comando.contains("atrás") || comando.contains("atras") {
            self.go_parent()
        } else if comando.contains("entrar") {
            self.enter_selected()
        } else {
            return false;
        };
        if let Err(error) = result {
            self.set_status(friendly_io_error(&error, "navegar al directorio"));
        }
        false
    }

    fn finish_file_operation(&mut self, result: io::Result<()>) {
        match result {
            Ok(()) => match Self::read_entries(&self.current_dir, self.mostrar_ocultos) {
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

    pub fn is_dir(&self, name: &str) -> bool {
        fs::metadata(self.current_dir.join(name)).is_ok_and(|metadata| metadata.is_dir())
    }

    pub fn toggle_hidden(&mut self) -> io::Result<()> {
        let mostrar_ocultos = !self.mostrar_ocultos;
        let entries = Self::read_entries(&self.current_dir, mostrar_ocultos)?;
        self.mostrar_ocultos = mostrar_ocultos;
        self.entries = entries;
        self.selected = 0;
        Ok(())
    }

    pub fn move_selection(&mut self, down: bool) {
        if self.entries.is_empty() {
            self.selected = 0;
        } else if down {
            self.selected = (self.selected + 1).min(self.entries.len() - 1);
        } else {
            self.selected = self.selected.saturating_sub(1);
        }
    }

    pub fn enter_selected(&mut self) -> io::Result<()> {
        // Clonar el nombre evita mantener prestado `entries` al mutar `self`.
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

    pub fn select_entry(&mut self, index: usize) {
        if index < self.entries.len() {
            self.selected = index;
        }
    }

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
    fn test_navegacion_limites() {
        let mut app = App {
            current_dir: PathBuf::from("/directorio-de-prueba"),
            entries: vec!["uno.txt".into(), "dos.txt".into(), "tres.txt".into()],
            selected: 0,
            mostrar_ocultos: false,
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
    fn test_cambio_directorio() {
        let root = PathBuf::from(std::path::MAIN_SEPARATOR.to_string());
        let mut app = App {
            current_dir: root.clone(),
            entries: Vec::new(),
            selected: 0,
            mostrar_ocultos: false,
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

        app.go_parent().expect("subir desde la raíz debe funcionar");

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
            mostrar_ocultos: false,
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
