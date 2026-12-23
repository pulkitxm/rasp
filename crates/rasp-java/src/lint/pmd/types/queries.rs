use std::rc::Rc;

use super::Types;
use super::model::{Engine, Kind, MethodId, Shape, Sig, Ty, access};
use crate::ast::{Data, Id};

const DEEPEST: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub is_unresolved: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct Style {
    bounds: Option<bool>,
    is_short: bool,
    is_varargs: bool,
}

impl Types<'_, '_> {
    #[must_use]
    pub fn inherits(self, class: Id, name: &str) -> bool {
        self.with(|engine| {
            let Some(class) = engine.class_of_node(class) else {
                return false;
            };
            let own = engine.declaration(class);
            let wanted = engine.named(name);
            engine.is_kind_of(wanted, own, 0)
        })
    }

    #[must_use]
    pub(crate) fn is_declared_a(self, ty: Ty, name: &str) -> bool {
        self.with(|engine| engine.is_declared_a(ty, name))
    }

    #[must_use]
    pub fn is_class_a(self, class: Id, name: &str) -> bool {
        self.with(|engine| {
            let class = engine.class_of_node(class);
            class.is_some_and(|class| {
                let own = engine.declaration(class);
                engine.is_declared_a(own, name)
            })
        })
    }

    #[must_use]
    pub(crate) fn is_type_a(self, ty: Ty, above: Ty) -> bool {
        self.with(|engine| engine.is_kind_of(above, ty, 0))
    }

    #[must_use]
    pub(crate) fn overloads(self, call: Id) -> Vec<Rc<Sig>> {
        self.resolved(|engine| match engine.file.data(call) {
            Data::NewClass { ty, .. } => {
                let created = engine.type_of_node(*ty);
                engine.constructors(created)
            }
            Data::MethodInvocation { .. } => {
                let sig = engine.call_of(call).sig;
                let name = engine.method_name(sig.sym);
                engine.methods_where(sig.owner, &mut |engine, method| {
                    engine.method(method).name == name
                })
            }
            _ => Vec::new(),
        })
    }

    #[must_use]
    pub(crate) fn declared_signature(self, method: MethodId) -> (Vec<Ty>, Ty) {
        self.with(|engine| {
            let raw = engine.raw_sig(method);
            (raw.params.to_vec(), raw.ret)
        })
    }

    #[must_use]
    pub(crate) fn is_generic(self, ty: Ty) -> bool {
        self.with(|engine| engine.is_generic_type(ty))
    }

    #[must_use]
    pub(crate) fn is_raw(self, ty: Ty) -> bool {
        self.with(|engine| engine.is_raw(ty))
    }

    #[must_use]
    pub(crate) fn enclosing_type(self, ty: Ty) -> Option<Ty> {
        self.with(|engine| engine.class_shape(ty)?.outer)
    }

    #[must_use]
    pub(crate) fn promoted(self, left: Ty, right: Ty) -> Ty {
        Engine::binary_promotion(left, right)
    }

    #[must_use]
    pub fn return_target(self, statement: Id) -> Option<Id> {
        self.with(|engine| engine.return_target(statement))
    }

    #[must_use]
    pub fn accepts_diamond(self, creation: Id) -> bool {
        self.resolved(|engine| engine.accepts_diamond(creation))
    }

    #[must_use]
    pub(crate) fn has_field_of(self, ty: Ty, name: &str) -> bool {
        self.with(|engine| {
            let Some(class) = engine.class_of(ty) else {
                return false;
            };
            let members = engine.members(class);
            let mut fields = members.fields.iter();
            fields.any(|field| {
                let ty = engine.field_type(*field);
                engine.is_exactly(ty, name)
            })
        })
    }

    #[must_use]
    pub(crate) fn converts(self, from: Ty, to: Ty) -> bool {
        self.with(|engine| engine.convert(from, to).somehow())
    }

    #[must_use]
    pub(crate) fn as_super(self, ty: Ty, name: &str) -> Option<Ty> {
        self.with(|engine| {
            let target = engine.find_canonical(name)?;
            engine.as_super(ty, target)
        })
    }

    #[must_use]
    pub fn is_inferred(self, variable: Id) -> bool {
        self.with(|engine| engine.is_inferred(variable))
    }

    #[must_use]
    pub(crate) fn is_wildcard(self, ty: Ty) -> bool {
        self.with(|engine| engine.is_wild(ty) || engine.captured(ty).is_some())
    }

    #[must_use]
    pub(crate) fn expected_by(self, argument: Ty) -> Ty {
        self.with(|engine| {
            let wild = engine.captured(argument).map_or(argument, |(_, wild)| wild);
            match engine.shape(wild) {
                Shape::Wild { upper: true, bound } => *bound,
                Shape::Wild { .. } => Ty::OBJECT,
                _ => wild,
            }
        })
    }

    #[must_use]
    pub(crate) fn symbol(self, ty: Ty) -> Option<Symbol> {
        self.with(|engine| {
            let mut dimensions = 0;
            let mut element = ty;
            while let Some(component) = engine.component(element) {
                element = component;
                dimensions += 1;
            }
            let (name, is_unresolved) = match engine.shape(element) {
                Shape::Class(class) => {
                    let name = engine.class(class.sym).simple.to_string();
                    (name, engine.is_unresolved(class.sym))
                }
                Shape::Var(var) => (engine.vars[var.at()].name.to_string(), false),
                Shape::Prim(prim) => (prim.name().to_owned(), false),
                _ => return None,
            };
            Some(Symbol {
                name: name + &"[]".repeat(dimensions),
                is_unresolved: is_unresolved && dimensions == 0,
            })
        })
    }

