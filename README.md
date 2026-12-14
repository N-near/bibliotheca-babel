# Bibliotheca Babel

Bibliotheca Babel is a keyboard-driven file manager with a terminal user interface (TUI), written in Rust. It uses [ratatui](https://github.com/ratatui/ratatui) to render the interface and [crossterm](https://github.com/crossterm-rs/crossterm) to handle terminal input and events.

> Read the Spanish version in [README_ES.md](README_ES.md).

## Features

- Browse the current directory with the **Up** and **Down** arrow keys.
- Press **Enter** to open a directory and **Backspace** to move to its parent.
- Press **h** to toggle hidden entries.
- View file details, including type, size, and permissions, in a side panel.
- See text-based file markers such as `[D]` for directories, `[F]` for text files, `[I]` for images, and `[X]` for other files.
- Set a custom PNG logo by pressing **c** and entering its path. The setting is saved to `~/.config/babel/config.toml`.
- Preview the configured logo when the PNG exists and the terminal supports a graphics protocol. Otherwise, the preview panel explains how to configure one.
- Press **q** to quit and restore the terminal to its normal state.
- An optional voice hook is available with the `voice` Cargo feature. Press **p** in that build to invoke the current “Listening...” stub; Vosk integration is a placeholder for future work.

## What's new

The previous interface showed the file list in a single pane with emoji icons. The redesigned interface uses text-only markers and a 70/30 split: the file list stays on the left, while the right panel shows metadata and an optional PNG logo preview. Logo selection is now configurable and persists between runs.

## Installation and usage

Install [Rust and Cargo](https://www.rust-lang.org/tools/install), then clone and build the project:

```sh
git clone <repository-url>
cd Bibliotheca-Babel
cargo build --release
```

From the project directory, create a shell alias and launch the file manager:

```sh
alias bb='./target/release/bibliotheca-babel'
bb
```

The application starts in the directory from which it is launched. To keep the alias between terminal sessions, add it to your shell configuration file, such as `~/.bashrc` or `~/.zshrc`.

The voice feature is disabled by default. To install either variant with Cargo:

```sh
cargo install --path .
cargo install --path . --features voice
```

## Code quality and CI/CD

The project includes unit tests for application state and navigation. Its GitHub Actions workflow runs on every push and pull request, checking formatting with `cargo fmt -- --check`, linting with `cargo clippy -- -D warnings`, and running tests with `cargo test`.

## Philosophy

The name is inspired by Jorge Luis Borges's *The Library of Babel*, an imagined library containing an endless universe of books. Bibliotheca Babel brings that sense of exploration to a file manager, where every directory opens onto another part of an effectively boundless collection.
