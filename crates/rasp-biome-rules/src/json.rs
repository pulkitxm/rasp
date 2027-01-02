pub mod lint;

use biome_json_parser::JsonParserOptions;
use biome_json_syntax::{JsonLanguage, JsonSyntaxToken};
use biome_languages::JsonFileSource;
use camino::Utf8Path;

use crate::Problem;
use crate::native::{Found, rules_for, unread};

rules_for! {
    JsonLanguage,
    JsonSyntaxToken,
    suspicious::no_duplicate_dependencies::NoDuplicateDependencies,
    suspicious::no_empty_object_keys::NoEmptyObjectKeys,
    suspicious::no_untrusted_licenses::NoUntrustedLicenses,
    suspicious::use_required_scripts::UseRequiredScripts,
}

pub fn problems(text: &str, path: &Utf8Path, rules: &Rules) -> Result<Vec<Found>, Problem> {
    let source = JsonFileSource::try_from(path).unwrap_or_else(|_| JsonFileSource::json());
    let options = JsonParserOptions::default()
        .with_allow_comments()
        .with_allow_trailing_commas();
    let parsed = biome_json_parser::parse_json(text, options);
    if parsed.has_errors() {
        return Err(unread(parsed.diagnostics().first()));
    }
    Ok(run(text, parsed.tree(), rules, |services| {
        services.insert_service(source);
    }))
}

pub(crate) fn is_package_json(path: &Utf8Path) -> bool {
    path.file_name() == Some("package.json")
}
