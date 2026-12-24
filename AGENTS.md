# SavesBinder

Blood 4.0.0 desktop application on Windows 10/11. The C#/WinUI and Rust/Rune implementations have been removed.

## Build and run

Run commands from the repository root:

- `blood test` — 24 tests (fsops, junction, database, settings, i18n, operations).
- `blood check` and `blood lint` — finish gates.
- `blood build --dev savesbinder.main -o savesbinder.exe` produces `savesbinder.exe`; then `.\Assets\embed-icon.ps1` writes the application icon into it (Blood has no resource step and lld-link allows one resource object, which the toolchain already fills).

## Architecture notes

- `main.blood` opens the `ui.app.Runner` window shell and wires settings loading, the window loop and `handle`.
- `app.blood` holds `AppState`, the `Msg` enum and all message handlers; jobs run synchronously one frame after the busy overlay is shown.
- `view.blood` draws the layout: save list, settings panel, status bar, bottom panel, busy and confirmation overlays (`ui.kit.dialog`).
- `database.blood` reads and writes `{ "links": [ { "target": "...", "link": "..." } ] }`; field matching is case-insensitive and missing/null `links` produces an empty list. JSON parsing is a single pass per object.
- `settings.blood` stores compatible PascalCase JSON settings in `settings.json` next to the executable.
- `i18n.blood` is the Russian/English translation store. Add new UI text to both tables; missing keys fall back to English.
- `operations.blood` implements Bind, Verify, Restore, Unbind and Destroy. `fsops.blood` contains path validation, safe moves, backups and integrity checks.
- `junction.blood` creates NTFS directory junctions through the Win32 service in `win.blood` without administrator rights. Reparse points must not be followed during deletion or copying.
- `filedialog.blood` and `win_files.c` wrap SHBrowseForFolderW/GetOpenFileNameW; there is no Blood-level file dialog in `pkg/ui`. `win_files.c` also owns the Win32 pieces `pkg/ui` does not expose: detaching the console window, the wheel hook, the window icon and the window position.
- Database writes are atomic (temp file plus MoveFileExW). Bind must refuse unsafe paths, nesting, collisions and a database inside saves/storage folders.
- `win.blood` declares the `WinSys` extern service (kernel32 plus the `savesb_*` C helpers); keep its shapes in sync with `std/rt/win32.blood` conventions.
- The Blood language repo is cloned at `blood-dev/` for documentation; it is not part of the build.

## Known limitations

- Jobs block the UI thread (see PORTING.md); the status bar does not auto-fade.