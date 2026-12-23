# Changelog

All notable changes to **Strata Explorer** are documented here.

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
