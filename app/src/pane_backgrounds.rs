//! maoTerminal's terminal pane backgrounds: an image (PNG, JPG, GIF or WebP) from the user's
//! background library (`maoterminal_fondos` in the data dir), drawn behind the terminal content
//! and darkened by a fixed dim level. Each pane can have its own background (stored in the
//! session database, `terminal_panes.background`); panes without one use the default background
//! (stored in `settings.toml`).

use image::ImageFormat;
use instant::Instant;
use pathfinder_color::ColorU;
use pathfinder_geometry::vector::vec2f;
use settings::Setting as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use warp_core::ui::color::coloru_with_opacity;
use warp_errors::report_if_error;
use warpui::Element;
use warpui::assets::asset_cache::{AssetCache, AssetSource, AssetState};
use warpui::elements::{
    Align, Border, CacheOption, ChildAnchor, Clipped, ConstrainedBox, Container, CornerRadius,
    CrossAxisAlignment, Empty, Flex, Hoverable, Image, MainAxisSize, MouseStateHandle,
    OffsetPositioning, ParentAnchor, ParentElement, ParentOffsetBounds, Radius, Stack, Text,
};
use warpui::image_cache::ImageType;
use warpui::platform::Cursor;
use warpui::{AppContext, SingletonEntity};

use crate::menu::{MenuAction, MenuItem, MenuItemFields};
use crate::tab_icons::{is_valid_file_name, store_in_library};
use crate::terminal::view::TerminalAction;
use crate::user_config::pane_backgrounds_dir;
use crate::window_settings::WindowSettings;

/// Dim levels offered in the menu, in percent.
pub const DIM_LEVELS: [u8; 6] = [10, 20, 40, 60, 80, 90];
/// Dim level of a newly chosen background.
pub const DEFAULT_DIM: u8 = 60;
/// Largest background file accepted.
pub const MAX_BACKGROUND_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneBackground {
    /// File name (not a path) inside the background library.
    pub file: String,
    /// How much the image is darkened, in percent.
    pub dim: u8,
    /// How the image fills the pane.
    pub fit: BackgroundFit,
}

/// How a background image fills the pane. The image never goes past the pane's edges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackgroundFit {
    /// Scales the image (keeping its proportions) until it fills the pane; crops the rest.
    #[default]
    Cover,
    /// Scales the image to exactly the pane's size; may distort it.
    Stretch,
    /// Repeats the image at its own size; meant for small images.
    Tile,
}

impl BackgroundFit {
    pub const ALL: [BackgroundFit; 3] = [Self::Cover, Self::Stretch, Self::Tile];

    fn as_str(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Stretch => "stretch",
            Self::Tile => "tile",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|fit| fit.as_str() == value)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Cover => "Cover",
            Self::Stretch => "Stretch",
            Self::Tile => "Tile",
        }
    }
}

impl PaneBackground {
    pub fn new(file: String) -> Self {
        Self::with_file(None, file)
    }

    /// A background for `file` that keeps the dim and fit of `base` (or the defaults).
    pub fn with_file(base: Option<&PaneBackground>, file: String) -> Self {
        Self {
            file,
            dim: base.map_or(DEFAULT_DIM, |bg| bg.dim),
            fit: base.map_or(BackgroundFit::default(), |bg| bg.fit),
        }
    }

    /// Text form stored in the session database and in `settings.toml`: `<dim>|<fit>|<file>`.
    /// The older `<dim>|<file>` form is still read (as `cover`).
    pub fn to_persisted(&self) -> String {
        format!("{}|{}|{}", self.dim, self.fit.as_str(), self.file)
    }

    pub fn from_persisted(value: &str) -> Option<Self> {
        let (dim, rest) = value.split_once('|')?;
        let dim: u8 = dim.trim().parse().ok()?;
        let (fit, file) = match rest.split_once('|') {
            Some((fit, file)) => (BackgroundFit::parse(fit)?, file),
            None => (BackgroundFit::Cover, rest),
        };
        (dim <= 95 && is_valid_file_name(file)).then(|| Self {
            file: file.to_owned(),
            dim,
            fit,
        })
    }
}

