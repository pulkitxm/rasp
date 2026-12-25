/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cell::OnceCell;

mod descriptors;
mod examples;
mod expressions;
mod lengths;
mod names;
mod numbers;
mod rules;
mod spots;
mod standard;
mod subject;
mod types;
mod values;

use super::{Analysis, Checker, Hit};
use crate::buf::cel::Type;
use crate::buf::eval::{Evaluated, Item, Message};
use crate::buf::lines::Range;
use crate::buf::link::{Found, Program, Symbol, SymbolKind};
use crate::buf::locate::extend;
use crate::buf::names::{last_name, quote};
use crate::buf::option::Place;
use crate::buf::suppress::{has_mark, is_ignored};
use crate::buf::unit::{MemberKind, Type as UnitType};
use crate::limit;

use examples::{Goal, Spot, Stop};
use expressions::{Cel, Expressions};
use lengths::{bytes, constant, ordered, strings};
use names::{FIELD, MESSAGE, ONEOF, PREDEFINED};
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
    cel: Cel<'v, 'a>,
    report: Report,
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

fn lists(rules: &Rules<'_>, program: &Program<'_>, name: &str) -> bool {
    let mut oneofs = rules.items(4).iter();
    oneofs.any(|item| {
        let Item::Message(oneof) = item else {
            return false;
        };
        let named = |item: &Item| matches!(item, Item::Text(text) if text == name.as_bytes());
        Rules::new(program, oneof, ONEOF).items(1).iter().any(named)
    })
}

fn walk<'m>(program: &Program<'_>, message: &'m Message, path: &[i32]) -> Option<&'m Message> {
    path.iter().try_fold(message, |message, number| {
        let mut slots = message.slots.iter();
        let slot = slots.find(|slot| {
            slot.member.kind != SymbolKind::Extension
                && number_of(program, slot.member) == Some(*number)
        })?;
        match slot.items.first() {
            Some(Item::Message(inner)) => Some(inner),
            _ => None,
        }
    })
}

impl Validator<'_, '_> {
    fn push(&mut self, spots: &Spots, route: &[i32], message: String) {
        let mishap = Mishap::new(spots.find(route), message);
        self.report.mishaps.push(mishap);
    }

