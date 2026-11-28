//! maoTerminal's ANSI-art logo, shown at the bottom of the vertical tabs panel.

use std::sync::LazyLock;

use pathfinder_color::ColorU;
use warp_core::ui::color::coloru_with_opacity;
use warp_core::ui::theme::color::internal_colors;
use warpui::elements::{
    Border, Clipped, Container, CornerRadius, Element, Flex, Highlight, HighlightedRange,
    ParentElement, Radius, Text,
};
use warpui::prelude::Align;

use crate::appearance::Appearance;

const LOGO_SOURCE: &str = include_str!("../../../resources/maoterminal/logo_ascii.ans");

/// Sized so the 70-column logo fits the default panel width.
const LOGO_FONT_SIZE: f32 = 4.6;
const LOGO_BOX_RADIUS: f32 = 6.;

static LOGO_LINES: LazyLock<Vec<LogoLine>> = LazyLock::new(|| parse_ansi_art(LOGO_SOURCE));

#[derive(Debug, PartialEq)]
struct LogoLine {
    text: String,
    highlights: Vec<HighlightedRange>,
}

/// Parses text whose only escape sequences are SGR truecolor foregrounds (`ESC[38;2;R;G;Bm`) and
/// resets (`ESC[0m`). Other SGR sequences are dropped without changing the color.
fn parse_ansi_art(source: &str) -> Vec<LogoLine> {
    let mut lines = source
        .lines()
        .map(|line| {
            let mut text = String::new();
            let mut runs: Vec<(ColorU, Vec<usize>)> = Vec::new();
            let mut color: Option<ColorU> = None;
            let mut char_index = 0;
            let mut chars = line.chars();
            while let Some(c) = chars.next() {
                if c == '\u{1b}' {
                    let params: String = chars
                        .by_ref()
                        .skip_while(|c| *c == '[')
                        .take_while(|c| *c != 'm')
                        .collect();
                    color = parse_sgr_color(&params, color);
                    continue;
                }
                text.push(c);
                if let Some(color) = color {
                    match runs.last_mut() {
                        Some((run_color, indices))
                            if *run_color == color && indices.last() == Some(&(char_index - 1)) =>
                        {
                            indices.push(char_index);
                        }
                        _ => runs.push((color, vec![char_index])),
                    }
                }
                char_index += 1;
            }
            let highlights = runs
                .into_iter()
                .map(|(color, highlight_indices)| HighlightedRange {
                    highlight: Highlight::new().with_foreground_color(color),
                    highlight_indices,
                })
                .collect();
            LogoLine { text, highlights }
        })
        .collect::<Vec<_>>();
    while lines.last().is_some_and(|line| line.text.trim().is_empty()) {
        lines.pop();
    }
    lines
}

fn parse_sgr_color(params: &str, current: Option<ColorU>) -> Option<ColorU> {
    let values = params
        .split(';')
        .map(|value| value.parse::<u8>().ok())
        .collect::<Option<Vec<_>>>();
    match values.as_deref() {
        Some([] | [0]) => None,
        Some([38, 2, r, g, b]) => Some(ColorU::new(*r, *g, *b, u8::MAX)),
        _ => current,
    }
}

pub(super) fn render_ascii_logo(appearance: &Appearance) -> Box<dyn Element> {
    let theme = appearance.theme();
    let font_family = appearance.monospace_font_family();
    let default_color = theme.foreground().into_solid();

    let lines = LOGO_LINES.iter().map(|line| {
        Text::new_inline(line.text.clone(), font_family, LOGO_FONT_SIZE)
            .with_line_height_ratio(1.)
            .with_color(default_color)
            .with_highlights(line.highlights.clone())
            .finish()
    });

    Container::new(Clipped::new(Align::new(Flex::column().with_children(lines).finish()).finish()).finish())
        .with_uniform_padding(8.)
        .with_uniform_margin(8.)
        .with_background(internal_colors::fg_overlay_1(theme))
        .with_border(
            Border::all(1.).with_border_color(coloru_with_opacity(theme.accent().into_solid(), 35)),
        )
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(LOGO_BOX_RADIUS)))
        .finish()
}

#[cfg(test)]
#[path = "ascii_logo_tests.rs"]
mod tests;
