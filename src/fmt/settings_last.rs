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
    "pnpm-workspace.yaml",
    "pubspec.yaml",
];

const NAMED_WITH_ANY_EXTENSION: &[&str] = &["astro.config.", "oxfmt.config.", "prettier.config."];

const SHARED: &[&str] = &["biome", "oxfmt", "prettier"];

const SITES: &[&str] = &["mkdocs", "zensical"];

pub(super) fn holds_settings(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.starts_with('.')
        || match super::extension(name).as_str() {
            "toml" => true,
            "json" | "jsonc" | "json5" => SHARED.iter().any(|tool| rel.contains(tool)),
            "yaml" | "yml" => SITES.iter().any(|start| name.starts_with(start)),
            _ => false,
        }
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
            "web/astro.config.mjs",
            "pnpm-workspace.yaml",
            "mkdocs.insiders.yml",
            "config/biome-base.json",
            "packages/prettier-config/index.json",
        ] {
            assert!(holds_settings(rel), "{rel}");
        }
        for rel in [
            "src/app.ts",
            ".github/workflows/ci.yml",
            "data/a.json",
            "docs/biome.md",
            "docs/mkdocs.md",
        ] {
            assert!(!holds_settings(rel), "{rel}");
        }
    }
}
