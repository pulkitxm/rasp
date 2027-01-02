use std::path::PathBuf;

use anyhow::Result;
use rayon::prelude::*;

use super::discover::Resolver;
use super::{Kind, Mode};
use crate::tools::other_setups::MAGO_CONFIGS;

const NAMED: &[&str] = &[
    "analysis_options.yaml",
    "buf.gen.yaml",
    "buf.work.yaml",
    "buf.yaml",
    "composer.json",
    "package.json",
    "pubspec.yaml",
];

fn holds_settings(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    (name.starts_with('.') && !name.starts_with(".pnp."))
        || super::extension(name) == "toml"
        || NAMED.contains(&name)
        || MAGO_CONFIGS.contains(&name)
}

pub(super) fn is_last(mode: &Mode, (_, rel, kind): &(PathBuf, String, Kind)) -> bool {
    mode.saves.is_some() && !matches!(kind, Kind::External(_)) && holds_settings(rel)
}

pub(super) fn read_before_writing(
    resolver: &Resolver,
    mode: &Mode,
    files: &[(PathBuf, String, Kind)],
) -> Result<()> {
    if !cfg!(windows) || mode.saves.is_none() {
        return Ok(());
    }
    super::on_large_stacks(|| {
        files
            .par_iter()
            .filter(|(_, _, kind)| !matches!(kind, Kind::External(_)))
            .for_each(|(path, _, kind)| drop(resolver.resolve(path, kind.group())));
    })
}

#[cfg(test)]
mod tests {
    use super::holds_settings;

    #[test]
    fn files_that_tools_read_their_settings_from_are_known() {
        for rel in [
            ".prettierrc",
            "packages/a b/.prettierrc.json",
            "web/package.json",
            ".clang-format",
            ".rubocop.yml",
            "pyproject.toml",
            "crates/a/rustfmt.TOML",
            "proto/buf.yaml",
            "app/analysis_options.yaml",
            "mago.json",
            "api/mago.yaml",
            "mago.dist.yml",
        ] {
            assert!(holds_settings(rel), "{rel}");
        }
        for rel in [
            "src/app.ts",
            ".github/workflows/ci.yml",
            "data/a.json",
            ".pnp.cjs",
        ] {
            assert!(!holds_settings(rel), "{rel}");
        }
    }
}
