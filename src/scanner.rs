use crate::classifier::{classify_safety, is_related, SafetyTag};
use crate::file_types::{classify_filename, extract_extension, FileCategory};
use crate::magic::sniff_file;
use crate::model::{
    CategoryCount, DriveInfo, FileEntry, FilterState, SafetyCounts, SafetyFilter, SortColumn,
    SortSpec,
};
use crate::recycle::scan_recycle_bin;
use crate::win_api::attrs_from_raw;
use chrono::{DateTime, Local};
use jwalk::WalkDir;
use rayon::prelude::*;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

pub enum ScanEvent {
    Batch {
        gen: u64,
        entries: Vec<Arc<FileEntry>>,
    },
    Done {
        gen: u64,
        elapsed_ms: u128,
        skipped_dirs: usize,
        error: Option<String>,
    },
    MagicUpdates {
        gen: u64,
        updates: Vec<(PathBuf, FileCategory, String, String, bool)>,
    },
    FolderSize {
        path: PathBuf,
        bytes: u64,
        items: usize,
    },
}

/// Complete precomputed view sent from the single-flight background compute worker.
/// The UI thread NEVER sorts, filters, or aggregates stats directly!
pub struct ViewSnapshot {
    pub gen: u64,
    pub filtered_indices: Vec<usize>,
    pub cat_stats: HashMap<FileCategory, CategoryCount>,
    pub safety_counts: SafetyCounts,
    pub ext_stats: Vec<(String, usize, u64, FileCategory)>,
    pub mismatch_count: usize,
    pub total_visible_bytes: u64,
    pub total_bytes: u64,
}

/// Spawn a fast, memory-bounded, non-blocking directory scan.
/// Skips NTFS reparse points / symlink loops and counts protected folders gracefully.
pub fn spawn_scan(
    gen: u64,
    roots: Vec<PathBuf>,
    recursive: bool,
    deep_magic: bool,
    cancel: Arc<AtomicBool>,
    tx: Sender<ScanEvent>,
    repaint: impl Fn() + Send + Sync + 'static,
) {
    let repaint = Arc::new(repaint);
    std::thread::spawn(move || {
        let start = Instant::now();
        let mut batch: Vec<Arc<FileEntry>> = Vec::with_capacity(1024);
        let mut error = None;
        let mut skipped_dirs = 0usize;
        let magic_limit = if deep_magic { 10_000 } else { 300 };
        let mut magic_candidates: Vec<(PathBuf, String, FileCategory)> = Vec::new();
        let mut last_flush = Instant::now();
        // No hard 300k cap — index every accessible file across all drives!
        let mut count = 0usize;

        for root in &roots {
            if cancel.load(AtomicOrdering::Relaxed) {
                return;
            }
            if recursive {
                let skipped_counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                let sc_clone = skipped_counter.clone();
                let walker = WalkDir::new(root)
                    .skip_hidden(false)
                    .follow_links(false)
                    .process_read_dir(move |_depth, _path, _state, children| {
                        let before = children.len();
                        children.retain(|res| {
                            let Ok(ent) = res else {
                                return false;
                            };
                            if ent.file_type.is_dir() && is_reparse_point_entry(ent) {
                                return false;
                            }
                            true
                        });
                        if children.len() < before {
                            sc_clone.fetch_add(before - children.len(), AtomicOrdering::Relaxed);
                        }
                    });

                for entry_res in walker {
                    if cancel.load(AtomicOrdering::Relaxed) {
                        return;
                    }
                    let Ok(dent) = entry_res else {
                        skipped_dirs += 1;
                        continue;
                    };
                    if dent.depth == 0 {
                        continue;
                    }
                    let path = dent.path();
                    let meta = match dent.metadata() {
                        Ok(m) => m,
                        Err(_) => {
                            skipped_dirs += 1;
                            continue;
                        }
                    };
                    let entry = build_entry(path, root, &meta);
                    // Cap magic_candidates inside scan loop to avoid unbounded RAM growth at 100k+ files!
                    if magic_candidates.len() < magic_limit && should_sniff_magic(&entry, deep_magic)
                    {
                        magic_candidates.push((entry.path.clone(), entry.ext.clone(), entry.category));
                    }
                    batch.push(Arc::new(entry));
                    count += 1;

                    let flush_count = if count > 100_000 { 5000 } else { 2500 };
                    let flush_ms = if count > 100_000 { 260 } else { 180 };
                    if batch.len() >= flush_count || last_flush.elapsed().as_millis() >= flush_ms {
                        let _ = tx.send(ScanEvent::Batch {
                            gen,
                            entries: std::mem::take(&mut batch),
                        });
                        repaint();
                        last_flush = Instant::now();
                    }
                }
                skipped_dirs += skipped_counter.load(AtomicOrdering::Relaxed);
            } else {
                match fs::read_dir(root) {
                    Ok(read_dir) => {
                        for res in read_dir {
                            if cancel.load(AtomicOrdering::Relaxed) {
                                return;
                            }
                            let Ok(dent) = res else {
                                skipped_dirs += 1;
                                continue;
                            };
                            let path = dent.path();
                            let Ok(meta) = dent.metadata() else {
                                skipped_dirs += 1;
                                continue;
                            };
                            let entry = build_entry(path, root, &meta);
                            if magic_candidates.len() < magic_limit
                                && should_sniff_magic(&entry, deep_magic)
                            {
                                magic_candidates.push((
                                    entry.path.clone(),
                                    entry.ext.clone(),
                                    entry.category,
                                ));
                            }
                            batch.push(Arc::new(entry));
                            count += 1;

                            if batch.len() >= 1000 || last_flush.elapsed().as_millis() >= 60 {
                                let _ = tx.send(ScanEvent::Batch {
                                    gen,
                                    entries: std::mem::take(&mut batch),
                                });
                                repaint();
                                last_flush = Instant::now();
                            }
                        }
                    }
                    Err(e) => {
                        error = Some(format!("Cannot access folder (protected or offline): {e}"));
                    }
                }
            }
        }

        if !batch.is_empty() {
            let _ = tx.send(ScanEvent::Batch { gen, entries: batch });
            repaint();
        }

        let _ = tx.send(ScanEvent::Done {
            gen,
            elapsed_ms: start.elapsed().as_millis(),
            skipped_dirs,
            error,
        });
        repaint();

        if !magic_candidates.is_empty() && !cancel.load(AtomicOrdering::Relaxed) {
            let updates: Vec<(PathBuf, FileCategory, String, String, bool)> = magic_candidates
                .par_iter()
                .filter_map(|(path, ext, ext_cat)| {
                    if cancel.load(AtomicOrdering::Relaxed) {
                        return None;
                    }
                    let m = sniff_file(path, ext, *ext_cat)?;
                    Some((
                        path.clone(),
                        m.category,
                        m.label,
                        m.mime.to_string(),
                        m.mismatch,
                    ))
                })
                .collect();

            if !updates.is_empty() && !cancel.load(AtomicOrdering::Relaxed) {
                let _ = tx.send(ScanEvent::MagicUpdates { gen, updates });
                repaint();
            }
        }
    });
}

