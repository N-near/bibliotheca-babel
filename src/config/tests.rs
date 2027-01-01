use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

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
