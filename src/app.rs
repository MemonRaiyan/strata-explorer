use crate::classifier::{
    classify_safety, tokenize_stem, RelatedMode, RelatedReference, SafetyTag,
};
use crate::file_types::{known_extension_count, FileCategory};
use crate::icons::{category_color, paint_category_icon};
use crate::model::{
    AppSettings, BreakdownMetric, CategoryCount, ClipboardMode, DateFilter, DriveInfo,
    FileClipboard, FileEntry, FilterState, GroupBy, SafetyCounts, SafetyFilter, SizeFilter,
    SortColumn, ViewMode,
};
use crate::preview::{InspectorContent, PreviewManager};
use crate::scanner::{
    format_count, format_datetime, format_size, format_speed, spawn_folder_size,
    spawn_recycle_scan, spawn_scan, spawn_view_compute, ScanEvent, ViewSnapshot,
};
use crate::theme::{apply_theme, Palette};
use crate::transfer::{spawn_transfer, ConflictPolicy, TransferEvent, TransferOp};
use crate::win_api::{
    list_drives, move_to_trash, open_terminal_here, open_with_default, quick_access_folders,
    reveal_in_explorer, system_corner_folders,
};
use eframe::egui::{
    self, Align, Button, CentralPanel, Color32, CornerRadius, Frame, Id, Key, Layout, Margin,
    Order, RichText, ScrollArea, Sense, SidePanel, Stroke, StrokeKind, TopBottomPanel, Ui, Vec2,
};
use egui_extras::{Column, TableBuilder};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrowseScope {
    Folder,
    AllDrives,
    RecycleBin,
}

#[derive(Clone)]
enum Modal {
    NewFolder(String),
    NewFile(String),
    Rename {
        path: PathBuf,
        name: String,
    },
    ConfirmDelete {
        paths: Vec<PathBuf>,
        permanent: bool,
        has_system: bool,
        confirmed_system: bool,
    },
    ConfirmRiskyOpen {
        path: PathBuf,
        name: String,
        reason: String,
        magic: Option<String>,
    },
    Transfer {
        sources: Vec<PathBuf>,
        op: TransferOp,
        dest: String,
        preserve_structure: bool,
    },
    Analytics,
    Help,
}

#[derive(Clone)]
struct ActiveTransfer {
    op: TransferOp,
    current_name: String,
    files_done: usize,
    files_total: usize,
    bytes_done: u64,
    bytes_total: u64,
    speed_bps: f64,
    cancel: Arc<AtomicBool>,
}

pub struct StrataApp {
    settings: AppSettings,
    palette: Palette,

    // Navigation & virtual scopes
    scope: BrowseScope,
    current_dir: PathBuf,
    address_input: String,
    editing_address: bool,
    focus_address: bool,
    focus_search: bool,
    history: Vec<PathBuf>,
    history_pos: usize,
    quick_access: Vec<(String, PathBuf)>,
    system_corners: Vec<(String, PathBuf)>,
    drives: Vec<DriveInfo>,
    drives_tx: Sender<Vec<DriveInfo>>,
    drives_rx: Receiver<Vec<DriveInfo>>,

    // Entries & single-flight async compute pipeline (UI thread NEVER sorts/filters!)
    entries: Vec<Arc<FileEntry>>,
    filtered_indices: Vec<usize>,
    /// Slim hash -> index map (16 B/entry instead of duplicating full PathBufs at 1M+ files!).
    entry_hash_to_idx: HashMap<u64, usize>,
    cat_stats: HashMap<FileCategory, CategoryCount>,
    safety_counts: SafetyCounts,
    ext_stats: Vec<(String, usize, u64, FileCategory)>,
    mismatch_count: usize,
    total_visible_bytes: u64,
    total_bytes: u64,
    skipped_dirs: usize,

    compute_gen: u64,
    compute_tx: Sender<ViewSnapshot>,
    compute_rx: Receiver<ViewSnapshot>,
    compute_in_flight: bool,
    compute_dirty: bool,
    compute_scheduled_at: Option<f64>,
    last_compute_sent_at: f64,

    // Scan state
    scan_gen: u64,
    scan_cancel: Option<Arc<AtomicBool>>,
    scanning: bool,
    scan_elapsed_ms: Option<u128>,
    scan_error: Option<String>,
    scan_tx: Sender<ScanEvent>,
    scan_rx: Receiver<ScanEvent>,
    recursive: bool,
    deep_magic: bool,

    // Async transfer queue
    transfer_tx: Sender<TransferEvent>,
    transfer_rx: Receiver<TransferEvent>,
    active_transfer: Option<ActiveTransfer>,

    // Filters, view, sorting
    filter: FilterState,
    breakdown_metric: BreakdownMetric,
    collapsed_cats: BTreeSet<FileCategory>,
    collapsed_tags: BTreeSet<SafetyTag>,
    collapsed_exts: BTreeSet<String>,

    // Selection & clipboard
    selected: BTreeSet<PathBuf>,
    last_clicked: Option<PathBuf>,
    clipboard: Option<FileClipboard>,

    // Preview & dialogs
    preview: PreviewManager,
    modal: Option<Modal>,
    status_toast: Option<(String, f64, bool)>,
    last_drive_refresh: f64,
}

