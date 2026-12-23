use crate::file_types::FileCategory;
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct MagicMatch {
    pub category: FileCategory,
    pub label: String,
    pub mime: &'static str,
    pub mismatch: bool,
}

/// Sniff up to 512 bytes from the start of a file and detect its real format.
pub fn sniff_file(path: &Path, ext_lower: &str, ext_category: FileCategory) -> Option<MagicMatch> {
    let mut file = File::open(path).ok()?;
    let mut buf = [0u8; 512];
    let n = file.read(&mut buf).ok()?;
    if n == 0 {
        return None;
    }
    sniff_bytes(&buf[..n], ext_lower, ext_category)
}

pub fn sniff_bytes(buf: &[u8], ext_lower: &str, ext_category: FileCategory) -> Option<MagicMatch> {
    let detected = detect_signature(buf)?;
    let (category, label, mime, canonical_exts) = detected;

    // Determine whether the file extension clearly disagrees with its actual magic bytes.
    let mismatch = if ext_lower.is_empty() || matches!(ext_lower, "tmp" | "temp" | "bak" | "part" | "bin" | "dat" | "cache") {
        false
    } else if canonical_exts.is_empty() {
        false
    } else {
        let ext_ok = canonical_exts.contains(&ext_lower);
        // Special tolerance: ZIP container holds docx/xlsx/pptx/epub/jar/apk/vsix/odt/etc.
        let zip_family = label.starts_with("ZIP")
            && matches!(
                ext_category,
                FileCategory::Archive
                    | FileCategory::Document
                    | FileCategory::Spreadsheet
                    | FileCategory::Presentation
                    | FileCategory::Ebook
                    | FileCategory::Program
                    | FileCategory::Model3dCad
            );
        let ole_family = label.contains("OLE")
            && matches!(
                ext_category,
                FileCategory::Document
                    | FileCategory::Spreadsheet
                    | FileCategory::Presentation
                    | FileCategory::Program
                    | FileCategory::DataConfig
            );
        let mp4_family = label.contains("MP4") || label.contains("QuickTime") || label.contains("HEIC") || label.contains("AVIF");
        let mp4_ok = mp4_family && matches!(ext_category, FileCategory::Video | FileCategory::Audio | FileCategory::Image);

        !ext_ok && !zip_family && !ole_family && !mp4_ok
    };

    Some(MagicMatch {
        category,
        label,
        mime,
        mismatch,
    })
}

