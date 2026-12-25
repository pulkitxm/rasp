/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::features::Visibility;
use super::lines::Lines;
use super::names::{append, scope_of};
use crate::limit;
use crate::proto::tree::{
    Decl, Def, DefKind, Expr, File, GenericType, Import, Package, Path, Syntax, Type as TypeExpr,
};
use crate::proto::{Keyword, Number, TokenId, TokenKind, Tokens, string_value};

const MAX_DEPTH: usize = 32;
const MAX_NAMES_SIZE: usize = 100_000_000;
const MIN_INDEXED: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Edition {
    Proto2,
    Proto3,
    Edition2023,
    Edition2024,
    Edition2026,
}

impl Edition {
    pub(super) fn number(self) -> i128 {
        match self {
            Self::Proto2 => 998,
            Self::Proto3 => 999,
            Self::Edition2023 => 1000,
            Self::Edition2024 => 1001,
            Self::Edition2026 => 1002,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Proto2 => "\"proto2\"",
            Self::Proto3 => "\"proto3\"",
            Self::Edition2023 => "Edition 2023",
            Self::Edition2024 => "Edition 2024",
            Self::Edition2026 => "Edition 2026",
        }
    }
}

#[derive(Debug)]
pub(super) struct ImportDecl<'a> {
    pub(super) decl: &'a Import,
    pub(super) path: String,
    pub(super) public: bool,
    pub(super) option: bool,
}

#[derive(Debug)]
pub(super) struct Type<'a> {
    pub(super) def: &'a Def,
    pub(super) name: String,
    pub(super) full_name: String,
    pub(super) parent: Option<usize>,
    pub(super) is_enum: bool,
    pub(super) map_field: Option<usize>,
    pub(super) visibility: Option<Keyword>,
    pub(super) members: Vec<usize>,
    pub(super) extends: Vec<usize>,
    pub(super) oneofs: Vec<usize>,
    pub(super) nested: Vec<usize>,
    names: HashMap<String, usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MemberKind {
    Field,
    Extension,
    EnumValue,
}

#[derive(Debug)]
pub(super) struct Member<'a> {
    pub(super) def: Option<&'a Def>,
    pub(super) name: String,
    pub(super) full_name: String,
    pub(super) parent: Option<usize>,
    pub(super) oneof: Option<usize>,
    pub(super) extend: Option<usize>,
    pub(super) kind: MemberKind,
    pub(super) group: bool,
    pub(super) entry: Option<usize>,
}

#[derive(Debug)]
pub(super) struct Oneof<'a> {
    pub(super) def: &'a Def,
    pub(super) name: String,
    pub(super) full_name: String,
    pub(super) parent: usize,
    pub(super) members: usize,
}

#[derive(Debug)]
pub(super) struct Extend<'a> {
    pub(super) def: &'a Def,
    pub(super) parent: Option<usize>,
    pub(super) members: Vec<usize>,
}

#[derive(Debug)]
pub(super) struct Service<'a> {
    pub(super) def: &'a Def,
    pub(super) name: String,
    pub(super) full_name: String,
    pub(super) methods: Vec<usize>,
}

#[derive(Debug)]
pub(super) struct Method<'a> {
    pub(super) def: &'a Def,
    pub(super) name: String,
    pub(super) full_name: String,
}

#[derive(Debug)]
pub(super) struct Unit<'a> {
    pub(super) path: &'a str,
    pub(super) file: &'a File<'a>,
    pub(super) lines: Lines<'a>,
    pub(super) syntax: Option<&'a Syntax>,
    pub(super) edition: Edition,
    pub(super) package: String,
    pub(super) package_decl: Option<&'a Package>,
    pub(super) imports: Vec<ImportDecl<'a>>,
    pub(super) options: Vec<&'a Def>,
    pub(super) top: Vec<usize>,
    pub(super) types: Vec<Type<'a>>,
    pub(super) members: Vec<Member<'a>>,
    pub(super) oneofs: Vec<Oneof<'a>>,
    pub(super) extends: Vec<Extend<'a>>,
    pub(super) services: Vec<Service<'a>>,
    pub(super) methods: Vec<Method<'a>>,
    pub(super) visibility: Visibility,
    names_size: usize,
}

