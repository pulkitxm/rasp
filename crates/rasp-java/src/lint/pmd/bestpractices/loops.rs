use super::super::report::{Kind, report};
use super::super::tree::{self, Role};
use super::super::types::{NameKind, Ty};
use super::super::{File, Violation};
use crate::ast::{BinaryOp, Data, Id, LiteralKind, UnaryOp};

const RULE: Kind = ("ForLoopCanBeForeach", 3);
const DEEPEST: usize = 10_000;

struct Loop<'f> {
    id: Id,
    condition: Id,
    update: &'f [Id],
}

pub(super) fn indexed(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::For {
            init,
            condition: Some(condition),
            update,
            ..
        } = &node.data
        else {
            continue;
        };
        if init.is_empty() && update.is_empty() {
            continue;
        }
        let Some(index) = index_of(file, init, update) else {
            continue;
        };
        let types = file.types();
        let ty = types.type_of(index);
        let looping = Loop {
            id,
            condition: tree::strip(file, *condition),
            update,
        };
        let is_replaceable = if ty == Ty::INT {
            counts(file, &looping, index)
        } else {
            types.is_kind_of(ty, "java.util.Iterator") && iterates(file, &looping, index)
        };
        if is_replaceable {
            let message = "This for loop can be replaced by a foreach loop";
            report(file, found, RULE, tree::span(file, id), message);
        }
    }
}

fn index_of(file: &File<'_>, init: &[Id], update: &[Id]) -> Option<Id> {
    match init {
        [] => updated(file, update),
        [only] => {
            let init = tree::variable(file, *only)?.init?;
            let is_start = is_int(file, init, 0)
                || file
                    .types()
                    .matches(tree::strip(file, init), "java.lang.Iterable#iterator()");
            is_start.then_some(*only)
        }
        _ => None,
    }
}

fn is_int(file: &File<'_>, id: Id, wanted: i64) -> bool {
    let id = tree::strip(file, id);
    let Data::Literal {
        kind: LiteralKind::Int | LiteralKind::Long,
    } = file.data(id)
    else {
        return false;
    };
    let folded = file.types().constant(id);
    folded.is_some_and(|folded| folded.value.long() & 0xffff_ffff == wanted)
}

fn updated(file: &File<'_>, update: &[Id]) -> Option<Id> {
    let [only] = update else {
        return None;
    };
    let expr = match file.data(*only) {
        Data::ExpressionStatement { expr } => *expr,
        _ => *only,
    };
    match tree::stripped(file, expr) {
        Data::Unary {
            op: UnaryOp::PreIncrement | UnaryOp::PostIncrement,
            expr,
        } => {
            let expr = tree::strip(file, *expr);
            _ = tree::accessed(file, expr)?;
            file.types().declaration(expr)
        }
        Data::CompoundAssignment {
            op: BinaryOp::Plus,
            target,
            value,
        } if is_int(file, *value, 1) => named(file, *target),
        Data::Assignment { target, value } => {
            let declared = named(file, *target)?;
            let Data::Binary {
                op: BinaryOp::Plus,
                left,
                right,
            } = tree::stripped(file, *value)
            else {
                return None;
            };
            let is_own = |id: Id| named(file, id) == Some(declared);
            let is_next = is_own(*left) && is_int(file, *right, 1)
                || is_int(file, *left, 1) && is_own(*right);
            is_next.then_some(declared)
        }
        _ => None,
    }
}

fn is_reference(file: &File<'_>, id: Id) -> bool {
    file.types().name_kind(id) == NameKind::Variable && !is_qualified_class(file, id)
}

fn is_qualified_class(file: &File<'_>, id: Id) -> bool {
    matches!(file.data(id), Data::MemberSelect { name, .. } if matches!(*name, "class" | "this" | "super"))
}

fn named(file: &File<'_>, id: Id) -> Option<Id> {
    let id = tree::strip(file, id);
    if !is_reference(file, id) {
        return None;
    }
    file.types().declaration(id)
}

fn counts(file: &File<'_>, looping: &Loop<'_>, index: Id) -> bool {
    let Some(iterable) = iterable_of(file, looping.condition, index) else {
        return false;
    };
    let types = file.types();
    let ty = types.type_of(iterable);
    let is_array = types.component(ty).is_some();
    if !is_array && !types.is_kind_of(ty, "java.util.List")
        || updated(file, looping.update) != Some(index)
    {
        return false;
    }
    types.usages(index).iter().all(|usage| {
        is_in_header(file, looping, *usage)
            || if is_array {
                reads_element(file, *usage, iterable)
            } else {
                gets_element(file, *usage, iterable)
            }
    })
}

