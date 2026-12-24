# SavesBinder Blood

This repository contains the Blood implementation. The C#/WinUI and Rust/Rune implementations have been removed.

The app targets Windows 10/11 x86-64 and builds with the Blood toolchain (`blood` 0.0.x, Clang 16+ and the MSVC C++ Build Tools on Windows).

## Build and run

Run these commands from the repository root:

```powershell
blood test                                          # 24 tests
blood check                                         # types and ownership
blood lint                                          # style gates
blood build --dev savesbinder.main -o savesbinder.exe
.\Assets\embed-icon.ps1                                  # writes the icon into the exe
```

## Architecture

| Area                                   | Blood              |
| -------------------------------------- | ------------------ |
| Entry point, runner loop, window shell | `main.blood`       |
| UI state, messages and handlers        | `app.blood`        |
| Layout and overlays                    | `view.blood`       |
| Database                               | `database.blood`   |
| Settings                               | `settings.blood`   |
| Localization                           | `i18n.blood`       |
| Filesystem operations                  | `fsops.blood`      |
| NTFS junctions                         | `junction.blood`   |
| Bind/Verify/Restore/Unbind/Destroy     | `operations.blood` |
| Win32 service and wide-text helpers    | `win.blood`        |
| Native folder/file pickers             | `filedialog.blood`, `win_files.c` |

## Behavioral compatibility

Preserved:

- JSON database format `{ "links": [ { "target": "...", "link": "..." } ] }`, case-insensitive field matching, null-tolerant loading, and atomic database replacement.
- PascalCase `settings.json` fields next to the executable.
- NTFS directory junctions rather than symbolic links; no administrator requirement.
- Protected-path, nesting, collision, reparse-point, write-permission and disk-space checks.
- Backup copy, integrity check, recursive deletion and rollback in `move_directory_safe`.
- Verify behavior: a missing or dangling junction is restorable; a real folder in the way is a conflict; a junction pointing at a different target remains healthy.
- Russian/English UI strings with English fallback.

Deliberate differences:

- A corrupt existing database fails the bind operation instead of being silently replaced; a missing database is still created.
- Paths are normalized lexically, collapsing `.` and `..` without resolving junction targets.
- Jobs (bind/verify/item operations) run on the UI thread one frame after the busy overlay appears, so a large folder move briefly freezes the window. The Rust version used a background thread.
- Window position persists as in the Rust version: on exit the current position is saved, and on startup the window is centred in the work area or restored to that position according to the "Screen center"/"Last position" setting. The position is applied on the first wheel poll, so the window can appear at the default position for one frame.
- The status message stays until dismissed instead of fading after five seconds.
- The list scrollbar is custom-drawn (`view.blood` track plus thumb drag) because `pkg/ui` renders no scrollbar for its view containers. Wheel scrolling comes from a low-level mouse hook in `win_files.c` polled by the UI: this `pkg/ui` build does not deliver `WM_MOUSEWHEEL` to `View.on_input`.

## Tests

- `database_tests.blood`: case-insensitive fields, null entries, missing/null links, save round-trip.
- `settings_tests.blood`: defaults, PascalCase JSON, corrupt-file fallback, save round-trip.
- `fsops_tests.blood`: normalization, nested paths, safe move, real-directory refusal, validation, disk accounting, unique names.
- `junction_tests.blood`: junction creation, removal keeps the target, refused targets.
- `operations_tests.blood`: Windows bind → restore → unbind → destroy flow, junction storage rejection, verify conflict classification.
- `i18n_tests.blood`: English fallback, argument formatting, language codes.

## Verification

- `blood test`: 24 tests passed.
- `blood check` and `blood lint`: clean (only package-internal advisories).
- The built window renders the empty state, the loaded database list and the settings panel.