#[derive(Clone, Copy)]
enum Parent {
    File,
    Type(usize),
    Extend(usize),
    Oneof(usize, usize),
    Service(usize),
}

pub(super) fn bytes_of(tokens: &Tokens<'_>, token: TokenId) -> Vec<u8> {
    let (first, last) = tokens.ends(token);
    let mut bytes = string_value(tokens.text(first));
    if first != last {
        let mut inner = tokens.children(token);
        while let Some(part) = inner.next(tokens) {
            bytes.extend(string_value(tokens.text(part)));
        }
        bytes.extend(string_value(tokens.text(last)));
    }
    bytes
}

pub(super) fn text_of(tokens: &Tokens<'_>, token: TokenId) -> String {
    String::from_utf8_lossy(&bytes_of(tokens, token)).into_owned()
}

pub(super) fn string_of(tokens: &Tokens<'_>, expr: &Expr) -> Option<String> {
    let Expr::Literal(token) = expr else {
        return None;
    };
    (tokens.kind(*token) == TokenKind::String).then(|| text_of(tokens, *token))
}

fn exact(text: &str) -> Option<i128> {
    let (digits, exponent) = text.split_once(['e', 'E'])?;
    let power = 10_i128.checked_pow(exponent.trim_start_matches('+').parse().ok()?)?;
    digits.parse::<i128>().ok()?.checked_mul(power)
}

pub(super) fn integer_of(tokens: &Tokens<'_>, expr: &Expr) -> Option<i128> {
    match expr {
        Expr::Literal(token) => {
            let text = tokens.text(*token);
            let number = Number::parse(text);
            let digits = text.get(number.prefix..)?.replace('_', "");
            if number.is_float {
                return exact(&digits);
            }
            i128::from_str_radix(&digits, number.base)
                .ok()
                .or_else(|| exact(&digits))
        }
        Expr::Prefixed(prefixed) => {
            integer_of(tokens, prefixed.expr.as_ref()?).and_then(i128::checked_neg)
        }
        _ => None,
    }
}

fn is_canonical(tokens: &Tokens<'_>, path: Path) -> bool {
    let mut last = None;
    for component in path.components(tokens) {
        let Some(name) = component.name else {
            return false;
        };
        let span = tokens.span(name);
        let separator = component.separator.map(|at| tokens.span(at));
        let is_joined = separator.is_none_or(|at| at.end == span.start);
        let is_next = last.is_none_or(|last| separator.is_some_and(|at| at.start == last));
        let is_tight = component.extension(tokens).is_none_or(|inner| {
            let within = inner.span(tokens);
            is_canonical(tokens, inner)
                && within.start == span.start + 1
                && within.end + 1 == span.end
        });
        if !is_joined || !is_next || !is_tight {
            return false;
        }
        last = Some(span.end);
    }
    true
}

pub(super) fn canonical(tokens: &Tokens<'_>, path: Path) -> String {
    if is_canonical(tokens, path) {
        return tokens.slice(path.span(tokens)).to_owned();
    }
    let mut output = String::new();
    for component in path.components(tokens) {
        let Some(name) = component.name else {
            continue;
        };
        if let Some(separator) = component.separator {
            output.push_str(tokens.text(separator));
        }
        if let Some(inner) = component.extension(tokens) {
            output.push('(');
            output.push_str(&canonical(tokens, inner));
            output.push(')');
        } else if tokens.kind(name) == TokenKind::Ident {
            output.push_str(tokens.text(name));
        }
    }
    output
}

pub(super) fn generic_map(ty: &TypeExpr) -> Option<&GenericType> {
    match ty.without_prefixes() {
        TypeExpr::Generic(generic) if generic.args.types.len() == 2 => Some(generic),
        _ => None,
    }
}

fn map_entry_name(field: &str) -> String {
    let mut output = String::with_capacity(field.len() + 5);
    let mut upper = true;
    for c in field.chars() {
        if c == '_' {
            upper = true;
        } else {
            output.push(if upper { c.to_ascii_uppercase() } else { c });
            upper = false;
        }
    }
    output.push_str("Entry");
    output
}

