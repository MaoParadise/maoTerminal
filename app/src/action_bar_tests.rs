use super::*;

#[test]
fn bundled_config_parses() {
    let config = bundled_config();
    assert!(config.groups.iter().any(|group| group.directory.is_none()));
    assert!(config.groups.iter().all(|group| !group.buttons.is_empty()));
}

#[test]
fn matches_directory_and_subdirectories_only() {
    assert!(is_within(r"F:\RENDERORIGINALES", r"F:\RENDERORIGINALES"));
    assert!(is_within(r"f:\renderoriginales\Nueva carpeta\165A", r"F:\RENDERORIGINALES\"));
    assert!(is_within("F:/RENDERORIGINALES/x", r"F:\RENDERORIGINALES"));
    assert!(!is_within(r"F:\RENDERORIGINALES_old", r"F:\RENDERORIGINALES"));
    assert!(!is_within(r"F:\TERMINAL", r"F:\RENDERORIGINALES"));
    assert!(!is_within(r"F:\TERMINAL", ""));
}

#[test]
fn visible_groups_split_contextual_and_always() {
    let config = bundled_config();

    let names = |indices: &[usize]| {
        indices
            .iter()
            .map(|&index| config.groups[index].name.clone())
            .collect::<Vec<_>>()
    };

    let in_renders = config.visible_groups(Some(r"F:\RENDERORIGINALES\Nueva carpeta"));
    assert_eq!(names(&in_renders.contextual), ["DAZ"]);
    assert_eq!(names(&in_renders.always), ["Siempre"]);

    let unknown = config.visible_groups(None);
    assert!(unknown.contextual.is_empty());
    assert_eq!(unknown.always.len(), 1);
}

#[test]
fn bundled_groups_have_directory_icons() {
    let config = bundled_config();
    let icon_of = |name: &str| {
        config
            .groups
            .iter()
            .find(|group| group.name == name)
            .and_then(|group| group.icon.as_deref())
    };
    assert_eq!(icon_of("Java"), Some("☕"));
    assert_eq!(icon_of("DAZ"), Some("🎬"));
    assert_eq!(icon_of("Siempre"), None);
}

#[test]
fn insert_mode_parses() {
    let config: ActionBarConfig = toml::from_str(
        r#"
        [[grupos]]
        nombre = "X"
        [[grupos.botones]]
        etiqueta = "a"
        comando = "git pull"
        modo = "insertar"
        "#,
    )
    .unwrap();
    assert_eq!(config.groups[0].buttons[0].mode, ActionMode::Insert);
    assert!(!config.groups[0].buttons[0].primary);
}
