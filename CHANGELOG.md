# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [4.0.0] - 2026-12-24

### Changed

- **Rewritten in Blood** – The Rust/Rune implementation is replaced by a Blood application built on `pkg/ui`; the C# source tree, Cargo files and `build.rs` are removed.
- **Native dialogs** – Folder and file pickers use SHBrowseForFolderW/GetOpenFileNameW through small C helpers (`win_files.c`).
- **Window position** – The "Screen center"/"Last position" setting is back: the position is saved on exit and restored on startup, clamped into the work area.
- Dropped 13 unused translation strings and replaced the numeric row-action code with a named enum.

### Added

- **Application icon** – `Assets\embed-icon.ps1` embeds the icon into the built executable and the window adopts it, so Explorer and the taskbar show it.

### Fixed

- Launching the executable no longer leaves a console window behind; the console detaches before the window opens.
- Wheel scrolling works again: the low-level mouse hook never installed (ERROR_HOOK_NEEDS_HMOD) and its detent sign was inverted.
- The scrollbar moves only while the thumb is dragged, not when the pointer hovers over the track.
- Tooltips float over the list instead of shifting the row layout, and the status message is a floating toast.
- The confirmation setting is a real checkbox, row buttons are coloured by role, and the settings labels are vertically centred.
- A minimized window no longer overwrites the saved position when the application exits.

### Known limitations

- Jobs run on the UI thread one frame after the busy overlay appears; a large folder move briefly freezes the window.
- The status message stays until dismissed.

## [3.0.1] - 2026-12-24

### Fixed

- Unbind and metadata operations no longer report success when file attributes are unreadable; errors other than "not found" now propagate instead of being treated as a missing junction.
- The confirmation dialog now keeps Cancel as the default button, so a repeated Enter cannot authorize an irreversible deletion.
- Restore, Unbind, and Destroy reject a displayed entry that is missing from the freshly loaded database instead of acting on a stale item.
- Bind rejects junction-based storage targets up front, matching the checks Restore, Unbind, and Destroy already performed.
- Window state: minimized windows no longer overwrite saved dimensions, maximized/minimized states no longer overwrite saved coordinates, saved positions are restored on the original display, and oversized windows are clamped to the work area on startup (DPI-aware).

## [3.0.0] - 2026-12-21

### Changed

- Replaced the C#/WinUI implementation with Rust and Rune.

## [2.0.0] - 2026-11-01

### Changed

- **Complete rewrite** – Migrated from Go + Fyne to C# + WinUI 3 / Windows App SDK.
- **Modern UI** – Redesigned interface with Mica backdrop, new icons, and improved layout.
- **Portable by design** – Distributed as a portable folder. Settings are now stored in `settings.json` next to `SavesBinder.exe` with no registry writes.
- **Safer operations** – Atomic JSON database writes, rollback on failed binds, disk space checks, path nesting validation, and stricter broken link detection.
- **Refreshed buttons** – Clearer action layout with improved destructive action styling.

### Added

- **Settings panel** – Change UI language (English/Russian), choose window position on startup (center or last used), and adjust window size from a flyout menu.
- **App icon** – Added application icon for the window and taskbar.
- **Window state persistence** – Remembers window position, size, and maximized state between sessions.
- **Confirmation toggle** – Option to skip confirmation dialogs for faster workflows.
- **Improved tooltips** – Added descriptive tooltips for all actions.

### Notes

- **Breaking change** – This release replaces the previous Go/Fyne version. The database format remains compatible, but the application is built on a completely different technology stack.

## [1.1.0] - 2025-05-29

### Added

- Added a reactive "Search" input that filters the list of bound save pairs in real time as you type.
- The search performs a case-insensitive full-text match across both the original path and the storage path of each pair.