fn edition_of(tokens: &Tokens<'_>, syntax: Option<&Syntax>) -> Edition {
    let Some(syntax) = syntax else {
        return Edition::Proto2;
    };
    let name = syntax.value.as_ref().map(|value| {
        string_of(tokens, value).unwrap_or_else(|| tokens.slice(value.span(tokens)).to_owned())
    });
    match name.as_deref() {
        Some("proto2") => Edition::Proto2,
        Some("proto3") => Edition::Proto3,
        Some("2023") => Edition::Edition2023,
        Some("2024") => Edition::Edition2024,
        Some("2026") => Edition::Edition2026,
        _ if syntax.is_edition(tokens) => Edition::Edition2023,
        _ => Edition::Proto2,
    }
}

impl<'a> Unit<'a> {
    pub(super) fn import_paths(file: &File<'_>) -> Vec<String> {
        let mut waiting: Vec<&Decl> = file.decls.iter().rev().collect();
        let mut paths = Vec::new();
        while let Some(decl) = waiting.pop() {
            match decl {
                Decl::Import(import) => {
                    let path = import.path.as_ref();
                    paths.extend(path.and_then(|path| string_of(&file.tokens, path)));
                }
                Decl::Body(body) => waiting.extend(body.decls.iter().rev()),
                _ => {}
            }
        }
        paths
    }

    pub(super) fn new(path: &'a str, file: &'a File<'a>) -> Self {
        let tokens = &file.tokens;
        let syntax = file.decls.iter().find_map(|decl| match decl {
            Decl::Syntax(syntax) => Some(syntax),
            _ => None,
        });
        let package_decl = file.decls.iter().find_map(|decl| match decl {
            Decl::Package(package) => Some(package),
            _ => None,
        });
        let mut unit = Self {
            path,
            file,
            lines: Lines::new(tokens.source()),
            syntax,
            edition: edition_of(tokens, syntax),
            package: package_decl
                .and_then(|package| package.path)
                .map_or_default(|path| canonical(tokens, path)),
            package_decl,
            imports: Vec::new(),
            options: Vec::new(),
            top: Vec::new(),
            types: Vec::new(),
            members: Vec::new(),
            oneofs: Vec::new(),
            extends: Vec::new(),
            services: Vec::new(),
            methods: Vec::new(),
            visibility: Visibility::ExportAll,
            names_size: 0,
        };
        let parts = unit.package.split('.').count();
        unit.names_size = unit.package.len().saturating_mul(parts);
        if unit.has_long_names() {
            unit.package.clear();
        }
        for decl in &file.decls {
            unit.walk(decl, Parent::File, 0);
        }
        unit.visibility = Visibility::of(tokens, unit.edition, &unit.options);
        unit.map_entries();
        unit.index_names();
        unit
    }

    fn index_names(&mut self) {
        for ty in &mut self.types {
            if ty.members.len() < MIN_INDEXED {
                continue;
            }
            for at in ty.members.iter().rev() {
                if let Some(member) = self.members.get(*at) {
                    ty.names.insert(member.name.clone(), *at);
                }
            }
        }
    }

    pub(super) fn named(&self, ty: usize, name: &str) -> Option<usize> {
        let ty = self.types.get(ty)?;
        if !ty.names.is_empty() {
            return ty.names.get(name).copied();
        }
        ty.members.iter().copied().find(|at| {
            let member = self.members.get(*at);
            member.is_some_and(|member| member.name == name)
        })
    }

    pub(super) fn tokens(&self) -> &'a Tokens<'a> {
        &self.file.tokens
    }

    fn import(&mut self, decl: &'a Import) {
        let tokens = self.tokens();
        let has = |keyword| {
            decl.modifiers
                .iter()
                .any(|token| tokens.is(*token, keyword))
        };
        self.imports.push(ImportDecl {
            decl,
            path: decl
                .path
                .as_ref()
                .and_then(|path| string_of(tokens, path))
                .unwrap_or_default(),
            public: has(Keyword::Public),
            option: has(Keyword::Option),
        });
    }

    fn body(&mut self, def: &'a Def, parent: Parent, depth: usize) {
        for decl in def.body.iter().flat_map(|body| &body.decls) {
            self.walk(decl, parent, depth);
        }
    }

