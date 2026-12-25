use std::path::{Path, PathBuf};

fn set(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn names_an_excludes_file(config: &Path) -> bool {
    config.metadata().is_ok_and(|config| !config.is_file())
        || std::fs::read(config).is_ok_and(|text| {
            text.windows(EXCLUDES_FILE.len())
                .any(|part| part.eq_ignore_ascii_case(EXCLUDES_FILE))
        })
}

const EXCLUDES_FILE: &[u8] = b"excludesfile";

pub fn may_have_global_excludes() -> bool {
    let home = std::env::home_dir();
    let config = set("XDG_CONFIG_HOME").or_else(|| home.as_ref().map(|home| home.join(".config")));
    let system = set("GIT_CONFIG_SYSTEM").unwrap_or_else(|| PathBuf::from("/etc/gitconfig"));
    let configs = [
        set("GIT_CONFIG_GLOBAL"),
        home.map(|home| home.join(".gitconfig")),
        config.as_ref().map(|config| config.join("git/config")),
        Some(system),
    ];
    configs
        .iter()
        .flatten()
        .any(|config| names_an_excludes_file(config))
        || config.is_some_and(|config| config.join("git/ignore").exists())
}
