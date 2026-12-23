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
    let configured = CONFIGS.iter().map(|name| dir.join(name)).find_map(|path| {
        let config = std::fs::read_to_string(&path).ok()?;
        Some(configured(&path, &config))
    });
    if let Some(Some(mode)) = configured {
        return Found::Project(Some(mode));
    }
    let manifest = std::fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|manifest| serde_json::from_str::<Value>(&manifest).ok());
    let major = manifest.as_ref().and_then(major).or_else(|| {
        let workspace = std::fs::read_to_string(dir.join("pnpm-workspace.yaml")).ok();
        let workspace = workspace.and_then(|text| serde_yaml_ng::from_str::<Value>(&text).ok());
        workspace
            .as_ref()
            .or(manifest.as_ref())
            .and_then(catalog_major)
    });
    major.map_or(Found::Nothing, |major| {
        Found::Project((major < FIRST_WITH_JSX_RULES).then_some(AstroCompressHtml::Html))
    })
}

#[cfg(feature = "js")]
fn configured(path: &Path, config: &str) -> Option<AstroCompressHtml> {
    use oxc_allocator::Allocator;
    use oxc_ast::ast::{Expression, ObjectProperty};
    use oxc_ast_visit::{Visit, walk};
    use oxc_parser::Parser;
    use oxc_span::SourceType;

    struct Search(Option<AstroCompressHtml>);

    impl<'a> Visit<'a> for Search {
        fn visit_object_property(&mut self, property: &ObjectProperty<'a>) {
            if self.0.is_none()
                && property
                    .key
                    .static_name()
                    .is_some_and(|name| name == "compressHTML")
            {
                self.0 = match &property.value {
                    Expression::BooleanLiteral(value) if value.value => {
                        Some(AstroCompressHtml::Html)
                    }
                    Expression::BooleanLiteral(_) => Some(AstroCompressHtml::None),
                    Expression::StringLiteral(text) if text.value == "jsx" => {
                        Some(AstroCompressHtml::Jsx)
                    }
                    _ => None,
                };
            }
            walk::walk_object_property(self, property);
        }
    }

    if !config.contains("compressHTML") {
        return None;
    }
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let parsed = Parser::new(&allocator, config, source_type).parse();
    let mut search = Search(None);
    search.visit_program(&parsed.program);
    search.0
}

#[cfg(not(feature = "js"))]
const fn configured(_: &Path, _: &str) -> Option<AstroCompressHtml> {
    None
}

fn major(manifest: &Value) -> Option<u32> {
    ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .find_map(|kind| manifest.get(kind)?.get("astro")?.as_str())
        .and_then(first_major)
}

fn catalog_major(workspace: &Value) -> Option<u32> {
    [Some(workspace), workspace.get("workspaces")]
        .into_iter()
        .flatten()
        .find_map(|holder| {
            let named = holder.get("catalogs").and_then(Value::as_object);
            holder
                .get("catalog")
                .into_iter()
                .chain(named.into_iter().flat_map(|named| named.values()))
                .find_map(|catalog| first_major(catalog.get("astro")?.as_str()?))
        })
}

fn first_major(range: &str) -> Option<u32> {
    let range = range.strip_prefix("workspace:").unwrap_or(range);
    let range = range.strip_prefix("npm:").map_or(range, |alias| {
        alias.rsplit_once('@').map_or("", |(_, range)| range)
    });
    range
        .trim_start_matches(['^', '~', '>', '=', '<', 'v', ' '])
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::{catalog_major, configured, major};
    use crate::fmt::options::AstroCompressHtml;

    #[cfg(feature = "js")]
    #[test]
    fn the_mode_is_read_from_the_astro_config() {
        for (config, mode) in [
            (
                "export default defineConfig({\n  compressHTML: true,\n});",
                Some(AstroCompressHtml::Html),
            ),
            (
                "export default defineConfig({ site: 'x', 'compressHTML': true });",
                Some(AstroCompressHtml::Html),
            ),
            (
                "export default { compressHTML: false };",
                Some(AstroCompressHtml::None),
            ),
            (
                "module.exports = { compressHTML: \"jsx\" };",
                Some(AstroCompressHtml::Jsx),
            ),
            (
                "const config: AstroUserConfig = { compressHTML: true };",
                Some(AstroCompressHtml::Html),
            ),
            ("export default { compressHTML: isProduction };", None),
            ("export default {\n  // compressHTML: true,\n};", None),
            (
                "export default {\n  /*\n  compressHTML: true,\n  */\n};",
                None,
            ),
            ("export default { a: 'compressHTML: true' };", None),
            ("export default { site: 'https://example.com' };", None),
        ] {
            assert_eq!(
                configured(Path::new("astro.config.ts"), config),
                mode,
                "{config}"
            );
        }
    }

    #[test]
    fn a_catalog_gives_the_version_of_a_workspace() {
        for (workspace, expected) in [
            (json!({ "catalog": { "astro": "^5.1.0" } }), Some(5)),
            (
                json!({ "catalog": { "vue": "^3" }, "catalogs": { "web3": { "astro": "^7.0.0" } } }),
                Some(7),
            ),
            (
                json!({ "workspaces": { "packages": ["a"], "catalog": { "astro": "6" } } }),
                Some(6),
            ),
            (json!({ "workspaces": ["packages/*"] }), None),
            (json!({ "packages": ["packages/*"] }), None),
        ] {
            assert_eq!(catalog_major(&workspace), expected, "{workspace}");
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
            ("npm:@acme2/astro@7.0.0", Some(7)),
            ("npm:@acme2/astro", None),
            ("workspace:^6.0.0", Some(6)),
            ("catalog:web3", None),
            ("file:../astro-5.0.0.tgz", None),
            ("https://example.com/astro-5.tgz", None),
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