    fn walk(&mut self, decl: &'a Decl, parent: Parent, depth: usize) {
        if self.has_long_names() || limit::step() {
            return;
        }
        match decl {
            Decl::Import(import) => self.import(import),
            Decl::Body(body) => {
                for decl in &body.decls {
                    self.walk(decl, parent, depth);
                }
            }
            Decl::Def(def) => self.def(def, parent, depth),
            Decl::Empty(_) | Decl::Syntax(_) | Decl::Package(_) | Decl::Range(_) => {}
        }
    }

    fn type_of(&self, parent: Parent) -> Option<usize> {
        match parent {
            Parent::Type(ty) | Parent::Oneof(ty, _) => Some(ty),
            Parent::Extend(extend) => self.extends.get(extend)?.parent,
            Parent::File | Parent::Service(_) => None,
        }
    }

    fn def(&mut self, def: &'a Def, parent: Parent, depth: usize) {
        let owner = self.type_of(parent);
        match def.kind {
            DefKind::Message | DefKind::Enum | DefKind::Group => {
                if owner
                    .and_then(|ty| self.types.get(ty))
                    .is_some_and(|ty| ty.is_enum)
                {
                    return;
                }
                let index = self.add_type(def, owner);
                if def.kind == DefKind::Group {
                    self.add_member(def, parent, true);
                }
                if def.kind == DefKind::Enum {
                    self.body(def, Parent::Type(index), depth);
                } else if depth + 1 < MAX_DEPTH {
                    self.body(def, Parent::Type(index), depth + 1);
                }
            }
            DefKind::Field | DefKind::EnumValue => {
                if owner.is_some() || matches!(parent, Parent::Extend(_)) {
                    self.add_member(def, parent, false);
                }
            }
            DefKind::Oneof => {
                let Some(owner) = owner else { return };
                let name = self.name(def);
                let index = self.oneofs.len();
                let full_name = self.full_name(Some(owner), &name);
                self.oneofs.push(Oneof {
                    def,
                    full_name,
                    name,
                    parent: owner,
                    members: 0,
                });
                if let Some(ty) = self.types.get_mut(owner) {
                    ty.oneofs.push(index);
                }
                self.body(def, Parent::Oneof(owner, index), depth);
            }
            DefKind::Extend => {
                let index = self.extends.len();
                self.extends.push(Extend {
                    def,
                    parent: owner,
                    members: Vec::new(),
                });
                if let Some(ty) = owner.and_then(|ty| self.types.get_mut(ty)) {
                    ty.extends.push(index);
                }
                self.body(def, Parent::Extend(index), depth);
            }
            DefKind::Service if matches!(parent, Parent::File) => {
                let name = self.name(def);
                let index = self.services.len();
                self.services.push(Service {
                    def,
                    full_name: append(&self.package, &name),
                    name,
                    methods: Vec::new(),
                });
                self.body(def, Parent::Service(index), depth);
            }
            DefKind::Method => self.add_method(def, parent),
            DefKind::Option if matches!(parent, Parent::File) => self.options.push(def),
            DefKind::Service | DefKind::Option | DefKind::Invalid => {}
        }
    }

    fn add_method(&mut self, def: &'a Def, parent: Parent) {
        let Parent::Service(service) = parent else {
            return;
        };
        let name = self.name(def);
        let index = self.methods.len();
        if let Some(owner) = self.services.get_mut(service) {
            let full_name = append(&owner.full_name, &name);
            self.names_size += full_name.len();
            self.methods.push(Method {
                def,
                name,
                full_name,
            });
            owner.methods.push(index);
        }
    }

    fn name(&self, def: &Def) -> String {
        let tokens = self.tokens();
        def.name
            .and_then(|name| name.ident(tokens))
            .map_or_default(|ident| tokens.text(ident).to_owned())
    }

    pub(super) fn has_long_names(&self) -> bool {
        self.names_size > MAX_NAMES_SIZE
    }

    fn full_name(&mut self, parent: Option<usize>, name: &str) -> String {
        let scope = match parent.and_then(|parent| self.types.get(parent)) {
            Some(parent) if parent.is_enum => scope_of(&parent.full_name),
            Some(parent) => &parent.full_name,
            None => &self.package,
        };
        let full_name = append(scope, name);
        self.names_size += full_name.len();
        full_name
    }

