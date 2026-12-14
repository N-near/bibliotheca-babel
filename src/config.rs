use std::{env, fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Deserialize, Serialize)]
pub struct Config {
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo_path: Option<String>,
}

impl Config {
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

    pub fn save(&self) -> io::Result<()> {
        let path = Self::config_path()?;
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
