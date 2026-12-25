use fancy_regex::Regex;
use unicode_normalization::UnicodeNormalization as _;

use super::Rule;
use crate::lint::declarations::{qualified_name, type_declarations};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::scope::with_slashes;
use crate::syntax::{MacroDeclSyntax, Syntax, TypeAliasDeclSyntax};

pub const RULE: Rule = Rule::warning("file_name", check).opt_in();

const REASON: &str = "File name should match a type or extension declared in the file (if any)";
const DEFAULT_EXCLUDED: [&str; 2] = ["LinuxMain.swift", "main.swift"];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let Some(file_name) = file.path.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    if is_excluded(file, file_name, options) {
        return;
    }
    let separator = options.string("nested_type_separator").unwrap_or(".");
    let qualified_only = options.bool("require_fully_qualified_names", false);
    let mut names = Vec::new();
    for (node, name) in named_declarations(file) {
        names.push(qualified_name(file, node, name).replace('.', separator));
        if !qualified_only {
            names.push(name.replace('.', separator));
        }
    }
    let type_name = type_name(file_name, options);
    let is_type_name = |name: &String| name.nfc().eq(type_name.nfc());
    if !names.is_empty() && !names.iter().any(is_type_name) {
        report.line(1, REASON);
    }
}

fn is_excluded(file: &File<'_>, file_name: &str, options: &Options) -> bool {
    let is_name_excluded = options.strings("excluded").map_or_else(
        || DEFAULT_EXCLUDED.contains(&file_name),
        |names| names.iter().any(|name| name == file_name),
    );
    is_name_excluded || is_path_excluded(file, options)
}

fn is_path_excluded(file: &File<'_>, options: &Options) -> bool {
    let patterns = options.strings("excluded_paths").unwrap_or_default();
    if patterns.is_empty() {
        return false;
    }
    let path = std::path::absolute(file.path).unwrap_or_else(|_| file.path.to_owned());
    let path = with_slashes(&path);
    patterns
        .iter()
        .filter_map(|pattern| Regex::new(pattern).ok())
        .any(|pattern| pattern.is_match(&path).unwrap_or_default())
}

fn type_name(file_name: &str, options: &Options) -> String {
    let stem = file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .filter(|stem| !stem.is_empty())
        .unwrap_or(file_name);
    let prefix = options.string("prefix_pattern").unwrap_or_default();
    let suffix = options.string("suffix_pattern").unwrap_or(r"\+.*");
    let without_prefix = without_match(stem, &format!(r"\A(?:{prefix})"));
    without_match(&without_prefix, &format!(r"(?:{suffix})\z"))
}

fn without_match(text: &str, pattern: &str) -> String {
    let found = Regex::new(pattern).ok().and_then(|pattern| {
        let found = pattern.find(text).ok()??;
        Some((text.get(..found.start())?, text.get(found.end()..)?))
    });
    found.map_or_else(
        || text.to_owned(),
        |(before, after)| format!("{before}{after}"),
    )
}

fn named_declarations<'a>(file: &File<'a>) -> impl Iterator<Item = (Syntax<'a>, &'a str)> {
    let macros = file
        .nodes::<MacroDeclSyntax<'_>>()
        .map(|declaration| (*declaration, declaration.name().text()));
    type_declarations(file)
        .map(|declaration| (declaration.node, file.text(declaration.name)))
        .chain(macros)
        .chain(
            file.nodes::<TypeAliasDeclSyntax<'_>>()
                .map(|alias| (*alias, alias.name().text())),
        )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::lint::lint;
    use crate::lint::testing::configuration;

    fn is_reported(name: &str, options: &str, source: &str) -> bool {
        let found = lint(
            Path::new(name),
            source,
            &configuration("file_name", options),
        )
        .expect("the source is valid");
        found
            .iter()
            .any(|violation| violation.location.character.is_none())
    }

    #[test]
    fn a_name_matches_a_nested_type() {
        let source = "struct A { struct B {} }\n";
        assert!(!is_reported("a/B.swift", "{}", source));
        assert!(!is_reported("a/A.B.swift", "{}", source));
        assert!(!is_reported("a/A.B+C.swift", "{}", source));
        assert!(is_reported("a/AB.swift", "{}", source));
        assert!(!is_reported(
            "a/AB.swift",
            "{nested_type_separator: ''}",
            source
        ));
        let options = "{require_fully_qualified_names: true}";
        assert!(is_reported("a/B.swift", options, source));
    }

    #[test]
    fn accents_match_in_every_encoding() {
        let source = "struct Th\u{e9} {}\n";
        assert!(!is_reported("Th\u{e9}.swift", "{}", source));
        assert!(!is_reported("The\u{301}.swift", "{}", source));
        assert!(is_reported("The.swift", "{}", source));
    }

    #[test]
    fn a_file_without_types_is_ignored() {
        assert!(!is_reported("a/B.swift", "{}", "let a = 1\n"));
    }

    #[test]
    fn prefixes_and_suffixes_are_removed() {
        let options = "{prefix_pattern: Mock, suffix_pattern: Tests}";
        assert!(!is_reported("MockATests.swift", options, "struct A {}\n"));
        assert!(is_reported("A+B.swift", options, "struct A {}\n"));
    }

    #[test]
    fn excluded_names_and_paths() {
        let source = "struct A {}\n";
        assert!(!is_reported("main.swift", "{}", source));
        assert!(is_reported("main.swift", "{excluded: [B.swift]}", source));
        let options = "{excluded_paths: ['/Tests/.*']}";
        assert!(!is_reported("Tests/B.swift", options, source));
    }
}
