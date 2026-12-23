use super::super::printing::print;
use super::super::project::Check;
use super::super::report::{Kind, report};
use super::super::tree;
use super::super::types::{NameKind, Sig, access};
use super::super::{File, Violation};
use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;

const RULE: Kind = ("LambdaCanBeMethodReference", 3);

#[derive(Clone, Copy)]
struct Ignored {
    may_npe: bool,
    is_method: bool,
}

const DEFAULT: Ignored = Ignored {
    may_npe: false,
    is_method: true,
};

pub(super) fn method_references(file: &File<'_>, found: &mut Vec<Violation>) {
    replaceable(file, DEFAULT, found);
}

pub(crate) fn reference_candidates(options: &mut Options<'_>) -> Check {
    let ignored = Ignored {
        may_npe: options.flag("ignoreIfMayNPE", false),
        is_method: options.flag("ignoreIfReceiverIsMethod", true),
    };
    Box::new(move |file, found| replaceable(file, ignored, found))
}

fn replaceable(file: &File<'_>, ignored: Ignored, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::Lambda { params, body } = &node.data else {
            continue;
        };
        let Some(call) = called_only(file, *body) else {
            continue;
        };
        let Some((receiver, name, args)) = tree::called(file, call) else {
            continue;
        };
        if matches!(name, "this" | "super")
            || params.iter().any(|param| is_annotated(file, *param))
            || !passes_on(file, params, receiver, args)
            || !is_movable(file, receiver, ignored, params.len() == args.len())
        {
            continue;
        }
        let types = file.types();
        let invocation = types.call(call);
        if invocation.is_failed || !types.accepts_reference(id, call) {
            continue;
        }
        let has_receiver = args.len() != params.len();
        let shown = left_side(file, call, receiver, &invocation.sig, has_receiver);
        let message =
            format!("Lambda expression could be written as a method reference: `{shown}::{name}`");
        report(file, found, RULE, tree::span(file, id), message);
    }
}

fn called_only(file: &File<'_>, body: Id) -> Option<Id> {
    let expr = match file.data(body) {
        Data::Block { statements, .. } => {
            let [only] = statements.as_slice() else {
                return None;
            };
            let Data::Return { expr } = file.data(*only) else {
                return None;
            };
            (*expr)?
        }
        _ => body,
    };
    let call = tree::strip(file, expr);
    matches!(file.data(call), Data::MethodInvocation { .. }).then_some(call)
}

fn is_annotated(file: &File<'_>, param: Id) -> bool {
    tree::variable(file, param)
        .is_some_and(|param| !tree::annotations(file, param.modifiers).is_empty())
}

fn passes_on(file: &File<'_>, params: &[Id], receiver: Option<Id>, args: &[Id]) -> bool {
    let is_reference = |expr: Id, param: Id| {
        let expr = tree::strip(file, expr);
        matches!(file.data(expr), Data::Identifier { .. })
            && file.types().declaration(expr) == Some(param)
    };
    let rest = match params.split_first() {
        Some((first, rest)) if params.len() == args.len() + 1 => {
            if !receiver.is_some_and(|receiver| is_reference(receiver, *first)) {
                return false;
            }
            rest
        }
        _ => params,
    };
    rest.len() == args.len()
        && args
            .iter()
            .zip(rest)
            .all(|(arg, param)| is_reference(*arg, *param))
}

#[expect(
    clippy::nonminimal_bool,
    reason = "the written form follows the rule it checks"
)]
fn is_movable(file: &File<'_>, receiver: Option<Id>, ignored: Ignored, may_npe: bool) -> bool {
    let Some(receiver) = receiver else {
        return true;
    };
    let mut receiver = tree::strip(file, receiver);
    while let Data::TypeCast { expr, .. } = file.data(receiver) {
        receiver = tree::strip(file, *expr);
    }
    let creates = tree::descendants(file, receiver, false)
        .into_iter()
        .chain([receiver])
        .any(|id| matches!(file.data(id), Data::NewClass { .. }));
    if creates {
        return false;
    }
    let is_method = matches!(file.data(receiver), Data::MethodInvocation { .. });
    is_safe(file, receiver) || !(ignored.is_method && is_method) && !(ignored.may_npe && may_npe)
}

fn is_safe(file: &File<'_>, receiver: Id) -> bool {
    match file.data(receiver) {
        Data::Identifier {
            name: "this" | "super",
        }
        | Data::MemberSelect {
            name: "this" | "super" | "class",
            ..
        }
        | Data::Literal { .. } => true,
        Data::Identifier { .. } | Data::MemberSelect { .. } => {
            file.types().name_kind(receiver) == NameKind::Type
        }
        _ => false,
    }
}

fn left_side(
    file: &File<'_>,
    call: Id,
    receiver: Option<Id>,
    sig: &Sig,
    has_receiver: bool,
) -> String {
    let types = file.types();
    let method = types.method(sig.sym);
    let is_static = method.flags & access::STATIC != 0;
    match receiver {
        Some(receiver) if !has_receiver => {
            let receiver = tree::strip(file, receiver);
            let shown = print(file, receiver, usize::MAX);
            if is_primary(file, receiver) {
                shown
            } else {
                format!("({shown})")
            }
        }
        None if !has_receiver && !is_static => {
            let enclosing =
                tree::enclosing_class(file, call).and_then(|class| types.declared_class(class));
            let holder = enclosing
                .and_then(|enclosing| types.receiver_class(enclosing, method.owner))
                .filter(|holder| Some(*holder) != enclosing);
            holder.map_or_else(
                || "this".to_owned(),
                |holder| format!("{}.this", types.class(holder).simple),
            )
        }
        _ => {
            let mut dimensions = 0;
            let mut owner = sig.owner;
            while let Some(component) = types.component(owner) {
                owner = component;
                dimensions += 1;
            }
            let shown = types
                .class_of(owner)
                .map_or_else(|| types.describe(owner), |class| types.class(class).simple);
            shown + &"[]".repeat(dimensions)
        }
    }
}

fn is_primary(file: &File<'_>, expr: Id) -> bool {
    matches!(
        file.data(expr),
        Data::Identifier { .. }
            | Data::MemberSelect { .. }
            | Data::Literal { .. }
            | Data::MethodInvocation { .. }
            | Data::NewClass { .. }
            | Data::NewArray { .. }
            | Data::ArrayAccess { .. }
            | Data::MemberReference { .. }
    )
}
