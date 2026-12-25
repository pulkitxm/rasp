/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use super::features::{Features, Visibility};
use super::locate::{is_scalar, scalar_of};
use super::names::{append, scope_of};
use super::option::{OptionUse, Options, collect};
use super::table::Table;
use super::unit::{Member, Unit, canonical, generic_map};
use crate::limit;
use crate::proto::tree::{Expr, FieldExpr, Path, Type as TypeExpr, TypeList};
use crate::proto::{Keyword, Span, Tokens};

const MAX_EXPR_DEPTH: usize = 64;
const LAST_VISIBLE: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum SymbolKind {
    Package,
    Message,
    Enum,
    Field,
    EnumValue,
    Extension,
    Oneof,
    Service,
    Method,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Symbol {
    pub(super) kind: SymbolKind,
    pub(super) unit: usize,
    pub(super) at: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Found {
    Scalar(Keyword),
    Symbol(Symbol),
    Missing,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Issue {
    pub(super) span: Span,
    pub(super) message: String,
    pub(super) unit: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Unit(usize),
    Missing,
    Unknown,
}

#[derive(Debug)]
pub(super) struct Linked<'a> {
    pub(super) targets: Vec<Target>,
    pub(super) used: Vec<bool>,
    pub(super) reached: BTreeSet<usize>,
    pub(super) members: Vec<Found>,
    pub(super) extendees: Vec<Found>,
    pub(super) extended: Vec<Found>,
    pub(super) requests: Vec<Found>,
    pub(super) responses: Vec<Found>,
    pub(super) options: Options<'a>,
    pub(super) features: Features<'a>,
    pub(super) issues: Vec<Issue>,
    pub(super) unknown: bool,
    pub(super) has_unknown_name: bool,
}

#[derive(Debug, Default)]
struct Visible {
    seen: HashMap<usize, Seen>,
    unknown: bool,
}

type LastVisible = Mutex<Option<(usize, Arc<Visible>)>>;

#[derive(Debug)]
pub(super) struct Program<'a> {
    pub(super) units: Vec<Unit<'a>>,
    symbols: Table,
    packages: HashMap<String, Vec<usize>>,
    pub(super) repeated: Vec<String>,
    repeats: Vec<Vec<(usize, Symbol)>>,
    pub(super) targets: Vec<Vec<Target>>,
    last_visible: [LastVisible; LAST_VISIBLE],
}

#[derive(Debug, Clone, Copy)]
struct Seen {
    cause: usize,
    option_only: bool,
}

pub(super) fn after_slash(tokens: &Tokens<'_>, span: Span) -> Span {
    let text = tokens.slice(span);
    let name = text.rsplit('/').next().unwrap_or(text).trim_start();
    Span {
        start: span.end - name.len(),
        ..span
    }
}

struct Linker<'p, 'a> {
    program: &'p Program<'a>,
    at: usize,
    unit: &'p Unit<'a>,
    visible: Arc<Visible>,
    used: Vec<bool>,
    reached: BTreeSet<usize>,
    unknown: bool,
    has_unknown_name: bool,
    issues: Vec<Issue>,
    keys: HashMap<usize, Found>,
}

#[derive(Clone, Copy)]
struct Want {
    kinds: &'static [SymbolKind],
    skip: bool,
    noun: &'static str,
    options: bool,
    quiet: bool,
}

const TYPE: Want = Want {
    kinds: &[SymbolKind::Message, SymbolKind::Enum],
    skip: true,
    noun: "type",
    options: false,
    quiet: false,
};
const MESSAGE: Want = Want {
    kinds: &[SymbolKind::Message],
    skip: false,
    noun: "message type",
    ..TYPE
};
const EXTENSION: Want = Want {
    kinds: &[SymbolKind::Field, SymbolKind::Extension],
    skip: false,
    noun: "message extension",
    options: true,
    quiet: false,
};
const SYMBOL: Want = Want {
    kinds: &[
        SymbolKind::Package,
        SymbolKind::Message,
        SymbolKind::Enum,
        SymbolKind::Field,
        SymbolKind::EnumValue,
        SymbolKind::Extension,
        SymbolKind::Oneof,
        SymbolKind::Service,
        SymbolKind::Method,
    ],
    skip: false,
    noun: "symbol",
    options: false,
    quiet: false,
};
const QUIET: Want = Want {
    quiet: true,
    ..SYMBOL
};
const KEY: Want = Want {
    quiet: true,
    ..EXTENSION
};
const ANY: Want = Want {
    kinds: &[SymbolKind::Message],
    skip: true,
    options: true,
    ..MESSAGE
};

impl SymbolKind {
    pub(super) fn noun(self) -> &'static str {
        match self {
            Self::Package => "`package` declaration",
            Self::Message => "message type",
            Self::Enum => "enum type",
            Self::Field => "message field",
            Self::EnumValue => "enum value",
            Self::Extension => "message extension",
            Self::Oneof => "oneof definition",
            Self::Service => "service definition",
            Self::Method => "service method",
        }
    }

    fn is_type(self) -> bool {
        matches!(self, Self::Message | Self::Enum)
    }

    fn is_scope(self) -> bool {
        matches!(self, Self::Package | Self::Message)
    }
}

