/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod lengths;
mod names;
mod numbers;
mod pattern;
mod rules;
mod spots;
mod subject;
mod types;

use super::{Analysis, Checker, Hit};
use crate::buf::eval::{Evaluated, Item, Message};
use crate::buf::lines::Range;
use crate::buf::link::{Found, Program, Symbol, SymbolKind};
use crate::buf::locate::extend;
use crate::buf::names::{last_name, quote};
use crate::buf::option::Place;
use crate::buf::suppress::{has_mark, is_ignored};
use crate::buf::unit::MemberKind;

use lengths::{bytes, constant, ordered, strings};
use names::{CEL, FIELD, MESSAGE, ONEOF, PREDEFINED};
use numbers::{Bounds, Kind};
use rules::{Rules, number_of};
use spots::Spots;
use subject::{FIELD_OPTION, Mishap, Report, Subject};
use types::{Shape, Slot};

const PREDEFINED_OPTION: i32 = 1160;
const ALWAYS: i128 = 3;
const IF_ZERO: i128 = 1;
const RULE: &str = "PROTOVALIDATE";
const REPEATED_RULES: i32 = 18;
const MAP_RULES: i32 = 19;

struct Validator<'v, 'a> {
    program: &'v Program<'a>,
    report: Report,
}

struct Expressions<'e> {
    route: &'e [i32],
    root: i32,
    spots: &'e Spots,
    lower: String,
    upper: String,
    name: String,
}

fn extension<'m>(program: &Program<'_>, options: &'m Message, number: i32) -> Option<&'m Message> {
    options.slots.iter().find_map(|slot| {
        let found = slot.member.kind == SymbolKind::Extension
            && number_of(program, slot.member) == Some(number);
        match slot.items.first() {
            Some(Item::Message(message)) if found => Some(message),
            _ => None,
        }
    })
}

impl Validator<'_, '_> {
    fn push(&mut self, spots: &Spots, route: &[i32], message: String) {
        let mishap = Mishap::new(spots.find(route), message);
        self.report.mishaps.push(mishap);
    }

    fn expressions(&mut self, items: &[Item], goal: &Expressions<'_>, plain: bool) {
        let mut ids: Vec<(usize, String)> = Vec::new();
        let field = if plain {
            goal.name.clone()
        } else {
            format!("{}.expression", goal.name)
        };
        for (index, item) in items.iter().enumerate() {
            let (id, expression) = match item {
                Item::Text(text) => (None, Some(text.as_slice())),
                Item::Message(message) => {
                    let rules = Rules::new(self.program, message, CEL);
                    (rules.text("id"), rules.text("expression"))
                }
                _ => continue,
            };
            let id = String::from_utf8_lossy(id.unwrap_or_default()).into_owned();
            let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
            if !id.chars().all(is_plain) {
                let text = format!(
                    "{} has invalid characters for {}.id. IDs must contain only characters a-z, A-Z, 0-9, '.', '_', '-'.",
                    goal.upper, goal.name
                );
                self.expression(goal, index, text);
            }
            if !id.is_empty() {
                ids.push((index, id));
            }
            let expression = String::from_utf8_lossy(expression.unwrap_or_default());
            if expression.trim().is_empty() {
                let text = format!(
                    "{} has an empty {field}. Expressions should always be specified.",
                    goal.upper
                );
                self.expression(goal, index, text);
            } else {
                self.report.unchecked = true;
            }
        }
        for (index, id) in &ids {
            if ids.iter().filter(|(_, other)| other == id).count() > 1 {
                let text = format!(
                    "{}.id ({}) is not unique within {}.",
                    goal.name,
                    quote(id),
                    goal.lower
                );
                self.expression(goal, *index, text);
            }
        }
    }

    fn expression(&mut self, goal: &Expressions<'_>, index: usize, text: String) {
        let mut route = vec![goal.root];
        route.extend_from_slice(goal.route);
        route.push(i32::try_from(index).unwrap_or(i32::MAX));
        self.push(goal.spots, &route, text);
    }

    fn message(&mut self, name: &str, fields: &[&str], rules: &Rules<'_>, spots: &Spots) {
        self.oneofs(name, fields, rules, spots);
        for (number, plain) in [(3, false), (5, true)] {
            let goal = Expressions {
                route: &[number],
                root: FIELD_OPTION,
                spots,
                lower: format!("message {}", quote(name)),
                upper: format!("Message {}", quote(name)),
                name: format!(
                    "(buf.validate.message).{}",
                    names::field(MESSAGE, number).unwrap_or_default()
                ),
            };
            self.expressions(rules.items(number), &goal, plain);
        }
    }

