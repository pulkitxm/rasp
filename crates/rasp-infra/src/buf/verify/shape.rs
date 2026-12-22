/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{HashMap, HashSet};

use super::super::MISSING_IMPORT;
use super::super::link::{Found, SymbolKind, Target};
use super::super::option::{OptionUse, Place, allows_alias};
use super::super::path::clean;
use super::super::unit::{Edition, MemberKind, generic_map, integer_of, string_of};
use super::Verifier;
use crate::proto::tree::{Expr, Type as TypeExpr};
use crate::proto::{Keyword, Span, TokenKind};

const OPTION_MESSAGES: [&str; 9] = [
    "FileOptions",
    "MessageOptions",
    "FieldOptions",
    "ExtensionRangeOptions",
    "OneofOptions",
    "EnumOptions",
    "EnumValueOptions",
    "ServiceOptions",
    "MethodOptions",
];

fn import_path(path: &str) -> (Option<String>, Vec<&'static str>) {
    if path.is_empty() {
        return (None, vec!["import path cannot be empty"]);
    }
    let mut problems = Vec::new();
    let slashed = path.replace('\\', "/");
    if slashed != path {
        problems.push("import path cannot use `\\` as a path separator");
    }
    let cleaned = clean(&slashed);
    if cleaned != path {
        problems.push("import path must not contain `.`, `..`, or repeated separators");
    }
    let refused = if cleaned == ".." || cleaned.starts_with("../") {
        Some("import path must not refer to parent directory")
    } else if cleaned == "." {
        Some("import path must not refer to current directory")
    } else if cleaned.starts_with('/') {
        Some("import path must be relative")
    } else {
        None
    };
    problems.extend(refused);
    (refused.is_none().then_some(cleaned), problems)
}

fn naive_words(name: &str, upper_first: bool, lower_rest: bool) -> String {
    let mut output = String::with_capacity(name.len());
    for (word, part) in name.split('_').enumerate() {
        for (at, c) in part.chars().enumerate() {
            if at == 0 && (word > 0 || upper_first) {
                output.extend(c.to_uppercase());
            } else if lower_rest {
                output.extend(c.to_lowercase());
            } else {
                output.push(c);
            }
        }
    }
    output
}

fn trim_enum_prefix<'n>(name: &'n str, prefix: &str) -> &'n str {
    let mut wanted = prefix.chars().filter(|c| *c != '_');
    for (at, c) in name.char_indices() {
        if c == '_' {
            continue;
        }
        let Some(expected) = wanted.next() else {
            let rest = name.get(at..).unwrap_or_default().trim_start_matches('_');
            return if rest.is_empty() { name } else { rest };
        };
        if !c.to_lowercase().eq(expected.to_lowercase()) {
            return name;
        }
    }
    name
}

fn is_map_key(keyword: Keyword) -> bool {
    !matches!(keyword, Keyword::Float | Keyword::Double | Keyword::Bytes)
}

impl Verifier<'_, '_> {
    pub(super) fn imports(&mut self) {
        let unit = self.unit;
        let tokens = self.tokens();
        let mut seen = HashSet::new();
        for (import, target) in unit.imports.iter().zip(&self.linked.targets) {
            let Some(literal) = &import.decl.path else {
                continue;
            };
            if string_of(tokens, literal).is_none() {
                continue;
            }
            let (path, problems) = import_path(&import.path);
            for problem in problems {
                self.issue(literal.span(tokens), problem);
            }
            let Some(path) = path else { continue };
            let span = import.decl.span(tokens);
            if *target == Target::Missing {
                self.issue(span, MISSING_IMPORT);
            } else if !seen.insert(path) {
                self.issue(span, "file imported multiple times");
            }
        }
    }

    pub(super) fn types(&mut self) {
        let unit = self.unit;
        let tokens = self.tokens();
        for (at, ty) in unit.types.iter().enumerate() {
            if ty.map_field.is_some() {
                continue;
            }
            if ty.is_enum {
                self.enumeration(at);
            } else {
                self.json_names(at);
            }
        }
        for (at, oneof) in unit.oneofs.iter().enumerate() {
            if !unit.members.iter().any(|member| member.oneof == Some(at)) {
                let span = oneof.def.span(tokens);
                self.issue(span, "oneof must define at least one member");
            }
        }
        for (at, _) in unit.members.iter().enumerate() {
            self.member(at);
        }
        for (extend, found) in unit.extends.iter().zip(&self.linked.extended) {
            if extend.members.is_empty() {
                let text = "message extension block must declare at least one message extension";
                self.issue(extend.def.span(tokens), text);
            }
            let builtin = matches!(found, Found::Symbol(symbol)
                if self
                    .program
                    .full_name(*symbol)
                    .strip_prefix("google.protobuf.")
                    .is_some_and(|name| OPTION_MESSAGES.contains(&name)));
            if unit.edition == Edition::Proto3 && !builtin && *found != Found::Unknown {
                let name = self
                    .describe(*found)
                    .unwrap_or_else(|| "message type ``".to_owned());
                let span = extend.def.ty.as_ref().map(|ty| ty.span(tokens));
                let span = span.unwrap_or_else(|| extend.def.span(tokens));
                let text = format!("expected built-in options message, found {name}");
                self.issue(span, text);
            }
        }
    }

