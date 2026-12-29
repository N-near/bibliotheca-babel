//! Voice command recognition through the project's Python environment.

#![cfg(feature = "voice")]

use std::{
    env, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const VOICE_SCRIPT_FILE: &str = "voice.py";
const VOICE_COMMAND_FILE: &str = "comando_voz.txt";

/// Runs the recognizer with the Python interpreter from the project environment.
///
/// Returns the recognized text, or an I/O error without exposing internal details.
pub fn listen_command() -> io::Result<Option<String>> {
    let executable = env::current_exe()?;
    let manifest_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let project_root = executable
        .ancestors()
        .find(|directory| directory.join(VOICE_SCRIPT_FILE).is_file())
        .map(Path::to_path_buf)
        .or_else(|| {
            manifest_root
                .join(VOICE_SCRIPT_FILE)
                .is_file()
                .then_some(manifest_root)
        })
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "No se encontró el script de voz")
        })?;

    let script = project_root.join(VOICE_SCRIPT_FILE);
    let python = project_root.join("venv/bin/python3");
    let output = Command::new(&python)
        .arg(&script)
        .current_dir(&project_root)
        .stderr(Stdio::piped())
        .output()?;

    if !output.status.success() {
        return Err(io::Error::other("Falló el reconocimiento de voz"));
    }

    let output_file = project_root.join(VOICE_COMMAND_FILE);
    let command_text = std::fs::read_to_string(&output_file)?;
    let command_text = command_text.trim().to_string();
    Ok((!command_text.is_empty()).then_some(command_text))
}