    fn oneofs(&mut self, name: &str, fields: &[&str], rules: &Rules<'_>, spots: &Spots) {
        let mut seen: Vec<(String, i32)> = Vec::new();
        let start = format!("Message {}", quote(name));
        for (index, item) in (0..).zip(rules.items(4)) {
            let Item::Message(message) = item else {
                continue;
            };
            let entry = Rules::new(self.program, message, ONEOF);
            let listed = entry.items(1);
            if listed.is_empty() {
                let text = format!(
                    "{start} has a (buf.validate.message).oneof entry with no fields. Each oneof entry must specify at least one field."
                );
                self.push(spots, &[FIELD_OPTION, 4, index], text);
            }
            let mut inside: Vec<String> = Vec::new();
            for (at, item) in (0..).zip(listed) {
                let Item::Text(field) = item else { continue };
                let field = String::from_utf8_lossy(field).into_owned();
                let shown = quote(&field);
                let route = [FIELD_OPTION, 4, index, 1, at];
                if inside.contains(&field) {
                    let text = format!(
                        "{start} has a (buf.validate.message).oneof entry that references field {shown} more than once. Duplicate field names are not permitted."
                    );
                    self.push(spots, &route, text);
                    continue;
                }
                if fields.contains(&field.as_str()) {
                    seen.push((field.clone(), index));
                } else {
                    let text = format!(
                        "{start} has a (buf.validate.message).oneof entry that references field {shown}, which is not defined in the message."
                    );
                    self.push(spots, &route, text);
                }
                inside.push(field);
            }
        }
        for (field, index) in &seen {
            if seen.iter().filter(|(other, _)| other == field).count() > 1 {
                let text = format!(
                    "{start} references field {} in more than one (buf.validate.message).oneof entry. A field may only appear in one oneof entry.",
                    quote(field)
                );
                self.push(spots, &[FIELD_OPTION, 4, *index], text);
            }
        }
    }

    fn flags(&mut self, subject: Subject<'_>, slot: &Slot<'_>, rules: &Rules<'_>) {
        let (required, ignore) = (subject.rule(&[25]), subject.rule(&[27]));
        let is_required = rules.flag("required");
        let ignored = rules.integer("ignore").unwrap_or_default();
        let report = &mut self.report;
        if slot.extension && is_required {
            let rest = format!("is an extension field and cannot have {required}.");
            subject.add(report, &[25], &rest);
        }
        if slot.extension && ignored == IF_ZERO {
            let rest =
                format!("is an extension field and cannot have {ignore}=IGNORE_IF_ZERO_VALUE.");
            subject.add(report, &[27], &rest);
        }
        if let Some(oneof) = slot.oneof.filter(|_| is_required) {
            let rest = format!(
                "has {required} but is in a oneof ({oneof}). Oneof fields must not have {required}."
            );
            subject.add(report, &[25], &rest);
        }
        if ignored == ALWAYS && rules.count() > 1 {
            let all = subject.rule(&[]);
            let rest = format!(
                "has {ignore}=IGNORE_ALWAYS and therefore other rules in {all} are not applied and should be removed."
            );
            subject.add(report, &[27], &rest);
        }
        if ignored != IF_ZERO {
            return;
        }
        if is_required {
            let rest = format!(
                "has both {required} and {ignore}=IGNORE_IF_ZERO_VALUE. A field cannot be empty if it is required."
            );
            subject.add(report, &[25], &rest);
            subject.add(report, &[27], &rest);
        }
        if slot.presence && !slot.extension {
            let rest = format!(
                "has {ignore}=IGNORE_IF_ZERO_VALUE and tracks presence. This is the same as the default and the ignore option can be removed."
            );
            subject.add(report, &[27], &rest);
        }
    }

    fn field(&mut self, subject: Subject<'_>, slot: &Slot<'_>, rules: &Rules<'_>, whole: bool) {
        self.flags(subject, slot, rules);
        for (number, plain) in [(23, false), (29, true)] {
            let mut route = subject.base.to_vec();
            route.push(number);
            let goal = Expressions {
                route: &route,
                root: FIELD_OPTION,
                spots: subject.spots,
                lower: format!("field {}", subject.field()),
                upper: format!("Field {}", subject.field()),
                name: subject.rule(&[number]),
            };
            self.expressions(rules.items(number), &goal, plain);
        }
        let Some(own) = rules
            .numbers()
            .find(|number| *number <= 22 || *number == 28)
        else {
            return;
        };
        let kind = names::inner(FIELD, own);
        let Some(inner) = rules.message(self.program, own, kind) else {
            return;
        };
        match own {
            REPEATED_RULES => self.repeated(subject, slot, &inner),
            MAP_RULES => self.map(subject, slot, &inner),
            _ => self.typed(subject, slot, &inner, own, whole),
        }
    }

