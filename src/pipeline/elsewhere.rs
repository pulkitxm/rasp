use std::path::{Path, PathBuf};

const ABOVE: [&str; 16] = [
    ".gitignore",
    ".ignore",
    ".oxlintrc.jsonc",
    ".raspignore",
    ".standard.yml",
    ".swift-format-ignore",
    ".tokeignore",
    ".typos.toml",
    "_typos.toml",
    "mago.dist.toml",
    "mago.dist.yml",
    "mago.json",
    "mago.yml",
    "oxfmt.config.ts",
    "oxlint.config.ts",
    "typos.toml",
];

const AT_HOME: [&str; 13] = [
    ".config/.tokeirc",
    ".config/go/env",
    ".config/mago.yml",
    ".config/ruff/.ruff.toml",
    ".config/ruff/pyproject.toml",
    ".config/tokei.toml",
    ".hadolint/hadolint.yaml",
    ".hadolint/hadolint.yml",
    ".tokeirc",
    "hadolint/config.yaml",
    "hadolint/config.yml",
    "mago.yml",
    "tokei.toml",
];

fn folder(variable: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

pub(super) fn settings(top: &Path) -> Vec<(String, PathBuf)> {
    let above = top.ancestors().skip(1).flat_map(|folder| {
        ABOVE
            .iter()
            .map(|name| folder.join(name))
            .map(|path| (crate::engine::relative(top, &path), path))
    });
    let (home, shared) = (std::env::home_dir(), folder("XDG_CONFIG_HOME"));
    let at_home = AT_HOME.iter().filter_map(|name| {
        let moved = name.strip_prefix(".config/").zip(shared.as_ref());
        let path = moved
            .map(|(rest, shared)| shared.join(rest))
            .or_else(|| Some(home.as_ref()?.join(name)))?;
        Some((format!("~/{name}"), path))
    });
    let of_git = rasp_grep::ignore::gitignore::gitconfig_excludes_path();
    let of_git = of_git.map(|path| ("git excludes".to_owned(), path));
    let of_cargo = folder("CARGO_HOME").into_iter().flat_map(|folder| {
        ["config", "config.toml"].map(|name| (format!("cargo {name}"), folder.join(name)))
    });
    above
        .chain(at_home)
        .chain(of_git)
        .chain(of_cargo)
        .filter(|(_, path)| path.is_file())
        .collect()
}