impl StrataApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = AppSettings::load();
        let palette = apply_theme(&cc.egui_ctx, settings.dark_mode);
        let (scan_tx, scan_rx) = channel();
        let (compute_tx, compute_rx) = channel();
        let (transfer_tx, transfer_rx) = channel();
        let (drives_tx, drives_rx) = channel();

        let start_dir = dirs::download_dir()
            .filter(|p| p.exists())
            .or_else(|| dirs::home_dir().filter(|p| p.exists()))
            .unwrap_or_else(|| PathBuf::from("C:\\"));

        let mut filter = FilterState::default();
        filter.show_hidden = settings.show_hidden;

        let mut app = Self {
            deep_magic: settings.deep_scan_auto,
            settings,
            palette,
            scope: BrowseScope::Folder,
            current_dir: start_dir.clone(),
            address_input: start_dir.to_string_lossy().into_owned(),
            editing_address: false,
            focus_address: false,
            focus_search: false,
            history: vec![start_dir.clone()],
            history_pos: 0,
            quick_access: quick_access_folders(),
            system_corners: system_corner_folders(),
            drives: Vec::new(),
            drives_tx,
            drives_rx,
            entries: Vec::new(),
            filtered_indices: Vec::new(),
            entry_hash_to_idx: HashMap::new(),
            cat_stats: HashMap::new(),
            safety_counts: SafetyCounts::default(),
            ext_stats: Vec::new(),
            mismatch_count: 0,
            total_visible_bytes: 0,
            total_bytes: 0,
            skipped_dirs: 0,
            compute_gen: 0,
            compute_tx,
            compute_rx,
            compute_in_flight: false,
            compute_dirty: false,
            compute_scheduled_at: None,
            last_compute_sent_at: -10.0,
            scan_gen: 0,
            scan_cancel: None,
            scanning: false,
            scan_elapsed_ms: None,
            scan_error: None,
            scan_tx,
            scan_rx,
            recursive: false,
            transfer_tx,
            transfer_rx,
            active_transfer: None,
            filter,
            breakdown_metric: BreakdownMetric::Count,
            collapsed_cats: BTreeSet::new(),
            collapsed_tags: BTreeSet::new(),
            collapsed_exts: BTreeSet::new(),
            selected: BTreeSet::new(),
            last_clicked: None,
            clipboard: None,
            preview: PreviewManager::new(),
            modal: None,
            status_toast: None,
            last_drive_refresh: 0.0,
        };

        app.refresh_drives_async(&cc.egui_ctx);
        app.start_scan(&cc.egui_ctx);
        app
    }

    fn refresh_drives_async(&self, ctx: &egui::Context) {
        let tx = self.drives_tx.clone();
        let ctx_c = ctx.clone();
        std::thread::spawn(move || {
            let drives = list_drives();
            let _ = tx.send(drives);
            ctx_c.request_repaint();
        });
    }

    fn stop_scan(&mut self) {
        if let Some(old) = self.scan_cancel.take() {
            old.store(true, Ordering::Relaxed);
        }
        self.scanning = false;
    }

    fn schedule_compute(&mut self, ctx: &egui::Context, delay_secs: f64) {
        self.compute_dirty = true;
        let now = ctx.input(|i| i.time);
        let due = now + delay_secs;
        self.compute_scheduled_at = Some(match self.compute_scheduled_at {
            Some(existing) => existing.min(due),
            None => due,
        });
        ctx.request_repaint_after(std::time::Duration::from_millis((delay_secs * 1000.0) as u64 + 10));
    }

    /// Strict single-flight dispatch: NEVER spawns overlapping compute threads or piles up RAM!
    fn dispatch_compute_now(&mut self, ctx: &egui::Context) {
        if self.compute_in_flight {
            self.compute_dirty = true;
            return;
        }
        self.compute_scheduled_at = None;
        self.compute_dirty = false;
        self.compute_gen += 1;
        let gen = self.compute_gen;
        self.compute_in_flight = true;
        self.last_compute_sent_at = ctx.input(|i| i.time);

        // Cheap 8-byte Arc pointer snapshot (0.8 MB for 100,000 files instead of 70 MB clone!)
        let snapshot: Vec<Arc<FileEntry>> = self.entries.iter().cloned().collect();
        let filter = self.filter.clone();
        let sort = self.settings.sort;
        let tx = self.compute_tx.clone();
        let ctx_c = ctx.clone();
        spawn_view_compute(gen, snapshot, filter, sort, tx, move || {
            ctx_c.request_repaint()
        });
    }

    fn find_entry_idx(&self, path: &Path) -> Option<usize> {
        let h = hash_path(path);
        if let Some(&idx) = self.entry_hash_to_idx.get(&h) {
            if let Some(e) = self.entries.get(idx) {
                if e.path == path {
                    return Some(idx);
                }
            }
        }
        // Fallback if hash ever collided
        self.entries.iter().position(|e| e.path == path)
    }

    fn reset_view_buffers(&mut self) {
        self.entries.clear();
        self.filtered_indices.clear();
        self.entry_hash_to_idx.clear();
        self.cat_stats.clear();
        self.safety_counts = SafetyCounts::default();
        self.ext_stats.clear();
        self.mismatch_count = 0;
        self.total_bytes = 0;
        self.total_visible_bytes = 0;
        self.skipped_dirs = 0;
        self.compute_gen += 1;
        self.compute_in_flight = false;
        self.compute_dirty = false;
        self.compute_scheduled_at = None;
        self.scan_elapsed_ms = None;
        self.scan_error = None;
        self.selected.clear();
        self.last_clicked = None;
        self.preview.clear_thumbs();
        self.preview.clear_preview();
    }

    fn navigate_to(&mut self, ctx: &egui::Context, path: PathBuf, push_history: bool) {
        if !path.exists() || !path.is_dir() {
            self.toast(ctx, format!("Folder unavailable: {}", path.display()), true);
            return;
        }
        let clean = strip_verbatim(&path);
        if push_history {
            if self.history_pos + 1 < self.history.len() {
                self.history.truncate(self.history_pos + 1);
            }
            if self.history.last() != Some(&clean) {
                self.history.push(clean.clone());
                self.history_pos = self.history.len() - 1;
            }
        }
        self.scope = BrowseScope::Folder;
        self.current_dir = clean.clone();
        self.address_input = clean.to_string_lossy().into_owned();
        self.editing_address = false;
        self.filter.selected_ext = None;
        self.filter.selected_safety.remove(&SafetyFilter::Related);
        self.filter.selected_safety.remove(&SafetyFilter::NonRelated);
        self.filter.related_ref = None;
        self.start_scan(ctx);
    }

    fn open_all_drives(&mut self, ctx: &egui::Context) {
        self.stop_scan();
        self.scope = BrowseScope::AllDrives;
        self.recursive = true;
        self.editing_address = false;
        self.address_input = "All Drives (Every Corner)".into();
        self.scan_gen += 1;
        let gen = self.scan_gen;
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = Some(cancel.clone());
        self.reset_view_buffers();
        self.scanning = true;

        let roots: Vec<PathBuf> = if self.drives.is_empty() {
            vec![PathBuf::from("C:\\")]
        } else {
            self.drives.iter().map(|d| d.path.clone()).collect()
        };
        let ctx_c = ctx.clone();
        spawn_scan(
            gen,
            roots,
            true,
            self.deep_magic,
            cancel,
            self.scan_tx.clone(),
            move || ctx_c.request_repaint(),
        );
    }

    fn open_recycle_bin(&mut self, ctx: &egui::Context) {
        self.stop_scan();
        self.scope = BrowseScope::RecycleBin;
        self.editing_address = false;
        self.address_input = "Recycle Bin (All Drives)".into();
        self.scan_gen += 1;
        let gen = self.scan_gen;
        self.reset_view_buffers();
        self.scanning = true;

        let drives = if self.drives.is_empty() {
            list_drives()
        } else {
            self.drives.clone()
        };
        let ctx_c = ctx.clone();
        spawn_recycle_scan(gen, drives, self.scan_tx.clone(), move || {
            ctx_c.request_repaint()
        });
    }

    fn go_back(&mut self, ctx: &egui::Context) {
        if self.history_pos > 0 {
            self.history_pos -= 1;
            let p = self.history[self.history_pos].clone();
            self.navigate_to(ctx, p, false);
        }
    }

    fn go_forward(&mut self, ctx: &egui::Context) {
        if self.history_pos + 1 < self.history.len() {
            self.history_pos += 1;
            let p = self.history[self.history_pos].clone();
            self.navigate_to(ctx, p, false);
        }
    }

    fn go_up(&mut self, ctx: &egui::Context) {
        if self.scope != BrowseScope::Folder {
            let p = self.current_dir.clone();
            self.navigate_to(ctx, p, false);
            return;
        }
        if let Some(parent) = self.current_dir.parent() {
            let p = parent.to_path_buf();
            self.navigate_to(ctx, p, true);
        }
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        match self.scope {
            BrowseScope::AllDrives => {
                self.open_all_drives(ctx);
                return;
            }
            BrowseScope::RecycleBin => {
                self.open_recycle_bin(ctx);
                return;
            }
            BrowseScope::Folder => {}
        }
        self.stop_scan();
        self.scan_gen += 1;
        let gen = self.scan_gen;
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = Some(cancel.clone());
        self.reset_view_buffers();
        self.scanning = true;

        let ctx_clone = ctx.clone();
        spawn_scan(
            gen,
            vec![self.current_dir.clone()],
            self.recursive,
            self.deep_magic,
            cancel,
            self.scan_tx.clone(),
            move || ctx_clone.request_repaint(),
        );
    }

    fn guard_read_only(&mut self, ctx: &egui::Context) -> bool {
        if self.settings.read_only_mode {
            self.toast(
                ctx,
                "Read-Only mode is ON — turn it off in the toolbar to make changes.".into(),
                true,
            );
            return true;
        }
        false
    }

    fn request_delete(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>, permanent: bool) {
        if paths.is_empty() || self.guard_read_only(ctx) {
            return;
        }
        let has_system = paths.iter().any(|p| {
            self.find_entry_idx(p)
                .map(|i| self.entries[i].safety.is_system)
                .unwrap_or(false)
        });
        let force_perm = permanent || self.scope == BrowseScope::RecycleBin;
        self.modal = Some(Modal::ConfirmDelete {
            paths,
            permanent: force_perm,
            has_system,
            confirmed_system: !has_system,
        });
    }

    fn start_transfer(
        &mut self,
        ctx: &egui::Context,
        op: TransferOp,
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
        preserve_structure: bool,
    ) {
        if sources.is_empty() || self.guard_read_only(ctx) {
            return;
        }
        if self.active_transfer.is_some() {
            self.toast(ctx, "A transfer is already running — wait or cancel it first.".into(), true);
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_transfer = Some(ActiveTransfer {
            op,
            current_name: "Preparing...".into(),
            files_done: 0,
            files_total: sources.len(),
            bytes_done: 0,
            bytes_total: 0,
            speed_bps: 0.0,
            cancel: cancel.clone(),
        });

        let ctx_c = ctx.clone();
        spawn_transfer(
            op,
            sources,
            dest_dir,
            self.settings.conflict_policy,
            preserve_structure,
            cancel,
            self.transfer_tx.clone(),
            move || ctx_c.request_repaint(),
        );
    }

    fn restore_from_recycle(&mut self, ctx: &egui::Context, entry: &FileEntry) {
        if self.guard_read_only(ctx) {
            return;
        }
        let Some(ref orig) = entry.restore_target else {
            return;
        };
        let Some(dest_dir) = orig.parent().map(|p| p.to_path_buf()) else {
            return;
        };
        self.start_transfer(ctx, TransferOp::Move, vec![entry.path.clone()], dest_dir, false);
    }

    fn paste_clipboard(&mut self, ctx: &egui::Context) {
        if self.scope != BrowseScope::Folder || self.guard_read_only(ctx) {
            return;
        }
        let Some(clip) = self.clipboard.clone() else {
            return;
        };
        let op = match clip.mode {
            ClipboardMode::Copy => TransferOp::Copy,
            ClipboardMode::Cut => TransferOp::Move,
        };
        let target = self.current_dir.clone();
        if op == TransferOp::Move {
            self.clipboard = None;
        }
        self.start_transfer(ctx, op, clip.paths, target, false);
    }

    fn poll_events(&mut self, ctx: &egui::Context) {
        while let Ok(drives) = self.drives_rx.try_recv() {
            self.drives = drives;
        }

        let mut got_new_data = false;
        let mut scan_just_finished = false;
        while let Ok(ev) = self.scan_rx.try_recv() {
            match ev {
                ScanEvent::Batch { gen, entries } if gen == self.scan_gen => {
                    for entry in entries {
                        let idx = self.entries.len();
                        self.entry_hash_to_idx.entry(hash_path(&entry.path)).or_insert(idx);
                        self.entries.push(entry);
                    }
                    got_new_data = true;
                }
                ScanEvent::Done {
                    gen,
                    elapsed_ms,
                    skipped_dirs,
                    error,
                } if gen == self.scan_gen => {
                    self.scanning = false;
                    self.scan_elapsed_ms = Some(elapsed_ms);
                    self.skipped_dirs = skipped_dirs;
                    self.scan_error = error;
                    scan_just_finished = true;
                    got_new_data = true;
                }
                ScanEvent::MagicUpdates { gen, updates } if gen == self.scan_gen => {
                    for (path, cat, label, mime, mismatch) in updates {
                        if let Some(idx) = self.find_entry_idx(&path) {
                            let e = Arc::make_mut(&mut self.entries[idx]);
                            e.magic_label = Some(label.clone());
                            e.magic_mismatch = mismatch;
                            if e.ext.is_empty()
                                || e.category == FileCategory::Other
                                || matches!(e.ext.as_str(), "tmp" | "temp" | "dat" | "bin" | "part")
                            {
                                e.category = cat;
                                e.description = label;
                                e.description_lower = e.description.to_ascii_lowercase();
                                e.mime = mime;
                            }
                            e.safety = classify_safety(
                                &e.path,
                                &e.name_lower,
                                &e.ext,
                                e.category,
                                e.is_dir,
                                e.size,
                                e.attrs,
                                e.magic_mismatch,
                            );
                        }
                    }
                    got_new_data = true;
                }
                ScanEvent::FolderSize { path, bytes, items } => {
                    if let Some(idx) = self.find_entry_idx(&path) {
                        Arc::make_mut(&mut self.entries[idx]).dir_size = Some(bytes);
                        if self.settings.sort.primary == SortColumn::Size {
                            self.schedule_compute(ctx, 0.0);
                        }
                    }
                    self.toast(
                        ctx,
                        format!(
                            "Folder size: {} ({} items)",
                            format_size(bytes),
                            format_count(items)
                        ),
                        false,
                    );
                }
                _ => {}
            }
        }

        // Apply latest completed background view snapshot (zero UI-thread sorting!)
        while let Ok(snap) = self.compute_rx.try_recv() {
            if snap.gen == self.compute_gen {
                self.filtered_indices = snap.filtered_indices;
                self.cat_stats = snap.cat_stats;
                self.safety_counts = snap.safety_counts;
                self.ext_stats = snap.ext_stats;
                self.mismatch_count = snap.mismatch_count;
                self.total_visible_bytes = snap.total_visible_bytes;
                self.total_bytes = snap.total_bytes;
                self.compute_in_flight = false;
            }
        }

        // Adaptive single-flight throttle so 100k–300k+ files stay buttery smooth & low RAM!
        if scan_just_finished {
            if self.compute_in_flight {
                self.compute_dirty = true;
            } else {
                self.dispatch_compute_now(ctx);
            }
        } else if got_new_data {
            let interval = if self.entries.len() > 200_000 {
                3.0
            } else if self.entries.len() > 50_000 {
                1.5
            } else if self.entries.len() > 5_000 {
                0.65
            } else {
                0.22
            };
            let now = ctx.input(|i| i.time);
            if !self.compute_in_flight && now - self.last_compute_sent_at >= interval {
                self.dispatch_compute_now(ctx);
            } else {
                self.schedule_compute(ctx, interval);
            }
        }

        if !self.compute_in_flight && self.compute_dirty {
            if let Some(due) = self.compute_scheduled_at {
                if ctx.input(|i| i.time) >= due {
                    self.dispatch_compute_now(ctx);
                }
            } else {
                self.dispatch_compute_now(ctx);
            }
        }

        while let Ok(ev) = self.transfer_rx.try_recv() {
            match ev {
                TransferEvent::Progress {
                    op,
                    current_name,
                    files_done,
                    files_total,
                    bytes_done,
                    bytes_total,
                    speed_bps,
                } => {
                    if let Some(ref mut act) = self.active_transfer {
                        act.op = op;
                        act.current_name = current_name;
                        act.files_done = files_done;
                        act.files_total = files_total;
                        act.bytes_done = bytes_done;
                        act.bytes_total = bytes_total;
                        act.speed_bps = speed_bps;
                    }
                }
                TransferEvent::Finished {
                    op,
                    files_done,
                    skipped,
                    bytes_done,
                    elapsed_ms,
                    cancelled,
                    error,
                    dest_dir,
                } => {
                    self.active_transfer = None;
                    if cancelled {
                        self.toast(
                            ctx,
                            format!("{} cancelled ({files_done} completed).", op.past()),
                            true,
                        );
                    } else if let Some(err) = error {
                        self.toast(ctx, format!("Transfer warning: {err}"), true);
                    } else {
                        let skip_txt = if skipped > 0 {
                            format!(", {skipped} skipped")
                        } else {
                            String::new()
                        };
                        let sz_txt = if bytes_done > 0 {
                            format!(" ({})", format_size(bytes_done))
                        } else {
                            String::new()
                        };
                        self.toast(
                            ctx,
                            format!(
                                "{} {files_done} item(s){sz_txt}{skip_txt} in {elapsed_ms} ms",
                                op.past()
                            ),
                            false,
                        );
                    }
                    if dest_dir == self.current_dir
                        || op == TransferOp::Move
                        || self.scope == BrowseScope::RecycleBin
                    {
                        self.start_scan(ctx);
                    }
                    self.refresh_drives_async(ctx);
                }
            }
        }
    }

    fn set_related_from_entry(&mut self, ctx: &egui::Context, entry: &FileEntry, show_related: bool) {
        let mut r = RelatedReference {
            tokens: tokenize_stem(&entry.name_lower, &entry.ext),
            exts: Default::default(),
            categories: Default::default(),
            label: entry.name.clone(),
        };
        if !entry.ext.is_empty() {
            r.exts.insert(entry.ext.clone());
        }
        r.categories.insert(entry.category);
        self.filter.related_ref = Some(r);
        self.filter.selected_safety.remove(&SafetyFilter::Related);
        self.filter.selected_safety.remove(&SafetyFilter::NonRelated);
        self.filter.selected_safety.insert(if show_related {
            SafetyFilter::Related
        } else {
            SafetyFilter::NonRelated
        });
        self.schedule_compute(ctx, 0.0);
    }

    fn ensure_related_ref(&mut self) {
        if self.filter.related_ref.is_some() {
            return;
        }
        if let Some(p) = self.selected.iter().next().cloned() {
            if let Some(idx) = self.find_entry_idx(&p) {
                let e = &self.entries[idx];
                let mut r = RelatedReference {
                    tokens: tokenize_stem(&e.name_lower, &e.ext),
                    exts: Default::default(),
                    categories: Default::default(),
                    label: e.name.clone(),
                };
                if !e.ext.is_empty() {
                    r.exts.insert(e.ext.clone());
                }
                r.categories.insert(e.category);
                self.filter.related_ref = Some(r);
                return;
            }
        }
        let dominant = self
            .cat_stats
            .iter()
            .filter(|(c, _)| **c != FileCategory::Folder)
            .max_by_key(|(_, st)| st.count)
            .map(|(c, _)| *c);
        if let Some(cat) = dominant {
            let mut r = RelatedReference {
                label: format!("{} (dominant type)", cat.label()),
                ..Default::default()
            };
            r.categories.insert(cat);
            self.filter.related_ref = Some(r);
        }
    }

    fn toast(&mut self, ctx: &egui::Context, msg: String, is_err: bool) {
        self.status_toast = Some((msg, ctx.input(|i| i.time) + 4.5, is_err));
    }

    fn select_entry(&mut self, ctx: &egui::Context, path: &Path, ctrl: bool, shift: bool) {
        if shift {
            if let Some(ref anchor) = self.last_clicked.clone() {
                let a_pos = self
                    .filtered_indices
                    .iter()
                    .position(|&i| &self.entries[i].path == anchor);
                let b_pos = self
                    .filtered_indices
                    .iter()
                    .position(|&i| self.entries[i].path == path);
                if let (Some(a), Some(b)) = (a_pos, b_pos) {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    if !ctrl {
                        self.selected.clear();
                    }
                    for &idx in &self.filtered_indices[lo..=hi] {
                        self.selected.insert(self.entries[idx].path.clone());
                    }
                    self.update_inspector_selection(ctx);
                    return;
                }
            }
        }

        if ctrl {
            if !self.selected.remove(path) {
                self.selected.insert(path.to_path_buf());
            }
        } else {
            self.selected.clear();
            self.selected.insert(path.to_path_buf());
        }
        self.last_clicked = Some(path.to_path_buf());
        self.update_inspector_selection(ctx);
    }

    fn update_inspector_selection(&mut self, ctx: &egui::Context) {
        if !self.settings.show_inspector {
            return;
        }
        if self.selected.len() == 1 {
            if let Some(path) = self.selected.iter().next().cloned() {
                if let Some(idx) = self.find_entry_idx(&path) {
                    let e = &self.entries[idx];
                    self.preview.request_preview(
                        ctx,
                        e.path.clone(),
                        e.ext.clone(),
                        e.category,
                        e.is_dir,
                        e.size,
                    );
                    return;
                }
            }
        }
        self.preview.clear_preview();
    }

    fn activate_entry(&mut self, ctx: &egui::Context, path: &Path) {
        // Use cached entry metadata so we NEVER block the UI thread checking disk!
        let info = self.find_entry_idx(path).map(|i| {
            let e = &self.entries[i];
            (
                e.is_dir,
                e.safety.is_risky,
                e.safety.risk_score,
                e.name.clone(),
                e.safety.reason.clone(),
                e.magic_label.clone(),
            )
        });

        if let Some((is_dir, is_risky, risk_score, name, reason, magic)) = info {
            if is_dir {
                self.navigate_to(ctx, path.to_path_buf(), true);
                return;
            }
            if self.settings.safe_mode && is_risky && risk_score >= 2 {
                self.modal = Some(Modal::ConfirmRiskyOpen {
                    path: path.to_path_buf(),
                    name,
                    reason,
                    magic,
                });
                return;
            }
            if let Err(e) = open_with_default(path) {
                self.toast(ctx, format!("Could not open: {e}"), true);
            }
        } else if path.is_dir() {
            self.navigate_to(ctx, path.to_path_buf(), true);
        } else if let Err(e) = open_with_default(path) {
            self.toast(ctx, format!("Could not open: {e}"), true);
        }
    }

    fn open_transfer_modal(&mut self, ctx: &egui::Context, op: TransferOp, paths: Vec<PathBuf>) {
        if paths.is_empty() || self.guard_read_only(ctx) {
            return;
        }
        let default_dest = dirs::document_dir()
            .filter(|p| p != &self.current_dir)
            .or_else(|| dirs::desktop_dir().filter(|p| p != &self.current_dir))
            .unwrap_or_else(|| self.current_dir.clone());
        self.modal = Some(Modal::Transfer {
            sources: paths,
            op,
            dest: default_dest.to_string_lossy().into_owned(),
            preserve_structure: self.scope == BrowseScope::AllDrives || self.recursive,
        });
    }

    fn toggle_pin(&mut self, path: &Path) {
        if let Some(pos) = self.settings.pinned.iter().position(|p| p == path) {
            self.settings.pinned.remove(pos);
        } else {
            self.settings.pinned.push(path.to_path_buf());
        }
        self.settings.save();
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.modal.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.modal = None;
            }
            return;
        }

        let any_text_focused = ctx.wants_keyboard_input();
        let (ctrl, shift, alt) = ctx.input(|i| (i.modifiers.ctrl, i.modifiers.shift, i.modifiers.alt));

        if ctrl && ctx.input(|i| i.key_pressed(Key::L)) {
            self.editing_address = true;
            self.focus_address = true;
            return;
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::F)) {
            self.focus_search = true;
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::F5)) {
            self.refresh_drives_async(ctx);
            self.start_scan(ctx);
            return;
        }
        if alt && ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
            self.go_back(ctx);
            return;
        }
        if alt && ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
            self.go_forward(ctx);
            return;
        }
        if alt && ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
            self.go_up(ctx);
            return;
        }

        if any_text_focused {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.editing_address = false;
            }
            return;
        }

        if ctx.input(|i| i.key_pressed(Key::Backspace)) {
            self.go_up(ctx);
        } else if ctrl && shift && ctx.input(|i| i.key_pressed(Key::N)) && !self.guard_read_only(ctx) {
            self.modal = Some(Modal::NewFolder("New Folder".into()));
        } else if ctrl && ctx.input(|i| i.key_pressed(Key::A)) {
            self.selected = self
                .filtered_indices
                .iter()
                .map(|&i| self.entries[i].path.clone())
                .collect();
        } else if ctrl && ctx.input(|i| i.key_pressed(Key::C)) && !self.selected.is_empty() {
            let paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
            self.toast(
                ctx,
                format!("Copied {} item(s) — navigate & press Ctrl+V", paths.len()),
                false,
            );
            self.clipboard = Some(FileClipboard {
                mode: ClipboardMode::Copy,
                paths,
            });
        } else if ctrl && ctx.input(|i| i.key_pressed(Key::X)) && !self.selected.is_empty() {
            if !self.guard_read_only(ctx) {
                let paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
                self.toast(
                    ctx,
                    format!("Cut {} item(s) — navigate & press Ctrl+V", paths.len()),
                    false,
                );
                self.clipboard = Some(FileClipboard {
                    mode: ClipboardMode::Cut,
                    paths,
                });
            }
        } else if ctrl && ctx.input(|i| i.key_pressed(Key::V)) {
            self.paste_clipboard(ctx);
        } else if ctrl && ctx.input(|i| i.key_pressed(Key::T)) && !self.selected.is_empty() {
            let paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
            self.open_transfer_modal(ctx, TransferOp::Copy, paths);
        } else if ctx.input(|i| i.key_pressed(Key::F2)) && self.selected.len() == 1 {
            if !self.guard_read_only(ctx) {
                if let Some(p) = self.selected.iter().next().cloned() {
                    let name = p
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.modal = Some(Modal::Rename { path: p, name });
                }
            }
        } else if ctx.input(|i| i.key_pressed(Key::Delete)) && !self.selected.is_empty() {
            let paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
            self.request_delete(ctx, paths, shift);
        } else if ctx.input(|i| i.key_pressed(Key::Enter)) && self.selected.len() == 1 {
            if let Some(p) = self.selected.iter().next().cloned() {
                self.activate_entry(ctx, &p);
            }
        } else if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.scanning {
                self.stop_scan();
                self.dispatch_compute_now(ctx);
            } else {
                self.selected.clear();
                self.preview.clear_preview();
            }
        }
    }

    // ── Rendering Sections ──────────────────────────────────────────────────

    fn ui_top_toolbar(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        TopBottomPanel::top("top_toolbar")
            .frame(
                Frame::new()
                    .fill(p.bg_panel)
                    .inner_margin(Margin::symmetric(10, 7))
                    .stroke(Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(self.history_pos > 0, Button::new("←").min_size(Vec2::new(28.0, 26.0)))
                        .on_hover_text("Back (Alt+Left)")
                        .clicked()
                    {
                        self.go_back(ctx);
                    }
                    if ui
                        .add_enabled(
                            self.history_pos + 1 < self.history.len(),
                            Button::new("→").min_size(Vec2::new(28.0, 26.0)),
                        )
                        .on_hover_text("Forward (Alt+Right)")
                        .clicked()
                    {
                        self.go_forward(ctx);
                    }
                    if ui
                        .add_enabled(
                            self.scope != BrowseScope::Folder || self.current_dir.parent().is_some(),
                            Button::new("↑").min_size(Vec2::new(28.0, 26.0)),
                        )
                        .on_hover_text("Up one folder (Alt+Up / Backspace)")
                        .clicked()
                    {
                        self.go_up(ctx);
                    }
                    if self.scanning {
                        if ui
                            .button(RichText::new("Stop").color(p.danger))
                            .on_hover_text("Stop active scan immediately (Esc)")
                            .clicked()
                        {
                            self.stop_scan();
                            self.dispatch_compute_now(ctx);
                        }
                    } else if ui
                        .add(Button::new("↻").min_size(Vec2::new(28.0, 26.0)))
                        .on_hover_text("Refresh (F5)")
                        .clicked()
                    {
                        self.refresh_drives_async(ctx);
                        self.start_scan(ctx);
                    }

                    ui.add_space(4.0);

                    // Address / Breadcrumb Bar
                    let avail = (ui.available_width() - 600.0).max(140.0);
                    Frame::new()
                        .fill(p.bg_elevated)
                        .stroke(Stroke::new(
                            1.0_f32,
                            if self.editing_address { p.accent } else { p.border },
                        ))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.set_min_width(avail);
                            ui.set_max_width(avail);
                            if self.editing_address {
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.address_input)
                                        .frame(false)
                                        .desired_width(avail - 16.0),
                                );
                                if self.focus_address {
                                    resp.request_focus();
                                    self.focus_address = false;
                                }
                                if resp.lost_focus() {
                                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                                        let target = PathBuf::from(self.address_input.trim());
                                        self.navigate_to(ctx, target, true);
                                    } else {
                                        self.editing_address = false;
                                    }
                                }
                            } else {
                                ui.horizontal(|ui| {
                                    match self.scope {
                                        BrowseScope::AllDrives => {
                                            ui.label(
                                                RichText::new("All Drives — Every File & Corner")
                                                    .size(12.2)
                                                    .strong()
                                                    .color(p.accent),
                                            );
                                        }
                                        BrowseScope::RecycleBin => {
                                            ui.label(
                                                RichText::new("Recycle Bin — All Drives")
                                                    .size(12.2)
                                                    .strong()
                                                    .color(p.warn),
                                            );
                                        }
                                        BrowseScope::Folder => {
                                            ui.spacing_mut().item_spacing.x = 2.0;
                                            let crumbs = build_breadcrumbs(&self.current_dir);
                                            let max_show = crumbs.len();
                                            ScrollArea::horizontal()
                                                .id_salt("breadcrumb_scroll")
                                                .scroll_bar_visibility(
                                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                                )
                                                .max_width(avail - 38.0)
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        for (i, (label, path)) in
                                                            crumbs.into_iter().enumerate()
                                                        {
                                                            let is_last = i + 1 == max_show;
                                                            let txt = RichText::new(label)
                                                                .size(12.2)
                                                                .color(if is_last {
                                                                    p.text_primary
                                                                } else {
                                                                    p.text_secondary
                                                                });
                                                            if ui
                                                                .add(
                                                                    Button::new(txt)
                                                                        .frame(false)
                                                                        .min_size(Vec2::new(0.0, 20.0)),
                                                                )
                                                                .clicked()
                                                            {
                                                                self.navigate_to(ctx, path, true);
                                                            }
                                                            if !is_last {
                                                                ui.label(
                                                                    RichText::new("›")
                                                                        .size(12.0)
                                                                        .color(p.text_muted),
                                                                );
                                                            }
                                                        }
                                                    });
                                                });
                                        }
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .small_button("Path")
                                            .on_hover_text("Edit folder path (Ctrl+L)")
                                            .clicked()
                                        {
                                            self.address_input =
                                                self.current_dir.to_string_lossy().into_owned();
                                            self.editing_address = true;
                                            self.focus_address = true;
                                        }
                                    });
                                });
                            }
                        });

                    ui.add_space(4.0);

                    // Smart Search (debounced async — zero typing lag!)
                    let search_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.filter.search)
                            .desired_width(165.0)
                            .hint_text("Search files..."),
                    );
                    if self.focus_search {
                        search_resp.request_focus();
                        self.focus_search = false;
                    }
                    if search_resp.changed() {
                        self.schedule_compute(ctx, 0.08);
                    }
                    search_resp.on_hover_text(
                        "Search operators:\n• type:pdf,image,video,code\n• tag:important,risky,system,temp\n• ext:png,docx or *.mkv\n• size:>10mb or size:<500kb",
                    );

                    // Built-in Safe System Guards
                    let safe_lbl = if self.settings.safe_mode {
                        RichText::new("Safe Guard").color(p.ok)
                    } else {
                        RichText::new("Guard Off").color(p.warn)
                    };
                    if ui
                        .selectable_label(self.settings.safe_mode, safe_lbl)
                        .on_hover_text("Warns before opening Risky files or deleting protected System files")
                        .clicked()
                    {
                        self.settings.safe_mode = !self.settings.safe_mode;
                        self.settings.save();
                    }
                    if ui
                        .selectable_label(
                            self.settings.read_only_mode,
                            if self.settings.read_only_mode {
                                RichText::new("Read-Only").color(p.warn)
                            } else {
                                RichText::new("Read-Only").color(p.text_muted)
                            },
                        )
                        .on_hover_text("Lock browsing to read-only (blocks delete/move/rename/create)")
                        .clicked()
                    {
                        self.settings.read_only_mode = !self.settings.read_only_mode;
                        self.settings.save();
                    }

                    if ui
                        .selectable_label(self.recursive, "Subfolders")
                        .on_hover_text("Scan all subfolders recursively (skips symlink loops safely)")
                        .clicked()
                    {
                        self.recursive = !self.recursive;
                        if self.scope == BrowseScope::Folder {
                            self.start_scan(ctx);
                        }
                    }
                    if ui
                        .selectable_label(self.deep_magic, "Deep Scan")
                        .on_hover_text("Inspect file header bytes to detect renamed/spoofed risky files")
                        .clicked()
                    {
                        self.deep_magic = !self.deep_magic;
                        self.settings.deep_scan_auto = self.deep_magic;
                        self.settings.save();
                        self.start_scan(ctx);
                    }
                    if ui.button("Stats").clicked() {
                        self.modal = Some(Modal::Analytics);
                    }
                    if ui
                        .selectable_label(self.settings.show_inspector, "Details")
                        .clicked()
                    {
                        self.settings.show_inspector = !self.settings.show_inspector;
                        self.settings.save();
                        self.update_inspector_selection(ctx);
                    }
                    let theme_lbl = if self.settings.dark_mode {
                        "Light Mode"
                    } else {
                        "Dark Mode"
                    };
                    if ui.button(theme_lbl).clicked() {
                        self.settings.dark_mode = !self.settings.dark_mode;
                        self.settings.save();
                        self.palette = apply_theme(ctx, self.settings.dark_mode);
                    }
                });
            });
    }

    fn ui_filter_and_sort_bar(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        TopBottomPanel::top("filter_bar")
            .frame(
                Frame::new()
                    .fill(p.bg_canvas)
                    .inner_margin(Margin::symmetric(10, 6))
                    .stroke(Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                // Row 1: Importance / Related / Risk / System
                ui.horizontal(|ui| {
                    ScrollArea::horizontal()
                        .id_salt("safety_chips_scroll")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("View:").size(11.0).color(p.text_muted));
                                let total_count: usize =
                                    self.cat_stats.values().map(|s| s.count).sum();
                                for sf in SafetyFilter::ALL {
                                    let count = match sf {
                                        SafetyFilter::All => total_count,
                                        SafetyFilter::NonSystem => self.safety_counts.non_system,
                                        SafetyFilter::BackupReady => self.safety_counts.backup_ready,
                                        SafetyFilter::Important => self.safety_counts.important,
                                        SafetyFilter::Standard => self.safety_counts.standard,
                                        SafetyFilter::NonImportant => self.safety_counts.non_important,
                                        SafetyFilter::Related => self.safety_counts.related,
                                        SafetyFilter::NonRelated => self.safety_counts.non_related,
                                        SafetyFilter::Risky => self.safety_counts.risky,
                                        SafetyFilter::System => self.safety_counts.system,
                                    };
                                    let color = match sf {
                                        SafetyFilter::All => p.accent,
                                        SafetyFilter::NonSystem => p.ok,
                                        SafetyFilter::BackupReady => p.accent,
                                        SafetyFilter::Important => p.ok,
                                        SafetyFilter::Standard => p.text_secondary,
                                        SafetyFilter::NonImportant => p.muted_tag,
                                        SafetyFilter::Related => p.accent,
                                        SafetyFilter::NonRelated => p.warn,
                                        SafetyFilter::Risky => p.danger,
                                        SafetyFilter::System => p.system,
                                    };
                                    let active = if sf == SafetyFilter::All {
                                        self.filter.selected_safety.is_empty()
                                    } else {
                                        self.filter.selected_safety.contains(&sf)
                                    };
                                    if draw_pill(ui, sf.label(), count, color, active, p) {
                                        if matches!(sf, SafetyFilter::Related | SafetyFilter::NonRelated) {
                                            self.ensure_related_ref();
                                        }
                                        self.filter.toggle_safety(sf);
                                        self.schedule_compute(ctx, 0.0);
                                    }
                                }

                                if self.filter.selected_safety.contains(&SafetyFilter::Related)
                                    || self.filter.selected_safety.contains(&SafetyFilter::NonRelated)
                                {
                                    ui.separator();
                                    egui::ComboBox::from_id_salt("rel_mode_combo")
                                        .selected_text(self.filter.related_mode.label())
                                        .width(136.0)
                                        .show_ui(ui, |ui| {
                                            for rm in RelatedMode::ALL {
                                                if ui
                                                    .selectable_value(
                                                        &mut self.filter.related_mode,
                                                        rm,
                                                        rm.label(),
                                                    )
                                                    .clicked()
                                                {
                                                    self.schedule_compute(ctx, 0.0);
                                                }
                                            }
                                        });
                                    if let Some(ref rr) = self.filter.related_ref {
                                        ui.label(
                                            RichText::new(format!("Ref: {}", rr.label))
                                                .size(11.0)
                                                .color(p.text_muted),
                                        );
                                    }
                                }
                            });
                        });
                });

                ui.add_space(4.0);

                // Row 2: Drive Pills (multi-select) + Type Chips (single-click multi-select)
                ui.horizontal(|ui| {
                    if self.scope == BrowseScope::AllDrives && !self.drives.is_empty() {
                        ui.label(RichText::new("Drive:").size(11.0).color(p.text_muted));
                        let all_d = self.filter.selected_drives.is_empty();
                        if draw_pill_simple(ui, "All", p.accent, all_d, p) {
                            self.filter.selected_drives.clear();
                            self.schedule_compute(ctx, 0.0);
                        }
                        let drive_letters: Vec<char> = self.drives.iter().map(|d| d.letter).collect();
                        for letter in drive_letters {
                            let active = self.filter.selected_drives.contains(&letter.to_ascii_uppercase());
                            if draw_pill_simple(ui, &format!("{letter}:"), p.accent, active, p) {
                                self.filter.toggle_drive(letter);
                                self.schedule_compute(ctx, 0.0);
                            }
                        }
                        ui.separator();
                    }

                    ui.label(RichText::new("Type:").size(11.0).color(p.text_muted));
                    ScrollArea::horizontal()
                        .id_salt("cat_chips_scroll")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let all_active = self.filter.selected_categories.is_empty();
                                if draw_pill_simple(ui, "All Types", p.accent, all_active, p) {
                                    self.filter.selected_categories.clear();
                                    self.schedule_compute(ctx, 0.0);
                                }
                                for cat in FileCategory::ALL {
                                    let st = self.cat_stats.get(&cat).copied().unwrap_or_default();
                                    let selected = self.filter.selected_categories.contains(&cat);
                                    if st.count == 0 && !selected {
                                        continue;
                                    }
                                    let col = category_color(cat, p.dark);
                                    if draw_pill(ui, cat.label(), st.count, col, selected, p) {
                                        self.filter.toggle_category(cat);
                                        self.schedule_compute(ctx, 0.0);
                                    }
                                }
                                if self.mismatch_count > 0 {
                                    let active = self.filter.only_mismatches;
                                    if draw_pill(
                                        ui,
                                        "Mismatch",
                                        self.mismatch_count,
                                        p.danger,
                                        active,
                                        p,
                                    ) {
                                        self.filter.only_mismatches = !self.filter.only_mismatches;
                                        self.schedule_compute(ctx, 0.0);
                                    }
                                }
                            });
                        });
                });

                ui.add_space(3.0);
                self.ui_breakdown_bar(ctx, ui);
                let active_summary = self.filter.summary();
                if !active_summary.is_empty() {
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Active filters:")
                                .size(10.5)
                                .strong()
                                .color(p.text_muted),
                        );
                        badge(ui, &active_summary, p.accent);
                        if ui
                            .small_button(RichText::new("Clear All").color(p.danger))
                            .clicked()
                        {
                            self.filter.clear();
                            self.schedule_compute(ctx, 0.0);
                        }
                    });
                }
                ui.add_space(4.0);

                // Row 3: Sorting, Filters, View Switch, and Actions
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Sort:").size(11.0).color(p.text_muted));
                    egui::ComboBox::from_id_salt("sort_primary_combo")
                        .selected_text(self.settings.sort.primary.label())
                        .width(92.0)
                        .show_ui(ui, |ui| {
                            for col in SortColumn::ALL {
                                if ui
                                    .selectable_value(&mut self.settings.sort.primary, col, col.label())
                                    .clicked()
                                {
                                    self.settings.save();
                                    self.schedule_compute(ctx, 0.0);
                                }
                            }
                        });
                    if ui
                        .small_button(if self.settings.sort.primary_asc { "▲ Asc" } else { "▼ Desc" })
                        .clicked()
                    {
                        self.settings.sort.primary_asc = !self.settings.sort.primary_asc;
                        self.settings.save();
                        self.schedule_compute(ctx, 0.0);
                    }

                    ui.label(RichText::new("Then:").size(11.0).color(p.text_muted));
                    let sec_label = self
                        .settings
                        .sort
                        .secondary
                        .map(|(c, _)| c.label())
                        .unwrap_or("None");
                    egui::ComboBox::from_id_salt("sort_secondary_combo")
                        .selected_text(sec_label)
                        .width(82.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(self.settings.sort.secondary.is_none(), "None")
                                .clicked()
                            {
                                self.settings.sort.secondary = None;
                                self.settings.save();
                                self.schedule_compute(ctx, 0.0);
                            }
                            for col in SortColumn::ALL {
                                let active =
                                    self.settings.sort.secondary.map(|(c, _)| c) == Some(col);
                                if ui.selectable_label(active, col.label()).clicked() {
                                    let asc = !matches!(
                                        col,
                                        SortColumn::Size | SortColumn::Modified | SortColumn::Created | SortColumn::Risk
                                    );
                                    self.settings.sort.secondary = Some((col, asc));
                                    self.settings.save();
                                    self.schedule_compute(ctx, 0.0);
                                }
                            }
                        });

                    egui::ComboBox::from_id_salt("sort_presets_combo")
                        .selected_text("Presets")
                        .width(68.0)
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(false, "Important First").clicked() {
                                self.settings.sort.preset_important_first();
                                self.settings.save();
                                self.schedule_compute(ctx, 0.0);
                            }
                            if ui.selectable_label(false, "Risky First").clicked() {
                                self.settings.sort.preset_risky_first();
                                self.settings.save();
                                self.schedule_compute(ctx, 0.0);
                            }
                            if ui.selectable_label(false, "Type → Largest").clicked() {
                                self.settings.sort.preset_type_size();
                                self.settings.save();
                                self.schedule_compute(ctx, 0.0);
                            }
                            if ui.selectable_label(false, "Type → Name (A–Z)").clicked() {
                                self.settings.sort.preset_type_name();
                                self.settings.save();
                                self.schedule_compute(ctx, 0.0);
                            }
                            if ui.selectable_label(false, "Largest First").clicked() {
                                self.settings.sort.primary = SortColumn::Size;
                                self.settings.sort.primary_asc = false;
                                self.settings.sort.secondary = None;
                                self.settings.save();
                                self.schedule_compute(ctx, 0.0);
                            }
                            if ui.selectable_label(false, "Newest First").clicked() {
                                self.settings.sort.primary = SortColumn::Modified;
                                self.settings.sort.primary_asc = false;
                                self.settings.sort.secondary = None;
                                self.settings.save();
                                self.schedule_compute(ctx, 0.0);
                            }
                        });

                    if ui
                        .checkbox(&mut self.settings.sort.folders_first, "Folders first")
                        .changed()
                    {
                        self.settings.save();
                        self.schedule_compute(ctx, 0.0);
                    }

                    ui.separator();

                    let ext_label = self
                        .filter
                        .selected_ext
                        .as_deref()
                        .map(|e| format!(".{e}"))
                        .unwrap_or_else(|| "All exts".into());
                    let mut ext_changed = false;
                    egui::ComboBox::from_id_salt("ext_filter_combo")
                        .selected_text(ext_label)
                        .width(76.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(self.filter.selected_ext.is_none(), "All extensions")
                                .clicked()
                            {
                                self.filter.selected_ext = None;
                                ext_changed = true;
                            }
                            for (ext, count, bytes, cat) in self.ext_stats.iter().take(40) {
                                if ext == "(no ext)" {
                                    continue;
                                }
                                let active =
                                    self.filter.selected_ext.as_deref() == Some(ext.as_str());
                                let col = category_color(*cat, p.dark);
                                if ui
                                    .selectable_label(
                                        active,
                                        RichText::new(format!(".{ext} ({count}) {}", format_size(*bytes)))
                                            .color(col),
                                    )
                                    .clicked()
                                {
                                    self.filter.selected_ext = Some(ext.clone());
                                    ext_changed = true;
                                }
                            }
                        });
                    if ext_changed {
                        self.schedule_compute(ctx, 0.0);
                    }

                    egui::ComboBox::from_id_salt("size_filter_combo")
                        .selected_text(self.filter.size_filter.label())
                        .width(86.0)
                        .show_ui(ui, |ui| {
                            for sf in SizeFilter::ALL {
                                if ui
                                    .selectable_value(&mut self.filter.size_filter, sf, sf.label())
                                    .clicked()
                                {
                                    self.schedule_compute(ctx, 0.0);
                                }
                            }
                        });

                    egui::ComboBox::from_id_salt("date_filter_combo")
                        .selected_text(self.filter.date_filter.label())
                        .width(80.0)
                        .show_ui(ui, |ui| {
                            for df in DateFilter::ALL {
                                if ui
                                    .selectable_value(&mut self.filter.date_filter, df, df.label())
                                    .clicked()
                                {
                                    self.schedule_compute(ctx, 0.0);
                                }
                            }
                        });

                    if ui
                        .selectable_label(self.filter.show_hidden, "All Files")
                        .on_hover_text("Show hidden, protected, and OS system files")
                        .clicked()
                    {
                        self.filter.show_hidden = !self.filter.show_hidden;
                        self.settings.show_hidden = self.filter.show_hidden;
                        self.settings.save();
                        self.schedule_compute(ctx, 0.0);
                    }

                    if self.filter.is_active() {
                        if ui.button(RichText::new("Clear").color(p.danger)).clicked() {
                            self.filter.clear();
                            self.schedule_compute(ctx, 0.0);
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (mode, label) in [
                            (ViewMode::Grid, "Grid"),
                            (ViewMode::Grouped, "Grouped"),
                            (ViewMode::Details, "Table"),
                        ] {
                            if ui.selectable_label(self.settings.view_mode == mode, label).clicked() {
                                self.settings.view_mode = mode;
                                self.settings.save();
                            }
                        }

                        if self.settings.view_mode == ViewMode::Grouped {
                            egui::ComboBox::from_id_salt("group_by_combo")
                                .selected_text(self.settings.group_by.label())
                                .width(114.0)
                                .show_ui(ui, |ui| {
                                    for gb in GroupBy::ALL {
                                        if ui
                                            .selectable_value(&mut self.settings.group_by, gb, gb.label())
                                            .clicked()
                                        {
                                            self.settings.save();
                                        }
                                    }
                                });
                        }

                        if self.settings.view_mode == ViewMode::Grid {
                            ui.add(
                                egui::Slider::new(&mut self.settings.thumbnail_size, 96.0..=196.0)
                                    .show_value(false)
                                    .max_decimals(0),
                            );
                        }

                        ui.separator();

                        if self.scope == BrowseScope::Folder && !self.settings.read_only_mode {
                            if ui.small_button("+ File").clicked() {
                                self.modal = Some(Modal::NewFile("notes.txt".into()));
                            }
                            if ui.small_button("+ Folder").clicked() {
                                self.modal = Some(Modal::NewFolder("New Folder".into()));
                            }
                        }
                        if !self.filtered_indices.is_empty() {
                            if ui
                                .small_button(format!(
                                    "Select All ({})",
                                    format_count(self.filtered_indices.len())
                                ))
                                .on_hover_text("Select every currently filtered item for bulk copy / backup (Ctrl+A)")
                                .clicked()
                            {
                                for &idx in &self.filtered_indices {
                                    self.selected.insert(self.entries[idx].path.clone());
                                }
                            }
                        }
                        if !self.selected.is_empty() {
                            if ui.small_button("Copy").clicked() {
                                let paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
                                self.toast(ctx, format!("Copied {} item(s) — navigate & Ctrl+V", paths.len()), false);
                                self.clipboard = Some(FileClipboard {
                                    mode: ClipboardMode::Copy,
                                    paths,
                                });
                            }
                            if !self.settings.read_only_mode {
                                if ui
                                    .small_button(RichText::new("Backup / Transfer…").color(p.accent))
                                    .on_hover_text("Copy or move all selected items to your external drive / backup folder (Ctrl+T)")
                                    .clicked()
                                {
                                    let paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
                                    self.open_transfer_modal(ctx, TransferOp::Copy, paths);
                                }
                            }
                            if ui.small_button("Deselect").clicked() {
                                self.selected.clear();
                                self.preview.clear_preview();
                            }
                        }
                    });
                });

                if let Some(clip) = self.clipboard.clone() {
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(p.accent_soft)
                        .stroke(Stroke::new(1.0_f32, p.accent))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let mode_lbl = match clip.mode {
                                    ClipboardMode::Copy => "ready to copy",
                                    ClipboardMode::Cut => "ready to move",
                                };
                                ui.label(
                                    RichText::new(format!("{} item(s) {mode_lbl}", clip.paths.len()))
                                        .size(11.5)
                                        .strong()
                                        .color(p.text_primary),
                                );
                                if self.scope == BrowseScope::Folder
                                    && !self.settings.read_only_mode
                                    && ui.small_button("Paste Here (Ctrl+V)").clicked()
                                {
                                    self.paste_clipboard(ctx);
                                }
                                if ui.small_button("Clear").clicked() {
                                    self.clipboard = None;
                                }
                            });
                        });
                }
            });
    }

    fn ui_breakdown_bar(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        let p = self.palette;
        ui.horizontal(|ui| {
            let metric_txt = match self.breakdown_metric {
                BreakdownMetric::Count => "By count",
                BreakdownMetric::Size => "By size",
            };
            if ui
                .add(Button::new(RichText::new(metric_txt).size(10.5).color(p.text_muted)).frame(false))
                .clicked()
            {
                self.breakdown_metric = match self.breakdown_metric {
                    BreakdownMetric::Count => BreakdownMetric::Size,
                    BreakdownMetric::Size => BreakdownMetric::Count,
                };
            }

            let desired = Vec2::new((ui.available_width() - 4.0).max(80.0), 7.0);
            let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
            ui.painter().rect_filled(rect, 3.0, p.bg_elevated);

            let items: Vec<(FileCategory, f64)> = FileCategory::FILE_ONLY
                .iter()
                .filter_map(|&cat| {
                    let st = self.cat_stats.get(&cat)?;
                    let val = match self.breakdown_metric {
                        BreakdownMetric::Count => st.count as f64,
                        BreakdownMetric::Size => st.bytes as f64,
                    };
                    (val > 0.0).then_some((cat, val))
                })
                .collect();

            let total: f64 = items.iter().map(|(_, v)| *v).sum();
            if total > 0.0 {
                let mut x = rect.left();
                for (i, (cat, val)) in items.iter().enumerate() {
                    let frac = (*val / total) as f32;
                    let w = if i + 1 == items.len() {
                        (rect.right() - x).max(0.0)
                    } else {
                        (rect.width() * frac).max(2.0).min(rect.right() - x)
                    };
                    if w <= 0.0 {
                        continue;
                    }
                    let seg = egui::Rect::from_min_size(
                        egui::pos2(x, rect.top()),
                        Vec2::new(w, rect.height()),
                    );
                    let col = category_color(*cat, p.dark);
                    ui.painter().rect_filled(seg, 0.0, col);
                    let st = self.cat_stats.get(cat).copied().unwrap_or_default();
                    let pct = (*val / total) * 100.0;
                    if ui
                        .interact(seg, ui.id().with(("bar_seg", *cat)), Sense::click())
                        .on_hover_text(format!(
                            "{}: {} ({}) — {:.1}%",
                            cat.long_label(),
                            st.count,
                            format_size(st.bytes),
                            pct
                        ))
                        .clicked()
                    {
                        self.filter.toggle_category(*cat);
                        self.schedule_compute(ctx, 0.0);
                    }
                    x += w;
                }
            }
        });
    }

    fn ui_sidebar(&mut self, ctx: &egui::Context) {
        if !self.settings.show_sidebar {
            return;
        }
        let p = self.palette;
        SidePanel::left("sidebar")
            .default_width(212.0)
            .width_range(165.0..=290.0)
            .frame(
                Frame::new()
                    .fill(p.bg_panel)
                    .inner_margin(Margin::symmetric(8, 8))
                    .stroke(Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    section_heading(ui, "QUICK ACCESS", p);
                    let qa = self.quick_access.clone();
                    for (label, path) in qa {
                        let active = self.scope == BrowseScope::Folder && self.current_dir == path;
                        if sidebar_nav_row(ui, &label, active, p) {
                            self.navigate_to(ctx, path, true);
                        }
                    }

                    ui.add_space(10.0);
                    section_heading(ui, "EVERY CORNER & SYSTEM", p);
                    if sidebar_nav_row(ui, "All Drives (Every File)", self.scope == BrowseScope::AllDrives, p) {
                        self.open_all_drives(ctx);
                    }
                    if sidebar_nav_row(ui, "Recycle Bin (All Drives)", self.scope == BrowseScope::RecycleBin, p) {
                        self.open_recycle_bin(ctx);
                    }
                    let corners = self.system_corners.clone();
                    for (label, path) in corners {
                        let active = self.scope == BrowseScope::Folder && self.current_dir == path;
                        if sidebar_nav_row(ui, &label, active, p) {
                            self.navigate_to(ctx, path, true);
                        }
                    }

                    if !self.settings.pinned.is_empty() {
                        ui.add_space(10.0);
                        section_heading(ui, "PINNED", p);
                        let pins = self.settings.pinned.clone();
                        for pin in pins {
                            let label = pin
                                .file_name()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| pin.to_string_lossy().into_owned());
                            let resp = ui.selectable_label(
                                self.scope == BrowseScope::Folder && self.current_dir == pin,
                                label,
                            );
                            if resp.clicked() {
                                self.navigate_to(ctx, pin.clone(), true);
                            }
                            resp.context_menu(|ui| {
                                if ui.button("Unpin").clicked() {
                                    self.toggle_pin(&pin);
                                    ui.close_menu();
                                }
                            });
                        }
                    }

                    ui.add_space(10.0);
                    section_heading(ui, "DRIVES", p);
                    if self.drives.is_empty() {
                        ui.label(RichText::new("Detecting drives...").size(11.0).color(p.text_muted));
                    }
                    let drives = self.drives.clone();
                    for d in drives {
                        let active = self.scope == BrowseScope::Folder && self.current_dir == d.path;
                        let r = Frame::new()
                            .fill(if active { p.accent_soft } else { Color32::TRANSPARENT })
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(Margin::symmetric(6, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{}:", d.letter))
                                            .strong()
                                            .color(if active { p.accent } else { p.text_primary }),
                                    );
                                    ui.label(
                                        RichText::new(&d.label).size(11.5).color(p.text_secondary),
                                    );
                                    if !d.fs.is_empty() {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(
                                                RichText::new(&d.fs).size(9.5).color(p.text_muted),
                                            );
                                        });
                                    }
                                });
                                if d.total_bytes > 0 {
                                    let used = d.used_fraction();
                                    let (bar_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), 4.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(bar_rect, 2.0, p.bg_elevated);
                                    let col = if used > 0.90 {
                                        p.danger
                                    } else if used > 0.75 {
                                        p.warn
                                    } else {
                                        p.accent
                                    };
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_size(
                                            bar_rect.min,
                                            Vec2::new(bar_rect.width() * used, bar_rect.height()),
                                        ),
                                        2.0,
                                        col,
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} free / {}",
                                            format_size(d.free_bytes),
                                            format_size(d.total_bytes)
                                        ))
                                        .size(10.0)
                                        .color(p.text_muted),
                                    );
                                }
                            });
                        let d_resp = ui.interact(
                            r.response.rect,
                            Id::new(("drive_row", d.letter)),
                            Sense::click(),
                        );
                        if d_resp.clicked() {
                            // In All Drives mode, clicking a drive FILTERS instantaneously (no re-scan from 1!)
                            if self.scope == BrowseScope::AllDrives {
                                self.filter.toggle_drive(d.letter);
                                self.schedule_compute(ctx, 0.0);
                            } else {
                                self.navigate_to(ctx, d.path.clone(), true);
                            }
                        }
                        d_resp.context_menu(|ui| {
                            if ui.button("Open Drive Root Folder").clicked() {
                                self.filter.selected_drives.clear();
                                self.navigate_to(ctx, d.path.clone(), true);
                                ui.close_menu();
                            }
                            if ui.button("Filter in All Drives").clicked() {
                                self.filter.selected_drives.insert(d.letter.to_ascii_uppercase());
                                if self.scope != BrowseScope::AllDrives {
                                    self.open_all_drives(ctx);
                                } else {
                                    self.schedule_compute(ctx, 0.0);
                                }
                                ui.close_menu();
                            }
                        });
                    }

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        section_heading(ui, "BY TYPE (MULTI-SELECT)", p);
                        if self.scope != BrowseScope::AllDrives {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .small_button("All Drives")
                                    .on_hover_text("Load all drives once so you can filter instantly without re-scanning")
                                    .clicked()
                                {
                                    self.open_all_drives(ctx);
                                }
                            });
                        }
                    });
                    let sidebar_types: &[(FileCategory, &str)] = &[
                        (FileCategory::Folder, "Folders"),
                        (FileCategory::Spreadsheet, "Excel / Sheets"),
                        (FileCategory::Document, "Docs / Word"),
                        (FileCategory::Pdf, "PDFs"),
                        (FileCategory::Image, "Images"),
                        (FileCategory::Video, "Videos"),
                        (FileCategory::Audio, "Audio / Music"),
                        (FileCategory::Presentation, "Slides / PPT"),
                        (FileCategory::Ebook, "Ebooks"),
                        (FileCategory::Archive, "Archives / ZIP"),
                        (FileCategory::Code, "Code"),
                        (FileCategory::DataConfig, "Data & DB"),
                        (FileCategory::Program, "Apps / EXE"),
                        (FileCategory::Font, "Fonts"),
                        (FileCategory::Model3dCad, "3D / CAD"),
                        (FileCategory::SystemTemp, "System / Temp"),
                    ];
                    for &(cat, label) in sidebar_types {
                        let st = self.cat_stats.get(&cat).copied().unwrap_or_default();
                        let active = self.filter.selected_categories.contains(&cat);
                        let col = category_color(cat, p.dark);
                        let resp = ui.horizontal(|ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                            paint_category_icon(ui.painter(), ir, cat, p.dark);
                            let lbl = ui.selectable_label(
                                active,
                                RichText::new(label).size(11.5).color(if active {
                                    p.text_primary
                                } else {
                                    p.text_secondary
                                }),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if st.count > 0 {
                                    ui.label(
                                        RichText::new(format_count(st.count))
                                            .size(10.0)
                                            .color(col),
                                    );
                                }
                            });
                            lbl
                        });
                        if resp.inner.clicked() {
                            // Single-click multi-select toggle — NEVER clears other filters or restarts scan!
                            self.filter.toggle_category(cat);
                            self.schedule_compute(ctx, 0.0);
                        }
                    }

                    ui.add_space(10.0);
                    section_heading(ui, "CLASSIFICATION", p);
                    for (sf, cnt, col) in [
                        (SafetyFilter::NonSystem, self.safety_counts.non_system, p.ok),
                        (SafetyFilter::BackupReady, self.safety_counts.backup_ready, p.accent),
                        (SafetyFilter::Important, self.safety_counts.important, p.ok),
                        (SafetyFilter::NonImportant, self.safety_counts.non_important, p.muted_tag),
                        (SafetyFilter::Risky, self.safety_counts.risky, p.danger),
                        (SafetyFilter::System, self.safety_counts.system, p.system),
                    ] {
                        let active = self.filter.selected_safety.contains(&sf);
                        let resp = ui.horizontal(|ui| {
                            let lbl = ui.selectable_label(
                                active,
                                RichText::new(sf.label()).size(11.5).color(if active {
                                    p.text_primary
                                } else {
                                    p.text_secondary
                                }),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(format!("{cnt}")).size(10.5).color(col));
                            });
                            lbl
                        });
                        if resp.inner.clicked() {
                            self.filter.toggle_safety(sf);
                            self.schedule_compute(ctx, 0.0);
                        }
                    }
                });
            });
    }

    fn ui_inspector(&mut self, ctx: &egui::Context) {
        if !self.settings.show_inspector {
            return;
        }
        let p = self.palette;
        SidePanel::right("inspector")
            .default_width(288.0)
            .width_range(220.0..=420.0)
            .frame(
                Frame::new()
                    .fill(p.bg_panel)
                    .inner_margin(Margin::symmetric(12, 10))
                    .stroke(Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    if self.selected.is_empty() {
                        ui.add_space(10.0);
                        section_heading(ui, "SUMMARY", p);
                        let heading = match self.scope {
                            BrowseScope::AllDrives => "All Drives".to_string(),
                            BrowseScope::RecycleBin => "Recycle Bin".to_string(),
                            BrowseScope::Folder => self
                                .current_dir
                                .file_name()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| self.current_dir.to_string_lossy().into_owned()),
                        };
                        ui.label(RichText::new(heading).size(15.5).strong());
                        ui.add_space(8.0);
                        meta_kv(ui, "Items", &format_count(self.entries.len()), p);
                        meta_kv(ui, "Showing", &format_count(self.filtered_indices.len()), p);
                        meta_kv(ui, "Total Size", &format_size(self.total_bytes), p);
                        meta_kv_color(ui, "Important", &format!("{}", self.safety_counts.important), p.ok, p);
                        meta_kv_color(ui, "Non-Imp", &format!("{}", self.safety_counts.non_important), p.muted_tag, p);
                        meta_kv_color(ui, "Risky", &format!("{}", self.safety_counts.risky), p.danger, p);
                        meta_kv_color(ui, "System", &format!("{}", self.safety_counts.system), p.system, p);
                        if self.skipped_dirs > 0 {
                            meta_kv(ui, "Protected", &format!("{} skipped", self.skipped_dirs), p);
                        }
                        if self.scope == BrowseScope::Folder {
                            ui.add_space(10.0);
                            ui.horizontal_wrapped(|ui| {
                                let pinned = self.settings.pinned.contains(&self.current_dir);
                                if ui.button(if pinned { "Unpin" } else { "Pin Folder" }).clicked() {
                                    let d = self.current_dir.clone();
                                    self.toggle_pin(&d);
                                }
                                if ui.button("Terminal").clicked() {
                                    open_terminal_here(&self.current_dir);
                                }
                                if ui.button("Explorer").clicked() {
                                    reveal_in_explorer(&self.current_dir);
                                }
                            });
                        }
                        return;
                    }

                    if self.selected.len() > 1 {
                        let count = self.selected.len();
                        let bytes: u64 = self
                            .selected
                            .iter()
                            .filter_map(|sp| self.find_entry_idx(sp))
                            .map(|i| self.entries[i].effective_size())
                            .sum();
                        ui.add_space(10.0);
                        ui.label(RichText::new(format!("{count} items selected")).size(15.5).strong());
                        meta_kv(ui, "Total size", &format_size(bytes), p);
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Copy").clicked() {
                                self.clipboard = Some(FileClipboard {
                                    mode: ClipboardMode::Copy,
                                    paths: self.selected.iter().cloned().collect(),
                                });
                            }
                            if !self.settings.read_only_mode {
                                if ui.button("Cut").clicked() {
                                    self.clipboard = Some(FileClipboard {
                                        mode: ClipboardMode::Cut,
                                        paths: self.selected.iter().cloned().collect(),
                                    });
                                }
                                if ui.button("Transfer…").clicked() {
                                    let paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
                                    self.open_transfer_modal(ctx, TransferOp::Copy, paths);
                                }
                                if ui.button(RichText::new("Delete").color(p.danger)).clicked() {
                                    let paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
                                    self.request_delete(ctx, paths, false);
                                }
                            }
                        });
                        return;
                    }

                    let Some(sel_path) = self.selected.iter().next().cloned() else {
                        return;
                    };
                    let Some(idx) = self.find_entry_idx(&sel_path) else {
                        return;
                    };
                    let entry = self.entries[idx].clone();
                    let col = category_color(entry.category, p.dark);
                    let tag_col = p.safety_color(entry.safety.primary);

                    ui.horizontal(|ui| {
                        let (ir, _) = ui.allocate_exact_size(Vec2::new(38.0, 38.0), Sense::hover());
                        paint_category_icon(ui.painter(), ir, entry.category, p.dark);
                        ui.vertical(|ui| {
                            ui.add(
                                egui::Label::new(RichText::new(&entry.name).size(13.0).strong())
                                    .wrap(),
                            );
                            ui.horizontal(|ui| {
                                badge(ui, entry.category.short_tag(), col);
                                badge(ui, entry.safety.primary.label(), tag_col);
                            });
                        });
                    });

                    ui.add_space(6.0);
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(tag_col.r(), tag_col.g(), tag_col.b(), 20))
                        .stroke(Stroke::new(1.0_f32, tag_col))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(&entry.safety.reason)
                                    .size(11.0)
                                    .color(p.text_primary),
                            );
                        });

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if entry.restore_target.is_some() {
                            if ui
                                .button(RichText::new("Restore").color(p.ok))
                                .clicked()
                            {
                                self.restore_from_recycle(ctx, &entry);
                            }
                        } else if ui.button("Open").clicked() {
                            self.activate_entry(ctx, &entry.path);
                        }
                        if ui.button("Transfer…").clicked() {
                            self.open_transfer_modal(ctx, TransferOp::Copy, vec![entry.path.clone()]);
                        }
                        if ui.button("Explorer").clicked() {
                            reveal_in_explorer(&entry.path);
                        }
                        if ui.button("Copy Path").clicked() {
                            ctx.copy_text(entry.path.to_string_lossy().into_owned());
                            self.toast(ctx, "Path copied".into(), false);
                        }
                        if ui.button("Related").clicked() {
                            self.set_related_from_entry(ctx, &entry, true);
                        }
                        if ui.button("Non-Related").clicked() {
                            self.set_related_from_entry(ctx, &entry, false);
                        }
                        if entry.is_dir && ui.button("Calc Size").clicked() {
                            let ctx_c = ctx.clone();
                            spawn_folder_size(
                                entry.path.clone(),
                                self.scan_tx.clone(),
                                move || ctx_c.request_repaint(),
                            );
                        }
                    });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);

                    if self.preview.preview_loading {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("Loading preview...").size(11.0).color(p.text_muted));
                        });
                    } else {
                        match &self.preview.active_preview {
                            InspectorContent::Image { width, height, .. } => {
                                if let Some(ref tex) = self.preview.active_preview_tex {
                                    let max_w = ui.available_width();
                                    let ratio = (*height as f32) / (*width as f32).max(1.0);
                                    let draw_h = (max_w * ratio).min(220.0);
                                    let final_w = if draw_h == 220.0 && ratio > 0.0 {
                                        draw_h / ratio
                                    } else {
                                        max_w
                                    };
                                    ui.image((tex.id(), Vec2::new(final_w, draw_h)));
                                }
                                ui.label(
                                    RichText::new(format!("{width} × {height} px"))
                                        .size(10.5)
                                        .color(p.text_muted),
                                );
                            }
                            InspectorContent::Text {
                                snippet,
                                truncated,
                                line_count,
                            } => {
                                Frame::new()
                                    .fill(p.bg_elevated)
                                    .stroke(Stroke::new(1.0_f32, p.border))
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(Margin::symmetric(6, 5))
                                    .show(ui, |ui| {
                                        ScrollArea::both()
                                            .id_salt("text_preview_scroll")
                                            .max_height(190.0)
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(snippet)
                                                            .monospace()
                                                            .size(10.5)
                                                            .color(p.text_secondary),
                                                    )
                                                    .wrap_mode(egui::TextWrapMode::Extend),
                                                );
                                            });
                                    });
                                if *truncated {
                                    ui.label(
                                        RichText::new(format!("Truncated ({line_count}+ lines)"))
                                            .size(10.0)
                                            .color(p.text_muted),
                                    );
                                }
                            }
                            InspectorContent::Hex { dump, note } => {
                                if let Some(n) = note {
                                    ui.label(RichText::new(n).size(11.0).color(p.text_secondary));
                                }
                                Frame::new()
                                    .fill(p.bg_elevated)
                                    .stroke(Stroke::new(1.0_f32, p.border))
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(Margin::symmetric(6, 5))
                                    .show(ui, |ui| {
                                        ScrollArea::horizontal()
                                            .id_salt("hex_preview_scroll")
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(dump)
                                                            .monospace()
                                                            .size(9.5)
                                                            .color(p.text_secondary),
                                                    )
                                                    .wrap_mode(egui::TextWrapMode::Extend),
                                                );
                                            });
                                    });
                            }
                            InspectorContent::FolderSummary {
                                direct_items,
                                direct_dirs,
                                direct_files,
                            } => {
                                meta_kv(ui, "Direct items", &format_count(*direct_items), p);
                                meta_kv(ui, "Subfolders", &format_count(*direct_dirs), p);
                                meta_kv(ui, "Files", &format_count(*direct_files), p);
                            }
                            InspectorContent::Error(err) => {
                                ui.label(RichText::new(err).size(11.0).color(p.danger));
                            }
                            InspectorContent::None => {}
                        }
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(4.0);
                    section_heading(ui, "METADATA", p);
                    meta_kv(ui, "Category", entry.category.long_label(), p);
                    meta_kv(ui, "Format", &entry.description, p);
                    meta_kv(ui, "MIME", &entry.mime, p);
                    if let Some(ref orig) = entry.restore_target {
                        meta_kv(ui, "Origin", &orig.to_string_lossy(), p);
                    }
                    if let Some(ref ml) = entry.magic_label {
                        meta_kv(ui, "Signature", ml, p);
                    }
                    if let Some(sz) = entry.display_size() {
                        meta_kv(
                            ui,
                            "Size",
                            &format!("{} ({} B)", format_size(sz), format_count(sz as usize)),
                            p,
                        );
                    }
                    meta_kv(ui, "Modified", &format_datetime(entry.modified), p);
                    meta_kv(ui, "Created", &format_datetime(entry.created), p);
                    meta_kv(ui, "Accessed", &format_datetime(entry.accessed), p);
                    let mut flags = Vec::new();
                    if entry.attrs.readonly {
                        flags.push("Read-only");
                    }
                    if entry.attrs.hidden {
                        flags.push("Hidden");
                    }
                    if entry.attrs.system {
                        flags.push("System");
                    }
                    if entry.attrs.archive {
                        flags.push("Archive");
                    }
                    if entry.attrs.reparse_point {
                        flags.push("Link/Junction");
                    }
                    if !flags.is_empty() {
                        meta_kv(ui, "Attributes", &flags.join(", "), p);
                    }
                });
            });
    }

    fn ui_main_pane(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        CentralPanel::default()
            .frame(Frame::new().fill(p.bg_canvas).inner_margin(Margin::symmetric(8, 6)))
            .show(ctx, |ui| {
                if let Some(ref err) = self.scan_error {
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(p.warn.r(), p.warn.g(), p.warn.b(), 22))
                        .stroke(Stroke::new(1.0_f32, p.warn))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.label(RichText::new(err).size(12.0).color(p.warn));
                        });
                    ui.add_space(4.0);
                }

                if self.filtered_indices.is_empty() {
                    ui.centered_and_justified(|ui| {
                        if self.scanning || self.compute_in_flight {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Loading files safely in background...");
                            });
                        } else if self.entries.is_empty() {
                            let empty_msg = match self.scope {
                                BrowseScope::RecycleBin => "Recycle Bin is empty (or protected SIDs were skipped).",
                                _ => "This folder is empty.",
                            };
                            ui.label(RichText::new(empty_msg).size(13.5).color(p.text_muted));
                        } else {
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("No items match the current filters.")
                                        .size(13.5)
                                        .color(p.text_muted),
                                );
                                ui.add_space(6.0);
                                if ui.button("Clear all filters").clicked() {
                                    self.filter.clear();
                                    self.schedule_compute(ctx, 0.0);
                                }
                            });
                        }
                    });
                    return;
                }

                match self.settings.view_mode {
                    ViewMode::Details => self.ui_details_table(ctx, ui),
                    ViewMode::Grouped => self.ui_grouped_view(ctx, ui),
                    ViewMode::Grid => self.ui_grid_view(ctx, ui),
                }
            });
    }

    fn ui_details_table(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        let p = self.palette;
        let show_folder_col = self.recursive || self.scope != BrowseScope::Folder;
        let row_height = 25.0;
        let row_count = self.filtered_indices.len();

        let mut click_action: Option<(PathBuf, bool, bool)> = None;
        let mut check_toggle: Option<PathBuf> = None;
        let mut open_action: Option<PathBuf> = None;
        let mut context_action: Option<ContextCmd> = None;
        let mut sort_click: Option<(SortColumn, bool)> = None;

        let mut builder = TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(24.0)) // Checkbox
            .column(Column::remainder().at_least(200.0).clip(true))
            .column(Column::initial(84.0).at_least(68.0).clip(true))
            .column(Column::initial(80.0).at_least(60.0).clip(true))
            .column(Column::initial(56.0).at_least(42.0).clip(true))
            .column(Column::initial(150.0).at_least(86.0).clip(true))
            .column(Column::initial(86.0).at_least(62.0).clip(true))
            .column(Column::initial(132.0).at_least(96.0).clip(true));

        if show_folder_col {
            builder = builder.column(Column::initial(160.0).at_least(90.0).clip(true));
        }

        let shift_held = ctx.input(|i| i.modifiers.shift);
        let entries = &self.entries;
        let indices = &self.filtered_indices;
        let selected_set = &self.selected;
        let pinned_list = &self.settings.pinned;
        let cur_sort = self.settings.sort;

        builder
            .header(26.0, |mut header| {
                header.col(|ui| {
                    let all_sel = !indices.is_empty() && indices.iter().all(|&i| selected_set.contains(&entries[i].path));
                    let mut checked = all_sel;
                    if ui
                        .checkbox(&mut checked, "")
                        .on_hover_text("Toggle select all visible rows")
                        .changed()
                    {
                        if checked {
                            click_action = Some((PathBuf::from("__SELECT_ALL__"), false, false));
                        } else {
                            click_action = Some((PathBuf::from("__CLEAR_ALL__"), false, false));
                        }
                    }
                });
                let cols: Vec<(SortColumn, &str)> = if show_folder_col {
                    vec![
                        (SortColumn::Name, "Name"),
                        (SortColumn::Importance, "Status"),
                        (SortColumn::Category, "Type"),
                        (SortColumn::Extension, "Ext"),
                        (SortColumn::Category, "Format"),
                        (SortColumn::Size, "Size"),
                        (SortColumn::Modified, if self.scope == BrowseScope::RecycleBin { "Deleted" } else { "Modified" }),
                        (SortColumn::Path, if self.scope == BrowseScope::RecycleBin { "Original Folder" } else { "Folder" }),
                    ]
                } else {
                    vec![
                        (SortColumn::Name, "Name"),
                        (SortColumn::Importance, "Status"),
                        (SortColumn::Category, "Type"),
                        (SortColumn::Extension, "Ext"),
                        (SortColumn::Category, "Format"),
                        (SortColumn::Size, "Size"),
                        (SortColumn::Modified, "Modified"),
                    ]
                };
                for (col, title) in cols {
                    header.col(|ui| {
                        let show_arrow = title != "Format";
                        let arrow = if show_arrow && cur_sort.primary == col {
                            if cur_sort.primary_asc { " ▲" } else { " ▼" }
                        } else if show_arrow && cur_sort.secondary.map(|s| s.0) == Some(col) {
                            if cur_sort.secondary.unwrap().1 { " ·▲" } else { " ·▼" }
                        } else {
                            ""
                        };
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(format!("{title}{arrow}"))
                                        .size(11.5)
                                        .strong()
                                        .color(p.text_secondary),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            sort_click = Some((col, shift_held));
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(row_height, row_count, |mut row| {
                    let entry = &entries[indices[row.index()]];
                    let is_sel = selected_set.contains(&entry.path);
                    row.set_selected(is_sel);
                    let cat_col = category_color(entry.category, p.dark);
                    let tag_col = p.safety_color(entry.safety.primary);

                    row.col(|ui| {
                        let mut chk = is_sel;
                        if ui.checkbox(&mut chk, "").changed() {
                            check_toggle = Some(entry.path.clone());
                        }
                    });

                    row.col(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::new(15.0, 15.0), Sense::hover());
                        paint_category_icon(ui.painter(), icon_rect, entry.category, p.dark);
                        let name_col = if entry.attrs.hidden {
                            p.text_secondary
                        } else {
                            p.text_primary
                        };
                        let resp = ui.add(
                            egui::Label::new(RichText::new(&entry.name).size(12.2).color(name_col))
                                .truncate()
                                .sense(Sense::click()),
                        );
                        if resp.clicked() {
                            let mods = ui.input(|i| i.modifiers);
                            click_action = Some((entry.path.clone(), mods.ctrl, mods.shift));
                        }
                        if resp.double_clicked() {
                            open_action = Some(entry.path.clone());
                        }
                        if let Some(cmd) = entry_context_menu(resp, entry, pinned_list, p) {
                            context_action = Some(cmd);
                        }
                    });

                    row.col(|ui| {
                        badge_resp(ui, entry.safety.primary.label(), tag_col)
                            .on_hover_text(&entry.safety.reason);
                    });

                    row.col(|ui| {
                        badge(ui, entry.category.label(), cat_col);
                    });

                    row.col(|ui| {
                        if !entry.ext.is_empty() {
                            ui.label(
                                RichText::new(format!(".{}", entry.ext))
                                    .monospace()
                                    .size(11.0)
                                    .color(p.text_secondary),
                            );
                        }
                    });

                    row.col(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&entry.description)
                                    .size(11.2)
                                    .color(p.text_muted),
                            )
                            .truncate(),
                        );
                    });

                    row.col(|ui| {
                        let txt = entry
                            .display_size()
                            .map(format_size)
                            .unwrap_or_else(|| "—".into());
                        ui.label(
                            RichText::new(txt)
                                .monospace()
                                .size(11.0)
                                .color(p.text_secondary),
                        );
                    });

                    row.col(|ui| {
                        ui.label(
                            RichText::new(format_datetime(entry.modified))
                                .monospace()
                                .size(10.5)
                                .color(p.text_muted),
                        );
                    });

                    if show_folder_col {
                        row.col(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&entry.rel_parent)
                                        .size(11.0)
                                        .color(p.text_muted),
                                )
                                .truncate(),
                            );
                        });
                    }
                });
            });

        if let Some((col, multi)) = sort_click {
            self.settings.sort.toggle_column(col, multi);
            self.settings.save();
            self.schedule_compute(ctx, 0.0);
        }
        if let Some(p_chk) = check_toggle {
            self.select_entry(ctx, &p_chk, true, false);
        }
        if let Some((path, ctrl, shift)) = click_action {
            if path.as_os_str() == "__SELECT_ALL__" {
                for &idx in &self.filtered_indices {
                    self.selected.insert(self.entries[idx].path.clone());
                }
            } else if path.as_os_str() == "__CLEAR_ALL__" {
                self.selected.clear();
                self.preview.clear_preview();
            } else {
                self.select_entry(ctx, &path, ctrl, shift);
            }
        }
        if let Some(path) = open_action {
            self.activate_entry(ctx, &path);
        }
        if let Some(cmd) = context_action {
            self.execute_context_cmd(ctx, cmd);
        }
    }

    fn ui_grouped_view(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        let p = self.palette;
        let mut click_action: Option<(PathBuf, bool, bool)> = None;
        let mut open_action: Option<PathBuf> = None;
        let mut context_action: Option<ContextCmd> = None;

        ScrollArea::vertical().id_salt("grouped_scroll").show(ui, |ui| {
            let group_cap = self.filtered_indices.len().min(35_000);
            let slice = &self.filtered_indices[..group_cap];
            match self.settings.group_by {
                GroupBy::Category => {
                    let mut groups: BTreeMap<FileCategory, Vec<usize>> = BTreeMap::new();
                    for &idx in slice {
                        groups.entry(self.entries[idx].category).or_default().push(idx);
                    }
                    for (cat, idxs) in groups {
                        let col = category_color(cat, p.dark);
                        let collapsed = self.collapsed_cats.contains(&cat);
                        if render_group_header(ui, &self.entries, &idxs, cat.long_label(), col, collapsed, p, ("gc", cat)) {
                            if !self.collapsed_cats.remove(&cat) {
                                self.collapsed_cats.insert(cat);
                            }
                        }
                        if !collapsed {
                            render_group_rows(ui, &self.entries, &idxs, &self.selected, &self.settings.pinned, p, &mut click_action, &mut open_action, &mut context_action);
                        }
                    }
                }
                GroupBy::Status => {
                    let mut groups: BTreeMap<SafetyTag, Vec<usize>> = BTreeMap::new();
                    for &idx in slice {
                        groups.entry(self.entries[idx].safety.primary).or_default().push(idx);
                    }
                    for (tag, idxs) in groups {
                        let col = p.safety_color(tag);
                        let collapsed = self.collapsed_tags.contains(&tag);
                        if render_group_header(ui, &self.entries, &idxs, tag.label(), col, collapsed, p, ("gt", tag)) {
                            if !self.collapsed_tags.remove(&tag) {
                                self.collapsed_tags.insert(tag);
                            }
                        }
                        if !collapsed {
                            render_group_rows(ui, &self.entries, &idxs, &self.selected, &self.settings.pinned, p, &mut click_action, &mut open_action, &mut context_action);
                        }
                    }
                }
                GroupBy::Extension => {
                    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
                    for &idx in slice {
                        let key = if self.entries[idx].is_dir {
                            "Folders".to_string()
                        } else if self.entries[idx].ext.is_empty() {
                            "(no extension)".to_string()
                        } else {
                            format!(".{}", self.entries[idx].ext)
                        };
                        groups.entry(key).or_default().push(idx);
                    }
                    for (ext, idxs) in groups {
                        let col = category_color(self.entries[idxs[0]].category, p.dark);
                        let collapsed = self.collapsed_exts.contains(&ext);
                        if render_group_header(ui, &self.entries, &idxs, &ext, col, collapsed, p, ("ge", ext.clone())) {
                            if !self.collapsed_exts.remove(&ext) {
                                self.collapsed_exts.insert(ext);
                            }
                        }
                        if !collapsed {
                            render_group_rows(ui, &self.entries, &idxs, &self.selected, &self.settings.pinned, p, &mut click_action, &mut open_action, &mut context_action);
                        }
                    }
                }
            }
            if self.filtered_indices.len() > group_cap {
                ui.label(
                    RichText::new(format!(
                        "Grouped view sampled first {} of {} items for speed. Use Table view or sidebar Type filters to see all.",
                        format_count(group_cap),
                        format_count(self.filtered_indices.len())
                    ))
                    .size(11.0)
                    .color(p.text_muted),
                );
            }
        });

        if let Some((path, ctrl, shift)) = click_action {
            self.select_entry(ctx, &path, ctrl, shift);
        }
        if let Some(path) = open_action {
            self.activate_entry(ctx, &path);
        }
        if let Some(cmd) = context_action {
            self.execute_context_cmd(ctx, cmd);
        }
    }

    fn ui_grid_view(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        let p = self.palette;
        let card_w = self.settings.thumbnail_size;
        let card_h = card_w + 46.0;
        let spacing = 10.0;
        let cols = ((ui.available_width() + spacing) / (card_w + spacing)).floor().max(1.0) as usize;
        let cap = self.filtered_indices.len().min(600);
        let rows = (cap + cols - 1) / cols;

        let mut click_action: Option<(PathBuf, bool, bool)> = None;
        let mut open_action: Option<PathBuf> = None;
        let mut context_action: Option<ContextCmd> = None;

        let entries = &self.entries;
        let indices = &self.filtered_indices;
        let selected_set = &self.selected;
        let pinned_list = &self.settings.pinned;
        let preview = &mut self.preview;

        ScrollArea::vertical().id_salt("grid_scroll").show_rows(ui, card_h + spacing, rows, |ui, range| {
            for r in range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = spacing;
                    for c in 0..cols {
                        let pos = r * cols + c;
                        if pos >= cap {
                            break;
                        }
                        let entry = &entries[indices[pos]];
                        let selected = selected_set.contains(&entry.path);
                        let col = category_color(entry.category, p.dark);
                        let tag_col = p.safety_color(entry.safety.primary);

                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                        let bg = if selected {
                            p.bg_selected
                        } else if resp.hovered() {
                            p.bg_hover
                        } else {
                            p.bg_panel
                        };
                        ui.painter().rect_filled(rect, 6.0, bg);
                        ui.painter().rect_stroke(
                            rect,
                            6.0,
                            Stroke::new(1.0_f32, if selected { p.accent } else { p.border }),
                            StrokeKind::Inside,
                        );

                        let thumb_area = egui::Rect::from_min_size(
                            rect.min + Vec2::new(8.0, 8.0),
                            Vec2::new(card_w - 16.0, card_w - 22.0),
                        );
                        if let Some(tex) = preview.get_thumb(ctx, &entry.path, &entry.ext) {
                            let sz = tex.size_vec2();
                            let scale = (thumb_area.width() / sz.x)
                                .min(thumb_area.height() / sz.y)
                                .min(1.0);
                            let img_rect =
                                egui::Rect::from_center_size(thumb_area.center(), sz * scale);
                            ui.painter().image(
                                tex.id(),
                                img_rect,
                                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            let icon_sz = (thumb_area.height() * 0.54).clamp(32.0, 52.0);
                            paint_category_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(
                                    thumb_area.center(),
                                    Vec2::splat(icon_sz),
                                ),
                                entry.category,
                                p.dark,
                            );
                        }

                        if entry.safety.primary != SafetyTag::Standard {
                            ui.painter().circle_filled(
                                egui::pos2(rect.left() + 10.0, rect.top() + 10.0),
                                4.0,
                                tag_col,
                            );
                        }

                        let tag = if !entry.ext.is_empty() {
                            entry.ext.to_ascii_uppercase()
                        } else {
                            entry.category.short_tag().to_string()
                        };
                        ui.painter().text(
                            egui::pos2(rect.right() - 8.0, rect.top() + 7.0),
                            egui::Align2::RIGHT_TOP,
                            tag,
                            egui::FontId::monospace(9.5),
                            col,
                        );

                        let text_rect = egui::Rect::from_min_max(
                            egui::pos2(rect.left() + 8.0, rect.bottom() - 38.0),
                            egui::pos2(rect.right() - 8.0, rect.bottom() - 6.0),
                        );
                        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(text_rect), |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&entry.name).size(11.5).color(p.text_primary),
                                )
                                .truncate(),
                            );
                            ui.label(
                                RichText::new(
                                    entry
                                        .display_size()
                                        .map(format_size)
                                        .unwrap_or_else(|| "Folder".into()),
                                )
                                .size(10.0)
                                .color(p.text_muted),
                            );
                        });

                        if resp.clicked() {
                            let m = ui.input(|i| i.modifiers);
                            click_action = Some((entry.path.clone(), m.ctrl, m.shift));
                        }
                        if resp.double_clicked() {
                            open_action = Some(entry.path.clone());
                        }
                        if let Some(cmd) = entry_context_menu(resp, entry, pinned_list, p) {
                            context_action = Some(cmd);
                        }
                    }
                });
                ui.add_space(spacing);
            }
        });

        if let Some((path, ctrl, shift)) = click_action {
            self.select_entry(ctx, &path, ctrl, shift);
        }
        if let Some(path) = open_action {
            self.activate_entry(ctx, &path);
        }
        if let Some(cmd) = context_action {
            self.execute_context_cmd(ctx, cmd);
        }
    }

    fn ui_transfer_bar(&mut self, ctx: &egui::Context) {
        let Some(ref tr) = self.active_transfer else {
            return;
        };
        let p = self.palette;
        let frac = if tr.bytes_total > 0 {
            (tr.bytes_done as f64 / tr.bytes_total as f64).clamp(0.0, 1.0) as f32
        } else if tr.files_total > 0 {
            (tr.files_done as f32 / tr.files_total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut cancel_clicked = false;
        TopBottomPanel::bottom("transfer_bar")
            .frame(
                Frame::new()
                    .fill(p.bg_elevated)
                    .inner_margin(Margin::symmetric(10, 5))
                    .stroke(Stroke::new(1.0_f32, p.accent)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(format!(
                            "{}: {} ({}/{})",
                            tr.op.verb(),
                            tr.current_name,
                            tr.files_done,
                            tr.files_total
                        ))
                        .size(11.5)
                        .strong(),
                    );
                    ui.add(egui::ProgressBar::new(frac).desired_width(180.0).show_percentage());
                    ui.label(
                        RichText::new(format!(
                            "{} / {} · {}",
                            format_size(tr.bytes_done),
                            format_size(tr.bytes_total),
                            format_speed(tr.speed_bps)
                        ))
                        .size(11.0)
                        .color(p.text_secondary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Cancel").clicked() {
                            cancel_clicked = true;
                        }
                    });
                });
            });
        if cancel_clicked {
            tr.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn ui_status_bar(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::new()
                    .fill(p.bg_panel)
                    .inner_margin(Margin::symmetric(10, 4))
                    .stroke(Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.scanning {
                        ui.spinner();
                        ui.label(
                            RichText::new(format!(
                                "Scanning... {} items",
                                format_count(self.entries.len())
                            ))
                            .size(11.0)
                            .color(p.accent),
                        );
                    } else if self.compute_in_flight {
                        ui.spinner();
                        ui.label(RichText::new("Sorting...").size(11.0).color(p.accent));
                    } else {
                        let shown = format_count(self.filtered_indices.len());
                        let total = format_count(self.entries.len());
                        let ms = self
                            .scan_elapsed_ms
                            .map(|m| format!(" · {m} ms"))
                            .unwrap_or_default();
                        let skip_txt = if self.skipped_dirs > 0 {
                            format!(" · {} protected skipped", self.skipped_dirs)
                        } else {
                            String::new()
                        };
                        ui.label(
                            RichText::new(format!(
                                "{shown} / {total} items · {}{ms}{skip_txt}",
                                format_size(self.total_visible_bytes)
                            ))
                            .size(11.0)
                            .color(p.text_secondary),
                        );
                    }

                    if !self.selected.is_empty() {
                        ui.separator();
                        ui.label(
                            RichText::new(format!("{} selected", self.selected.len()))
                                .size(11.0)
                                .color(p.accent),
                        );
                    }

                    if let Some((ref msg, exp, is_err)) = self.status_toast {
                        if ctx.input(|i| i.time) < exp {
                            ui.separator();
                            ui.label(
                                RichText::new(msg)
                                    .size(11.0)
                                    .color(if is_err { p.danger } else { p.ok }),
                            );
                        } else {
                            self.status_toast = None;
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(Button::new(RichText::new("Help").size(11.0)).frame(false))
                            .clicked()
                        {
                            self.modal = Some(Modal::Help);
                        }
                        ui.label(
                            RichText::new(format!("{} formats + WinReg + Safe Guard", known_extension_count()))
                                .size(10.5)
                                .color(p.text_muted),
                        );
                    });
                });
            });
    }

    fn execute_context_cmd(&mut self, ctx: &egui::Context, cmd: ContextCmd) {
        match cmd {
            ContextCmd::Open(p) => self.activate_entry(ctx, &p),
            ContextCmd::Restore(p) => {
                if let Some(idx) = self.find_entry_idx(&p) {
                    let e = self.entries[idx].clone();
                    self.restore_from_recycle(ctx, &e);
                }
            }
            ContextCmd::Reveal(p) => reveal_in_explorer(&p),
            ContextCmd::Terminal(p) => {
                let is_dir = self
                    .find_entry_idx(&p)
                    .map(|i| self.entries[i].is_dir)
                    .unwrap_or(false);
                let dir = if is_dir {
                    p
                } else {
                    p.parent().unwrap_or(&self.current_dir).to_path_buf()
                };
                open_terminal_here(&dir);
            }
            ContextCmd::CopyPath(p) => {
                ctx.copy_text(p.to_string_lossy().into_owned());
                self.toast(ctx, "Path copied".into(), false);
            }
            ContextCmd::CopyName(p) => {
                if let Some(n) = p.file_name() {
                    ctx.copy_text(n.to_string_lossy().into_owned());
                    self.toast(ctx, "Name copied".into(), false);
                }
            }
            ContextCmd::CopyFile(p) => {
                let paths = self.selected_or_single(p);
                self.toast(ctx, format!("Copied {} item(s)", paths.len()), false);
                self.clipboard = Some(FileClipboard {
                    mode: ClipboardMode::Copy,
                    paths,
                });
            }
            ContextCmd::CutFile(p) => {
                if !self.guard_read_only(ctx) {
                    let paths = self.selected_or_single(p);
                    self.toast(ctx, format!("Cut {} item(s)", paths.len()), false);
                    self.clipboard = Some(FileClipboard {
                        mode: ClipboardMode::Cut,
                        paths,
                    });
                }
            }
            ContextCmd::Transfer(p, op) => {
                let paths = self.selected_or_single(p);
                self.open_transfer_modal(ctx, op, paths);
            }
            ContextCmd::ShowRelated(p, show_rel) => {
                if let Some(idx) = self.find_entry_idx(&p) {
                    let e = self.entries[idx].clone();
                    self.set_related_from_entry(ctx, &e, show_rel);
                }
            }
            ContextCmd::Rename(p) => {
                if !self.guard_read_only(ctx) {
                    let name = p
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.modal = Some(Modal::Rename { path: p, name });
                }
            }
            ContextCmd::Delete(p) => {
                let paths = self.selected_or_single(p);
                self.request_delete(ctx, paths, false);
            }
            ContextCmd::CalcSize(p) => {
                let ctx_c = ctx.clone();
                spawn_folder_size(p, self.scan_tx.clone(), move || ctx_c.request_repaint());
            }
            ContextCmd::Pin(p) => self.toggle_pin(&p),
        }
    }

    fn selected_or_single(&self, p: PathBuf) -> Vec<PathBuf> {
        if self.selected.contains(&p) {
            self.selected.iter().cloned().collect()
        } else {
            vec![p]
        }
    }

    fn ui_modals(&mut self, ctx: &egui::Context) {
        let Some(mut modal) = self.modal.take() else {
            return;
        };
        let p = self.palette;
        let mut keep_open = true;

        match &mut modal {
            Modal::ConfirmRiskyOpen {
                path,
                name,
                reason,
                magic,
            } => {
                egui::Window::new("Safe Guard — Risky File Warning")
                    .collapsible(false)
                    .resizable(false)
                    .default_width(440.0)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .order(Order::Foreground)
                    .show(ctx, |ui| {
                        ui.label(
                            RichText::new("This file is flagged as potentially risky.")
                                .size(13.5)
                                .strong()
                                .color(p.danger),
                        );
                        ui.add_space(6.0);
                        meta_kv(ui, "File", name, p);
                        meta_kv(ui, "Reason", reason, p);
                        if let Some(ref m) = magic {
                            meta_kv(ui, "Real Header", m, p);
                        }
                        meta_kv(ui, "Path", &path.to_string_lossy(), p);
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Safe)").clicked() {
                                keep_open = false;
                            }
                            if ui.button("Reveal in Explorer").clicked() {
                                reveal_in_explorer(path);
                                keep_open = false;
                            }
                            if ui
                                .button(RichText::new("Open Anyway").color(p.danger))
                                .clicked()
                            {
                                if let Err(e) = open_with_default(path) {
                                    self.toast(ctx, format!("Could not open: {e}"), true);
                                }
                                keep_open = false;
                            }
                        });
                    });
            }
            Modal::Transfer {
                sources,
                op,
                dest,
                preserve_structure,
            } => {
                let mut start_now = None;
                egui::Window::new("Backup / Transfer Files")
                    .collapsible(false)
                    .resizable(false)
                    .default_width(500.0)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .order(Order::Foreground)
                    .show(ctx, |ui| {
                        ui.label(RichText::new(format!("{} item(s) selected", sources.len())).strong());
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Action:");
                            ui.radio_value(op, TransferOp::Copy, "Copy (safe backup)");
                            ui.radio_value(op, TransferOp::Move, "Move (transfer & remove)");
                        });
                        ui.checkbox(
                            preserve_structure,
                            "Preserve original drive & folder structure (recommended for backups)",
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label("If file exists:");
                            for pol in [
                                ConflictPolicy::AutoRename,
                                ConflictPolicy::Overwrite,
                                ConflictPolicy::Skip,
                            ] {
                                if ui
                                    .radio_value(&mut self.settings.conflict_policy, pol, pol.label())
                                    .clicked()
                                {
                                    self.settings.save();
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.label("Destination folder (e.g. your external hard drive):");
                        ui.add(egui::TextEdit::singleline(dest).desired_width(470.0));
                        ui.add_space(6.0);
                        ui.label(RichText::new("Quick destinations:").size(11.0).color(p.text_muted));
                        ui.horizontal_wrapped(|ui| {
                            for (lbl, path) in &self.quick_access {
                                if ui.small_button(lbl).clicked() {
                                    *dest = path.to_string_lossy().into_owned();
                                }
                            }
                            for d in &self.drives {
                                let label = if d.label.is_empty() {
                                    format!("{}:\\", d.letter)
                                } else {
                                    format!("{}: ({})", d.letter, d.label)
                                };
                                if ui.small_button(label).clicked() {
                                    *dest = format!("{}:\\StrataBackup", d.letter);
                                }
                            }
                            for pin in &self.settings.pinned {
                                let name = pin
                                    .file_name()
                                    .map(|s| s.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| pin.to_string_lossy().into_owned());
                                if ui.small_button(name).clicked() {
                                    *dest = pin.to_string_lossy().into_owned();
                                }
                            }
                        });
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let btn_lbl = match *op {
                                TransferOp::Copy => "Start Backup Copy",
                                TransferOp::Move => "Start Move",
                            };
                            if ui.button(RichText::new(btn_lbl).strong().color(p.accent)).clicked() {
                                let dest_pb = PathBuf::from(dest.trim());
                                start_now = Some((*op, sources.clone(), dest_pb, *preserve_structure));
                                keep_open = false;
                            }
                            if ui.button("Cancel").clicked() {
                                keep_open = false;
                            }
                        });
                    });
                if let Some((t_op, t_src, t_dest, pres)) = start_now {
                    self.start_transfer(ctx, t_op, t_src, t_dest, pres);
                }
            }
            Modal::NewFolder(name) => {
                egui::Window::new("New Folder")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ctx, |ui| {
                        let resp = ui.text_edit_singleline(name);
                        resp.request_focus();
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let submit = ui.button("Create").clicked()
                                || (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                            if submit && !name.trim().is_empty() {
                                match std::fs::create_dir_all(self.current_dir.join(name.trim())) {
                                    Ok(()) => {
                                        self.toast(ctx, "Folder created".into(), false);
                                        self.start_scan(ctx);
                                    }
                                    Err(e) => self.toast(ctx, format!("Error: {e}"), true),
                                }
                                keep_open = false;
                            }
                            if ui.button("Cancel").clicked() {
                                keep_open = false;
                            }
                        });
                    });
            }
            Modal::NewFile(name) => {
                egui::Window::new("New Empty File")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ctx, |ui| {
                        let resp = ui.text_edit_singleline(name);
                        resp.request_focus();
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let submit = ui.button("Create").clicked()
                                || (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                            if submit && !name.trim().is_empty() {
                                match std::fs::File::create(self.current_dir.join(name.trim())) {
                                    Ok(_) => {
                                        self.toast(ctx, "File created".into(), false);
                                        self.start_scan(ctx);
                                    }
                                    Err(e) => self.toast(ctx, format!("Error: {e}"), true),
                                }
                                keep_open = false;
                            }
                            if ui.button("Cancel").clicked() {
                                keep_open = false;
                            }
                        });
                    });
            }
            Modal::Rename { path, name } => {
                egui::Window::new("Rename")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ctx, |ui| {
                        let resp = ui.text_edit_singleline(name);
                        resp.request_focus();
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let submit = ui.button("Rename").clicked()
                                || (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                            if submit && !name.trim().is_empty() {
                                if let Some(parent) = path.parent() {
                                    let dest = parent.join(name.trim());
                                    match std::fs::rename(&*path, &dest) {
                                        Ok(()) => {
                                            self.toast(ctx, "Renamed".into(), false);
                                            self.selected.clear();
                                            self.selected.insert(dest);
                                            self.start_scan(ctx);
                                        }
                                        Err(e) => self.toast(ctx, format!("Rename failed: {e}"), true),
                                    }
                                }
                                keep_open = false;
                            }
                            if ui.button("Cancel").clicked() {
                                keep_open = false;
                            }
                        });
                    });
            }
            Modal::ConfirmDelete {
                paths,
                permanent,
                has_system,
                confirmed_system,
            } => {
                egui::Window::new(if *has_system {
                    "Safe Guard — System File Delete Warning"
                } else if *permanent {
                    "Delete Permanently"
                } else {
                    "Move to Recycle Bin"
                })
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "{} {} item(s)?",
                        if *permanent {
                            "Permanently delete"
                        } else {
                            "Send to Windows Recycle Bin"
                        },
                        paths.len()
                    ));
                    if *has_system {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Warning: selection includes protected Windows/system files.")
                                .size(11.5)
                                .color(p.danger),
                        );
                        ui.checkbox(confirmed_system, "I understand this may affect Windows/apps");
                    }
                    ui.checkbox(permanent, "Permanent delete (bypass Recycle Bin)");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let allowed = !*has_system || *confirmed_system;
                        if ui
                            .add_enabled(allowed, Button::new(RichText::new("Delete").color(p.danger)))
                            .clicked()
                        {
                            let res: Result<(), String> = if *permanent {
                                paths.iter().try_for_each(|pt| {
                                    if pt.is_dir() {
                                        std::fs::remove_dir_all(pt).map_err(|e| e.to_string())
                                    } else {
                                        std::fs::remove_file(pt).map_err(|e| e.to_string())
                                    }
                                })
                            } else {
                                move_to_trash(paths)
                            };
                            match res {
                                Ok(()) => {
                                    self.toast(ctx, "Deleted".into(), false);
                                    self.selected.clear();
                                    self.preview.clear_preview();
                                    self.start_scan(ctx);
                                }
                                Err(e) => self.toast(ctx, format!("Delete failed: {e}"), true),
                            }
                            keep_open = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep_open = false;
                        }
                    });
                });
            }
            Modal::Analytics => {
                let mut open = true;
                let mut filter_cat: Option<FileCategory> = None;
                let mut filter_ext: Option<String> = None;
                egui::Window::new("Folder Analytics")
                    .open(&mut open)
                    .default_width(620.0)
                    .default_height(460.0)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .order(Order::Foreground)
                    .show(ctx, |ui| {
                        ScrollArea::vertical().show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} items · {} · Important: {} · Non-Imp: {} · Risky: {} · System: {}",
                                    format_count(self.entries.len()),
                                    format_size(self.total_bytes),
                                    self.safety_counts.important,
                                    self.safety_counts.non_important,
                                    self.safety_counts.risky,
                                    self.safety_counts.system,
                                ))
                                .strong(),
                            );
                            ui.add_space(8.0);
                            section_heading(ui, "BY CATEGORY", p);
                            let mut rows: Vec<(FileCategory, CategoryCount)> =
                                self.cat_stats.iter().map(|(&c, &s)| (c, s)).collect();
                            rows.sort_by(|a, b| b.1.bytes.cmp(&a.1.bytes).then_with(|| b.1.count.cmp(&a.1.count)));
                            let max_b = rows.iter().map(|r| r.1.bytes).max().unwrap_or(1).max(1);
                            for (cat, st) in rows {
                                let col = category_color(cat, p.dark);
                                let frac = st.bytes as f32 / max_b as f32;
                                ui.horizontal(|ui| {
                                    if ui.link(RichText::new(cat.long_label()).color(col)).clicked() {
                                        filter_cat = Some(cat);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!("{} · {}", format_count(st.count), format_size(st.bytes)))
                                                .monospace()
                                                .size(11.0)
                                                .color(p.text_secondary),
                                        );
                                        let (br, _) = ui.allocate_exact_size(Vec2::new(140.0, 7.0), Sense::hover());
                                        ui.painter().rect_filled(br, 3.0, p.bg_elevated);
                                        ui.painter().rect_filled(
                                            egui::Rect::from_min_size(br.min, Vec2::new((br.width() * frac).max(2.0), br.height())),
                                            3.0,
                                            col,
                                        );
                                    });
                                });
                            }
                            ui.add_space(10.0);
                            section_heading(ui, "TOP EXTENSIONS", p);
                            for (ext, cnt, bytes, cat) in self.ext_stats.iter().take(25).cloned() {
                                let col = category_color(cat, p.dark);
                                ui.horizontal(|ui| {
                                    let lbl = if ext == "(no ext)" { ext.clone() } else { format!(".{ext}") };
                                    if ui.link(RichText::new(lbl).monospace().color(col)).clicked() && ext != "(no ext)" {
                                        filter_ext = Some(ext);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!("{cnt} · {}", format_size(bytes)))
                                                .monospace()
                                                .size(11.0)
                                                .color(p.text_secondary),
                                        );
                                    });
                                });
                            }
                        });
                    });
                if let Some(c) = filter_cat {
                    self.filter.toggle_category(c);
                    self.schedule_compute(ctx, 0.0);
                    open = false;
                }
                if let Some(e) = filter_ext {
                    self.filter.selected_ext = Some(e);
                    self.schedule_compute(ctx, 0.0);
                    open = false;
                }
                keep_open = open;
            }
            Modal::Help => {
                let mut open = true;
                egui::Window::new("Strata Explorer v0.3 — Guide & Shortcuts")
                    .open(&mut open)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ctx, |ui| {
                        ui.label(RichText::new("Built-In Safe System").strong().color(p.ok));
                        ui.label("• Safe Guard warns before opening Risky files or deleting System files.");
                        ui.label("• Read-Only mode locks all edits while inspecting Windows or drives.");
                        ui.label("• All Drives & Recycle Bin scan safely off the UI thread (press Stop or Esc anytime).");
                        ui.add_space(8.0);
                        ui.label(RichText::new("Search Operators").strong().color(p.accent));
                        ui.monospace("type:pdf,image   tag:important,risky,system,temp");
                        ui.monospace("ext:png,docx     *.mkv     size:>25mb");
                        ui.add_space(8.0);
                        ui.label(RichText::new("Shortcuts").strong().color(p.accent));
                        for (k, d) in [
                            ("Ctrl+C / X / V", "Async buffered Copy / Cut / Paste"),
                            ("Ctrl+T", "Transfer Files dialog (any folder or drive)"),
                            ("Ctrl+F / Ctrl+L", "Search / Edit path"),
                            ("Esc", "Stop active scan / Clear selection"),
                            ("Ctrl+Click", "Multi-select files or multiple Type filters"),
                            ("Shift+Click", "Range select / Secondary column sort"),
                            ("Alt+← / → / ↑", "Back / Forward / Up"),
                            ("F2 / F5", "Rename / Refresh"),
                            ("Delete / Shift+Del", "Recycle Bin / Permanent delete"),
                        ] {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(k).monospace().strong().color(p.text_primary));
                                ui.label(RichText::new(format!("— {d}")).color(p.text_secondary));
                            });
                        }
                    });
                keep_open = open;
            }
        }

        if keep_open {
            self.modal = Some(modal);
        }
    }
}

