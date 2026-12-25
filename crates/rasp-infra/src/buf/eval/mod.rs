/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod facts;
mod value;

use std::collections::{BTreeSet, HashMap};

pub(super) use facts::{Aim, Facts, Life};

use super::link::{Found, Issue, Linked, Program, Symbol, SymbolKind};
use super::option::{OptionUse, Place};
use super::unit::{Edition, Unit, canonical};
use super::verify::is_set;
use crate::limit;
use crate::proto::tree::{Expr, PathComponent};
use crate::proto::{Span, Tokens};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Item {
    Bool(bool),
    Int(i128),
    Float(f64),
    Text(Vec<u8>),
    Enum(i128),
    Message(Message),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Mark {
    pub(super) key: Span,
    pub(super) name: Span,
    pub(super) value: Span,
    pub(super) whole: Span,
    pub(super) full: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Slot {
    pub(super) member: Symbol,
    pub(super) items: Vec<Item>,
    pub(super) marks: Vec<Mark>,
    pub(super) top: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Message {
    pub(super) ty: Symbol,
    pub(super) slots: Vec<Slot>,
}

pub(super) type Values = HashMap<Place, Message>;

#[derive(Debug)]
pub(super) struct Evaluated {
    pub(super) values: Values,
    pub(super) facts: HashMap<usize, Facts>,
    pub(super) aborted: bool,
    pub(super) unknown: BTreeSet<usize>,
    pub(super) issues: Vec<Issue>,
}

pub(super) fn evaluate<'a>(
    program: &Program<'a>,
    links: &[Option<Linked<'a>>],
    at: usize,
) -> Option<Evaluated> {
    let mut evaluator = Evaluator::new(program, links, at)?;
    evaluator.run();
    Some(Evaluated {
        facts: facts::facts(program, &evaluator.values),
        values: evaluator.values,
        aborted: evaluator.aborted,
        unknown: evaluator.unknown,
        issues: evaluator.issues,
    })
}

#[derive(Clone, Copy)]
struct Goal<'o> {
    member: Symbol,
    ty: Found,
    option: &'o OptionUse<'o>,
    text: bool,
}

struct Evaluator<'v, 'a> {
    program: &'v Program<'a>,
    links: &'v [Option<Linked<'a>>],
    at: usize,
    unit: &'v Unit<'a>,
    linked: &'v Linked<'a>,
    pseudo: BTreeSet<(usize, bool)>,
    stopped: bool,
    aborted: bool,
    unknown: BTreeSet<usize>,
    issues: Vec<Issue>,
    values: Values,
}

impl Message {
    pub(super) fn new(ty: Symbol) -> Self {
        Self {
            ty,
            slots: Vec::new(),
        }
    }

    fn add(&mut self, member: Symbol, items: Vec<(Item, Span)>, mark: Mark, top: bool) {
        let at = self.slots.iter().position(|slot| slot.member == member);
        if at.is_none() {
            self.slots.push(Slot {
                member,
                items: Vec::new(),
                marks: Vec::new(),
                top,
            });
        }
        let at = at.unwrap_or(self.slots.len().saturating_sub(1));
        let Some(slot) = self.slots.get_mut(at) else {
            return;
        };
        for (item, value) in items {
            slot.items.push(item);
            slot.marks.push(Mark { value, ..mark });
        }
    }
}

pub(super) fn container(
    links: &[Option<Linked<'_>>],
    program: &Program<'_>,
    member: Symbol,
) -> Option<Symbol> {
    let unit = program.units.get(member.unit)?;
    let found = unit.members.get(member.at)?;
    if let Some(extend) = found.extend {
        let linked = links.get(member.unit)?.as_ref()?;
        return match linked.extendees.get(extend)? {
            Found::Symbol(symbol) => Some(*symbol),
            _ => None,
        };
    }
    found.parent.map(|at| Symbol {
        kind: SymbolKind::Message,
        unit: member.unit,
        at,
    })
}

impl<'v, 'a> Evaluator<'v, 'a> {
    fn new(program: &'v Program<'a>, links: &'v [Option<Linked<'a>>], at: usize) -> Option<Self> {
        Some(Self {
            program,
            links,
            at,
            unit: program.units.get(at)?,
            linked: links.get(at)?.as_ref()?,
            pseudo: BTreeSet::new(),
            stopped: false,
            aborted: false,
            unknown: BTreeSet::new(),
            issues: Vec::new(),
            values: HashMap::new(),
        })
    }

    fn run(&mut self) {
        let linked = self.linked;
        let count = linked.options.stop.unwrap_or(linked.options.list.len());
        self.aborted = linked.options.stop.is_some();
        for option in linked.options.list.iter().take(count) {
            if limit::step() {
                return;
            }
            let Some(root) = self.root(option.place) else {
                continue;
            };
            let mut values = self
                .values
                .remove(&option.place)
                .unwrap_or_else(|| Message::new(root));
            self.option(option, &mut values);
            self.values.insert(option.place, values);
            if self.stopped {
                self.aborted = true;
                break;
            }
        }
    }

    fn tokens(&self) -> &'a Tokens<'a> {
        self.unit.tokens()
    }

    fn issue(&mut self, span: Span, message: impl Into<String>) {
        self.issues.push(Issue {
            span,
            message: message.into(),
            unit: None,
        });
    }

    fn element(&mut self, member: Symbol) -> Found {
        let linked = self.links.get(member.unit).and_then(Option::as_ref);
        let found = linked.and_then(|linked| linked.members.get(member.at));
        let found = found.copied().unwrap_or(Found::Unknown);
        if found == Found::Unknown {
            self.unknown.insert(member.unit);
        }
        found
    }

    fn has_unknown_owner(&mut self, member: Symbol) -> bool {
        let unit = self.program.units.get(member.unit);
        let extend = unit.and_then(|unit| unit.members.get(member.at)?.extend);
        let linked = self.links.get(member.unit).and_then(Option::as_ref);
        let owner = linked
            .zip(extend)
            .and_then(|(linked, at)| linked.extendees.get(at));
        let is_unknown = owner == Some(&Found::Unknown);
        if is_unknown {
            self.unknown.insert(member.unit);
        }
        is_unknown
    }

    fn may_extend(&self, member: Symbol, ty: Symbol) -> bool {
        let unit = self.program.units.get(member.unit);
        let extend = unit.and_then(|unit| {
            let extend = unit.members.get(member.at)?.extend?;
            Some(canonical(
                unit.tokens(),
                unit.extends.get(extend)?.def.name?,
            ))
        });
        extend.is_some_and(|name| {
            let name = name.trim_start_matches('.');
            let before = self.program.full_name(ty).strip_suffix(name);
            before.is_some_and(|before| before.is_empty() || before.ends_with('.'))
        })
    }

    fn root(&mut self, place: Place) -> Option<Symbol> {
        let unit = self.unit;
        let is_enum = |at: usize| unit.types.get(at).is_some_and(|ty| ty.is_enum);
        let name = match place {
            Place::File => "FileDescriptorProto.options",
            Place::Type(at) if is_enum(at) => "EnumDescriptorProto.options",
            Place::Type(_) => "DescriptorProto.options",
            Place::Member(at) => {
                let owner = unit.members.get(at)?;
                if owner.extend.is_none() && owner.parent.is_some_and(is_enum) {
                    "EnumValueDescriptorProto.options"
                } else {
                    "FieldDescriptorProto.options"
                }
            }
            Place::Oneof(_) => "OneofDescriptorProto.options",
            Place::Range(..) => "DescriptorProto.ExtensionRange.options",
            Place::Service(_) => "ServiceDescriptorProto.options",
            Place::Method(_) => "MethodDescriptorProto.options",
        };
        let name = format!("google.protobuf.{name}");
        let mut fields = self.program.symbol(&name).filter(|symbol| {
            let unit = self.program.units.get(symbol.unit);
            symbol.kind == SymbolKind::Field
                && unit.is_some_and(|unit| unit.path == "google/protobuf/descriptor.proto")
        });
        match self.element(fields.next()?) {
            Found::Symbol(symbol) => Some(symbol),
            _ => None,
        }
    }

    pub(super) fn field(&self, message: Symbol, name: &str) -> Option<Symbol> {
        let unit = self.program.units.get(message.unit)?;
        let ty = unit.types.get(message.at)?;
        let at = unit.named(message.at, name)?;
        Some(Symbol {
            kind: if ty.is_enum {
                SymbolKind::EnumValue
            } else {
                SymbolKind::Field
            },
            unit: message.unit,
            at,
        })
    }

    fn oneof(&self, member: Symbol) -> Option<(usize, usize)> {
        let oneof = self.program.member(member)?.oneof?;
        Some((member.unit, oneof))
    }

    fn slot(&self, message: &Message, member: Symbol) -> Option<usize> {
        let oneof = self.oneof(member);
        message.slots.iter().position(|slot| {
            slot.member == member || (oneof.is_some() && self.oneof(slot.member) == oneof)
        })
    }

    fn describe(&self, found: Found) -> String {
        match found {
            Found::Scalar(keyword) => format!("scalar type `{}`", keyword.as_str()),
            Found::Symbol(symbol) => {
                let name = self.program.full_name(symbol);
                format!("{} `{name}`", symbol.kind.noun())
            }
            Found::Missing | Found::Unknown => String::new(),
        }
    }

    fn set_again(&mut self, span: Span, member: Symbol, other: Symbol, root: bool) {
        let name = self.program.full_name(member);
        let text = if other != member
            && let Some((unit, oneof)) = self.oneof(member)
        {
            let units = &self.program.units;
            let oneof = units.get(unit).and_then(|unit| unit.oneofs.get(oneof));
            let name = oneof.map(|oneof| oneof.full_name.as_str());
            format!("oneof `{}` set multiple times", name.unwrap_or_default())
        } else if root && member.kind != SymbolKind::Extension {
            let name = super::names::last_name(name);
            format!("option `{name}` set multiple times")
        } else {
            format!("{} `{name}` set multiple times", member.kind.noun())
        };
        self.issue(span, text);
    }

    fn option(&mut self, option: &OptionUse<'_>, root: &mut Message) {
        let tokens = self.tokens();
        let components: Vec<PathComponent> = option.path.components(tokens).collect();
        let mut extensions = option.extensions.iter();
        let mut current = root;
        let Some(first) = components.first().and_then(|first| first.name) else {
            return;
        };
        let first = tokens.span(first);
        for (index, component) in components.iter().enumerate() {
            let Some(name) = component.name else { return };
            let is_last = index + 1 == components.len();
            if index == 0
                && let Place::Member(at) = option.place
                && let Some(ident) = component.ident(tokens)
                && let name @ ("default" | "json_name") = tokens.text(ident)
            {
                self.pseudo(option, at, name == "default", is_last);
                return;
            }
            let written = component.extension(tokens);
            if written.is_none() && component.ident(tokens).is_none() {
                if is_last {
                    self.whole(option, current);
                    return;
                }
                continue;
            }
            if let Some(path) = written {
                self.adopt(option, path.span(tokens));
            }
            let extension = written.map(|_| extensions.next().copied().unwrap_or(Found::Missing));
            let at = tokens.span(name);
            let dot = first.join(at);
            let dot = Span {
                start: component
                    .separator
                    .map_or(at.start, |separator| tokens.span(separator).start),
                ..dot
            };
            let Some(member) = self.select(current.ty, component, extension, dot) else {
                return;
            };
            self.in_message_set(member, dot);
            if index == 0 {
                self.first(member, tokens.span(name));
            }
            let span = first.join(tokens.span(name));
            let found = self.slot(current, member);
            let repeated = self.program.is_repeated(member);
            if let Some(at) = found
                && !repeated
            {
                let old = current.slots.get(at).map_or(member, |slot| slot.member);
                if old != member || is_last {
                    self.set_again(span, member, old, index == 0);
                    return;
                }
                let inner = current
                    .slots
                    .get_mut(at)
                    .and_then(|slot| slot.items.first_mut());
                let Some(Item::Message(message)) = inner else {
                    self.stopped = true;
                    return;
                };
                current = message;
                continue;
            }
            if is_last {
                self.last(option, current, member);
                return;
            }
            let next = components.get(index + 1).and_then(|next| next.name);
            let next = next.map_or(span, |next| tokens.span(next));
            let mark = Mark {
                key: span,
                name: tokens.span(name),
                value: span,
                whole: span,
                full: span,
            };
            let Some(message) = self.descend(current, member, mark, next) else {
                return;
            };
            current = message;
        }
    }

    fn whole(&mut self, option: &OptionUse<'_>, current: &mut Message) {
        let Some(value) = option.value else { return };
        let Expr::Dict(dict) = value else {
            _ = self.mismatch(value);
            if let Expr::Array(array) = value {
                for element in &array.elements {
                    _ = self.mismatch(&element.value);
                }
            }
            return;
        };
        let goal = Goal {
            member: current.ty,
            ty: Found::Symbol(current.ty),
            option,
            text: false,
        };
        for field in &dict.fields {
            self.entry(goal, current, &field.value, 0);
        }
    }

    fn descend<'m>(
        &mut self,
        current: &'m mut Message,
        member: Symbol,
        mark: Mark,
        next: Span,
    ) -> Option<&'m mut Message> {
        let element = self.element(member);
        let repeated = self.program.is_repeated(member);
        match element {
            Found::Symbol(ty) if ty.kind == SymbolKind::Message && !repeated => {
                current.slots.push(Slot {
                    member,
                    items: vec![Item::Message(Message::new(ty))],
                    marks: vec![mark],
                    top: false,
                });
                match current.slots.last_mut()?.items.last_mut()? {
                    Item::Message(message) => Some(message),
                    _ => None,
                }
            }
            Found::Unknown | Found::Missing if !repeated => None,
            found => {
                let name = self.describe(found);
                let name = if repeated {
                    let quoted = name.find('`').and_then(|at| name.get(at..));
                    format!("repeated {}", quoted.unwrap_or("``"))
                } else {
                    name
                };
                self.issue(next, format!("expected singular message, found {name}"));
                None
            }
        }
    }

    fn last(&mut self, option: &OptionUse<'_>, current: &mut Message, member: Symbol) {
        let Some(value) = option.value else { return };
        let goal = Goal {
            member,
            ty: self.element(member),
            option,
            text: false,
        };
        let mut items = Vec::new();
        if !self.value(goal, value, &mut items, 0) {
            return;
        }
        let tokens = self.tokens();
        let key = option.path.span(tokens);
        let last = option.path.components(tokens).last();
        let name = last.and_then(|last| last.name);
        let whole = self.option_span(option);
        let mark = Mark {
            key,
            name: name.map_or(key, |name| tokens.span(name)),
            value: key,
            whole,
            full: option.decl.unwrap_or(whole),
        };
        current.add(member, items, mark, true);
    }

    fn adopt(&mut self, option: &OptionUse<'_>, span: Span) {
        let issues = option.issues.iter().filter(|issue| issue.span == span);
        self.issues.extend(issues.cloned());
    }

    fn option_span(&self, option: &OptionUse<'_>) -> Span {
        let tokens = self.tokens();
        let path = option.path.span(tokens);
        option
            .value
            .map_or(path, |value| path.join(value.span(tokens)))
    }

    fn select(
        &mut self,
        message: Symbol,
        component: &PathComponent,
        extension: Option<Found>,
        span: Span,
    ) -> Option<Symbol> {
        let tokens = self.tokens();
        if let Some(found) = extension {
            let Found::Symbol(member) = found else {
                return None;
            };
            if self.has_unknown_owner(member) {
                return None;
            }
            let container = container(self.links, self.program, member)?;
            if container != message {
                let wanted = self.program.full_name(message);
                let found = self.program.full_name(container);
                let noun = member.kind.noun();
                let text = format!("expected `{wanted}` extension, found {noun} in `{found}`");
                self.issue(span, text);
                return None;
            }
            return Some(member);
        }
        let name = tokens.text(component.ident(tokens)?);
        let member = self.field(message, name);
        if member.is_none() {
            let owner = self.program.full_name(message);
            let text = format!("cannot find message field `{name}` in `{owner}`");
            self.issue(span, text);
        }
        member
    }

    fn in_message_set(&mut self, member: Symbol, span: Span) {
        let found = container(self.links, self.program, member);
        let Some(ty) = found.filter(|ty| ty.kind == SymbolKind::Message) else {
            return;
        };
        let linked = self.links.get(ty.unit).and_then(Option::as_ref);
        if let Some((unit, linked)) = self.program.units.get(ty.unit).zip(linked)
            && is_set(unit, &linked.options, ty.at)
        {
            let name = self.program.full_name(member);
            let text = format!(
                "field `{name}` may not be used in an option: it uses 'message set wire format' legacy proto1 feature which is not supported"
            );
            self.issue(span, text);
        }
    }

    fn first(&mut self, member: Symbol, span: Span) {
        if member.kind != SymbolKind::Field {
            return;
        }
        match super::names::last_name(self.program.full_name(member)) {
            "map_entry" => self.issue(span, "`map_entry` cannot be set explicitly"),
            "uninterpreted_option" => {
                self.issue(span, "`uninterpreted_option` cannot be set explicitly");
            }
            "features" if self.unit.edition < Edition::Edition2023 => {
                self.issue(
                    span,
                    format!("`features` cannot be set in {}", self.unit.edition.name()),
                );
            }
            _ => {}
        }
    }

    fn pseudo(&mut self, option: &OptionUse<'_>, at: usize, default: bool, is_last: bool) {
        let Some(value) = option.value.filter(|_| is_last) else {
            return;
        };
        let own = Symbol {
            kind: SymbolKind::Field,
            unit: self.at,
            at,
        };
        let json = "google.protobuf.FieldDescriptorProto.json_name";
        let member = if default {
            Some(own)
        } else {
            self.program
                .symbol(json)
                .find(|symbol| symbol.kind == SymbolKind::Field)
        };
        let Some(member) = member else { return };
        let span = option.path.span(self.tokens());
        if !self.pseudo.insert((at, default)) {
            self.set_again(span, member, member, true);
            return;
        }
        let goal = Goal {
            member,
            ty: self.element(member),
            option,
            text: false,
        };
        if self.value(goal, value, &mut Vec::new(), 0) && default {
            self.default(option, own);
        }
    }

    fn default(&mut self, option: &OptionUse<'_>, member: Symbol) {
        if self.unit.edition == Edition::Proto3 {
            self.issue(self.option_span(option), "custom default in \"proto3\"");
        }
        let element = self.element(member);
        let is_message = matches!(element, Found::Symbol(ty) if ty.kind == SymbolKind::Message);
        let def = self.program.member(member).and_then(|member| member.def);
        let ty = def.and_then(|def| def.ty.as_ref());
        if (is_message || self.program.is_repeated(member))
            && let Some(ty) = ty
        {
            let found = self.describe(element);
            let text = format!("expected singular scalar- or enum-typed field, found {found}");
            self.issue(ty.without_prefixes().span(self.tokens()), text);
        }
    }

    fn lookup(&mut self, scope: &str, name: &str, span: Span) -> Found {
        let (found, issues) = self
            .program
            .resolve(self.at, self.linked, scope, name, span);
        self.issues.extend(issues);
        found
    }

    fn mismatch(&mut self, value: &Expr) -> bool {
        self.issue(value.span(self.tokens()), "mismatched types");
        false
    }
}