impl<'a> Program<'a> {
    pub(super) fn new(units: Vec<Unit<'a>>, targets: Vec<Vec<Target>>, bytes: usize) -> Self {
        let mut program = Self {
            symbols: Table::new(&units, bytes),
            units,
            packages: HashMap::new(),
            repeated: Vec::new(),
            repeats: Vec::new(),
            targets,
            last_visible: Default::default(),
        };
        program.add_packages();
        let mut repeated = BTreeSet::new();
        for symbols in program.symbols.lists().filter(|list| list.len() > 1) {
            let mut names = HashSet::new();
            for symbol in symbols {
                let name = program.full_name(*symbol);
                if !names.insert(name) {
                    repeated.insert(name.to_owned());
                }
            }
        }
        for name in program.packages.keys() {
            if program.declared(name).next().is_some() {
                repeated.insert(name.clone());
            }
        }
        program.repeated = repeated.into_iter().collect();
        let mut repeats = vec![Vec::new(); program.units.len()];
        for (name_at, name) in program.repeated.iter().enumerate() {
            for symbol in program.symbol(name) {
                if let Some(repeats) = repeats.get_mut(symbol.unit) {
                    repeats.push((name_at, symbol));
                }
            }
        }
        program.repeats = repeats;
        program
    }

    fn add_packages(&mut self) {
        for (unit_at, unit) in self.units.iter().enumerate() {
            let mut package = unit.package.as_str();
            while !package.is_empty() && !limit::step() {
                if let Some(units) = self.packages.get_mut(package) {
                    units.push(unit_at);
                } else {
                    self.packages.insert(package.to_owned(), vec![unit_at]);
                }
                package = scope_of(package);
            }
        }
    }

    pub(super) fn bytes_of(&self, units: &[usize]) -> usize {
        let units = units.iter().filter_map(|at| self.units.get(*at));
        units.map(|unit| unit.tokens().source().len()).sum()
    }

    pub(super) fn full_name(&self, symbol: Symbol) -> &str {
        let Some(unit) = self.units.get(symbol.unit) else {
            return "";
        };
        let at = symbol.at;
        match symbol.kind {
            SymbolKind::Package => return unit.package.get(..at).unwrap_or_default(),
            SymbolKind::Message | SymbolKind::Enum => unit.types.get(at).map(|ty| &ty.full_name),
            SymbolKind::Field | SymbolKind::EnumValue | SymbolKind::Extension => {
                unit.members.get(at).map(|member| &member.full_name)
            }
            SymbolKind::Oneof => unit.oneofs.get(at).map(|oneof| &oneof.full_name),
            SymbolKind::Service => unit.services.get(at).map(|service| &service.full_name),
            SymbolKind::Method => unit.methods.get(at).map(|method| &method.full_name),
        }
        .map_or("", String::as_str)
    }

    fn declared(&self, name: &str) -> impl Iterator<Item = Symbol> {
        let symbols = self.symbols.get(name).iter().copied();
        symbols.filter(move |symbol| self.full_name(*symbol) == name)
    }

    pub(super) fn symbol(&self, name: &str) -> impl Iterator<Item = Symbol> {
        let at = name.len();
        let packages = self.packages.get(name).into_iter().flatten();
        packages
            .map(move |unit| Symbol {
                kind: SymbolKind::Package,
                unit: *unit,
                at,
            })
            .chain(self.declared(name))
    }

