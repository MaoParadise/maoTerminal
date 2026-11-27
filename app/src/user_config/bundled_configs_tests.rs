use serde::Deserialize;

use super::*;
use crate::tab_configs::TabConfig;
use crate::workflows::workflow::Workflow;

#[test]
fn bundled_tab_configs_parse() {
    for file in TAB_CONFIGS {
        let config: TabConfig = toml::from_str(file.contents)
            .unwrap_or_else(|err| panic!("{} failed to parse: {err}", file.file_name));
        assert!(!config.panes.is_empty(), "{} has no panes", file.file_name);
    }
}

#[test]
fn bundled_workflows_parse() {
    for file in WORKFLOWS {
        let workflows = serde_yaml::Deserializer::from_str(file.contents)
            .map(Workflow::deserialize)
            .collect::<Result<Vec<_>, _>>()
            .unwrap_or_else(|err| panic!("{} failed to parse: {err}", file.file_name));
        assert!(!workflows.is_empty(), "{} has no workflows", file.file_name);
    }
}

#[test]
fn install_missing_keeps_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let edited = dir.path().join(TAB_CONFIGS[0].file_name);
    std::fs::write(&edited, "edited").unwrap();

    install_missing(dir.path(), TAB_CONFIGS);

    assert_eq!(std::fs::read_to_string(&edited).unwrap(), "edited");
    for file in &TAB_CONFIGS[1..] {
        let installed = std::fs::read_to_string(dir.path().join(file.file_name)).unwrap();
        assert_eq!(installed, file.contents);
    }
}
