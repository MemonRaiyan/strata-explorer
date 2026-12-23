use crate::file_types::FileCategory;
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::imageops::FilterType;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

#[derive(Debug, Clone)]
pub enum InspectorContent {
    None,
    Image {
        width: u32,
        height: u32,
        image: ColorImage,
    },
    Text {
        snippet: String,
        truncated: bool,
        line_count: usize,
    },
    Hex {
        dump: String,
        note: Option<String>,
    },
    FolderSummary {
        direct_items: usize,
        direct_dirs: usize,
        direct_files: usize,
    },
    Error(String),
}

struct ThumbResult {
    path: PathBuf,
    image: Option<(ColorImage, u32, u32)>,
}

struct PreviewResult {
    path: PathBuf,
    content: InspectorContent,
}

/// Manages async background thumbnail loading and inspector preview decoding.
pub struct PreviewManager {
    thumb_tx: Sender<ThumbResult>,
    thumb_rx: Receiver<ThumbResult>,
    thumbs: HashMap<PathBuf, TextureHandle>,
    thumb_order: VecDeque<PathBuf>,
    thumb_failed: HashSet<PathBuf>,
    thumb_in_flight: HashSet<PathBuf>,

    preview_tx: Sender<PreviewResult>,
    preview_rx: Receiver<PreviewResult>,
    pub active_preview_path: Option<PathBuf>,
    pub active_preview_tex: Option<TextureHandle>,
    pub active_preview: InspectorContent,
    pub preview_loading: bool,
}

impl PreviewManager {
    const MAX_CACHED_THUMBS: usize = 120;
    const MAX_IN_FLIGHT: usize = 4;

    pub fn new() -> Self {
        let (thumb_tx, thumb_rx) = channel();
        let (preview_tx, preview_rx) = channel();
        Self {
            thumb_tx,
            thumb_rx,
            thumbs: HashMap::new(),
            thumb_order: VecDeque::new(),
            thumb_failed: HashSet::new(),
            thumb_in_flight: HashSet::new(),
            preview_tx,
            preview_rx,
            active_preview_path: None,
            active_preview_tex: None,
            active_preview: InspectorContent::None,
            preview_loading: false,
        }
    }

    pub fn poll(&mut self, ctx: &Context) {
        while let Ok(res) = self.thumb_rx.try_recv() {
            self.thumb_in_flight.remove(&res.path);
            if let Some((img, _, _)) = res.image {
                let handle = ctx.load_texture(
                    format!("thumb:{}", res.path.to_string_lossy()),
                    img,
                    TextureOptions::LINEAR,
                );
                self.thumbs.insert(res.path.clone(), handle);
                self.thumb_order.push_back(res.path);
                while self.thumb_order.len() > Self::MAX_CACHED_THUMBS {
                    if let Some(old) = self.thumb_order.pop_front() {
                        self.thumbs.remove(&old);
                    }
                }
            } else {
                self.thumb_failed.insert(res.path);
            }
        }

        while let Ok(res) = self.preview_rx.try_recv() {
            if self.active_preview_path.as_ref() == Some(&res.path) {
                self.preview_loading = false;
                if let InspectorContent::Image { ref image, .. } = res.content {
                    self.active_preview_tex = Some(ctx.load_texture(
                        format!("preview:{}", res.path.to_string_lossy()),
                        image.clone(),
                        TextureOptions::LINEAR,
                    ));
                } else {
                    self.active_preview_tex = None;
                }
                self.active_preview = res.content;
            }
        }
    }

    pub fn clear_thumbs(&mut self) {
        self.thumbs.clear();
        self.thumb_order.clear();
        self.thumb_failed.clear();
        self.thumb_in_flight.clear();
    }

    pub fn get_thumb(&mut self, ctx: &Context, path: &Path, ext: &str) -> Option<&TextureHandle> {
        if !FileCategory::is_raster_image_ext(ext) {
            return None;
        }
        if self.thumbs.contains_key(path) {
            return self.thumbs.get(path);
        }
        if !self.thumb_failed.contains(path)
            && !self.thumb_in_flight.contains(path)
            && self.thumb_in_flight.len() < Self::MAX_IN_FLIGHT
        {
            let pb = path.to_path_buf();
            self.thumb_in_flight.insert(pb.clone());
            let tx = self.thumb_tx.clone();
            let ctx_clone = ctx.clone();
            std::thread::spawn(move || {
                let loaded = decode_image_scaled(&pb, 220);
                let _ = tx.send(ThumbResult {
                    path: pb,
                    image: loaded,
                });
                ctx_clone.request_repaint();
            });
        }
        None
    }

