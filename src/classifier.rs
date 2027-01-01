use crate::file_types::FileCategory;
use crate::win_api::FileAttrs;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

/// Primary classification badge shown for every item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SafetyTag {
    Risky,
    System,
    Important,
    Standard,
    NonImportant,
}

impl SafetyTag {
    pub fn label(self) -> &'static str {
        match self {
            SafetyTag::Risky => "Risky",
            SafetyTag::System => "System",
            SafetyTag::Important => "Important",
            SafetyTag::Standard => "Standard",
            SafetyTag::NonImportant => "Non-Imp",
        }
    }

    pub fn importance_rank(self) -> u8 {
        match self {
            SafetyTag::Important => 0,
            SafetyTag::System => 1,
            SafetyTag::Risky => 2,
            SafetyTag::Standard => 3,
            SafetyTag::NonImportant => 4,
        }
    }

    pub fn risk_rank(self) -> u8 {
        match self {
            SafetyTag::Risky => 0,
            SafetyTag::System => 1,
            SafetyTag::Important => 2,
            SafetyTag::Standard => 3,
            SafetyTag::NonImportant => 4,
        }
    }
}

/// Multi-flag classification so a file can be accurately matched under
/// Important, Non-Important, Risky, and System filters simultaneously.
#[derive(Debug, Clone)]
pub struct Classification {
    pub primary: SafetyTag,
    pub is_important: bool,
    pub is_non_important: bool,
    pub is_risky: bool,
    pub is_system: bool,
    pub risk_score: u8, // 0 = safe, 1 = caution, 2 = elevated, 3 = high risk
    pub reason: String,
}

impl Default for Classification {
    fn default() -> Self {
        Self {
            primary: SafetyTag::Standard,
            is_important: false,
            is_non_important: false,
            is_risky: false,
            is_system: false,
            risk_score: 0,
            reason: "Regular file".to_string(),
        }
    }
}

const RISKY_EXEC_EXTS: &[&str] = &[
    "exe", "msi", "msix", "msixbundle", "appx", "appxbundle", "msp", "mst", "com", "scr", "pif",
    "hta", "cpl", "msc", "bat", "cmd", "ps1", "psm1", "psd1", "vbs", "vbe", "js", "jse", "wsf",
    "wsh", "reg", "lnk", "url", "gadget", "jar", "apk", "sh", "run", "appimage", "inf",
];

const MACRO_OFFICE_EXTS: &[&str] = &[
    "docm", "dotm", "xlsm", "xltm", "xlam", "pptm", "potm", "ppsm",
];

const DECOY_EXTS: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "rtf", "jpg", "jpeg", "png", "gif",
    "webp", "mp4", "mp3", "zip", "rar",
];

const SYSTEM_EXTS: &[&str] = &[
    "dll", "sys", "drv", "ocx", "ax", "tlb", "mui", "cat", "evtx", "evt", "wer", "pf", "ntx",
    "etl", "mum", "sdb", "nls", "winmd", "pri", "efi", "hiv", "vxd",
];

const SYSTEM_FILENAMES: &[&str] = &[
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
    "bootmgr",
    "ntuser.dat",
    "usrclass.dat",
    "desktop.ini",
    "thumbs.db",
    ".ds_store",
    "iconcache.db",
];

const TEMP_JUNK_EXTS: &[&str] = &[
    "tmp", "temp", "bak", "old", "orig", "swp", "swo", "swn", "cache", "crdownload", "opdownload",
    "part", "partial", "download", "!ut", "!qb", "bc!", "aria2", "lck", "pid", "log", "logs", "out",
    "err", "trace", "dmp", "mdmp", "hdmp", "pyc", "pyo", "o", "thm", "db-wal", "db-shm",
    "sqlite-wal", "sqlite-shm", "ds_store",
];

const IMPORTANT_KEYWORDS: &[&str] = &[
    "invoice", "receipt", "contract", "agreement", "resume", "passport", "license", "licence",
    "tax", "bank", "statement", "certificate", "report", "thesis", "budget", "payroll", "backup",
    "secret", "password", "credential", "aadhaar", "pan", "offer", "salary", "medical", "policy",
    "insurance", "deed", "final", "master", "important", "visa", "ticket", "booking", "bill",
];

const NON_IMPORTANT_KEYWORDS: &[&str] = &[
    "temp", "tmp", "cache", "trash", "junk", "untitled", "draft_old", "backup_old", "thumb",
    "thumbs", "debug", "crash", "sample", "test_output",
];

