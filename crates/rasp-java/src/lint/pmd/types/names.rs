use std::rc::Rc;

use super::call::Call;
use super::model::{ClassId, Engine, Kind, MethodId, Origin, Shape, Sig, Ty, access};
use super::table;
use crate::ast::{Data, Id};

const DEEPEST: usize = 6;

impl<'s> Engine<'_, 's> {
    pub(super) fn write_type(&mut self, to: &mut String, ty: Ty, depth: usize) {
        match ty {
            Ty::UNKNOWN => return to.push_str("?U"),
            Ty::ERROR => return to.push_str("?E"),
            Ty::VOID => return to.push_str("void"),
            Ty::NULL => return to.push_str("null"),
            _ if depth > DEEPEST => return to.push_str(".."),
            _ => {}
        }
        match self.shape(ty).clone() {
            Shape::Prim(prim) => to.push_str(prim.name()),
            Shape::Array(component) => {
                self.write_type(to, component, depth);
                to.push_str("[]");
            }
            Shape::Wild { upper, bound } => {
                if ty == Ty::ANY {
                    return to.push('?');
                }
                to.push_str(if upper { "? extends " } else { "? super " });
                self.write_type(to, bound, depth + 1);
            }
            Shape::Inter { parts, .. } => {
                to.push('(');
                self.write_types(to, &parts, " & ", depth + 1);
                to.push(')');
            }
            Shape::Var(var) => match self.captured(ty) {
                Some((_, wild)) => {
                    to.push_str("cap(");
                    self.write_type(to, wild, depth + 1);
                    to.push(')');
                }
                None => to.push_str(&self.vars[var.at()].name),
            },
            Shape::Class(class) => {
                match class.outer.filter(|outer| self.is_parameterized(*outer)) {
                    Some(outer) => {
                        self.write_type(to, outer, depth + 1);
                        to.push('#');
                        to.push_str(&self.class(class.sym).simple);
                    }
                    None => {
                        if self.is_unresolved(class.sym) {
                            to.push('*');
                        }
                        to.push_str(&self.class(class.sym).binary);
                    }
                }
                match class.kind {
                    Kind::Declared => to.push_str("<decl>"),
                    Kind::Raw => to.push_str("<raw>"),
                    _ if class.args.is_empty() => {}
                    _ => {
                        to.push('<');
                        self.write_types(to, &class.args, ",", depth + 1);
                        to.push('>');
                    }
                }
            }
            _ => to.push_str("?Infer"),
        }
    }

    fn write_types(&mut self, to: &mut String, types: &[Ty], between: &str, depth: usize) {
        for (at, ty) in types.iter().enumerate() {
            if at > 0 {
                to.push_str(between);
            }
            self.write_type(to, *ty, depth);
        }
    }

    pub(super) fn write_sig(&mut self, to: &mut String, sig: &Sig) {
        if sig.sym == MethodId::UNRESOLVED {
            return to.push_str("?M");
        }
        self.write_type(to, sig.owner, 0);
        to.push('.');
        to.push_str(&self.method_name(sig.sym));
        to.push('(');
        self.write_types(to, &sig.params, ",", 0);
        to.push_str(")->");
        self.write_type(to, sig.ret, 0);
    }

    pub(super) fn method_name(&self, method: MethodId) -> String {
        let name = &self.method(method).name;
        if name == "<init>" {
            "new".to_owned()
        } else {
            name.to_string()
        }
    }

    pub(super) fn canonical_name(&self, ty: Ty) -> Option<String> {
        match self.shape(ty) {
            Shape::Prim(prim) => Some(prim.name().to_owned()),
            Shape::Void => Some("void".to_owned()),
            Shape::Array(component) => Some(self.canonical_name(*component)? + "[]"),
            Shape::Class(class) => {
                let class = self.class(class.sym);
                match (&class.canonical, &class.origin) {
                    (Some(name), _) => Some(name.to_string()),
                    (None, Origin::Missing) => Some(class.binary.replace('$', ".")),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn is_named(&self, ty: Ty, name: &str) -> bool {
        match self.shape(ty) {
            Shape::Array(component) => name
                .strip_suffix("[]")
                .is_some_and(|name| self.is_named(*component, name)),
            Shape::Class(class) => {
                let class = self.class(class.sym);
                match &class.canonical {
                    Some(canonical) => **canonical == *name,
                    None => {
                        matches!(class.origin, Origin::Missing)
                            && class.binary.len() == name.len()
                            && class.binary.replace('$', ".") == name
                    }
                }
            }
            Shape::Prim(prim) => prim.name() == name,
            Shape::Void => name == "void",
            _ => false,
        }
    }

    pub(super) fn is_exactly(&self, ty: Ty, name: &str) -> bool {
        self.is_named(ty, name)
    }

    pub(super) fn named(&mut self, name: &str) -> Ty {
        if let Some(name) = name.strip_suffix("[]") {
            let component = self.named(name);
            return self.array(component);
        }
        if let Some(prim) = super::model::Prim::named(name) {
            return prim.ty();
        }
        if name == "void" {
            return Ty::VOID;
        }
        let found = self.find_canonical(name);
        let class = found.unwrap_or_else(|| self.missing_class(name, 0));
        self.type_of(class, true)
    }

    fn is_nameless(&self, class: ClassId) -> bool {
        self.class(class).canonical.is_none() && !self.is_unresolved(class)
    }

    fn is_known_a(&mut self, ty: Ty, name: &str) -> bool {
        let known = self.is_named(ty, name) || table::find(&name.replace('.', "/")).is_some();
        known && self.is_a(ty, name)
    }

    pub(super) fn is_a(&mut self, ty: Ty, name: &str) -> bool {
        self.is_a_known(ty, name, false)
    }

    pub(super) fn is_declared_a(&mut self, ty: Ty, name: &str) -> bool {
        self.is_a_known(ty, name, true)
    }

    fn is_a_known(&mut self, ty: Ty, name: &str, allows_own: bool) -> bool {
        if self.is_named(ty, name) {
            return true;
        }
        let mut ty = ty;
        if let Some(class) = self.class_of(ty)
            && self.is_nameless(class)
        {
            let Origin::Source(node) = self.class(class).origin else {
                return false;
            };
            let creation = self.file.parent(node);
            let Some(creation) = creation
                .filter(|id| matches!(self.file.data(*id), Data::NewClass { .. }))
                .filter(|id| !self.is_constant_creation(*id))
            else {
                return false;
            };
            ty = self.typed(creation, 0);
        }
        if self.has_missing_symbol(ty) {
            return false;
        }
        let wanted = self.named(name);
        let is_only_here = self.class_of(wanted).is_some_and(|class| {
            let class = self.class(class);
            matches!(class.origin, Origin::Source(_))
                && table::find(&class.binary.replace('.', "/")).is_none()
        });
        (allows_own || !is_only_here) && self.is_kind_of(wanted, ty, 0)
    }

    pub(super) fn is_kind_of_class(&mut self, ty: Ty, name: &str) -> bool {
        let wanted = self.named(name);
        self.is_kind_of(wanted, ty, 0)
    }

    pub(super) fn is_kind_of(&mut self, wanted: Ty, ty: Ty, depth: usize) -> bool {
        if ty.is_primitive() || wanted.is_primitive() {
            return ty == wanted;
        }
        if self.is_unresolved_type(ty) || depth > 100 {
            return false;
        }
        if let Some(class) = self.class_of(wanted)
            && self.is_anonymous(class)
        {
            return false;
        }
        match self.shape(ty).clone() {
            Shape::Var(var) => {
                let upper = self.upper_bound(var);
                wanted == Ty::OBJECT || self.is_kind_of(wanted, upper, depth + 1)
            }
            Shape::Inter { parts, .. } => parts
                .iter()
                .any(|part| self.is_kind_of(wanted, *part, depth + 1)),
            Shape::Null => wanted == Ty::OBJECT || wanted == Ty::NULL,
            _ => self.is_subtype(ty, wanted),
        }
    }

    pub(super) fn matches_call(&mut self, node: Id, signature: &str) -> bool {
        let Some((owner, rest)) = signature.split_once('#') else {
            return false;
        };
        let Some((name, params)) = rest.split_once('(') else {
            return false;
        };
        let params = params.trim_end_matches(')');
        let count = match params {
            "_*" => None,
            "" => Some(0),
            _ => Some(params.split(',').count()),
        };
        if self.invocation_shape(node).is_none()
            || name != "_" && self.called_name(node) != name
            || count.is_some_and(|count| self.args_of(node).len() != count)
        {
            return false;
        }
        let call = self.call_of(node);
        if !self.matches_owner(node, &call, owner) {
            return false;
        }
        let Some(count) = count else {
            return true;
        };
        if call.is_failed {
            return count == 0;
        }
        let formals = Rc::clone(&call.sig.params);
        formals.len() == count
            && (count == 0
                || formals
                    .iter()
                    .zip(params.split(','))
                    .all(|(ty, name)| name == "_" || self.is_named(*ty, name.trim())))
    }

    pub(super) fn called_name(&self, node: Id) -> &'s str {
        match self.file.data(node) {
            Data::MethodInvocation { select, .. } if self.explicit_target(node).is_none() => {
                match self.file.data(*select) {
                    Data::Identifier { name } | Data::MemberSelect { name, .. } => name,
                    _ => "",
                }
            }
            _ => "new",
        }
    }

    fn matches_owner(&mut self, node: Id, call: &Call, owner: &str) -> bool {
        if owner == "_" {
            return true;
        }
        if let Data::NewClass { ty, .. } = self.file.data(node)
            && !self.is_constant_creation(node)
        {
            let created = self.type_of_node(*ty);
            return self.is_named(created, owner);
        }
        let qualifier = self
            .qualifier(node)
            .filter(|_| self.explicit_target(node).is_none());
        let ty = match qualifier {
            Some(expr) => self.typed(expr, 0),
            None => call.sig.owner,
        };
        if self.is_static(call.sig.sym) {
            self.is_named(ty, owner)
        } else {
            self.is_known_a(ty, owner)
        }
    }

    pub(super) fn override_of(&mut self, node: Id) -> Option<Rc<Sig>> {
        let class = self.enclosing(node)?;
        if !self.resolved_classes.contains(&class) {
            _ = self.resolved_classes.insert(class);
            self.resolve_overrides(class);
        }
        self.overridden.get(&node).cloned()
    }

    fn resolve_overrides(&mut self, class: ClassId) {
        let site = self.declaration(class);
        let mut tracked: Vec<(Id, Rc<Sig>)> = Vec::new();
        for method in &self.members(class).methods {
            let Some(node) = self.method_declaration(*method) else {
                continue;
            };
            if self.method(*method).flags & (access::STATIC | access::PRIVATE) != 0 {
                continue;
            }
            if let Data::Method(declared) = self.file.data(node)
                && self
                    .find_annotation(declared.modifiers, "java.lang.Override")
                    .is_some()
            {
                let unresolved = Rc::clone(&self.unresolved);
                drop(self.overridden.insert(node, unresolved));
            }
            tracked.push((node, self.sig_of(site, *method)));
        }
        let mut names: super::model::Map<String, Vec<usize>> = super::model::Map::default();
        for (_, sig) in &tracked {
            let name = self.method_name(sig.sym);
            names.entry(name).or_default().push(sig.params.len());
        }
        if tracked.is_empty() {
            return;
        }
        for owner in self.walk_supertypes(site).into_iter().skip(1) {
            let mut found = Vec::new();
            self.collect_declared(
                owner,
                &mut |engine, method| {
                    engine.is_overridable_in(method, Some(class)) && {
                        let arities = names.get(&*engine.method(method).name);
                        arities.is_some_and(|arities| arities.contains(&engine.arity(method)))
                    }
                },
                &mut found,
            );
            for above in found {
                let at = tracked
                    .iter()
                    .position(|(_, sig)| self.is_sub_signature(sig, &above));
                if let Some(at) = at {
                    let (node, _) = tracked.remove(at);
                    drop(self.overridden.insert(node, above));
                }
            }
        }
    }
}
