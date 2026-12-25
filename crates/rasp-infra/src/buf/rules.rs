/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, BTreeSet};

use super::path::ROOT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Version {
    V1Beta1,
    V1,
    V2,
}

const NOTHING: &str = "no lint rules are left, because \"except\" contains every rule of \"use\"";
const COMMENTS: &[&str] = &["COMMENTS"];
const UNARY: &[&str] = &["UNARY_RPC"];
const OTHER: &[&str] = &["OTHER"];
const NONE: &[&str] = &[];
const MINIMAL: &[&str] = &["MINIMAL", "BASIC", "DEFAULT", "STANDARD"];
const BASIC: &[&str] = &["BASIC", "DEFAULT", "STANDARD"];
const STANDARD: &[&str] = &["DEFAULT", "STANDARD"];
const LAYOUT: &[&str] = &["MINIMAL", "BASIC", "DEFAULT", "STANDARD", "FILE_LAYOUT"];
const SENSIBLE: &[&str] = &["MINIMAL", "BASIC", "DEFAULT", "STANDARD", "SENSIBLE"];
const AFFINITY: &[&str] = &[
    "MINIMAL",
    "BASIC",
    "DEFAULT",
    "STANDARD",
    "PACKAGE_AFFINITY",
];
const STYLE_BASIC: &[&str] = &[
    "BASIC",
    "DEFAULT",
    "STANDARD",
    "STYLE_BASIC",
    "STYLE_DEFAULT",
    "STYLE_STANDARD",
];
const STYLE: &[&str] = &["DEFAULT", "STANDARD", "STYLE_DEFAULT", "STYLE_STANDARD"];

type Categories = Option<&'static [&'static str]>;

struct Rule {
    id: &'static str,
    beta: Categories,
    v1: Categories,
    v2: Categories,
}

const fn rule(id: &'static str, beta: Categories, v1: Categories, v2: Categories) -> Rule {
    Rule { id, beta, v1, v2 }
}

const fn stable(id: &'static str, beta: Categories, later: Categories) -> Rule {
    rule(id, beta, later, later)
}

