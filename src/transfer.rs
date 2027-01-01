use crate::scanner::unique_dest_path;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferOp {
    Copy,
    Move,
}

impl TransferOp {
    pub fn verb(self) -> &'static str {
        match self {
            TransferOp::Copy => "Copying",
            TransferOp::Move => "Moving",
        }
    }

    pub fn past(self) -> &'static str {
        match self {
            TransferOp::Copy => "Copied",
            TransferOp::Move => "Moved",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConflictPolicy {
    #[default]
    AutoRename,
    Overwrite,
    Skip,
}

impl ConflictPolicy {
    pub fn label(self) -> &'static str {
        match self {
            ConflictPolicy::AutoRename => "Keep both (auto-rename)",
            ConflictPolicy::Overwrite => "Replace existing",
            ConflictPolicy::Skip => "Skip existing",
        }
    }
}

#[derive(Debug, Clone)]
pub enum TransferEvent {
    Progress {
        op: TransferOp,
        current_name: String,
        files_done: usize,
        files_total: usize,
        bytes_done: u64,
        bytes_total: u64,
        speed_bps: f64,
    },
    Finished {
        op: TransferOp,
        files_done: usize,
        skipped: usize,
        bytes_done: u64,
        elapsed_ms: u128,
        cancelled: bool,
        error: Option<String>,
        dest_dir: PathBuf,
    },
}

const BUF_SIZE: usize = 256 * 1024; // 256 KB streaming buffer: fast & lightweight