    fn typed(
        &mut self,
        subject: Subject<'_>,
        slot: &Slot<'_>,
        rules: &Rules<'_>,
        own: i32,
        whole: bool,
    ) {
        let kind = rules.kind;
        let repeated = whole && slot.shape != Shape::Single;
        if repeated || !slot.accepts(own) {
            let rest = format!(
                "is of type {}{} but has {} rules.",
                if repeated { "repeated " } else { "" },
                subject.shown,
                subject.rule(&[own]),
            );
            subject.add(&mut self.report, &[own], &rest);
            return;
        }
        if rules.has("example") && rules.count() > 1 {
            self.report.unchecked = true;
        }
        let bounds = Bounds {
            program: self.program,
            subject,
            own,
            kind: match kind {
                "duration" => Kind::Duration,
                "timestamp" => Kind::Timestamp,
                _ => Kind::Number,
            },
        };
        let report = &mut self.report;
        match kind {
            "bool" => {}
            "string" => strings(subject, report, rules, own),
            "bytes" => bytes(subject, report, rules, own),
            "enum" | "any" => constant(subject, report, rules, own),
            "field_mask" => {
                constant(subject, report, rules, own);
                self.masks(subject, rules, own);
            }
            _ => {
                bounds.check(report, rules);
                match kind {
                    "float" | "double" => bounds.not_a_number(report, rules),
                    "timestamp" => bounds.timestamps(report, rules),
                    _ => {}
                }
            }
        }
    }

    fn masks(&mut self, subject: Subject<'_>, rules: &Rules<'_>, own: i32) {
        let excluded = rules.items(3);
        for item in rules.items(2).iter().filter(|item| excluded.contains(item)) {
            if let Item::Text(path) = item {
                let path = quote(&String::from_utf8_lossy(path));
                let rest = format!("has path {path} in both in and not_in rules.");
                subject.add(&mut self.report, &[own, 2], &rest);
            }
        }
    }

    fn pair(&mut self, subject: Subject<'_>, rules: &Rules<'_>, own: i32, names: [&str; 2]) {
        let read = |name: &str| Some((rules.named(name)?.0, rules.integer(name)?));
        let [low, high] = names;
        if let (Some((low, minimum)), Some((high, maximum))) = (read(low), read(high))
            && minimum > maximum
        {
            let (low, high) = ([own, low], [own, high]);
            ordered(subject, &mut self.report, (&low, minimum), (&high, maximum));
        }
    }

    fn inside(
        &mut self,
        subject: Subject<'_>,
        slot: &Slot<'_>,
        rules: &Rules<'_>,
        what: [&str; 2],
    ) {
        let [place, items] = what;
        if rules.flag("required") {
            let required = subject.rule(&[25]);
            let rest = format!(
                "has {required} on {place} rules, which is unenforceable. The {required} constraint cannot be applied to {items}."
            );
            subject.add(&mut self.report, &[25], &rest);
        }
        self.field(subject, slot, rules, false);
    }

    fn repeated(&mut self, subject: Subject<'_>, slot: &Slot<'_>, rules: &Rules<'_>) {
        let own = REPEATED_RULES;
        if slot.shape != Shape::List {
            let rest = format!("is not repeated but has {} rules.", subject.rule(&[own]));
            subject.add(&mut self.report, &[own], &rest);
            return;
        }
        if rules.flag("unique") && slot.is_message() && !slot.is_wrapper() {
            let rest = format!(
                "is of type {} but has {} set to true, which is only allowed for scalar types and wrapper types.",
                subject.shown,
                subject.rule(&[own, 3]),
            );
            subject.add(&mut self.report, &[own, 3], &rest);
        }
        self.pair(subject, rules, own, ["min_items", "max_items"]);
        if let Some(items) = rules.message(self.program, 4, FIELD) {
            let what = ["repeated item", "individual items in a repeated field"];
            self.inside(subject.within(&[own, 4]), slot, &items, what);
        }
    }

    fn map(&mut self, subject: Subject<'_>, slot: &Slot<'_>, rules: &Rules<'_>) {
        let own = MAP_RULES;
        let Some((key, value)) = slot.entry() else {
            let rest = format!("is not a map but has {}.", subject.rule(&[own]));
            subject.add(&mut self.report, &[own], &rest);
            return;
        };
        self.pair(subject, rules, own, ["min_pairs", "max_pairs"]);
        if let Some(keys) = rules.message(self.program, 4, FIELD) {
            let what = ["map key", "map keys"];
            self.inside(subject.within(&[own, 4]), &key, &keys, what);
        }
        if let Some(values) = rules.message(self.program, 5, FIELD) {
            let what = ["map value", "map values"];
            self.inside(subject.within(&[own, 5]), &value, &values, what);
        }
    }
}

