use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Estado del gestor de archivos.
pub struct App {
    current_dir: PathBuf,
    entries: Vec<String>,
    selected: usize,
}

impl App {
    pub fn new(current_dir: PathBuf) -> io::Result<Self> {
        let entries = Self::read_entries(&current_dir)?;
        Ok(Self {
            current_dir,
            entries,
            selected: 0,
        })
    }

    fn read_entries(path: &Path) -> io::Result<Vec<String>> {
        let mut entries: Vec<String> = fs::read_dir(path)?
            .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
            .collect::<io::Result<_>>()?;
        entries.sort_unstable();
        Ok(entries)
    }

    fn change_dir(&mut self, path: PathBuf) -> io::Result<()> {
        // Si falla la lectura, el estado actual queda intacto.
        let entries = Self::read_entries(&path)?;
        self.current_dir = path;
        self.entries = entries;
        self.selected = 0;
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
        if path.is_dir() {
            self.change_dir(path)?;
        }
        Ok(())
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
    use std::path::PathBuf;

    #[test]
    fn test_navegacion_limites() {
        let mut app = App {
            current_dir: PathBuf::from("/directorio-de-prueba"),
            entries: vec!["uno.txt".into(), "dos.txt".into(), "tres.txt".into()],
            selected: 0,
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
        };

        app.go_parent().expect("subir desde la raíz debe funcionar");

        assert_eq!(app.current_dir, root);
    }
}