/// Spawn a non-blocking Recycle Bin scan across every mounted drive.
pub fn spawn_recycle_scan(
    gen: u64,
    drives: Vec<DriveInfo>,
    tx: Sender<ScanEvent>,
    repaint: impl Fn() + Send + Sync + 'static,
) {
    std::thread::spawn(move || {
        let start = Instant::now();
        let (raw_entries, skipped_dirs) = scan_recycle_bin(&drives);
        if !raw_entries.is_empty() {
            let entries: Vec<Arc<FileEntry>> = raw_entries.into_iter().map(Arc::new).collect();
            let _ = tx.send(ScanEvent::Batch { gen, entries });
            repaint();
        }
        let _ = tx.send(ScanEvent::Done {
            gen,
            elapsed_ms: start.elapsed().as_millis(),
            skipped_dirs,
            error: None,
        });
        repaint();
    });
}

/// Compute stats + filter + sort completely OFF the UI thread using cheap `Arc<FileEntry>` pointers!
/// Zero string or PathBuf cloning even at 300,000+ files!
pub fn spawn_view_compute(
    gen: u64,
    entries: Vec<Arc<FileEntry>>,
    filter: FilterState,
    sort: SortSpec,
    tx: Sender<ViewSnapshot>,
    repaint: impl Fn() + Send + Sync + 'static,
) {
    std::thread::spawn(move || {
        let mut stats: HashMap<FileCategory, CategoryCount> = HashMap::new();
        let mut ext_map: HashMap<String, (usize, u64, FileCategory)> = HashMap::new();
        let mut sc = SafetyCounts::default();
        let mut mismatches = 0usize;
        let mut total_bytes = 0u64;

        let rel_ref = filter.related_ref.as_ref();
        let rel_mode = filter.related_mode;

        for e in &entries {
            if !filter.show_hidden && (e.attrs.hidden || e.attrs.system) {
                continue;
            }
            let st = stats.entry(e.category).or_default();
            st.count += 1;
            if !e.is_dir {
                st.bytes = st.bytes.saturating_add(e.size);
                total_bytes = total_bytes.saturating_add(e.size);
                let key = if e.ext.is_empty() {
                    "(no ext)"
                } else {
                    e.ext.as_str()
                };
                if let Some(es) = ext_map.get_mut(key) {
                    es.0 += 1;
                    es.1 = es.1.saturating_add(e.size);
                } else {
                    ext_map.insert(key.to_string(), (1, e.size, e.category));
                }
            }
            if !e.safety.is_system {
                sc.non_system += 1;
                if !e.safety.is_non_important && !e.is_dir {
                    sc.backup_ready += 1;
                }
            }
            if e.safety.is_important {
                sc.important += 1;
            }
            if e.safety.primary == SafetyTag::Standard {
                sc.standard += 1;
            }
            if e.safety.is_non_important {
                sc.non_important += 1;
            }
            if e.safety.is_risky {
                sc.risky += 1;
            }
            if e.safety.is_system {
                sc.system += 1;
            }
            if let Some(r) = rel_ref {
                if is_related(r, &e.name_lower, &e.ext, e.category, rel_mode) {
                    sc.related += 1;
                } else {
                    sc.non_related += 1;
                }
            }
            if e.magic_mismatch {
                mismatches += 1;
            }
        }

        let mut ext_stats: Vec<(String, usize, u64, FileCategory)> = ext_map
            .into_iter()
            .map(|(k, (c, b, cat))| (k, c, b, cat))
            .collect();
        ext_stats.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let filtered_indices = filter_and_sort_arc(&entries, &filter, &sort);
        let total_visible_bytes = filtered_indices
            .iter()
            .map(|&i| entries[i].effective_size())
            .sum();

        let _ = tx.send(ViewSnapshot {
            gen,
            filtered_indices,
            cat_stats: stats,
            safety_counts: sc,
            ext_stats,
            mismatch_count: mismatches,
            total_visible_bytes,
            total_bytes,
        });
        repaint();
    });
}

