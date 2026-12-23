use super::File;
use super::codestyle::{Necessity, depth, needed};
use super::literal::unicode;
use super::report::place;
use super::tree;
use super::types::NameKind;
use crate::ast::{Data, Id};

const LONGEST_ARGUMENTS: usize = 20;
const BLOCK: &str = "{ ... }";

enum Piece<'f> {
    Text(&'f str),
    Literal(&'f str),
    Type(Id),
    Void(Id),
    Expression(Id),
    Operand(Id),
    Arguments {
        rest: &'f [Id],
        start: usize,
        is_first: bool,
    },
}

pub(super) fn length(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

pub(super) fn print(file: &File<'_>, id: Id, longest: usize) -> String {
    let mut out = String::new();
    let mut size = 0;
    let mut pieces = vec![Piece::Expression(id)];
    while let Some(piece) = pieces.pop() {
        let before = out.len();
        match piece {
            Piece::Text(text) => out.push_str(text),
            Piece::Literal(text) => out.push_str(&unicode(text)),
            Piece::Type(ty) => tree::print_type(file, ty, &mut out),
            Piece::Void(ty) => {
                let (line, column) = place(file, tree::span(file, ty).0);
                let at = format!("[VoidType:{line}:{column}]");
                out.extend(["<<NOT_IMPLEMENTED: !debug only! ", &at, ">>"]);
            }
            Piece::Expression(id) => expand(file, tree::strip(file, id), &mut pieces),
            Piece::Operand(id) => {
                let inner = tree::strip(file, id);
                let keeps = depth(file, inner) > 0 && needed(file, inner) != Necessity::Never;
                if keeps {
                    pieces.push(Piece::Text(")"));
                    pieces.push(Piece::Expression(inner));
                    out.push('(');
                } else {
                    pieces.push(Piece::Expression(inner));
                }
            }
            Piece::Arguments {
                rest,
                start,
                is_first,
            } => {
                let start = if is_first { size } else { start };
                match rest.split_first() {
                    None if is_first => out.push_str("()"),
                    None => out.push(')'),
                    Some(_) if !is_first && size - start >= LONGEST_ARGUMENTS => {
                        out.push_str("...)");
                    }
                    Some((argument, rest)) => {
                        out.push_str(if is_first { "(" } else { ", " });
                        pieces.push(Piece::Arguments {
                            rest,
                            start,
                            is_first: false,
                        });
                        pieces.push(Piece::Expression(*argument));
                    }
                }
            }
        }
        size += length(out.get(before..).unwrap_or_default());
        if size > longest {
            break;
        }
    }
    out
}

fn types(args: &[Id], parts: &mut Vec<Piece<'_>>) {
    for (index, ty) in args.iter().enumerate() {
        parts.push(Piece::Text(if index == 0 { "<" } else { ", " }));
        parts.push(Piece::Type(*ty));
    }
    if !args.is_empty() {
        parts.push(Piece::Text(">"));
    }
}

const fn arguments(args: &[Id]) -> Piece<'_> {
    Piece::Arguments {
        rest: args,
        start: 0,
        is_first: true,
    }
}

fn dotted<'f>(file: &'f File<'_>, id: Id, parts: &mut Vec<Piece<'f>>) {
    let mut names = Vec::new();
    let mut at = id;
    while let Data::MemberSelect { expr, name } = file.data(at) {
        names.extend([Piece::Text(name), Piece::Text(".")]);
        at = *expr;
    }
    if let Data::Identifier { name } = file.data(at) {
        parts.push(Piece::Text(name));
    }
    parts.extend(names.into_iter().rev());
}

