#![cfg(feature = "voice")]

use std::{
    env, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Ejecuta el reconocedor con el Python del entorno virtual del proyecto.
/// Devuelve el texto reconocido o un error de E/S sin detalles internos.
pub fn escuchar_comando() -> io::Result<Option<String>> {
    let executable = env::current_exe()?;
    let manifest_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let project_root = executable
        .ancestors()
        .find(|directory| directory.join("escuchar.py").is_file())
        .map(Path::to_path_buf)
        .or_else(|| {
            manifest_root
                .join("escuchar.py")
                .is_file()
                .then_some(manifest_root)
        })
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "No se encontró el script de voz")
        })?;

    let script = project_root.join("escuchar.py");
    let python = project_root.join("venv/bin/python3");
    let output = Command::new(&python)
        .arg(&script)
        .current_dir(&project_root)
        .stderr(Stdio::piped())
        .output()?;

    if !output.status.success() {
        return Err(io::Error::other("Falló el reconocimiento de voz"));
    }

    let output_file = project_root.join("comando_voz.txt");
    let comando = std::fs::read_to_string(&output_file)?;
    let comando = comando.trim().to_string();
    Ok((!comando.is_empty()).then_some(comando))
}
