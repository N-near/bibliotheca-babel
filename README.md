# Bibliotheca Babel

Bibliotheca Babel is a keyboard-driven file manager with a terminal user interface (TUI), written in Rust. It uses [ratatui](https://github.com/ratatui/ratatui) to render the interface and [crossterm](https://github.com/crossterm-rs/crossterm) to handle terminal input and mouse events.

> Read the Spanish version in [README_ES.md](README_ES.md).

## Features

- Browse the current directory with **Up** and **Down**. Press **Enter** to open a directory and **Backspace** to move to its parent.
- Toggle hidden entries with **h**. A single left click selects a file; a double left click opens a directory.
- Press **Space** to mark or unmark a row (shown with `*`). Press **t** to move all marked entries together; with no marks, it moves the selected entry. Directory confirmations and collision prompts are handled per entry.
- Preview supported text files and PNG/JPEG images in the lower-left panel. The screen is split into roughly equal left and right columns; the left column is split between the file list and its preview, while the right contains Waifu and Widgets.
- The Waifu panel uses about 58% of the right panel's height, while Widgets keeps at least six rows when the terminal is large enough. Widgets currently show the date and time.
- Set the Waifu image with **c**, enter a path, and press Enter. Supported formats are `.png`, `.jpg`, and `.jpeg` (case-insensitive). The path is saved in `~/.config/babel/config.toml`; leave the prompt empty to clear it.
- Drag a supported image from a file-list row onto the Waifu panel to change and persist the logo. Hovering over Waifu shows a drop hint. Unsupported formats or unreadable images leave the current logo unchanged; dropping elsewhere cancels the operation.
- Right-click a file-list row to open a contextual menu. Use **Up**/**Down** and **Enter**, or its shortcuts: **Enter** open, **y** copy, **x** cut, **p** paste, **r** rename, **d** delete, and **n** new directory. Disabled actions are dimmed. Press **Esc** or click outside to close the menu.
- Image previews preserve aspect ratio. When the terminal has no supported graphics protocol, the Waifu panel displays an explanatory placeholder. The renderer supports Kitty, iTerm2, and Sixel protocols.
- Press **q** to quit and restore the terminal. The optional Cargo feature `voice` enables the **v** voice command path; it requires the project's `voice.py` and `venv/bin/python3` setup.

The mouse features require a terminal that reports mouse events. Drag and drop is internal to the TUI: crossterm does not provide a portable event for dropping files from the host operating system onto the terminal.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| **Up** / **Down** | Move the selection |
| **Enter** | Open the selected directory |
| **Backspace** | Move to the parent directory |
| **Space** | Mark or unmark the current entry |
| **t** | Move marked entries, or the current entry when none are marked |
| **h** | Toggle hidden entries |
| **n** | Create a directory |
| **r** / **m** | Rename the selected entry |
| **y** / **x** / **p** | Copy / cut / paste |
| **d** | Request deletion, then confirm with **s** or cancel with **n**/**Esc** |
| **c** | Choose or clear the Waifu image |
| **v** | Invoke the optional voice command path |
| **q** | Quit |

## Installation and usage

Install [Rust and Cargo](https://www.rust-lang.org/tools/install), then clone and build the project:

```sh
git clone https://github.com/N-near/bibliotheca-babel.git
cd Bibliotheca-Babel
cargo build --release
```

Alternatively, install the binary with `cargo install --path .` from the project directory.

Run the application from the directory you want to browse:

```sh
./target/release/bibliotheca-babel
```

You can create a shell alias:

```sh
alias bb='./target/release/bibliotheca-babel'
bb
```

To keep the alias between terminal sessions, add it to your shell configuration file, such as `~/.bashrc` or `~/.zshrc`. The optional voice feature is disabled by default; build it with `cargo build --release --features voice` after preparing the Python voice environment.

## How to test

1. Build and launch the app with `cargo run` (or build with `cargo build --release` and run `./target/release/bibliotheca-babel`).
2. Resize the terminal and check that Waifu grows proportionally while Widgets remains visible with its date and time.
3. Press **c** and enter paths to a `.png` and a `.jpg`/`.jpeg` image. Use absolute paths to keep the logo resolvable when launching from another directory. Check that the chosen image appears and the path is saved in `~/.config/babel/config.toml`.
4. Drag a `.png` or `.jpg`/`.jpeg` row from the file list onto Waifu. Check the hover hint, updated image, and persisted path.
5. Try dragging a `.txt` file onto Waifu, then try dropping an image outside Waifu. The unsupported file should leave the logo unchanged and report an error; the outside drop should cancel without changing it.
6. Right-click a file-list row to check the contextual menu, its keyboard navigation, and clicking outside to close it.
7. Run the same checks used in CI:

   ```sh
   cargo fmt -- --check
   cargo clippy -- -D warnings
   cargo test
   ```

## Code quality and CI/CD

The project includes unit tests for application state, navigation, image extensions, drag state, layout, and mouse hit-testing. GitHub Actions runs on every push and pull request, checking formatting with `cargo fmt -- --check`, linting with `cargo clippy -- -D warnings`, and running tests with `cargo test`.

## Philosophy

The name is inspired by Jorge Luis Borges's *The Library of Babel*, an imagined library containing an endless universe of books. Bibliotheca Babel brings that sense of exploration to a file manager, where every directory opens onto another part of an effectively boundless collection.
