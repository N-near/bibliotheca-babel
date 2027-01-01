# Bibliotheca Babel

Bibliotheca Babel es un gestor de archivos con interfaz de terminal (TUI), escrito en Rust y diseñado para manejarse con el teclado. Usa [ratatui](https://github.com/ratatui/ratatui) para dibujar la interfaz y [crossterm](https://github.com/crossterm-rs/crossterm) para gestionar la entrada y los eventos del ratón.

> Lee la versión en inglés en [README.md](README.md).

## Características

- Recorre el directorio actual con **Arriba** y **Abajo**. Presiona **Enter** para abrir una carpeta y **Backspace** para subir a su directorio padre.
- Alterna los elementos ocultos con **h**. Un clic izquierdo selecciona un archivo; un doble clic izquierdo abre una carpeta.
- Presiona **Space** para marcar o desmarcar una fila (se indica con `*`). Presiona **t** para mover todas las entradas marcadas; si no hay marcas, mueve la entrada seleccionada. Las confirmaciones de carpetas y colisiones se solicitan por entrada.
- Muestra vistas previas de archivos de texto e imágenes PNG/JPEG en el panel inferior izquierdo. La pantalla se divide en columnas izquierda y derecha aproximadamente iguales; la izquierda se divide entre la lista y su vista previa, y la derecha contiene Waifu y Widgets.
- El panel Waifu ocupa aproximadamente el 58% de la altura del panel derecho; Widgets conserva al menos seis filas cuando la terminal tiene espacio suficiente. Actualmente, Widgets muestra la fecha y la hora.
- Configura la imagen de Waifu con **c**, introduce una ruta y presiona Enter. Se aceptan `.png`, `.jpg` y `.jpeg` (sin distinguir mayúsculas). La ruta se guarda en `~/.config/babel/config.toml`; deja la entrada vacía para quitarla.
- Arrastra una imagen compatible desde una fila de la lista y suéltala sobre Waifu para cambiar y guardar el logo. Al pasar sobre Waifu aparece una indicación. Un formato no compatible o una imagen ilegible deja intacto el logo actual; soltar en otra zona cancela la operación.
- El escalado de imágenes conserva la proporción. Si la terminal no tiene un protocolo gráfico compatible, el panel Waifu muestra un texto explicativo. El renderizador admite los protocolos Kitty, iTerm2 y Sixel.
- Haz clic derecho sobre una fila de la lista para abrir el menú contextual. Usa **Arriba**/**Abajo** y **Enter**, o sus atajos: **Enter** abrir, **y** copiar, **x** cortar, **p** pegar, **r** renombrar, **d** eliminar y **n** crear carpeta. Las acciones no disponibles aparecen atenuadas. Presiona **Esc** o haz clic fuera para cerrar el menú.
- Presiona **q** para salir y restaurar la terminal. La feature Cargo opcional `voice` habilita la ruta de comandos por voz con **v**; requiere preparar `voice.py` y `venv/bin/python3` del proyecto.

Las funciones de ratón requieren una terminal que reporte sus eventos. El arrastre es interno a la TUI: crossterm no ofrece un evento portable para soltar archivos del sistema operativo sobre la terminal.

## Atajos de teclado

| Tecla | Acción |
| --- | --- |
| **Arriba** / **Abajo** | Mover la selección |
| **Enter** | Abrir la carpeta seleccionada |
| **Backspace** | Subir al directorio padre |
| **Space** | Marcar o desmarcar la entrada actual |
| **t** | Mover las entradas marcadas o, si no hay, la actual |
| **h** | Alternar elementos ocultos |
| **n** | Crear una carpeta |
| **r** / **m** | Renombrar el elemento seleccionado |
| **y** / **x** / **p** | Copiar / cortar / pegar |
| **d** | Solicitar eliminación; confirmar con **s** o cancelar con **n**/**Esc** |
| **c** | Elegir o quitar la imagen de Waifu |
| **v** | Invocar la ruta opcional de comandos por voz |
| **q** | Salir |

## Instalación y uso

Instala [Rust y Cargo](https://www.rust-lang.org/tools/install), luego clona y compila el proyecto:

```sh
git clone https://github.com/N-near/bibliotheca-babel.git
cd Bibliotheca-Babel
cargo build --release
```

También puedes instalar el binario con `cargo install --path .` desde la carpeta del proyecto.

Ejecuta la aplicación desde el directorio que quieras recorrer:

```sh
./target/release/bibliotheca-babel
```

También puedes crear un alias de shell:

```sh
alias bb='./target/release/bibliotheca-babel'
bb
```

Para conservarlo entre sesiones, añade el alias a la configuración de tu shell, por ejemplo `~/.bashrc` o `~/.zshrc`. La feature de voz es opcional y está desactivada por defecto; compílala con `cargo build --release --features voice` después de preparar el entorno Python para voz.

## Cómo probar

1. Compila e inicia la aplicación con `cargo run` (o compila con `cargo build --release` y ejecuta `./target/release/bibliotheca-babel`).
2. Cambia el tamaño de la terminal y comprueba que Waifu crezca proporcionalmente y que Widgets siga visible con la fecha y la hora.
3. Presiona **c** e introduce las rutas de una imagen `.png` y otra `.jpg`/`.jpeg`. Usa rutas absolutas para que el logo pueda encontrarse al iniciar desde otro directorio. Comprueba que aparezca la imagen elegida y que la ruta se guarde en `~/.config/babel/config.toml`.
4. Arrastra una fila `.png` o `.jpg`/`.jpeg` de la lista hasta Waifu. Comprueba la indicación al pasar, el cambio de imagen y la ruta persistida.
5. Prueba arrastrar un `.txt` sobre Waifu y luego soltar una imagen fuera del panel. El archivo no compatible debe dejar el logo intacto y mostrar un error; soltar fuera debe cancelar sin cambiarlo.
6. Haz clic derecho sobre una fila para probar el menú contextual, su navegación por teclado y su cierre al hacer clic fuera.
7. Ejecuta las mismas comprobaciones que CI:

   ```sh
   cargo fmt -- --check
   cargo clippy -- -D warnings
   cargo test
   ```

## Calidad y CI/CD

El proyecto incluye tests unitarios para el estado de la aplicación, navegación, extensiones de imágenes, estado de arrastre, layout y detección de clics. GitHub Actions se ejecuta en cada push y pull request: comprueba el formato con `cargo fmt -- --check`, analiza el código con `cargo clippy -- -D warnings` y ejecuta `cargo test`.

## Filosofía

El nombre se inspira en *La Biblioteca de Babel*, de Jorge Luis Borges: una biblioteca imaginaria que contiene un universo interminable de libros. Bibliotheca Babel traslada esa idea de exploración a un gestor de archivos, donde cada directorio conduce a otra parte de una colección que parece no tener fin.
