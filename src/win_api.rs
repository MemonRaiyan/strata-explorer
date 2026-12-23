use crate::file_types::{FileCategory, ResolvedFormat};
use crate::model::DriveInfo;
use std::path::{Path, PathBuf};

#[cfg(windows)]
pub fn list_drives() -> Vec<DriveInfo> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_CDROM: u32 = 5;
    const DRIVE_RAMDISK: u32 = 6;

    let mask = unsafe { GetLogicalDrives() };
    let mut drives = Vec::new();

    for i in 0..26u8 {
        if (mask & (1u32 << i)) == 0 {
            continue;
        }
        let letter = (b'A' + i) as char;
        let root_str = format!("{letter}:\\");
        let wide: Vec<u16> = root_str.encode_utf16().chain(std::iter::once(0)).collect();

        let drive_type = unsafe { GetDriveTypeW(wide.as_ptr()) };
        let kind = match drive_type {
            DRIVE_FIXED => "Local Disk",
            DRIVE_REMOVABLE => "Removable",
            DRIVE_REMOTE => "Network",
            DRIVE_CDROM => "Optical",
            DRIVE_RAMDISK => "RAM Disk",
            _ => "Drive",
        };

        let mut vol_name = [0u16; 260];
        let mut fs_name = [0u16; 64];
        let ok = unsafe {
            GetVolumeInformationW(
                wide.as_ptr(),
                vol_name.as_mut_ptr(),
                vol_name.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            )
        };

        let (label, fs) = if ok != 0 {
            (wide_to_string(&vol_name), wide_to_string(&fs_name))
        } else {
            (String::new(), String::new())
        };

        let mut free_caller = 0u64;
        let mut total_bytes = 0u64;
        let mut total_free = 0u64;
        let space_ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_caller,
                &mut total_bytes,
                &mut total_free,
            )
        };

        let (total, free) = if space_ok != 0 {
            (total_bytes, total_free)
        } else {
            (0, 0)
        };

        drives.push(DriveInfo {
            path: PathBuf::from(&root_str),
            letter,
            label: if label.is_empty() {
                kind.to_string()
            } else {
                label
            },
            fs,
            total_bytes: total,
            free_bytes: free,
        });
    }

    drives
}

#[cfg(not(windows))]
pub fn list_drives() -> Vec<DriveInfo> {
    vec![DriveInfo {
        path: PathBuf::from("/"),
        letter: '/',
        label: "Root".into(),
        fs: "fs".into(),
        total_bytes: 0,
        free_bytes: 0,
    }]
}

/// Query Windows Registry `HKEY_CLASSES_ROOT\.ext` for Content Type / PerceivedType / Description.
#[cfg(windows)]
pub fn lookup_registry_extension(ext_lower: &str) -> Option<ResolvedFormat> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CLASSES_ROOT, KEY_READ,
    };

    fn read_reg_str(hkey: HKEY, value_name: Option<&str>) -> Option<String> {
        let name_wide: Option<Vec<u16>> = value_name
            .map(|s| s.encode_utf16().chain(std::iter::once(0)).collect());
        let name_ptr = name_wide
            .as_ref()
            .map_or(std::ptr::null(), |v| v.as_ptr());

        let mut buf = [0u16; 256];
        let mut buf_bytes = (buf.len() * 2) as u32;
        let mut reg_type = 0u32;
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                name_ptr,
                std::ptr::null(),
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                &mut buf_bytes,
            )
        };
        if status == 0 && (reg_type == 1 || reg_type == 2) {
            let s = wide_to_string(&buf);
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }

    let subkey = format!(".{ext_lower}");
    let wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    let status = unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, wide.as_ptr(), 0, KEY_READ, &mut hkey) };
    if status != 0 {
        return None;
    }

    let content_type = read_reg_str(hkey, Some("Content Type"));
    let perceived = read_reg_str(hkey, Some("PerceivedType"));
    let prog_id = read_reg_str(hkey, None);
    unsafe {
        RegCloseKey(hkey);
    }

    let mut description = None;
    if let Some(pid) = prog_id {
        let pid_wide: Vec<u16> = pid.encode_utf16().chain(std::iter::once(0)).collect();
        let mut phkey: HKEY = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, pid_wide.as_ptr(), 0, KEY_READ, &mut phkey) } == 0
        {
            description = read_reg_str(phkey, None);
            unsafe {
                RegCloseKey(phkey);
            }
        }
    }

    if content_type.is_none() && perceived.is_none() && description.is_none() {
        return None;
    }

    let mime = content_type.unwrap_or_else(|| "application/octet-stream".to_string());
    let category = match perceived.as_deref().map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("image") => FileCategory::Image,
        Some("video") => FileCategory::Video,
        Some("audio") => FileCategory::Audio,
        Some("text") => FileCategory::Document,
        Some("document") => FileCategory::Document,
        Some("compressed") => FileCategory::Archive,
        Some("system") => FileCategory::SystemTemp,
        _ => {
            if mime.starts_with("image/") {
                FileCategory::Image
            } else if mime.starts_with("video/") {
                FileCategory::Video
            } else if mime.starts_with("audio/") {
                FileCategory::Audio
            } else if mime == "application/pdf" {
                FileCategory::Pdf
            } else if mime.starts_with("text/") {
                FileCategory::Document
            } else {
                FileCategory::Other
            }
        }
    };

    Some(ResolvedFormat {
        category,
        description: description.unwrap_or_else(|| format!("{} File", ext_lower.to_ascii_uppercase())),
        mime,
    })
}

