use std::sync::LazyLock;

use regex::Regex;

use super::options::{Levels, Options, Severity};
use super::patterns::{Pattern, compiled};
use super::report::Report;
use crate::characters::{character_count, characters};
use crate::syntax::{
    DeclModifierListSyntax, IdentifierTypeSyntax, InheritanceClauseSyntax, Keyword,
    SyntaxCollection,
};

static ALPHANUMERIC: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[\p{L}\p{M}\p{N}]$").ok());

pub struct Limits {
    pub min: Levels,
    pub max: Levels,
    pub excluded: &'static [&'static str],
}

pub struct NameOptions {
    min: Levels,
    max: Levels,
    excluded: Vec<Pattern>,
    allowed_symbols: Vec<String>,
    pub unallowed_symbols: Severity,
    start: Option<Severity>,
}

impl NameOptions {
    pub fn new(options: &Options, defaults: &Limits) -> Self {
        let levels =
            |key, default: Levels| options.nested(key).levels(default.warning, default.error);
        let excluded = options.texts_if_valid("excluded").unwrap_or_else(|| {
            defaults
                .excluded
                .iter()
                .map(|&name| name.to_owned())
                .collect()
        });
        Self {
            min: levels("min_length", defaults.min),
            max: levels("max_length", defaults.max),
            excluded: excluded
                .iter()
                .filter_map(|pattern| compiled(&format!("^{pattern}$")))
                .collect(),
            allowed_symbols: options
                .texts_if_valid("allowed_symbols")
                .unwrap_or_default(),
            unallowed_symbols: options
                .word("unallowed_symbols_severity", Severity::from_name)
                .unwrap_or(Severity::Error),
            start: options
                .word("validates_start_with_lowercase", |name| match name {
                    "off" => Some(None),
                    name => Severity::from_name(name).map(Some),
                })
                .unwrap_or(Some(Severity::Error)),
        }
    }

    pub fn excludes(&self, name: &str) -> bool {
        self.excluded.iter().any(|regex| regex.is_match(name))
    }

    pub fn allows_symbols_of(&self, name: &str) -> bool {
        name.chars().all(|c| {
            is_alphanumeric(c)
                || self
                    .allowed_symbols
                    .iter()
                    .any(|allowed| allowed.contains(c))
        })
    }

    pub fn case_severity(&self, name: &str) -> Option<Severity> {
        let first = characters(name).next()?;
        self.start
            .filter(|_| !self.allowed_symbols.iter().any(|allowed| allowed == first))
    }

    pub fn length_severity(&self, name: &str) -> Option<Severity> {
        let length = character_count(name);
        let is_error = self.min.error.is_some_and(|min| length < min)
            || self.max.error.is_some_and(|max| length > max);
        let is_warning = length < self.min.warning || length > self.max.warning;
        if is_error {
            Some(Severity::Error)
        } else {
            is_warning.then_some(Severity::Warning)
        }
    }

    pub fn check_type_name(
        &self,
        kind: &str,
        position: usize,
        name: &str,
        report: &mut Report<'_, '_>,
    ) {
        if !self.allows_symbols_of(name) {
            report.at_with(position, self.unallowed_symbols, symbols_reason(kind, name));
        } else if let Some(severity) = self.case_severity(name)
            && !starts_uppercase(name)
        {
            let reason = format!("{kind} name '{name}' should start with an uppercase character");
            report.at_with(position, severity, reason);
        } else if let Some(severity) = self.length_severity(name) {
            report.at_with(position, severity, self.length_reason(kind, name));
        }
    }

    pub fn length_reason(&self, kind: &str, name: &str) -> String {
        let (min, max) = (self.min, self.max);
        format!(
            "{kind} name '{name}' should be between {} and {} characters long",
            min.warning.max(min.error.unwrap_or_default()),
            max.warning.min(max.error.unwrap_or(max.warning)),
        )
    }
}

pub fn symbols_reason(kind: &str, name: &str) -> String {
    format!("{kind} name '{name}' should only contain alphanumeric and other allowed characters")
}

fn is_alphanumeric(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric()
    } else {
        ALPHANUMERIC.as_ref().map_or_else(
            || c.is_alphanumeric(),
            |regex| regex.is_match(c.encode_utf8(&mut [0; 4])),
        )
    }
}

fn starts_uppercase(name: &str) -> bool {
    characters(name)
        .next()
        .is_some_and(|first| first == first.to_uppercase())
}

pub fn starts_as_type_name(name: &str) -> bool {
    let mut characters = characters(name);
    starts_uppercase(name)
        && characters
            .nth(1)
            .is_none_or(|second| second == second.to_lowercase())
}

pub fn without_backticks(name: &str) -> &str {
    name.strip_prefix('`')
        .and_then(|name| name.strip_suffix('`'))
        .unwrap_or(name)
}

pub fn has_modifier(modifiers: DeclModifierListSyntax<'_>, keyword: Keyword) -> bool {
    modifiers
        .iter()
        .any(|modifier| modifier.name().is_keyword(keyword))
}

pub fn is_private(modifiers: DeclModifierListSyntax<'_>) -> bool {
    modifiers.iter().any(|modifier| {
        modifier.detail().is_none()
            && matches!(
                modifier.name().keyword(),
                Some(Keyword::Private | Keyword::Fileprivate)
            )
    })
}

pub fn inherits(clause: Option<InheritanceClauseSyntax<'_>>, name: &str) -> bool {
    clause.is_some_and(|clause| {
        clause.inherited_types().iter().any(|inherited| {
            inherited
                .type_()
                .as_::<IdentifierTypeSyntax<'_>>()
                .is_some_and(|named| named.name().text() == name)
        })
    })
}