/// Fast pure-memory classification for a file or folder.
pub fn classify_safety(
    path: &Path,
    name_lower: &str,
    ext: &str,
    category: FileCategory,
    is_dir: bool,
    size: u64,
    attrs: FileAttrs,
    magic_mismatch: bool,
) -> Classification {
    let mut is_system = false;
    let mut is_risky = false;
    let mut is_important = false;
    let mut is_non_important = false;
    let mut risk_score = 0u8;
    let mut reasons: Vec<&'static str> = Vec::with_capacity(3);

    // 1. Check OS / System location & attributes
    let path_lower = path.to_string_lossy().to_ascii_lowercase();
    let in_sys_dir = path_lower.contains("\\windows\\")
        || path_lower.contains("\\system32\\")
        || path_lower.contains("\\syswow64\\")
        || path_lower.contains("\\system volume information")
        || path_lower.contains("\\$recycle.bin")
        || path_lower.contains("\\winsxs\\")
        || path_lower.contains("\\program files\\")
        || path_lower.contains("\\program files (x86)\\")
        || path_lower.contains("\\programdata\\")
        || path_lower.contains("\\config.msi\\")
        || path_lower.contains("\\$windows.~bt\\")
        || path_lower.contains("\\$windows.~ws\\")
        || path_lower.contains("\\msocache\\")
        || path_lower.contains("\\appdata\\local\\packages\\")
        || path_lower.contains("\\appdata\\local\\microsoft\\windows\\")
        || path_lower.starts_with("c:\\recovery")
        || path_lower.starts_with("c:\\boot\\")
        || path_lower.starts_with("c:\\perflogs\\");

    if attrs.system {
        is_system = true;
        reasons.push("Protected Windows system attribute");
    }
    if SYSTEM_FILENAMES.contains(&name_lower) {
        is_system = true;
        reasons.push("Windows OS / shell file");
    }
    if !is_dir && SYSTEM_EXTS.contains(&ext) {
        is_system = true;
        risk_score = risk_score.max(1);
        reasons.push("Windows library, driver, or system binary");
    }
    if in_sys_dir {
        is_system = true;
        if reasons.is_empty() {
            reasons.push("Located inside a Windows system/program directory");
        }
    }

    // 2. Check Risky indicators (double extension, spoofed header, executable/script, macro doc)
    if !is_dir {
        if magic_mismatch {
            is_risky = true;
            risk_score = 3;
            reasons.push("File content header does not match extension");
        }
        if has_double_extension(name_lower, ext) {
            is_risky = true;
            risk_score = 3;
            reasons.push("Suspicious double extension (disguised executable/script)");
        }
        if RISKY_EXEC_EXTS.contains(&ext) {
            is_risky = true;
            risk_score = risk_score.max(if matches!(ext, "exe" | "bat" | "cmd" | "ps1" | "vbs" | "hta" | "scr" | "pif" | "reg") {
                2
            } else {
                1
            });
            reasons.push("Executable, installer, shortcut, or script file");
        } else if MACRO_OFFICE_EXTS.contains(&ext) {
            is_risky = true;
            risk_score = risk_score.max(2);
            reasons.push("Macro-enabled Office document (can run scripts)");
        }
    }

    // 3. Check Non-Important / Disposable / Clutter indicators
    if !is_dir {
        if name_lower.starts_with("~$") {
            is_non_important = true;
            reasons.push("Office temporary lock file");
        } else if matches!(name_lower, "thumbs.db" | "desktop.ini" | ".ds_store" | "ehthumbs.db") {
            is_non_important = true;
            reasons.push("OS thumbnail / folder metadata file");
        } else if TEMP_JUNK_EXTS.contains(&ext) || category == FileCategory::SystemTemp {
            is_non_important = true;
            reasons.push("Temporary, log, cache, backup, or partial download");
        } else if size == 0 && !is_system {
            is_non_important = true;
            reasons.push("Empty file (0 bytes)");
        } else if NON_IMPORTANT_KEYWORDS.iter().any(|k| name_has_token(name_lower, k)) {
            is_non_important = true;
            reasons.push("Filename suggests temporary or sample file");
        }
    } else if matches!(name_lower, "__pycache__" | "node_modules" | ".cache" | "temp" | "tmp" | "logs" | "cache" | "crashdumps") {
        is_non_important = true;
        reasons.push("Cache, temporary, or generated dependency folder");
    }

    // 4. Check Important indicators
    if !is_non_important {
        if is_dir {
            if matches!(
                name_lower,
                "documents" | "desktop" | "downloads" | "pictures" | "videos" | "music" | "projects"
                    | "work" | "finance" | "taxes" | "legal" | "backup" | "backups" | "src" | "docs"
            ) {
                is_important = true;
                reasons.push("Key user or project folder");
            }
        } else {
            let important_cat = matches!(
                category,
                FileCategory::Pdf
                    | FileCategory::Document
                    | FileCategory::Spreadsheet
                    | FileCategory::Presentation
                    | FileCategory::Ebook
                    | FileCategory::Model3dCad
            ) || matches!(
                ext,
                "sqlite" | "sqlite3" | "db" | "accdb" | "mdb" | "kdbx" | "pem" | "pfx" | "p12"
                    | "key" | "crt" | "cer" | "gpg" | "pgp" | "safetensors" | "gguf" | "onnx"
            );

            if important_cat && !MACRO_OFFICE_EXTS.contains(&ext) {
                is_important = true;
                if reasons.is_empty() {
                    reasons.push("Work document, database, key, or core asset");
                }
            } else if category == FileCategory::Code && !matches!(ext, "pyc" | "pyo" | "o" | "obj" | "class" | "pdb") {
                is_important = true;
                if reasons.is_empty() {
                    reasons.push("Source code or project file");
                }
            }

            if IMPORTANT_KEYWORDS.iter().any(|k| name_has_token(name_lower, k)) {
                is_important = true;
                reasons.push("Filename indicates important record");
            }
        }
    }

    // Determine primary formal badge (highest-signal priority)
    let primary = if is_risky && risk_score >= 2 {
        SafetyTag::Risky
    } else if is_system {
        SafetyTag::System
    } else if is_risky {
        SafetyTag::Risky
    } else if is_important {
        SafetyTag::Important
    } else if is_non_important {
        SafetyTag::NonImportant
    } else {
        SafetyTag::Standard
    };

    let reason = if reasons.is_empty() {
        "Regular file".to_string()
    } else {
        reasons.join(" · ")
    };

    Classification {
        primary,
        is_important,
        is_non_important,
        is_risky,
        is_system,
        risk_score,
        reason,
    }
}