/// The background a terminal shows: its own, otherwise the default one.
pub fn effective_background<'a>(
    own: Option<&'a PaneBackground>,
    default: Option<&'a PaneBackground>,
) -> Option<&'a PaneBackground> {
    own.or(default)
}

/// The default background from `settings.toml`, if any.
pub fn default_pane_background(app: &AppContext) -> Option<PaneBackground> {
    PaneBackground::from_persisted(WindowSettings::as_ref(app).default_pane_background.value())
}

/// Saves (or clears, with `None`) the default background in `settings.toml`.
pub fn set_default_pane_background(background: Option<PaneBackground>, app: &mut AppContext) {
    let value = background
        .as_ref()
        .map(PaneBackground::to_persisted)
        .unwrap_or_default();
    WindowSettings::handle(app).update(app, |settings, ctx| {
        report_if_error!(settings.default_pane_background.set_value(value, ctx));
    });
}

/// Things the pane background menu can do. Wrapped in [`TerminalAction::PaneBackground`].
#[derive(Clone, Debug)]
pub enum PaneBackgroundAction {
    /// Sets this pane's background to a library file, or clears it with `None`.
    Set(Option<String>),
    /// Sets the dim of this pane's own background or, if it has none, of the default one.
    SetDim(u8),
    /// Sets the fit of this pane's own background or, if it has none, of the default one.
    SetFit(BackgroundFit),
    /// Opens the file picker to add a background to the library.
    Add,
    /// Adds the file chosen in the picker and applies it to the pane.
    Import(PathBuf),
    /// Makes this pane's background (and dim) the default one.
    UseAsDefault,
    RemoveDefault,
    OpenFolder,
}

/// Library files with a supported extension, sorted by name. Creates the directory if needed.
pub fn list_backgrounds(dir: &Path) -> Vec<String> {
    if let Err(err) = std::fs::create_dir_all(dir) {
        log::warn!("Could not create the pane background directory {dir:?}: {err}");
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            Path::new(name)
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    matches!(
                        ext.to_lowercase().as_str(),
                        "png" | "jpg" | "jpeg" | "gif" | "webp"
                    )
                })
        })
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ImportBackgroundError {
    #[error("{name} no es PNG, JPG, GIF ni WebP.")]
    UnsupportedFormat { name: String },
    #[error("{name} pesa {size_mb:.1} MB. El fondo debe pesar 10 MB o menos.")]
    TooLarge { name: String, size_mb: f64 },
    #[error("No se pudo leer {name}: {reason}")]
    Unreadable { name: String, reason: String },
}

/// Validates `source` (PNG, JPG, GIF or WebP of at most 10 MB, checked by content, not by
/// extension) and copies it unchanged into the library `dir`. Returns the stored file name.
pub fn import_background(source: &Path, dir: &Path) -> Result<String, ImportBackgroundError> {
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let unreadable = |reason: String| ImportBackgroundError::Unreadable {
        name: name.clone(),
        reason,
    };
    let size = std::fs::metadata(source)
        .map_err(|err| unreadable(err.to_string()))?
        .len();
    if size > MAX_BACKGROUND_BYTES {
        return Err(ImportBackgroundError::TooLarge {
            name: name.clone(),
            size_mb: size as f64 / (1024. * 1024.),
        });
    }
    let bytes = std::fs::read(source).map_err(|err| unreadable(err.to_string()))?;
    let extension = match image::guess_format(&bytes) {
        Ok(ImageFormat::Png) => "png",
        Ok(ImageFormat::Jpeg) => "jpg",
        Ok(ImageFormat::Gif) => "gif",
        Ok(ImageFormat::WebP) => "webp",
        _ => return Err(ImportBackgroundError::UnsupportedFormat { name }),
    };
    store_in_library(dir, source, extension, &bytes).map_err(|err| unreadable(err.to_string()))
}

fn image_source(file: &str) -> Option<AssetSource> {
    let path = pane_backgrounds_dir().join(file);
    path.is_file().then(|| AssetSource::LocalFile {
        path: path.to_string_lossy().into_owned(),
        content_version: None,
    })
}

