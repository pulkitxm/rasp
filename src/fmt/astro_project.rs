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
    let manifest = manifest(dir);
    let Some(range) = manifest.as_ref().and_then(astro_range) else {
        return Found::Nothing;
    };
    let major = match range.strip_prefix("catalog:") {
        Some(name) => dir.ancestors().find_map(|dir| major_in_catalog(dir, name)),
        None => first_major(range),
    };
    let is_older = major.is_some_and(|major| major < FIRST_WITH_JSX_RULES);
    Found::Project(is_older.then_some(AstroCompressHtml::Html))
}

fn manifest(dir: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(dir.join("package.json")).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn astro_range(manifest: &Value) -> Option<&str> {
    ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .find_map(|kind| manifest.get(kind)?.get("astro")?.as_str())
}

fn major_in_catalog(dir: &Path, name: &str) -> Option<u32> {
    let workspace = std::fs::read_to_string(dir.join("pnpm-workspace.yaml"))
        .ok()
        .and_then(|text| serde_yaml_ng::from_str::<Value>(&text).ok());
    [workspace, manifest(dir)]
        .iter()
        .flatten()
        .find_map(|holder| first_major(range_in_catalog(holder, name)?))
}

fn range_in_catalog<'v>(workspace: &'v Value, name: &str) -> Option<&'v str> {
    [Some(workspace), workspace.get("workspaces")]
        .into_iter()
        .flatten()
        .find_map(|holder| {
            let named = |name: &str| holder.get("catalogs")?.get(name);
            let catalog = match name {
                "" | "default" => holder.get("catalog").or_else(|| named("default")),
                _ => named(name),
            };
            catalog?.get("astro")?.as_str()
        })
}

#[cfg(feature = "js")]
fn configured(path: &Path, config: &str) -> Option<AstroCompressHtml> {
    use oxc_allocator::Allocator;
    use oxc_ast::ast::{Expression, ObjectExpression, ObjectPropertyKind};
    use oxc_ast_visit::Visit;
    use oxc_parser::Parser;
    use oxc_span::SourceType;

    struct OuterObjects(Option<AstroCompressHtml>);

    impl<'a> Visit<'a> for OuterObjects {
        fn visit_object_expression(&mut self, object: &ObjectExpression<'a>) {
            let value = object
                .properties
                .iter()
                .find_map(|property| match property {
                    ObjectPropertyKind::ObjectProperty(property)
                        if property
                            .key
                            .static_name()
                            .is_some_and(|name| name == "compressHTML") =>
                    {
                        Some(&property.value)
                    }
                    _ => None,
                });
            let mode = value.and_then(|value| match value.get_inner_expression() {
                Expression::BooleanLiteral(value) if value.value => Some(AstroCompressHtml::Html),
                Expression::BooleanLiteral(_) => Some(AstroCompressHtml::None),
                Expression::StringLiteral(text) if text.value == "jsx" => {
                    Some(AstroCompressHtml::Jsx)
                }
                _ => None,
            });
            self.0 = self.0.or(mode);
        }
    }

    if !config.contains("compressHTML") {
        return None;
    }
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let parsed = Parser::new(&allocator, config, source_type).parse();
    let mut objects = OuterObjects(None);
    objects.visit_program(&parsed.program);
    objects.0
}

#[cfg(not(feature = "js"))]
const fn configured(_: &Path, _: &str) -> Option<AstroCompressHtml> {
    None
}

fn first_major(range: &str) -> Option<u32> {
    let range = range.strip_prefix("workspace:").unwrap_or(range);
    let range = range.strip_prefix("npm:").map_or(range, |alias| {
        alias.rsplit_once('@').map_or("", |(_, range)| range)
    });
    if let Some(end) = range.strip_prefix('<').filter(|end| !end.starts_with('=')) {
        let mut parts = end.trim().split('.');
        let major: u32 = parts.next()?.parse().ok()?;
        return Some(if parts.all(|part| part == "0") {
            major.saturating_sub(1)
        } else {
            major
        });
    }
    range
        .trim_start_matches(['^', '~', '>', '=', '<', 'v', ' '])
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{astro_range, first_major, range_in_catalog};

    #[cfg(feature = "js")]
    #[test]
    fn the_mode_is_read_from_the_astro_config() {
        use std::path::Path;

        use super::configured;
        use crate::fmt::options::AstroCompressHtml;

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
            (
                "export default { compressHTML: 'jsx' as const };",
                Some(AstroCompressHtml::Jsx),
            ),
            (
                "export default defineConfig(({ mode }) => ({ compressHTML: true }));",
                Some(AstroCompressHtml::Html),
            ),
            (
                "export default defineConfig({ integrations: [minify({ compressHTML: true })] });",
                None,
            ),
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
    fn the_catalog_that_the_range_names_gives_the_version() {
        let named = json!({
            "catalog": { "astro": "^5.1.0" },
            "catalogs": { "new": { "astro": "^7.0.0" }, "old": { "astro": "^6.0.0" } }
        });
        for (workspace, name, expected) in [
            (&named, "", Some("^5.1.0")),
            (&named, "default", Some("^5.1.0")),
            (&named, "new", Some("^7.0.0")),
            (&named, "old", Some("^6.0.0")),
            (&named, "other", None),
            (
                &json!({ "workspaces": { "packages": ["a"], "catalog": { "astro": "6" } } }),
                "",
                Some("6"),
            ),
            (
                &json!({ "catalogs": { "default": { "astro": "4" } } }),
                "",
                Some("4"),
            ),
            (&json!({ "workspaces": ["packages/*"] }), "", None),
            (&json!({ "catalog": { "vue": "^3" } }), "", None),
        ] {
            assert_eq!(
                range_in_catalog(workspace, name),
                expected,
                "{name} in {workspace}"
            );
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
            ("file:../astro-5.0.0.tgz", None),
            ("https://example.com/astro-5.tgz", None),
            ("latest", None),
            ("workspace:*", None),
            ("<7", Some(6)),
            ("<7.0.0", Some(6)),
            ("<7.2.0", Some(7)),
            ("<=6.4.0", Some(6)),
        ] {
            assert_eq!(first_major(range), expected, "{range}");
        }
        let manifest = json!({ "devDependencies": { "astro": "5" } });
        assert_eq!(astro_range(&manifest), Some("5"));
        assert_eq!(
            astro_range(&json!({ "dependencies": { "vue": "3" } })),
            None
        );
    }
}
