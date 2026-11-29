//! maoTerminal's per-tab icons: an emoji from a fixed list or a custom 32×32 image from the
//! user's icon library (`maoterminal_iconos` in the data dir). The choice is stored per tab in
//! the session database (`tabs.icon`).

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{ImageFormat, ImageReader};
use warpui::Element;
use warpui::assets::asset_cache::AssetSource;
use warpui::elements::{Align, CacheOption, ConstrainedBox, Image, Text};

use crate::appearance::Appearance;
use crate::user_config::tab_icons_dir;

/// Emojis offered in the tab context menu, in display order.
pub const TAB_ICON_EMOJIS: [&str; 28] = [
    "☕", "🎬", "⌂", "🐙", "🚀", "📁", "🧪", "🐛", "🗄️", "🌐", "📦", "🔧", "⚙️", "🐍", "🦀", "🐳",
    "☁️", "🔒", "📝", "🎨", "🔥", "⭐", "💾", "🟢", "🎮", "📊", "🤖", "🏠",
];

/// Required width and height, in pixels, of a custom icon.
pub const CUSTOM_ICON_SIZE: u32 = 32;

const EMOJI_PREFIX: &str = "emoji:";
const FILE_PREFIX: &str = "file:";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TabIcon {
    Emoji(String),
    /// File name (not a path) of a PNG inside the icon library.
    File(String),
}

impl TabIcon {
    /// Text form stored in the session database.
    pub fn to_persisted(&self) -> String {
        match self {
            TabIcon::Emoji(emoji) => format!("{EMOJI_PREFIX}{emoji}"),
            TabIcon::File(name) => format!("{FILE_PREFIX}{name}"),
        }
    }

    pub fn from_persisted(value: &str) -> Option<Self> {
        if let Some(emoji) = value.strip_prefix(EMOJI_PREFIX) {
            (!emoji.is_empty()).then(|| TabIcon::Emoji(emoji.to_owned()))
        } else if let Some(name) = value.strip_prefix(FILE_PREFIX) {
            is_valid_file_name(name).then(|| TabIcon::File(name.to_owned()))
        } else {
            None
        }
    }
}

/// A file name that stays inside the library directory.
pub(crate) fn is_valid_file_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "." && name != ".."
}

/// PNG files in the library, sorted by name. Creates the directory if it does not exist.
pub fn list_custom_icons(dir: &Path) -> Vec<String> {
    if let Err(err) = std::fs::create_dir_all(dir) {
        log::warn!("Could not create the tab icon directory {dir:?}: {err}");
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.to_lowercase().ends_with(".png"))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ImportIconError {
    #[error("{name} no es PNG ni ICO. El ícono debe ser un PNG o ICO de 32×32 px.")]
    UnsupportedFormat { name: String },
    #[error("{name} mide {width}×{height}. El ícono debe ser de 32×32 px (PNG o ICO).")]
    WrongSize {
        name: String,
        width: u32,
        height: u32,
    },
    #[error("{name} no tiene una capa de 32×32 (tiene {sizes}). El ícono debe ser de 32×32 px.")]
    NoMatchingIcoLayer { name: String, sizes: String },
    #[error("No se pudo leer {name}: {reason}")]
    Unreadable { name: String, reason: String },
}

/// Validates `source` (a 32×32 PNG, or an ICO with a 32×32 layer) and saves it as a PNG in the
/// library `dir`. Returns the stored file name. Importing the same image twice reuses the file.
pub fn import_custom_icon(source: &Path, dir: &Path) -> Result<String, ImportIconError> {
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let unreadable = |reason: String| ImportIconError::Unreadable {
        name: name.clone(),
        reason,
    };
    let bytes = std::fs::read(source).map_err(|err| unreadable(err.to_string()))?;
    let png = png_bytes_for_icon(&name, &bytes)?;
    store_in_library(dir, source, "png", &png).map_err(|err| unreadable(err.to_string()))
}

/// Writes `bytes` into the library `dir` as `<sanitized source stem>.<extension>`, adding `-2`,
/// `-3`… when a different file already has that name. Returns the stored file name; if an
/// identical file is already there, reuses it. Shared with the pane background library.
pub(crate) fn store_in_library(
    dir: &Path,
    source: &Path,
    extension: &str,
    bytes: &[u8],
) -> std::io::Result<String> {
    std::fs::create_dir_all(dir)?;
    let stem = sanitize_stem(
        &source
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    for attempt in 1.. {
        let file_name = if attempt == 1 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem}-{attempt}.{extension}")
        };
        let target = dir.join(&file_name);
        match std::fs::read(&target) {
            Ok(existing) if existing == bytes => return Ok(file_name),
            Ok(_) => continue,
            Err(_) => {
                std::fs::write(&target, bytes)?;
                return Ok(file_name);
            }
        }
    }
    unreachable!("the attempt loop always returns")
}

