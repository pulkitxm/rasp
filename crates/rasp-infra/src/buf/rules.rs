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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Lint,
    Breaking,
}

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

struct Change {
    id: &'static str,
    versions: [&'static str; 3],
}

const fn change(id: &'static str, versions: [&'static str; 3]) -> Change {
    Change { id, versions }
}

const MISSING: &str = "-";
const DEFAULT: char = '+';
const CATEGORIES: &[(&str, char)] = &[
    ("CSR", 'C'),
    ("FILE", 'F'),
    ("PACKAGE", 'P'),
    ("WIRE", 'W'),
    ("WIRE_JSON", 'J'),
];

const CHANGES: &[Change] = &[
    change("ENUM_NO_DELETE", ["+F", "+F", "+FC"]),
    change("ENUM_SAME_JSON_FORMAT", ["+FPJ", "+FPJ", "+FPJC"]),
    change("ENUM_SAME_TYPE", ["+FP", "+FP", "+FP"]),
    change("ENUM_VALUE_NO_DELETE", ["+FP", "+FP", "+FPC"]),
    change(
        "ENUM_VALUE_NO_DELETE_UNLESS_NAME_RESERVED",
        ["J", "J", "JC"],
    ),
    change(
        "ENUM_VALUE_NO_DELETE_UNLESS_NUMBER_RESERVED",
        ["JW", "JW", "JWC"],
    ),
    change("ENUM_VALUE_SAME_JSON_NAME", ["-", "-", "+FPJC"]),
    change("ENUM_VALUE_SAME_NAME", ["+FPJ", "+FPJ", "+FPJC"]),
    change("EXTENSION_MESSAGE_NO_DELETE", ["+FP", "+FP", "+FPC"]),
    change("EXTENSION_NO_DELETE", ["-", "-", "+F"]),
    change("FIELD_NO_DELETE", ["+FP", "+FP", "+FPC"]),
    change("FIELD_NO_DELETE_UNLESS_NAME_RESERVED", ["J", "J", "JC"]),
    change(
        "FIELD_NO_DELETE_UNLESS_NUMBER_RESERVED",
        ["JW", "JW", "JWC"],
    ),
    change("FIELD_SAME_CARDINALITY", ["+FPJW", "+FP", "+FP"]),
    change("FIELD_SAME_CPP_STRING_TYPE", ["+FP", "+FP", "+FP"]),
    change("FIELD_SAME_CTYPE", ["", "", "-"]),
    change("FIELD_SAME_DEFAULT", ["-", "-", "+FPJWC"]),
    change("FIELD_SAME_JAVA_UTF8_VALIDATION", ["+FP", "+FP", "+FP"]),
    change("FIELD_SAME_JSON_NAME", ["+FPJ", "+FPJ", "+FPJC"]),
    change("FIELD_SAME_JSTYPE", ["+FP", "+FP", "+FP"]),
    change("FIELD_SAME_LABEL", ["", "", "-"]),
    change("FIELD_SAME_NAME", ["+FPJ", "+FPJ", "+FPJC"]),
    change("FIELD_SAME_ONEOF", ["+FPJW", "+FPJW", "+FPJWC"]),
    change("FIELD_SAME_TYPE", ["+FPJW", "+FP", "+FPC"]),
    change("FIELD_SAME_UTF8_VALIDATION", ["+FP", "+FP", "+FP"]),
    change("FIELD_WIRE_COMPATIBLE_CARDINALITY", ["W", "W", "W"]),
    change("FIELD_WIRE_COMPATIBLE_TYPE", ["-", "W", "W"]),
    change("FIELD_WIRE_JSON_COMPATIBLE_CARDINALITY", ["J", "J", "JC"]),
    change("FIELD_WIRE_JSON_COMPATIBLE_TYPE", ["-", "J", "JC"]),
    change("FILE_NO_DELETE", ["+F", "+F", "+FC"]),
    change("FILE_SAME_CC_ENABLE_ARENAS", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_CC_GENERIC_SERVICES", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_CSHARP_NAMESPACE", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_GO_PACKAGE", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_JAVA_GENERIC_SERVICES", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_JAVA_MULTIPLE_FILES", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_JAVA_OUTER_CLASSNAME", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_JAVA_PACKAGE", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_JAVA_STRING_CHECK_UTF8", ["", "", "-"]),
    change("FILE_SAME_OBJC_CLASS_PREFIX", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_OPTIMIZE_FOR", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_PACKAGE", ["+F", "+FPJW", "+FPJWC"]),
    change("FILE_SAME_PHP_CLASS_PREFIX", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_PHP_GENERIC_SERVICES", ["", "", "-"]),
    change("FILE_SAME_PHP_METADATA_NAMESPACE", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_PHP_NAMESPACE", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_PY_GENERIC_SERVICES", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_RUBY_PACKAGE", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_SWIFT_PREFIX", ["+FP", "+FP", "+FP"]),
    change("FILE_SAME_SYNTAX", ["+FP", "+FP", "+FPC"]),
    change("MESSAGE_NO_DELETE", ["+F", "+F", "+FC"]),
    change(
        "MESSAGE_NO_REMOVE_STANDARD_DESCRIPTOR_ACCESSOR",
        ["+FP", "+FP", "+FPC"],
    ),
    change("MESSAGE_SAME_JSON_FORMAT", ["+FPJ", "+FPJ", "+FPJC"]),
    change("MESSAGE_SAME_MESSAGE_SET_WIRE_FORMAT", ["", "", ""]),
    change("MESSAGE_SAME_REQUIRED_FIELDS", ["+FPJW", "+FPJW", "+FPJWC"]),
    change("ONEOF_NO_DELETE", ["+FP", "+FP", "+FPC"]),
    change("PACKAGE_ENUM_NO_DELETE", ["P", "P", "P"]),
    change("PACKAGE_EXTENSION_NO_DELETE", ["-", "-", "P"]),
    change("PACKAGE_MESSAGE_NO_DELETE", ["P", "P", "P"]),
    change("PACKAGE_NO_DELETE", ["P", "P", "P"]),
    change("PACKAGE_SERVICE_NO_DELETE", ["P", "P", "P"]),
    change("RESERVED_ENUM_NO_DELETE", ["+FPJW", "+FPJW", "+FPJWC"]),
    change("RESERVED_MESSAGE_NO_DELETE", ["+FPJW", "+FPJW", "+FPJWC"]),
    change("RPC_NO_DELETE", ["+FP", "+FP", "+FP"]),
    change("RPC_SAME_CLIENT_STREAMING", ["+FPJW", "+FPJW", "+FPJWC"]),
    change("RPC_SAME_IDEMPOTENCY_LEVEL", ["+FPJW", "+FPJW", "+FPJWC"]),
    change("RPC_SAME_REQUEST_TYPE", ["+FPJW", "+FPJW", "+FPJWC"]),
    change("RPC_SAME_RESPONSE_TYPE", ["+FPJW", "+FPJW", "+FPJWC"]),
    change("RPC_SAME_SERVER_STREAMING", ["+FPJW", "+FPJW", "+FPJWC"]),
    change("SERVICE_NO_DELETE", ["+F", "+F", "+F"]),
];

const REPLACED: &[(&str, &[&str])] = &[
    ("FIELD_SAME_CTYPE", &["FIELD_SAME_CPP_STRING_TYPE"]),
    (
        "FIELD_SAME_LABEL",
        &[
            "FIELD_SAME_CARDINALITY",
            "FIELD_WIRE_COMPATIBLE_CARDINALITY",
            "FIELD_WIRE_JSON_COMPATIBLE_CARDINALITY",
        ],
    ),
    (
        "FILE_SAME_JAVA_STRING_CHECK_UTF8",
        &["FIELD_SAME_JAVA_UTF8_VALIDATION"],
    ),
    ("FILE_SAME_PHP_GENERIC_SERVICES", &[]),
    ("MESSAGE_SAME_MESSAGE_SET_WIRE_FORMAT", &[]),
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

impl Change {
    fn categories(&self, version: Version) -> Option<&'static str> {
        let [beta, v1, v2] = self.versions;
        let found = match version {
            Version::V1Beta1 => beta,
            Version::V1 => v1,
            Version::V2 => v2,
        };
        (found != MISSING).then_some(found)
    }
}

fn unknown(name: &str) -> String {
    format!("\"{name}\" is not a known rule or category ID")
}

fn changes(version: Version, wanted: char) -> Vec<&'static str> {
    let known = CHANGES.iter().filter(|change| {
        change
            .categories(version)
            .is_some_and(|categories| categories.contains(wanted))
    });
    known.map(|change| change.id).collect()
}