#[cfg(not(windows))]
pub fn lookup_registry_extension(_ext_lower: &str) -> Option<ResolvedFormat> {
    None
}

#[cfg(windows)]
fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Open a file or folder with the default Windows application.
pub fn open_with_default(path: &Path) -> Result<(), String> {
    open::that_detached(path).map_err(|e| e.to_string())
}

/// Reveal and select a file/folder inside native Windows Explorer.
pub fn reveal_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        let arg = format!("/select,\"{}\"", path.to_string_lossy());
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(arg)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(parent) = path.parent() {
            let _ = open::that_detached(parent);
        }
    }
}

/// Open Windows PowerShell / Terminal in the specified folder.
pub fn open_terminal_here(dir: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("powershell.exe")
            .current_dir(dir)
            .args(["-NoExit"])
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = open::that_detached(dir);
    }
}

/// Move paths to the Windows Recycle Bin.
pub fn move_to_trash(paths: &[PathBuf]) -> Result<(), String> {
    trash::delete_all(paths).map_err(|e| e.to_string())
}

/// Windows file attribute flags.
#[derive(Debug, Clone, Copy, Default)]
pub struct FileAttrs {
    pub hidden: bool,
    pub system: bool,
    pub readonly: bool,
    pub archive: bool,
    pub reparse_point: bool,
}

#[cfg(windows)]
pub fn attrs_from_raw(raw: u32) -> FileAttrs {
    FileAttrs {
        readonly: (raw & 0x1) != 0,
        hidden: (raw & 0x2) != 0,
        system: (raw & 0x4) != 0,
        archive: (raw & 0x20) != 0,
        reparse_point: (raw & 0x400) != 0,
    }
}

#[cfg(not(windows))]
pub fn attrs_from_raw(_raw: u32) -> FileAttrs {
    FileAttrs::default()
}

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Quick access folders for the sidebar.
pub fn quick_access_folders() -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    if let Some(p) = dirs::home_dir() {
        out.push(("Home".into(), p));
    }
    if let Some(p) = dirs::desktop_dir() {
        out.push(("Desktop".into(), p));
    }
    if let Some(p) = dirs::download_dir() {
        out.push(("Downloads".into(), p));
    }
    if let Some(p) = dirs::document_dir() {
        out.push(("Documents".into(), p));
    }
    if let Some(p) = dirs::picture_dir() {
        out.push(("Pictures".into(), p));
    }
    if let Some(p) = dirs::video_dir() {
        out.push(("Videos".into(), p));
    }
    if let Some(p) = dirs::audio_dir() {
        out.push(("Music".into(), p));
    }
    out.into_iter().filter(|(_, p)| p.exists()).collect()
}

/// System & hidden corners so users can inspect every part of Windows safely.
pub fn system_corner_folders() -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    if let Ok(p) = std::env::var("TEMP") {
        let pb = PathBuf::from(p);
        if pb.exists() {
            out.push(("Temp Files".into(), pb));
        }
    }
    if let Some(p) = dirs::config_dir() {
        if p.exists() {
            out.push(("AppData".into(), p));
        }
    }
    if let Some(p) = dirs::cache_dir() {
        if p.exists() {
            out.push(("LocalAppData".into(), p));
        }
    }
    for (lbl, raw) in [
        ("ProgramData", "C:\\ProgramData"),
        ("Windows", "C:\\Windows"),
        ("Program Files", "C:\\Program Files"),
    ] {
        let pb = PathBuf::from(raw);
        if pb.exists() {
            out.push((lbl.into(), pb));
        }
    }
    out
}