impl eframe::App for StrataApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events(ctx);
        self.preview.poll(ctx);

        let now = ctx.input(|i| i.time);
        if now - self.last_drive_refresh > 25.0 {
            self.refresh_drives_async(ctx);
            self.last_drive_refresh = now;
        }

        self.handle_shortcuts(ctx);
        self.ui_top_toolbar(ctx);
        self.ui_filter_and_sort_bar(ctx);
        self.ui_status_bar(ctx);
        self.ui_transfer_bar(ctx);
        self.ui_sidebar(ctx);
        self.ui_inspector(ctx);
        self.ui_main_pane(ctx);
        self.ui_modals(ctx);
    }
}

enum ContextCmd {
    Open(PathBuf),
    Restore(PathBuf),
    Reveal(PathBuf),
    Terminal(PathBuf),
    CopyPath(PathBuf),
    CopyName(PathBuf),
    CopyFile(PathBuf),
    CutFile(PathBuf),
    Transfer(PathBuf, TransferOp),
    ShowRelated(PathBuf, bool),
    Rename(PathBuf),
    Delete(PathBuf),
    CalcSize(PathBuf),
    Pin(PathBuf),
}

fn entry_context_menu(
    resp: egui::Response,
    entry: &FileEntry,
    pinned: &[PathBuf],
    p: Palette,
) -> Option<ContextCmd> {
    let mut cmd = None;
    resp.context_menu(|ui| {
        if entry.restore_target.is_some() {
            if ui.button(RichText::new("Restore to Original Location").color(p.ok)).clicked() {
                cmd = Some(ContextCmd::Restore(entry.path.clone()));
                ui.close_menu();
            }
            ui.separator();
        } else if ui.button("Open").clicked() {
            cmd = Some(ContextCmd::Open(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Reveal in Windows Explorer").clicked() {
            cmd = Some(ContextCmd::Reveal(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Open Terminal Here").clicked() {
            cmd = Some(ContextCmd::Terminal(entry.path.clone()));
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Copy (Ctrl+C)").clicked() {
            cmd = Some(ContextCmd::CopyFile(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Cut (Ctrl+X)").clicked() {
            cmd = Some(ContextCmd::CutFile(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Transfer / Copy To… (Ctrl+T)").clicked() {
            cmd = Some(ContextCmd::Transfer(entry.path.clone(), TransferOp::Copy));
            ui.close_menu();
        }
        if ui.button("Move To…").clicked() {
            cmd = Some(ContextCmd::Transfer(entry.path.clone(), TransferOp::Move));
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Show Related Files").clicked() {
            cmd = Some(ContextCmd::ShowRelated(entry.path.clone(), true));
            ui.close_menu();
        }
        if ui.button("Show Non-Related Files").clicked() {
            cmd = Some(ContextCmd::ShowRelated(entry.path.clone(), false));
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Copy Path").clicked() {
            cmd = Some(ContextCmd::CopyPath(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Copy Name").clicked() {
            cmd = Some(ContextCmd::CopyName(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Rename (F2)").clicked() {
            cmd = Some(ContextCmd::Rename(entry.path.clone()));
            ui.close_menu();
        }
        if entry.is_dir {
            ui.separator();
            if ui.button("Calculate Folder Size").clicked() {
                cmd = Some(ContextCmd::CalcSize(entry.path.clone()));
                ui.close_menu();
            }
            let is_pin = pinned.contains(&entry.path);
            if ui.button(if is_pin { "Unpin" } else { "Pin to Sidebar" }).clicked() {
                cmd = Some(ContextCmd::Pin(entry.path.clone()));
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.button(RichText::new("Delete").color(p.danger)).clicked() {
            cmd = Some(ContextCmd::Delete(entry.path.clone()));
            ui.close_menu();
        }
    });
    cmd
}

// ── Shared UI Helpers ───────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn render_group_header(
    ui: &mut Ui,
    entries: &[Arc<FileEntry>],
    idxs: &[usize],
    title: &str,
    col: Color32,
    collapsed: bool,
    p: Palette,
    id_salt: impl std::hash::Hash,
) -> bool {
    let total_b: u64 = idxs.iter().map(|&i| entries[i].effective_size()).sum();
    let header = Frame::new()
        .fill(p.bg_panel)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if collapsed { "▸" } else { "▾" })
                        .size(12.5)
                        .color(p.text_muted),
                );
                ui.label(RichText::new(title).size(12.5).strong().color(col));
                badge(ui, &format!("{}", idxs.len()), col);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if total_b > 0 {
                        ui.label(
                            RichText::new(format_size(total_b))
                                .monospace()
                                .size(11.0)
                                .color(p.text_muted),
                        );
                    }
                });
            });
        });
    ui.interact(header.response.rect, Id::new(id_salt), Sense::click()).clicked()
}

#[allow(clippy::too_many_arguments)]
fn render_group_rows(
    ui: &mut Ui,
    entries: &[Arc<FileEntry>],
    idxs: &[usize],
    selected_set: &BTreeSet<PathBuf>,
    pinned_list: &[PathBuf],
    p: Palette,
    click_action: &mut Option<(PathBuf, bool, bool)>,
    open_action: &mut Option<PathBuf>,
    context_action: &mut Option<ContextCmd>,
) {
    let cap = idxs.len().min(250);
    for &idx in &idxs[..cap] {
        let entry = &entries[idx];
        let selected = selected_set.contains(&entry.path);
        let r = Frame::new()
            .fill(if selected { p.bg_selected } else { Color32::TRANSPARENT })
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(14, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                    paint_category_icon(ui.painter(), ir, entry.category, p.dark);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&entry.name).size(12.0).color(p.text_primary),
                        )
                        .truncate(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format_datetime(entry.modified))
                                .monospace()
                                .size(10.5)
                                .color(p.text_muted),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(
                                entry.display_size().map(format_size).unwrap_or_else(|| "—".into()),
                            )
                            .monospace()
                            .size(11.0)
                            .color(p.text_secondary),
                        );
                        ui.add_space(8.0);
                        badge(ui, entry.safety.primary.label(), p.safety_color(entry.safety.primary));
                    });
                });
            });
        let resp = ui.interact(r.response.rect, Id::new(("grp_item", &entry.path)), Sense::click());
        if resp.clicked() {
            let m = ui.input(|i| i.modifiers);
            *click_action = Some((entry.path.clone(), m.ctrl, m.shift));
        }
        if resp.double_clicked() {
            *open_action = Some(entry.path.clone());
        }
        if let Some(cmd) = entry_context_menu(resp, entry, pinned_list, p) {
            *context_action = Some(cmd);
        }
    }
    if idxs.len() > cap {
        ui.label(
            RichText::new(format!(
                "   … {} more items (use Table view to browse all)",
                format_count(idxs.len() - cap)
            ))
            .size(10.5)
            .color(p.text_muted),
        );
    }
    ui.add_space(5.0);
}