impl<'p, 'a> Checker<'p, 'a> {
    pub(super) fn validate(&mut self, file: &Analysis<'p, 'a>, evaluated: &Evaluated) {
        if !self.on(RULE) {
            return;
        }
        for (place, options) in &evaluated.values {
            let route = match place {
                Place::Type(at) => file.locations.types.get(*at),
                Place::Member(at) => file.locations.members.get(*at),
                _ => None,
            };
            let Some(route) = route else { continue };
            let has = |number| extension(self.program, options, number).is_some();
            if !has(FIELD_OPTION) && !has(PREDEFINED_OPTION) {
                continue;
            }
            let spots = Spots::new(self.program, &file.unit.lines, options);
            let mut validator = Validator {
                program: self.program,
                report: Report {
                    mishaps: Vec::new(),
                    unchecked: false,
                },
            };
            let tag = match place {
                Place::Type(at) => {
                    self.validate_type(&mut validator, file, *at, options, &spots);
                    7
                }
                Place::Member(at) => {
                    self.validate_member(&mut validator, file, *at, options, &spots);
                    8
                }
                _ => continue,
            };
            let mut start = route.clone();
            start.push(tag);
            let report = validator.report;
            if report.unchecked {
                self.unchecked.insert(file.at);
            }
            for mishap in report.mishaps {
                self.add_mishap(file, &start, mishap);
            }
        }
    }

    fn add_mishap(&mut self, file: &Analysis<'p, 'a>, start: &[i32], mishap: Mishap) {
        if self.is_ignored_path(file.unit.path, RULE) {
            return;
        }
        if let Some(route) = mishap.route.filter(|_| self.lint.comment_ignores) {
            let route = extend(start, &route);
            let marked = mishap.commented.is_some_and(|offset| {
                let tokens = file.unit.tokens();
                has_mark(&file.locations.comment_before(tokens, offset), RULE)
            });
            if marked || is_ignored(file, &route, RULE) {
                return;
            }
        }
        self.hits.insert(Hit {
            unit: file.at,
            range: mishap.range.unwrap_or(Range::FILE),
            rule: RULE,
            message: mishap.message,
        });
    }

    fn validate_type(
        &self,
        validator: &mut Validator<'_, 'a>,
        file: &Analysis<'p, 'a>,
        at: usize,
        options: &Message,
        spots: &Spots,
    ) {
        let (Some(ty), Some(message)) = (
            file.unit.types.get(at).filter(|ty| !ty.is_enum),
            extension(self.program, options, FIELD_OPTION),
        ) else {
            return;
        };
        let members = ty.members.iter();
        let fields: Vec<&str> = members
            .filter_map(|member| Some(file.unit.members.get(*member)?.name.as_str()))
            .collect();
        let rules = Rules::new(self.program, message, MESSAGE);
        validator.message(&ty.name, &fields, &rules, spots);
    }

    fn validate_member(
        &self,
        validator: &mut Validator<'_, 'a>,
        file: &Analysis<'p, 'a>,
        at: usize,
        options: &Message,
        spots: &Spots,
    ) {
        let Some(member) = file.unit.members.get(at) else {
            return;
        };
        if member.kind == MemberKind::EnumValue {
            return;
        }
        let extendee = member
            .extend
            .and_then(|extend| file.linked.extendees.get(extend));
        if let Some(Found::Symbol(extendee)) = extendee
            && names::takes_predefined(self.program.full_name(*extendee))
            && let Some(message) = extension(self.program, options, PREDEFINED_OPTION)
        {
            let goal = Expressions {
                route: &[1],
                root: PREDEFINED_OPTION,
                spots,
                lower: "extension field".to_owned(),
                upper: "Extension field".to_owned(),
                name: "(buf.validate.predefined).cel".to_owned(),
            };
            let rules = Rules::new(self.program, message, PREDEFINED);
            validator.expressions(rules.items(1), &goal, false);
        }
        let Some(message) = extension(self.program, options, FIELD_OPTION) else {
            return;
        };
        let symbol = Symbol {
            kind: SymbolKind::Field,
            unit: file.at,
            at,
        };
        let Some(slot) = Slot::new(self, file, symbol) else {
            return;
        };
        let shown = slot.show();
        let subject = Subject {
            name: last_name(&member.full_name),
            shown: &shown,
            spots,
            base: &[],
        };
        let rules = Rules::new(self.program, message, FIELD);
        validator.field(subject, &slot, &rules, true);
    }
}