    #[must_use]
    pub(crate) fn declares_method(self, ty: Ty, name: &str) -> bool {
        self.with(|engine| {
            let Some(class) = engine.class_of(ty) else {
                return false;
            };
            let members = engine.members(class);
            let mut methods = members.methods.iter();
            methods.any(|method| engine.method(*method).name == name)
        })
    }

    #[must_use]
    pub(crate) fn print(self, ty: Ty) -> String {
        self.with(|engine| {
            let mut text = String::new();
            engine.print_type(&mut text, ty, &mut Style::default(), 0);
            text
        })
    }

    #[must_use]
    pub(crate) fn print_short(self, ty: Ty) -> String {
        self.with(|engine| {
            let mut text = String::new();
            let mut style = Style {
                is_short: true,
                ..Style::default()
            };
            engine.print_type(&mut text, ty, &mut style, 0);
            text
        })
    }

    #[must_use]
    pub(crate) fn print_method(self, method: MethodId) -> String {
        self.with(|engine| engine.print_overload(method))
    }

    #[must_use]
    pub(crate) fn is_as_declared(self, sig: &Sig) -> bool {
        self.with(|engine| {
            let owner = engine.method(sig.sym).owner;
            let owner = engine.declaration(owner);
            let declared = engine.sig_of(owner, sig.sym);
            engine.is_same_sig(&declared, sig)
        })
    }
}

impl Engine<'_, '_> {
    fn print_type(&mut self, to: &mut String, ty: Ty, style: &mut Style, depth: usize) {
        if depth > DEEPEST {
            return;
        }
        match self.shape(ty).clone() {
            Shape::Null => to.push_str("null"),
            Shape::Void => to.push_str("void"),
            Shape::Unknown => to.push_str("(*unknown*)"),
            Shape::Error => to.push_str("(*error*)"),
            Shape::Prim(prim) => to.push_str(prim.name()),
            Shape::Array(component) => {
                let is_grouped = matches!(self.shape(component), Shape::Inter { .. });
                if is_grouped {
                    to.push('(');
                }
                let is_varargs = std::mem::take(&mut style.is_varargs);
                self.print_type(to, component, style, depth + 1);
                if is_grouped {
                    to.push(')');
                }
                to.push_str(if is_varargs { "..." } else { "[]" });
            }
            Shape::Wild { upper, bound } => {
                to.push('?');
                if ty != Ty::ANY {
                    to.push_str(if upper { " extends " } else { " super " });
                    self.print_type(to, bound, style, depth + 1);
                }
            }
            Shape::Inter { parts, .. } => self.print_list(to, &parts, " & ", style, depth),
            Shape::Var(var) => {
                if let Some((_, wild)) = self.captured(ty) {
                    to.push_str("capture of ");
                    return self.print_type(to, wild, style, depth + 1);
                }
                to.push_str(&self.vars[var.at()].name);
                if style.bounds == Some(true) {
                    style.bounds = Some(false);
                    let upper = self.upper_bound(var);
                    if upper != Ty::OBJECT {
                        to.push_str(" extends ");
                        self.print_type(to, upper, style, depth + 1);
                    }
                    style.bounds = Some(true);
                }
            }
            Shape::Class(class) => {
                let is_anonymous = self.is_anonymous(class.sym);
                match class.outer.filter(|_| !is_anonymous) {
                    Some(outer) => {
                        self.print_type(to, outer, style, depth + 1);
                        to.push('#');
                        if self.is_unresolved(class.sym) {
                            to.push('*');
                        }
                        to.push_str(&self.class(class.sym).simple);
                    }
                    None => {
                        if self.is_unresolved(class.sym) {
                            to.push('*');
                        }
                        let class = self.class(class.sym);
                        to.push_str(if style.is_short {
                            &class.simple
                        } else {
                            &class.binary
                        });
                    }
                }
                let args = self.args(ty);
                if class.kind == Kind::Raw || args.is_empty() {
                    return;
                }
                if class.kind == Kind::Declared && style.bounds != Some(false) {
                    style.bounds = Some(true);
                }
                to.push('<');
                self.print_list(to, &args, ", ", style, depth);
                to.push('>');
            }
            Shape::Infer(_) => to.push('?'),
        }
    }

    fn print_overload(&mut self, method: MethodId) -> String {
        let owner = self.method(method).owner;
        let owner = self.declaration(owner);
        let mut style = Style {
            is_short: true,
            ..Style::default()
        };
        let mut text = String::new();
        self.print_type(&mut text, owner, &mut style, 0);
        text.push('.');
        let vars = self.method_vars(method);
        if !vars.is_empty() {
            let bounds = style.bounds;
            if bounds != Some(false) {
                style.bounds = Some(true);
            }
            let vars: Vec<Ty> = vars.iter().map(|var| self.vars[var.at()].ty).collect();
            text.push('<');
            self.print_list(&mut text, &vars, ", ", &mut style, 0);
            text.push_str("> ");
            style.bounds = bounds;
        }
        text.push_str(&self.method_name(method));
        text.push('(');
        let params = Rc::clone(&self.raw_sig(method).params);
        let has_varargs = self.method(method).flags & access::VARARGS != 0;
        for (at, param) in params.iter().enumerate() {
            if at > 0 {
                text.push_str(", ");
            }
            style.is_varargs = has_varargs && at + 1 == params.len();
            self.print_type(&mut text, *param, &mut style, 0);
        }
        text.push(')');
        text
    }

    fn print_list(
        &mut self,
        to: &mut String,
        types: &[Ty],
        between: &str,
        style: &mut Style,
        depth: usize,
    ) {
        for (at, ty) in types.iter().enumerate() {
            if at > 0 {
                to.push_str(between);
            }
            self.print_type(to, *ty, style, depth + 1);
        }
    }
}