#[cfg(windows)]
fn is_reparse_point_entry(ent: &jwalk::DirEntry<((), ())>) -> bool {
    use std::os::windows::fs::MetadataExt;
    if let Ok(m) = ent.metadata() {
        return (m.file_attributes() & 0x400) != 0;
    }
    false
}

#[cfg(not(windows))]
fn is_reparse_point_entry(_ent: &jwalk::DirEntry<((), ())>) -> bool {
    false
}

fn should_sniff_magic(entry: &FileEntry, deep_magic: bool) -> bool {
    if entry.is_dir || entry.size == 0 {
        return false;
    }
    if deep_magic {
        return true;
    }
    entry.ext.is_empty()
        || entry.category == FileCategory::Other
        || matches!(entry.ext.as_str(), "tmp" | "temp" | "dat" | "bin" | "part")
}

fn build_entry(path: PathBuf, root: &Path, meta: &fs::Metadata) -> FileEntry {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let name_lower = name.to_ascii_lowercase();
    let is_dir = meta.is_dir();

    let rel_parent = path
        .parent()
        .and_then(|p| p.strip_prefix(root).ok())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let rel_parent_lower = rel_parent.to_ascii_lowercase();

    #[cfg(windows)]
    let attrs = {
        use std::os::windows::fs::MetadataExt;
        attrs_from_raw(meta.file_attributes())
    };
    #[cfg(not(windows))]
    let attrs = {
        let mut a = attrs_from_raw(0);
        if name.starts_with('.') {
            a.hidden = true;
        }
        a
    };

    let (ext, category, description, mime) = if is_dir {
        (
            String::new(),
            FileCategory::Folder,
            "Folder".to_string(),
            "inode/directory".to_string(),
        )
    } else {
        let ext = extract_extension(&name);
        let resolved = classify_filename(&name, &ext);
        (ext, resolved.category, resolved.description, resolved.mime)
    };
    let description_lower = description.to_ascii_lowercase();
    let size = if is_dir { 0 } else { meta.len() };
    let safety = classify_safety(&path, &name_lower, &ext, category, is_dir, size, attrs, false);

    FileEntry {
        path,
        name,
        name_lower,
        rel_parent,
        rel_parent_lower,
        ext,
        is_dir,
        size,
        dir_size: None,
        modified: meta.modified().ok(),
        created: meta.created().ok(),
        accessed: meta.accessed().ok(),
        category,
        description,
        description_lower,
        mime,
        magic_label: None,
        magic_mismatch: false,
        attrs,
        safety,
        restore_target: None,
    }
}