    pub(super) fn early_types(&mut self) {
        let unit = self.unit;
        let tokens = self.tokens();
        for (member, found) in unit.members.iter().zip(&self.linked.members) {
            let Some(ty) = member.def.and_then(|def| def.ty.as_ref()) else {
                continue;
            };
            if member.kind == MemberKind::EnumValue {
                continue;
            }
            let Some(map) = generic_map(ty) else {
                self.reference(ty, *found);
                continue;
            };
            if member.kind == MemberKind::Extension {
                self.issue(ty.span(tokens), "unsupported map-typed extension");
            }
            let entry = self.entry_types(member.entry);
            for (index, (item, found)) in map.args.types.iter().zip(entry).enumerate() {
                self.reference(&item.value, found);
                let allowed = matches!(found, Found::Scalar(keyword) if is_map_key(keyword));
                if index == 0
                    && !allowed
                    && let Some(name) = self.describe(found)
                {
                    let text = format!("expected map key type, found {name}");
                    self.issue(item.value.without_prefixes().span(tokens), text);
                }
            }
        }
    }

    fn entry_types(&self, entry: Option<usize>) -> Vec<Found> {
        let entry = entry.and_then(|entry| self.unit.types.get(entry));
        entry
            .into_iter()
            .flat_map(|entry| &entry.members)
            .filter_map(|at| self.linked.members.get(*at).copied())
            .collect()
    }

    fn member(&mut self, at: usize) {
        let unit = self.unit;
        let tokens = self.tokens();
        let (Some(member), Some(found)) = (unit.members.get(at), self.linked.members.get(at))
        else {
            return;
        };
        if member.kind == MemberKind::EnumValue {
            return;
        }
        let Some(ty) = member.def.and_then(|def| def.ty.as_ref()) else {
            return;
        };
        if let Some(map) = generic_map(ty) {
            if unit.edition == Edition::Proto3
                && let Some(value) = map.args.types.get(1)
                && let Some(found) = self.entry_types(member.entry).get(1)
            {
                self.closed_enum(&value.value, *found, true);
            }
            return;
        }
        if member.kind == MemberKind::Extension {
            self.extension_member(at, &member.name, ty);
        }
        let repeated = ty
            .prefixes()
            .any(|prefix| tokens.is(prefix, Keyword::Repeated));
        if unit.edition == Edition::Proto3 {
            self.closed_enum(ty, *found, true);
        } else if member.oneof.is_none()
            && member.kind == MemberKind::Field
            && !repeated
            && self.features.is_implicit(unit, at)
        {
            self.closed_enum(ty, *found, false);
        }
    }

    fn extension_member(&mut self, at: usize, name: &str, ty: &TypeExpr) {
        let tokens = self.tokens();
        if let Some(option) = self.option_of(Place::Member(at), "json_name")
            && let Some(written) = option.value.and_then(|value| string_of(tokens, value))
            && written != naive_words(name, false, false)
        {
            let span = self.option_span(option);
            self.issue(span, "message extension cannot specify `json_name`");
        }
        let label = ty
            .prefixes()
            .find(|prefix| tokens.is(*prefix, Keyword::Required));
        if let Some(label) = label {
            self.issue(tokens.span(label), "message extension cannot be required");
        }
    }

    fn reference(&mut self, ty: &TypeExpr, found: Found) {
        if let Found::Symbol(symbol) = found
            && self
                .type_at(symbol)
                .is_some_and(|found| found.map_field.is_some())
        {
            let span = ty.without_prefixes().span(self.tokens());
            self.issue(span, "use of synthetic map entry type");
        }
    }

    fn closed_enum(&mut self, ty: &TypeExpr, found: Found, proto3: bool) {
        let Found::Symbol(symbol) = found else { return };
        if symbol.kind != SymbolKind::Enum {
            return;
        }
        let (Some(unit), Some(Some(linked))) = (
            self.program.units.get(symbol.unit),
            self.links.get(symbol.unit),
        ) else {
            return;
        };
        let features = super::Features::new(unit, &linked.options);
        if !features.is_closed(unit, symbol.at) {
            return;
        }
        let name = self.program.full_name(symbol);
        let place = if proto3 {
            "a \"proto3\" message"
        } else {
            "an implicit-presence field"
        };
        let text = format!("closed enum `{name}` cannot be used in {place}");
        self.issue(ty.without_prefixes().span(self.tokens()), text);
    }