fn draw_pill(ui: &mut Ui, label: &str, count: usize, color: Color32, active: bool, p: Palette) -> bool {
    let fill = if active {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), if p.dark { 56 } else { 36 })
    } else {
        p.bg_panel
    };
    let border = if active { color } else { p.border };
    ui.add(
        Button::new(
            RichText::new(format!("{label}  {count}"))
                .size(11.2)
                .color(if active { p.text_primary } else { p.text_secondary }),
        )
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(11))
        .min_size(Vec2::new(0.0, 21.0)),
    )
    .clicked()
}

fn draw_pill_simple(ui: &mut Ui, label: &str, color: Color32, active: bool, p: Palette) -> bool {
    let fill = if active {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), if p.dark { 56 } else { 36 })
    } else {
        p.bg_panel
    };
    ui.add(
        Button::new(
            RichText::new(label)
                .size(11.2)
                .color(if active { p.text_primary } else { p.text_secondary }),
        )
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, if active { color } else { p.border }))
        .corner_radius(CornerRadius::same(11))
        .min_size(Vec2::new(0.0, 21.0)),
    )
    .clicked()
}

fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let _ = badge_resp(ui, text, color);
}

fn badge_resp(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 30);
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).strong().color(color))
        })
        .inner
}

fn section_heading(ui: &mut Ui, title: &str, p: Palette) {
    ui.label(RichText::new(title).size(10.0).strong().color(p.text_muted));
    ui.add_space(2.0);
}

