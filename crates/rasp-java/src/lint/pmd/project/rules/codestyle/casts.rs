use crate::ast::{BinaryOp, Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::expressions::field_access;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::{ContextKind, Sig, Ty, Variable, access};

const RULE: Kind = ("UnnecessaryCast", 3);
const VISIBLE: u32 = access::PUBLIC | access::PROTECTED | access::PRIVATE;

struct Cast<'f, 's> {
    file: &'f File<'s>,
    id: Id,
    operand: Id,
    coercion: Ty,
    source: Ty,
    kind: ContextKind,
    target: Option<Ty>,
}

pub(super) fn unnecessary(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, node) in file.nodes() {
            let Data::TypeCast { ty, expr } = node.data else {
                continue;
            };
            if let Some(cast) = Cast::new(file, id, ty, expr)
                && cast.is_unnecessary()
            {
                let mut message = "Unnecessary cast (".to_owned();
                tree::print_type(file, ty, &mut message);
                message.push(')');
                report(file, found, RULE, tree::location(file, id), message);
            }
        }
    })
}

fn package(file: &File<'_>, ty: Ty) -> Option<String> {
    let types = file.types();
    types.class_of(ty).map(|class| types.class(class).package)
}

const fn is_shift(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::UnsignedShiftRight
    )
}

const fn is_promoted(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
            | BinaryOp::Plus
            | BinaryOp::Minus
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Remainder
            | BinaryOp::BitAnd
            | BinaryOp::BitOr
            | BinaryOp::BitXor
    )
}

impl<'f, 's> Cast<'f, 's> {
    fn new(file: &'f File<'s>, id: Id, ty: Id, operand: Id) -> Option<Self> {
        let types = file.types();
        let operand = tree::strip(file, operand);
        let coercion = types.type_of(ty);
        let mut source = types.type_of(operand);
        if types.is_unresolved(source) || types.is_unresolved(coercion) {
            return None;
        }
        if let Data::NewClass {
            body: Some(body), ..
        } = file.data(operand)
            && let Some(class) = types.declared_class(*body)
        {
            source = types.declared_type(class);
        }
        let (kind, target) = types.conversion(id);
        Some(Self {
            file,
            id,
            operand,
            coercion,
            source,
            kind,
            target,
        })
    }

    fn is_unnecessary(&self) -> bool {
        let types = self.file.types();
        if matches!(
            self.file.data(self.operand),
            Data::Lambda { .. } | Data::MemberReference { .. }
        ) {
            return !matches!(self.kind, ContextKind::Missing | ContextKind::Invocation)
                && self
                    .target
                    .is_some_and(|target| types.is_same(self.coercion, target));
        }
        if self.selects_member() {
            return false;
        }
        self.is_redundant() || self.is_redundant_receiver()
    }

    fn parent(&self) -> Option<Id> {
        tree::parent(self.file, self.id)
    }

    fn called(&self) -> Option<Id> {
        let above = self.parent()?;
        if !matches!(self.file.data(above), Data::MemberSelect { .. }) {
            return None;
        }
        let call = self.file.parent(above)?;
        let is_call = matches!(self.file.data(call), Data::MethodInvocation { select, .. } if *select == above);
        is_call.then_some(call)
    }

    fn selects_member(&self) -> bool {
        let types = self.file.types();
        let (flags, owner) = if let Some(call) = self.called() {
            let call = types.call(call);
            if call.is_failed {
                return false;
            }
            let method = types.method(call.sig.sym);
            (method.flags, method.owner)
        } else {
            let field = self.parent().filter(|above| {
                field_access(self.file, *above).is_some_and(|(target, _)| target == self.id)
            });
            let Some(Variable::Field { field, .. }) =
                field.and_then(|above| types.reference(above))
            else {
                return false;
            };
            let field = types.field(field);
            (field.flags, field.owner)
        };
        flags & VISIBLE == 0
            && package(self.file, self.source)
                .is_some_and(|package| package != types.class(owner).package)
    }

