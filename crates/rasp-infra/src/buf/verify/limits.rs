/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, HashMap, HashSet};

use super::super::eval::{Aim, Item, Life, Mark, Message, Slot};
use super::super::features::Feature;
use super::super::link::{Found, Symbol, SymbolKind};
use super::super::option::Place;
use super::super::unit::{Edition, MemberKind};
use super::Verifier;
use super::ranges::{Numbers, Tags, is_set, tags};
use crate::limit;
use crate::proto::tree::Type as TypeExpr;
use crate::proto::{Keyword, Span};

const DESCRIPTOR: &str = "google/protobuf/descriptor.proto";
const LITE: i128 = 3;

#[derive(Default)]
struct Seen {
    numbers: HashSet<i128>,
    missing: bool,
}

fn bool_of(slot: Option<&Slot>) -> bool {
    matches!(
        slot.and_then(|slot| slot.items.first()),
        Some(Item::Bool(true))
    )
}

fn number_of(slot: Option<&Slot>) -> Option<i128> {
    match slot?.items.first()? {
        Item::Int(number) | Item::Enum(number) => Some(*number),
        _ => None,
    }
}

fn text_of(slot: Option<&Slot>) -> Option<String> {
    match slot?.items.first()? {
        Item::Text(text) => Some(String::from_utf8_lossy(text).into_owned()),
        _ => None,
    }
}

fn first_mark(slot: &Slot) -> Option<Mark> {
    slot.marks.first().copied()
}

fn is_wide(keyword: Keyword) -> bool {
    matches!(
        keyword,
        Keyword::Int64 | Keyword::Uint64 | Keyword::Sint64 | Keyword::Fixed64 | Keyword::Sfixed64
    )
}

fn is_text(keyword: Keyword) -> bool {
    matches!(keyword, Keyword::String | Keyword::Bytes)
}

