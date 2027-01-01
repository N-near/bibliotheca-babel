# AGENTS.md — Bibliotheca Babel

## Proyecto
File manager TUI en Rust (ratatui + crossterm) para Gentoo/OpenRC.
CI en GitHub Actions exige: `cargo fmt -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.

## Reglas de trabajo
- NO ejecutar `git commit`, `git pull`, `git push` ni `git merge`. El humano revisa y commitea.
- Al final de cada tarea, listar los cambios realizados (archivo + descripción breve).
- NO usar `#[allow(...)]` como parche para silenciar warnings de clippy. Si un lint se queja, refactorizar (p. ej. agrupar argumentos en un struct).
- NO usar `unwrap()` ni `expect()` en rutas de UI, FS o render. Manejar errores con `Result`/`Option`.
- Mantener intactos: drag de logo hacia Waifu, resize de divisores, menú contextual y atajos existentes.
- Cambios mínimos y aditivos; no refactorizar módulos estables sin necesidad.

## Idioma y estilo del código (obligatorio)
- **Un solo idioma en todo el código**: inglés. Nombres de variables, funciones, structs, enums, campos, módulos y tests en inglés. Esto aplica también a comentarios y doc comments.
- **Prohibido mezclar español e inglés** en identificadores o comentarios dentro de un mismo archivo. Si un archivo ya tiene nombres en español, renombrarlos a inglés como parte de la tarea de limpieza (ver más abajo).
- Los textos visibles al usuario (UI: títulos de paneles, mensajes, footer) pueden estar en español si el proyecto lo decide, pero deben estar **centralizados en constantes/strings** para no mezclarlos con lógica.
- No introducir nuevos identificadores en español a partir de ahora.

## Documentación (obligatorio)
- **Todo el código nuevo debe estar documentado** en inglés: doc comments `///` en funciones, structs, enums y campos públicos; comentarios internos solo donde el *por qué* no sea obvio.
- Documentar el propósito, parámetros, retorno y errores relevantes. No documentar lo obvio línea por línea; documentar decisiones, invariantes y casos límite.
- Los módulos deben tener un doc comment `//!` al inicio explicando su responsabilidad.
- No dejar funciones públicas sin doc comment.

## Deuda técnica conocida
- [x] Migración de identificadores y comentarios a inglés en `src/` — completada
      (`config`, `voice`, `main`, `app`, `ui`). No reintroducir identificadores en
      español; los textos de UI y frases de voz permanecen en español por decisión
      de producto.

## Comandos de verificación

1. `cargo check`
2. `cargo fmt -- --check`
3. `cargo clippy --all-targets -- -D warnings`
4. `cargo test`

## Tests
- Tests unitarios para lógica pura (sin TTY).
- Nombres de tests en inglés, descriptivos (`parses_ipv6_and_ignores_bad_lines`, no `test1`).
- Si un cambio toca lógica de FS o layout, añadir/actualizar tests que cubran el caso.

### Ubicación de los tests
- Los tests unitarios de un módulo viven en `src/<mod>/tests.rs` (submódulo
  `#[cfg(test)] mod tests;` en `src/<mod>.rs`), nunca inline en el archivo de producción.
- Los tests de integración de CLI van en `tests/`.
- No crear un único `tests/` para todos los módulos; cada módulo mantiene su `tests.rs`.
- Al añadir tests nuevos, colocarlos en el `tests.rs` del módulo correspondiente.
- No añadir `#[cfg(test)] mod tests { ... }` inline en archivos nuevos o existentes.
- Mantener el número de tests; si un test se mueve, moverlo sin cambiar nombre ni aserciones.

## Convenciones
- Sin `unsafe`.
- Sin dependencias nuevas sin justificación en la lista de cambios.
- Mantener el formato que exige `cargo fmt`.