fn iterable_of(file: &File<'_>, condition: Id, index: Id) -> Option<Id> {
    let Data::Binary { op, left, right } = file.data(condition) else {
        return None;
    };
    if named(file, *left) != Some(index) {
        return None;
    }
    let size = match op {
        BinaryOp::Less => *right,
        BinaryOp::LessEqual => match tree::stripped(file, *right) {
            Data::Binary {
                op: BinaryOp::Minus,
                left,
                right,
            } if is_int(file, *right, 1) => *left,
            _ => return None,
        },
        _ => return None,
    };
    let size = tree::strip(file, size);
    let iterable = match file.data(size) {
        Data::MemberSelect {
            expr,
            name: "length",
        } => *expr,
        Data::MethodInvocation { .. }
            if file.types().matches(size, "java.util.Collection#size()") =>
        {
            tree::called(file, size)?.0?
        }
        _ => return None,
    };
    let iterable = tree::strip(file, iterable);
    (is_reference(file, iterable) && file.types().reference(iterable).is_some()).then_some(iterable)
}

fn is_in_header(file: &File<'_>, looping: &Loop<'_>, usage: Id) -> bool {
    let mut top = usage;
    for above in file.ancestors(usage) {
        let data = file.data(above);
        if !data.is_expression() || matches!(data, Data::Lambda { .. }) {
            break;
        }
        top = above;
    }
    if tree::strip(file, top) == looping.condition {
        return true;
    }
    looping
        .update
        .iter()
        .any(|update| match file.data(*update) {
            Data::ExpressionStatement { expr } => *expr == top,
            _ => *update == top,
        })
}

fn reads_element(file: &File<'_>, usage: Id, array: Id) -> bool {
    let Some(access) = tree::parent(file, usage) else {
        return false;
    };
    let Data::ArrayAccess { expr, .. } = file.data(access) else {
        return false;
    };
    !tree::is_written(file, access) && is_same_variable(file, *expr, array)
}

fn gets_element(file: &File<'_>, usage: Id, list: Id) -> bool {
    let Some(call) = tree::parent(file, usage) else {
        return false;
    };
    let Some((Some(owner), _, args)) = tree::called(file, call) else {
        return false;
    };
    args.iter().any(|arg| tree::strip(file, *arg) == usage)
        && file.types().matches(call, "java.util.List#get(int)")
        && is_same_variable(file, owner, list)
}

fn is_this(file: &File<'_>, id: Id) -> bool {
    matches!(file.data(id), Data::Identifier { name: "this" })
}

fn is_any_this(file: &File<'_>, id: Id) -> bool {
    is_this(file, id) || matches!(file.data(id), Data::MemberSelect { name: "this", .. })
}

fn is_same_variable(file: &File<'_>, left: Id, right: Id) -> bool {
    let (mut left, mut right) = (left, right);
    for _ in 0..DEEPEST {
        left = tree::strip(file, left);
        right = tree::strip(file, right);
        if !is_reference(file, left) || !is_reference(file, right) {
            return is_any_this(file, left) && is_any_this(file, right);
        }
        let types = file.types();
        let same = match (types.reference(left), types.reference(right)) {
            (Some(left), Some(right)) => types.is_same_variable(left, right),
            _ => false,
        };
        if !same {
            return false;
        }
        match (file.data(left), file.data(right)) {
            (Data::Identifier { .. }, Data::Identifier { .. }) => return true,
            (Data::MemberSelect { expr, .. }, Data::Identifier { .. })
            | (Data::Identifier { .. }, Data::MemberSelect { expr, .. }) => {
                return is_this(file, tree::strip(file, *expr));
            }
            (Data::MemberSelect { expr: first, .. }, Data::MemberSelect { expr: second, .. }) => {
                left = *first;
                right = *second;
            }
            _ => return false,
        }
    }
    false
}

fn iterates(file: &File<'_>, looping: &Loop<'_>, iterator: Id) -> bool {
    let usages = file.types().usages(iterator);
    let [first, second] = &*usages else {
        return false;
    };
    let asks = |usage: Id| {
        receiver_call(file, usage) == Some(looping.condition)
            && file
                .types()
                .matches(looping.condition, "java.util.Iterator#hasNext()")
    };
    let advances = |usage: Id| {
        receiver_call(file, usage)
            .is_some_and(|call| file.types().matches(call, "java.util.Iterator#next()"))
            && file.ancestors(usage).any(|above| above == looping.id)
    };
    let is_local = tree::role(file, iterator) != Role::Field;
    is_local && (asks(*first) && advances(*second) || advances(*first) && asks(*second))
}

fn receiver_call(file: &File<'_>, usage: Id) -> Option<Id> {
    let select = tree::parent(file, usage)?;
    let call = file.parent(select)?;
    matches!(file.data(call), Data::MethodInvocation { select: own, .. } if *own == select)
        .then_some(call)
}