    fn add_type(&mut self, def: &'a Def, parent: Option<usize>) -> usize {
        let tokens = self.tokens();
        let name = self.name(def);
        let index = self.types.len();
        let full_name = self.full_name(parent, &name);
        self.types.push(Type {
            def,
            full_name,
            name,
            parent,
            is_enum: def.kind == DefKind::Enum,
            map_field: None,
            visibility: def.ty.as_ref().and_then(|ty| {
                ty.prefixes()
                    .filter_map(|prefix| tokens.keyword(prefix))
                    .find(|keyword| keyword.is_type_modifier())
            }),
            members: Vec::new(),
            extends: Vec::new(),
            oneofs: Vec::new(),
            nested: Vec::new(),
            names: HashMap::new(),
        });
        match parent.and_then(|parent| self.types.get_mut(parent)) {
            Some(parent) => parent.nested.push(index),
            None => self.top.push(index),
        }
        index
    }

    fn add_member(&mut self, def: &'a Def, parent: Parent, group: bool) {
        let owner = self.type_of(parent);
        let mut name = self.name(def);
        if group {
            name = name.to_lowercase();
        }
        let index = self.members.len();
        let (oneof, extend) = match parent {
            Parent::Oneof(_, oneof) => (Some(oneof), None),
            Parent::Extend(extend) => (None, Some(extend)),
            Parent::File | Parent::Type(_) | Parent::Service(_) => (None, None),
        };
        if let Some(oneof) = oneof.and_then(|oneof| self.oneofs.get_mut(oneof)) {
            oneof.members += 1;
        }
        let full_name = self.full_name(owner, &name);
        self.members.push(Member {
            def: Some(def),
            full_name,
            name,
            parent: owner,
            oneof,
            extend,
            kind: if extend.is_some() {
                MemberKind::Extension
            } else if def.kind == DefKind::EnumValue {
                MemberKind::EnumValue
            } else {
                MemberKind::Field
            },
            group,
            entry: None,
        });
        if let Some(extend) = extend.and_then(|extend| self.extends.get_mut(extend)) {
            extend.members.push(index);
        } else if let Some(owner) = owner.and_then(|owner| self.types.get_mut(owner)) {
            owner.members.push(index);
        }
    }

    fn map_entries(&mut self) {
        let mut changed = Vec::new();
        for index in 0..self.members.len() {
            let Some(member) = self.members.get(index) else {
                continue;
            };
            let Some(def) = member.def else { continue };
            if member.kind == MemberKind::EnumValue
                || def.ty.as_ref().and_then(generic_map).is_none()
            {
                continue;
            }
            let parent = member.parent;
            let name = map_entry_name(&member.name);
            let full_name = self.full_name(parent, &name);
            let ty = self.types.len();
            let mut fields = Vec::new();
            for name in ["key", "value"] {
                fields.push(self.members.len());
                self.members.push(Member {
                    def: None,
                    name: name.to_owned(),
                    full_name: append(&full_name, name),
                    parent: Some(ty),
                    oneof: None,
                    extend: None,
                    kind: MemberKind::Field,
                    group: false,
                    entry: None,
                });
            }
            if let Some(member) = self.members.get_mut(index) {
                member.entry = Some(ty);
            }
            self.types.push(Type {
                def,
                name,
                full_name,
                parent,
                is_enum: false,
                map_field: Some(index),
                visibility: None,
                members: fields,
                extends: Vec::new(),
                oneofs: Vec::new(),
                nested: Vec::new(),
                names: HashMap::new(),
            });
            match parent.and_then(|parent| self.types.get_mut(parent)) {
                Some(owner) => {
                    owner.nested.push(ty);
                    changed.extend(parent);
                }
                None => self.top.push(ty),
            }
        }
        changed.dedup();
        let tokens = self.tokens();
        for parent in changed {
            let mut nested = self
                .types
                .get_mut(parent)
                .map_or_default(|ty| std::mem::take(&mut ty.nested));
            nested.sort_by_key(|ty| self.types.get(*ty).map(|ty| ty.def.span(tokens).start));
            if let Some(ty) = self.types.get_mut(parent) {
                ty.nested = nested;
            }
        }
    }
}