pub fn spawn_transfer(
    op: TransferOp,
    sources: Vec<PathBuf>,
    dest_dir: PathBuf,
    conflict: ConflictPolicy,
    preserve_structure: bool,
    cancel: Arc<AtomicBool>,
    tx: Sender<TransferEvent>,
    repaint: impl Fn() + Send + Sync + 'static,
) {
    let repaint = Arc::new(repaint);
    std::thread::spawn(move || {
        let start = Instant::now();
        let mut plan_files: Vec<(PathBuf, PathBuf, u64)> = Vec::new();
        let mut dirs_to_create: Vec<PathBuf> = Vec::new();
        let mut dirs_to_remove: Vec<PathBuf> = Vec::new();
        let mut bytes_total = 0u64;
        let mut fast_moved = 0usize;
        let mut skipped = 0usize;
        let mut first_err: Option<String> = None;

        // First handle instant same-volume Move via rename (zero byte copy!)
        for src in &sources {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let Some(name) = src.file_name().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            let raw_dest = if preserve_structure {
                preserved_dest_path(&dest_dir, src)
            } else {
                dest_dir.join(&name)
            };

            if op == TransferOp::Move && src == &raw_dest {
                skipped += 1;
                continue;
            }

            let target = match conflict {
                ConflictPolicy::AutoRename => {
                    if raw_dest.exists() {
                        let parent = raw_dest.parent().unwrap_or(&dest_dir);
                        unique_dest_path(parent, &name)
                    } else {
                        raw_dest
                    }
                }
                ConflictPolicy::Overwrite => raw_dest,
                ConflictPolicy::Skip => {
                    if raw_dest.exists() {
                        skipped += 1;
                        continue;
                    }
                    raw_dest
                }
            };

            if op == TransferOp::Move {
                if !target.exists() || conflict == ConflictPolicy::Overwrite {
                    if let Some(parent) = target.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    if fs::rename(src, &target).is_ok() {
                        fast_moved += 1;
                        continue;
                    }
                }
            }

            // Collect files for buffered streaming transfer
            collect_plan(
                src,
                &target,
                conflict,
                &mut plan_files,
                &mut dirs_to_create,
                &mut dirs_to_remove,
                &mut bytes_total,
                &mut skipped,
            );
        }

        for d in &dirs_to_create {
            if let Err(e) = fs::create_dir_all(d) {
                if first_err.is_none() {
                    first_err = Some(e.to_string());
                }
            }
        }

        let files_total = fast_moved + plan_files.len();
        let mut files_done = fast_moved;
        let mut bytes_done = 0u64;
        let mut buf = vec![0u8; BUF_SIZE];
        let mut last_ui = Instant::now();

        for (src, dest, _sz) in plan_files {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let cur_name = src
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();

            let res = stream_copy_file(&src, &dest, &mut buf, &cancel, &mut |chunk| {
                bytes_done = bytes_done.saturating_add(chunk);
                if last_ui.elapsed().as_millis() >= 60 {
                    let secs = start.elapsed().as_secs_f64().max(0.001);
                    let _ = tx.send(TransferEvent::Progress {
                        op,
                        current_name: cur_name.clone(),
                        files_done,
                        files_total,
                        bytes_done,
                        bytes_total,
                        speed_bps: bytes_done as f64 / secs,
                    });
                    repaint();
                    last_ui = Instant::now();
                }
            });

            match res {
                Ok(()) => {
                    if op == TransferOp::Move && !cancel.load(Ordering::Relaxed) {
                        if let Err(e) = fs::remove_file(&src) {
                            if first_err.is_none() {
                                first_err = Some(format!("Copied, but could not remove source: {e}"));
                            }
                        }
                    }
                    files_done += 1;
                }
                Err(e) => {
                    if !cancel.load(Ordering::Relaxed) && first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }

        // Remove empty source dirs after cross-volume move (deepest first)
        if op == TransferOp::Move && !cancel.load(Ordering::Relaxed) && first_err.is_none() {
            for d in dirs_to_remove.into_iter().rev() {
                let _ = fs::remove_dir(&d);
            }
        }

        let _ = tx.send(TransferEvent::Finished {
            op,
            files_done,
            skipped,
            bytes_done,
            elapsed_ms: start.elapsed().as_millis(),
            cancelled: cancel.load(Ordering::Relaxed),
            error: first_err,
            dest_dir,
        });
        repaint();
    });
}

#[allow(clippy::too_many_arguments)]
fn collect_plan(
    src: &Path,
    dest: &Path,
    conflict: ConflictPolicy,
    plan_files: &mut Vec<(PathBuf, PathBuf, u64)>,
    dirs_to_create: &mut Vec<PathBuf>,
    dirs_to_remove: &mut Vec<PathBuf>,
    bytes_total: &mut u64,
    skipped: &mut usize,
) {
    if src.is_dir() {
        dirs_to_create.push(dest.to_path_buf());
        dirs_to_remove.push(src.to_path_buf());
        if let Ok(rd) = fs::read_dir(src) {
            for entry in rd.flatten() {
                let child_src = entry.path();
                let child_name = entry.file_name().to_string_lossy().into_owned();
                let child_dest = dest.join(&child_name);
                collect_plan(
                    &child_src,
                    &child_dest,
                    conflict,
                    plan_files,
                    dirs_to_create,
                    dirs_to_remove,
                    bytes_total,
                    skipped,
                );
            }
        }
    } else if let Ok(meta) = fs::metadata(src) {
        if dest.exists() && conflict == ConflictPolicy::Skip {
            *skipped += 1;
            return;
        }
        let target = if conflict == ConflictPolicy::AutoRename && dest.exists() {
            let parent = dest.parent().unwrap_or_else(|| Path::new("."));
            let name = dest
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            unique_dest_path(parent, &name)
        } else {
            dest.to_path_buf()
        };
        let sz = meta.len();
        *bytes_total = bytes_total.saturating_add(sz);
        plan_files.push((src.to_path_buf(), target, sz));
    }
}

fn stream_copy_file(
    src: &Path,
    dest: &Path,
    buf: &mut [u8],
    cancel: &AtomicBool,
    on_chunk: &mut impl FnMut(u64),
) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut reader = File::open(src).map_err(|e| format!("{}: {e}", src.display()))?;
    let mut writer = File::create(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_file(dest);
            return Err("Cancelled".into());
        }
        let n = reader.read(buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        on_chunk(n as u64);
    }
    Ok(())
}

/// Map `C:\Users\Alice\Docs\report.pdf` → `<dest>\C\Users\Alice\Docs\report.pdf`
/// so multi-drive backups preserve full original folder hierarchy without collisions.
pub fn preserved_dest_path(dest_root: &Path, src: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = dest_root.to_path_buf();
    for comp in src.components() {
        match comp {
            Component::Prefix(pre) => {
                let s = pre.as_os_str().to_string_lossy();
                let clean = s.trim_start_matches(r"\\?\").replace(':', "");
                if !clean.is_empty() {
                    out.push(clean);
                }
            }
            Component::RootDir => {}
            Component::Normal(n) => out.push(n),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_drive_and_folder_structure_on_backup() {
        let p = preserved_dest_path(
            Path::new(r"E:\MyBackup"),
            Path::new(r"C:\Users\Demo\Documents\tax.pdf"),
        );
        assert_eq!(p, PathBuf::from(r"E:\MyBackup\C\Users\Demo\Documents\tax.pdf"));
    }
}
