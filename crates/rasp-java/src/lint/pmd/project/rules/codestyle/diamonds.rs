use crate::ast::{Class, Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::expressions::constructor_call;
use crate::lint::pmd::printing::length;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::NameKind;
use crate::token::TokenKind;

const RULE: Kind = ("UseDiamondOperator", 3);
const LONGEST: usize = 25;

pub(super) fn missing(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, _) in file.nodes() {
            let Some((ty, args)) = constructor_call(file, id) else {
                continue;
            };
            let ty = bare(file, ty);
            let written = type_arguments(file, ty);
            if written.is_some_and(|(_, args)| args.is_empty()) || !may_infer(file, id, ty) {
                continue;
            }
            let (span, start) = match written {
                Some((inner, _)) => (
                    arguments_span(file, ty, inner),
                    "Explicit type arguments can be replaced by a diamond",
                ),
                None => (
                    tree::span(file, ty),
                    "Raw type use may be avoided by using a diamond",
                ),
            };
            let mut shown = String::new();
            print_type(file, ty, &mut shown);
            let args = printed_arguments(file, ty, args);
            let message = format!("{start}: `new {shown}<>{args}`");
            report(file, found, RULE, span, message);
        }
    })
}

fn bare(file: &File<'_>, mut ty: Id) -> Id {
    while let Data::AnnotatedType { ty: inner, .. } = file.data(ty) {
        ty = *inner;
    }
    ty
}

fn type_arguments<'f>(file: &'f File<'_>, ty: Id) -> Option<(Id, &'f [Id])> {
    match file.data(ty) {
        Data::ParameterizedType { ty, args } => Some((*ty, args)),
        _ => None,
    }
}

fn may_infer(file: &File<'_>, id: Id, ty: Id) -> bool {
    let types = file.types();
    let created = types.type_of(ty);
    if types.is_unresolved(created) || !types.is_generic(created) {
        return false;
    }
    let body = match file.data(id) {
        Data::NewClass { body, .. } => *body,
        _ => None,
    };
    let class = body.and_then(|body| Some((body, tree::class(file, body)?)));
    let is_token = class.is_some_and(|(body, class)| {
        type_arguments(file, ty).is_some()
            && is_empty(file, body, class)
            && types.has_field_of(created, "java.lang.reflect.Type")
    });
    !is_token && types.accepts_diamond(id)
}

fn is_empty(file: &File<'_>, body: Id, class: &Class<'_>) -> bool {
    class.members.is_empty() && tree::empty_declarations(file, body, class).is_empty()
}

fn arguments_span(file: &File<'_>, ty: Id, inner: Id) -> Span {
    let (_, end) = tree::span(file, ty);
    let open = file.next(file.ast[inner].end);
    (open.map_or(end, |token| token.start), end)
}

fn print_type(file: &File<'_>, ty: Id, out: &mut String) {
    match file.data(ty) {
        Data::ParameterizedType { ty, .. } | Data::AnnotatedType { ty, .. } => {
            print_type(file, *ty, out);
        }
        Data::MemberSelect { expr, name } => {
            if matches!(
                file.data(*expr),
                Data::Identifier { .. } | Data::MemberSelect { .. }
            ) && file.types().name_kind(*expr) != NameKind::Type
            {
                let (start, end) = tree::span(file, *expr);
                out.extend(file.text(start, end).chars().filter(|c| !c.is_whitespace()));
            } else {
                print_type(file, *expr, out);
            }
            out.push('.');
            out.push_str(name);
        }
        Data::Identifier { name } => out.push_str(name),
        _ => {}
    }
}

fn printed_arguments<'s>(file: &File<'s>, ty: Id, args: &[Id]) -> &'s str {
    let Some(last) = args.last() else {
        return "()";
    };
    let mut open = file.next(file.ast[ty].end);
    while let Some(token) = open.filter(|token| token.kind != TokenKind::LeftParen) {
        open = file.next(token.end);
    }
    let close = file.next(file.ast[*last].end);
    let (Some(open), Some(close)) = (open, close) else {
        return "(...)";
    };
    let text = file.text(open.start, close.end);
    if length(text) <= LONGEST && !text.contains('\n') {
        text
    } else {
        "(...)"
    }
}
