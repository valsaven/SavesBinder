# SavesBinder

**Version 4.0.0**

[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11-blue.svg)](https://www.microsoft.com/windows)
[![Blood](https://img.shields.io/badge/Blood-0.0.x-purple.svg)](https://blood-lang.org/)
[![License](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

A lightweight Windows tool to centralize your game saves using NTFS directory junctions.

Move your saves to a single, safe location while keeping the original paths fully functional. Built with Blood.

_Created by a gamer, for gamers :3_

## Why SavesBinder?

Games scatter save files all over the place: `Documents`, `AppData\Roaming`, `AppData\Local`, custom folders, etc.

**SavesBinder** lets you gather all of them into one clean folder for easy backup. Using NTFS junctions, games keep reading and writing to their original paths without even knowing anything changed.

## Features

- **Easy binding** – Move a game's save folder to your central storage and leave a working junction in its place.
- **Centralized storage** – Keep all your saves in one dedicated directory.
- **Broken link detection** – Use **Verify & Restore Broken Links** to repair junctions after reinstalling Windows or changing drives.
- **Native NTFS junctions** – No administrator rights required.
- **Portable** – Put the entire app folder anywhere and run `savesbinder.exe`. Settings are stored in `settings.json` next to it.
- **Safe by design** – Confirmations, path validation, nesting checks, disk space checks and rollback on failure.
- **Bilingual UI** – Russian and English.
- **Blood interface** – A native Blood desktop UI built on `pkg/ui`.

## How It Works

```text
[Original Path] (e.g. %APPDATA%\Game) ──(move files)──> [Central Storage] (e.g. D:\GameSaves\Game)
                │                                        ▲
                └──────────(NTFS junction)───────────────┘
```

1. Set your **Database file** (simple JSON), **Central storage folder** and the game's current save path.
2. Click **Bind**. SavesBinder moves the folder to storage and creates a junction at the original location.
3. The game works as before. Your saves are now in one place.

The database uses the compatible format `{ "links": [ { "target": "...", "link": "..." } ] }`.

## Requirements

- **Windows 10 22H2 / Windows 11**
- **NTFS** formatted drives
- **Blood toolchain** (Clang 16+, MSVC C++ Build Tools and the Windows SDK) to build from source

## Build and run

```powershell
git clone https://github.com/valsaven/SavesBinder.git
cd SavesBinder
blood build --dev savesbinder.main -o savesbinder.exe
.\Assets\embed-icon.ps1
```

Run `savesbinder.exe`.

## Tests and checks

```powershell
blood test
blood check
blood lint
```

## Important Notes

- This tool uses **directory junctions**. They only work on **NTFS** volumes.
- Always make a quick backup of important saves before binding them for the first time.
- **Do not delete junctions manually in File Explorer.** Use **Unbind**, **Restore** or **Delete** in the app to avoid data loss.
- Use **Verify & Restore Broken Links** after reinstalling Windows, moving drives or restoring from backup.
- If you run the app from a read-only location (like `Program Files`), `settings.json` will not be saved.
- The app is **portable** — moving the whole folder keeps your settings and DB file if paths are relative or unchanged.

## Screenshots

![SavesBinder Screenshot](screenshot.png)

## License

This project is licensed under the [MIT License](LICENSE).