    #[expect(
        clippy::nonminimal_bool,
        reason = "the written form follows the rule it checks"
    )]
    fn is_redundant(&self) -> bool {
        let types = self.file.types();
        if self.narrows_outer() {
            return false;
        }
        if types.is_same(self.source, self.coercion) {
            return true;
        }
        if self.kind == ContextKind::Missing {
            return self.source != Ty::NULL
                && types.is_assignable(self.source, self.coercion)
                && !(types.is_raw(self.coercion) && !types.is_raw(self.source))
                && !self.is_lambda_result();
        }
        !self.determines_context() && self.is_implied()
    }

    fn narrows_outer(&self) -> bool {
        let Data::NewClass {
            enclosing: Some(outer),
            ..
        } = self.file.data(self.operand)
        else {
            return false;
        };
        let types = self.file.types();
        let outer = types.type_of(*outer);
        !types.is_unresolved(outer)
            && types
                .enclosing_type(self.coercion)
                .is_some_and(|wanted| !types.is_assignable(outer, wanted))
    }

    fn is_lambda_result(&self) -> bool {
        let Some(parent) = self.parent() else {
            return false;
        };
        let target = match self.file.data(parent) {
            Data::Return { .. } => self.file.types().return_target(parent),
            _ => Some(parent),
        };
        target.is_some_and(|target| matches!(self.file.data(target), Data::Lambda { .. }))
    }

    fn is_implied(&self) -> bool {
        let types = self.file.types();
        let Some(target) = self.target.filter(|_| self.kind != ContextKind::Invocation) else {
            return false;
        };
        let is_accepted = if self.kind == ContextKind::Cast {
            types.is_castable(self.source, target)
        } else {
            types.is_convertible(self.source, target)
        };
        types.is_convertible(self.source, self.coercion)
            && is_accepted
            && (target.is_primitive() == self.coercion.is_primitive()
                || types.is_assignable(self.source.unboxed(), target.unboxed()))
    }

    fn determines_context(&self) -> bool {
        let file = self.file;
        let types = file.types();
        let is_own = |id: Id| tree::strip(file, id) == self.id;
        match self.parent().map(|above| file.data(above)) {
            Some(Data::Conditional { condition, .. }) => !is_own(*condition),
            Some(Data::Binary { op, left, right }) => {
                let is_left = is_own(*left);
                let other = types.type_of(if is_left { *right } else { *left });
                match self.kind {
                    ContextKind::Text if *op == BinaryOp::Plus => {
                        !types.is_subtype_of(other, "java.lang.String")
                            && !types.is_subtype_of(self.source, "java.lang.String")
                    }
                    ContextKind::Numeric if is_shift(*op) => {
                        let source = self.source.unboxed();
                        is_left && (source == Ty::INT || !types.is_assignable(source, Ty::INT))
                    }
                    ContextKind::Numeric if is_promoted(*op) => {
                        types.promoted(self.source, other) != types.promoted(self.coercion, other)
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn is_redundant_receiver(&self) -> bool {
        let Some(call) = self.called() else {
            return false;
        };
        let types = self.file.types();
        let sig = types.call(call).sig;
        let (params, ret) = types.declared_signature(sig.sym);
        let is_open = |ty: Ty| types.is_generic(ty) || types.is_type_variable(ty);
        if params.into_iter().any(is_open) {
            return false;
        }
        let owner = if is_open(ret) {
            if types.is_raw(self.coercion) && self.is_chained(call) {
                return false;
            }
            sig.owner
        } else {
            erased_owner(self.file, &sig)
        };
        types.is_type_a(self.source, owner)
    }

    fn is_chained(&self, call: Id) -> bool {
        let (kind, _) = self.file.types().conversion(call);
        matches!(kind, ContextKind::Missing | ContextKind::Invocation)
    }
}

fn erased_owner(file: &File<'_>, sig: &Sig) -> Ty {
    file.types().erasure(sig.owner)
}