fn expand_breaking(version: Version, name: &str) -> Result<Vec<&'static str>, String> {
    let mut rules = CHANGES.iter().filter(|change| change.id == name);
    if let Some(change) = rules.find(|change| change.categories(version).is_some()) {
        let replaced = REPLACED.iter().find(|(id, _)| *id == name);
        return Ok(replaced.map_or_else(|| vec![change.id], |(_, ids)| ids.to_vec()));
    }
    let category = CATEGORIES.iter().find(|(id, _)| *id == name);
    let ids = category.map_or_default(|(_, category)| changes(version, *category));
    if ids.is_empty() {
        return Err(unknown(name));
    }
    Ok(ids)
}

impl Kind {
    fn expand(self, version: Version, name: &str) -> Result<Vec<&'static str>, String> {
        match self {
            Self::Lint => expand(version, name),
            Self::Breaking => expand_breaking(version, name),
        }
    }

    fn defaults(self, version: Version) -> Result<Vec<&'static str>, String> {
        match self {
            Self::Lint => expand(version, "STANDARD"),
            Self::Breaking => Ok(changes(version, DEFAULT)),
        }
    }

    fn nothing(self) -> &'static str {
        match self {
            Self::Lint => {
                "no lint rules are left, because \"except\" contains every rule of \"use\""
            }
            Self::Breaking => {
                "no breaking rules are left, because of the values of \"use\" and \"except\""
            }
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
        return Err(unknown(name));
    }
    Ok(ids)
}

