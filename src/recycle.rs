use crate::classifier::classify_safety;
use crate::file_types::{classify_filename, extract_extension, FileCategory};
use crate::model::{DriveInfo, FileEntry};
use crate::win_api::FileAttrs;
use std::fs::{self, File};
use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Parsed Windows Recycle Bin `$I` metadata record (supports Win7 v1 and Win10/11 v2).
#[derive(Debug, Clone)]
pub struct RecycleMeta {
    pub original_path: PathBuf,
    pub original_size: u64,
    pub deleted_at: Option<SystemTime>,
}

const FILETIME_UNIX_DIFF_SECS: u64 = 11_644_473_600;

fn filetime_to_systemtime(ft: u64) -> Option<SystemTime> {
    if ft == 0 {
        return None;
    }
    let total_secs = ft / 10_000_000;
    let nanos = ((ft % 10_000_000) * 100) as u32;
    let unix_secs = total_secs.checked_sub(FILETIME_UNIX_DIFF_SECS)?;
    Some(UNIX_EPOCH + Duration::new(unix_secs, nanos))
}

/// Parse a Windows `$I*` metadata file into original path, size, and deletion time.
pub fn parse_recycle_metadata(bytes: &[u8]) -> Option<RecycleMeta> {
    if bytes.len() < 28 {
        return None;
    }
    let version = u64::from_le_bytes(bytes[0..8].try_into().ok()?);
    let original_size = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
    let deleted_ft = u64::from_le_bytes(bytes[16..24].try_into().ok()?);
    let deleted_at = filetime_to_systemtime(deleted_ft);

    let path_str = match version {
        // Windows 10 / 11 (version 2): u32 char count at [24..28], UTF-16LE chars follow
        2 => {
            let char_len = u32::from_le_bytes(bytes[24..28].try_into().ok()?) as usize;
            let start = 28;
            let byte_len = char_len.checked_mul(2)?;
            if start + byte_len > bytes.len() {
                return None;
            }
            decode_utf16_le_nul(&bytes[start..start + byte_len])
        }
        // Windows Vista / 7 / 8 (version 1): fixed 520-byte UTF-16LE buffer at [24..544]
        1 => {
            let end = bytes.len().min(544);
            decode_utf16_le_nul(&bytes[24..end])
        }
        _ => return None,
    };

    if path_str.is_empty() {
        return None;
    }
    Some(RecycleMeta {
        original_path: PathBuf::from(path_str),
        original_size,
        deleted_at,
    })
}

fn decode_utf16_le_nul(slice: &[u8]) -> String {
    let mut units = Vec::with_capacity(slice.len() / 2);
    for pair in slice.chunks_exact(2) {
        let u = u16::from_le_bytes([pair[0], pair[1]]);
        if u == 0 {
            break;
        }
        units.push(u);
    }
    String::from_utf16_lossy(&units)
}

/// Scan `$Recycle.Bin` safely across every available drive.
/// Returns `(entries, inaccessible_folders)`.
pub fn scan_recycle_bin(drives: &[DriveInfo]) -> (Vec<FileEntry>, usize) {
    let mut out = Vec::new();
    let mut skipped = 0usize;

    for drive in drives {
        let rb_root = drive.path.join("$Recycle.Bin");
        let Ok(sid_dirs) = fs::read_dir(&rb_root) else {
            continue;
        };
        for sid_res in sid_dirs {
            let Ok(sid_ent) = sid_res else {
                skipped += 1;
                continue;
            };
            let sid_path = sid_ent.path();
            if !sid_path.is_dir() {
                continue;
            }
            let Ok(items) = fs::read_dir(&sid_path) else {
                skipped += 1;
                continue;
            };
            for item_res in items {
                let Ok(item_ent) = item_res else {
                    continue;
                };
                let fname = item_ent.file_name().to_string_lossy().into_owned();
                if !fname.starts_with("$I") {
                    continue;
                }
                let i_path = item_ent.path();
                let mut buf = Vec::with_capacity(600);
                let Ok(mut f) = File::open(&i_path) else {
                    continue;
                };
                if f.read_to_end(&mut buf).is_err() {
                    continue;
                }
                let Some(meta) = parse_recycle_metadata(&buf) else {
                    continue;
                };
                let r_name = format!("$R{}", &fname[2..]);
                let r_path = sid_path.join(r_name);
                if !r_path.exists() {
                    continue;
                }

                let is_dir = r_path.is_dir();
                let name = meta
                    .original_path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| meta.original_path.to_string_lossy().into_owned());
                let name_lower = name.to_ascii_lowercase();
                let rel_parent = meta
                    .original_path
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let rel_parent_lower = rel_parent.to_ascii_lowercase();

                let (ext, category, description, mime) = if is_dir {
                    (
                        String::new(),
                        FileCategory::Folder,
                        "Deleted Folder".to_string(),
                        "inode/directory".to_string(),
                    )
                } else {
                    let ext = extract_extension(&name);
                    let resolved = classify_filename(&name, &ext);
                    (
                        ext,
                        resolved.category,
                        format!("Deleted · {}", resolved.description),
                        resolved.mime,
                    )
                };
                let description_lower = description.to_ascii_lowercase();
                let attrs = FileAttrs {
                    hidden: true,
                    system: false,
                    readonly: false,
                    archive: false,
                    reparse_point: false,
                };
                let mut safety = classify_safety(
                    &meta.original_path,
                    &name_lower,
                    &ext,
                    category,
                    is_dir,
                    meta.original_size,
                    attrs,
                    false,
                );
                safety.reason = format!("In Recycle Bin (from {rel_parent}) · {}", safety.reason);

                out.push(FileEntry {
                    path: r_path,
                    name,
                    name_lower,
                    rel_parent,
                    rel_parent_lower,
                    ext,
                    is_dir,
                    size: meta.original_size,
                    dir_size: if is_dir { Some(meta.original_size) } else { None },
                    modified: meta.deleted_at,
                    created: meta.deleted_at,
                    accessed: meta.deleted_at,
                    category,
                    description,
                    description_lower,
                    mime,
                    magic_label: None,
                    magic_mismatch: false,
                    attrs,
                    safety,
                    restore_target: Some(meta.original_path),
                });
            }
        }
    }

    (out, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_win10_recycle_metadata_v2() {
        let orig = "C:\\Users\\Demo\\Downloads\\report.pdf\0";
        let utf16: Vec<u16> = orig.encode_utf16().collect();
        let mut buf = Vec::new();
        buf.extend_from_slice(&2u64.to_le_bytes());
        buf.extend_from_slice(&4096u64.to_le_bytes());
        // 2026-01-01 in Windows FILETIME roughly
        buf.extend_from_slice(&134_116_992_000_000_000u64.to_le_bytes());
        buf.extend_from_slice(&(utf16.len() as u32).to_le_bytes());
        for u in utf16 {
            buf.extend_from_slice(&u.to_le_bytes());
        }
        let parsed = parse_recycle_metadata(&buf).expect("valid v2 record");
        assert_eq!(parsed.original_path, PathBuf::from("C:\\Users\\Demo\\Downloads\\report.pdf"));
        assert_eq!(parsed.original_size, 4096);
        assert!(parsed.deleted_at.is_some());
    }
}
