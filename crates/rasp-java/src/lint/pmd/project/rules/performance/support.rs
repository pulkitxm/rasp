use crate::ast::{BinaryOp, Data, Id, LiteralKind};
use crate::lint::pmd::expressions::constructor_call;
use crate::lint::pmd::types::Constant;
use crate::lint::pmd::typing::is_exactly;
use crate::lint::pmd::{File, tree};

pub(crate) const STRING: &str = "java.lang.String";

pub(crate) fn is_string(file: &File<'_>, id: Id) -> bool {
    is_exactly(file, id, STRING)
}

pub(crate) fn is_concatenation(file: &File<'_>, id: Id) -> bool {
    let is_sum = matches!(
        file.data(id),
        Data::Binary {
            op: BinaryOp::Plus,
            ..
        }
    );
    is_sum && is_string(file, id)
}

pub(crate) fn receiver(file: &File<'_>, call: Id) -> Option<Id> {
    let (target, ..) = tree::called(file, call)?;
    target.map(|target| tree::strip(file, target))
}

pub(crate) fn method_name<'s>(file: &File<'s>, call: Id) -> Option<&'s str> {
    tree::called(file, call).map(|(_, name, _)| name)
}

pub(crate) fn call_on(file: &File<'_>, id: Id) -> Option<Id> {
    let select = tree::parent(file, id)?;
    if !matches!(file.data(select), Data::MemberSelect { .. }) {
        return None;
    }
    let call = file.parent(select)?;
    (receiver(file, call) == Some(id)).then_some(call)
}

pub(crate) fn argument_of(file: &File<'_>, id: Id) -> Option<Id> {
    let top = tree::outermost(file, id);
    let above = file.parent(top)?;
    match file.data(above) {
        Data::MethodInvocation { args, .. } | Data::NewClass { args, .. } => {
            args.contains(&top).then_some(above)
        }
        _ => None,
    }
}

pub(crate) fn is_builder(file: &File<'_>, node: Id) -> bool {
    is_exactly(file, node, "java.lang.StringBuilder")
        || is_exactly(file, node, "java.lang.StringBuffer")
}

pub(crate) fn builder_arguments<'f>(file: &'f File<'_>, id: Id) -> Option<&'f [Id]> {
    if let Some((Some(target), "append", args)) = tree::called(file, id) {
        return is_builder(file, tree::strip(file, target)).then_some(args);
    }
    let (ty, args) = constructor_call(file, id)?;
    is_builder(file, ty).then_some(args)
}

pub(crate) const fn is_loop(data: &Data<'_>) -> bool {
    matches!(
        data,
        Data::For { .. } | Data::ForEach { .. } | Data::While { .. } | Data::DoWhile { .. }
    )
}

fn siblings<'f>(file: &'f File<'_>, id: Id) -> &'f [Id] {
    match file.parent(id).map(|above| file.data(above)) {
        Some(Data::Block { statements, .. } | Data::Case { statements, .. }) => statements,
        Some(Data::Class(class)) => &class.members,
        Some(Data::For { init, .. }) if init.contains(&id) => init,
        Some(Data::CompilationUnit { types, .. }) => types,
        _ => &[],
    }
}

fn declaration<'f>(file: &'f File<'_>, id: Id) -> (&'f [Id], Option<Id>) {
    let all = siblings(file, id);
    let start = tree::span(file, id).0;
    let next = all.partition_point(|other| tree::span(file, *other).0 <= start);
    let modifiers = |other: &Id| tree::variable(file, *other).map(|variable| variable.modifiers);
    let own = modifiers(&id);
    let is_beside = |other: &&Id| own.is_some() && modifiers(other) == own;
    let (before, after) = all.split_at_checked(next).unwrap_or_default();
    let more = after.iter().take_while(is_beside).count();
    let from = next - before.iter().rev().take_while(is_beside).count();
    let to = next + more;
    (all.get(from..to).unwrap_or_default(), all.get(to).copied())
}

pub(crate) fn declarators<'f>(file: &'f File<'_>, id: Id) -> &'f [Id] {
    declaration(file, id).0
}

pub(crate) fn statement_after(file: &File<'_>, id: Id) -> Option<Id> {
    declaration(file, id).1
}

pub(crate) fn string_literal(file: &File<'_>, id: Id) -> Option<usize> {
    if !matches!(
        file.data(id),
        Data::Literal {
            kind: LiteralKind::String | LiteralKind::TextBlock
        }
    ) {
        return None;
    }
    match file.types().constant(id)?.value {
        Constant::Text(text) => Some(text.encode_utf16().count()),
        _ => None,
    }
}

pub(crate) fn literal_kind(file: &File<'_>, id: Id) -> Option<LiteralKind> {
    let Data::Literal { kind } = *file.data(id) else {
        return None;
    };
    let start = file.ast[id].start;
    (file.text(start, start + 1) != "-").then_some(kind)
}

pub(crate) fn whole_number(file: &File<'_>, id: Id) -> Option<i32> {
    let id = tree::strip(file, id);
    match literal_kind(file, id)? {
        LiteralKind::Int | LiteralKind::Long => number(file, id),
        _ => None,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the conversion of the language"
)]
pub(crate) fn number(file: &File<'_>, id: Id) -> Option<i32> {
    let folded = file.types().constant(id)?;
    folded.value.is_number().then(|| folded.value.long() as i32)
}