/// Puts `content` over the pane's background image, or returns it unchanged when there is no
/// background (or its file no longer exists). The theme background is already drawn under the
/// panes, so drawing the image with `1 - dim` opacity darkens it towards the theme color.
pub fn with_pane_background(
    content: Box<dyn Element>,
    background: Option<&PaneBackground>,
    animation_started_at: Instant,
    app: &AppContext,
) -> Box<dyn Element> {
    let Some((background, source)) =
        background.and_then(|bg| image_source(&bg.file).map(|source| (bg, source)))
    else {
        return content;
    };
    let opacity = 1. - f32::from(background.dim.min(95)) / 100.;
    let image = match background.fit {
        BackgroundFit::Cover => Image::new(source, CacheOption::Original)
            .cover()
            .with_opacity(opacity)
            .enable_animation_with_start_time(animation_started_at)
            .finish(),
        BackgroundFit::Stretch => Image::new(source, CacheOption::Original)
            .stretch()
            .with_opacity(opacity)
            .enable_animation_with_start_time(animation_started_at)
            .finish(),
        BackgroundFit::Tile => tiled_image(source, opacity, animation_started_at, app),
    };
    // `cover` and the tiles go past the pane's edges; clip them to the pane.
    Stack::new()
        .with_child(Clipped::new(image).finish())
        .with_child(content)
        .finish()
}

/// Area covered by the tiles: enough for a 4K pane. Whatever is outside the pane is clipped.
const TILE_AREA_WIDTH: f32 = 3840.;
const TILE_AREA_HEIGHT: f32 = 2160.;
/// Tiny images are drawn larger so the tile count stays below this.
const MAX_TILES: f32 = 1024.;

/// Size of each tile for an image of `width`×`height` px: the image's own size, scaled up if
/// that would need more than [`MAX_TILES`] tiles.
fn tile_size(width: f32, height: f32) -> (f32, f32) {
    let count = (TILE_AREA_WIDTH / width).ceil() * (TILE_AREA_HEIGHT / height).ceil();
    let scale = if count > MAX_TILES {
        (count / MAX_TILES).sqrt()
    } else {
        1.
    };
    (width * scale, height * scale)
}

/// The image repeated from the pane's top-left corner. Until the image has loaded (and its size
/// is known) it is drawn like `Cover`.
fn tiled_image(
    source: AssetSource,
    opacity: f32,
    animation_started_at: Instant,
    app: &AppContext,
) -> Box<dyn Element> {
    let image = |source: AssetSource| {
        Image::new(source, CacheOption::Original)
            .with_opacity(opacity)
            .enable_animation_with_start_time(animation_started_at)
    };
    let size = match AssetCache::as_ref(app).load_asset::<ImageType>(source.clone()) {
        AssetState::Loaded { data } => data.image_size(),
        _ => None,
    };
    let Some(size) = size.filter(|size| size.x() > 0 && size.y() > 0) else {
        return image(source).cover().finish();
    };
    let (width, height) = tile_size(size.x() as f32, size.y() as f32);
    let columns = (TILE_AREA_WIDTH / width).ceil() as usize;
    let rows = (TILE_AREA_HEIGHT / height).ceil() as usize;
    // `Empty` takes the pane's size; the tiles are positioned over it.
    let mut stack = Stack::new().with_child(Empty::new().finish());
    for row in 0..rows {
        for column in 0..columns {
            stack.add_positioned_child(
                ConstrainedBox::new(image(source.clone()).stretch().finish())
                    .with_width(width)
                    .with_height(height)
                    .finish(),
                OffsetPositioning::offset_from_parent(
                    vec2f(column as f32 * width, row as f32 * height),
                    ParentOffsetBounds::Unbounded,
                    ParentAnchor::TopLeft,
                    ChildAnchor::TopLeft,
                ),
            );
        }
    }
    stack.finish()
}