/// Calculate recursive size of a folder safely on a background thread.
pub fn spawn_folder_size(
    path: PathBuf,
    tx: Sender<ScanEvent>,
    repaint: impl Fn() + Send + Sync + 'static,
) {
    std::thread::spawn(move || {
        let mut total_bytes = 0u64;
        let mut items = 0usize;
        for entry in WalkDir::new(&path)
            .skip_hidden(false)
            .follow_links(false)
            .process_read_dir(|_depth, _p, _s, children| {
                children.retain(|r| {
                    r.as_ref()
                        .map(|e| !(e.file_type.is_dir() && is_reparse_point_entry(e)))
                        .unwrap_or(false)
                });
            })
        {
            let Ok(dent) = entry else {
                continue;
            };
            if dent.depth == 0 {
                continue;
            }
            items += 1;
            if let Ok(m) = dent.metadata() {
                if !m.is_dir() {
                    total_bytes = total_bytes.saturating_add(m.len());
                }
            }
        }
        let _ = tx.send(ScanEvent::FolderSize {
            path,
            bytes: total_bytes,
            items,
        });
        repaint();
    });
}

// ── Search & Filter Parsing ─────────────────────────────────────────────────

#[derive(Default)]
struct ParsedQuery {
    text_terms: Vec<String>,
    exts: Vec<String>,
    types: Vec<FileCategory>,
    tags: Vec<SafetyTag>,
    non_system_only: bool,
    backup_only: bool,
    min_size: Option<u64>,
    max_size: Option<u64>,
}

fn parse_query(raw: &str) -> ParsedQuery {
    let mut q = ParsedQuery::default();
    for token in raw.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("ext:") {
            for part in rest.split(',').filter(|s| !s.is_empty()) {
                q.exts.push(part.trim_start_matches('.').to_string());
            }
        } else if let Some(rest) = lower.strip_prefix("type:") {
            for part in rest.split(',') {
                if let Some(cat) = FileCategory::from_alias(part) {
                    q.types.push(cat);
                }
            }
        } else if let Some(rest) = lower.strip_prefix("tag:") {
            for part in rest.split(',') {
                match part {
                    "nonsystem" | "non-system" | "user" => q.non_system_only = true,
                    "backup" | "mybackup" => q.backup_only = true,
                    "important" | "imp" => q.tags.push(SafetyTag::Important),
                    "nonimportant" | "non-imp" | "temp" | "junk" => {
                        q.tags.push(SafetyTag::NonImportant)
                    }
                    "risky" | "risk" | "danger" => q.tags.push(SafetyTag::Risky),
                    "system" | "sys" => q.tags.push(SafetyTag::System),
                    "standard" | "normal" => q.tags.push(SafetyTag::Standard),
                    _ => {}
                }
            }
        } else if let Some(rest) = lower.strip_prefix("size:>") {
            q.min_size = parse_size_literal(rest);
        } else if let Some(rest) = lower.strip_prefix("size:<") {
            q.max_size = parse_size_literal(rest);
        } else if let Some(rest) = lower.strip_prefix("*.") {
            if !rest.is_empty() {
                q.exts.push(rest.to_string());
            }
        } else {
            q.text_terms.push(lower);
        }
    }
    q
}