    fn message(&mut self, ty: &UnitType<'_>, fields: &[&str], rules: &Rules<'_>, spots: &Spots) {
        let name = &ty.name;
        self.oneofs(name, fields, rules, spots);
        let variables = [("this", Some(Type::object(&ty.full_name)))];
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
                plain,
                variables: &variables,
            };
            self.expressions(rules.items(number), &goal);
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
        let this = self.cel.descriptors().type_of(slot.member, !whole);
        let variables = [("this", this)];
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
                plain,
                variables: &variables,
            };
            self.expressions(rules.items(number), &goal);
        }
        let Some(own) = rules.kind_number() else {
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

    fn examples(
        &mut self,
        subject: Subject<'_>,
        slot: &Slot<'_>,
        message: &Message,
        context: (Option<Symbol>, bool),
    ) {
        let program = self.program;
        let rules = Rules::new(program, message, FIELD);
        let (parent, in_oneof) = context;
        let places: &[(&[i32], Spot)] = match rules.kind_number() {
            Some(REPEATED_RULES) if slot.shape == Shape::List => &[(&[18, 4], Spot::Item)],
            Some(MAP_RULES) if slot.shape == Shape::Map => {
                &[(&[19, 4], Spot::Key), (&[19, 5], Spot::Value)]
            }
            Some(own) if slot.shape == Shape::Single && slot.accepts(own) => &[(&[], Spot::Whole)],
            _ => return,
        };
        for (path, spot) in places {
            let Some(inner) = walk(program, message, path) else {
                continue;
            };
            let field = Rules::new(program, inner, FIELD);
            let Some(own) = field.kind_number() else {
                continue;
            };
            let sides = slot.entry();
            let inside = match (spot, &sides) {
                (Spot::Key, Some((key, _))) => key,
                (Spot::Value, Some((_, value))) => value,
                _ => slot,
            };
            let kind = names::inner(FIELD, own);
            let (Some(typed), Some(number)) = (
                walk(program, inner, &[own]).filter(|_| inside.accepts(own)),
                names::number(kind, "example"),
            ) else {
                continue;
            };
            let others = |slot: &&crate::buf::eval::Slot| {
                slot.member.kind == SymbolKind::Extension
                    || number_of(program, slot.member) != Some(number)
            };
            let values = Rules::new(program, typed, kind).items(number);
            let has_rules =
                !field.items(23).is_empty() || typed.slots.iter().any(|slot| others(&slot));
            if values.is_empty() || !has_rules || slot.extension {
                continue;
            }
            let goal = Goal {
                slot,
                rules: message,
                spot: *spot,
                kind,
                typed,
                values,
                in_oneof,
                fresh: parent.is_some_and(|parent| self.cel.build(parent)),
            };
            let mut route = path.to_vec();
            route.extend([own, number]);
            self.missed(subject, &route, &goal);
        }
    }

    fn missed(&mut self, subject: Subject<'_>, route: &[i32], goal: &Goal<'_>) {
        match self.cel.examples(goal) {
            Ok(misses) => {
                for miss in misses {
                    let mut route = route.to_vec();
                    route.push(i32::try_from(miss.index).unwrap_or(i32::MAX));
                    let mishap = Mishap::new(subject.spot(&route), miss.message);
                    self.report.mishaps.push(mishap);
                }
            }
            Err(Stop::Silent) => {}
            Err(Stop::Unsure) => self.report.unchecked = true,
            Err(Stop::Garbled) => self.report.garbled = true,
            Err(Stop::Fault(message)) => self.report.failure = Some(message),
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
    pub(super) fn validate(&mut self, file: &Analysis<'p, 'a>, evaluated: &'p [Option<Evaluated>]) {
        if !self.on(RULE) {
            return;
        }
        let Some(Some(own)) = evaluated.get(file.at) else {
            return;
        };
        let mut cel = Cel {
            engine: self.engine.take(),
            program: self.program,
            links: self.links,
            file: file.at,
            evaluated,
            built: std::mem::take(&mut self.built),
            found: OnceCell::new(),
        };
        let mut values: Vec<_> = own.values.iter().collect();
        values.sort_by_key(|(place, _)| match place {
            Place::Member(at) => {
                let parent = file.unit.members.get(*at).and_then(|member| member.parent);
                (1, parent.unwrap_or(usize::MAX), *at)
            }
            Place::Type(at) => (0, *at, 0),
            _ => (2, 0, 0),
        });
        for (place, options) in values {
            if limit::look() {
                break;
            }
            let (route, tag) = match place {
                Place::Type(at) => (file.locations.types.get(*at), 7),
                Place::Member(at) => (file.locations.members.get(*at), 8),
                _ => continue,
            };
            let Some(route) = route else { continue };
            let has = |number| extension(self.program, options, number).is_some();
            if !has(FIELD_OPTION) && !has(PREDEFINED_OPTION) {
                continue;
            }
            let spots = Spots::new(self.program, &file.unit.lines, options);
            let mut validator = Validator {
                program: self.program,
                cel,
                report: Report {
                    mishaps: Vec::new(),
                    unchecked: false,
                    failure: None,
                    garbled: false,
                },
            };
            if let Place::Type(at) = place {
                self.validate_type(&mut validator, file, *at, options, &spots);
            } else if let Place::Member(at) = place {
                self.validate_member(&mut validator, file, *at, own, &spots);
            }
            let mut start = route.clone();
            start.push(tag);
            let report = validator.report;
            cel = validator.cel;
            let garbled = || "string field contains invalid UTF-8".to_owned();
            let fault = report
                .failure
                .map(|message| format!("unexpected error from protovalidate: {message}"))
                .or_else(|| report.garbled.then(garbled));
            if let Some(message) = fault {
                let found = file.locations.get(&start);
                let line = found.map_or(1, |location| location.range.start_line);
                self.faults.entry(file.at).or_insert((line, message));
            }
            if report.unchecked {
                self.unchecked.insert(file.at);
            }
            for mishap in report.mishaps {
                self.add_mishap(file, &start, mishap);
            }
        }
        self.engine = cel.engine;
        self.built = cel.built;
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
        validator.message(ty, &fields, &rules, spots);
    }

    fn validate_member(
        &self,
        validator: &mut Validator<'_, 'a>,
        file: &Analysis<'p, 'a>,
        at: usize,
        own: &Evaluated,
        spots: &Spots,
    ) {
        let Some(options) = own.values.get(&Place::Member(at)) else {
            return;
        };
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
            let rules = self.program.full_name(*extendee);
            let extension = Symbol {
                kind: SymbolKind::Extension,
                unit: file.at,
                at,
            };
            let variables = [
                (
                    "rule",
                    validator.cel.descriptors().type_of(extension, false),
                ),
                ("this", names::subject_of(rules)),
                ("rules", Some(Type::object(rules))),
            ];
            let goal = Expressions {
                route: &[1],
                root: PREDEFINED_OPTION,
                spots,
                lower: "extension field".to_owned(),
                upper: "Extension field".to_owned(),
                name: "(buf.validate.predefined).cel".to_owned(),
                plain: false,
                variables: &variables,
            };
            let rules = Rules::new(self.program, message, PREDEFINED);
            validator.expressions(rules.items(1), &goal);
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
        let in_oneof = member.parent.is_some_and(|parent| {
            let options = own.values.get(&Place::Type(parent));
            options
                .and_then(|options| extension(self.program, options, FIELD_OPTION))
                .is_some_and(|message| {
                    lists(
                        &Rules::new(self.program, message, MESSAGE),
                        self.program,
                        &member.name,
                    )
                })
        });
        let parent = member.parent.map(|at| Symbol {
            kind: SymbolKind::Message,
            unit: file.at,
            at,
        });
        validator.examples(subject, &slot, message, (parent, in_oneof));
    }
}