const THUMBNAIL_COLUMNS: usize = 4;
const THUMBNAIL_WIDTH: f32 = 60.;
const THUMBNAIL_HEIGHT: f32 = 36.;

/// The "Pane background" section of the terminal's right-click menu.
pub fn menu_items(
    own: Option<&PaneBackground>,
    default: Option<&PaneBackground>,
) -> Vec<MenuItem<TerminalAction>> {
    let action = |a: PaneBackgroundAction| TerminalAction::PaneBackground(a);
    let files = list_backgrounds(&pane_backgrounds_dir());
    let mut items = Vec::new();
    if !files.is_empty() {
        items.push(thumbnail_grid(
            files,
            own.map(|bg| bg.file.clone()),
            default.map(|bg| bg.file.clone()),
        ));
    }
    if let Some(shown) = effective_background(own, default) {
        items.push(pill_row(
            "Dim",
            DIM_LEVELS
                .iter()
                .map(|&level| {
                    (
                        format!("{level} %"),
                        PaneBackgroundAction::SetDim(level),
                        level == shown.dim,
                    )
                })
                .collect(),
        ));
        items.push(pill_row(
            "Fit",
            BackgroundFit::ALL
                .iter()
                .map(|&fit| {
                    (
                        fit.label().to_owned(),
                        PaneBackgroundAction::SetFit(fit),
                        fit == shown.fit,
                    )
                })
                .collect(),
        ));
    }
    items.push(
        MenuItemFields::new("Add background… (PNG, JPG, GIF, WebP)")
            .with_on_select_action(action(PaneBackgroundAction::Add))
            .into_item(),
    );
    if own.is_some() && own != default {
        items.push(
            MenuItemFields::new("Use as default background")
                .with_on_select_action(action(PaneBackgroundAction::UseAsDefault))
                .into_item(),
        );
    }
    if own.is_some() {
        items.push(
            MenuItemFields::new("Reset pane background")
                .with_on_select_action(action(PaneBackgroundAction::Set(None)))
                .into_item(),
        );
    }
    if default.is_some() {
        items.push(
            MenuItemFields::new("Remove default background")
                .with_on_select_action(action(PaneBackgroundAction::RemoveDefault))
                .into_item(),
        );
    }
    items.push(
        MenuItemFields::new("Open backgrounds folder")
            .with_on_select_action(action(PaneBackgroundAction::OpenFolder))
            .into_item(),
    );
    items
}

/// Grid of library thumbnails. Clicking the pane's own background clears it; clicking another
/// one applies it. The default background is marked with a star.
fn thumbnail_grid(
    files: Vec<String>,
    own: Option<String>,
    default: Option<String>,
) -> MenuItem<TerminalAction> {
    let mouse_states: Vec<MouseStateHandle> =
        files.iter().map(|_| MouseStateHandle::default()).collect();
    MenuItem::Item(
        MenuItemFields::new_with_custom_label(
            Arc::new(move |_is_selected, _is_hovered, appearance, _app| {
                let theme = appearance.theme();
                let accent: ColorU = theme.accent().into();
                let outline: ColorU = theme.outline().into_solid();
                let mut grid = Flex::column().with_main_axis_size(MainAxisSize::Min);
                for (row_files, row_states) in files
                    .chunks(THUMBNAIL_COLUMNS)
                    .zip(mouse_states.chunks(THUMBNAIL_COLUMNS))
                {
                    let mut row = Flex::row().with_main_axis_size(MainAxisSize::Min);
                    for (file, mouse_state) in row_files.iter().zip(row_states) {
                        let Some(source) = image_source(file) else {
                            continue;
                        };
                        let is_own = own.as_deref() == Some(file.as_str());
                        let is_default = default.as_deref() == Some(file.as_str());
                        let next = (!is_own).then(|| file.clone());
                        let thumbnail = Image::new(source, CacheOption::BySize)
                            .cover()
                            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
                            .finish();
                        let mut cell = Stack::new().with_child(
                            ConstrainedBox::new(Clipped::new(thumbnail).finish())
                                .with_width(THUMBNAIL_WIDTH)
                                .with_height(THUMBNAIL_HEIGHT)
                                .finish(),
                        );
                        if is_default {
                            cell.add_child(
                                Align::new(
                                    Text::new_inline("★", appearance.ui_font_family(), 11.)
                                        .with_color(ColorU::new(217, 184, 108, 255))
                                        .finish(),
                                )
                                .top_right()
                                .finish(),
                            );
                        }
                        let cell = cell.finish();
                        let hoverable = Hoverable::new(mouse_state.clone(), move |state| {
                            let border = if is_own {
                                accent
                            } else if state.is_hovered() {
                                coloru_with_opacity(accent, 60)
                            } else {
                                outline
                            };
                            Container::new(cell)
                                .with_border(Border::all(2.).with_border_color(border))
                                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
                                .with_uniform_margin(2.)
                                .finish()
                        })
                        .with_cursor(Cursor::PointingHand)
                        .on_click(move |ctx, _, _| {
                            ctx.dispatch_typed_action(TerminalAction::PaneBackground(
                                PaneBackgroundAction::Set(next.clone()),
                            ));
                            ctx.dispatch_typed_action(MenuAction::Close(true));
                        });
                        row.add_child(hoverable.finish());
                    }
                    grid.add_child(row.finish());
                }
                Container::new(grid.finish())
                    .with_horizontal_padding(6.)
                    .finish()
            }),
            None,
        )
        .no_highlight_on_hover()
        .with_no_interaction_on_hover(),
    )
}