    fn enumeration(&mut self, at: usize) {
        let unit = self.unit;
        let tokens = self.tokens();
        let Some(ty) = unit.types.get(at) else { return };
        let values: Vec<_> = ty
            .members
            .iter()
            .filter_map(|member| unit.members.get(*member))
            .collect();
        let numbers: Vec<i128> = values
            .iter()
            .map(|member| {
                let value = member.def.and_then(|def| def.value.as_ref());
                value
                    .and_then(|value| integer_of(tokens, value))
                    .unwrap_or_default()
            })
            .collect();
        let Some(first) = values.first() else {
            let text = "enum type must define at least one value";
            self.issue(ty.def.span(tokens), text);
            return;
        };
        if allows_alias(tokens, &self.linked.options, at) {
            let unique: HashSet<i128> = numbers.iter().copied().collect();
            if unique.len() == numbers.len()
                && let Some(option) = self.option_of(Place::Type(at), "allow_alias")
            {
                let span = self.option_span(option);
                self.issue(
                    span,
                    "`allow_alias` requires at least one aliasing enum value",
                );
            }
        }
        if numbers.first().is_some_and(|number| *number != 0)
            && !self.features.is_closed(unit, at)
            && let Some(value) = first.def.and_then(|def| def.value.as_ref())
        {
            self.issue(value.span(tokens), "first value of open enum must be zero");
        }
        if !self.features.is_json_strict(unit, at) {
            return;
        }
        let mut names: HashMap<String, i128> = HashMap::new();
        for (value, number) in values.iter().zip(numbers) {
            let name = naive_words(trim_enum_prefix(&value.name, &ty.name), true, true);
            let Some(previous) = names.get(&name) else {
                names.insert(name, number);
                continue;
            };
            if *previous != number
                && let Some(name) = value.def.and_then(|def| def.name)
            {
                let ty = &ty.name;
                let text = format!("enum values have the same name with the `{ty}` prefix removed");
                self.issue(name.span(tokens), text);
            }
        }
    }

    fn option_of(&self, place: Place, name: &str) -> Option<&'_ OptionUse<'_>> {
        let tokens = self.tokens();
        self.linked.options.iter().find(|option| {
            option.place == place
                && option
                    .path
                    .ident(tokens)
                    .is_some_and(|ident| tokens.text(ident) == name)
        })
    }

    pub(super) fn option_span(&self, option: &OptionUse<'_>) -> Span {
        let tokens = self.tokens();
        let path = option.path.span(tokens);
        option
            .value
            .map_or(path, |value| path.join(value.span(tokens)))
    }

    fn json_names(&mut self, at: usize) {
        let unit = self.unit;
        let tokens = self.tokens();
        let Some(ty) = unit.types.get(at) else { return };
        let strict = match unit.edition {
            Edition::Proto2 => false,
            Edition::Proto3 => true,
            _ => self.features.is_json_strict(unit, at),
        };
        let custom: HashMap<usize, (String, Span)> = ty
            .members
            .iter()
            .filter_map(|member| {
                let option = self.option_of(Place::Member(*member), "json_name")?;
                let value = option.value?;
                Some((*member, (string_of(tokens, value)?, value.span(tokens))))
            })
            .collect();
        let name_span = |at: usize| {
            let name = unit.members.get(at)?.def?.name?;
            Some(name.span(tokens))
        };
        let number = |at: usize| {
            let value = unit.members.get(at)?.def?.value.as_ref()?;
            integer_of(tokens, value)
        };
        let noun = |at: usize| match self.linked.members.get(at) {
            Some(Found::Missing) => "enum values",
            _ => "message fields",
        };
        let mut found = Vec::new();
        let mut names: HashMap<String, usize> = HashMap::new();
        for member in &ty.members {
            let Some(field) = unit.members.get(*member) else {
                continue;
            };
            let previous = *names
                .entry(naive_words(&field.name, false, false))
                .or_insert(*member);
            if previous == *member || number(previous) == number(*member) || !strict {
                continue;
            }
            let either = custom.contains_key(member) || custom.contains_key(&previous);
            let what = if either { "(default) " } else { "" };
            if let Some(span) = name_span(*member) {
                let noun = noun(previous);
                found.push((span, format!("{noun} have the same {what}JSON name")));
            }
        }
        names.clear();
        for member in &ty.members {
            let Some(field) = unit.members.get(*member) else {
                continue;
            };
            let own = custom.get(member);
            let name = own.map_or_else(
                || naive_words(&field.name, false, false),
                |(name, _)| name.clone(),
            );
            let previous = *names.entry(name).or_insert(*member);
            if previous == *member || (own.is_none() && !custom.contains_key(&previous)) {
                continue;
            }
            let span = own.map(|(_, span)| *span).or_else(|| name_span(*member));
            if let Some(span) = span {
                let noun = noun(previous);
                found.push((span, format!("{noun} have the same JSON name")));
            }
        }
        for (span, text) in found {
            self.issue(span, text);
        }
    }

    pub(super) fn reserved_name(&self, expr: &Expr) -> Option<String> {
        let tokens = self.tokens();
        match expr {
            Expr::Path(path) => Some(tokens.text(path.ident(tokens)?).to_owned()),
            Expr::Literal(token) if tokens.kind(*token) == TokenKind::String => {
                string_of(tokens, expr)
            }
            _ => None,
        }
    }
}