const RULES: &[Rule] = &[
    stable("COMMENT_ENUM", Some(COMMENTS), Some(COMMENTS)),
    stable("COMMENT_ENUM_VALUE", Some(COMMENTS), Some(COMMENTS)),
    stable("COMMENT_FIELD", Some(COMMENTS), Some(COMMENTS)),
    stable("COMMENT_MESSAGE", Some(COMMENTS), Some(COMMENTS)),
    stable("COMMENT_ONEOF", Some(COMMENTS), Some(COMMENTS)),
    stable("COMMENT_RPC", Some(COMMENTS), Some(COMMENTS)),
    stable("COMMENT_SERVICE", Some(COMMENTS), Some(COMMENTS)),
    stable("DIRECTORY_SAME_PACKAGE", Some(LAYOUT), Some(MINIMAL)),
    stable("ENUM_FIRST_VALUE_ZERO", Some(OTHER), Some(BASIC)),
    stable("ENUM_NO_ALLOW_ALIAS", Some(SENSIBLE), Some(BASIC)),
    stable("ENUM_PASCAL_CASE", Some(STYLE_BASIC), Some(BASIC)),
    stable("ENUM_VALUE_PREFIX", Some(STYLE), Some(STANDARD)),
    stable(
        "ENUM_VALUE_UPPER_SNAKE_CASE",
        Some(STYLE_BASIC),
        Some(BASIC),
    ),
    stable("ENUM_ZERO_VALUE_SUFFIX", Some(STYLE), Some(STANDARD)),
    stable("FIELD_LOWER_SNAKE_CASE", Some(STYLE_BASIC), Some(BASIC)),
    rule("FIELD_NO_DESCRIPTOR", Some(SENSIBLE), None, None),
    rule("FIELD_NOT_REQUIRED", None, None, Some(BASIC)),
    stable("FILE_LOWER_SNAKE_CASE", Some(STYLE), Some(STANDARD)),
    stable("IMPORT_NO_PUBLIC", Some(SENSIBLE), Some(BASIC)),
    stable("IMPORT_NO_WEAK", Some(NONE), Some(NONE)),
    stable("IMPORT_USED", None, Some(BASIC)),
    stable("MESSAGE_PASCAL_CASE", Some(STYLE_BASIC), Some(BASIC)),
    stable("ONEOF_LOWER_SNAKE_CASE", Some(STYLE_BASIC), Some(BASIC)),
    stable("PACKAGE_DEFINED", Some(SENSIBLE), Some(MINIMAL)),
    stable("PACKAGE_DIRECTORY_MATCH", Some(LAYOUT), Some(MINIMAL)),
    stable("PACKAGE_LOWER_SNAKE_CASE", Some(STYLE_BASIC), Some(BASIC)),
    rule("PACKAGE_NO_IMPORT_CYCLE", None, Some(NONE), Some(MINIMAL)),
    stable("PACKAGE_SAME_CSHARP_NAMESPACE", Some(AFFINITY), Some(BASIC)),
    stable("PACKAGE_SAME_DIRECTORY", Some(LAYOUT), Some(MINIMAL)),
    stable("PACKAGE_SAME_GO_PACKAGE", Some(AFFINITY), Some(BASIC)),
    stable(
        "PACKAGE_SAME_JAVA_MULTIPLE_FILES",
        Some(AFFINITY),
        Some(BASIC),
    ),
    stable("PACKAGE_SAME_JAVA_PACKAGE", Some(AFFINITY), Some(BASIC)),
    stable("PACKAGE_SAME_PHP_NAMESPACE", Some(AFFINITY), Some(BASIC)),
    stable("PACKAGE_SAME_RUBY_PACKAGE", Some(AFFINITY), Some(BASIC)),
    stable("PACKAGE_SAME_SWIFT_PREFIX", Some(AFFINITY), Some(BASIC)),
    stable("PACKAGE_VERSION_SUFFIX", Some(STYLE), Some(STANDARD)),
    stable("PROTOVALIDATE", None, Some(STANDARD)),
    stable("RPC_NO_CLIENT_STREAMING", Some(UNARY), Some(UNARY)),
    stable("RPC_NO_SERVER_STREAMING", Some(UNARY), Some(UNARY)),
    stable("RPC_PASCAL_CASE", Some(STYLE_BASIC), Some(BASIC)),
    stable("RPC_REQUEST_RESPONSE_UNIQUE", Some(STYLE), Some(STANDARD)),
    stable("RPC_REQUEST_STANDARD_NAME", Some(STYLE), Some(STANDARD)),
    stable("RPC_RESPONSE_STANDARD_NAME", Some(STYLE), Some(STANDARD)),
    stable("SERVICE_PASCAL_CASE", Some(STYLE_BASIC), Some(BASIC)),
    stable("SERVICE_SUFFIX", Some(STYLE), Some(STANDARD)),
    rule("STABLE_PACKAGE_NO_IMPORT_UNSTABLE", None, None, Some(NONE)),
    stable("SYNTAX_SPECIFIED", None, Some(BASIC)),
];

