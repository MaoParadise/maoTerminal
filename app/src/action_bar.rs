//! maoTerminal's action bar: a row of buttons above the terminal input whose contents depend on
//! the session's current directory. Buttons are configured in a user-editable TOML file.

use std::path::Path;
use std::sync::LazyLock;

use serde::Deserialize;
use warp_core::ui::color::coloru_with_opacity;
use warp_core::ui::theme::color::internal_colors;
use warpui::elements::{
    Border, Clipped, Container, CornerRadius, CrossAxisAlignment, Element, Empty, Expanded, Flex,
    Hoverable, MouseStateHandle, ParentElement, Radius, Text,
};
use warpui::platform::Cursor;

use crate::appearance::Appearance;
use crate::terminal::view::TerminalAction;
use crate::user_config::action_bar_config_path;

const BUNDLED_CONFIG: &str = include_str!("../resources/maoterminal/acciones.toml");

const BUTTON_GAP: f32 = 6.;
const BUTTON_RADIUS: f32 = 5.;

static ACTION_BAR_CONFIG: LazyLock<ActionBarConfig> = LazyLock::new(load_config);

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionBarConfig {
    #[serde(default, rename = "grupos")]
    pub groups: Vec<ActionGroup>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionGroup {
    #[serde(rename = "nombre")]
    pub name: String,
    /// Directory that must contain the session's current directory for the group to show.
    /// Groups without one are always shown.
    #[serde(default, rename = "carpeta")]
    pub directory: Option<String>,
    /// Emoji shown instead of the terminal icon in the vertical tabs for sessions inside
    /// `directory`.
    #[serde(default, rename = "icono")]
    pub icon: Option<String>,
    #[serde(default, rename = "botones")]
    pub buttons: Vec<ActionButton>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionButton {
    #[serde(rename = "etiqueta")]
    pub label: String,
    #[serde(rename = "comando")]
    pub command: String,
    #[serde(default, rename = "modo")]
    pub mode: ActionMode,
    /// Highlights the button with the theme accent.
    #[serde(default, rename = "principal")]
    pub primary: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum ActionMode {
    /// Runs the command immediately in the active session.
    #[default]
    #[serde(rename = "ejecutar")]
    Run,
    /// Writes the command into the input without running it.
    #[serde(rename = "insertar")]
    Insert,
}

/// Indices into [`ActionBarConfig::groups`] of the groups that apply to a directory.
pub struct VisibleGroups {
    /// Groups whose directory contains the current directory.
    pub contextual: Vec<usize>,
    /// Groups without a directory.
    pub always: Vec<usize>,
}

impl ActionBarConfig {
    pub fn visible_groups(&self, current_dir: Option<&str>) -> VisibleGroups {
        let mut contextual = Vec::new();
        let mut always = Vec::new();
        for (index, group) in self.groups.iter().enumerate() {
            if group.buttons.is_empty() {
                continue;
            }
            match &group.directory {
                None => always.push(index),
                Some(directory) => {
                    if current_dir.is_some_and(|dir| is_within(dir, directory)) {
                        contextual.push(index);
                    }
                }
            }
        }
        VisibleGroups { contextual, always }
    }
}

/// One mouse state per configured button, indexed like the config's groups and buttons.
pub struct ActionBarMouseStates(Vec<Vec<MouseStateHandle>>);

impl Default for ActionBarMouseStates {
    fn default() -> Self {
        Self(
            action_bar_config()
                .groups
                .iter()
                .map(|group| group.buttons.iter().map(|_| MouseStateHandle::default()).collect())
                .collect(),
        )
    }
}

/// Renders the bar for a session in `current_dir`, or `None` when no button applies.
pub fn render_action_bar(
    current_dir: Option<&str>,
    mouse_states: &ActionBarMouseStates,
    appearance: &Appearance,
) -> Option<Box<dyn Element>> {
    let config = action_bar_config();
    let visible = config.visible_groups(current_dir);
    if visible.contextual.is_empty() && visible.always.is_empty() {
        return None;
    }

    let theme = appearance.theme();
    let mut row = Flex::row().with_cross_axis_alignment(CrossAxisAlignment::Center);
    for &group_index in &visible.contextual {
        let group = &config.groups[group_index];
        row.add_child(
            Container::new(
                Text::new_inline(
                    group.name.to_uppercase(),
                    appearance.ui_font_family(),
                    appearance.ui_font_size() - 2.,
                )
                .with_color(theme.sub_text_color(theme.background()).into_solid())
                .finish(),
            )
            .with_margin_right(BUTTON_GAP)
            .finish(),
        );
        row.add_children(render_group_buttons(group_index, mouse_states, appearance));
    }
    row.add_child(Expanded::new(1., Empty::new().finish()).finish());
    for &group_index in &visible.always {
        row.add_children(render_group_buttons(group_index, mouse_states, appearance));
    }

    Some(
        Container::new(Clipped::new(row.finish()).finish())
            .with_horizontal_padding(12.)
            .with_vertical_padding(6.)
            .with_border(Border::top(1.).with_border_fill(theme.outline()))
            .finish(),
    )
}

fn render_group_buttons(
    group_index: usize,
    mouse_states: &ActionBarMouseStates,
    appearance: &Appearance,
) -> Vec<Box<dyn Element>> {
    action_bar_config().groups[group_index]
        .buttons
        .iter()
        .enumerate()
        .filter_map(|(button_index, button)| {
            let mouse_state = mouse_states.0.get(group_index)?.get(button_index)?.clone();
            Some(render_button(button, mouse_state, appearance))
        })
        .collect()
}

fn render_button(
    button: &ActionButton,
    mouse_state: MouseStateHandle,
    appearance: &Appearance,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let accent = theme.accent().into_solid();
    let text = Text::new_inline(
        button.label.clone(),
        appearance.ui_font_family(),
        appearance.ui_font_size() - 1.,
    )
    .with_color(theme.foreground().into_solid())
    .finish();
    let primary = button.primary;
    let normal_background = internal_colors::fg_overlay_1(theme);
    let hover_background = internal_colors::fg_overlay_3(theme);
    let outline = theme.outline();
    let action = TerminalAction::ActionBarCommand {
        command: button.command.clone(),
        mode: button.mode,
    };

    let button = Hoverable::new(mouse_state, move |state| {
        let container = Container::new(text)
            .with_horizontal_padding(10.)
            .with_vertical_padding(3.)
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(BUTTON_RADIUS)));
        let container = match (primary, state.is_hovered()) {
            (true, hovered) => container
                .with_background_color(coloru_with_opacity(accent, if hovered { 35 } else { 18 }))
                .with_border(Border::all(1.).with_border_color(coloru_with_opacity(accent, 60))),
            (false, true) => container
                .with_background(hover_background)
                .with_border(Border::all(1.).with_border_fill(outline)),
            (false, false) => container
                .with_background(normal_background)
                .with_border(Border::all(1.).with_border_fill(outline)),
        };
        container.finish()
    })
    .with_cursor(Cursor::PointingHand)
    .on_click(move |ctx, _, _| ctx.dispatch_typed_action(action.clone()))
    .finish();

    Container::new(button).with_margin_right(BUTTON_GAP).finish()
}

pub fn action_bar_config() -> &'static ActionBarConfig {
    &ACTION_BAR_CONFIG
}

