use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FileCategory {
    Folder,
    Image,
    Video,
    Audio,
    Pdf,
    Document,
    Spreadsheet,
    Presentation,
    Ebook,
    Archive,
    DiskImage,
    Code,
    DataConfig,
    Program,
    Font,
    Model3dCad,
    SystemTemp,
    Other,
}

impl FileCategory {
    pub const ALL: [FileCategory; 18] = [
        FileCategory::Folder,
        FileCategory::Image,
        FileCategory::Video,
        FileCategory::Audio,
        FileCategory::Pdf,
        FileCategory::Document,
        FileCategory::Spreadsheet,
        FileCategory::Presentation,
        FileCategory::Ebook,
        FileCategory::Archive,
        FileCategory::DiskImage,
        FileCategory::Code,
        FileCategory::DataConfig,
        FileCategory::Program,
        FileCategory::Font,
        FileCategory::Model3dCad,
        FileCategory::SystemTemp,
        FileCategory::Other,
    ];

    pub const FILE_ONLY: [FileCategory; 17] = [
        FileCategory::Image,
        FileCategory::Video,
        FileCategory::Audio,
        FileCategory::Pdf,
        FileCategory::Document,
        FileCategory::Spreadsheet,
        FileCategory::Presentation,
        FileCategory::Ebook,
        FileCategory::Archive,
        FileCategory::DiskImage,
        FileCategory::Code,
        FileCategory::DataConfig,
        FileCategory::Program,
        FileCategory::Font,
        FileCategory::Model3dCad,
        FileCategory::SystemTemp,
        FileCategory::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FileCategory::Folder => "Folders",
            FileCategory::Image => "Images",
            FileCategory::Video => "Videos",
            FileCategory::Audio => "Audio",
            FileCategory::Pdf => "PDF",
            FileCategory::Document => "Docs",
            FileCategory::Spreadsheet => "Sheets",
            FileCategory::Presentation => "Slides",
            FileCategory::Ebook => "Ebooks",
            FileCategory::Archive => "Archives",
            FileCategory::DiskImage => "Disk Img",
            FileCategory::Code => "Code",
            FileCategory::DataConfig => "Data",
            FileCategory::Program => "Apps",
            FileCategory::Font => "Fonts",
            FileCategory::Model3dCad => "3D / CAD",
            FileCategory::SystemTemp => "System",
            FileCategory::Other => "Other",
        }
    }

    pub fn long_label(self) -> &'static str {
        match self {
            FileCategory::Folder => "Folders",
            FileCategory::Image => "Images & Graphics",
            FileCategory::Video => "Videos & Movies",
            FileCategory::Audio => "Audio & Music",
            FileCategory::Pdf => "PDF Documents",
            FileCategory::Document => "Documents & Text",
            FileCategory::Spreadsheet => "Spreadsheets & Tables",
            FileCategory::Presentation => "Presentations & Slides",
            FileCategory::Ebook => "Ebooks & Comics",
            FileCategory::Archive => "Archives & Packages",
            FileCategory::DiskImage => "Disk & VM Images",
            FileCategory::Code => "Source Code & Scripts",
            FileCategory::DataConfig => "Data, DB & Config",
            FileCategory::Program => "Programs & Libraries",
            FileCategory::Font => "Fonts & Typography",
            FileCategory::Model3dCad => "3D Models & CAD",
            FileCategory::SystemTemp => "System, Logs & Temp",
            FileCategory::Other => "Other / Unknown",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            FileCategory::Folder => "DIR",
            FileCategory::Image => "IMG",
            FileCategory::Video => "VID",
            FileCategory::Audio => "AUD",
            FileCategory::Pdf => "PDF",
            FileCategory::Document => "DOC",
            FileCategory::Spreadsheet => "XLS",
            FileCategory::Presentation => "PPT",
            FileCategory::Ebook => "EBK",
            FileCategory::Archive => "ZIP",
            FileCategory::DiskImage => "ISO",
            FileCategory::Code => "DEV",
            FileCategory::DataConfig => "DAT",
            FileCategory::Program => "APP",
            FileCategory::Font => "FNT",
            FileCategory::Model3dCad => "3D",
            FileCategory::SystemTemp => "SYS",
            FileCategory::Other => "FILE",
        }
    }

    /// Sort priority for logical type-based sorting.
    pub fn sort_rank(self) -> u8 {
        match self {
            FileCategory::Folder => 0,
            FileCategory::Image => 1,
            FileCategory::Video => 2,
            FileCategory::Audio => 3,
            FileCategory::Pdf => 4,
            FileCategory::Document => 5,
            FileCategory::Spreadsheet => 6,
            FileCategory::Presentation => 7,
            FileCategory::Ebook => 8,
            FileCategory::Archive => 9,
            FileCategory::DiskImage => 10,
            FileCategory::Code => 11,
            FileCategory::DataConfig => 12,
            FileCategory::Program => 13,
            FileCategory::Font => 14,
            FileCategory::Model3dCad => 15,
            FileCategory::SystemTemp => 16,
            FileCategory::Other => 17,
        }
    }

    /// Match a user-typed filter alias (e.g., `type:img`, `type:video`, `type:pdf`).
    pub fn from_alias(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "folder" | "folders" | "dir" | "dirs" => Some(Self::Folder),
            "image" | "images" | "img" | "photo" | "photos" | "pic" | "pics" => Some(Self::Image),
            "video" | "videos" | "vid" | "movie" | "movies" => Some(Self::Video),
            "audio" | "music" | "sound" | "aud" | "song" | "songs" => Some(Self::Audio),
            "pdf" | "pdfs" => Some(Self::Pdf),
            "doc" | "docs" | "document" | "documents" | "text" | "txt" => Some(Self::Document),
            "sheet" | "sheets" | "spreadsheet" | "spreadsheets" | "excel" | "xls" => {
                Some(Self::Spreadsheet)
            }
            "slide" | "slides" | "presentation" | "presentations" | "ppt" => {
                Some(Self::Presentation)
            }
            "ebook" | "ebooks" | "book" | "books" | "comic" | "comics" => Some(Self::Ebook),
            "archive" | "archives" | "zip" | "compressed" | "pkg" => Some(Self::Archive),
            "disk" | "iso" | "diskimage" | "vm" => Some(Self::DiskImage),
            "code" | "dev" | "src" | "source" | "script" | "scripts" => Some(Self::Code),
            "data" | "config" | "cfg" | "db" | "database" => Some(Self::DataConfig),
            "app" | "apps" | "program" | "programs" | "exe" | "binary" | "bin" => {
                Some(Self::Program)
            }
            "font" | "fonts" => Some(Self::Font),
            "3d" | "cad" | "model" | "models" => Some(Self::Model3dCad),
            "sys" | "system" | "temp" | "tmp" | "log" | "logs" => Some(Self::SystemTemp),
            "other" | "unknown" => Some(Self::Other),
            _ => None,
        }
    }

    /// Whether this file category is safe and useful to preview as text in the inspector.
    pub fn is_text_previewable(self) -> bool {
        matches!(
            self,
            FileCategory::Code | FileCategory::DataConfig | FileCategory::Document
        )
    }

    /// Whether this category may contain raster images previewable via `image` crate.
    pub fn is_raster_image_ext(ext: &str) -> bool {
        matches!(
            ext,
            "png" | "jpg" | "jpeg" | "jfif" | "gif" | "webp" | "bmp" | "dib" | "ico" | "tif"
                | "tiff"
        )
    }
}