const BREAKING: &[(&str, [bool; 3])] = &[
    ("CSR", [false, false, true]),
    ("ENUM_NO_DELETE", [true, true, true]),
    ("ENUM_SAME_JSON_FORMAT", [true, true, true]),
    ("ENUM_SAME_TYPE", [true, true, true]),
    ("ENUM_VALUE_NO_DELETE", [true, true, true]),
    (
        "ENUM_VALUE_NO_DELETE_UNLESS_NAME_RESERVED",
        [true, true, true],
    ),
    (
        "ENUM_VALUE_NO_DELETE_UNLESS_NUMBER_RESERVED",
        [true, true, true],
    ),
    ("ENUM_VALUE_SAME_JSON_NAME", [false, false, true]),
    ("ENUM_VALUE_SAME_NAME", [true, true, true]),
    ("EXTENSION_MESSAGE_NO_DELETE", [true, true, true]),
    ("EXTENSION_NO_DELETE", [false, false, true]),
    ("FIELD_NO_DELETE", [true, true, true]),
    ("FIELD_NO_DELETE_UNLESS_NAME_RESERVED", [true, true, true]),
    ("FIELD_NO_DELETE_UNLESS_NUMBER_RESERVED", [true, true, true]),
    ("FIELD_SAME_CARDINALITY", [true, true, true]),
    ("FIELD_SAME_CPP_STRING_TYPE", [true, true, true]),
    ("FIELD_SAME_CTYPE", [true, true, false]),
    ("FIELD_SAME_DEFAULT", [false, false, true]),
    ("FIELD_SAME_JAVA_UTF8_VALIDATION", [true, true, true]),
    ("FIELD_SAME_JSON_NAME", [true, true, true]),
    ("FIELD_SAME_JSTYPE", [true, true, true]),
    ("FIELD_SAME_LABEL", [true, true, false]),
    ("FIELD_SAME_NAME", [true, true, true]),
    ("FIELD_SAME_ONEOF", [true, true, true]),
    ("FIELD_SAME_TYPE", [true, true, true]),
    ("FIELD_SAME_UTF8_VALIDATION", [true, true, true]),
    ("FIELD_WIRE_COMPATIBLE_CARDINALITY", [true, true, true]),
    ("FIELD_WIRE_COMPATIBLE_TYPE", [false, true, true]),
    ("FIELD_WIRE_JSON_COMPATIBLE_CARDINALITY", [true, true, true]),
    ("FIELD_WIRE_JSON_COMPATIBLE_TYPE", [false, true, true]),
    ("FILE", [true, true, true]),
    ("FILE_NO_DELETE", [true, true, true]),
    ("FILE_SAME_CC_ENABLE_ARENAS", [true, true, true]),
    ("FILE_SAME_CC_GENERIC_SERVICES", [true, true, true]),
    ("FILE_SAME_CSHARP_NAMESPACE", [true, true, true]),
    ("FILE_SAME_GO_PACKAGE", [true, true, true]),
    ("FILE_SAME_JAVA_GENERIC_SERVICES", [true, true, true]),
    ("FILE_SAME_JAVA_MULTIPLE_FILES", [true, true, true]),
    ("FILE_SAME_JAVA_OUTER_CLASSNAME", [true, true, true]),
    ("FILE_SAME_JAVA_PACKAGE", [true, true, true]),
    ("FILE_SAME_JAVA_STRING_CHECK_UTF8", [true, true, false]),
    ("FILE_SAME_OBJC_CLASS_PREFIX", [true, true, true]),
    ("FILE_SAME_OPTIMIZE_FOR", [true, true, true]),
    ("FILE_SAME_PACKAGE", [true, true, true]),
    ("FILE_SAME_PHP_CLASS_PREFIX", [true, true, true]),
    ("FILE_SAME_PHP_GENERIC_SERVICES", [true, true, false]),
    ("FILE_SAME_PHP_METADATA_NAMESPACE", [true, true, true]),
    ("FILE_SAME_PHP_NAMESPACE", [true, true, true]),
    ("FILE_SAME_PY_GENERIC_SERVICES", [true, true, true]),
    ("FILE_SAME_RUBY_PACKAGE", [true, true, true]),
    ("FILE_SAME_SWIFT_PREFIX", [true, true, true]),
    ("FILE_SAME_SYNTAX", [true, true, true]),
    ("MESSAGE_NO_DELETE", [true, true, true]),
    (
        "MESSAGE_NO_REMOVE_STANDARD_DESCRIPTOR_ACCESSOR",
        [true, true, true],
    ),
    ("MESSAGE_SAME_JSON_FORMAT", [true, true, true]),
    ("MESSAGE_SAME_MESSAGE_SET_WIRE_FORMAT", [true, true, true]),
    ("MESSAGE_SAME_REQUIRED_FIELDS", [true, true, true]),
    ("ONEOF_NO_DELETE", [true, true, true]),
    ("PACKAGE", [true, true, true]),
    ("PACKAGE_ENUM_NO_DELETE", [true, true, true]),
    ("PACKAGE_EXTENSION_NO_DELETE", [false, false, true]),
    ("PACKAGE_MESSAGE_NO_DELETE", [true, true, true]),
    ("PACKAGE_NO_DELETE", [true, true, true]),
    ("PACKAGE_SERVICE_NO_DELETE", [true, true, true]),
    ("RESERVED_ENUM_NO_DELETE", [true, true, true]),
    ("RESERVED_MESSAGE_NO_DELETE", [true, true, true]),
    ("RPC_NO_DELETE", [true, true, true]),
    ("RPC_SAME_CLIENT_STREAMING", [true, true, true]),
    ("RPC_SAME_IDEMPOTENCY_LEVEL", [true, true, true]),
    ("RPC_SAME_REQUEST_TYPE", [true, true, true]),
    ("RPC_SAME_RESPONSE_TYPE", [true, true, true]),
    ("RPC_SAME_SERVER_STREAMING", [true, true, true]),
    ("SERVICE_NO_DELETE", [true, true, true]),
    ("WIRE", [true, true, true]),
    ("WIRE_JSON", [true, true, true]),
];

