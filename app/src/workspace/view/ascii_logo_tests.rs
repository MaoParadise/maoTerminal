use super::*;

#[test]
fn parses_truecolor_runs_and_resets() {
    let lines = parse_ansi_art("  \u{1b}[38;2;1;2;3mab\u{1b}[38;2;4;5;6mc\u{1b}[0m d\n\n");

    assert_eq!(lines.len(), 1);
    let line = &lines[0];
    assert_eq!(line.text, "  abc d");
    assert_eq!(line.highlights.len(), 2);
    assert_eq!(line.highlights[0].highlight_indices, vec![2, 3]);
    assert_eq!(
        line.highlights[0].highlight,
        Highlight::new().with_foreground_color(ColorU::new(1, 2, 3, u8::MAX))
    );
    assert_eq!(line.highlights[1].highlight_indices, vec![4]);
}

#[test]
fn bundled_logo_parses() {
    assert_eq!(LOGO_LINES.len(), 38);
    assert!(LOGO_LINES.iter().all(|line| !line.text.contains('\u{1b}')));
    assert!(
        LOGO_LINES
            .iter()
            .all(|line| line.text.chars().count() <= 70)
    );
}