pub fn parse_size_literal(s: &str) -> Option<u64> {
    let s = s.trim().to_ascii_lowercase();
    let num_end = s
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(s.len());
    let num: f64 = s[..num_end].parse().ok()?;
    let unit = s[num_end..].trim();
    let mult: f64 = match unit {
        "" | "b" => 1.0,
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1024.0 * 1024.0,
        "g" | "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        "t" | "tb" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((num * mult) as u64)
}

pub fn filter_and_sort_arc(
    entries: &[Arc<FileEntry>],
    filter: &FilterState,
    sort: &SortSpec,
) -> Vec<usize> {
    let now = SystemTime::now();
    let query = parse_query(&filter.search);
    let has_query = !filter.search.trim().is_empty();

    let mut indices: Vec<usize> = (0..entries.len())
        .into_par_iter()
        .filter(|&idx| {
            let e = &entries[idx];

            if !filter.show_hidden && (e.attrs.hidden || e.attrs.system) {
                return false;
            }
            if !matches_drive_filter(e, filter) {
                return false;
            }
            if !matches_safety_filter(e, filter) {
                return false;
            }
            if !filter.selected_categories.is_empty()
                && !filter.selected_categories.contains(&e.category)
            {
                return false;
            }
            if let Some(ref ext) = filter.selected_ext {
                if e.ext != *ext {
                    return false;
                }
            }
            if filter.only_mismatches && !e.magic_mismatch {
                return false;
            }
            if !filter.size_filter.matches(e.size, e.is_dir) {
                return false;
            }
            if !filter.date_filter.matches(e.modified, now) {
                return false;
            }
            if has_query {
                if !query.types.is_empty() && !query.types.contains(&e.category) {
                    return false;
                }
                if !query.exts.is_empty() && !query.exts.iter().any(|x| e.ext == *x) {
                    return false;
                }
                if query.non_system_only && e.safety.is_system {
                    return false;
                }
                if query.backup_only && (e.safety.is_system || e.safety.is_non_important || e.is_dir) {
                    return false;
                }
                if !query.tags.is_empty() && !query.tags.contains(&e.safety.primary) {
                    return false;
                }
                if let Some(min_s) = query.min_size {
                    if e.is_dir || e.size <= min_s {
                        return false;
                    }
                }
                if let Some(max_s) = query.max_size {
                    if e.is_dir || e.size >= max_s {
                        return false;
                    }
                }
                for term in &query.text_terms {
                    let hit = e.name_lower.contains(term)
                        || e.ext.contains(term)
                        || e.description_lower.contains(term)
                        || e.rel_parent_lower.contains(term);
                    if !hit {
                        return false;
                    }
                }
            }
            true
        })
        .collect();

    indices.par_sort_unstable_by(|&a, &b| compare_entries(&entries[a], &entries[b], sort));
    indices
}

fn matches_drive_filter(e: &FileEntry, filter: &FilterState) -> bool {
    if filter.selected_drives.is_empty() {
        return true;
    }
    if let Some(first) = e.path.to_string_lossy().chars().next() {
        let up = first.to_ascii_uppercase();
        return filter.selected_drives.contains(&up);
    }
    false
}

fn matches_safety_filter(e: &FileEntry, filter: &FilterState) -> bool {
    // AND across all selected safety flags so e.g. Non-System + Important works naturally!
    for &sf in &filter.selected_safety {
        let ok = match sf {
            SafetyFilter::All => true,
            SafetyFilter::NonSystem => !e.safety.is_system,
            SafetyFilter::BackupReady => !e.safety.is_system && !e.safety.is_non_important && !e.is_dir,
            SafetyFilter::Important => e.safety.is_important,
            SafetyFilter::Standard => e.safety.primary == SafetyTag::Standard,
            SafetyFilter::NonImportant => e.safety.is_non_important,
            SafetyFilter::Risky => e.safety.is_risky,
            SafetyFilter::System => e.safety.is_system,
            SafetyFilter::Related => {
                if let Some(ref r) = filter.related_ref {
                    is_related(r, &e.name_lower, &e.ext, e.category, filter.related_mode)
                } else {
                    true
                }
            }
            SafetyFilter::NonRelated => {
                if let Some(ref r) = filter.related_ref {
                    !is_related(r, &e.name_lower, &e.ext, e.category, filter.related_mode)
                } else {
                    true
                }
            }
        };
        if !ok {
            return false;
        }
    }
    true
}

pub fn compare_entries(a: &FileEntry, b: &FileEntry, sort: &SortSpec) -> Ordering {
    if sort.folders_first {
        match (a.is_dir, b.is_dir) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
    }

    let mut ord = compare_by_column(a, b, sort.primary);
    if !sort.primary_asc {
        ord = ord.reverse();
    }
    if ord != Ordering::Equal {
        return ord;
    }

    if let Some((sec_col, sec_asc)) = sort.secondary {
        let mut sord = compare_by_column(a, b, sec_col);
        if !sec_asc {
            sord = sord.reverse();
        }
        if sord != Ordering::Equal {
            return sord;
        }
    }

    natural_cmp(&a.name_lower, &b.name_lower)
}

fn compare_by_column(a: &FileEntry, b: &FileEntry, col: SortColumn) -> Ordering {
    match col {
        SortColumn::Name => natural_cmp(&a.name_lower, &b.name_lower),
        SortColumn::Importance => a
            .safety
            .primary
            .importance_rank()
            .cmp(&b.safety.primary.importance_rank()),
        SortColumn::Risk => a
            .safety
            .risk_score
            .cmp(&b.safety.risk_score)
            .then_with(|| b.safety.primary.risk_rank().cmp(&a.safety.primary.risk_rank())),
        SortColumn::Category => a
            .category
            .sort_rank()
            .cmp(&b.category.sort_rank())
            .then_with(|| a.ext.cmp(&b.ext)),
        SortColumn::Extension => a.ext.cmp(&b.ext),
        SortColumn::Size => a.effective_size().cmp(&b.effective_size()),
        SortColumn::Modified => a.modified.cmp(&b.modified),
        SortColumn::Created => a.created.cmp(&b.created),
        SortColumn::Path => a.rel_parent_lower.cmp(&b.rel_parent_lower),
    }
}

pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let (mut i, mut j) = (0usize, 0usize);

    while i < ab.len() && j < bb.len() {
        let ca = ab[i];
        let cb = bb[j];
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let ai_start = i;
            while i < ab.len() && ab[i] == b'0' {
                i += 1;
            }
            let bi_start = j;
            while j < bb.len() && bb[j] == b'0' {
                j += 1;
            }
            let a_num_start = i;
            while i < ab.len() && ab[i].is_ascii_digit() {
                i += 1;
            }
            let b_num_start = j;
            while j < bb.len() && bb[j].is_ascii_digit() {
                j += 1;
            }
            let a_digits = i - a_num_start;
            let b_digits = j - b_num_start;
            match a_digits.cmp(&b_digits) {
                Ordering::Equal => match ab[a_num_start..i].cmp(&bb[b_num_start..j]) {
                    Ordering::Equal => {
                        let a_zeros = a_num_start - ai_start;
                        let b_zeros = b_num_start - bi_start;
                        if a_zeros != b_zeros {
                            return a_zeros.cmp(&b_zeros);
                        }
                    }
                    other => return other,
                },
                other => return other,
            }
        } else {
            let la = ca.to_ascii_lowercase();
            let lb = cb.to_ascii_lowercase();
            if la != lb {
                return la.cmp(&lb);
            }
            i += 1;
            j += 1;
        }
    }
    ab.len().cmp(&bb.len())
}