fn sidebar_nav_row(ui: &mut Ui, label: &str, active: bool, p: Palette) -> bool {
    ui.add_sized(
        [ui.available_width(), 23.0],
        Button::new(
            RichText::new(label)
                .size(12.0)
                .color(if active { p.text_primary } else { p.text_secondary }),
        )
        .fill(if active { p.accent_soft } else { Color32::TRANSPARENT })
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(5)),
    )
    .clicked()
}

fn meta_kv(ui: &mut Ui, key: &str, val: &str, p: Palette) {
    meta_kv_color(ui, key, val, p.text_primary, p);
}

fn meta_kv_color(ui: &mut Ui, key: &str, val: &str, val_color: Color32, p: Palette) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [74.0, 16.0],
            egui::Label::new(RichText::new(key).size(11.0).color(p.text_muted)),
        );
        ui.add(egui::Label::new(RichText::new(val).size(11.0).color(val_color)).wrap());
    });
}

fn build_breadcrumbs(path: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut acc = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(pre) => {
                acc.push(pre.as_os_str());
                out.push((pre.as_os_str().to_string_lossy().into_owned(), acc.clone()));
            }
            Component::RootDir => {
                acc.push(comp.as_os_str());
                if let Some(last) = out.last_mut() {
                    last.1 = acc.clone();
                } else {
                    out.push(("\\".into(), acc.clone()));
                }
            }
            Component::Normal(n) => {
                acc.push(n);
                out.push((n.to_string_lossy().into_owned(), acc.clone()));
            }
            _ => {}
        }
    }
    out
}

fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        p.to_path_buf()
    }
}

fn hash_path(p: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    p.hash(&mut hasher);
    hasher.finish()
}
