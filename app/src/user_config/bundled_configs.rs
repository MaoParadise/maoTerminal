//! maoTerminal's own tab configs and workflows, shipped inside the binary and installed into the
//! user's config directories.

use std::path::Path;

use super::{base_dir, tab_configs_dir, workflows_dir};

struct BundledFile {
    file_name: &'static str,
    contents: &'static str,
}

const TAB_CONFIGS: &[BundledFile] = &[
    BundledFile {
        file_name: "maoterminal_java_spring.toml",
        contents: include_str!("../../resources/maoterminal/tab_configs/java_spring.toml"),
    },
    BundledFile {
        file_name: "maoterminal_daz_ffmpeg.toml",
        contents: include_str!("../../resources/maoterminal/tab_configs/daz_ffmpeg.toml"),
    },
    BundledFile {
        file_name: "maoterminal_general.toml",
        contents: include_str!("../../resources/maoterminal/tab_configs/general.toml"),
    },
];

const WORKFLOWS: &[BundledFile] = &[BundledFile {
    file_name: "maoterminal_daz_ffmpeg.yaml",
    contents: include_str!("../../resources/maoterminal/workflows/daz_ffmpeg.yaml"),
}];

const DATA_DIR_FILES: &[BundledFile] = &[BundledFile {
    file_name: "maoterminal_acciones.toml",
    contents: include_str!("../../resources/maoterminal/acciones.toml"),
}];

/// Writes every bundled file that is missing from the user's config directories. Existing files
/// are left untouched so user edits survive; a deleted file is recreated on the next launch.
pub(super) fn install_bundled_configs() {
    install_missing(&tab_configs_dir(), TAB_CONFIGS);
    install_missing(&workflows_dir(), WORKFLOWS);
    install_missing(&base_dir(), DATA_DIR_FILES);
}

fn install_missing(dir: &Path, files: &[BundledFile]) {
    for file in files {
        let path = dir.join(file.file_name);
        if path.exists() {
            continue;
        }
        match std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&path, file.contents)) {
            Ok(()) => log::info!("Installed bundled config at {path:?}"),
            Err(err) => log::warn!("Failed to install bundled config at {path:?}: {err:?}"),
        }
    }
}

#[cfg(test)]
#[path = "bundled_configs_tests.rs"]
mod tests;
