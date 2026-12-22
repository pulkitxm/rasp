use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::expressions::constructor_call;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::{ContextKind, Sig, Ty, Types, access};
use crate::lint::pmd::{File, Violation};

const RULE: Kind = ("UnnecessaryBoxing", 3);

pub fn conversions(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, node) in file.nodes() {
            let reason = match &node.data {
                Data::NewClass { .. } => created(file, id),
                Data::MethodInvocation { .. } => called(file, id),
                _ => None,
            };
            if let Some(reason) = reason {
                add(file, id, &reason, found);
            }
        }
    })
}

fn add(file: &File<'_>, id: Id, reason: &str, found: &mut Vec<Violation>) {
    let message = format!("Unnecessary {reason}");
    report(file, found, RULE, tree::location(file, id), message);
}

const fn is_boxed(ty: Ty) -> bool {
    !ty.is_primitive() && ty.unboxed().is_primitive()
}

fn created(file: &File<'_>, id: Id) -> Option<String> {
    let (_, args) = constructor_call(file, id)?;
    let [arg] = args else {
        return None;
    };
    let types = file.types();
    let is_boxing = is_boxed(types.type_of(id)) && types.type_of(*arg).is_primitive();
    is_boxing.then(|| check(file, id, *arg)).flatten()
}

fn called(file: &File<'_>, id: Id) -> Option<String> {
    let (target, name, args) = tree::called(file, id)?;
    let is_factory = name == "valueOf";
    let is_unboxing = matches!(
        name,
        "booleanValue"
            | "charValue"
            | "byteValue"
            | "shortValue"
            | "intValue"
            | "longValue"
            | "floatValue"
            | "doubleValue"
    );
    if !is_factory && !is_unboxing {
        return None;
    }
    let types = file.types();
    let call = types.call(id);
    if call.is_failed || !is_boxed(call.sig.owner) {
        return None;
    }
    let sig = &call.sig;
    let is_static = types.method(sig.sym).flags & access::STATIC != 0;
    if is_unboxing {
        let is_simple = !is_static && sig.params.is_empty() && sig.ret.is_primitive();
        return target
            .filter(|_| is_simple)
            .and_then(|target| check(file, id, target));
    }
    let first = sig.params.first().filter(|_| is_static)?;
    match sig.params.len() {
        1 if first.is_primitive() => check(file, id, *args.first()?),
        1 | 2 if types.is_subtype_of(*first, "java.lang.String") => parsed(file, id, sig.owner),
        _ => None,
    }
}

fn parsed(file: &File<'_>, id: Id, output: Ty) -> Option<String> {
    let types = file.types();
    let target = types.conversion(id).1?;
    if !target.is_primitive() || output.unboxed() != target {
        return None;
    }
    let name = types.print(target);
    let (first, rest) = name.split_at_checked(1)?;
    Some(format!(
        "implicit unboxing. Use {}.parse{}{rest}(...) instead",
        simple(&types.print(output)),
        first.to_uppercase()
    ))
}

fn check(file: &File<'_>, id: Id, from: Id) -> Option<String> {
    let types = file.types();
    let (source, output) = (types.type_of(from), types.type_of(id));
    let (kind, target) = types.conversion(id);
    if source.is_primitive() && !output.is_primitive() && target.is_none() && is_qualifier(file, id)
    {
        return None;
    }
    if types.is_same(source, output) {
        return Some("boxing of boxed value".to_owned());
    }
    let is_implicit =
        target.is_some_and(|target| is_realisable(types, source, target, kind, output));
    if !is_implicit && !is_lambda_result(file, id)
        || is_boxed(source) && output.is_primitive() && selects_overload(file, id)
    {
        return None;
    }
    if types.is_same(source.unboxed(), output) {
        return Some("explicit unboxing".to_owned());
    }
    if types.is_same(source.boxed(), output) {
        return Some("explicit boxing".to_owned());
    }
    let target = target?;
    let name = |ty: Ty| simple(&types.print(ty));
    let mut reason = format!(
        "explicit conversion from {} to {}",
        name(source),
        name(target)
    );
    if !types.is_same(output, target) {
        reason.push_str(" through ");
        reason.push_str(&name(output));
    }
    Some(reason)
}