pub fn unique_dest_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    let ext = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();

    for n in 1..10_000 {
        let p = dir.join(format!("{stem} ({n}){ext}"));
        if !p.exists() {
            return p;
        }
    }
    candidate
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else if b < TB {
        format!("{:.2} GB", b / GB)
    } else {
        format!("{:.2} TB", b / TB)
    }
}

pub fn format_speed(bps: f64) -> String {
    if bps <= 0.0 {
        return "—".into();
    }
    format!("{}/s", format_size(bps as u64))
}

pub fn format_datetime(time: Option<SystemTime>) -> String {
    let Some(t) = time else {
        return "—".to_string();
    };
    let dt: DateTime<Local> = t.into();
    dt.format("%Y-%m-%d  %H:%M").to_string()
}

pub fn format_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sorting_orders_numbers_properly() {
        assert_eq!(natural_cmp("file2.png", "file10.png"), Ordering::Less);
        assert_eq!(natural_cmp("chapter 1", "chapter 2"), Ordering::Less);
        assert_eq!(natural_cmp("a100", "a20"), Ordering::Greater);
        assert_eq!(natural_cmp("Doc.pdf", "doc.pdf"), Ordering::Equal);
    }

    #[test]
    fn parses_size_and_query_literals() {
        assert_eq!(parse_size_literal("10mb"), Some(10 * 1024 * 1024));
        assert_eq!(parse_size_literal("2.5kb"), Some((2.5 * 1024.0) as u64));
        let q = parse_query("report type:pdf tag:important ext:pdf size:>1mb");
        assert_eq!(q.text_terms, vec!["report"]);
        assert_eq!(q.types, vec![FileCategory::Pdf]);
        assert_eq!(q.tags, vec![SafetyTag::Important]);
        assert_eq!(q.exts, vec!["pdf"]);
        assert_eq!(q.min_size, Some(1024 * 1024));
    }

    #[test]
    fn formats_sizes_and_counts() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(2048), "2.0 KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_count(1234567), "1,234,567");
    }
}