    pub fn request_preview(
        &mut self,
        ctx: &Context,
        path: PathBuf,
        ext: String,
        category: FileCategory,
        is_dir: bool,
        size: u64,
    ) {
        if self.active_preview_path.as_ref() == Some(&path) {
            return;
        }
        self.active_preview_path = Some(path.clone());
        self.active_preview_tex = None;
        self.active_preview = InspectorContent::None;
        self.preview_loading = true;

        let tx = self.preview_tx.clone();
        let ctx_clone = ctx.clone();
        std::thread::spawn(move || {
            let content = load_preview(&path, &ext, category, is_dir, size);
            let _ = tx.send(PreviewResult { path, content });
            ctx_clone.request_repaint();
        });
    }

    pub fn clear_preview(&mut self) {
        self.active_preview_path = None;
        self.active_preview_tex = None;
        self.active_preview = InspectorContent::None;
        self.preview_loading = false;
    }
}

fn decode_image_scaled(path: &Path, max_dim: u32) -> Option<(ColorImage, u32, u32)> {
    // Keep RAM and CPU light by skipping giant images in live thumbnails
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > 12 * 1024 * 1024 {
        return None;
    }
    let img = image::open(path).ok()?;
    let orig_w = img.width();
    let orig_h = img.height();
    let resized = if orig_w > max_dim || orig_h > max_dim {
        img.resize(max_dim, max_dim, FilterType::Triangle)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some((color, orig_w, orig_h))
}

fn load_preview(
    path: &Path,
    ext: &str,
    category: FileCategory,
    is_dir: bool,
    size: u64,
) -> InspectorContent {
    if is_dir {
        let mut direct_items = 0usize;
        let mut direct_dirs = 0usize;
        let mut direct_files = 0usize;
        if let Ok(rd) = std::fs::read_dir(path) {
            for entry in rd.flatten() {
                direct_items += 1;
                if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    direct_dirs += 1;
                } else {
                    direct_files += 1;
                }
                if direct_items >= 50_000 {
                    break;
                }
            }
        }
        return InspectorContent::FolderSummary {
            direct_items,
            direct_dirs,
            direct_files,
        };
    }

    if FileCategory::is_raster_image_ext(ext) {
        if let Some((image, width, height)) = decode_image_scaled(path, 520) {
            return InspectorContent::Image {
                width,
                height,
                image,
            };
        }
    }

    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(e) => return InspectorContent::Error(format!("Unreadable: {e}")),
    };

    let max_read = if category.is_text_previewable() || ext == "svg" || ext == "srt" || ext == "vtt" {
        16 * 1024
    } else {
        2048
    };
    let mut buf = vec![0u8; max_read];
    let n = match file.read(&mut buf) {
        Ok(n) => n,
        Err(e) => return InspectorContent::Error(format!("Read error: {e}")),
    };
    buf.truncate(n);

    if n == 0 {
        return InspectorContent::Text {
            snippet: "(Empty file)".into(),
            truncated: false,
            line_count: 0,
        };
    }

    // Detect if content is likely UTF-8 text (no NUL bytes in first chunk)
    let is_binary = buf[..n.min(2048)].contains(&0);
    if !is_binary {
        if let Ok(text) = std::str::from_utf8(&buf) {
            let truncated = (n as u64) < size;
            let line_count = text.lines().count();
            let snippet: String = text.lines().take(120).collect::<Vec<_>>().join("\n");
            return InspectorContent::Text {
                snippet,
                truncated: truncated || line_count > 120,
                line_count,
            };
        }
    }

    // Build sleek hex header dump for binary / PDF / media / executable / unknown formats
    let note = if buf.starts_with(b"%PDF-") {
        let header_line = String::from_utf8_lossy(&buf[..n.min(32)]).into_owned();
        let first = header_line.lines().next().unwrap_or("%PDF").to_string();
        Some(format!("Header: {first} — Open in default app to read full PDF."))
    } else {
        None
    };

    InspectorContent::Hex {
        dump: format_hex_dump(&buf[..n.min(256)]),
        note,
    }
}

fn format_hex_dump(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (row, chunk) in bytes.chunks(16).enumerate() {
        out.push_str(&format!("{:04X}  ", row * 16));
        for i in 0..16 {
            if let Some(b) = chunk.get(i) {
                out.push_str(&format!("{b:02X} "));
            } else {
                out.push_str("   ");
            }
            if i == 7 {
                out.push(' ');
            }
        }
        out.push(' ');
        for &b in chunk {
            if (0x20..=0x7E).contains(&b) {
                out.push(b as char);
            } else {
                out.push('.');
            }
        }
        out.push('\n');
    }
    out
}