fn simple(name: &str) -> String {
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.');
    let mut text = String::new();
    let mut rest = name;
    while !rest.is_empty() {
        let end = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        text.push_str(word.rsplit(['.', '$']).next().unwrap_or_default());
        let end = after.find(is_part).unwrap_or(after.len());
        let (between, after) = after.split_at(end);
        text.push_str(between);
        rest = after;
    }
    text
}

fn is_qualifier(file: &File<'_>, id: Id) -> bool {
    match tree::parent_data(file, id) {
        Some(Data::MemberSelect { .. } | Data::MemberReference { .. }) => true,
        Some(Data::ArrayAccess { expr, .. }) => tree::strip(file, *expr) == id,
        Some(Data::NewClass { enclosing, .. }) => {
            enclosing.is_some_and(|outer| tree::strip(file, outer) == id)
        }
        _ => false,
    }
}

fn converted(types: Types<'_, '_>, from: Ty, to: Ty, kind: ContextKind) -> Option<Ty> {
    if kind == ContextKind::Cast {
        return Some(if from.is_primitive() != to.is_primitive() {
            if from.is_primitive() {
                from.boxed()
            } else {
                from.unboxed()
            }
        } else if from.is_numeric() && to.is_numeric() {
            to
        } else {
            from
        });
    }
    if !to.is_primitive() {
        let boxed = from.boxed();
        return types.is_assignable(boxed, to).then_some(boxed);
    }
    let from = from.unboxed();
    (from.is_primitive() && types.is_assignable(from, to)).then_some(to)
}

fn is_realisable(
    types: Types<'_, '_>,
    source: Ty,
    target: Ty,
    kind: ContextKind,
    output: Ty,
) -> bool {
    let direct = converted(types, source, target, kind);
    let through = converted(types, output, target, kind);
    let is_same = direct
        .zip(through)
        .is_some_and(|(direct, through)| types.is_same(direct, through));
    is_same
        && (types.is_assignable(source.boxed(), output.boxed())
            || types.is_assignable(source.unboxed(), output.unboxed()))
}

fn is_lambda_result(file: &File<'_>, id: Id) -> bool {
    let Some(parent) = tree::parent(file, id) else {
        return false;
    };
    let target = match file.data(parent) {
        Data::Return { .. } => file.types().return_target(parent),
        _ => Some(parent),
    };
    let Some(Data::Lambda { params, .. }) = target.map(|target| file.data(target)) else {
        return false;
    };
    params
        .iter()
        .any(|param| tree::variable(file, *param).is_some_and(|param| param.ty.is_none()))
}

fn selects_overload(file: &File<'_>, id: Id) -> bool {
    let Some((call, at)) = invocation(file, id) else {
        return false;
    };
    let types = file.types();
    let sig = types.call(call).sig;
    let takes = |sig: &Sig, is: &dyn Fn(Ty) -> bool| sig.params.get(at).is_some_and(|ty| is(*ty));
    if !takes(&sig, &Ty::is_primitive) {
        return false;
    }
    let overloads = types.overloads(call);
    overloads
        .iter()
        .any(|other| takes(other, &|ty| !ty.is_primitive()) && !types.is_same_method(other, &sig))
}

fn invocation(file: &File<'_>, id: Id) -> Option<(Id, usize)> {
    let mut parent = tree::parent(file, id)?;
    if matches!(file.data(parent), Data::MemberSelect { .. }) {
        parent = file.parent(parent)?;
        return matches!(file.data(parent), Data::MethodInvocation { .. }).then_some((parent, 0));
    }
    let args = match file.data(parent) {
        Data::MethodInvocation { args, .. } => args,
        Data::NewClass { args, .. } if constructor_call(file, parent).is_some() => args,
        _ => return None,
    };
    let at = args.iter().position(|arg| tree::strip(file, *arg) == id);
    Some((parent, at.unwrap_or(0)))
}
