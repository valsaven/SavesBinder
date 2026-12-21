# SavesBinder Rust/Rune port

This directory contains the Rust and Rune port. The original C#/WinUI project remains in the repository root and is unchanged.

Rune is pre-release, so `Cargo.toml` pins the exact `dev` revision used for this port.

## Build and run

```powershell
cd rust
cargo run
cargo test
cargo clippy --all-targets --all-features -- -D warnings
```

## API mapping

| C# | Rust |
|---|---|
| `LinkDatabase`, `SaveItem` | `savesbinder::database` |
| `AppSettings` | `savesbinder::settings::AppSettings` |
| `LangManager` / `TranslateConverter` | `savesbinder::i18n` and Rune views |
| `FileOperations` | `savesbinder::fsops` |
| `Junction` | `savesbinder::junction` |
| `MainWindow` operations | `savesbinder::operations` |
| WinUI window, pickers, dialogs, overlays | `src/main.rs` using Rune |

## Behavioral compatibility

Preserved:

- JSON database format `{ "links": [ { "target": "...", "link": "..." } ] }`, case-insensitive field matching, null-tolerant loading, and atomic database replacement.
- PascalCase `settings.json` fields next to the executable.
- NTFS directory junctions rather than symbolic links; no administrator requirement.
- Protected-path, nesting, collision, reparse-point, write-permission and disk-space checks.
- Backup copy, integrity check, recursive deletion and rollback in `MoveDirectorySafe`.
- Verify behavior: a missing or dangling junction is restorable; a real folder in the way is a conflict; a junction pointing at a different target remains healthy.
- Russian/English UI strings with English fallback.

Deliberate differences:

- A corrupt existing database now fails the bind operation instead of being silently replaced; a missing database is still created.
- Paths are normalized lexically, collapsing `.` and `..` without resolving junction targets.
- The UI is a functional Rune reconstruction, not a pixel-identical WinUI clone.
- Window geometry is sampled through Rune and Win32 `GetWindowRect`; DPI scaling may produce small differences from the WinUI implementation.

## Tests

The original project had no automated tests, so the port uses characterization tests:

- `src/database.rs`: case-insensitive fields, null entries, missing/null links.
- `src/settings.rs`: defaults and PascalCase JSON.
- `src/fsops.rs`: lexical normalization, nested paths, safe move, real-directory refusal.
- `src/junction.rs`: mount-point reparse buffer layout.
- `src/operations.rs`: verify conflict classification.
- `src/main.rs`: window-position clamping and corrupt-database protection.
- `tests/bind_flow.rs`: Windows bind → verify → restore → unbind → destroy flow.

## Verification

- `cargo test`: 17 tests passed.
- `cargo clippy --all-targets --all-features -- -D warnings`: clean.
- Headless Rune snapshots rendered the empty state, loaded database list and settings panel.
