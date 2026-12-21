# SavesBinder

Rust 3.0.0 desktop application using Rune on Windows 10/11. The C#/WinUI implementation has been removed.

## Build and run

Run commands from the repository root:

- `cargo run`
- `cargo test`
- `cargo clippy --all-targets --all-features -- -D warnings`
- `cargo build --release` produces `target\release\savesbinder.exe`.

## Architecture notes

- `src/main.rs` contains the Rune UI, background operations, dialogs, overlays and window-state handling.
- `src/database.rs` reads and writes `{ "links": [ { "target": "...", "link": "..." } ] }`; field matching is case-insensitive and missing/null `links` produces an empty list.
- `src/settings.rs` stores compatible PascalCase JSON settings in `settings.json` next to the executable.
- `src/i18n.rs` is the Russian/English translation store. Add new UI text to both languages; missing keys fall back to English.
- `src/operations.rs` implements Bind, Verify, Restore, Unbind and Destroy. `src/fsops.rs` contains path validation, safe moves, backups and integrity checks.
- `src/junction.rs` creates NTFS directory junctions through Win32 without administrator rights. Reparse points must not be followed during deletion or copying.
- Database writes are atomic. Bind must refuse unsafe paths, nesting, collisions and a database inside saves/storage folders.
- `build.rs` embeds `Assets/floppy-icon.ico`; `src/main.rs` also registers resource ID `1` for the taskbar icon.
- Rune is pinned to the exact revision in `Cargo.toml`; do not silently upgrade it.
