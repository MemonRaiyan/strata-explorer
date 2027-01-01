# Changelog

All notable changes to **Strata Explorer** are documented here.

## [0.4.1] - 2027-01-01

### Fixed
- **Stopped resetting / re-scanning from 1 when switching options**: clicking Types, Drives, or Status filters while in **All Drives** mode now filters the already-loaded index instantaneously with zero re-scan! Clicking a Drive row while in All Drives toggles that drive filter instead of wiping the full scan.

### Added
- **True Multi-Filter Composition** (e.g. `C: + Non-System + Important + Sheets/Docs`):
  - **Drive filter pills** (`All Drives`, `C:`, `D:`, ...) — single-click multi-select (OR across selected drives).
  - **Multi-select Status pills** (`Non-System`, `My Backup`, `Important`, `Standard`, `Non-Important`, `Related`, `Non-Related`, `Risky`, `System Files`) — single-click multi-select (AND across selected flags, auto-clearing direct contradictions like `System` vs `Non-System`).
  - **Single-click multi-select Type pills** (both top bar and sidebar `BY TYPE` — no `Ctrl` needed! Combine `Sheets + Docs + PDF` directly).
  - Live **Active Filters summary bar** displaying the combined query (e.g. `C: + Non-System + Important + Sheets/Docs`) with one-click `Clear All`.

## [0.4.0] - 2027-01-01

### Added
- **Unlimited All-Drive Scanning**: removed the 300,000-item safe cap so every accessible file across all drives is indexed.
- **`Non-System` & `My Backup` Filters** (in both top View bar and left sidebar) plus `tag:nonsystem` / `tag:backup` search operators. Expanded Windows system path rules (`Boot`, `PerfLogs`, `Config.Msi`, `MSOCache`, `$Windows.~BT`, `$Windows.~WS`, `AppData\Local\Packages`, `AppData\Local\Microsoft\Windows`).
- **Row Checkboxes & Bulk Action Bar**: tick any combination of files and folders directly without holding `Ctrl`, plus header Select All, `Copy`, `Backup / Transfer…`, and `Deselect` buttons.
- **Preserve Drive & Folder Structure Backup Transfer**: new checkbox in the **Backup / Transfer Files** modal (`C:\Users\...\report.pdf` → `E:\StrataBackup\C\Users\...\report.pdf`), enabled by default for All-Drives / recursive backups, plus drive quick-buttons targeting `<Drive>:\StrataBackup`.

### Performance
- Replaced `HashMap<PathBuf, usize>` with a slim collision-verified `HashMap<u64, usize>` index (cuts ~100 MB per million entries).
- Increased adaptive batch flush thresholds and compute throttle interval above 200k files for smooth multi-hundred-thousand to million+ file scans.

## [0.3.2] - 2026-12-24

### Fixed
- **Fixed crash / auto-closing after 100,000+ files**: switched entry storage to `Arc<FileEntry>` and made background sorting/filtering strictly **single-flight** with adaptive throttling — eliminates the huge per-batch `Vec<FileEntry>` deep-clone RAM spikes that caused OOM exits on large drives.
- Capped `magic_candidates` collection inside the scan loop and removed redundant `String` allocations in extension statistics aggregation.
- Added a Windows crash logger & error dialog (`%TEMP%\strata-explorer-crash.log`) so unexpected errors never fail silently.
- Raised recursive All-Drives safe capacity from 200,000 to **300,000 items** while keeping RAM low and UI smooth.

### Added
- **Browse by Type (All Drives / System)** section right in the left sidebar with crisp icons & live counts for **Folders**, **Images**, **Videos**, **Audio**, **PDFs**, **Docs / Word**, **Excel / Sheets**, **Slides / PPT**, **Ebooks**, **Archives**, **Code**, **Data & DB**, **Apps / EXE**, **Fonts**, **3D / CAD**, and **System / Temp**. Clicking any item scans All Drives once and lets you switch types instantaneously without re-scanning.

## [0.3.1] - 2026-12-23