/// Detect classic disguised double extensions like `invoice.pdf.exe` or `photo.jpg.bat`.
fn has_double_extension(name_lower: &str, final_ext: &str) -> bool {
    if !RISKY_EXEC_EXTS.contains(&final_ext) {
        return false;
    }
    let Some(stem) = name_lower.strip_suffix(&format!(".{final_ext}")) else {
        return false;
    };
    let stem = stem.trim_end();
    if let Some(dot) = stem.rfind('.') {
        let prev = &stem[dot + 1..];
        return DECOY_EXTS.contains(&prev);
    }
    false
}

fn name_has_token(name_lower: &str, kw: &str) -> bool {
    if let Some(pos) = name_lower.find(kw) {
        let before_ok = pos == 0 || !name_lower.as_bytes()[pos - 1].is_ascii_alphanumeric();
        let end = pos + kw.len();
        let after_ok = end == name_lower.len() || !name_lower.as_bytes()[end].is_ascii_alphanumeric();
        return before_ok && after_ok;
    }
    false
}

// ── Related / Non-Related Matching ──────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RelatedMode {
    #[default]
    Smart,
    SameTopic,
    SameExtension,
    SameCategory,
}

impl RelatedMode {
    pub const ALL: [RelatedMode; 4] = [
        Self::Smart,
        Self::SameTopic,
        Self::SameExtension,
        Self::SameCategory,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Smart => "Smart (Topic + Type)",
            Self::SameTopic => "Same Name / Topic",
            Self::SameExtension => "Same Extension",
            Self::SameCategory => "Same Category",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RelatedReference {
    pub tokens: HashSet<String>,
    pub exts: HashSet<String>,
    pub categories: HashSet<FileCategory>,
    pub label: String,
}

const STOP_TOKENS: &[&str] = &[
    "the", "and", "for", "with", "from", "new", "old", "copy", "file", "img", "dsc", "vid", "doc",
    "pdf", "final", "draft", "edit", "edited", "scan", "screenshot", "whatsapp", "image", "video",
    "download", "temp", "part", "version", "ver", "rev", "bak",
];

pub fn tokenize_stem(name_lower: &str, ext: &str) -> HashSet<String> {
    let stem = if !ext.is_empty() {
        name_lower.strip_suffix(&format!(".{ext}")).unwrap_or(name_lower)
    } else {
        name_lower
    };
    stem.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 3 && !STOP_TOKENS.contains(t) && !t.chars().all(|c| c.is_ascii_digit()))
        .map(|t| t.to_string())
        .collect()
}

pub fn category_family(cat: FileCategory) -> u8 {
    match cat {
        FileCategory::Pdf | FileCategory::Document | FileCategory::Spreadsheet | FileCategory::Presentation | FileCategory::Ebook => 1,
        FileCategory::Code | FileCategory::DataConfig => 2,
        FileCategory::Image => 3,
        FileCategory::Video | FileCategory::Audio => 4,
        FileCategory::Archive | FileCategory::DiskImage => 5,
        FileCategory::Program => 6,
        FileCategory::Font => 7,
        FileCategory::Model3dCad => 8,
        FileCategory::Folder => 9,
        FileCategory::SystemTemp | FileCategory::Other => 10,
    }
}

pub fn is_related(
    reference: &RelatedReference,
    name_lower: &str,
    ext: &str,
    cat: FileCategory,
    mode: RelatedMode,
) -> bool {
    if reference.categories.is_empty() && reference.exts.is_empty() && reference.tokens.is_empty() {
        return false;
    }

    let same_ext = !ext.is_empty() && reference.exts.contains(ext);
    let same_cat = reference.categories.contains(&cat);
    let same_family = reference
        .categories
        .iter()
        .any(|&rc| category_family(rc) == category_family(cat) && category_family(cat) <= 5);
    let topic_match = if reference.tokens.is_empty() {
        false
    } else {
        has_shared_token(&reference.tokens, name_lower, ext)
    };

    match mode {
        RelatedMode::Smart => topic_match || same_ext || same_cat || same_family,
        RelatedMode::SameTopic => topic_match,
        RelatedMode::SameExtension => same_ext,
        RelatedMode::SameCategory => same_cat,
    }
}

/// Zero-allocation stem token overlap check for high-speed filtering of 100k+ files.
fn has_shared_token(ref_tokens: &HashSet<String>, name_lower: &str, ext: &str) -> bool {
    let stem = if !ext.is_empty() && name_lower.len() > ext.len() + 1 {
        &name_lower[..name_lower.len() - ext.len() - 1]
    } else {
        name_lower
    };
    stem.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 3 && !STOP_TOKENS.contains(t) && !t.chars().all(|c| c.is_ascii_digit()))
        .any(|t| ref_tokens.contains(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_risky_system_important_and_non_important() {
        let normal = FileAttrs::default();

        // Double extension spoofed executable
        let c1 = classify_safety(
            Path::new("C:\\Users\\test\\Downloads\\invoice.pdf.exe"),
            "invoice.pdf.exe",
            "exe",
            FileCategory::Program,
            false,
            120_000,
            normal,
            false,
        );
        assert!(c1.is_risky);
        assert_eq!(c1.primary, SafetyTag::Risky);
        assert_eq!(c1.risk_score, 3);

        // Windows system file
        let c2 = classify_safety(
            Path::new("C:\\Windows\\System32\\kernel32.dll"),
            "kernel32.dll",
            "dll",
            FileCategory::Program,
            false,
            800_000,
            normal,
            false,
        );
        assert!(c2.is_system);
        assert_eq!(c2.primary, SafetyTag::System);

        // Important PDF invoice
        let c3 = classify_safety(
            Path::new("C:\\Users\\test\\Documents\\tax_invoice_2026.pdf"),
            "tax_invoice_2026.pdf",
            "pdf",
            FileCategory::Pdf,
            false,
            45_000,
            normal,
            false,
        );
        assert!(c3.is_important);
        assert_eq!(c3.primary, SafetyTag::Important);

        // Non-important partial download / temp
        let c4 = classify_safety(
            Path::new("C:\\Users\\test\\Downloads\\video.crdownload"),
            "video.crdownload",
            "crdownload",
            FileCategory::SystemTemp,
            false,
            1024,
            normal,
            false,
        );
        assert!(c4.is_non_important);
        assert_eq!(c4.primary, SafetyTag::NonImportant);
    }

    #[test]
    fn matches_related_and_non_related_files() {
        let mut r = RelatedReference::default();
        r.tokens = tokenize_stem("quarterly_budget_2026.xlsx", "xlsx");
        r.exts.insert("xlsx".into());
        r.categories.insert(FileCategory::Spreadsheet);

        // Same topic + office family
        assert!(is_related(&r, "quarterly_summary.pdf", "pdf", FileCategory::Pdf, RelatedMode::Smart));
        assert!(is_related(&r, "quarterly_notes.docx", "docx", FileCategory::Document, RelatedMode::SameTopic));
        // Unrelated video
        assert!(!is_related(&r, "vacation_beach.mp4", "mp4", FileCategory::Video, RelatedMode::Smart));
    }
}
