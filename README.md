# Strata Explorer

A lightweight, fast, **non-freezing** native **Windows file manager and explorer** written in pure **Rust** — with a **one-click Windows installer** (no admin required!), built-in **Safe Guard**, **Recycle Bin** viewer, **All Drives** scanner, and **350+ file format** differentiation.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange.svg)](https://www.rust-lang.org/)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows-0078D6.svg)](https://www.microsoft.com/windows)

---

## Install in One Click (No Git, No Cloning, No Rust Needed)

### Option 1 — Direct Download (Easiest)

Click a button below to download the latest Windows binary directly:

| One-Click Download | Description |
|---|---|
| **[Download Installer (`StrataExplorer-Setup.exe`)](https://github.com/MemonRaiyan/strata-explorer/releases/latest/download/StrataExplorer-Setup.exe)** | **Recommended** — Double-click to install (per-user, no admin prompt, Start Menu + Desktop shortcut + Uninstaller) |
| **[Download Portable (`StrataExplorer-Portable.exe`)](https://github.com/MemonRaiyan/strata-explorer/releases/latest/download/StrataExplorer-Portable.exe)** | Single standalone `.exe` (~6.5 MB), runs directly with no installation |

*(Or browse all versions on the [**Releases**](../../releases/latest) page.)*

### Option 2 — One-Line PowerShell Command

Open **PowerShell** on any Windows 10/11 PC and paste:

```powershell
irm https://raw.githubusercontent.com/MemonRaiyan/strata-explorer/main/install.ps1 | iex
```

That automatically downloads the latest release, installs Strata Explorer (no admin required), creates shortcuts, and launches it!

---

## Highlights (v0.4.1)

- **Instant Multi-Filter Composition (Zero Re-Scan from 1)**
  - Combine **Drives + Status + Multiple Types** in single clicks — e.g. **`C: + Non-System + Important + Sheets/Docs`** — with a live **Active filters** summary bar and one-click `Clear All`.
  - Clicking **Drives**, **Types**, or **Status** filters while in **All Drives** mode never resets or re-scans from 1.
- **Unlimited All-Drive Scanning (No 300k Cap)**
  - Indexes **every accessible file** across all drives with no artificial safe cap.
  - Ultra-lean memory footprint (`Arc<FileEntry>` + slim hash index instead of duplicating full `PathBuf`s, adaptive single-flight background compute, and capped magic-byte queues).
- **Non-System & My Backup Filters + Easy Bulk Backup**
  - One-click **`Non-System`** pill (hides `Windows`, `System32`, `Program Files`, `ProgramData`, `WinSxS`, `Boot`, `.dll`/`.sys`/etc.) and **`My Backup`** pill (shows only non-system, non-junk, non-temp real files ready to back up!).
  - **Checkboxes on every row** + header select-all + **`Select All` / `Copy` / `Backup / Transfer…` / `Deselect`** buttons — tick dozens or thousands of files without holding `Ctrl`.
  - **`Preserve original drive & folder structure`** option inside **Backup / Transfer** (`C:\Users\...\file.ext` → `E:\StrataBackup\C\Users\...\file.ext`) so multi-drive backups to external hard drives stay organized with zero name collisions!
  - New search operators: `tag:nonsystem` and `tag:backup`.

- **Zero-Freeze Architecture (Never Stops Responding)**
  - All scanning, stats aggregation, filtering, sorting, drive detection, and Recycle Bin parsing run on **background threads** — the UI thread **never** sorts or filters directly.
  - Throttled streaming updates + debounced search + safe NTFS **reparse-point / symlink loop protection**.
  - Instant **Stop** button (`Esc`) to cancel any scan immediately.
- **Built-In Safe System & "Every Corner" Access**
  - **All Files visible by default**: see hidden, system, `AppData`, `LocalAppData`, `ProgramData`, `Temp Files`, `Windows`, `Program Files`, and every drive from the sidebar.
  - **All Drives (Every File)**: scan across every mounted drive in parallel with graceful skipping of OS-protected folders.
  - **Recycle Bin (All Drives)**: fast pure-Rust parser for Windows `$Recycle.Bin` `$I` metadata (Win7 v1 & Win10/11 v2) showing original filename, original path, deletion date, size, and one-click **Restore**.
  - **Safe Guard (ON by default)**: warns before opening **Risky** files (executables, scripts, macro Office docs, double extensions like `invoice.pdf.exe`, header mismatches) and requires confirmation before deleting **System** files.
  - **Read-Only Mode**: lock browsing so nothing can be accidentally created, renamed, moved, or deleted.
- **Smart File Classification (350+ formats + 2 fallbacks)**
  - **18 Categories** + custom vector icons + optional **Deep Scan** (magic-byte header inspection) + cached **Windows Registry** lookup.
  - Filter instantly by **Important**, **Standard**, **Non-Important**, **Related / Non-Related**, **Risky**, and **System Files** — every item shows its exact plain-English reason on hover and in Details.
- **Fast Async Copy / Paste / Transfer**
  - **256 KB buffered** background Copy/Move with **instant same-drive Move** (`fs::rename`), live progress bar with MB/s speed and **Cancel**, and conflict policies (**Keep both**, **Replace existing**, **Skip existing**).
  - **Transfer Files…** (`Ctrl+T`) with quick destination buttons (Quick Access, Drives, Pinned, or custom path).
- **Formal Light & Dark UI + Flexible Sorting**
  - Crisp corporate **Light** (default) and **Dark** themes with a labeled toolbar switch.
  - **Sort By** (`Name`, `Importance`, `Risk Level`, `Type`, `Extension`, `Size`, `Modified`, `Created`, `Folder`), **Asc/Desc**, **Then By** secondary sort, **Presets**, and **Grouped** view (**File Type**, **Importance / Risk**, or **Extension**).

---

## Search Operators & Shortcuts

| Operator | Example |
|---|---|
| Category | `type:pdf,image` · `type:video` · `type:code` |
| Classification Tag | `tag:important,risky,system,temp` |
| Extension | `ext:png,docx` · `*.mkv` |
| File Size | `size:>25mb` · `size:<500kb` |

| Shortcut | Action |
|---|---|
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Async Copy / Cut / Paste |
| `Ctrl+T` | Open Transfer Files dialog |
| `Ctrl+F` / `Ctrl+L` | Focus Search / Edit Path |
| `Esc` | Stop active scan / Clear selection |
| `Ctrl+Click` | Multi-select files or multiple Type filters |
| `Shift+Click` | Range select / Secondary column sort |
| `Alt+←` / `Alt+→` / `Alt+↑` | Back / Forward / Up |
| `F2` / `F5` | Rename / Refresh |
| `Delete` / `Shift+Delete` | Recycle Bin / Permanent delete |

---

## Build from Source

```bat
cargo test
cargo build --release
iscc installer\strata-explorer.iss
```

The installer outputs to `installer\Output\StrataExplorer-Setup-v0.3.0.exe`.

## Contributing & License

Contributions and format definitions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md).
Licensed under the [MIT License](LICENSE).
