use std::collections::{BTreeMap, BTreeSet};

use crate::ast::{Data, Id, LiteralKind};
use crate::lint::pmd::dataflow::{Dataflow, Reaching};
use crate::lint::pmd::expressions::accessed;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role, Visibility};
use crate::lint::pmd::types::{ClassId, Constant, Invocation, MethodId, Ty, Variable, access};
use crate::lint::pmd::typing::is_on_this;
use crate::lint::pmd::{File, Violation};

use super::nodes::is_own_field;

const RULE: Kind = ("MethodReturnsInternalArray", 3);
const DEEPEST: usize = 400;
const STEPS_PER_NODE: usize = 64;
const SCALARS: [&str; 10] = [
    "java.lang.Boolean",
    "java.lang.Byte",
    "java.lang.Character",
    "java.lang.Class",
    "java.lang.Double",
    "java.lang.Float",
    "java.lang.Integer",
    "java.lang.Long",
    "java.lang.Short",
    "java.lang.String",
];

pub(super) fn exposed_arrays(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    let mut flow = None;
    let mut steps = file.ast.len().saturating_mul(STEPS_PER_NODE);
    for (id, method) in tree::methods(file) {
        let (Some(body), Some(ty)) = (method.body, method.return_type) else {
            continue;
        };
        let written = tree::written_type(file, ty, tree::name_span(file, id).0);
        if types.component(types.type_of(written)).is_none()
            || tree::visibility(file, id) == Visibility::Private
        {
            continue;
        }
        let owner = tree::enclosing_class(file, id).and_then(|class| types.declared_class(class));
        let Some(owner) = owner else {
            continue;
        };
        for returned in tree::descendants(file, body, false) {
            let Data::Return { expr: Some(expr) } = file.data(returned) else {
                continue;
            };
            let mut search = Search {
                file,
                flow: flow.get_or_insert_with(|| Dataflow::new(file)),
                owner,
                variables: BTreeSet::new(),
                methods: BTreeSet::new(),
                steps,
            };
            let source = search.escaping(*expr, &Values::new(), 0);
            steps = search.steps;
            if let Some(source) = source {
                let name = accessed(file, source).unwrap_or_default();
                let message = format!("Returning '{name}' may expose an internal array.");
                report(file, found, RULE, tree::span(file, returned), message);
            }
        }
    }
}

type Values = BTreeMap<Id, Id>;

struct Search<'f, 's> {
    file: &'f File<'s>,
    flow: &'f Dataflow,
    owner: ClassId,
    variables: BTreeSet<Id>,
    methods: BTreeSet<MethodId>,
    steps: usize,
}

impl Search<'_, '_> {
    fn is_scalar(&self, ty: Ty) -> bool {
        let types = self.file.types();
        ty.is_primitive() || SCALARS.iter().any(|name| types.is_exactly(ty, name))
    }

    fn escaping(&mut self, expr: Id, values: &Values, depth: usize) -> Option<Id> {
        let file = self.file;
        let expr = tree::strip(file, expr);
        if self.steps == 0 || depth > DEEPEST || self.is_scalar(file.types().type_of(expr)) {
            return None;
        }
        self.steps -= 1;
        let depth = depth + 1;
        match file.data(expr) {
            Data::TypeCast { expr: inner, .. }
            | Data::Assignment { value: inner, .. }
            | Data::CompoundAssignment { value: inner, .. }
            | Data::ArrayAccess { expr: inner, .. } => self.escaping(*inner, values, depth),
            Data::Conditional {
                then, otherwise, ..
            } => self.first(&[*then, *otherwise], values, depth),
            Data::SwitchExpression { .. } => self.first(&file.types().yields(expr), values, depth),
            Data::NewArray {
                ty: Some(_),
                initializers: Some(elements),
                ..
            } => self.first(elements, values, depth),
            Data::MethodInvocation { .. } => self.through_call(expr, values, depth),
            Data::NewClass { args, .. } => {
                let call = file.types().call(expr);
                self.through_signature(&call, None, args, values, depth)
            }
            _ if accessed(file, expr).is_some() => self.through_reference(expr, values, depth),
            _ => None,
        }
    }

    fn first(&mut self, all: &[Id], values: &Values, depth: usize) -> Option<Id> {
        all.iter()
            .find_map(|expr| self.escaping(*expr, values, depth))
    }

    fn through_reference(&mut self, name: Id, values: &Values, depth: usize) -> Option<Id> {
        if self.is_internal(name) {
            return Some(name);
        }
        let Some(Variable::Local(variable)) = self.file.types().reference(name) else {
            return None;
        };
        if !self.variables.insert(variable) {
            return None;
        }
        let found = self.through_definitions(name, variable, values, depth);
        _ = self.variables.remove(&variable);
        found
    }

    fn through_definitions(
        &mut self,
        name: Id,
        variable: Id,
        values: &Values,
        depth: usize,
    ) -> Option<Id> {
        let file = self.file;
        let role = tree::role(file, variable);
        let entry = values.get(&variable).copied();
        let mut reaching = self.flow.reaching(name).unwrap_or_else(|| Reaching {
            is_partial: !matches!(role, Role::Local | Role::ForInit),
            ..Reaching::default()
        });
        reaching.values.sort_by_key(|value| file.ast[*value].start);
        for value in reaching.values {
            let source = if value != variable {
                self.escaping(value, values, depth)
            } else if role == Role::ForEach {
                let above = file.parent(variable).map(|above| file.data(above));
                match above {
                    Some(Data::ForEach { expr, .. }) => self.escaping(*expr, values, depth),
                    _ => None,
                }
            } else {
                entry
            };
            if source.is_some() {
                return source;
            }
        }
        entry.filter(|_| reaching.is_partial)
    }

