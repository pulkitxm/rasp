/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;
use std::rc::Rc;

use super::assign::{Mapping, most_general};
use super::ast::{ACCUMULATOR, Constant, Expr, FieldEntry, Fold, Id, Issues, Node, Places};
use super::library::Overload;
use super::scope::{Meaning, Scope};
use super::types::{Kind, Type, show_all};

#[derive(Debug, Default)]
pub(super) struct Facts {
    pub(super) types: HashMap<Id, Type>,
    pub(super) meanings: HashMap<Id, Meaning>,
}

pub(super) struct TypeChecker<'c, 'e> {
    pub(super) scope: Scope<'e>,
    pub(super) places: &'c Places,
    pub(super) issues: Issues,
    pub(super) facts: Facts,
    mapping: Mapping,
    variables: usize,
    is_cut: bool,
}

fn simple(kind: Kind) -> Type {
    Type::simple(kind)
}

pub(super) fn qualified(expr: &Expr) -> Option<Vec<Rc<str>>> {
    let mut names = Vec::new();
    let mut current = expr;
    loop {
        match &current.node {
            Node::Ident(name) => {
                names.push(name.clone());
                names.reverse();
                return Some(names);
            }
            Node::Select {
                operand,
                field,
                test: false,
            } => {
                names.push(field.clone());
                current = operand;
            }
            _ => return None,
        }
    }
}

fn literal(constant: &Constant) -> Type {
    simple(match constant {
        Constant::Null => Kind::Null,
        Constant::Bool(_) => Kind::Bool,
        Constant::Int(_) => Kind::Int,
        Constant::Uint(_) => Kind::Uint,
        Constant::Double(_) => Kind::Double,
        Constant::String(_) => Kind::String,
        Constant::Bytes(_) => Kind::Bytes,
    })
}

fn message_name(ty: &Type) -> Option<String> {
    let short = match ty.kind() {
        Kind::Any => "Any",
        Kind::Timestamp => "Timestamp",
        Kind::Duration => "Duration",
        Kind::Dyn => "Value",
        Kind::Null => "NullValue",
        Kind::Struct => return Some(ty.name().to_owned()),
        Kind::List if ty.first().kind() == Kind::Dyn => "ListValue",
        Kind::Map if ty.first().kind() == Kind::String && ty.second().kind() == Kind::Dyn => {
            "Struct"
        }
        kind if ty.is_nullable() => match kind {
            Kind::Bool => "BoolValue",
            Kind::Bytes => "BytesValue",
            Kind::Double => "DoubleValue",
            Kind::Int => "Int64Value",
            Kind::String => "StringValue",
            _ => "UInt64Value",
        },
        _ => return None,
    };
    Some(format!("google.protobuf.{short}"))
}

impl<'c, 'e> TypeChecker<'c, 'e> {
    pub(super) fn new(scope: Scope<'e>, places: &'c Places) -> Self {
        Self {
            scope,
            places,
            issues: Issues::default(),
            facts: Facts::default(),
            mapping: Mapping::default(),
            variables: 0,
            is_cut: false,
        }
    }

    pub(super) fn run(&mut self, expr: &Expr) -> Type {
        let ty = self.check(expr);
        for ty in self.facts.types.values_mut() {
            *ty = self.mapping.substitute(ty, true);
            self.is_cut |= ty.is_cut();
        }
        let ty = self.mapping.substitute(&ty, true);
        self.is_cut |= ty.is_cut() || self.mapping.is_spent();
        ty
    }

    pub(super) fn is_cut(&self) -> bool {
        self.is_cut
    }

    fn fail(&mut self, id: Id, message: String) {
        self.issues.add(self.places.get(id), message);
    }

    fn mismatch(&mut self, id: Id, expected: &Type, found: &Type) {
        let message = format!(
            "expected type '{}' but found '{}'",
            expected.show(),
            found.show()
        );
        self.fail(id, message);
    }

    fn undeclared(&mut self, id: Id, name: &str) {
        self.mapping.spend(name.len().saturating_mul(100));
        let suggestion = self.scope.catalog.suggestion(name);
        self.fail(id, format!("undeclared reference to '{name}'{suggestion}"));
    }

    fn undeclared_path(&mut self, id: Id, prefix: &[Rc<str>], name: &str) -> bool {
        if self.scope.knows_prefix(prefix) || !self.scope.catalog.is_related(name) {
            return false;
        }
        self.undeclared(id, name);
        true
    }

    fn variable(&mut self) -> Type {
        self.variables += 1;
        Type::param(&format!("_var{}", self.variables - 1))
    }

