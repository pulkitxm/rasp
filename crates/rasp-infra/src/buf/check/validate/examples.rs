/*!
Derived from protovalidate-go and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::rc::Rc;

use super::descriptors::Descriptors;
use super::expressions::Rule;
use super::names::{self, FIELD, MESSAGE, ONEOF, PREDEFINED};
use super::rules::{Rules, number_of};
use super::standard::{Pinned, standard};
use super::types::{Shape, Slot};
use super::values::{blank, is_unset, plain, single};
use super::{
    ALWAYS, FIELD_OPTION, IF_ZERO, MAP_RULES, PREDEFINED_OPTION, REPEATED_RULES, extension,
};
use crate::buf::cel::{
    Compiled, Engine, Kind, Meter, Object, Provider, Refusal, Trouble, Type, Value, again, general,
    general_single, lossy, raw,
};
use crate::buf::eval::{Evaluated, Item, Message};
use crate::buf::link::{Found, Symbol, SymbolKind};
use crate::buf::names::quote;
use crate::buf::option::Place;
use crate::proto::Keyword;

const ENUM_RULES: i32 = 16;
const PATTERN: &str = "bytes.pattern";
const NATIVE_NAME: &str = r"+.\\-^_";
const PLAIN_NAME: &str = "+-.^_";

#[derive(Debug)]
pub(super) enum Stop {
    Silent,
    Unsure,
    Garbled,
    Fault(String),
}

impl From<Trouble> for Stop {
    fn from(trouble: Trouble) -> Self {
        match trouble {
            Trouble::Unsure | Trouble::Mismatch => Self::Unsure,
            Trouble::Fault(message) => Self::Fault(message),
        }
    }
}

type Outcome<T> = Result<T, Stop>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Spot {
    Whole,
    Item,
    Key,
    Value,
}

#[derive(Clone, Copy)]
pub(super) struct Goal<'g> {
    pub(super) slot: &'g Slot<'g>,
    pub(super) rules: &'g Message,
    pub(super) spot: Spot,
    pub(super) kind: &'static str,
    pub(super) typed: &'g Message,
    pub(super) values: &'g [Item],
    pub(super) in_oneof: bool,
    pub(super) fresh: bool,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Miss {
    pub(super) index: usize,
    pub(super) message: String,
}

#[derive(Clone)]
enum View<'p, 'a> {
    Pinned(Pinned),
    Files(Rc<Descriptors<'p, 'a>>),
}

impl View<'_, '_> {
    fn provider(&self) -> &dyn Provider {
        match self {
            Self::Pinned(pinned) => pinned,
            Self::Files(files) => files.as_ref(),
        }
    }
}

struct Check<'p, 'a> {
    id: String,
    message: String,
    text: String,
    compiled: Compiled,
    view: View<'p, 'a>,
    rules: Option<Value>,
    rule: Option<Value>,
}

#[derive(Default)]
struct Level<'p, 'a> {
    skips: Option<Type>,
    checks: Vec<Check<'p, 'a>>,
    defined: Option<Vec<i32>>,
    items: Option<Box<Self>>,
    entries: Option<Box<(Self, Self)>>,
}

pub(super) struct Bench<'e, 'p, 'a> {
    pub(super) descriptors: &'e Descriptors<'p, 'a>,
    pub(super) evaluated: &'p [Option<Evaluated>],
    pub(super) engine: &'e mut Engine,
    pub(super) meter: Meter,
    pub(super) fresh: Option<&'e Message>,
}

#[cfg(target_family = "wasm")]
fn now() -> Option<Value> {
    None
}

#[cfg(not(target_family = "wasm"))]
fn now() -> Option<Value> {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let since = since.ok()?;
    let seconds = i64::try_from(since.as_secs()).ok()?;
    Some(Value::Timestamp(seconds, since.subsec_nanos().into()))
}

fn reread(value: Value) -> Option<Value> {
    Some(match value {
        Value::Duration(nanos) => Value::Duration(again(nanos)?),
        Value::List(items) => {
            let items: Option<Vec<Value>> = items.iter().cloned().map(reread).collect();
            Value::List(Rc::new(items?))
        }
        value => value,
    })
}

fn moment() -> (&'static str, Type) {
    ("now", Type::simple(Kind::Timestamp))
}

fn generic(ty: Type) -> Type {
    let dynamic = || Type::simple(Kind::Dyn);
    match ty.kind() {
        Kind::List => Type::list(dynamic()),
        Kind::Map => Type::map(dynamic(), dynamic()),
        _ => ty,
    }
}

impl Check<'_, '_> {
    fn is_native(&self) -> bool {
        matches!(&self.view, View::Pinned(pinned) if pinned.native)
    }

    fn shown(&self, text: &str) -> Outcome<String> {
        if !text.chars().any(|symbol| raw(symbol).is_some()) {
            return Ok(text.to_owned());
        }
        match &self.view {
            View::Pinned(pinned) if !pinned.native => Ok(text
                .chars()
                .map(|symbol| raw(symbol).map_or(symbol, char::from))
                .collect()),
            View::Files(_) if self.rules.is_some() => Err(Stop::Unsure),
            _ => Err(Stop::Garbled),
        }
    }

    fn run(&self, this: Option<&Value>, meter: &Meter, wanted: bool) -> Outcome<Option<String>> {
        if self.id == PATTERN
            && self.is_native()
            && let Some(Value::Bytes(bytes)) = this
            && std::str::from_utf8(bytes).is_err()
        {
            let message = "runtime error: must be valid UTF-8 to apply regexp";
            return Err(Stop::Fault(message.to_owned()));
        }
        let variables = [
            ("this", this.cloned()),
            ("rules", self.rules.clone()),
            ("rule", self.rule.clone()),
            ("now", now()),
        ];
        match self.compiled.run(self.view.provider(), &variables, meter) {
            Ok(Value::Text(text)) if text.is_empty() => Ok(None),
            Ok(Value::Text(text)) if !wanted => Ok(Some(text.to_string())),
            Ok(Value::Text(text)) => self.shown(&text).map(Some),
            Ok(Value::Bool(true)) => Ok(None),
            Ok(Value::Bool(false)) if self.message.is_empty() => {
                Ok(Some(format!("{} returned false", quote(&self.text))))
            }
            Ok(Value::Bool(false)) => Ok(Some(self.message.clone())),
            Ok(value) => match value.held_name() {
                Some(name) => Err(Stop::Fault(format!(
                    "runtime error: resolved to an unexpected type {name}"
                ))),
                None => Err(Stop::Unsure),
            },
            Err(Trouble::Unsure | Trouble::Mismatch) => Err(Stop::Unsure),
            Err(Trouble::Fault(message)) => Err(Stop::Fault(format!(
                "runtime error: error evaluating {}: {message}",
                self.id
            ))),
        }
    }
}

struct Run<'r> {
    meter: &'r Meter,
    wanted: Spot,
    found: Vec<(String, String)>,
}

impl Run<'_> {
    fn add(&mut self, spot: Spot, id: &str, message: String) {
        if spot == self.wanted {
            self.found.push((id.to_owned(), message));
        }
    }

    fn level(&mut self, level: &Level<'_, '_>, this: Option<&Value>, spot: Spot) -> Outcome<()> {
        if let (Some(ty), Some(this)) = (&level.skips, this)
            && Value::zero(ty).is_some_and(|zero| zero.equals(this))
        {
            return Ok(());
        }
        for check in &level.checks {
            if let Some(message) = check.run(this, self.meter, spot == self.wanted)? {
                self.add(spot, &check.id, message);
            }
        }
        if let (Some(defined), Some(Value::Int(value))) = (&level.defined, this)
            && !defined.iter().any(|known| i64::from(*known) == *value)
        {
            let message = "value must be one of the defined enum values";
            self.add(spot, "enum.defined_only", message.to_owned());
        }
        if let (Some(inner), Some(Value::List(items))) = (&level.items, this) {
            for item in items.iter() {
                self.level(inner, Some(item), Spot::Item)?;
            }
        }
        Ok(())
    }
}

impl<'p, 'a> Bench<'_, 'p, 'a> {
    fn compile(
        &mut self,
        text: &str,
        view: &View<'p, 'a>,
        variables: &[(&str, Type)],
    ) -> Outcome<Compiled> {
        let compiled = self
            .engine
            .compile(text, view.provider(), variables)
            .map_err(|refusal| match refusal {
                Refusal::Issues(_) => Stop::Silent,
                Refusal::Unsure => Stop::Unsure,
            })?;
        let is = |kind| compiled.ty.accepts(&Type::simple(kind));
        if is(Kind::Bool) || is(Kind::String) {
            Ok(compiled)
        } else {
            Err(Stop::Silent)
        }
    }

    fn options(&self, place: Place, unit: usize, number: i32) -> Option<&'p Message> {
        let values = &self.evaluated.get(unit)?.as_ref()?.values;
        extension(self.descriptors.program, values.get(&place)?, number)
    }

    fn custom(
        &mut self,
        rules: &Rules<'_>,
        numbers: [i32; 2],
        this: &Type,
        files: &[usize],
    ) -> Outcome<Vec<Check<'p, 'a>>> {
        let mut checks = Vec::new();
        if numbers.iter().all(|number| rules.items(*number).is_empty()) {
            return Ok(checks);
        }
        let view = View::Files(Rc::new(self.descriptors.only(files)));
        for item in numbers.iter().flat_map(|number| rules.items(*number)) {
            let Some(mut rule) = Rule::new(self.descriptors.program, item) else {
                continue;
            };
            if matches!(item, Item::Text(_)) {
                rule.id.clone_from(&rule.expression);
            }
            let variables = [("this", this.clone()), moment()];
            let compiled = self.compile(&rule.expression, &view, &variables)?;
            if compiled.breaks(view.provider(), &[], &self.meter) {
                return Err(Stop::Silent);
            }
            checks.push(Check {
                id: rule.id,
                message: rule.message,
                text: rule.expression,
                compiled,
                view: view.clone(),
                rules: None,
                rule: None,
            });
        }
        Ok(checks)
    }

    fn message(&mut self, symbol: Symbol) -> Outcome<()> {
        let program = self.descriptors.program;
        let Some(message) = self.options(Place::Type(symbol.at), symbol.unit, FIELD_OPTION) else {
            return Ok(());
        };
        let rules = Rules::new(program, message, MESSAGE);
        self.custom(
            &rules,
            [5, 3],
            &Type::object(program.full_name(symbol)),
            &[symbol.unit],
        )?;
        let unit = program.units.get(symbol.unit).ok_or(Stop::Unsure)?;
        let ty = unit.types.get(symbol.at).ok_or(Stop::Unsure)?;
        let members = ty.members.iter().filter_map(|at| unit.members.get(*at));
        let members: Vec<&str> = members.map(|member| member.name.as_str()).collect();
        for item in rules.items(4) {
            let Item::Message(oneof) = item else { continue };
            let oneof = Rules::new(program, oneof, ONEOF);
            let mut seen = BTreeSet::new();
            for item in oneof.items(1) {
                let Item::Text(name) = item else { continue };
                if !members.contains(&lossy(name).as_str()) || !seen.insert(name) {
                    return Err(Stop::Silent);
                }
            }
            if seen.is_empty() {
                return Err(Stop::Silent);
            }
        }
        Ok(())
    }

    fn standard(
        &mut self,
        level: &mut Level<'p, 'a>,
        kind: &'static str,
        message: &Message,
    ) -> Outcome<()> {
        let program = self.descriptors.program;
        let name = names::rules_name(kind).ok_or(Stop::Unsure)?;
        let rules = Rules::new(program, message, kind);
        let mut fields = Vec::new();
        for slot in &message.slots {
            if slot.member.kind == SymbolKind::Extension {
                continue;
            }
            let number = number_of(program, slot.member).unwrap_or_default();
            let Some(name) = names::field(kind, number) else {
                return Err(Stop::Silent);
            };
            let value = self.descriptors.whole(slot.member, &slot.items)?;
            let value = if name == "example" {
                value
            } else {
                reread(value).ok_or(Stop::Silent)?
            };
            fields.push((name.into(), value));
        }
        let value = Value::Message(Rc::new(Object {
            name: name.into(),
            fields,
        }));
        let subject = names::subject_of(name).ok_or(Stop::Unsure)?;
        let variables = [("this", subject), ("rules", Type::object(name)), moment()];
        let is_known = |slot: &crate::buf::eval::Slot| slot.member.kind != SymbolKind::Extension;
        let native = self.fresh.is_some_and(|fresh| std::ptr::eq(fresh, message))
            || message.slots.iter().all(is_known);
        let pinned = Pinned { kind, native };
        let view = View::Pinned(pinned);
        for row in standard(kind) {
            if rules.items(row.number).is_empty() {
                continue;
            }
            let expression = if native {
                row.expression.to_owned()
            } else {
                row.expression.replace(NATIVE_NAME, PLAIN_NAME)
            };
            let compiled = self.compile(&expression, &view, &variables)?;
            let bindings = [("rules", Some(value.clone()))];
            if compiled.breaks(&pinned, &bindings, &self.meter) {
                return Err(Stop::Silent);
            }
            level.checks.push(Check {
                id: format!("{kind}.{}", row.name),
                message: row.message.to_owned(),
                text: expression,
                compiled,
                view: view.clone(),
                rules: Some(value.clone()),
                rule: None,
            });
        }
        Ok(())
    }

    fn predefined(
        &mut self,
        level: &mut Level<'p, 'a>,
        message: &Message,
        this: &Type,
    ) -> Outcome<()> {
        let program = self.descriptors.program;
        for slot in &message.slots {
            let member = slot.member;
            if member.kind != SymbolKind::Extension {
                continue;
            }
            let Some(rules) =
                self.options(Place::Member(member.at), member.unit, PREDEFINED_OPTION)
            else {
                continue;
            };
            let rules = Rules::new(program, rules, PREDEFINED);
            if rules.items(1).is_empty() {
                continue;
            }
            let whole = self.descriptors.object(message)?;
            let own = self.descriptors.whole(member, &slot.items)?;
            let own = reread(own).ok_or(Stop::Silent)?;
            let ty = self
                .descriptors
                .type_of(member, false)
                .ok_or(Stop::Unsure)?;
            let name = program.full_name(message.ty);
            let variables = [
                ("this", generic(this.clone())),
                ("rules", Type::object(name)),
                ("rule", generic(ty)),
                moment(),
            ];
            let view = View::Files(Rc::new(self.descriptors.only(&[message.ty.unit])));
            for item in rules.items(1) {
                let Some(rule) = Rule::new(program, item) else {
                    continue;
                };
                let compiled = self.compile(&rule.expression, &view, &variables)?;
                let bindings = [("rules", Some(whole.clone())), ("rule", Some(own.clone()))];
                if compiled.breaks(view.provider(), &bindings, &self.meter) {
                    return Err(Stop::Silent);
                }
                level.checks.push(Check {
                    id: rule.id,
                    message: rule.message,
                    text: rule.expression,
                    compiled,
                    view: view.clone(),
                    rules: Some(whole.clone()),
                    rule: Some(own.clone()),
                });
            }
        }
        Ok(())
    }

    fn enum_values(&self, member: Symbol) -> Vec<i32> {
        let program = self.descriptors.program;
        let Some(Found::Symbol(symbol)) = self.descriptors.found(member) else {
            return Vec::new();
        };
        let ty = program
            .units
            .get(symbol.unit)
            .and_then(|unit| unit.types.get(symbol.at));
        let values = ty.into_iter().flat_map(|ty| &ty.members).map(|at| Symbol {
            kind: SymbolKind::EnumValue,
            unit: symbol.unit,
            at: *at,
        });
        values
            .filter_map(|value| number_of(program, value))
            .collect()
    }

    fn typed(
        &mut self,
        level: &mut Level<'p, 'a>,
        slot: &Slot<'_>,
        rules: &Message,
        own: i32,
    ) -> Outcome<()> {
        let kind = names::inner(FIELD, own);
        let single = Rules::new(self.descriptors.program, rules, FIELD);
        let Some(Item::Message(message)) = single.items(own).first() else {
            return Ok(());
        };
        let name = names::rules_name(kind).ok_or(Stop::Unsure)?;
        let this = names::subject_of(name).ok_or(Stop::Unsure)?;
        if own != REPEATED_RULES && own != MAP_RULES {
            if !slot.accepts(own) {
                return Err(Stop::Silent);
            }
            self.standard(level, kind, message)?;
        }
        if own == ENUM_RULES
            && Rules::new(self.descriptors.program, message, kind).flag("defined_only")
        {
            level.defined = Some(self.enum_values(slot.member));
        }
        self.predefined(level, message, &this)
    }

    fn inner<'m>(&self, rules: Option<&'m Message>, path: [i32; 2]) -> Option<&'m Message> {
        let [own, inside] = path;
        let program = self.descriptors.program;
        let outer = Rules::new(program, rules?, FIELD);
        let Some(Item::Message(outer)) = outer.items(own).first() else {
            return None;
        };
        let outer = Rules::new(program, outer, names::inner(FIELD, own));
        match outer.items(inside).first() {
            Some(Item::Message(inner)) => Some(inner),
            _ => None,
        }
    }

    fn level(
        &mut self,
        slot: &Slot<'_>,
        rules: Option<&Message>,
        whole: bool,
    ) -> Outcome<Level<'p, 'a>> {
        let program = self.descriptors.program;
        let mut level = Level::default();
        let read = rules.map(|rules| Rules::new(program, rules, FIELD));
        let ignored = read.as_ref().and_then(|rules| rules.integer("ignore"));
        if ignored == Some(ALWAYS) {
            return Ok(level);
        }
        let ty = self
            .descriptors
            .type_of(slot.member, !whole)
            .ok_or(Stop::Unsure)?;
        if !whole && ignored == Some(IF_ZERO) && !slot.is_message() {
            level.skips = Some(ty.clone());
        }
        if let Some(rules) = &read {
            let files = self.descriptors.files_of(slot.member);
            level.checks = self.custom(rules, [29, 23], &ty, &files)?;
        }
        let shape = if whole { slot.shape } else { Shape::Single };
        if shape == Shape::Single
            && let Some(Found::Symbol(symbol)) = self.descriptors.found(slot.member)
            && symbol.kind == SymbolKind::Message
        {
            self.message(symbol)?;
        }
        let own = read.as_ref().and_then(|rules| {
            rules
                .numbers()
                .find(|number| *number <= 22 || *number == 28)
        });
        let fits = match own {
            Some(REPEATED_RULES) => shape == Shape::List,
            Some(MAP_RULES) => shape == Shape::Map,
            Some(_) => shape == Shape::Single,
            None => true,
        };
        if !fits {
            return Err(Stop::Silent);
        }
        if let Some((own, rules)) = own.zip(rules) {
            self.typed(&mut level, slot, rules, own)?;
        }
        if shape == Shape::List {
            let items = self.inner(rules, [REPEATED_RULES, 4]);
            level.items = Some(Box::new(self.level(slot, items, false)?));
        }
        if let Some((key, value)) = slot.entry().filter(|_| shape == Shape::Map) {
            let keys = self.inner(rules, [MAP_RULES, 4]);
            let values = self.inner(rules, [MAP_RULES, 5]);
            let keys = self.level(&key, keys, false)?;
            let values = self.level(&value, values, false)?;
            level.entries = Some(Box::new((keys, values)));
        }
        Ok(level)
    }

    fn example(&self, item: &Item, kind: &str) -> Outcome<Value> {
        let keyword = match kind {
            "float" => Keyword::Float,
            "bytes" => Keyword::Bytes,
            "uint32" | "uint64" | "fixed32" | "fixed64" => Keyword::Uint64,
            _ => Keyword::Int64,
        };
        match item {
            Item::Message(message) => Ok(self.descriptors.object(message)?),
            _ => plain(item, keyword).ok_or(Stop::Unsure),
        }
    }

    fn sides(&self, goal: &Goal<'_>, value: Value) -> Outcome<(Option<Value>, Option<Value>)> {
        let (key, other) = goal.slot.entry().ok_or(Stop::Unsure)?;
        let blank = |slot: &Slot<'_>| blank(&self.descriptors.type_of(slot.member, false)?);
        Ok(if goal.spot == Spot::Key {
            (Some(value), blank(&other))
        } else {
            (blank(&key), Some(value))
        })
    }

    fn one(
        &self,
        goal: &Goal<'_>,
        level: &Level<'_, '_>,
        value: Value,
    ) -> Outcome<Vec<(String, String)>> {
        let mut run = Run {
            meter: &self.meter,
            wanted: goal.spot,
            found: Vec::new(),
        };
        match goal.spot {
            Spot::Whole => run.level(level, Some(&value), Spot::Whole)?,
            Spot::Item => {
                let list = Value::List(Rc::new(vec![value]));
                run.level(level, Some(&list), Spot::Whole)?;
            }
            Spot::Key | Spot::Value => {
                let (key, value) = self.sides(goal, value)?;
                let pair = key.clone().zip(value.clone());
                let map = pair.map(|pair| Value::Map(Rc::new(vec![pair])));
                run.level(level, map.as_ref(), Spot::Whole)?;
                if let Some(entries) = &level.entries {
                    run.level(&entries.0, key.as_ref(), Spot::Key)?;
                    run.level(&entries.1, value.as_ref(), Spot::Value)?;
                }
            }
        }
        Ok(run.found)
    }

    fn show(&self, item: &Item, kind: &str) -> String {
        match item {
            Item::Bool(value) => value.to_string(),
            Item::Int(value) | Item::Enum(value) => value.to_string(),
            Item::Float(value) if kind == "float" => general_single(single(*value)),
            Item::Float(value) => general(*value),
            Item::Text(text) if kind == "bytes" => {
                let bytes: Vec<String> = text.iter().map(u8::to_string).collect();
                format!("[{}]", bytes.join(" "))
            }
            Item::Text(text) => lossy(text),
            Item::Message(message) => self.fields(message),
        }
    }

    fn fields(&self, message: &Message) -> String {
        let mut output = String::new();
        for slot in &message.slots {
            let member = self.descriptors.program.member(slot.member);
            let name = member.map_or("", |member| &member.name);
            for item in &slot.items {
                let value = match item {
                    Item::Text(text) => quote(&lossy(text)),
                    item => self.show(item, ""),
                };
                let space = if output.is_empty() { "" } else { " " };
                _ = write!(output, "{space}{name}:{value}");
            }
        }
        output
    }

    pub(super) fn run(&mut self, goal: &Goal<'_>) -> Outcome<Vec<Miss>> {
        let level = self.level(goal.slot, Some(goal.rules), true)?;
        let rules = Rules::new(self.descriptors.program, goal.rules, FIELD);
        let ignored = rules.integer("ignore");
        if ignored == Some(ALWAYS) {
            return Ok(Vec::new());
        }
        let skips =
            goal.slot.presence || ignored == Some(IF_ZERO) || (goal.in_oneof && ignored.is_none());
        let mut misses = Vec::new();
        for (index, item) in goal.values.iter().enumerate() {
            let value = self.example(item, goal.kind)?;
            let unset = goal.spot == Spot::Whole && !goal.slot.presence && is_unset(&value);
            let found = if unset && rules.flag("required") {
                vec![("required".to_owned(), "value is required".to_owned())]
            } else if unset && skips {
                Vec::new()
            } else {
                self.one(goal, &level, value)?
            };
            for (id, text) in found {
                let shown = self.show(item, goal.kind);
                misses.push(Miss {
                    index,
                    message: format!(
                        "\"{shown}\" is an example value but does not satisfy rule {}: {text}",
                        quote(&id)
                    ),
                });
            }
        }
        Ok(misses)
    }
}