/// A label followed by one pill per option; the selected option is highlighted.
fn pill_row(
    label: &'static str,
    options: Vec<(String, PaneBackgroundAction, bool)>,
) -> MenuItem<TerminalAction> {
    let mouse_states: Vec<MouseStateHandle> = options
        .iter()
        .map(|_| MouseStateHandle::default())
        .collect();
    MenuItem::Item(
        MenuItemFields::new_with_custom_label(
            Arc::new(move |_is_selected, _is_hovered, appearance, _app| {
                let theme = appearance.theme();
                let accent: ColorU = theme.accent().into();
                let text = theme.main_text_color(theme.background()).into_solid();
                let outline: ColorU = theme.outline().into_solid();
                let font = appearance.ui_font_family();
                let mut row = Flex::row()
                    .with_main_axis_size(MainAxisSize::Min)
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_child(
                        ConstrainedBox::new(
                            Text::new_inline(label, font, 12.)
                                .with_color(coloru_with_opacity(text, 70))
                                .finish(),
                        )
                        .with_width(30.)
                        .finish(),
                    );
                for ((option_label, action, selected), mouse_state) in
                    options.iter().cloned().zip(mouse_states.iter())
                {
                    let pill = Hoverable::new(mouse_state.clone(), move |state| {
                        let mut container = Container::new(
                            Text::new_inline(option_label, font, 12.)
                                .with_color(text)
                                .finish(),
                        )
                        .with_horizontal_padding(8.)
                        .with_vertical_padding(2.)
                        .with_margin_right(4.)
                        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(10.)));
                        container = if selected {
                            container
                                .with_background_color(coloru_with_opacity(accent, 35))
                                .with_border(Border::all(1.).with_border_color(accent))
                        } else if state.is_hovered() {
                            container.with_border(Border::all(1.).with_border_color(text))
                        } else {
                            container.with_border(Border::all(1.).with_border_color(outline))
                        };
                        container.finish()
                    })
                    .with_cursor(Cursor::PointingHand)
                    .on_click(move |ctx, _, _| {
                        ctx.dispatch_typed_action(TerminalAction::PaneBackground(action.clone()));
                        ctx.dispatch_typed_action(MenuAction::Close(true));
                    });
                    row.add_child(pill.finish());
                }
                Container::new(row.finish())
                    .with_horizontal_padding(10.)
                    .with_vertical_padding(2.)
                    .finish()
            }),
            None,
        )
        .no_highlight_on_hover()
        .with_no_interaction_on_hover(),
    )
}

#[cfg(test)]
#[path = "pane_backgrounds_tests.rs"]
mod tests;
