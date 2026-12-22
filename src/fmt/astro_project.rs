use std::path::Path;

use serde_json::Value;

use super::options::AstroCompressHtml;

const CONFIGS: [&str; 6] = [
    "astro.config.mjs",
    "astro.config.ts",
    "astro.config.js",
    "astro.config.mts",
    "astro.config.cjs",
    "astro.config.cts",
];
const FIRST_WITH_JSX_RULES: u32 = 7;

pub(super) enum Found {
    Nothing,
    Project(Option<AstroCompressHtml>),
}

pub(super) fn white_space(dir: &Path) -> Found {
    let configured = CONFIGS
        .iter()
        .find_map(|name| std::fs::read_to_string(dir.join(name)).ok())
        .and_then(|config| configured(&config));
    if configured.is_some() {
        return Found::Project(configured);
    }
    let major = std::fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|manifest| serde_json::from_str::<Value>(&manifest).ok())
        .and_then(|manifest| major(&manifest));
    major.map_or(Found::Nothing, |major| {
        Found::Project((major < FIRST_WITH_JSX_RULES).then_some(AstroCompressHtml::Html))
    })
}

fn configured(config: &str) -> Option<AstroCompressHtml> {
    config.lines().find_map(|line| {
        let value = line
            .trim_start()
            .trim_start_matches(['{', ' '])
            .strip_prefix("compressHTML")?
            .trim_start()
            .strip_prefix(':')?
            .trim_start();
        [
            ("true", AstroCompressHtml::Html),
            ("false", AstroCompressHtml::None),
            ("'jsx'", AstroCompressHtml::Jsx),
            ("\"jsx\"", AstroCompressHtml::Jsx),
        ]
        .into_iter()
        .find_map(|(text, mode)| value.starts_with(text).then_some(mode))
    })
}

fn major(manifest: &Value) -> Option<u32> {
    let range = ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .find_map(|kind| manifest.get(kind)?.get("astro")?.as_str())?;
    range
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{configured, major};
    use crate::fmt::options::AstroCompressHtml;

    #[test]
    fn the_mode_is_read_from_the_astro_config() {
        for (config, mode) in [
            (
                "export default defineConfig({\n  compressHTML: true,\n});",
                Some(AstroCompressHtml::Html),
            ),
            ("export default { compressHTML: false };", None),
            (
                "{\n  compressHTML : false\n}",
                Some(AstroCompressHtml::None),
            ),
            ("{\n  compressHTML: 'jsx',\n}", Some(AstroCompressHtml::Jsx)),
            (
                "{\n  compressHTML: \"jsx\",\n}",
                Some(AstroCompressHtml::Jsx),
            ),
            ("{\n  compressHTML: isProduction,\n}", None),
            ("{\n  // compressHTML: true,\n}", None),
            ("{\n  site: 'https://example.com',\n}", None),
        ] {
            assert_eq!(configured(config), mode, "{config}");
        }
    }

    #[test]
    fn the_first_number_of_the_range_is_the_major_version() {
        for (range, expected) in [
            ("^5.1.2", Some(5)),
            ("6", Some(6)),
            (">=4.0.0 <8", Some(4)),
            ("^5.0.0 || ^6.0.0 || ^7.0.0", Some(5)),
            ("7.0.0-beta.1", Some(7)),
            ("npm:astro@6.1.0", Some(6)),
            ("latest", None),
            ("workspace:*", None),
            ("catalog:", None),
        ] {
            assert_eq!(
                major(&json!({ "devDependencies": { "astro": range } })),
                expected,
                "{range}"
            );
        }
        assert_eq!(major(&json!({ "dependencies": { "vue": "3" } })), None);
    }
}
