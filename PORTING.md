# SavesBinder Rust/Rune

This repository contains the Rust and Rune implementation. The C#/WinUI implementation has been removed.

Rune is pre-release, so `Cargo.toml` pins the exact `dev` revision used by this version.

## Build and run

Run these commands from the repository root:

```powershell
cargo run
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release
```

The release executable is `target\release\savesbinder.exe`.

## Architecture

| Area                                        | Rust                                    |
| ------------------------------------------- | --------------------------------------- |
| Database                                    | `src/database.rs`                       |
| Settings                                    | `src/settings.rs`                       |
| Localization                                | `src/i18n.rs` and Rune views            |
| Filesystem operations                       | `src/fsops.rs`                          |
| NTFS junctions                              | `src/junction.rs`                       |
| Bind/Verify/Restore/Unbind/Destroy          | `src/operations.rs`                     |
| Rune UI, dialogs, overlays and window state | `src/main.rs`                           |
| Windows icon resource                       | `build.rs` and `Assets/floppy-icon.ico` |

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

- A corrupt existing database fails the bind operation instead of being silently replaced; a missing database is still created.
- Paths are normalized lexically, collapsing `.` and `..` without resolving junction targets.
- The UI is a functional Rune reconstruction, not a pixel-identical WinUI clone.
- Window geometry is sampled through Rune and Win32 `GetWindowRect`; DPI scaling may produce small differences from the WinUI implementation.

## Tests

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
