# Strata Explorer

A lightweight, high-speed, native **Windows file manager and explorer** written in pure **Rust** (`~6.4 MB` standalone executable, zero WebView, zero runtime dependencies).

Designed to open instantly, transfer files smoothly without freezing the UI, and help you tell **every file format apart** at a glance — including **Important, Non-Important, Related, Non-Related, Risky, and System files**.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange.svg)](https://www.rust-lang.org/)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows-0078D6.svg)](https://www.microsoft.com/windows)

---

## Highlights

- **Fast & Lightweight (~6.4 MB)**
  - Pure Rust GPU-accelerated GUI (`eframe` / `egui`) with full LTO, `panic = "abort"`, and stripped symbols.
  - Non-blocking background directory scans, background drive detection (paints on frame 1), and parallel recursive **Subfolders** scanning (`jwalk`).
  - Precomputed search fields and zero-copy table/grid rendering for smooth scrolling in large folders.
- **Formal Light & Dark Themes**
  - Clean, restrained enterprise **Light** (default) and **Dark** themes with a one-click **Light Mode / Dark Mode** toggle in the toolbar.
- **Smart File Classification (350+ formats + 2 fallbacks)**
  - **18 Categories**: Folders, Images, Videos, Audio, PDF, Docs, Sheets, Slides, Ebooks, Archives, Disk Img, Code, Data, Apps, Fonts, 3D / CAD, System, and Other.
  - **Magic-Byte Deep Scan**: Optional header inspection catches renamed/spoofed files (e.g. an executable or PNG disguised as `.jpg` / `.pdf`) and identifies extensionless files.
  - **Windows Registry Fallback**: Cached `HKCR\.ext` lookup resolves rare extensions registered by apps installed on your PC.
- **Important / Non-Important / Related / Non-Related / Risky / System Filters**
  - **Important**: PDFs, documents, spreadsheets, slides, source code, databases, keys/certs, and files with key record names (`invoice`, `contract`, `tax`, `resume`, `passport`, `backup`, etc.).
  - **Non-Important**: Temp files, caches, logs, partial downloads (`.crdownload`, `.part`), `~$` Office lock files, OS metadata junk, and zero-byte files.
  - **Risky**: Executables, installers, scripts, macro-enabled Office files (`.docm`, `.xlsm`, `.pptm`), **double extensions** (`invoice.pdf.exe`), and **magic-byte mismatches**.
  - **System Files**: Windows system attributes, protected OS paths (`Windows`, `System32`, `Program Files`, etc.), and drivers/libraries (`.dll`, `.sys`, `.drv`, `.mui`, etc.).
  - **Related / Non-Related**: Select any file and filter by related or unrelated items using **Smart (Topic + Type)**, **Same Name / Topic**, **Same Extension**, or **Same Category**.
  - Every item shows a **Status** badge with a plain-English reason on hover and in the Details inspector.
- **Non-Blocking Async Copy / Paste / Transfer**
  - Streaming **256 KB buffered** background Copy/Move with **instant same-volume Move** (`fs::rename`).
  - Live progress bar showing current file, item count, MB/s speed, and **Cancel**.
  - Dedicated **Transfer Files…** dialog (`Ctrl+T`) with quick destination buttons (Quick Access, Drives, Pinned, or custom path) and conflict policies (**Keep both**, **Replace existing**, **Skip existing**).
  - Visual clipboard banner when items are copied/cut with one-click **Paste Here (`Ctrl+V`)**.
- **Flexible Multi-Option Sorting & Views**
  - **Sort By** dropdown (`Name`, `Importance`, `Risk Level`, `Type`, `Extension`, `Size`, `Modified`, `Created`, `Folder`), **Asc/Desc** toggle, **Then By** secondary sort, and **Presets** (`Important First`, `Risky First`, `Type → Largest`, `Type → Name`, `Largest First`, `Newest First`).
  - Natural alphanumeric sorting (`file2.png` before `file10.png`).
  - Three view modes: **Table** (virtualized), **Grouped** (by **File Type**, **Importance / Risk**, or **Extension**), and **Grid** (with async image thumbnails).
  - Proportional **Type Breakdown Bar** (toggle **By count** / **By size**) and **Stats** analytics modal.

---

## Search Operators & Shortcuts

| Search Operator | Example |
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
| `Ctrl+Click` | Multi-select files or combine multiple Type filters |
| `Shift+Click` | Range select / Secondary column sort |
| `Alt+←` / `Alt+→` / `Alt+↑` | Back / Forward / Up one folder |
| `F2` / `F5` | Rename / Refresh |
| `Delete` / `Shift+Delete` | Move to Recycle Bin / Permanent delete |
| `Ctrl+Shift+N` | New Folder |

---

## Build from Source

### Prerequisites
- Windows 10 or 11 (x64)
- [Rust](https://rustup.rs/) (MSVC toolchain)
- Visual Studio Build Tools (Desktop development with C++)

### Commands

```bat
cargo test
cargo build --release
target\release\strata-explorer.exe
```

*(Settings are stored locally at `%APPDATA%\strata-explorer\settings.json`.)*

---

## Architecture

```text
src/
├── main.rs         Entry point & native window setup
├── app.rs          GUI, toolbar, filter chips, views, inspector, modals
├── classifier.rs   Important / Non-Important / Risky / System / Related engine
├── file_types.rs   Built-in database of 350+ extensions & Windows Registry fallback
├── magic.rs        Magic-byte header sniffing & spoofed-extension detector
├── transfer.rs     Async buffered Copy/Move/Transfer engine with conflict handling
├── scanner.rs      Parallel directory walker, search parser & natural sort
├── preview.rs      Async image thumbnail & text/hex preview loader
├── win_api.rs      Win32 drives, registry lookup, Explorer/Terminal/Trash helpers
├── model.rs        Core types, sort/filter specs & persistent settings
├── icons.rs        Custom vector category icons
└── theme.rs        Formal Light & Dark palettes
```

---

## Contributing

Contributions, bug reports, new file format definitions, and performance ideas are very welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) to get started.

## License

Licensed under the [MIT License](LICENSE).
