# Bibliotheca Babel

Bibliotheca Babel es un gestor de archivos manejado con el teclado y con interfaz de usuario para terminal (TUI), escrito en Rust. Usa [ratatui](https://github.com/ratatui/ratatui) para dibujar la interfaz y [crossterm](https://github.com/crossterm-rs/crossterm) para gestionar la entrada y los eventos de la terminal.

> Lee la versión en inglés en [README.md](README.md).

## Características

- Recorre el directorio actual con las flechas **Arriba** y **Abajo**.
- Presiona **Enter** para entrar en una carpeta y **Backspace** para subir a su directorio padre.
- Presiona **h** para alternar la visualización de archivos ocultos.
- Consulta tipo, tamaño y permisos del elemento seleccionado en el panel lateral.
- Identifica los elementos con marcadores de texto como `[D]` para carpetas, `[F]` para archivos de texto, `[I]` para imágenes y `[X]` para otros archivos.
- Configura un logo PNG personalizado con **c** e introduce su ruta. La configuración se guarda en `~/.config/babel/config.toml`.
- Muestra una vista previa del logo configurado si el PNG existe y la terminal admite un protocolo gráfico. Si no, el panel explica cómo configurarlo.
- Presiona **q** para salir y restaurar la terminal a su estado normal.
- Hay un atajo de voz opcional al compilar con la feature Cargo `voice`. En esa versión, **p** invoca el stub actual «Escuchando...»; la integración real con Vosk queda para una fase futura.

## Novedades respecto a la versión anterior

La interfaz anterior mostraba la lista en un único panel y usaba emojis como iconos. El rediseño usa marcadores de texto y divide la pantalla en proporción 70/30: la lista queda a la izquierda y el panel derecho muestra metadatos y una vista previa opcional del logo PNG. Ahora el logo se puede configurar y la ruta se conserva entre ejecuciones.

## Instalación y uso

Instala [Rust y Cargo](https://www.rust-lang.org/tools/install), luego clona y compila el proyecto:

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

La feature de voz está desactivada por defecto. Para instalar cada variante con Cargo:

```sh
cargo install --path .
cargo install --path . --features voice
```

## Calidad y CI/CD

El proyecto incluye tests unitarios para el estado de la aplicación y la navegación. El workflow de GitHub Actions se ejecuta en cada push y pull request: comprueba el formato con `cargo fmt -- --check`, analiza el código con `cargo clippy -- -D warnings` y ejecuta los tests con `cargo test`.

## Filosofía

El nombre se inspira en *La Biblioteca de Babel*, de Jorge Luis Borges: una biblioteca imaginaria que contiene un universo interminable de libros. Bibliotheca Babel traslada esa idea de exploración a un gestor de archivos, donde cada directorio conduce a otra parte de una colección que parece no tener fin.