    fn is_internal(&self, name: Id) -> bool {
        let types = self.file.types();
        if types.component(types.type_of(name)).is_none() {
            return false;
        }
        if is_own_field(self.file, name) {
            return true;
        }
        let Some(Variable::Field { field, .. }) = types.reference(name) else {
            return false;
        };
        let flags = types.field(field).flags;
        let declared = types.declaration(name);
        flags & access::STATIC != 0
            && flags & access::PUBLIC == 0
            && !(flags & access::FINAL != 0
                && declared.is_some_and(|field| is_empty_array(self.file, field)))
    }

    fn through_call(&mut self, call: Id, values: &Values, depth: usize) -> Option<Id> {
        let file = self.file;
        let (target, name, args) = tree::called(file, call)?;
        let info = file.types().call(call);
        if self.is_fresh(call, &info, target, name, args) {
            return None;
        }
        if let Some(helper) = self.helper(call, &info) {
            return self.through_helper(helper, &info, args, values, depth);
        }
        self.through_signature(&info, target, args, values, depth)
    }

    fn is_fresh(
        &self,
        call: Id,
        info: &Invocation,
        target: Option<Id>,
        name: &str,
        args: &[Id],
    ) -> bool {
        let types = self.file.types();
        let is_array = |id: Id| {
            types
                .component(types.type_of(tree::strip(self.file, id)))
                .is_some()
        };
        match name {
            "clone" => args.is_empty() && is_array(call) && target.is_some_and(is_array),
            "copyOf" | "copyOfRange" => {
                let owner = types.method(info.sig.sym).owner;
                types.class(owner).canonical.as_deref() == Some("java.util.Arrays")
            }
            _ => false,
        }
    }

    fn helper(&self, call: Id, info: &Invocation) -> Option<Id> {
        let types = self.file.types();
        let method = types.method(info.sig.sym);
        if info.is_failed || method.owner != self.owner {
            return None;
        }
        let is_static = method.flags & access::STATIC != 0;
        let is_exact = method.flags & (access::STATIC | access::PRIVATE | access::FINAL) != 0
            || types.class(self.owner).flags & access::FINAL != 0;
        if !is_exact || !is_static && !is_on_this(self.file, call) {
            return None;
        }
        types
            .method_node(info.sig.sym)
            .filter(|helper| tree::method(self.file, *helper).is_some_and(|it| it.body.is_some()))
    }

    fn through_helper(
        &mut self,
        helper: Id,
        info: &Invocation,
        args: &[Id],
        values: &Values,
        depth: usize,
    ) -> Option<Id> {
        let file = self.file;
        let method = tree::method(file, helper)?;
        if !self.methods.insert(info.sig.sym) {
            return None;
        }
        let mut inner = values.clone();
        inner.extend(self.bound(&method.params, info, args, values, depth));
        let mut found = None;
        for id in tree::descendants(file, method.body?, false) {
            if let Data::Return { expr: Some(expr) } = file.data(id) {
                found = self.escaping(*expr, &inner, depth);
                if found.is_some() {
                    break;
                }
            }
        }
        _ = self.methods.remove(&info.sig.sym);
        found
    }

    fn bound(
        &mut self,
        params: &[Id],
        info: &Invocation,
        args: &[Id],
        values: &Values,
        depth: usize,
    ) -> Values {
        let mut bound = Values::new();
        let last = params.len().saturating_sub(1);
        for (at, arg) in args.iter().enumerate() {
            let at = if info.is_varargs { at.min(last) } else { at };
            let Some(param) = params.get(at) else {
                break;
            };
            if bound.contains_key(param) {
                continue;
            }
            if let Some(source) = self.escaping(*arg, values, depth) {
                _ = bound.insert(*param, source);
            }
        }
        bound
    }

    fn through_signature(
        &mut self,
        info: &Invocation,
        receiver: Option<Id>,
        args: &[Id],
        values: &Values,
        depth: usize,
    ) -> Option<Id> {
        if info.is_failed {
            return None;
        }
        let flow = self
            .file
            .types()
            .flow(&info.sig, args.len(), info.is_varargs);
        let receiver = receiver.filter(|_| flow.from_receiver);
        let args = args.iter().zip(flow.from_args);
        let carriers: Vec<Id> = receiver
            .into_iter()
            .chain(args.filter_map(|(arg, carries)| carries.then_some(*arg)))
            .collect();
        self.first(&carriers, values, depth)
    }
}

fn is_empty_array(file: &File<'_>, field: Id) -> bool {
    let init = tree::variable(file, field).and_then(|field| field.init);
    let Some(Data::NewArray {
        ty,
        dimensions,
        initializers,
        ..
    }) = init.map(|init| tree::stripped(file, init))
    else {
        return false;
    };
    match initializers {
        Some(elements) => elements.is_empty(),
        None if ty.is_some_and(|ty| matches!(file.data(ty), Data::ArrayType { .. })) => false,
        None => dimensions.last().is_some_and(|last| {
            let last = tree::strip(file, *last);
            matches!(
                file.data(last),
                Data::Literal {
                    kind: LiteralKind::Int,
                    ..
                }
            ) && file
                .types()
                .constant(last)
                .is_some_and(|folded| matches!(folded.value, Constant::Int(0)))
        }),
    }
}
