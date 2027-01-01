use crate::classifier::{Classification, RelatedMode, RelatedReference};
use crate::file_types::FileCategory;
use crate::transfer::ConflictPolicy;
use crate::win_api::FileAttrs;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub name_lower: String,
    pub rel_parent: String,
    pub rel_parent_lower: String,
    pub ext: String,
    pub is_dir: bool,
    pub size: u64,
    pub dir_size: Option<u64>,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub category: FileCategory,
    pub description: String,
    pub description_lower: String,
    pub mime: String,
    pub magic_label: Option<String>,
    pub magic_mismatch: bool,
    pub attrs: FileAttrs,
    pub safety: Classification,
    pub restore_target: Option<PathBuf>,
}

impl FileEntry {
    pub fn display_size(&self) -> Option<u64> {
        if self.is_dir {
            self.dir_size
        } else {
            Some(self.size)
        }
    }

    pub fn effective_size(&self) -> u64 {
        if self.is_dir {
            self.dir_size.unwrap_or(0)
        } else {
            self.size
        }
    }
}

#[derive(Debug, Clone)]
pub struct DriveInfo {
    pub path: PathBuf,
    pub letter: char,
    pub label: String,
    pub fs: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

impl DriveInfo {
    pub fn used_fraction(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            let used = self.total_bytes.saturating_sub(self.free_bytes);
            (used as f64 / self.total_bytes as f64) as f32
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortColumn {
    Name,
    Importance,
    Risk,
    Category,
    Extension,
    Size,
    Modified,
    Created,
    Path,
}

impl SortColumn {
    pub const ALL: [SortColumn; 9] = [
        Self::Name,
        Self::Importance,
        Self::Risk,
        Self::Category,
        Self::Extension,
        Self::Size,
        Self::Modified,
        Self::Created,
        Self::Path,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SortColumn::Name => "Name",
            SortColumn::Importance => "Importance",
            SortColumn::Risk => "Risk Level",
            SortColumn::Category => "Type",
            SortColumn::Extension => "Extension",
            SortColumn::Size => "Size",
            SortColumn::Modified => "Modified",
            SortColumn::Created => "Created",
            SortColumn::Path => "Folder",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortSpec {
    pub primary: SortColumn,
    pub primary_asc: bool,
    pub secondary: Option<(SortColumn, bool)>,
    pub folders_first: bool,
}

impl Default for SortSpec {
    fn default() -> Self {
        Self {
            primary: SortColumn::Name,
            primary_asc: true,
            secondary: None,
            folders_first: true,
        }
    }
}

impl SortSpec {
    pub fn toggle_column(&mut self, col: SortColumn, multi: bool) {
        if multi && self.primary != col {
            self.secondary = Some((
                col,
                !matches!(col, SortColumn::Size | SortColumn::Modified | SortColumn::Created | SortColumn::Risk),
            ));
            return;
        }
        if self.primary == col {
            self.primary_asc = !self.primary_asc;
        } else {
            self.primary = col;
            self.primary_asc = !matches!(col, SortColumn::Size | SortColumn::Modified | SortColumn::Created | SortColumn::Risk);
        }
    }

    pub fn preset_type_size(&mut self) {
        self.primary = SortColumn::Category;
        self.primary_asc = true;
        self.secondary = Some((SortColumn::Size, false));
    }

    pub fn preset_type_name(&mut self) {
        self.primary = SortColumn::Category;
        self.primary_asc = true;
        self.secondary = Some((SortColumn::Name, true));
    }

    pub fn preset_important_first(&mut self) {
        self.primary = SortColumn::Importance;
        self.primary_asc = true;
        self.secondary = Some((SortColumn::Modified, false));
    }

    pub fn preset_risky_first(&mut self) {
        self.primary = SortColumn::Risk;
        self.primary_asc = false;
        self.secondary = Some((SortColumn::Name, true));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewMode {
    Details,
    Grouped,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GroupBy {
    #[default]
    Category,
    Status,
    Extension,
}

impl GroupBy {
    pub const ALL: [GroupBy; 3] = [Self::Category, Self::Status, Self::Extension];

    pub fn label(self) -> &'static str {
        match self {
            Self::Category => "File Type",
            Self::Status => "Importance / Risk",
            Self::Extension => "Extension",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BreakdownMetric {
    #[default]
    Count,
    Size,
}

/// Primary formal quick-filter for importance, non-system backup, relatedness, risk, and system files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum SafetyFilter {
    #[default]
    All,
    NonSystem,
    BackupReady,
    Important,
    Standard,
    NonImportant,
    Related,
    NonRelated,
    Risky,
    System,
}

impl SafetyFilter {
    pub const ALL: [SafetyFilter; 10] = [
        Self::All,
        Self::NonSystem,
        Self::BackupReady,
        Self::Important,
        Self::Standard,
        Self::NonImportant,
        Self::Related,
        Self::NonRelated,
        Self::Risky,
        Self::System,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::NonSystem => "Non-System",
            Self::BackupReady => "My Backup",
            Self::Important => "Important",
            Self::Standard => "Standard",
            Self::NonImportant => "Non-Important",
            Self::Related => "Related",
            Self::NonRelated => "Non-Related",
            Self::Risky => "Risky",
            Self::System => "System Files",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SafetyCounts {
    pub non_system: usize,
    pub backup_ready: usize,
    pub important: usize,
    pub standard: usize,
    pub non_important: usize,
    pub related: usize,
    pub non_related: usize,
    pub risky: usize,
    pub system: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SizeFilter {
    #[default]
    Any,
    Empty,
    Tiny,   // < 100 KB
    Small,  // 100 KB – 10 MB
    Medium, // 10 MB – 100 MB
    Large,  // 100 MB – 1 GB
    Huge,   // > 1 GB
}

impl SizeFilter {
    pub const ALL: [SizeFilter; 7] = [
        Self::Any,
        Self::Empty,
        Self::Tiny,
        Self::Small,
        Self::Medium,
        Self::Large,
        Self::Huge,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any size",
            Self::Empty => "Empty (0 B)",
            Self::Tiny => "< 100 KB",
            Self::Small => "100 KB – 10 MB",
            Self::Medium => "10 – 100 MB",
            Self::Large => "100 MB – 1 GB",
            Self::Huge => "> 1 GB",
        }
    }

    pub fn matches(self, size: u64, is_dir: bool) -> bool {
        if self == Self::Any {
            return true;
        }
        if is_dir {
            return false;
        }
        const KB: u64 = 1024;
        const MB: u64 = 1024 * 1024;
        const GB: u64 = 1024 * 1024 * 1024;
        match self {
            Self::Any => true,
            Self::Empty => size == 0,
            Self::Tiny => size > 0 && size < 100 * KB,
            Self::Small => size >= 100 * KB && size < 10 * MB,
            Self::Medium => size >= 10 * MB && size < 100 * MB,
            Self::Large => size >= 100 * MB && size < GB,
            Self::Huge => size >= GB,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateFilter {
    #[default]
    Any,
    Today,
    Last7Days,
    Last30Days,
    ThisYear,
}

impl DateFilter {
    pub const ALL: [DateFilter; 5] = [
        Self::Any,
        Self::Today,
        Self::Last7Days,
        Self::Last30Days,
        Self::ThisYear,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any date",
            Self::Today => "Today",
            Self::Last7Days => "Last 7 days",
            Self::Last30Days => "Last 30 days",
            Self::ThisYear => "This year",
        }
    }

    pub fn matches(self, modified: Option<SystemTime>, now: SystemTime) -> bool {
        if self == Self::Any {
            return true;
        }
        let Some(m) = modified else {
            return false;
        };
        let Ok(elapsed) = now.duration_since(m) else {
            return true;
        };
        let secs = elapsed.as_secs();
        match self {
            Self::Any => true,
            Self::Today => secs <= 24 * 3600,
            Self::Last7Days => secs <= 7 * 24 * 3600,
            Self::Last30Days => secs <= 30 * 24 * 3600,
            Self::ThisYear => secs <= 365 * 24 * 3600,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FilterState {
    pub selected_drives: BTreeSet<char>,
    pub selected_safety: BTreeSet<SafetyFilter>,
    pub related_mode: RelatedMode,
    pub related_ref: Option<RelatedReference>,
    pub selected_categories: BTreeSet<FileCategory>,
    pub selected_ext: Option<String>,
    pub search: String,
    pub size_filter: SizeFilter,
    pub date_filter: DateFilter,
    pub only_mismatches: bool,
    pub show_hidden: bool,
}

impl FilterState {
    pub fn is_active(&self) -> bool {
        !self.selected_drives.is_empty()
            || !self.selected_safety.is_empty()
            || !self.selected_categories.is_empty()
            || self.selected_ext.is_some()
            || !self.search.trim().is_empty()
            || self.size_filter != SizeFilter::Any
            || self.date_filter != DateFilter::Any
            || self.only_mismatches
    }

    pub fn clear(&mut self) {
        self.selected_drives.clear();
        self.selected_safety.clear();
        self.selected_categories.clear();
        self.selected_ext = None;
        self.search.clear();
        self.size_filter = SizeFilter::Any;
        self.date_filter = DateFilter::Any;
        self.only_mismatches = false;
    }

    pub fn toggle_drive(&mut self, letter: char) {
        let up = letter.to_ascii_uppercase();
        if !self.selected_drives.remove(&up) {
            self.selected_drives.insert(up);
        }
    }

    pub fn toggle_safety(&mut self, sf: SafetyFilter) {
        if sf == SafetyFilter::All {
            self.selected_safety.clear();
            return;
        }
        if !self.selected_safety.remove(&sf) {
            // Clear direct contradictions so clicking stays intuitive
            match sf {
                SafetyFilter::NonSystem => {
                    self.selected_safety.remove(&SafetyFilter::System);
                }
                SafetyFilter::System => {
                    self.selected_safety.remove(&SafetyFilter::NonSystem);
                    self.selected_safety.remove(&SafetyFilter::BackupReady);
                }
                SafetyFilter::BackupReady => {
                    self.selected_safety.remove(&SafetyFilter::System);
                    self.selected_safety.remove(&SafetyFilter::NonImportant);
                }
                SafetyFilter::NonImportant => {
                    self.selected_safety.remove(&SafetyFilter::BackupReady);
                    self.selected_safety.remove(&SafetyFilter::Important);
                }
                SafetyFilter::Important => {
                    self.selected_safety.remove(&SafetyFilter::NonImportant);
                }
                SafetyFilter::Related => {
                    self.selected_safety.remove(&SafetyFilter::NonRelated);
                }
                SafetyFilter::NonRelated => {
                    self.selected_safety.remove(&SafetyFilter::Related);
                }
                _ => {}
            }
            self.selected_safety.insert(sf);
        }
    }

    pub fn toggle_category(&mut self, cat: FileCategory) {
        if !self.selected_categories.remove(&cat) {
            self.selected_categories.insert(cat);
        }
    }

    /// Build a human-readable summary like `C: / Non-System + Important + Sheets / Docs`.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.selected_drives.is_empty() {
            let d = self
                .selected_drives
                .iter()
                .map(|c| format!("{c}:"))
                .collect::<Vec<_>>()
                .join("/");
            parts.push(d);
        }
        for sf in &self.selected_safety {
            parts.push(sf.label().to_string());
        }
        if !self.selected_categories.is_empty() {
            let cats = self
                .selected_categories
                .iter()
                .map(|c| c.label())
                .collect::<Vec<_>>()
                .join("/");
            parts.push(cats);
        }
        if let Some(ref ext) = self.selected_ext {
            parts.push(format!(".{ext}"));
        }
        if self.size_filter != SizeFilter::Any {
            parts.push(self.size_filter.label().to_string());
        }
        if self.date_filter != DateFilter::Any {
            parts.push(self.date_filter.label().to_string());
        }
        if self.only_mismatches {
            parts.push("Mismatch".to_string());
        }
        parts.join(" + ")
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CategoryCount {
    pub count: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub dark_mode: bool,
    pub view_mode: ViewMode,
    pub group_by: GroupBy,
    pub sort: SortSpec,
    pub show_hidden: bool,
    pub safe_mode: bool,
    pub read_only_mode: bool,
    pub show_inspector: bool,
    pub show_sidebar: bool,
    pub pinned: Vec<PathBuf>,
    pub deep_scan_auto: bool,
    pub thumbnail_size: f32,
    pub conflict_policy: ConflictPolicy,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_mode: false, // Clean formal Light theme by default, instant Dark toggle!
            view_mode: ViewMode::Details,
            group_by: GroupBy::Category,
            sort: SortSpec::default(),
            show_hidden: true, // Show every file across drives, hidden, and system corners!
            safe_mode: true,   // Built-in Safe Guard warns before risky opens or system deletes
            read_only_mode: false,
            show_inspector: true,
            show_sidebar: true,
            pinned: Vec::new(),
            deep_scan_auto: false, // Fast startup & instant folder opening!
            thumbnail_size: 128.0,
            conflict_policy: ConflictPolicy::AutoRename,
        }
    }
}

impl AppSettings {
    fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("strata-explorer").join("settings.json"))
    }

    pub fn load() -> Self {
        let Some(p) = Self::config_path() else {
            return Self::default();
        };
        std::fs::read_to_string(p)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(p) = Self::config_path() else {
            return;
        };
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, json);
        }
    }
}

#[derive(Debug, Clone)]
pub enum ClipboardMode {
    Copy,
    Cut,
}

#[derive(Debug, Clone)]
pub struct FileClipboard {
    pub mode: ClipboardMode,
    pub paths: Vec<PathBuf>,
}