#[derive(Debug, Clone)]
pub(super) struct Selection {
    pub(super) rules: BTreeSet<&'static str>,
    pub(super) ignored: BTreeMap<&'static str, Vec<String>>,
}

fn expand_all<'n>(
    kind: Kind,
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
        match kind.expand(version, name) {
            Ok(found) => ids.extend(found),
            Err(_) if lenient => {}
            Err(error) => return Err(error),
        }
    }
    Ok(ids)
}

pub(super) fn select(
    kind: Kind,
    version: Version,
    chosen: &[String],
    except: &[String],
    ignore_only: &[(String, Vec<String>)],
    lenient: bool,
) -> Result<Selection, String> {
    let mut rules = if chosen.iter().all(|name| name.trim().is_empty()) {
        kind.defaults(version)?.into_iter().collect()
    } else {
        expand_all(kind, version, chosen.iter(), lenient)?
    };
    for id in expand_all(kind, version, except.iter(), lenient)? {
        rules.remove(id);
    }
    expand_all(
        kind,
        version,
        ignore_only.iter().map(|(name, _)| name),
        lenient,
    )?;
    if rules.is_empty() && !lenient {
        return Err(kind.nothing().to_owned());
    }
    if ignore_only
        .iter()
        .any(|(_, paths)| paths.iter().any(|path| path == ROOT))
    {
        return Err(format!("cannot specify \"{ROOT}\" as an ignore path"));
    }
    let mut ignored: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (name, paths) in ignore_only {
        for id in kind.expand(version, name).unwrap_or_default() {
            ignored.entry(id).or_default().extend(paths.iter().cloned());
        }
    }
    Ok(Selection { rules, ignored })
}

#[must_use]
pub fn has_rule(name: &str) -> bool {
    RULES.iter().any(|rule| rule.id == name) || CHANGES.iter().any(|change| change.id == name)
}

pub(super) fn known_rules(version: Version, names: &[String]) -> Result<(), String> {
    for name in names.iter().filter(|name| !name.is_empty()) {
        if expand_breaking(version, name).is_err() {
            expand(version, name)?;
        }
    }
    Ok(())
}