fn detect_signature(b: &[u8]) -> Option<(FileCategory, String, &'static str, &'static [&'static str])> {
    let len = b.len();

    // ── PDF ─────────────────────────────────────────────────────────────────
    if b.starts_with(b"%PDF-") {
        let ver = if len >= 8 {
            String::from_utf8_lossy(&b[5..8]).into_owned()
        } else {
            String::new()
        };
        let label = if ver.chars().all(|c| c.is_ascii_digit() || c == '.') && !ver.is_empty() {
            format!("PDF {ver} Document")
        } else {
            "PDF Document".to_string()
        };
        return Some((FileCategory::Pdf, label, "application/pdf", &["pdf"]));
    }

    // ── Images ──────────────────────────────────────────────────────────────
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some((FileCategory::Image, "PNG Image".into(), "image/png", &["png", "apng"]));
    }
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some((FileCategory::Image, "JPEG Image".into(), "image/jpeg", &["jpg", "jpeg", "jpe", "jfif", "jif"]));
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return Some((FileCategory::Image, "GIF Image".into(), "image/gif", &["gif"]));
    }
    if b.starts_with(b"BM") && len >= 14 {
        return Some((FileCategory::Image, "BMP Bitmap".into(), "image/bmp", &["bmp", "dib"]));
    }
    if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        return Some((FileCategory::Image, "TIFF / RAW Image".into(), "image/tiff", &["tif", "tiff", "dng", "cr2", "nef", "arw", "rw2", "pef"]));
    }
    if b.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some((FileCategory::Image, "Windows Icon (ICO)".into(), "image/x-icon", &["ico"]));
    }
    if b.starts_with(&[0x00, 0x00, 0x02, 0x00]) {
        return Some((FileCategory::Image, "Windows Cursor (CUR)".into(), "image/x-icon", &["cur"]));
    }
    if b.starts_with(b"8BPS") {
        return Some((FileCategory::Image, "Photoshop PSD".into(), "image/vnd.adobe.photoshop", &["psd", "psb"]));
    }
    if b.starts_with(b"qoif") {
        return Some((FileCategory::Image, "QOI Image".into(), "image/qoi", &["qoi"]));
    }
    if b.starts_with(&[0x76, 0x2F, 0x31, 0x01]) {
        return Some((FileCategory::Image, "OpenEXR HDR Image".into(), "image/x-exr", &["exr"]));
    }
    if b.starts_with(&[0xFF, 0x0A]) || b.starts_with(&[0x00, 0x00, 0x00, 0x0C, b'J', b'X', b'L', b' ']) {
        return Some((FileCategory::Image, "JPEG XL Image".into(), "image/jxl", &["jxl"]));
    }
    if b.starts_with(b"gimp xcf ") {
        return Some((FileCategory::Image, "GIMP XCF Image".into(), "image/x-xcf", &["xcf"]));
    }

    // ── RIFF container (WebP / WAV / AVI / ANI) ─────────────────────────────
    if len >= 12 && b.starts_with(b"RIFF") {
        match &b[8..12] {
            b"WEBP" => return Some((FileCategory::Image, "WebP Image".into(), "image/webp", &["webp"])),
            b"WAVE" => return Some((FileCategory::Audio, "WAV Audio".into(), "audio/wav", &["wav", "wave"])),
            b"AVI " => return Some((FileCategory::Video, "AVI Video".into(), "video/x-msvideo", &["avi"])),
            b"ACON" => return Some((FileCategory::Image, "Animated Cursor (ANI)".into(), "image/x-icon", &["ani"])),
            _ => {}
        }
    }

    // ── ISO Base Media (ftyp: MP4, MOV, M4A, 3GP, HEIC, AVIF) ────────────────
    if len >= 12 && &b[4..8] == b"ftyp" {
        let brand = &b[8..12];
        let brand_str = String::from_utf8_lossy(brand).to_ascii_lowercase();
        if matches!(brand, b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1") {
            return Some((FileCategory::Image, format!("HEIC/HEIF ({brand_str})"), "image/heif", &["heic", "heif", "hif"]));
        }
        if matches!(brand, b"avif" | b"avis") {
            return Some((FileCategory::Image, "AVIF Image".into(), "image/avif", &["avif", "avifs"]));
        }
        if matches!(brand, b"M4A " | b"M4B " | b"M4P ") {
            return Some((FileCategory::Audio, "M4A/AAC Audio".into(), "audio/mp4", &["m4a", "m4b", "m4p", "aac"]));
        }
        if brand == b"qt  " {
            return Some((FileCategory::Video, "QuickTime MOV Video".into(), "video/quicktime", &["mov", "qt"]));
        }
        if brand.starts_with(b"3g") {
            return Some((FileCategory::Video, "3GPP Video".into(), "video/3gpp", &["3gp", "3g2"]));
        }
        return Some((FileCategory::Video, format!("MP4 / ISOBMFF ({brand_str})"), "video/mp4", &["mp4", "m4v", "mov", "m4a", "3gp"]));
    }

    // ── Matroska / WebM (EBML) ──────────────────────────────────────────────
    if b.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        if find_bytes(b, b"webm").is_some() {
            return Some((FileCategory::Video, "WebM Video".into(), "video/webm", &["webm"]));
        }
        return Some((FileCategory::Video, "Matroska (MKV) Video".into(), "video/x-matroska", &["mkv", "mka", "mk3d", "mks"]));
    }

    // ── Video / Audio signatures ────────────────────────────────────────────
    if b.starts_with(b"FLV\x01") {
        return Some((FileCategory::Video, "Flash Video (FLV)".into(), "video/x-flv", &["flv"]));
    }
    if b.starts_with(&[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11]) {
        return Some((FileCategory::Video, "Windows Media (ASF/WMV/WMA)".into(), "video/x-ms-asf", &["wmv", "wma", "asf"]));
    }
    if b.starts_with(&[0x00, 0x00, 0x01, 0xBA]) || b.starts_with(&[0x00, 0x00, 0x01, 0xB3]) {
        return Some((FileCategory::Video, "MPEG Video".into(), "video/mpeg", &["mpg", "mpeg", "vob"]));
    }
    if b.starts_with(b"fLaC") {
        return Some((FileCategory::Audio, "FLAC Lossless Audio".into(), "audio/flac", &["flac"]));
    }
    if b.starts_with(b"OggS") {
        if find_bytes(b, b"OpusHead").is_some() {
            return Some((FileCategory::Audio, "Opus Audio".into(), "audio/opus", &["opus", "ogg"]));
        }
        if find_bytes(b, b"theora").is_some() {
            return Some((FileCategory::Video, "Ogg Theora Video".into(), "video/ogg", &["ogv", "ogg"]));
        }
        return Some((FileCategory::Audio, "Ogg Vorbis Audio".into(), "audio/ogg", &["ogg", "oga", "spx"]));
    }
    if b.starts_with(b"ID3") {
        return Some((FileCategory::Audio, "MP3 Audio (ID3)".into(), "audio/mpeg", &["mp3"]));
    }
    if len >= 2 && b[0] == 0xFF && (b[1] == 0xFB || b[1] == 0xF3 || b[1] == 0xF2) {
        return Some((FileCategory::Audio, "MP3 Audio Stream".into(), "audio/mpeg", &["mp3"]));
    }
    if b.starts_with(b"MThd") {
        return Some((FileCategory::Audio, "MIDI Sequence".into(), "audio/midi", &["mid", "midi"]));
    }
    if len >= 12 && b.starts_with(b"FORM") && matches!(&b[8..12], b"AIFF" | b"AIFC") {
        return Some((FileCategory::Audio, "AIFF Audio".into(), "audio/aiff", &["aif", "aiff", "aifc"]));
    }

    // ── Archives & Containers ───────────────────────────────────────────────
    if b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06") || b.starts_with(b"PK\x07\x08") {
        // Quick heuristic inside the first local header to distinguish OOXML / EPUB / APK / JAR!
        if find_bytes(b, b"word/").is_some() {
            return Some((FileCategory::Document, "Word OOXML (DOCX)".into(), "application/vnd.openxmlformats-officedocument.wordprocessingml.document", &["docx", "docm", "dotx", "dotm"]));
        }
        if find_bytes(b, b"xl/").is_some() {
            return Some((FileCategory::Spreadsheet, "Excel OOXML (XLSX)".into(), "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", &["xlsx", "xlsm", "xlsb", "xltx"]));
        }
        if find_bytes(b, b"ppt/").is_some() {
            return Some((FileCategory::Presentation, "PowerPoint OOXML (PPTX)".into(), "application/vnd.openxmlformats-officedocument.presentationml.presentation", &["pptx", "pptm", "ppsx", "potx"]));
        }
        if find_bytes(b, b"application/epub+zip").is_some() {
            return Some((FileCategory::Ebook, "EPUB Ebook".into(), "application/epub+zip", &["epub"]));
        }
        if find_bytes(b, b"META-INF/MANIFEST.MF").is_some() {
            return Some((FileCategory::Archive, "Java Archive (JAR)".into(), "application/java-archive", &["jar", "war", "ear", "apk"]));
        }
        if find_bytes(b, b"AndroidManifest.xml").is_some() {
            return Some((FileCategory::Archive, "Android APK".into(), "application/vnd.android.package-archive", &["apk", "apks", "xapk"]));
        }
        return Some((FileCategory::Archive, "ZIP Container".into(), "application/zip", &["zip", "cbz", "whl", "nupkg", "vsix", "crx", "xpi", "jar", "apk", "ipa", "epub", "odt", "ods", "odp", "docx", "xlsx", "pptx"]));
    }
    if b.starts_with(b"Rar!\x1A\x07\x01\x00") {
        return Some((FileCategory::Archive, "RAR5 Archive".into(), "application/vnd.rar", &["rar", "cbr"]));
    }
    if b.starts_with(b"Rar!\x1A\x07\x00") {
        return Some((FileCategory::Archive, "RAR4 Archive".into(), "application/vnd.rar", &["rar", "cbr"]));
    }
    if b.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        return Some((FileCategory::Archive, "7-Zip Archive".into(), "application/x-7z-compressed", &["7z", "cb7"]));
    }
    if b.starts_with(&[0x1F, 0x8B]) {
        return Some((FileCategory::Archive, "GZip Compressed".into(), "application/gzip", &["gz", "tgz", "gzip", "svgz"]));
    }
    if b.starts_with(b"BZh") {
        return Some((FileCategory::Archive, "BZip2 Compressed".into(), "application/x-bzip2", &["bz2", "tbz2"]));
    }
    if b.starts_with(&[0xFD, b'7', b'z', b'X', b'Z', 0x00]) {
        return Some((FileCategory::Archive, "XZ Compressed".into(), "application/x-xz", &["xz", "txz"]));
    }
    if b.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
        return Some((FileCategory::Archive, "Zstandard (ZSTD)".into(), "application/zstd", &["zst", "zstd", "tzst"]));
    }
    if b.starts_with(b"MSCF") {
        return Some((FileCategory::Archive, "Windows CAB Archive".into(), "application/vnd.ms-cab-compressed", &["cab", "msu"]));
    }
    if len > 262 && &b[257..262] == b"ustar" {
        return Some((FileCategory::Archive, "POSIX TAR Archive".into(), "application/x-tar", &["tar", "cbt"]));
    }

    // ── Legacy Office / OLE2 Compound File ──────────────────────────────────
    if b.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return Some((FileCategory::Document, "OLE2 Compound (DOC/XLS/PPT/MSI)".into(), "application/x-ole-storage", &["doc", "xls", "ppt", "msi", "msp", "msg", "pub", "vsd"]));
    }
    if b.starts_with(b"{\\rtf") {
        return Some((FileCategory::Document, "RTF Document".into(), "application/rtf", &["rtf"]));
    }
    if b.starts_with(b"AT&TFORM") {
        return Some((FileCategory::Ebook, "DjVu Document".into(), "image/vnd.djvu", &["djvu", "djv"]));
    }

    // ── Executables & Libraries ─────────────────────────────────────────────
    if b.starts_with(b"MZ") && len >= 64 {
        return Some((FileCategory::Program, "Windows PE (EXE/DLL/SYS)".into(), "application/vnd.microsoft.portable-executable", &["exe", "dll", "sys", "scr", "ocx", "cpl", "drv", "pyd", "efi", "mui", "com"]));
    }
    if b.starts_with(b"\x7FELF") {
        return Some((FileCategory::Program, "ELF Binary (Linux/Unix)".into(), "application/x-elf", &["elf", "so", "o", "bin", "appimage"]));
    }
    if b.starts_with(b"\0asm") {
        return Some((FileCategory::Code, "WebAssembly Module".into(), "application/wasm", &["wasm"]));
    }
    if b.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]) {
        return Some((FileCategory::Code, "Java Class / Mach-O Fat".into(), "application/java-vm", &["class", "dylib"]));
    }
    if b.starts_with(&[0x4C, 0x00, 0x00, 0x00, 0x01, 0x14, 0x02, 0x00]) {
        return Some((FileCategory::Program, "Windows Shortcut (LNK)".into(), "application/x-ms-shortcut", &["lnk"]));
    }

    // ── Disk & VM Images ────────────────────────────────────────────────────
    if b.starts_with(b"MSWIM\0\0\0") {
        return Some((FileCategory::DiskImage, "Windows Imaging (WIM/ESD)".into(), "application/x-ms-wim", &["wim", "esd", "swm"]));
    }
    if b.starts_with(b"QFI\xFB") {
        return Some((FileCategory::DiskImage, "QEMU Disk (QCOW2)".into(), "application/octet-stream", &["qcow2", "qcow"]));
    }
    if b.starts_with(b"vhdxfile") {
        return Some((FileCategory::DiskImage, "Hyper-V Disk (VHDX)".into(), "application/octet-stream", &["vhdx"]));
    }

    // ── Databases & ML / Scientific ─────────────────────────────────────────
    if b.starts_with(b"SQLite format 3\0") {
        return Some((FileCategory::DataConfig, "SQLite 3 Database".into(), "application/vnd.sqlite3", &["sqlite", "sqlite3", "db", "db3", "s3db", "gpkg"]));
    }
    if b.starts_with(b"PAR1") {
        return Some((FileCategory::Spreadsheet, "Apache Parquet".into(), "application/octet-stream", &["parquet"]));
    }
    if b.starts_with(b"GGUF") {
        return Some((FileCategory::DataConfig, "GGUF AI Model".into(), "application/octet-stream", &["gguf"]));
    }
    if b.starts_with(&[0x89, b'H', b'D', b'F', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some((FileCategory::DataConfig, "HDF5 Data".into(), "application/octet-stream", &["h5", "hdf5", "hdf", "nc"]));
    }
    if b.starts_with(b"\x93NUMPY") {
        return Some((FileCategory::DataConfig, "NumPy Array (NPY)".into(), "application/octet-stream", &["npy"]));
    }
    if b.starts_with(b"regf") {
        return Some((FileCategory::SystemTemp, "Windows Registry Hive".into(), "application/octet-stream", &["dat", "hiv"]));
    }
    if b.starts_with(b"ElfFile\0") {
        return Some((FileCategory::SystemTemp, "Windows Event Log (EVTX)".into(), "application/octet-stream", &["evtx"]));
    }
    if b.starts_with(b"MDMP") {
        return Some((FileCategory::SystemTemp, "Windows Crash Dump".into(), "application/octet-stream", &["dmp", "mdmp", "hdmp"]));
    }

    // ── Fonts ───────────────────────────────────────────────────────────────
    if b.starts_with(b"wOF2") {
        return Some((FileCategory::Font, "WOFF2 Web Font".into(), "font/woff2", &["woff2"]));
    }
    if b.starts_with(b"wOFF") {
        return Some((FileCategory::Font, "WOFF Web Font".into(), "font/woff", &["woff"]));
    }
    if b.starts_with(b"OTTO") {
        return Some((FileCategory::Font, "OpenType Font (OTF)".into(), "font/otf", &["otf"]));
    }
    if b.starts_with(&[0x00, 0x01, 0x00, 0x00, 0x00]) {
        return Some((FileCategory::Font, "TrueType Font (TTF)".into(), "font/ttf", &["ttf"]));
    }

    // ── 3D ──────────────────────────────────────────────────────────────────
    if b.starts_with(b"glTF") {
        return Some((FileCategory::Model3dCad, "glTF Binary (GLB)".into(), "model/gltf-binary", &["glb"]));
    }
    if b.starts_with(b"BLENDER") {
        return Some((FileCategory::Model3dCad, "Blender Scene".into(), "application/x-blender", &["blend"]));
    }

    // ── Text-based magic signatures (skip UTF-8 BOM if present) ─────────────
    let txt = if b.starts_with(&[0xEF, 0xBB, 0xBF]) { &b[3..] } else { b };
    let trimmed = trim_leading_ascii_ws(txt);
    if trimmed.starts_with(b"#!/") {
        return Some((FileCategory::Code, "Executable Script (Shebang)".into(), "text/x-script", &[]));
    }
    if trimmed.starts_with(b"<svg") || (trimmed.starts_with(b"<?xml") && find_bytes(trimmed, b"<svg").is_some()) {
        return Some((FileCategory::Image, "SVG Vector Image".into(), "image/svg+xml", &["svg"]));
    }
    if trimmed.starts_with(b"<!DOCTYPE html") || trimmed.starts_with(b"<!doctype html") || trimmed.starts_with(b"<html") {
        return Some((FileCategory::Code, "HTML Document".into(), "text/html", &["html", "htm", "xhtml"]));
    }
    if trimmed.starts_with(b"<?xml") {
        return Some((FileCategory::DataConfig, "XML Document".into(), "application/xml", &[]));
    }
    if trimmed.starts_with(b"Windows Registry Editor Version") {
        return Some((FileCategory::DataConfig, "Windows Registry Script".into(), "text/plain", &["reg"]));
    }

    None
}

fn trim_leading_ascii_ws(b: &[u8]) -> &[u8] {
    let mut i = 0;
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r' | b'\n') {
        i += 1;
    }
    &b[i..]
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_pdf_png_jpeg_and_mismatches() {
        let m = sniff_bytes(b"%PDF-1.7\n...", "pdf", FileCategory::Pdf).unwrap();
        assert_eq!(m.category, FileCategory::Pdf);
        assert!(!m.mismatch);

        // Spoofed PNG disguised as .jpg
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];
        let m2 = sniff_bytes(&png, "jpg", FileCategory::Image).unwrap();
        assert_eq!(m2.label, "PNG Image");
        assert!(m2.mismatch);

        // Extensionless PDF
        let m3 = sniff_bytes(b"%PDF-2.0\n", "", FileCategory::Other).unwrap();
        assert_eq!(m3.category, FileCategory::Pdf);
        assert!(!m3.mismatch);
    }
}