impl Rule {
    fn categories(&self, version: Version) -> Categories {
        match version {
            Version::V1Beta1 => self.beta,
            Version::V1 => self.v1,
            Version::V2 => self.v2,
        }
    }
}

fn expand(version: Version, name: &str) -> Result<Vec<&'static str>, String> {
    let known = |rule: &&Rule| rule.categories(version).is_some();
    if let Some(rule) = RULES.iter().filter(known).find(|rule| rule.id == name) {
        return Ok(vec![rule.id]);
    }
    let ids: Vec<&str> = RULES
        .iter()
        .filter(|rule| {
            rule.categories(version)
                .is_some_and(|categories| categories.contains(&name))
        })
        .map(|rule| rule.id)
        .collect();
    if ids.is_empty() {
        return Err(format!("\"{name}\" is not a known rule or category ID"));
    }
    Ok(ids)
}

#[derive(Debug, Clone)]
pub(super) struct Selection {
    pub(super) rules: BTreeSet<&'static str>,
    pub(super) ignored: BTreeMap<&'static str, Vec<String>>,
}

fn expand_all<'n>(
    version: Version,
    names: impl Iterator<Item = &'n String>,
    lenient: bool,
) -> Result<BTreeSet<&'static str>, String> {
    let names: BTreeSet<&str> = names
        .map(String::as_str)
        .filter(|name| !name.trim().is_empty())
        .collect();
    let mut ids = BTreeSet::new();
    for name in names {
        match expand(version, name) {
            Ok(found) => ids.extend(found),
            Err(_) if lenient => {}
            Err(error) => return Err(error),
        }
    }
    Ok(ids)
}

pub(super) fn select(
    version: Version,
    chosen: &[String],
    except: &[String],
    ignore_only: &[(String, Vec<String>)],
    lenient: bool,
) -> Result<Selection, String> {
    let mut rules = if chosen.iter().all(|name| name.trim().is_empty()) {
        expand(version, "STANDARD")?.into_iter().collect()
    } else {
        expand_all(version, chosen.iter(), lenient)?
    };
    for id in expand_all(version, except.iter(), lenient)? {
        rules.remove(id);
    }
    expand_all(version, ignore_only.iter().map(|(name, _)| name), lenient)?;
    if rules.is_empty() && !lenient {
        return Err(NOTHING.to_owned());
    }
    if ignore_only
        .iter()
        .any(|(_, paths)| paths.iter().any(|path| path == ROOT))
    {
        return Err(format!("cannot specify \"{ROOT}\" as an ignore path"));
    }
    let mut ignored: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (name, paths) in ignore_only {
        for id in expand(version, name).unwrap_or_default() {
            ignored.entry(id).or_default().extend(paths.iter().cloned());
        }
    }
    Ok(Selection { rules, ignored })
}

#[must_use]
pub fn has_rule(name: &str) -> bool {
    RULES.iter().any(|rule| rule.id == name)
}

pub(super) fn known_rules(version: Version, names: &[String]) -> Result<(), String> {
    for name in names.iter().filter(|name| !name.is_empty()) {
        let is_breaking = BREAKING.iter().any(|(id, [beta, v1, v2])| {
            id == name
                && match version {
                    Version::V1Beta1 => *beta,
                    Version::V1 => *v1,
                    Version::V2 => *v2,
                }
        });
        if !is_breaking {
            expand(version, name)?;
        }
    }
    Ok(())
}