    pub(super) fn member(&self, symbol: Symbol) -> Option<&Member<'a>> {
        matches!(
            symbol.kind,
            SymbolKind::Field | SymbolKind::EnumValue | SymbolKind::Extension
        )
        .then(|| self.units.get(symbol.unit)?.members.get(symbol.at))
        .flatten()
    }

    pub(super) fn is_repeated(&self, member: Symbol) -> bool {
        let (Some(unit), Some(found)) = (self.units.get(member.unit), self.member(member)) else {
            return false;
        };
        let tokens = unit.tokens();
        let ty = found.def.and_then(|def| def.ty.as_ref());
        found.entry.is_some()
            || ty.is_some_and(|ty| {
                ty.prefixes()
                    .any(|prefix| tokens.is(prefix, Keyword::Repeated))
            })
    }

    fn linker<'p>(&'p self, at: usize, linked: &Linked<'a>) -> Option<Linker<'p, 'a>> {
        Some(Linker {
            program: self,
            at,
            unit: self.units.get(at)?,
            visible: self.visible(at),
            used: Vec::new(),
            reached: BTreeSet::new(),
            unknown: linked.unknown,
            has_unknown_name: false,
            issues: Vec::new(),
            keys: HashMap::new(),
        })
    }

    pub(super) fn resolve(
        &self,
        at: usize,
        linked: &Linked<'a>,
        scope: &str,
        name: &str,
        span: Span,
    ) -> (Found, Vec<Issue>) {
        self.linker(at, linked)
            .map_or((Found::Unknown, Vec::new()), |mut linker| {
                let found = linker.resolve(scope, name, span, SYMBOL);
                (found, linker.issues)
            })
    }

    pub(super) fn definition(&self, symbol: Symbol) -> Option<Span> {
        let unit = self.units.get(symbol.unit)?;
        let tokens = unit.tokens();
        let at = symbol.at;
        let def = match symbol.kind {
            SymbolKind::Package => return Some(unit.package_decl?.span(tokens)),
            SymbolKind::Message | SymbolKind::Enum => {
                let ty = unit.types.get(at)?;
                if ty.map_field.is_some() {
                    return Some(ty.def.ty.as_ref()?.without_prefixes().span(tokens));
                }
                ty.def
            }
            SymbolKind::Field | SymbolKind::EnumValue | SymbolKind::Extension => {
                unit.members.get(at)?.def?
            }
            SymbolKind::Oneof => unit.oneofs.get(at)?.def,
            SymbolKind::Service => unit.services.get(at)?.def,
            SymbolKind::Method => unit.methods.get(at)?.def,
        };
        Some(def.name?.span(tokens))
    }

    fn find_visible(&self, own: usize) -> Visible {
        let mut visible = Visible::default();
        let (Some(unit), Some(targets)) = (self.units.get(own), self.targets.get(own)) else {
            return visible;
        };
        let imports = || unit.imports.iter().zip(targets).enumerate();
        let mut order: Vec<_> = imports().filter(|(_, (import, _))| import.public).collect();
        order.extend(imports().filter(|(_, (import, _))| !import.public));
        let mut direct = Vec::new();
        for (index, (import, target)) in order {
            match target {
                Target::Unit(next) => {
                    visible.seen.entry(*next).or_insert(Seen {
                        cause: index,
                        option_only: import.option,
                    });
                    direct.push((index, *next, import.option));
                }
                Target::Unknown => visible.unknown = true,
                Target::Missing => {}
            }
        }
        for (cause, unit, option_only) in direct {
            if limit::step() {
                break;
            }
            let (closure, unknown) = self.public_closure(unit);
            visible.unknown |= unknown;
            for next in closure {
                let seen = visible
                    .seen
                    .entry(next)
                    .or_insert(Seen { cause, option_only });
                seen.option_only &= option_only;
            }
        }
        visible.seen.remove(&own);
        visible
    }

    fn visible(&self, at: usize) -> Arc<Visible> {
        let Some(last) = self.last_visible.get(at % LAST_VISIBLE) else {
            return Arc::new(self.find_visible(at));
        };
        let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((known, visible)) = &*last
            && *known == at
        {
            return Arc::clone(visible);
        }
        let visible = Arc::new(self.find_visible(at));
        *last = Some((at, Arc::clone(&visible)));
        visible
    }

    pub(super) fn repeated_in_sight(&self, at: usize) -> BTreeMap<&str, Vec<Symbol>> {
        let visible = self.visible(at);
        let others = visible.seen.keys().copied().filter(|unit| *unit != at);
        let mut found: BTreeMap<&str, Vec<Symbol>> = BTreeMap::new();
        for unit in std::iter::once(at).chain(others) {
            for (name, symbol) in self.repeats.get(unit).into_iter().flatten() {
                if let Some(name) = self.repeated.get(*name) {
                    found.entry(name).or_default().push(*symbol);
                }
            }
        }
        found
    }

    fn public_closure(&self, unit: usize) -> (HashSet<usize>, bool) {
        let (found, unknown) = self.public_imports(unit);
        (found, unknown.is_some())
    }

    pub(super) fn public_imports(&self, unit: usize) -> (HashSet<usize>, Option<[usize; 2]>) {
        let mut found = HashSet::new();
        let mut unknown = None;
        let mut waiting = vec![unit];
        while let Some(at) = waiting.pop() {
            if limit::step() {
                break;
            }
            let imports = self.units.get(at).map_or(&[][..], |unit| &unit.imports);
            let targets = self.targets.get(at).map_or(&[][..], Vec::as_slice);
            for (index, (import, target)) in imports.iter().zip(targets).enumerate() {
                match target {
                    Target::Unit(next) if import.public && found.insert(*next) => {
                        waiting.push(*next);
                    }
                    Target::Unknown if import.public => {
                        unknown.get_or_insert([at, index]);
                    }
                    Target::Unit(_) | Target::Missing | Target::Unknown => {}
                }
            }
        }
        (found, unknown)
    }

    pub(super) fn link(&self, at: usize) -> Option<Linked<'a>> {
        let unit = self.units.get(at)?;
        let targets = self.targets.get(at)?.clone();
        let mut linker = Linker {
            program: self,
            at,
            unit,
            visible: self.visible(at),
            used: vec![false; targets.len()],
            reached: BTreeSet::new(),
            unknown: false,
            has_unknown_name: false,
            issues: Vec::new(),
            keys: HashMap::new(),
        };
        linker.unknown = linker.visible.unknown;
        let members = (0..unit.members.len())
            .map(|member| linker.member(member))
            .collect();
        let mut extended = Vec::new();
        let extendees = unit
            .extends
            .iter()
            .map(|extend| {
                let scope = extend
                    .parent
                    .and_then(|parent| unit.types.get(parent))
                    .map_or(&unit.package, |parent| &parent.full_name);
                let Some(name) = extend.def.name else {
                    extended.push(Found::Missing);
                    return Found::Missing;
                };
                let found = linker.path(scope, name, MESSAGE);
                extended.push(if found == Found::Missing {
                    linker.path(scope, name, QUIET)
                } else {
                    found
                });
                found
            })
            .collect();
        let mut requests = Vec::new();
        let mut responses = Vec::new();
        for method in &unit.methods {
            let scope = scope_of(&method.full_name);
            let signature = method.def.signature.as_ref();
            let inputs = signature.and_then(|signature| signature.inputs.as_ref());
            let outputs = signature.and_then(|signature| signature.outputs.as_ref());
            requests.push(linker.first_type(scope, inputs));
            responses.push(linker.first_type(scope, outputs));
        }
        let mut options = collect(unit);
        for option in &mut options.list {
            linker.option(option);
        }
        for (import, used) in unit.imports.iter().zip(&mut linker.used) {
            *used |= import.public;
        }
        Some(Linked {
            targets,
            used: linker.used,
            reached: linker.reached,
            members,
            extendees,
            extended,
            requests,
            responses,
            features: Features::new(unit, &options.list),
            options,
            issues: linker.issues,
            unknown: linker.unknown,
            has_unknown_name: linker.has_unknown_name,
        })
    }
}