    fn check(&mut self, expr: &Expr) -> Type {
        if self.is_cut || self.mapping.spend(1) {
            self.is_cut = true;
            return Type::cut();
        }
        let ty = match &expr.node {
            Node::Unknown => simple(Kind::Error),
            Node::Constant(constant) => literal(constant),
            Node::Ident(name) => self.ident(expr.id, name),
            Node::Select {
                operand,
                field,
                test,
            } => self.select(expr, operand, field, *test),
            Node::Call {
                function,
                target,
                args,
            } => self.call(expr.id, function, target.as_deref(), args),
            Node::List(items) => {
                let mut joined = None;
                for item in items {
                    let ty = self.check(item);
                    joined = Some(self.join(joined, ty));
                }
                Type::list(joined.unwrap_or_else(|| self.variable()))
            }
            Node::Map(entries) => {
                let mut joined: Option<(Type, Type)> = None;
                for entry in entries {
                    let (known_key, known_value) = joined.unzip();
                    let key = self.check(&entry.key);
                    let key = self.join(known_key, key);
                    let value = self.check(&entry.value);
                    joined = Some((key, self.join(known_value, value)));
                }
                let (key, value) = joined.unwrap_or_else(|| (self.variable(), self.variable()));
                Type::map(key, value)
            }
            Node::Struct { name, fields } => self.message(expr.id, name, fields),
            Node::Fold(fold) => self.fold(fold),
        };
        self.is_cut |= ty.is_cut();
        self.facts.types.insert(expr.id, ty.clone());
        ty
    }

    fn ident(&mut self, id: Id, name: &Rc<str>) -> Type {
        let Some(found) = self.scope.resolve(std::slice::from_ref(name)) else {
            self.undeclared(id, name);
            return simple(Kind::Error);
        };
        self.facts.meanings.insert(id, found.meaning);
        found.ty
    }

    fn select(&mut self, expr: &Expr, operand: &Expr, field: &str, test: bool) -> Type {
        if let Some(names) = qualified(expr) {
            if let Some(found) = self.scope.resolve(&names) {
                self.facts.meanings.insert(expr.id, found.meaning);
                return found.ty;
            }
            let prefix = names
                .get(..names.len().saturating_sub(1))
                .unwrap_or_default();
            if self.undeclared_path(expr.id, prefix, &names.join(".")) {
                return simple(Kind::Error);
            }
        }
        let ty = self.field(expr.id, operand, field);
        if test {
            simple(Kind::Bool)
        } else {
            self.mapping.substitute(&ty, false)
        }
    }

    fn field(&mut self, id: Id, operand: &Expr, field: &str) -> Type {
        let ty = self.check(operand);
        let ty = self.mapping.substitute(&ty, false);
        match ty.kind() {
            Kind::Map => ty.second(),
            Kind::Struct => self
                .scope
                .field(ty.name(), field)
                .unwrap_or_else(|message| {
                    self.fail(id, message);
                    simple(Kind::Error)
                }),
            Kind::Param => {
                self.mapping.fits(&simple(Kind::Dyn), &ty);
                simple(Kind::Dyn)
            }
            _ => {
                if !ty.is_dyn() && !ty.is_error() {
                    let shown = ty.show();
                    self.fail(
                        id,
                        format!("type '{shown}' does not support field selection"),
                    );
                }
                simple(Kind::Dyn)
            }
        }
    }

    fn call(&mut self, id: Id, name: &str, target: Option<&Expr>, args: &[Expr]) -> Type {
        let mut types: Vec<Type> = args.iter().map(|arg| self.check(arg)).collect();
        let Some(target) = target else {
            let Some(overloads) = self.scope.function(name).map(<[Overload]>::to_vec) else {
                self.undeclared(id, name);
                return simple(Kind::Error);
            };
            return self.resolve(id, name, &overloads, &types, args);
        };
        if let Some(prefix) = qualified(target) {
            let full = format!("{}.{name}", prefix.join("."));
            if let Some(overloads) = self.scope.function(&full).map(<[Overload]>::to_vec) {
                self.facts.meanings.insert(id, Meaning::Function);
                let full = full.strip_prefix('.').unwrap_or(&full);
                return self.resolve(id, full, &overloads, &types, args);
            }
            if self.undeclared_path(id, &prefix, &full) {
                return simple(Kind::Error);
            }
        }
        let on = self.check(target);
        types.insert(0, on);
        let Some(overloads) = self.scope.function(name).map(<[Overload]>::to_vec) else {
            self.undeclared(id, name);
            return simple(Kind::Error);
        };
        self.resolve(id, name, &overloads, &types, args)
    }