#[derive(Debug, Clone)]
pub struct FormatInfo {
    pub category: FileCategory,
    pub description: &'static str,
    pub mime: &'static str,
}

#[derive(Debug, Clone)]
pub struct ResolvedFormat {
    pub category: FileCategory,
    pub description: String,
    pub mime: String,
}

static FORMAT_MAP: OnceLock<HashMap<&'static str, FormatInfo>> = OnceLock::new();
static REG_CACHE: OnceLock<RwLock<HashMap<String, Option<ResolvedFormat>>>> = OnceLock::new();

macro_rules! fmt_entry {
    ($m:ident, $cat:expr, $desc:expr, $mime:expr, [ $($ext:expr),+ $(,)? ]) => {
        $(
            $m.insert(
                $ext,
                FormatInfo {
                    category: $cat,
                    description: $desc,
                    mime: $mime,
                },
            );
        )+
    };
}

fn format_map() -> &'static HashMap<&'static str, FormatInfo> {
    FORMAT_MAP.get_or_init(|| {
        let mut m = HashMap::with_capacity(420);

        // ── Images & Graphics ───────────────────────────────────────────────
        fmt_entry!(m, FileCategory::Image, "JPEG Image", "image/jpeg", ["jpg", "jpeg", "jpe", "jfif", "jif"]);
        fmt_entry!(m, FileCategory::Image, "PNG Image", "image/png", ["png", "apng"]);
        fmt_entry!(m, FileCategory::Image, "GIF Image", "image/gif", ["gif"]);
        fmt_entry!(m, FileCategory::Image, "WebP Image", "image/webp", ["webp"]);
        fmt_entry!(m, FileCategory::Image, "AVIF Image", "image/avif", ["avif", "avifs"]);
        fmt_entry!(m, FileCategory::Image, "JPEG XL Image", "image/jxl", ["jxl"]);
        fmt_entry!(m, FileCategory::Image, "HEIC/HEIF Photo", "image/heif", ["heic", "heif", "heics", "heifs", "hif"]);
        fmt_entry!(m, FileCategory::Image, "SVG Vector", "image/svg+xml", ["svg", "svgz"]);
        fmt_entry!(m, FileCategory::Image, "Bitmap Image", "image/bmp", ["bmp", "dib", "rle"]);
        fmt_entry!(m, FileCategory::Image, "TIFF Image", "image/tiff", ["tif", "tiff"]);
        fmt_entry!(m, FileCategory::Image, "Icon / Cursor", "image/x-icon", ["ico", "cur", "ani", "icns"]);
        fmt_entry!(m, FileCategory::Image, "Photoshop Document", "image/vnd.adobe.photoshop", ["psd", "psb"]);
        fmt_entry!(m, FileCategory::Image, "Adobe Illustrator", "application/postscript", ["ai", "eps", "ps"]);
        fmt_entry!(m, FileCategory::Image, "CorelDRAW Vector", "image/x-coreldraw", ["cdr"]);
        fmt_entry!(m, FileCategory::Image, "GIMP Image", "image/x-xcf", ["xcf"]);
        fmt_entry!(m, FileCategory::Image, "Krita Document", "application/x-krita", ["kra"]);
        fmt_entry!(m, FileCategory::Image, "OpenRaster Image", "image/openraster", ["ora"]);
        fmt_entry!(m, FileCategory::Image, "Figma Design", "application/octet-stream", ["fig"]);
        fmt_entry!(m, FileCategory::Image, "Sketch Design", "application/octet-stream", ["sketch"]);
        fmt_entry!(m, FileCategory::Image, "Affinity Design", "application/octet-stream", ["afdesign", "afphoto", "afpub"]);
        fmt_entry!(m, FileCategory::Image, "RAW Camera Photo", "image/x-raw", ["raw", "dng", "cr2", "cr3", "crw", "nef", "nrw", "arw", "srf", "sr2", "orf", "rw2", "pef", "raf", "3fr", "erf", "kdc", "mef", "mos", "mrw", "rwl", "x3f"]);
        fmt_entry!(m, FileCategory::Image, "JPEG 2000 Image", "image/jp2", ["jp2", "j2k", "jpf", "jpx"]);
        fmt_entry!(m, FileCategory::Image, "HDR / EXR Image", "image/vnd.radiance", ["hdr", "exr", "rgbe"]);
        fmt_entry!(m, FileCategory::Image, "Texture / TGA / DDS", "image/x-tga", ["tga", "dds", "ktx", "ktx2", "pcx", "ppm", "pgm", "pbm", "pnm", "wbmp", "xbm", "xpm", "emf", "wmf", "qoi"]);

        // ── Videos & Movies ─────────────────────────────────────────────────
        fmt_entry!(m, FileCategory::Video, "MP4 Video", "video/mp4", ["mp4", "m4v", "mp4v", "f4v"]);
        fmt_entry!(m, FileCategory::Video, "Matroska Video", "video/x-matroska", ["mkv", "mk3d", "mka", "mks"]);
        fmt_entry!(m, FileCategory::Video, "WebM Video", "video/webm", ["webm"]);
        fmt_entry!(m, FileCategory::Video, "QuickTime Video", "video/quicktime", ["mov", "qt"]);
        fmt_entry!(m, FileCategory::Video, "AVI Video", "video/x-msvideo", ["avi", "divx", "xvid"]);
        fmt_entry!(m, FileCategory::Video, "Windows Media Video", "video/x-ms-wmv", ["wmv", "asf", "wm"]);
        fmt_entry!(m, FileCategory::Video, "Flash Video", "video/x-flv", ["flv", "swf"]);
        fmt_entry!(m, FileCategory::Video, "MPEG Video", "video/mpeg", ["mpg", "mpeg", "mpe", "m1v", "m2v", "mp2v"]);
        fmt_entry!(m, FileCategory::Video, "Transport Stream Video", "video/mp2t", ["ts", "mts", "m2ts", "m2t", "tod", "mod"]);
        fmt_entry!(m, FileCategory::Video, "DVD Video Object", "video/dvd", ["vob", "ifo", "bup"]);
        fmt_entry!(m, FileCategory::Video, "3GPP Mobile Video", "video/3gpp", ["3gp", "3g2", "3gp2"]);
        fmt_entry!(m, FileCategory::Video, "Ogg Video", "video/ogg", ["ogv", "ogm"]);
        fmt_entry!(m, FileCategory::Video, "RealMedia Video", "application/vnd.rn-realmedia", ["rm", "rmvb", "rv"]);
        fmt_entry!(m, FileCategory::Video, "Pro / Broadcast Video", "application/mxf", ["mxf", "y4m", "dv", "bik", "bk2", "roq", "smk", "nsv", "flic", "flc", "fli"]);
        fmt_entry!(m, FileCategory::Video, "Video Project", "application/octet-stream", ["prproj", "aep", "veg", "drp", "kdenlive", "mlt", "fcpxml"]);
        fmt_entry!(m, FileCategory::Video, "Subtitle / Caption", "text/plain", ["srt", "vtt", "ass", "ssa", "sub", "idx", "lrc", "sbv"]);

        // ── Audio & Music ───────────────────────────────────────────────────
        fmt_entry!(m, FileCategory::Audio, "MP3 Audio", "audio/mpeg", ["mp3", "mp2", "mp1"]);
        fmt_entry!(m, FileCategory::Audio, "FLAC Lossless Audio", "audio/flac", ["flac", "fla"]);
        fmt_entry!(m, FileCategory::Audio, "WAV Audio", "audio/wav", ["wav", "wave", "bwf"]);
        fmt_entry!(m, FileCategory::Audio, "AAC / M4A Audio", "audio/aac", ["aac", "m4a", "m4b", "m4p", "m4r", "adts"]);
        fmt_entry!(m, FileCategory::Audio, "Ogg Vorbis Audio", "audio/ogg", ["ogg", "oga", "spx"]);
        fmt_entry!(m, FileCategory::Audio, "Opus Audio", "audio/opus", ["opus"]);
        fmt_entry!(m, FileCategory::Audio, "Windows Media Audio", "audio/x-ms-wma", ["wma"]);
        fmt_entry!(m, FileCategory::Audio, "AIFF Audio", "audio/aiff", ["aiff", "aif", "aifc"]);
        fmt_entry!(m, FileCategory::Audio, "Lossless Audio", "audio/x-ape", ["alac", "ape", "wv", "tak", "tta", "mpc"]);
        fmt_entry!(m, FileCategory::Audio, "MIDI Sequence", "audio/midi", ["mid", "midi", "kar", "rmi"]);
        fmt_entry!(m, FileCategory::Audio, "AMR Voice Audio", "audio/amr", ["amr", "awb"]);
        fmt_entry!(m, FileCategory::Audio, "Surround / Cinema Audio", "audio/ac3", ["ac3", "eac3", "dts", "dtshd", "thd", "mka"]);
        fmt_entry!(m, FileCategory::Audio, "DSD Hi-Res Audio", "audio/x-dsf", ["dsf", "dff", "caf", "au", "snd", "ra", "voc"]);
        fmt_entry!(m, FileCategory::Audio, "Tracker Module", "audio/x-mod", ["xm", "it", "s3m", "mtm", "stm", "669"]);
        fmt_entry!(m, FileCategory::Audio, "Playlist", "audio/x-mpegurl", ["m3u", "m3u8", "pls", "xspf", "wpl", "asx"]);
        fmt_entry!(m, FileCategory::Audio, "DAW Project", "application/octet-stream", ["flp", "als", "logicx", "rpp", "ptx", "aup3", "aup", "band"]);

        // ── PDF Documents ───────────────────────────────────────────────────
        fmt_entry!(m, FileCategory::Pdf, "PDF Document", "application/pdf", ["pdf"]);
        fmt_entry!(m, FileCategory::Pdf, "PDF Form Data", "application/vnd.fdf", ["fdf", "xfdf"]);
        fmt_entry!(m, FileCategory::Pdf, "XPS Document", "application/oxps", ["xps", "oxps"]);

        // ── Documents & Text ────────────────────────────────────────────────
        fmt_entry!(m, FileCategory::Document, "Word Document", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", ["docx", "docm", "dotx", "dotm"]);
        fmt_entry!(m, FileCategory::Document, "Word 97-2003 Doc", "application/msword", ["doc", "dot"]);
        fmt_entry!(m, FileCategory::Document, "Rich Text Document", "application/rtf", ["rtf"]);
        fmt_entry!(m, FileCategory::Document, "Plain Text", "text/plain", ["txt", "text", "asc", "nfo", "diz", "me", "1st", "readme", "license"]);
        fmt_entry!(m, FileCategory::Document, "Markdown Document", "text/markdown", ["md", "markdown", "mdown", "mkd", "mdx"]);
        fmt_entry!(m, FileCategory::Document, "OpenDocument Text", "application/vnd.oasis.opendocument.text", ["odt", "ott", "odm", "sxw"]);
        fmt_entry!(m, FileCategory::Document, "Apple Pages Doc", "application/vnd.apple.pages", ["pages"]);
        fmt_entry!(m, FileCategory::Document, "LaTeX Document", "application/x-latex", ["tex", "latex", "ltx", "sty", "cls", "bib"]);
        fmt_entry!(m, FileCategory::Document, "Structured Markup Doc", "text/plain", ["rst", "adoc", "asciidoc", "org", "wiki", "textile", "typ"]);
        fmt_entry!(m, FileCategory::Document, "Legacy Word Processor", "application/octet-stream", ["wps", "wpd", "abw", "lwp", "sxw", "wri", "sdw", "indd", "idml"]);
        fmt_entry!(m, FileCategory::Document, "Compiled HTML Help", "application/vnd.ms-htmlhelp", ["chm", "hlp"]);
        fmt_entry!(m, FileCategory::Document, "OneNote Notebook", "application/onenote", ["one", "onepkg", "onetoc2"]);
        fmt_entry!(m, FileCategory::Document, "Email Message", "message/rfc822", ["eml", "msg", "mbox", "emlx", "oft"]);
        fmt_entry!(m, FileCategory::Document, "Calendar / Contact", "text/calendar", ["ics", "ifb", "vcf", "vcard"]);

        // ── Spreadsheets & Tables ───────────────────────────────────────────
        fmt_entry!(m, FileCategory::Spreadsheet, "Excel Workbook", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", ["xlsx", "xlsm", "xlsb", "xltx", "xltm", "xlam"]);
        fmt_entry!(m, FileCategory::Spreadsheet, "Excel 97-2003 Sheet", "application/vnd.ms-excel", ["xls", "xlt", "xla"]);
        fmt_entry!(m, FileCategory::Spreadsheet, "CSV Table", "text/csv", ["csv"]);
        fmt_entry!(m, FileCategory::Spreadsheet, "TSV Table", "text/tab-separated-values", ["tsv", "tab"]);
        fmt_entry!(m, FileCategory::Spreadsheet, "OpenDocument Sheet", "application/vnd.oasis.opendocument.spreadsheet", ["ods", "ots", "sxc", "fods"]);
        fmt_entry!(m, FileCategory::Spreadsheet, "Apple Numbers Sheet", "application/vnd.apple.numbers", ["numbers"]);
        fmt_entry!(m, FileCategory::Spreadsheet, "Dataframe / Columnar", "application/octet-stream", ["parquet", "feather", "arrow", "ipc", "orc", "dta", "sav", "sas7bdat", "rds", "rdata"]);
        fmt_entry!(m, FileCategory::Spreadsheet, "Legacy Spreadsheet", "application/octet-stream", ["wk1", "wk3", "wk4", "123", "dif", "slk", "sylk", "qpw"]);

        // ── Presentations & Slides ──────────────────────────────────────────
        fmt_entry!(m, FileCategory::Presentation, "PowerPoint Slides", "application/vnd.openxmlformats-officedocument.presentationml.presentation", ["pptx", "pptm", "ppsx", "ppsm", "potx", "potm"]);
        fmt_entry!(m, FileCategory::Presentation, "PowerPoint 97-2003", "application/vnd.ms-powerpoint", ["ppt", "pps", "pot"]);
        fmt_entry!(m, FileCategory::Presentation, "OpenDocument Slides", "application/vnd.oasis.opendocument.presentation", ["odp", "otp", "sxi", "fodp"]);
        fmt_entry!(m, FileCategory::Presentation, "Apple Keynote", "application/vnd.apple.keynote", ["key", "keynote"]);

        // ── Ebooks & Comics ─────────────────────────────────────────────────
        fmt_entry!(m, FileCategory::Ebook, "EPUB Ebook", "application/epub+zip", ["epub"]);
        fmt_entry!(m, FileCategory::Ebook, "Kindle Ebook", "application/x-mobipocket-ebook", ["mobi", "azw", "azw3", "azw4", "kfx", "prc"]);
        fmt_entry!(m, FileCategory::Ebook, "DjVu Document", "image/vnd.djvu", ["djvu", "djv"]);
        fmt_entry!(m, FileCategory::Ebook, "FictionBook Ebook", "application/x-fictionbook+xml", ["fb2", "fbz"]);
        fmt_entry!(m, FileCategory::Ebook, "Comic Archive", "application/x-cbz", ["cbz", "cbr", "cb7", "cbt", "cba"]);
        fmt_entry!(m, FileCategory::Ebook, "Legacy Ebook", "application/octet-stream", ["lit", "lrf", "lrx", "pdb", "tcr", "ibooks", "xeb"]);

        // ── Archives & Packages ─────────────────────────────────────────────
        fmt_entry!(m, FileCategory::Archive, "ZIP Archive", "application/zip", ["zip", "zipx", "z01"]);
        fmt_entry!(m, FileCategory::Archive, "RAR Archive", "application/vnd.rar", ["rar", "rev", "r00", "r01"]);
        fmt_entry!(m, FileCategory::Archive, "7-Zip Archive", "application/x-7z-compressed", ["7z"]);
        fmt_entry!(m, FileCategory::Archive, "TAR Archive", "application/x-tar", ["tar", "gtar"]);
        fmt_entry!(m, FileCategory::Archive, "GZip Archive", "application/gzip", ["gz", "gzip", "tgz", "taz"]);
        fmt_entry!(m, FileCategory::Archive, "BZip2 Archive", "application/x-bzip2", ["bz2", "bzip2", "tbz", "tbz2"]);
        fmt_entry!(m, FileCategory::Archive, "XZ / LZMA Archive", "application/x-xz", ["xz", "txz", "lzma", "tlz"]);
        fmt_entry!(m, FileCategory::Archive, "Zstandard Archive", "application/zstd", ["zst", "zstd", "tzst"]);
        fmt_entry!(m, FileCategory::Archive, "Fast / Legacy Archive", "application/octet-stream", ["lz", "lz4", "lzh", "lha", "lzo", "br", "snappy", "arj", "ace", "z", "cpio", "arc", "pak", "zoo", "pea", "sit", "sitx"]);
        fmt_entry!(m, FileCategory::Archive, "Windows Cabinet", "application/vnd.ms-cab-compressed", ["cab"]);
        fmt_entry!(m, FileCategory::Archive, "Java Archive", "application/java-archive", ["jar", "war", "ear", "aar"]);
        fmt_entry!(m, FileCategory::Archive, "Mobile App Package", "application/vnd.android.package-archive", ["apk", "apks", "apkm", "xapk", "aab", "ipa"]);
        fmt_entry!(m, FileCategory::Archive, "Software Package", "application/octet-stream", ["whl", "egg", "nupkg", "snupkg", "vsix", "crx", "xpi", "gem", "tgz", "deb", "rpm", "flatpak", "snap", "conda"]);

        // ── Disk & VM Images ────────────────────────────────────────────────
        fmt_entry!(m, FileCategory::DiskImage, "ISO Disc Image", "application/x-iso9660-image", ["iso", "udf", "cso"]);
        fmt_entry!(m, FileCategory::DiskImage, "Raw Disk Image", "application/octet-stream", ["img", "ima", "dd", "dmg", "sparseimage", "toast"]);
        fmt_entry!(m, FileCategory::DiskImage, "Virtual Hard Disk", "application/octet-stream", ["vhd", "vhdx", "vmdk", "vdi", "qcow", "qcow2", "ova", "ovf", "hdd", "pvm", "avhdx"]);
        fmt_entry!(m, FileCategory::DiskImage, "Windows Image", "application/x-ms-wim", ["wim", "esd", "swm", "ffu"]);
        fmt_entry!(m, FileCategory::DiskImage, "Optical Disc Dump", "application/octet-stream", ["cue", "nrg", "mdf", "mds", "ccd", "cdi", "daa", "uif"]);
        fmt_entry!(m, FileCategory::DiskImage, "Game ROM / Image", "application/octet-stream", ["rom", "nes", "sfc", "smc", "gba", "gbc", "gb", "nds", "3ds", "cia", "nsp", "xci", "rvz", "wbfs", "chd"]);

        // ── Source Code & Scripts ───────────────────────────────────────────
        fmt_entry!(m, FileCategory::Code, "Rust Source", "text/x-rust", ["rs"]);
        fmt_entry!(m, FileCategory::Code, "Python Source", "text/x-python", ["py", "pyw", "pyi", "pyx", "ipynb"]);
        fmt_entry!(m, FileCategory::Code, "JavaScript Source", "text/javascript", ["js", "mjs", "cjs", "jsx"]);
        fmt_entry!(m, FileCategory::Code, "TypeScript Source", "text/typescript", ["ts", "mts", "cts", "tsx"]);
        fmt_entry!(m, FileCategory::Code, "HTML Document", "text/html", ["html", "htm", "xhtml", "mht", "mhtml"]);
        fmt_entry!(m, FileCategory::Code, "CSS Stylesheet", "text/css", ["css", "scss", "sass", "less", "styl", "pcss"]);
        fmt_entry!(m, FileCategory::Code, "Web Framework", "text/plain", ["vue", "svelte", "astro", "razor", "cshtml", "erb", "ejs", "hbs", "pug", "twig", "jinja", "j2"]);
        fmt_entry!(m, FileCategory::Code, "C / C++ Source", "text/x-c", ["c", "h", "cpp", "hpp", "cc", "cxx", "hh", "hxx", "inl", "ipp", "cu", "cuh"]);
        fmt_entry!(m, FileCategory::Code, "C# / .NET Source", "text/x-csharp", ["cs", "csx", "fs", "fsx", "fsi", "vb", "csproj", "fsproj", "vbproj", "sln", "slnx", "xaml"]);
        fmt_entry!(m, FileCategory::Code, "Java / JVM Source", "text/x-java-source", ["java", "kt", "kts", "scala", "sc", "groovy", "gradle", "clj", "cljs", "edn"]);
        fmt_entry!(m, FileCategory::Code, "Go Source", "text/x-go", ["go"]);
        fmt_entry!(m, FileCategory::Code, "PHP Source", "text/x-php", ["php", "phtml", "php8"]);
        fmt_entry!(m, FileCategory::Code, "Ruby Source", "text/x-ruby", ["rb", "rake", "gemspec"]);
        fmt_entry!(m, FileCategory::Code, "Swift / Objective-C", "text/x-swift", ["swift", "m", "mm"]);
        fmt_entry!(m, FileCategory::Code, "Dart / Flutter", "application/dart", ["dart"]);
        fmt_entry!(m, FileCategory::Code, "Systems / Alt Lang", "text/plain", ["zig", "nim", "v", "d", "cr", "odin", "jai", "ex", "exs", "erl", "hrl", "hs", "lhs", "ml", "mli", "elm", "purs", "lisp", "el", "scm", "rkt", "jl", "r", "rmd", "lua", "pl", "pm", "tcl", "awk", "sed", "pas", "pp", "ada", "adb", "ads", "f", "f90", "f95", "cob", "cbl", "sol", "vy", "move", "cairo", "mojo", "gleam", "hx"]);
        fmt_entry!(m, FileCategory::Code, "Assembly Source", "text/x-asm", ["asm", "s", "nasm", "inc"]);
        fmt_entry!(m, FileCategory::Code, "Shader Source", "text/plain", ["glsl", "hlsl", "wgsl", "vert", "frag", "comp", "geom", "metal"]);
        fmt_entry!(m, FileCategory::Code, "WebAssembly", "application/wasm", ["wasm", "wat"]);
        fmt_entry!(m, FileCategory::Code, "Shell Script", "application/x-sh", ["sh", "bash", "zsh", "fish", "ksh", "csh", "nu"]);
        fmt_entry!(m, FileCategory::Code, "PowerShell Script", "text/plain", ["ps1", "psm1", "psd1", "ps1xml"]);
        fmt_entry!(m, FileCategory::Code, "Windows Batch Script", "application/x-bat", ["bat", "cmd", "vbs", "vbe", "wsf", "wsh", "ahk", "au3"]);
        fmt_entry!(m, FileCategory::Code, "SQL / Query", "application/sql", ["sql", "ddl", "dml", "graphql", "gql", "cypher", "jq", "prql"]);
        fmt_entry!(m, FileCategory::Code, "IDL / Build / IaC", "text/plain", ["proto", "thrift", "capnp", "tf", "tfvars", "hcl", "bicep", "cmake", "mk", "mak", "ninja", "bazel", "bzl", "dockerfile", "containerfile", "nix", "patch", "diff"]);
        fmt_entry!(m, FileCategory::Code, "Compiled Bytecode", "application/octet-stream", ["pyc", "pyo", "pyd", "class", "dex", "o", "obj", "a", "lib", "pdb"]);

        // ── Data, DB & Config ───────────────────────────────────────────────
        fmt_entry!(m, FileCategory::DataConfig, "JSON Data", "application/json", ["json", "jsonc", "json5", "ndjson", "jsonl", "har", "geojson", "topojson", "webmanifest", "map"]);
        fmt_entry!(m, FileCategory::DataConfig, "YAML Config", "application/yaml", ["yaml", "yml"]);
        fmt_entry!(m, FileCategory::DataConfig, "TOML Config", "application/toml", ["toml"]);
        fmt_entry!(m, FileCategory::DataConfig, "XML Data", "application/xml", ["xml", "xsd", "xsl", "xslt", "dtd", "plist", "manifest", "rss", "atom", "opml", "kml", "gpx", "tcx", "resx", "props", "targets", "nuspec", "config", "iml", "ui", "qrc"]);
        fmt_entry!(m, FileCategory::DataConfig, "Config / Settings", "text/plain", ["ini", "cfg", "conf", "cnf", "env", "properties", "editorconfig", "gitignore", "gitattributes", "npmrc", "pypirc", "htaccess", "inf", "rc", "lock"]);
        fmt_entry!(m, FileCategory::DataConfig, "Windows Registry File", "text/plain", ["reg"]);
        fmt_entry!(m, FileCategory::DataConfig, "SQLite Database", "application/vnd.sqlite3", ["sqlite", "sqlite3", "db", "db3", "s3db", "sl3"]);
        fmt_entry!(m, FileCategory::DataConfig, "Database File", "application/octet-stream", ["mdb", "accdb", "accde", "dbf", "mdf", "ldf", "ndf", "frm", "ibd", "rdb", "duckdb", "leveldb", "realm", "kdbx", "kdb", "pst", "ost"]);
        fmt_entry!(m, FileCategory::DataConfig, "Binary Data / Serialization", "application/octet-stream", ["avro", "msgpack", "cbor", "bson", "pb", "dat", "bin", "hex", "rawdata"]);
        fmt_entry!(m, FileCategory::DataConfig, "ML / Scientific Data", "application/octet-stream", ["npy", "npz", "h5", "hdf5", "hdf", "nc", "mat", "fits", "pt", "pth", "onnx", "safetensors", "gguf", "ggml", "ckpt", "tflite", "pbtxt", "pkl", "pickle", "joblib", "model"]);
        fmt_entry!(m, FileCategory::DataConfig, "GIS / Map Data", "application/octet-stream", ["shp", "shx", "prj", "kmz", "gpkg", "mbtiles", "osm", "las", "laz"]);
        fmt_entry!(m, FileCategory::DataConfig, "Cert / Crypto / Key", "application/x-x509-ca-cert", ["pem", "crt", "cer", "der", "pfx", "p12", "p7b", "csr", "crl", "key", "pub", "ppk", "gpg", "pgp", "sig", "jks", "keystore"]);
        fmt_entry!(m, FileCategory::DataConfig, "Network Capture", "application/vnd.tcpdump.pcap", ["pcap", "pcapng", "cap", "etl"]);
        fmt_entry!(m, FileCategory::DataConfig, "Torrent Metadata", "application/x-bittorrent", ["torrent"]);

        // ── Programs & Libraries ────────────────────────────────────────────
        fmt_entry!(m, FileCategory::Program, "Windows Executable", "application/vnd.microsoft.portable-executable", ["exe", "com"]);
        fmt_entry!(m, FileCategory::Program, "Windows Installer", "application/x-msi", ["msi", "msp", "mst", "msix", "msixbundle", "appx", "appxbundle"]);
        fmt_entry!(m, FileCategory::Program, "Dynamic Library", "application/x-msdownload", ["dll", "ocx", "ax", "tlb"]);
        fmt_entry!(m, FileCategory::Program, "Driver / Kernel Module", "application/octet-stream", ["sys", "drv", "vxd"]);
        fmt_entry!(m, FileCategory::Program, "Control Panel / Snap-in", "application/octet-stream", ["cpl", "msc", "scr", "hta", "gadget"]);
        fmt_entry!(m, FileCategory::Program, "Windows Shortcut", "application/x-ms-shortcut", ["lnk", "pif"]);
        fmt_entry!(m, FileCategory::Program, "Internet Shortcut", "text/uri-list", ["url", "webloc", "desktop"]);
        fmt_entry!(m, FileCategory::Program, "Cross-Platform Binary", "application/octet-stream", ["elf", "so", "dylib", "appimage", "run", "pkg", "dmg", "xex", "fw"]);

        // ── Fonts & Typography ──────────────────────────────────────────────
        fmt_entry!(m, FileCategory::Font, "TrueType Font", "font/ttf", ["ttf", "ttc"]);
        fmt_entry!(m, FileCategory::Font, "OpenType Font", "font/otf", ["otf", "otc"]);
        fmt_entry!(m, FileCategory::Font, "Web Font (WOFF)", "font/woff", ["woff"]);
        fmt_entry!(m, FileCategory::Font, "Web Font (WOFF2)", "font/woff2", ["woff2"]);
        fmt_entry!(m, FileCategory::Font, "Legacy / Bitmap Font", "application/octet-stream", ["eot", "fon", "fnt", "pfb", "pfm", "bdf", "pcf", "dfont"]);

        // ── 3D Models & CAD ─────────────────────────────────────────────────
        fmt_entry!(m, FileCategory::Model3dCad, "Wavefront 3D Model", "model/obj", ["obj", "mtl"]);
        fmt_entry!(m, FileCategory::Model3dCad, "STL 3D Print Mesh", "model/stl", ["stl", "3mf", "amf"]);
        fmt_entry!(m, FileCategory::Model3dCad, "glTF / GLB 3D Asset", "model/gltf-binary", ["gltf", "glb"]);
        fmt_entry!(m, FileCategory::Model3dCad, "Autodesk FBX", "application/octet-stream", ["fbx", "3ds", "max", "ma", "mb", "bip"]);
        fmt_entry!(m, FileCategory::Model3dCad, "Blender Scene", "application/x-blender", ["blend", "blend1"]);
        fmt_entry!(m, FileCategory::Model3dCad, "3D Scene / Avatar", "application/octet-stream", ["dae", "c4d", "ply", "usd", "usda", "usdc", "usdz", "vrm", "x3d", "wrl", "abc", "bvh", "lwo", "skp", "zpr", "ztl"]);
        fmt_entry!(m, FileCategory::Model3dCad, "AutoCAD Drawing", "application/acad", ["dwg", "dxf", "dwf", "dwt", "dgn"]);
        fmt_entry!(m, FileCategory::Model3dCad, "CAD Exchange / Solid", "application/step", ["step", "stp", "iges", "igs", "brep", "sat", "sldprt", "sldasm", "slddrw", "ipt", "iam", "catpart", "catproduct", "fcstd", "scad", "3dm", "gcode"]);
        fmt_entry!(m, FileCategory::Model3dCad, "Game Engine Asset", "application/octet-stream", ["unity", "unitypackage", "prefab", "uasset", "umap", "bsp", "vpk", "wad", "nif", "mdl"]);

        // ── System, Logs & Temp ─────────────────────────────────────────────
        fmt_entry!(m, FileCategory::SystemTemp, "Log File", "text/plain", ["log", "logs", "out", "err", "trace"]);
        fmt_entry!(m, FileCategory::SystemTemp, "Temporary File", "application/octet-stream", ["tmp", "temp", "swp", "swo", "swn", "bak", "old", "orig", "cache", "lck", "pid", "aria2"]);
        fmt_entry!(m, FileCategory::SystemTemp, "Partial Download", "application/octet-stream", ["part", "partial", "crdownload", "opdownload", "download", "!ut", "!qb", "bc!"]);
        fmt_entry!(m, FileCategory::SystemTemp, "Windows Crash / Event", "application/octet-stream", ["dmp", "mdmp", "hdmp", "evtx", "evt", "wer", "pf", "mui", "cat", "ntx", "etl", "mum", "manifest", "sdb", "nls", "winmd", "pri", "thm", "thmx"]);
        fmt_entry!(m, FileCategory::SystemTemp, "OS Metadata", "application/octet-stream", ["ds_store", "localized", "thumbs", "db-wal", "db-shm", "sqlite-wal", "sqlite-shm"]);

        m
    })
}

/// Classify a file strictly by extension (plus special extensionless filenames like `Dockerfile`, `Makefile`, `LICENSE`).
pub fn classify_filename(name: &str, ext_lower: &str) -> ResolvedFormat {
    if !ext_lower.is_empty() {
        if let Some(info) = format_map().get(ext_lower) {
            return ResolvedFormat {
                category: info.category,
                description: info.description.to_string(),
                mime: info.mime.to_string(),
            };
        }
        // Fallback: ask Windows Registry (cached) for rare installed app extensions!
        if let Some(reg) = registry_fallback(ext_lower) {
            return reg;
        }
        return ResolvedFormat {
            category: FileCategory::Other,
            description: format!("{} File", ext_lower.to_ascii_uppercase()),
            mime: "application/octet-stream".to_string(),
        };
    }

    // Well-known extensionless files across dev/internet/OS
    let lower = name.to_ascii_lowercase();
    let special = match lower.as_str() {
        "dockerfile" | "containerfile" => Some((FileCategory::Code, "Dockerfile", "text/x-dockerfile")),
        "makefile" | "gnumakefile" | "cmakelists" | "rakefile" | "justfile" | "gemfile"
        | "podfile" | "vagrantfile" | "procfile" | "jenkinsfile" | "brewfile" => {
            Some((FileCategory::Code, "Build / Task File", "text/plain"))
        }
        "readme" | "license" | "licence" | "copying" | "authors" | "contributors" | "changelog"
        | "news" | "todo" | "notice" | "install" => {
            Some((FileCategory::Document, "Text Document", "text/plain"))
        }
        ".gitignore" | ".gitattributes" | ".gitmodules" | ".dockerignore" | ".editorconfig"
        | ".env" | ".eslintrc" | ".prettierrc" | ".npmrc" | ".yarnrc" | ".babelrc" | "hosts"
        | "fstab" | "crontab" => Some((FileCategory::DataConfig, "Config File", "text/plain")),
        ".bashrc" | ".zshrc" | ".profile" | ".bash_profile" | ".zprofile" => {
            Some((FileCategory::Code, "Shell Profile", "application/x-sh"))
        }
        ".ds_store" | "desktop.ini" | "thumbs.db" => {
            Some((FileCategory::SystemTemp, "OS Metadata", "application/octet-stream"))
        }
        _ => None,
    };

    if let Some((category, desc, mime)) = special {
        ResolvedFormat {
            category,
            description: desc.to_string(),
            mime: mime.to_string(),
        }
    } else {
        ResolvedFormat {
            category: FileCategory::Other,
            description: "File".to_string(),
            mime: "application/octet-stream".to_string(),
        }
    }
}

/// Extract lowercase extension, handling compound formats cleanly where helpful.
pub fn extract_extension(name: &str) -> String {
    if let Some(dot) = name.rfind('.') {
        // Leading dot dotfiles like `.gitignore` have no extension unless another dot exists
        if dot == 0 || dot + 1 >= name.len() {
            return String::new();
        }
        let ext = &name[dot + 1..];
        if ext.len() <= 16 && ext.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '!') {
            return ext.to_ascii_lowercase();
        }
    }
    String::new()
}

/// Number of built-in known extensions (for display in Analytics / About).
pub fn known_extension_count() -> usize {
    format_map().len()
}

fn registry_fallback(ext_lower: &str) -> Option<ResolvedFormat> {
    let cache = REG_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Ok(guard) = cache.read() {
        if let Some(hit) = guard.get(ext_lower) {
            return hit.clone();
        }
    }

    let looked_up = crate::win_api::lookup_registry_extension(ext_lower);
    if let Ok(mut guard) = cache.write() {
        guard.insert(ext_lower.to_string(), looked_up.clone());
    }
    looked_up
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_common_and_rare_formats() {
        assert_eq!(classify_filename("photo.HEIC", "heic").category, FileCategory::Image);
        assert_eq!(classify_filename("clip.mkv", "mkv").category, FileCategory::Video);
        assert_eq!(classify_filename("song.opus", "opus").category, FileCategory::Audio);
        assert_eq!(classify_filename("report.pdf", "pdf").category, FileCategory::Pdf);
        assert_eq!(classify_filename("notes.docx", "docx").category, FileCategory::Document);
        assert_eq!(classify_filename("data.parquet", "parquet").category, FileCategory::Spreadsheet);
        assert_eq!(classify_filename("deck.pptx", "pptx").category, FileCategory::Presentation);
        assert_eq!(classify_filename("book.epub", "epub").category, FileCategory::Ebook);
        assert_eq!(classify_filename("app.whl", "whl").category, FileCategory::Archive);
        assert_eq!(classify_filename("win.iso", "iso").category, FileCategory::DiskImage);
        assert_eq!(classify_filename("main.rs", "rs").category, FileCategory::Code);
        assert_eq!(classify_filename("model.safetensors", "safetensors").category, FileCategory::DataConfig);
        assert_eq!(classify_filename("setup.msi", "msi").category, FileCategory::Program);
        assert_eq!(classify_filename("inter.woff2", "woff2").category, FileCategory::Font);
        assert_eq!(classify_filename("part.step", "step").category, FileCategory::Model3dCad);
        assert_eq!(classify_filename("file.crdownload", "crdownload").category, FileCategory::SystemTemp);
        assert_eq!(classify_filename("Dockerfile", "").category, FileCategory::Code);
        assert_eq!(classify_filename("LICENSE", "").category, FileCategory::Document);
    }

    #[test]
    fn extracts_extensions_safely() {
        assert_eq!(extract_extension("hello.PDF"), "pdf");
        assert_eq!(extract_extension("archive.tar.gz"), "gz");
        assert_eq!(extract_extension(".gitignore"), "");
        assert_eq!(extract_extension("noext"), "");
        assert_eq!(extract_extension("trailing."), "");
    }
}