fn chain<'f>(file: &'f File<'_>, id: Id, parts: &mut Vec<Piece<'f>>) {
    let mut names = Vec::new();
    let mut root = id;
    while let Data::MemberSelect { expr, name } = file.data(root)
        && !matches!(*name, "class" | "this" | "super")
    {
        names.push((root, *name));
        root = *expr;
    }
    names.reverse();
    let types = file.types();
    let is_name =
        matches!(file.data(root), Data::Identifier { name } if !matches!(*name, "this" | "super"));
    let is_free = |id: Id| matches!(types.name_kind(id), NameKind::Type | NameKind::Unresolved);
    let count = if is_name {
        names.partition_point(|(id, _)| is_free(*id))
    } else {
        0
    };
    let (free, fields) = names.split_at(count);
    match free.last() {
        Some((id, name)) if types.name_kind(*id) == NameKind::Type => parts.push(Piece::Text(name)),
        Some((id, _)) => dotted(file, *id, parts),
        None => parts.push(Piece::Operand(root)),
    }
    for (_, name) in fields {
        parts.extend([Piece::Text("."), Piece::Text(name)]);
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one flat table of cases reads best in one place"
)]
fn expand<'f>(file: &'f File<'_>, id: Id, pieces: &mut Vec<Piece<'f>>) {
    let mut parts = Vec::new();
    match file.data(id) {
        Data::Identifier { name } => parts.push(Piece::Text(name)),
        Data::Literal { .. } => {
            let (start, end) = tree::span(file, id);
            let text = file.text(start, end);
            if let Some(positive) = text.strip_prefix('-') {
                parts.extend([Piece::Text("-"), Piece::Literal(positive.trim_start())]);
            } else {
                parts.push(Piece::Literal(text));
            }
        }
        Data::MemberSelect { expr, name } => {
            if matches!(*name, "class" | "this" | "super") {
                let is_void = matches!(file.data(*expr), Data::PrimitiveType { name: "void" });
                parts.push(if is_void {
                    Piece::Void(*expr)
                } else {
                    Piece::Type(*expr)
                });
                parts.extend([Piece::Text("."), Piece::Text(name)]);
            } else {
                chain(file, id, &mut parts);
            }
        }
        Data::TypeCast { ty, expr } => parts.extend([
            Piece::Text("("),
            Piece::Type(*ty),
            Piece::Text(") "),
            Piece::Expression(*expr),
        ]),
        Data::ArrayAccess { expr, index } => parts.extend([
            Piece::Expression(*expr),
            Piece::Text("["),
            Piece::Expression(*index),
            Piece::Text("]"),
        ]),
        Data::Binary { op, left, right } => parts.extend([
            Piece::Operand(*left),
            Piece::Text(" "),
            Piece::Text(op.text()),
            Piece::Text(" "),
            Piece::Operand(*right),
        ]),
        Data::InstanceOf { expr, target } => {
            parts.extend([Piece::Operand(*expr), Piece::Text(" instanceof ")]);
            parts.push(match file.data(*target) {
                Data::BindingPattern { .. } | Data::DeconstructionPattern { .. } => {
                    Piece::Text("<<NOT_IMPLEMENTED: !debug only! [PatternExpression")
                }
                _ => Piece::Type(*target),
            });
        }
        Data::Unary { op, expr } => {
            let (operator, operand) = (Piece::Text(op.text()), Piece::Operand(*expr));
            if op.is_postfix() {
                parts.extend([operand, operator]);
            } else {
                parts.extend([operator, operand]);
            }
        }
        Data::Conditional {
            condition,
            then,
            otherwise,
        } => parts.extend([
            Piece::Operand(*condition),
            Piece::Text(" ? "),
            Piece::Operand(*then),
            Piece::Text(" : "),
            Piece::Operand(*otherwise),
        ]),
        Data::Lambda { params, body } => {
            let is_single = params.len() == 1;
            if !is_single {
                parts.push(Piece::Text("("));
            }
            for (index, param) in params.iter().enumerate() {
                if index > 0 {
                    parts.push(Piece::Text(", "));
                }
                let name = tree::variable(file, *param).map_or("", |param| param.name);
                parts.push(Piece::Text(name));
            }
            if !is_single {
                parts.push(Piece::Text(")"));
            }
            parts.push(Piece::Text(" -> "));
            parts.push(if file.data(*body).is_expression() {
                Piece::Expression(*body)
            } else {
                Piece::Text(BLOCK)
            });
        }
        Data::MethodInvocation {
            type_args,
            select,
            args,
        } => {
            let name = match file.data(*select) {
                Data::MemberSelect { expr, name } => {
                    parts.extend([Piece::Operand(*expr), Piece::Text(".")]);
                    *name
                }
                Data::Identifier { name } => *name,
                _ => "",
            };
            types(type_args, &mut parts);
            parts.extend([Piece::Text(name), arguments(args)]);
        }
        Data::NewClass {
            enclosing,
            type_args,
            ty,
            args,
            ..
        } => {
            if let Some(enclosing) = enclosing {
                parts.extend([Piece::Operand(*enclosing), Piece::Text(".")]);
            }
            parts.push(Piece::Text("new "));
            types(type_args, &mut parts);
            parts.extend([Piece::Type(*ty), arguments(args)]);
        }
        Data::MemberReference {
            expr,
            type_args,
            name,
            ..
        } => {
            if file.data(*expr).is_expression() {
                parts.push(Piece::Operand(*expr));
            } else {
                parts.push(Piece::Type(*expr));
            }
            parts.push(Piece::Text("::"));
            types(type_args, &mut parts);
            parts.push(Piece::Text(name));
        }
        Data::Assignment { target, value } | Data::CompoundAssignment { target, value, .. } => {
            parts.extend([
                Piece::Expression(*target),
                Piece::Text(" = "),
                Piece::Expression(*value),
            ]);
        }
        Data::SwitchExpression { selector, .. } => parts.extend([
            Piece::Text("switch ("),
            Piece::Expression(*selector),
            Piece::Text(") "),
            Piece::Text(BLOCK),
        ]),
        Data::NewArray {
            ty: Some(ty),
            dimensions,
            initializers,
            ..
        } => {
            let mut element = *ty;
            let mut open = usize::from(dimensions.is_empty());
            while let Data::ArrayType { element: inner } = file.data(element) {
                element = *inner;
                open += 1;
            }
            parts.extend([Piece::Text("new "), Piece::Type(element)]);
            for dimension in dimensions {
                parts.extend([
                    Piece::Text("["),
                    Piece::Expression(*dimension),
                    Piece::Text("]"),
                ]);
            }
            parts.extend((0..open).map(|_| Piece::Text("[]")));
            if let Some(initializers) = initializers {
                parts.push(Piece::Text(if initializers.is_empty() {
                    "{}"
                } else {
                    BLOCK
                }));
            }
        }
        _ => {}
    }
    pieces.extend(parts.into_iter().rev());
}