    fn resolve(
        &mut self,
        id: Id,
        name: &str,
        overloads: &[Overload],
        types: &[Type],
        args: &[Expr],
    ) -> Type {
        let member = types.len() > args.len();
        let name = name.strip_prefix('.').unwrap_or(name);
        if matches!(name, "_&&_" | "_||_") {
            return self.logic(types, args);
        }
        let mut result: Option<Type> = None;
        for overload in overloads
            .iter()
            .filter(|overload| overload.member == member)
        {
            let mut wanted = Type::function(overload.result.clone(), &overload.args);
            if !overload.params.is_empty() {
                let mut fresh = Mapping::default();
                for param in &overload.params {
                    fresh.add(param, self.variable());
                }
                wanted = fresh.substitute(&wanted, false);
            }
            if !self
                .mapping
                .all_fit(types, wanted.params().get(1..).unwrap_or_default())
            {
                continue;
            }
            let ty = self.mapping.substitute(&wanted.first(), false);
            result = Some(match result {
                Some(known) if !known.is_dyn() && known != ty => simple(Kind::Dyn),
                Some(known) => known,
                None => ty,
            });
        }
        result.unwrap_or_else(|| {
            let types: Vec<Type> = types
                .iter()
                .map(|ty| self.mapping.substitute(ty, true))
                .collect();
            let shown = match types.split_first().filter(|_| member) {
                Some((target, args)) => format!("{}.({})", target.show(), show_all(args)),
                None => format!("({})", show_all(&types)),
            };
            let message = format!("found no matching overload for '{name}' applied to '{shown}'");
            self.fail(id, message);
            simple(Kind::Error)
        })
    }

    fn logic(&mut self, types: &[Type], args: &[Expr]) -> Type {
        let bool = simple(Kind::Bool);
        let mut result = bool.clone();
        for (ty, arg) in types.iter().zip(args) {
            if !self.mapping.fits(ty, &bool) {
                self.mismatch(arg.id, &bool, ty);
                result = simple(Kind::Error);
            }
        }
        result
    }

    fn join(&mut self, known: Option<Type>, ty: Type) -> Type {
        let Some(known) = known else { return ty };
        if self.mapping.fits(&known, &ty) {
            return most_general(known, ty);
        }
        simple(Kind::Dyn)
    }

    fn message(&mut self, id: Id, name: &str, fields: &[FieldEntry]) -> Type {
        let Some(ty) = self.scope.type_named(name) else {
            self.undeclared(id, name);
            return simple(Kind::Error);
        };
        self.facts.meanings.insert(id, Meaning::Type(ty.clone()));
        let target = message_name(&ty);
        if target.is_none() {
            self.fail(id, format!("'{}' is not a message type", ty.declared()));
        }
        let plain = name.strip_prefix('.').unwrap_or(name).to_owned();
        let known = target.is_some();
        let target = target.unwrap_or(plain);
        for field in fields {
            let value = self.check(&field.value);
            let wanted = self
                .scope
                .field(&target, &field.name)
                .unwrap_or_else(|message| {
                    self.fail(field.id, message);
                    simple(Kind::Error)
                });
            if !self.mapping.fits(&wanted, &value) {
                let message = format!(
                    "expected type of field '{}' is '{}' but provided type is '{}'",
                    field.name,
                    wanted.show(),
                    value.show()
                );
                self.fail(field.id, message);
            }
        }
        if known { ty } else { simple(Kind::Error) }
    }

    fn fold(&mut self, fold: &Fold) -> Type {
        let range = self.check(&fold.range);
        let accumulator = self.check(&fold.initial);
        let range = self.mapping.substitute(&range, false);
        let item = match range.kind() {
            Kind::List | Kind::Map => range.first(),
            Kind::Dyn | Kind::Error | Kind::Param => {
                self.mapping.fits(&simple(Kind::Dyn), &range);
                simple(Kind::Dyn)
            }
            _ => {
                let shown = range.show();
                self.fail(fold.range.id, format!("expression of type '{shown}' cannot be range of a comprehension (must be list, map, or dynamic)"));
                simple(Kind::Error)
            }
        };
        self.scope
            .locals
            .push((ACCUMULATOR.into(), accumulator.clone()));
        self.scope.locals.push((fold.variable.clone(), item));
        for (part, wanted) in [
            (&fold.condition, simple(Kind::Bool)),
            (&fold.step, accumulator),
        ] {
            let found = self.check(part);
            if !self.mapping.fits(&wanted, &found) {
                self.mismatch(part.id, &wanted, &found);
            }
        }
        self.scope.locals.pop();
        let result = self.check(&fold.result);
        self.scope.locals.pop();
        self.mapping.substitute(&result, false)
    }
}
