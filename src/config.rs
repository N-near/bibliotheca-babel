//! Configuration loading and persistence for the application.

use std::{env, fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Deserialize, Serialize)]
/// Application settings that can be persisted to a TOML file.
pub struct Config {
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Optional path to the application's logo image.
    pub logo_path: Option<String>,
}

impl Config {
    /// Loads configuration from the user's configuration directory.
    ///
    /// Returns the default configuration when the file does not exist, or an
    /// I/O error when the file cannot be read or contains invalid TOML.
    pub fn load() -> io::Result<Self> {
        let path = Self::config_path()?;
        let contents = match fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(error),
        };

        toml::from_str(&contents).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    /// Saves this configuration to the user's configuration directory.
    ///
    /// Returns an I/O error if the configuration path cannot be resolved or
    /// the file cannot be written.
    pub fn save(&self) -> io::Result<()> {
        let path = Self::config_path()?;
        self.save_to(&path)
    }

    /// Saves this configuration to the specified path.
    ///
    /// Returns an I/O error if the parent directory cannot be created or the
    /// configuration cannot be serialized or written.
    pub fn save_to(&self, path: &std::path::Path) -> io::Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid config path"))?;
        fs::create_dir_all(parent)?;

        let contents = toml::to_string_pretty(self)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        fs::write(path, contents)
    }

    fn config_path() -> io::Result<PathBuf> {
        #[cfg(windows)]
        let home = env::var_os("USERPROFILE");
        #[cfg(not(windows))]
        let home = env::var_os("HOME");

        home.map(PathBuf::from)
            .map(|home| home.join(".config").join("babel").join("config.toml"))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "home directory is not set"))
    }
}

#[cfg(test)]
mod tests {
    use super::Config;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn logo_path_is_persisted_as_toml_to_selected_path() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let directory =
            std::env::temp_dir().join(format!("babel-config-test-{}-{unique}", std::process::id()));
        let path = directory.join("config.toml");
        let config = Config {
            logo_path: Some("/tmp/logo.jpg".into()),
        };
        config.save_to(&path).expect("temporary config should save");
        let contents = fs::read_to_string(&path).expect("saved config should be readable");
        let restored: Config = toml::from_str(&contents).expect("saved TOML should deserialize");
        assert_eq!(restored.logo_path.as_deref(), Some("/tmp/logo.jpg"));
        fs::remove_dir_all(directory).expect("temporary directory should be removable");
    }
}