impl<'v> Verifier<'v, '_> {
    fn slot(&self, message: Option<&'v Message>, name: &str) -> Option<&'v Slot> {
        message?.slots.iter().find(|slot| {
            let member = self.program.member(slot.member);
            slot.member.kind == SymbolKind::Field
                && member.is_some_and(|member| member.name == name)
        })
    }

    fn options(&self, unit: usize, place: Place) -> Option<&'v Message> {
        self.evaluated.get(unit)?.as_ref()?.values.get(&place)
    }

    pub(super) fn limits_of_options(&mut self) {
        self.file_options();
        let unit = self.unit;
        for at in 0..unit.types.len() {
            self.message_set(at);
        }
        for at in 0..unit.members.len() {
            if limit::step() {
                return;
            }
            self.member_options(at);
        }
        let Some(Some(own)) = self.evaluated.get(self.at) else {
            return;
        };
        for (place, options) in &own.values {
            let aim = match place {
                Place::File => Some(Aim::File),
                Place::Type(at) if unit.types.get(*at).is_some_and(|ty| ty.is_enum) => {
                    Some(Aim::Enum)
                }
                Place::Type(_) => Some(Aim::Message),
                Place::Member(at) => Some(match unit.members.get(*at).map(|member| member.kind) {
                    Some(MemberKind::EnumValue) => Aim::EnumValue,
                    _ => Aim::Field,
                }),
                Place::Oneof(_) => Some(Aim::Oneof),
                Place::Range(..) | Place::Service(_) | Place::Method(_) => None,
            };
            if let Some(aim) = aim {
                self.targets(options, aim, 0);
            }
            self.lives(options, false, 0);
        }
    }

    fn facts(&self, member: Symbol) -> Option<super::super::eval::Facts> {
        let evaluated = self.evaluated.get(member.unit)?.as_ref()?;
        evaluated.facts.get(&member.at).copied()
    }

    fn targets(&mut self, message: &'v Message, aim: Aim, depth: usize) {
        if depth > 32 {
            return;
        }
        for slot in &message.slots {
            if self
                .facts(slot.member)
                .is_some_and(|facts| !facts.allows(aim))
            {
                if let (Some(mark), Some(member)) =
                    (first_mark(slot), self.program.member(slot.member))
                {
                    let text = format!("unsupported option target for `{}`", member.name);
                    self.issue(mark.name, text);
                }
                continue;
            }
            if let [Item::Message(inner)] = slot.items.as_slice()
                && !self.program.is_repeated(slot.member)
            {
                self.targets(inner, aim, depth + 1);
            }
        }
    }

    fn life(&mut self, symbol: Symbol, span: Span) {
        let Some(facts) = self.facts(symbol) else {
            return;
        };
        let edition = self.unit.edition;
        if !matches!(facts.life(edition.number()), Life::Fine)
            && let Some(member) = self.program.member(symbol)
        {
            let text = format!("`{}` is not supported in {}", member.name, edition.name());
            self.issue(span, text);
        }
    }

    fn lives(&mut self, message: &'v Message, features: bool, depth: usize) {
        if depth > 32 {
            return;
        }
        for slot in &message.slots {
            self.unicode(slot);
            let Some(mark) = first_mark(slot) else {
                continue;
            };
            let element = self.element(slot.member);
            let ty = match element {
                Found::Symbol(ty) => Some(ty),
                _ => None,
            };
            let name = self.program.full_name(slot.member);
            let is_features = features
                || ty.is_some_and(|ty| self.program.full_name(ty) == "google.protobuf.FeatureSet");
            let is_message = ty.is_some_and(|ty| ty.kind == SymbolKind::Message);
            if name != "google.protobuf.FileOptions.java_multiple_files"
                && !(is_features && is_message)
            {
                let sentinel = features
                    && slot.member.kind == SymbolKind::Field
                    && name.starts_with("google.protobuf.FeatureSet.")
                    && slot.items.first() == Some(&Item::Enum(0));
                if sentinel && let Some(member) = self.program.member(slot.member) {
                    let name = &member.name;
                    let text = format!("feature field `{name}` must resolve to a known value");
                    self.issue(mark.value, text);
                    continue;
                }
                self.life(slot.member, mark.key);
                if let Some(ty) = ty.filter(|ty| ty.kind == SymbolKind::Enum) {
                    self.enum_lives(slot, ty);
                }
            }
            for item in &slot.items {
                if let Item::Message(inner) = item {
                    self.lives(inner, is_features, depth + 1);
                }
            }
        }
    }

    fn enum_lives(&mut self, slot: &Slot, ty: Symbol) {
        let Some(unit) = self.program.units.get(ty.unit) else {
            return;
        };
        let held = self.held(ty, unit, Numbers::Enum);
        for (item, mark) in slot.items.iter().zip(&slot.marks) {
            let Item::Enum(number) = item else { continue };
            if let Some(at) = held.fields.get(number) {
                let value = Symbol {
                    kind: SymbolKind::EnumValue,
                    unit: ty.unit,
                    at: *at,
                };
                self.life(value, mark.value);
            }
        }
    }

    fn file_options(&mut self) {
        let unit = self.unit;
        let edition = unit.edition;
        let options = self.options(self.at, Place::File);
        if edition >= Edition::Edition2023
            && let Some(slot) = self.slot(options, "java_string_check_utf8")
            && let Some(mark) = first_mark(slot)
        {
            let text = "cannot set `java_string_check_utf8` in editions mode";
            self.issue(mark.key, text);
        }
        if edition >= Edition::Edition2024
            && let Some(slot) = self.slot(options, "java_multiple_files")
            && let Some(mark) = first_mark(slot)
        {
            let name = edition.name();
            let text = format!("`java_multiple_files` is not supported in {name}");
            self.issue(mark.key, text);
        }
        if number_of(self.slot(options, "optimize_for")) != Some(LITE) {
            for (import, target) in unit.imports.iter().zip(&self.linked.targets) {
                let super::super::link::Target::Unit(target) = target else {
                    continue;
                };
                let theirs = self.options(*target, Place::File);
                if number_of(self.slot(theirs, "optimize_for")) == Some(LITE)
                    && let Some(path) = &import.decl.path
                {
                    let text = "`LITE_RUNTIME` file imported in non-`LITE_RUNTIME` file";
                    self.issue(path.span(self.tokens()), text);
                }
            }
        }
        if let Some(slot) = self.slot(options, "features")
            && let Some(Item::Message(features)) = slot.items.first()
            && let Some(presence) = self.slot(Some(features), "field_presence")
            && presence.items.first() == Some(&Item::Enum(3))
            && let Some(mark) = first_mark(presence)
        {
            self.issue(mark.value, "cannot set `LEGACY_REQUIRED` at the file level");
        }
    }

    fn message_set(&mut self, at: usize) {
        let unit = self.unit;
        let tokens = self.tokens();
        let Some(ty) = unit.types.get(at).filter(|ty| !ty.is_enum) else {
            return;
        };
        self.declarations(at);
        if !is_set(unit, &self.linked.options, at) {
            return;
        }
        let options = self.options(self.at, Place::Type(at));
        let slot = self.slot(options, "message_set_wire_format");
        let Some(mark) = slot.and_then(first_mark) else {
            return;
        };
        if unit.edition == Edition::Proto3 {
            self.issue(mark.key, "message set type are not supported");
            return;
        }
        let name = &ty.full_name;
        let text = format!("field declared in message set type `{name}`");
        let fields = ty
            .members
            .iter()
            .filter_map(|at| unit.members.get(*at)?.def);
        let oneofs = ty
            .oneofs
            .iter()
            .filter_map(|at| Some(unit.oneofs.get(*at)?.def));
        for def in fields.chain(oneofs) {
            self.issue(def.span(tokens), text.clone());
        }
        if !tags(unit, at, Numbers::Set)
            .iter()
            .any(|tags| tags.extensions)
        {
            let text = format!("message set type `{name}` declares no extension ranges");
            self.issue(mark.key, text);
        }
    }

    fn constraint(&mut self, wanted: &str, member: usize, ty: &TypeExpr) {
        let symbol = Symbol {
            kind: SymbolKind::Field,
            unit: self.at,
            at: member,
        };
        let found = match self.unit.members.get(member) {
            Some(member) if member.entry.is_some() => {
                let entry = member.entry.and_then(|at| self.unit.types.get(at));
                entry.map(|entry| format!("map entry type `{}`", entry.full_name))
            }
            _ => match self.element(symbol) {
                Found::Missing => Some("message type ``".to_owned()),
                element => self.describe(element),
            },
        };
        if let Some(found) = found {
            let text = format!("expected {wanted}, found {found}");
            self.issue(ty.without_prefixes().span(self.tokens()), text);
        }
    }

    fn member_options(&mut self, at: usize) {
        let unit = self.unit;
        let tokens = self.tokens();
        let Some(member) = unit.members.get(at) else {
            return;
        };
        if member.kind == MemberKind::EnumValue {
            return;
        }
        let Some(def) = member.def else { return };
        let Some(ty) = &def.ty else { return };
        if member.kind == MemberKind::Extension && member.entry.is_none() {
            self.extension(at);
        }
        let Some(options) = self.options(self.at, Place::Member(at)) else {
            return;
        };
        let symbol = Symbol {
            kind: SymbolKind::Field,
            unit: self.at,
            at,
        };
        let repeated = self.program.is_repeated(symbol);
        let element = if member.entry.is_some() {
            Found::Symbol(symbol)
        } else {
            self.element(symbol)
        };
        if matches!(element, Found::Missing | Found::Unknown) {
            return;
        }
        let is_message = member.entry.is_some()
            || matches!(element, Found::Symbol(ty) if ty.kind == SymbolKind::Message);
        self.packed(options, at, ty, repeated);
        self.ctype(options, at, ty, element);
        for name in ["lazy", "unverified_lazy"] {
            if !bool_of(self.slot(Some(options), name)) {
                continue;
            }
            if !is_message {
                self.constraint("message type", at, ty);
            }
            if self.features.is_delimited(unit, at) {
                self.issue(def.span(tokens), "expected length-prefixed field");
            }
        }
        if number_of(self.slot(Some(options), "jstype")).is_some_and(|kind| kind != 0)
            && !matches!(element, Found::Scalar(keyword) if is_wide(keyword))
        {
            self.constraint("64-bit integer type", at, ty);
        }
        if self
            .features
            .own(Place::Member(at), Feature::Utf8)
            .is_some()
            && element != Found::Scalar(Keyword::String)
            && !self.has_string_entry(member.entry)
        {
            self.constraint("`string`", at, ty);
        }
        if self
            .features
            .own(Place::Member(at), Feature::Encoding)
            .is_some()
            && (!is_message || member.entry.is_some())
        {
            self.constraint("message type", at, ty);
        }
        if let Some(presence) = self.features.own(Place::Member(at), Feature::Presence) {
            if repeated {
                let what = if member.entry.is_some() {
                    "map"
                } else {
                    "repeated"
                };
                let text = format!("expected singular field, found {what} field");
                self.issue(ty.span(tokens), text);
            } else if member.oneof.is_some() {
                let text = "expected singular field, found oneof member";
                self.issue(def.span(tokens), text);
            } else if member.kind == MemberKind::Extension {
                let text = "expected singular field, found extension";
                self.issue(def.span(tokens), text);
            }
            if presence == "IMPLICIT" && is_message {
                self.constraint("message type", at, ty);
            }
        }
    }

    fn has_string_entry(&self, entry: Option<usize>) -> bool {
        let entry = entry.and_then(|entry| self.unit.types.get(entry));
        entry
            .into_iter()
            .flat_map(|entry| &entry.members)
            .any(|at| self.linked.members.get(*at) == Some(&Found::Scalar(Keyword::String)))
    }

    fn packed(&mut self, options: &'v Message, at: usize, ty: &TypeExpr, repeated: bool) {
        let feature = self.features.own(Place::Member(at), Feature::Packed);
        let mut uses = Vec::new();
        if let Some(slot) = self.slot(Some(options), "packed")
            && let Some(mark) = first_mark(slot)
        {
            if self.unit.edition >= Edition::Edition2023 {
                let name = self.unit.edition.name();
                self.issue(mark.key, format!("`packed` is not supported in {name}"));
            } else if bool_of(Some(slot)) {
                uses.push(true);
            }
        }
        uses.extend(feature.map(|value| value == "PACKED"));
        let element = self.linked.members.get(at).copied();
        let packable = match element {
            Some(Found::Scalar(keyword)) => !is_text(keyword),
            Some(Found::Symbol(ty)) => ty.kind == SymbolKind::Enum,
            _ => false,
        };
        for packed in uses {
            if !repeated {
                let text = "expected repeated field, found singular field";
                self.issue(ty.span(self.tokens()), text);
            } else if packed && !packable {
                self.constraint("packable type", at, ty);
            }
        }
    }

    fn ctype(&mut self, options: &'v Message, at: usize, ty: &TypeExpr, element: Found) {
        let edition = self.unit.edition;
        let Some(slot) = self.slot(Some(options), "ctype") else {
            return;
        };
        let Some(mark) = first_mark(slot) else { return };
        if edition > Edition::Edition2023 {
            let text = format!("`ctype` is not supported in {}", edition.name());
            self.issue(mark.key, text);
        } else if edition == Edition::Edition2023 {
            let member = self.unit.members.get(at);
            let extension = member.filter(|member| member.kind == MemberKind::Extension);
            if !matches!(element, Found::Scalar(keyword) if is_text(keyword)) {
                self.constraint("`string` or `bytes`", at, ty);
            } else if number_of(Some(slot)) == Some(1)
                && let Some(def) = extension.and_then(|member| member.def)
            {
                let text = "cannot use `CORD` on an extension field";
                self.issue(def.span(self.tokens()), text);
            }
        }
    }

    fn extension(&mut self, at: usize) {
        let tokens = self.tokens();
        let symbol = Symbol {
            kind: SymbolKind::Extension,
            unit: self.at,
            at,
        };
        let Some(owner) = super::super::eval::container(self.links, self.program, symbol) else {
            return;
        };
        let (Some(unit), Some(Some(linked))) = (
            self.program.units.get(owner.unit),
            self.links.get(owner.unit),
        ) else {
            return;
        };
        let Some(def) = self.unit.members.get(at).and_then(|member| member.def) else {
            return;
        };
        let Some(ty) = &def.ty else { return };
        let set = is_set(unit, &linked.options, owner.at);
        if set {
            let label = ty
                .prefixes()
                .find(|prefix| tokens.is(*prefix, Keyword::Repeated));
            if let Some(label) = label {
                self.issue(tokens.span(label), "repeated message set extension");
            }
            if matches!(
                self.element(symbol),
                Found::Scalar(_)
                    | Found::Symbol(Symbol {
                        kind: SymbolKind::Enum,
                        ..
                    })
            ) {
                let span = ty.without_prefixes().span(tokens);
                self.issue(span, "non-message message set extension");
            }
        }
        let kind = if set { Numbers::Set } else { Numbers::Field };
        let Some(number) = def
            .value
            .as_ref()
            .and_then(|value| super::super::unit::integer_of(tokens, value))
        else {
            return;
        };
        let held = self.held(owner, unit, kind);
        if !held.extends(number) {
            return;
        }
        let mut tags = held.tags.iter().filter(|tags| tags.extensions);
        if let Some(tags) = tags.find(|tags| (tags.first..=tags.last).contains(&number)) {
            self.declared(symbol, number, owner, tags);
        }
    }

    fn declared(&mut self, member: Symbol, number: i128, owner: Symbol, tags: &Tags) {
        let tokens = self.tokens();
        let options = self.options(owner.unit, Place::Range(owner.at, tags.decl));
        let Some(def) = self.program.member(member).and_then(|member| member.def) else {
            return;
        };
        let (Some(ty), Some(value), Some(name)) = (&def.ty, &def.value, def.name) else {
            return;
        };
        let declarations = self.slot(options, "declaration");
        let key = (owner, tags.decl);
        if !self.declared.contains_key(&key) {
            let mut numbers = HashMap::new();
            for item in declarations.iter().flat_map(|slot| &slot.items) {
                if let Item::Message(message) = item
                    && let Some(number) = number_of(self.slot(Some(message), "number"))
                {
                    numbers.entry(number).or_insert(message);
                }
            }
            self.declared.insert(key, numbers);
        }
        let numbers = self.declared.get(&key);
        let found = numbers.and_then(|numbers| numbers.get(&number).copied());
        let full_name = self.program.full_name(member);
        let Some(declaration) = found else {
            let verification = number_of(self.slot(options, "verification"));
            if declarations.is_some() || verification == Some(0) {
                let text = format!("missing extension declaration for `{full_name}`");
                self.issue(value.span(tokens), text);
            }
            return;
        };
        if bool_of(self.slot(Some(declaration), "reserved")) {
            self.issue(value.span(tokens), "use of reserved extension number");
        }
        let wanted = text_of(self.slot(Some(declaration), "full_name"));
        if wanted.is_some_and(|wanted| wanted.strip_prefix('.').unwrap_or(&wanted) != full_name) {
            self.issue(name.span(tokens), "unexpected message extension name");
        }
        let Some(wanted) = text_of(self.slot(Some(declaration), "type")) else {
            return;
        };
        let element = self.element(member);
        if element == Found::Unknown {
            return;
        }
        let same = match Keyword::from_word(&wanted) {
            Some(keyword) if super::super::locate::is_scalar(keyword) => {
                element == Found::Scalar(keyword)
            }
            _ => {
                let wanted = wanted.strip_prefix('.').unwrap_or(&wanted);
                matches!(element, Found::Symbol(ty) if self.program.full_name(ty) == wanted)
            }
        };
        let repeated = bool_of(self.slot(Some(declaration), "repeated"));
        if !same || repeated != self.program.is_repeated(member) {
            self.issue(ty.span(tokens), "mismatched types");
        }
    }

    fn declarations(&mut self, at: usize) {
        let unit = self.unit;
        if unit.path == DESCRIPTOR {
            return;
        }
        let tags: Vec<Tags> = tags(unit, at, Numbers::Set)
            .into_iter()
            .filter(|tags| tags.extensions)
            .collect();
        let mut decls: BTreeMap<usize, Vec<Tags>> = BTreeMap::new();
        for tags in tags {
            decls.entry(tags.decl).or_default().push(tags);
        }
        let mut names = HashSet::new();
        for (decl, ranges) in decls {
            let options = self.options(self.at, Place::Range(at, decl));
            if options.is_none() {
                continue;
            }
            self.range_declarations(options, &ranges, &mut names);
        }
    }

    fn range_declarations(
        &mut self,
        options: Option<&'v Message>,
        ranges: &[Tags],
        names: &mut HashSet<String>,
    ) {
        let declarations = self.slot(options, "declaration");
        if let Some(verification) = self.slot(options, "verification")
            && let Some(mark) = first_mark(verification)
        {
            match (
                number_of(Some(verification)),
                declarations.and_then(first_mark),
            ) {
                (Some(0), None) => {
                    let text = "extension range requires declarations, but does not define any";
                    self.issue(mark.value, text);
                }
                (Some(1), Some(mark)) => {
                    let text = "unverified extension range defines declarations";
                    self.issue(mark.whole, text);
                }
                _ => {}
            }
        }
        let Some(declarations) = declarations else {
            return;
        };
        if ranges.len() > 1
            && let Some(mark) = first_mark(declarations)
        {
            let text = "multi-range `extensions` with extension declarations";
            self.issue(mark.key, text);
        }
        let mut seen = Seen::default();
        for (item, mark) in declarations.items.iter().zip(&declarations.marks) {
            let Item::Message(message) = item else {
                continue;
            };
            self.declaration(message, mark.value, ranges, &mut seen, names);
        }
    }

    fn declaration(
        &mut self,
        message: &'v Message,
        span: Span,
        ranges: &[Tags],
        seen: &mut Seen,
        names: &mut HashSet<String>,
    ) {
        let message = Some(message);
        let number = self.slot(message, "number");
        if let (Some(value), Some(mark)) = (number_of(number), number.and_then(first_mark)) {
            if !seen.numbers.insert(value) {
                let text =
                    format!("extension declaration number {value} is declared multiple times");
                self.issue(mark.value, text);
            }
            if !ranges
                .iter()
                .any(|tags| (tags.first..=tags.last).contains(&value))
            {
                self.issue(mark.value, "out-of-range `number` in extension declaration");
            }
        } else {
            self.issue(span, "extension declaration must specify `number`");
            seen.missing = true;
        }
        let name = self.slot(message, "full_name");
        let ty = self.slot(message, "type");
        if bool_of(self.slot(message, "reserved")) && name.is_none() && ty.is_none() {
            return;
        }
        if name.is_some() {
            self.declared_path(name, "full_name", "fully-qualified name");
        } else if !seen.missing {
            self.issue(span, "extension declaration must specify `full_name`");
            seen.missing = true;
        }
        let scalar = text_of(ty)
            .and_then(|name| Keyword::from_word(&name))
            .is_some_and(super::super::locate::is_scalar);
        if ty.is_some() && !scalar {
            self.declared_path(ty, "type", "predeclared type or fully-qualified name");
        } else if ty.is_none() && !seen.missing {
            self.issue(span, "extension declaration must specify `type`");
            seen.missing = true;
        }
        if let (Some(text), Some(mark), Some(_)) = (text_of(name), name.and_then(first_mark), ty) {
            if names.contains(&text) {
                let text = format!("extension name `{text}` is declared multiple times");
                self.issue(mark.value, text);
            }
            names.insert(text);
        }
    }

    fn declared_path(&mut self, slot: Option<&'v Slot>, field: &str, wanted: &str) {
        let (Some(text), Some(mark)) = (text_of(slot), slot.and_then(first_mark)) else {
            return;
        };
        let is_name = |part: &str| {
            part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        let relative = text.strip_prefix('.').unwrap_or(&text);
        if !relative.split('.').all(is_name) {
            let text = format!("expected {wanted} in `Declaration.{field}`");
            self.issue(mark.value, text);
        } else if !text.starts_with('.') {
            self.issue(
                mark.value,
                format!("relative name in `Declaration.{field}`"),
            );
        }
    }

    pub(super) fn element(&self, member: Symbol) -> Found {
        let linked = self.links.get(member.unit).and_then(Option::as_ref);
        linked
            .and_then(|linked| linked.members.get(member.at))
            .copied()
            .unwrap_or(Found::Unknown)
    }
}