fn relative(outer: &str, package: &str) -> bool {
    package
        .strip_prefix(outer)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

impl<'a> Linker<'_, 'a> {
    fn tokens(&self) -> &'a Tokens<'a> {
        self.unit.tokens()
    }

    fn mark(&mut self, unit: usize) {
        let cause = self.visible.seen.get(&unit).map(|seen| seen.cause);
        if let Some(used) = cause.and_then(|cause| self.used.get_mut(cause)) {
            *used = true;
            self.reached.insert(unit);
        }
    }

    fn is_exported(&self, symbol: Symbol) -> bool {
        if symbol.unit == self.at || !symbol.kind.is_type() {
            return true;
        }
        let Some(unit) = self.program.units.get(symbol.unit) else {
            return true;
        };
        let Some(ty) = unit.types.get(symbol.at) else {
            return true;
        };
        match ty.visibility {
            _ if ty.map_field.is_some() => true,
            Some(keyword) => keyword == Keyword::Export,
            None => match unit.visibility {
                Visibility::ExportAll => true,
                Visibility::ExportTop => ty.parent.is_none(),
                Visibility::LocalAll | Visibility::Strict => false,
            },
        }
    }

    fn sees(&self, unit: usize) -> bool {
        unit == self.at || self.visible.seen.contains_key(&unit)
    }

    fn package(&self, name: &str) -> Option<Symbol> {
        let units = self.program.packages.get(name)?;
        let own = relative(name, &self.unit.package).then_some(self.at);
        let unit = own.or_else(|| units.iter().copied().find(|unit| self.sees(*unit)))?;
        Some(Symbol {
            kind: SymbolKind::Package,
            unit,
            at: name.len(),
        })
    }

    fn lookup(&self, name: &str) -> Option<Symbol> {
        self.package(name).or_else(|| {
            self.program
                .declared(name)
                .find(|symbol| self.sees(symbol.unit))
        })
    }

    fn search(&self, scope: &str, name: &str, want: Want) -> (Option<Symbol>, bool) {
        let (first, rest) = match name.split_once('.') {
            Some((first, rest)) => (first, Some(rest)),
            None => (name, None),
        };
        let mut scope = Some(scope);
        let mut last = None;
        let mut full_name = String::with_capacity(scope.map_or(0, str::len) + first.len() + 1);
        while let Some(current) = scope {
            if limit::step() {
                break;
            }
            full_name.clear();
            full_name.push_str(current);
            if !current.is_empty() {
                full_name.push('.');
            }
            full_name.push_str(first);
            if let Some(symbol) = self.lookup(&full_name) {
                last = Some(symbol);
                let accepted = if rest.is_some() {
                    symbol.kind.is_scope()
                } else {
                    !want.skip || want.kinds.contains(&symbol.kind)
                };
                if accepted && self.is_exported(symbol) {
                    break;
                }
            }
            scope = (!current.is_empty()).then(|| scope_of(current));
        }
        let Some(rest) = rest else {
            return (last, true);
        };
        let mut current = scope.unwrap_or_default();
        let whole = append(current, &append(first, rest));
        if let Some(symbol) = self.lookup(&whole) {
            return (Some(symbol), true);
        }
        loop {
            if current.is_empty() || limit::step() {
                return (None, false);
            }
            current = scope_of(current);
            if let Some(symbol) = self.lookup(&append(current, name)) {
                return (Some(symbol), false);
            }
        }
    }

    fn resolve(&mut self, scope: &str, name: &str, span: Span, want: Want) -> Found {
        if limit::step() {
            return Found::Unknown;
        }
        if !want.options
            && let Some(keyword) = Keyword::from_word(name).filter(|word| is_scalar(*word))
        {
            if want.kinds.len() == 1 {
                self.wrong(span, want, "scalar type", name);
            }
            return Found::Scalar(keyword);
        }
        let (symbol, exact) = match name.strip_prefix('.') {
            Some(absolute) => (self.lookup(absolute), true),
            None => self.search(scope, name, want),
        };
        if let Some(symbol) = symbol {
            self.mark(symbol.unit);
        }
        let Some(symbol) = symbol else {
            return self.missing(span, name, want);
        };
        if !want.kinds.contains(&symbol.kind) {
            if self.unknown {
                return self.unknown_name(want);
            }
            let full_name = self.program.full_name(symbol);
            self.wrong(span, want, symbol.kind.noun(), full_name);
            return Found::Missing;
        }
        if !exact {
            return self.missing(span, name, want);
        }
        let option_only = self
            .visible
            .seen
            .get(&symbol.unit)
            .is_some_and(|seen| seen.option_only);
        if !self.is_exported(symbol) {
            let noun = symbol.kind.noun();
            let full_name = self.program.full_name(symbol);
            self.issue(span, want, format!("found unexported {noun} `{full_name}`"));
        } else if option_only && !want.options {
            self.issue(
                span,
                want,
                format!("`{name}` is only imported for use in options"),
            );
        }
        Found::Symbol(symbol)
    }

    fn issue(&mut self, span: Span, want: Want, message: String) {
        if !want.quiet {
            self.issues.push(Issue {
                span,
                message,
                unit: None,
            });
        }
    }

    fn wrong(&mut self, span: Span, want: Want, noun: &str, name: &str) {
        let wanted = want.noun;
        let message = format!("expected {wanted}, found {noun} `{name}`");
        self.issue(span, want, message);
    }

    const fn unknown_name(&mut self, want: Want) -> Found {
        self.has_unknown_name |= !want.quiet;
        Found::Unknown
    }

    fn missing(&mut self, span: Span, name: &str, want: Want) -> Found {
        if self.unknown {
            return self.unknown_name(want);
        }
        self.issue(span, want, format!("cannot find `{name}` in this scope"));
        Found::Missing
    }

    fn path(&mut self, scope: &str, path: Path, want: Want) -> Found {
        let tokens = self.tokens();
        let name = canonical(tokens, path);
        self.resolve(scope, &name, path.span(tokens), want)
    }

    fn type_path(&mut self, scope: &str, ty: &TypeExpr, want: Want) -> Found {
        match ty.without_prefixes() {
            TypeExpr::Path(path) => self.path(scope, *path, want),
            TypeExpr::Generic(_) | TypeExpr::Prefixed(_) => Found::Missing,
        }
    }

    fn first_type(&mut self, scope: &str, list: Option<&TypeList>) -> Found {
        list.and_then(|list| list.types.first())
            .map_or(Found::Missing, |item| {
                self.type_path(scope, &item.value, MESSAGE)
            })
    }

    fn member(&mut self, at: usize) -> Found {
        let unit = self.unit;
        let Some(member) = unit.members.get(at) else {
            return Found::Missing;
        };
        let scope = scope_of(&member.full_name);
        let Some(def) = member.def else {
            let map = member
                .parent
                .and_then(|parent| unit.types.get(parent))
                .and_then(|entry| entry.def.ty.as_ref())
                .and_then(generic_map);
            let index = usize::from(member.name == "value");
            return map
                .and_then(|map| map.args.types.get(index))
                .map_or(Found::Missing, |item| {
                    self.type_path(scope, &item.value, TYPE)
                });
        };
        let owner = member.parent.and_then(|parent| unit.types.get(parent));
        if member.extend.is_none() && owner.is_none_or(|owner| owner.is_enum) {
            return Found::Missing;
        }
        if member.group {
            return def
                .name
                .map_or(Found::Missing, |name| self.path(scope, name, TYPE));
        }
        if let Some(keyword) = scalar_of(self.tokens(), def) {
            return Found::Scalar(keyword);
        }
        let Some(ty) = &def.ty else {
            return Found::Missing;
        };
        if generic_map(ty).is_some() {
            return member.entry.map_or(Found::Missing, |entry| {
                Found::Symbol(Symbol {
                    kind: SymbolKind::Message,
                    unit: self.at,
                    at: entry,
                })
            });
        }
        self.type_path(scope, ty, TYPE)
    }

    fn option(&mut self, option: &mut OptionUse<'_>) {
        let before = self.issues.len();
        let tokens = self.tokens();
        for component in option.path.components(tokens) {
            if let Some(extension) = component.extension(tokens) {
                let found = self.path(&option.scope, extension, EXTENSION);
                option.extensions.push(found);
            }
        }
        if let Some(value) = option.value {
            self.value(&option.scope, value, 0);
        }
        option.keys = std::mem::take(&mut self.keys);
        option.issues = self.issues.split_off(before);
    }

    fn value(&mut self, scope: &str, value: &Expr, depth: usize) {
        if depth > MAX_EXPR_DEPTH {
            return;
        }
        match value {
            Expr::Array(array) => {
                for element in &array.elements {
                    self.value(scope, &element.value, depth + 1);
                }
            }
            Expr::Dict(dict) => {
                for field in &dict.fields {
                    self.field(scope, &field.value, depth);
                }
            }
            Expr::Field(field) => self.field(scope, field, depth),
            Expr::Literal(_) | Expr::Path(_) | Expr::Prefixed(_) | Expr::Range(_) => {}
        }
    }

    fn field(&mut self, scope: &str, field: &FieldExpr, depth: usize) {
        if let Some(Expr::Array(key)) = &field.key
            && let Some(Expr::Path(path)) = key.elements.first().map(|key| &key.value)
        {
            let tokens = self.tokens();
            let name = canonical(tokens, *path);
            let span = path.span(tokens);
            let found = match name.rsplit_once('/') {
                Some((_, name)) => self.resolve(scope, name, after_slash(tokens, span), ANY),
                None => self.resolve(scope, &name, span, KEY),
            };
            self.has_unknown_name |= found == Found::Unknown;
            self.keys.insert(span.start, found);
        }
        if let Some(value) = &field.value {
            self.value(scope, value, depth + 1);
        }
    }
}