### Fixed
- **Eliminated `VCRUNTIME140.dll not found` error on clean Windows PCs**: added `.cargo/config.toml` with `target-feature=+crt-static` so the MSVC C runtime is statically linked inside `strata-explorer.exe`. No Visual C++ Redistributable is required on any Windows 10/11 computer.
- Added `permissions: contents: write` to GitHub Actions release workflow so tagged releases publish automatically.

## [0.3.0] - 2026-12-23

### Added
- **Zero-Freeze Background Compute Pipeline**: moved ALL stats aggregation, safety counting, filtering, and sorting off the UI thread with throttled streaming updates, debounced search, and an instant **Stop** button (`Esc`).
- **All Drives (Every File)** scanner across every mounted drive with NTFS reparse-point / symlink loop skipping and graceful protected-folder counting.
- **Recycle Bin (All Drives)** pure-Rust parser (`src/recycle.rs`) reading Windows `$I` metadata (Win7 v1 & Win10/11 v2) with original path, deletion date, size, and one-click **Restore**.
- **System & Hidden Corners** sidebar shortcuts (`Temp Files`, `AppData`, `LocalAppData`, `ProgramData`, `Windows`, `Program Files`) with **All Files** visible by default.
- **Built-In Safe Guard** (ON by default): confirmation dialogs before opening **Risky** files (executables, scripts, double extensions, magic mismatches) or deleting protected **System** files, plus a **Read-Only** lock mode.
- **One-Click Windows Installer** (`installer/strata-explorer.iss` → `StrataExplorer-Setup-v0.3.0.exe`, per-user, no admin prompt, Start Menu, optional Desktop shortcut & folder context menu, uninstaller) and updated GitHub Actions release workflow uploading both installer and portable `.exe`.

### Performance
- Zero-allocation `has_shared_token()` check in `is_related()`.
- Thumbnail worker capped to 4 concurrent decodes (12 MB file cap, 120-item LRU cache) and smaller 16 KB text previews.
- Cached `is_dir` / metadata checks eliminate blocking disk calls in UI activation/menu paths.

## [0.2.0] - 2026-12-23

### Added
- **Smart Classification Engine** (`src/classifier.rs`): filter and inspect files by **Important**, **Standard**, **Non-Important**, **Related**, **Non-Related**, **Risky**, and **System Files**, with plain-English reasons for every badge.
- Double-extension spoofing detection (e.g. `invoice.pdf.exe`) and automatic elevation of magic-byte mismatches to **Risky**.
- **Async Buffered Transfer Engine** (`src/transfer.rs`): non-blocking 256 KB streaming Copy/Move, instant same-volume Move, live progress bar with MB/s speed and Cancel, and conflict policies (**Keep both**, **Replace existing**, **Skip existing**).
- **Transfer Files…** dialog (`Ctrl+T`) with quick destination buttons and inline clipboard banner.
- Formal **Light** (new default) and **Dark** themes with a labeled **Light Mode / Dark Mode** toggle.
- Expanded sorting controls: **Sort By** dropdown (`Importance`, `Risk Level`, `Type`, `Extension`, `Size`, `Modified`, `Created`, `Name`, `Folder`), **Then By** secondary sort, presets, and **Group By** (`File Type`, `Importance / Risk`, `Extension`).
- New `tag:` search operator (e.g. `tag:important,risky,system,temp`).
- `Accessed` and Windows `Attributes` restored in the Inspector metadata panel.

### Performance
- Full LTO + `panic = "abort"` + stripped symbols reduced release binary size from **8.3 MB → 6.42 MB** (-23%).
- Background drive enumeration for instant first-frame painting.
- Deep magic-byte scan changed to opt-in (**Deep Scan** toggle) for faster folder opening.
- Zero-copy table and grid rendering plus precomputed lowercase search fields.
- Zero compiler errors and zero warnings across all tests and release builds.

## [0.1.0] - 2026-12-23

### Added
- Initial native Windows Rust explorer using `eframe` / `egui`.
- 18 file categories, 350+ built-in extensions, magic-byte header detection, and cached Windows Registry lookup.
- Parallel recursive subfolder scanning (`jwalk`), natural alphanumeric sorting (`rayon`), Details/Grouped/Grid views, live image/text/hex preview pane, and Windows integration.
