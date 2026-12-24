const NAMED: &[&str] = &[
    "analysis_options.yaml",
    "biome.json",
    "biome.jsonc",
    "buf.gen.yaml",
    "buf.work.yaml",
    "buf.yaml",
    "composer.json",
    "package.json",
    "package.yaml",
    "pubspec.yaml",
];

const NAMED_WITH_ANY_EXTENSION: &[&str] = &["oxfmt.config.", "prettier.config.", "tsconfig."];

pub(super) fn holds_settings(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.starts_with('.')
        || super::extension(name) == "toml"
        || NAMED.contains(&name)
        || NAMED_WITH_ANY_EXTENSION
            .iter()
            .any(|start| name.starts_with(start))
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
            "crates/a/rustfmt.toml",
            "prettier.config.mjs",
            "proto/buf.yaml",
            "app/analysis_options.yaml",
        ] {
            assert!(holds_settings(rel), "{rel}");
        }
        for rel in ["src/app.ts", ".github/workflows/ci.yml", "data/a.json"] {
            assert!(!holds_settings(rel), "{rel}");
        }
    }
}
