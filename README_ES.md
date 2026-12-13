# Bibliotheca Babel

Bibliotheca Babel es un gestor de archivos rápido, manejado con el teclado y con interfaz de usuario para terminal (TUI), escrito en Rust. Usa [ratatui](https://github.com/ratatui/ratatui) para dibujar la interfaz y [crossterm](https://github.com/crossterm-rs/crossterm) para gestionar la entrada y los eventos de la terminal.

> Lee la versión en inglés en [README.md](README.md).

## Características

- Recorre los elementos del directorio actual con las flechas **Arriba** y **Abajo**.
- Presiona **Enter** para entrar en una carpeta.
- Presiona **Backspace** para subir al directorio padre.
- Consulta visualmente qué elemento está seleccionado gracias al resaltado.
- Presiona **q** para salir y restaurar la terminal a su estado normal.

## Instalación y uso

Asegúrate de tener [Rust y Cargo](https://www.rust-lang.org/tools/install) instalados. Luego clona y compila el proyecto:

```sh
git clone <url-del-repositorio>
cd Bibliotheca-Babel
cargo build --release
```

Desde la carpeta del proyecto, crea un alias de shell y ejecuta el gestor:

```sh
alias bb='./target/release/bibliotheca-babel'
bb
```

La aplicación comienza en el directorio desde el que se ejecuta. Para conservar el alias entre sesiones, añádelo al archivo de configuración de tu shell, como `~/.bashrc` o `~/.zshrc`.

## Calidad y CI/CD

El proyecto incluye tests unitarios para el estado de la aplicación y la navegación. El workflow de GitHub Actions se ejecuta en cada push y pull request: comprueba el formato con `cargo fmt -- --check`, analiza el código con `cargo clippy -- -D warnings` y ejecuta los tests con `cargo test`.

## Filosofía

El nombre se inspira en *La Biblioteca de Babel*, de Jorge Luis Borges: una biblioteca imaginaria que contiene un universo interminable de libros. Bibliotheca Babel traslada esa idea de exploración a un gestor de archivos, donde cada directorio conduce a otra parte de una colección que parece no tener fin.