/// The icon of the first group with an icon whose directory contains `current_dir`.
pub fn icon_for_directory(current_dir: Option<&str>) -> Option<&'static str> {
    let current_dir = current_dir?;
    action_bar_config().groups.iter().find_map(|group| {
        let directory = group.directory.as_deref()?;
        let icon = group.icon.as_deref()?;
        is_within(current_dir, directory).then_some(icon)
    })
}

fn load_config() -> ActionBarConfig {
    let path = action_bar_config_path();
    match std::fs::read_to_string(&path) {
        Ok(contents) => toml::from_str(&contents).unwrap_or_else(|err| {
            log::warn!("Invalid action bar config at {path:?}, using the bundled one: {err}");
            bundled_config()
        }),
        Err(err) => {
            log::warn!("Could not read action bar config at {path:?}, using the bundled one: {err}");
            bundled_config()
        }
    }
}

fn bundled_config() -> ActionBarConfig {
    toml::from_str(BUNDLED_CONFIG).expect("bundled action bar config is valid")
}

/// Case-insensitive, separator-agnostic check that `path` is `directory` or lies inside it.
fn is_within(path: &str, directory: &str) -> bool {
    let normalize = |value: &str| {
        value
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_lowercase()
    };
    let path = normalize(path);
    let directory = normalize(directory);
    !directory.is_empty()
        && Path::new(&path).starts_with(Path::new(&directory))
}

#[cfg(test)]
#[path = "action_bar_tests.rs"]
mod tests;