/// Returns the PNG bytes to store for an icon file, or why it is rejected.
fn png_bytes_for_icon(name: &str, bytes: &[u8]) -> Result<Vec<u8>, ImportIconError> {
    let unreadable = |reason: String| ImportIconError::Unreadable {
        name: name.to_owned(),
        reason,
    };
    match image::guess_format(bytes) {
        Ok(ImageFormat::Png) => {
            let (width, height) = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png)
                .into_dimensions()
                .map_err(|err| unreadable(err.to_string()))?;
            if (width, height) != (CUSTOM_ICON_SIZE, CUSTOM_ICON_SIZE) {
                return Err(ImportIconError::WrongSize {
                    name: name.to_owned(),
                    width,
                    height,
                });
            }
            Ok(bytes.to_vec())
        }
        Ok(ImageFormat::Ico) => {
            let entries = ico_entries(bytes).ok_or_else(|| unreadable("ICO no válido".into()))?;
            let Some(entry) = entries
                .iter()
                .find(|e| e.width == CUSTOM_ICON_SIZE && e.height == CUSTOM_ICON_SIZE)
            else {
                let sizes = entries
                    .iter()
                    .map(|e| format!("{}×{}", e.width, e.height))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(ImportIconError::NoMatchingIcoLayer {
                    name: name.to_owned(),
                    sizes,
                });
            };
            let single =
                single_entry_ico(bytes, entry).ok_or_else(|| unreadable("ICO no válido".into()))?;
            let decoded = image::load_from_memory_with_format(&single, ImageFormat::Ico)
                .map_err(|err| unreadable(err.to_string()))?;
            let mut png = Vec::new();
            decoded
                .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
                .map_err(|err| unreadable(err.to_string()))?;
            Ok(png)
        }
        _ => Err(ImportIconError::UnsupportedFormat {
            name: name.to_owned(),
        }),
    }
}

/// One image in an ICO file's directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IcoEntry {
    width: u32,
    height: u32,
    /// The 16-byte directory entry, kept to rebuild a single-image ICO.
    raw: [u8; 16],
    data_offset: usize,
    data_len: usize,
}

/// Parses the ICO directory (header + 16-byte entries). A width or height byte of 0 means 256.
fn ico_entries(bytes: &[u8]) -> Option<Vec<IcoEntry>> {
    let header = bytes.get(..6)?;
    if header[0..4] != [0, 0, 1, 0] {
        return None;
    }
    let count = u16::from_le_bytes([header[4], header[5]]) as usize;
    (0..count)
        .map(|index| {
            let start = 6 + index * 16;
            let raw: [u8; 16] = bytes.get(start..start + 16)?.try_into().ok()?;
            let dimension = |b: u8| if b == 0 { 256 } else { b as u32 };
            let data_len = u32::from_le_bytes(raw[8..12].try_into().ok()?) as usize;
            let data_offset = u32::from_le_bytes(raw[12..16].try_into().ok()?) as usize;
            bytes.get(data_offset..data_offset.checked_add(data_len)?)?;
            Some(IcoEntry {
                width: dimension(raw[0]),
                height: dimension(raw[1]),
                raw,
                data_offset,
                data_len,
            })
        })
        .collect()
}

/// Builds an ICO that contains only `entry`, so the decoder cannot pick another layer.
fn single_entry_ico(bytes: &[u8], entry: &IcoEntry) -> Option<Vec<u8>> {
    let data = bytes.get(entry.data_offset..entry.data_offset + entry.data_len)?;
    let mut out = Vec::with_capacity(22 + data.len());
    out.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    out.extend_from_slice(&entry.raw[..12]);
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(data);
    Some(out)
}

/// Keeps letters, digits, `-` and `_`; other characters become `-`.
fn sanitize_stem(stem: &str) -> String {
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        "icono".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Full path of a library icon.
pub fn custom_icon_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(name)
}

/// Element for a tab icon, or `None` when a custom icon's file no longer exists (callers then
/// fall back to the per-directory icon).
pub fn render_tab_icon(
    icon: &TabIcon,
    emoji_font_size: f32,
    image_size: f32,
    appearance: &Appearance,
) -> Option<Box<dyn Element>> {
    let element = match icon {
        TabIcon::Emoji(emoji) => {
            let theme = appearance.theme();
            Text::new_inline(emoji.clone(), appearance.ui_font_family(), emoji_font_size)
                .with_color(theme.main_text_color(theme.background()).into_solid())
                .finish()
        }
        TabIcon::File(name) => {
            let path = custom_icon_path(&tab_icons_dir(), name);
            if !path.is_file() {
                return None;
            }
            let image = Image::new(
                AssetSource::LocalFile {
                    path: path.to_string_lossy().into_owned(),
                    content_version: None,
                },
                CacheOption::BySize,
            )
            .finish();
            ConstrainedBox::new(image)
                .with_width(image_size)
                .with_height(image_size)
                .finish()
        }
    };
    Some(Align::new(element).finish())
}

#[cfg(test)]
#[path = "tab_icons_tests.rs"]
mod tests;
