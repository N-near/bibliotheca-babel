# Bibliotheca Babel

Bibliotheca Babel is a fast, keyboard-driven file manager with a terminal user interface (TUI), written in Rust. It uses [ratatui](https://github.com/ratatui/ratatui) to render the interface and [crossterm](https://github.com/crossterm-rs/crossterm) to handle terminal input and events.

> Read the Spanish version in [README_ES.md](README_ES.md).

## Features

- Browse entries in the current directory with the **Up** and **Down** arrow keys.
- Press **Enter** to open a directory.
- Press **Backspace** to move to the parent directory.
- See the current selection highlighted in the interface.
- Press **q** to quit and restore the terminal to its normal state.

## Installation and usage

Make sure you have [Rust and Cargo](https://www.rust-lang.org/tools/install) installed, then clone and build the project:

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

## Code quality and CI/CD

The project includes unit tests for application state and navigation. Its GitHub Actions workflow runs on every push and pull request, checking formatting with `cargo fmt -- --check`, linting with `cargo clippy -- -D warnings`, and running the tests with `cargo test`.

## Philosophy

The name is inspired by Jorge Luis Borges's *The Library of Babel*, an imagined library containing an endless universe of books. Bibliotheca Babel carries that sense of exploration into a file manager: every directory opens onto another part of an effectively boundless collection.
