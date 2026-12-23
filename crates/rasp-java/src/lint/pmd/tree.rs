use super::File;
use super::report::Span;
use crate::ast::{Class, ClassKind, Data, Flags, Id, LiteralKind, Method, UnaryOp};
use crate::ast::{Variable, WildcardKind};
use crate::token::{Keyword, Token, TokenKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Field,
    EnumConstant,
    RecordComponent,
    Parameter,
    LambdaParameter,
    CatchParameter,
    Resource,
    ForInit,
    ForEach,
    Pattern,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Visibility {
    Anonymous,
    Local,
    Private,
    Package,
    Protected,
    Public,
}

pub(super) fn span(file: &File<'_>, id: Id) -> Span {
    let node = &file.ast[id];
    (annotated_start(file, id).unwrap_or(node.start), node.end)
}

fn annotated_start(file: &File<'_>, id: Id) -> Option<u32> {
    let start = file.ast[id].start;
    let is_name = matches!(
        file.data(id),
        Data::Identifier { .. } | Data::MemberSelect { .. } | Data::ParameterizedType { .. }
    );
    if !is_name {
        return None;
    }
    let owner = file
        .ancestors(id)
        .find(|above| file.ast[*above].start != start)?;
    let Data::Method(method) = file.data(owner) else {
        return None;
    };
    let last = file.ast[*method.type_params.last()?].end;
    let Data::Modifiers { annotations, .. } = file.data(method.modifiers) else {
        return None;
    };
    let starts = annotations
        .iter()
        .map(|annotation| file.ast[*annotation].start);
    let is_return_type = method.return_type.map(|ty| file.ast[ty].start) == Some(start);
    starts.filter(|at| is_return_type && *at > last).min()
}

pub(super) fn strip(file: &File<'_>, mut id: Id) -> Id {
    while let Data::Parenthesized { expr } = file.data(id) {
        id = *expr;
    }
    id
}

pub(super) fn stripped<'f, 's>(file: &'f File<'s>, id: Id) -> &'f Data<'s> {
    file.data(strip(file, id))
}

pub(super) fn parent(file: &File<'_>, id: Id) -> Option<Id> {
    file.ancestors(id)
        .find(|above| !matches!(file.data(*above), Data::Parenthesized { .. }))
}

pub(super) fn parent_data<'f, 's>(file: &'f File<'s>, id: Id) -> Option<&'f Data<'s>> {
    parent(file, id).map(|above| file.data(above))
}

pub(super) fn outermost(file: &File<'_>, mut id: Id) -> Id {
    while let Some(above) = file.parent(id) {
        if !matches!(file.data(above), Data::Parenthesized { .. }) {
            break;
        }
        let owner = file.parent(above).map(|owner| file.data(owner));
        let is_header = matches!(
            owner,
            Some(
                Data::If { .. }
                    | Data::While { .. }
                    | Data::DoWhile { .. }
                    | Data::Switch { .. }
                    | Data::SwitchExpression { .. }
                    | Data::Synchronized { .. }
            )
        );
        if is_header {
            break;
        }
        id = above;
    }
    id
}

pub(super) fn location(file: &File<'_>, id: Id) -> Span {
    let (start, end) = span(file, outermost(file, id));
    let is_header = matches!(
        file.data(id),
        Data::Switch { .. } | Data::SwitchExpression { .. } | Data::Synchronized { .. }
    );
    match file.next(start) {
        Some(token) if is_header => (start, token.end),
        _ => (start, end),
    }
}

pub(super) fn is_whole(file: &File<'_>, statement: Id) -> bool {
    match file.parent(statement).map(|owner| file.data(owner)) {
        Some(Data::For { init, update, .. }) => {
            !init.contains(&statement) && !update.contains(&statement)
        }
        Some(Data::Case { body, .. }) => *body != Some(statement),
        _ => true,
    }
}

pub(super) fn class<'f, 's>(file: &'f File<'s>, id: Id) -> Option<&'f Class<'s>> {
    match file.data(id) {
        Data::Class(class) => Some(class),
        _ => None,
    }
}

pub(super) fn method<'f, 's>(file: &'f File<'s>, id: Id) -> Option<&'f Method<'s>> {
    match file.data(id) {
        Data::Method(method) => Some(method),
        _ => None,
    }
}

pub(super) fn variable<'f, 's>(file: &'f File<'s>, id: Id) -> Option<&'f Variable<'s>> {
    match file.data(id) {
        Data::Variable(variable) => Some(variable),
        _ => None,
    }
}

pub(super) fn classes<'f, 's>(file: &'f File<'s>) -> impl Iterator<Item = (Id, &'f Class<'s>)> {
    file.nodes().filter_map(|(id, node)| match &node.data {
        Data::Class(class) => Some((id, class.as_ref())),
        _ => None,
    })
}

pub(super) fn methods<'f, 's>(file: &'f File<'s>) -> impl Iterator<Item = (Id, &'f Method<'s>)> {
    file.nodes().filter_map(|(id, node)| match &node.data {
        Data::Method(method) => Some((id, method.as_ref())),
        _ => None,
    })
}

pub(super) fn variables<'f, 's>(
    file: &'f File<'s>,
) -> impl Iterator<Item = (Id, &'f Variable<'s>)> {
    file.nodes().filter_map(|(id, node)| match &node.data {
        Data::Variable(variable) => Some((id, variable.as_ref())),
        _ => None,
    })
}

pub(super) fn role(file: &File<'_>, id: Id) -> Role {
    if variable(file, id).is_some_and(|variable| variable.enum_constant) {
        return Role::EnumConstant;
    }
    match file.parent(id).map(|above| file.data(above)) {
        Some(Data::Class(class)) if class.record_components.contains(&id) => Role::RecordComponent,
        Some(Data::Class(_) | Data::CompilationUnit { .. }) => Role::Field,
        Some(Data::Method(_)) => Role::Parameter,
        Some(Data::Lambda { .. }) => Role::LambdaParameter,
        Some(Data::Catch { .. }) => Role::CatchParameter,
        Some(Data::Try { .. }) => Role::Resource,
        Some(Data::For { .. }) => Role::ForInit,
        Some(Data::ForEach { .. }) => Role::ForEach,
        Some(Data::BindingPattern { .. }) => Role::Pattern,
        _ => Role::Local,
    }
}

pub(super) fn modifiers(file: &File<'_>, id: Id) -> Option<Id> {
    match file.data(id) {
        Data::Class(class) => Some(class.modifiers),
        Data::Method(method) => Some(method.modifiers),
        Data::Variable(variable) => Some(variable.modifiers),
        _ => None,
    }
}

pub(super) fn flags(file: &File<'_>, modifiers: Id) -> Flags {
    match file.data(modifiers) {
        Data::Modifiers { flags, .. } => *flags,
        _ => Flags::default(),
    }
}

pub(super) fn explicit(file: &File<'_>, id: Id, flag: Flags) -> bool {
    modifiers(file, id).is_some_and(|modifiers| flags(file, modifiers).contains(flag))
}

pub(super) fn annotations<'f>(file: &'f File<'_>, modifiers: Id) -> &'f [Id] {
    match file.data(modifiers) {
        Data::Modifiers { annotations, .. } => annotations,
        _ => &[],
    }
}

pub(super) fn enclosing_class(file: &File<'_>, id: Id) -> Option<Id> {
    file.ancestors(id)
        .find(|above| matches!(file.data(*above), Data::Class(_)))
}

pub(super) const fn is_interface(class: &Class<'_>) -> bool {
    matches!(class.kind, ClassKind::Interface | ClassKind::Annotation)
}

pub(super) const fn is_anonymous(class: &Class<'_>) -> bool {
    class.name.is_empty() && !matches!(class.kind, ClassKind::Implicit)
}

pub(super) fn is_nested(file: &File<'_>, id: Id) -> bool {
    file.parent(id)
        .is_some_and(|above| matches!(file.data(above), Data::Class(_)))
}

pub(super) fn is_top_level(file: &File<'_>, id: Id) -> bool {
    file.parent(id)
        .is_some_and(|above| matches!(file.data(above), Data::CompilationUnit { .. }))
}

pub(super) fn is_regular_class(class: &Class<'_>) -> bool {
    class.kind == ClassKind::Class && !class.name.is_empty()
}

fn has_constant_body(file: &File<'_>, class: &Class<'_>) -> bool {
    class.members.iter().any(|member| {
        let constant = variable(file, *member).filter(|variable| variable.enum_constant);
        constant
            .and_then(|constant| constant.init)
            .is_some_and(|init| matches!(file.data(init), Data::NewClass { body: Some(_), .. }))
    })
}

pub(super) fn effective(file: &File<'_>, id: Id) -> Flags {
    let Some(modifiers) = modifiers(file, id) else {
        return Flags::default();
    };
    let declared = flags(file, modifiers);
    let owner = || enclosing_class(file, id).and_then(|owner| class(file, owner));
    let in_interface = || owner().is_some_and(is_interface);
    let mut flags = declared;
    match file.data(id) {
        Data::Class(class) => {
            if in_interface() {
                flags = flags.with(Flags::PUBLIC).with(Flags::STATIC);
            }
            let nested = !is_top_level(file, id);
            if is_interface(class) {
                flags = flags.with(Flags::ABSTRACT);
            }
            let is_static = matches!(class.kind, ClassKind::Enum | ClassKind::Record)
                && !class.name.is_empty()
                || is_interface(class);
            if nested && is_static {
                flags = flags.with(Flags::STATIC);
            }
            let is_final = match class.kind {
                ClassKind::Enum => !class.name.is_empty() && !has_constant_body(file, class),
                ClassKind::Record => true,
                _ => false,
            };
            if is_final {
                flags = flags.with(Flags::FINAL);
            }
        }
        Data::Method(method) if method.constructor => {
            if owner().is_some_and(|owner| owner.kind == ClassKind::Enum) {
                flags = flags.with(Flags::PRIVATE);
            }
        }
        Data::Method(_) => {
            if in_interface() {
                if !declared.contains(Flags::PRIVATE) {
                    flags = flags.with(Flags::PUBLIC);
                }
                if !declared.contains(Flags::DEFAULT) && !declared.contains(Flags::STATIC) {
                    flags = flags.with(Flags::ABSTRACT);
                }
            }
        }
        Data::Variable(_) => match role(file, id) {
            Role::Field if in_interface() => {
                flags = flags
                    .with(Flags::PUBLIC)
                    .with(Flags::STATIC)
                    .with(Flags::FINAL);
            }
            Role::EnumConstant => {
                flags = flags
                    .with(Flags::PUBLIC)
                    .with(Flags::STATIC)
                    .with(Flags::FINAL);
            }
            Role::RecordComponent => flags = flags.with(Flags::PRIVATE).with(Flags::FINAL),
            Role::Resource => flags = flags.with(Flags::FINAL),
            _ => {}
        },
        _ => {}
    }
    flags
}

pub(super) fn visibility(file: &File<'_>, id: Id) -> Visibility {
    match file.data(id) {
        Data::Class(class) if is_anonymous(class) => return Visibility::Anonymous,
        Data::Class(_) if !is_nested(file, id) && !is_top_level(file, id) => {
            return Visibility::Local;
        }
        Data::Variable(_) if !matches!(role(file, id), Role::Field | Role::EnumConstant) => {
            return Visibility::Local;
        }
        _ => {}
    }
    let flags = effective(file, id);
    if flags.contains(Flags::PUBLIC) {
        Visibility::Public
    } else if flags.contains(Flags::PROTECTED) {
        Visibility::Protected
    } else if flags.contains(Flags::PRIVATE) {
        Visibility::Private
    } else {
        Visibility::Package
    }
}

pub(super) fn runs<'f>(file: &'f File<'_>, list: &'f [Id]) -> impl Iterator<Item = &'f [Id]> {
    list.chunk_by(
        |left, right| match (variable(file, *left), variable(file, *right)) {
            (Some(left), Some(right)) => left.modifiers == right.modifiers,
            _ => false,
        },
    )
}

pub(super) fn block<'f>(file: &'f File<'_>, id: Id) -> Option<&'f [Id]> {
    match file.data(id) {
        Data::Block { statements, .. } => Some(statements),
        _ => None,
    }
}

pub(super) fn name_span(file: &File<'_>, id: Id) -> Span {
    let name = match file.data(id) {
        Data::Class(class) => class_name(file, id, class),
        Data::Method(method) => method_name(file, id, method),
        Data::Variable(variable) => variable_name(file, id, variable),
        _ => None,
    };
    name.map_or_else(|| span(file, id), |token| (token.start, token.end))
}

pub(super) fn written_type(file: &File<'_>, mut ty: Id, name: u32) -> Id {
    while let Data::ArrayType { element } = file.data(ty)
        && file.ast[ty].end > name
    {
        ty = *element;
    }
    ty
}

pub(super) fn declared_span(file: &File<'_>, id: Id) -> Span {
    let (start, end) = name_span(file, id);
    let ty = variable(file, id).and_then(|variable| variable.ty);
    (start, ty.map_or(end, |ty| file.ast[ty].end).max(end))
}

fn class_name(file: &File<'_>, id: Id, class: &Class<'_>) -> Option<Token> {
    let node = &file.ast[id];
    if class.kind == ClassKind::Implicit {
        return None;
    }
    if is_anonymous(class) {
        return anonymous_name(file, id);
    }
    let from = file.ast[class.modifiers].end.max(node.start);
    let mut tokens = file.tokens(from, node.end).iter();
    let first = tokens.next()?;
    let skipped = usize::from(first.kind == TokenKind::At);
    tokens.nth(skipped).copied()
}

fn anonymous_name(file: &File<'_>, id: Id) -> Option<Token> {
    let call = file.parent(id)?;
    let owner = file.parent(call)?;
    let constant = variable(file, owner).filter(|variable| variable.enum_constant);
    let (start, end) = if constant.is_some() {
        name_span(file, owner)
    } else if let Data::NewClass { ty, .. } = file.data(call) {
        span(file, *ty)
    } else {
        return None;
    };
    Some(Token {
        kind: TokenKind::Identifier,
        start,
        end,
    })
}

fn method_name(file: &File<'_>, id: Id, method: &Method<'_>) -> Option<Token> {
    let node = &file.ast[id];
    let mut from = file.ast[method.modifiers].end.max(node.start);
    if let Some(ty) = method.return_type {
        from = from.max(file.ast[ty].start);
    } else if let Some(last) = method.type_params.last() {
        from = from.max(file.ast[*last].end);
    }
    let tokens = file.tokens(from, node.end);
    let mut before = TokenKind::Eof;
    for (index, token) in tokens.iter().enumerate() {
        let opens = matches!(
            tokens.get(index + 1).map(|next| next.kind),
            Some(TokenKind::LeftParen | TokenKind::LeftBrace)
        );
        let named = matches!(token.kind, TokenKind::Identifier | TokenKind::Underscore);
        if named && opens && !matches!(before, TokenKind::At | TokenKind::Dot) {
            return Some(*token);
        }
        before = token.kind;
    }
    None
}

fn variable_name(file: &File<'_>, id: Id, variable: &Variable<'_>) -> Option<Token> {
    let node = &file.ast[id];
    if variable.enum_constant {
        let from = file.ast[variable.modifiers].end.max(node.start);
        return file.tokens(from, node.end).first().copied();
    }
    let end = variable.init.map_or(node.end, |init| file.ast[init].start);
    let kind = |index: usize| file.lexed.tokens.get(index).map(|token| token.kind);
    let mut index = file.token_index(end);
    let mut depth = 0;
    while let Some(at) = index.checked_sub(1) {
        index = at;
        match kind(at)? {
            TokenKind::RightParen => depth += 1,
            TokenKind::LeftParen => depth -= 1,
            TokenKind::Identifier | TokenKind::Underscore | TokenKind::Keyword(Keyword::This)
                if depth == 0 =>
            {
                let mut first = at;
                while first >= 2 && kind(first - 1) == Some(TokenKind::Dot) {
                    first -= 2;
                }
                if first == 0 || kind(first - 1) != Some(TokenKind::At) {
                    return file.lexed.tokens.get(at).copied();
                }
                index = first - 1;
            }
            _ => {}
        }
    }
    None
}

pub(super) fn is_super(file: &File<'_>, id: Id) -> bool {
    matches!(
        file.data(id),
        Data::Identifier { name: "super" } | Data::MemberSelect { name: "super", .. }
    )
}

pub(super) fn is_statement(file: &File<'_>, id: Id) -> bool {
    matches!(file.data(id), Data::ExpressionStatement { .. })
        && !file.parent(id).is_some_and(|above| match file.data(above) {
            Data::For { init, update, .. } => init.contains(&id) || update.contains(&id),
            Data::Case { body, .. } => *body == Some(id),
            _ => false,
        })
}

pub(super) fn descendants(file: &File<'_>, root: Id, cross: bool) -> Vec<Id> {
    let mut all = Vec::new();
    file.ast.walk(root, &mut |id, above| {
        if above.is_some() {
            all.push(id);
        }
        cross || above.is_none() || !is_boundary(file, id)
    });
    all
}

pub(super) fn is_boundary(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Class(_) => !is_top_level(file, id),
        Data::Lambda { .. } => true,
        _ => false,
    }
}

pub(super) fn nearest(file: &File<'_>, is: impl Fn(Id, &Data<'_>) -> bool) -> Vec<Option<Id>> {
    let mut nearest = vec![None; file.ast.len()];
    for (id, node) in file.nodes() {
        let above = file.parent(id).and_then(|above| lookup(&nearest, above));
        if let Some(slot) = nearest.get_mut(id.0 as usize) {
            *slot = if is(id, &node.data) { Some(id) } else { above };
        }
    }
    nearest
}

pub(super) fn lookup(nearest: &[Option<Id>], id: Id) -> Option<Id> {
    nearest.get(id.0 as usize).copied().flatten()
}

pub(super) fn is_literal(file: &File<'_>, id: Id, wanted: LiteralKind) -> bool {
    matches!(stripped(file, id), Data::Literal { kind } if *kind == wanted)
}

pub(super) fn negated(file: &File<'_>, id: Id) -> Option<Id> {
    match stripped(file, id) {
        Data::Unary {
            op: UnaryOp::Not,
            expr,
        } => Some(strip(file, *expr)),
        _ => None,
    }
}

pub(super) const fn writes(op: UnaryOp) -> bool {
    matches!(
        op,
        UnaryOp::PreIncrement
            | UnaryOp::PreDecrement
            | UnaryOp::PostIncrement
            | UnaryOp::PostDecrement
    )
}

pub(super) fn called<'f, 's>(
    file: &'f File<'s>,
    id: Id,
) -> Option<(Option<Id>, &'s str, &'f [Id])> {
    let Data::MethodInvocation { select, args, .. } = file.data(id) else {
        return None;
    };
    match file.data(*select) {
        Data::Identifier { name } if !matches!(*name, "this" | "super") => Some((None, name, args)),
        Data::MemberSelect { expr, name } if *name != "super" && *name != "this" => {
            Some((Some(*expr), name, args))
        }
        _ => None,
    }
}

pub(super) fn simple_name<'s>(file: &File<'s>, ty: Id) -> Option<&'s str> {
    match file.data(ty) {
        Data::Identifier { name } | Data::MemberSelect { name, .. } => Some(name),
        Data::ParameterizedType { ty, .. } | Data::AnnotatedType { ty, .. } => {
            simple_name(file, *ty)
        }
        _ => None,
    }
}

pub(super) fn print_type(file: &File<'_>, ty: Id, out: &mut String) {
    let list = |ids: &[Id], between: &str, out: &mut String| {
        for (index, id) in ids.iter().enumerate() {
            if index > 0 {
                out.push_str(between);
            }
            print_type(file, *id, out);
        }
    };
    match file.data(ty) {
        Data::PrimitiveType { name }
        | Data::Identifier { name }
        | Data::MemberSelect { name, .. } => out.push_str(name),
        Data::ParameterizedType { ty, args } => {
            print_type(file, *ty, out);
            out.push('<');
            list(args, ", ", out);
            out.push('>');
        }
        Data::AnnotatedType { ty, .. } => print_type(file, *ty, out),
        Data::ArrayType { element } => {
            print_type(file, *element, out);
            out.push_str("[]");
        }
        Data::Wildcard { kind, bound } => {
            out.push('?');
            if let Some(bound) = bound {
                out.push_str(if *kind == WildcardKind::Super {
                    " super "
                } else {
                    " extends "
                });
                print_type(file, *bound, out);
            }
        }
        Data::UnionType { alternatives } => list(alternatives, " | ", out),
        Data::IntersectionType { bounds } => list(bounds, " & ", out),
        _ => {}
    }
}

pub(super) fn signature(file: &File<'_>, method: &Method<'_>) -> String {
    let mut out = format!("{}(", method.name);
    for (index, param) in method.params.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        if let Some(ty) = variable(file, *param).and_then(|param| param.ty) {
            print_type(file, ty, &mut out);
        }
    }
    out.push(')');
    out
}

pub(super) fn semicolons(file: &File<'_>, (start, end): Span, items: &[Id]) -> Vec<Span> {
    let mut found = Vec::new();
    let mut items = items.iter().map(|item| span(file, *item)).peekable();
    let mut index = file.token_index(start);
    while let Some(token) = file.lexed.tokens.get(index) {
        if token.start >= end {
            break;
        }
        if let Some((_, item_end)) = items.next_if(|(item_start, _)| token.start >= *item_start) {
            index = file.token_index(item_end).max(index);
            continue;
        }
        if token.kind == TokenKind::Semicolon {
            found.push((token.start, token.end));
        }
        index += 1;
    }
    found
}

pub(super) fn empty_declarations(file: &File<'_>, id: Id, class: &Class<'_>) -> Vec<Span> {
    let (start, end) = span(file, id);
    if class.kind == ClassKind::Implicit {
        return semicolons(file, (start, end), &class.members);
    }
    let Some(open) = file.body_start(id) else {
        return Vec::new();
    };
    let mut found = semicolons(file, (open + 1, end.saturating_sub(1)), &class.members);
    if class.kind == ClassKind::Enum && !class.name.is_empty() {
        let last =
            class.members.iter().rev().find(|member| {
                variable(file, **member).is_some_and(|variable| variable.enum_constant)
            });
        let is_ended = last.is_some_and(|last| {
            let before = file.previous(file.ast[*last].end);
            before.is_some_and(|token| token.kind == TokenKind::Semicolon)
        });
        if !is_ended && !found.is_empty() {
            _ = found.remove(0);
        }
    }
    found
}

pub(super) fn is_first_declarator(file: &File<'_>, id: Id) -> bool {
    let (start, _) = name_span(file, id);
    file.previous(start)
        .is_none_or(|token| token.kind != TokenKind::Comma)
}

pub(super) fn first_declarators<'f, 's>(
    file: &'f File<'s>,
    wanted: Role,
) -> impl Iterator<Item = (Id, &'f Variable<'s>)> {
    variables(file)
        .filter(move |(id, _)| role(file, *id) == wanted && is_first_declarator(file, *id))
}

#[expect(
    clippy::match_same_arms,
    reason = "arms are listed by meaning and keep their order"
)]
pub(super) fn accessed<'s>(file: &File<'s>, id: Id) -> Option<&'s str> {
    let Data::Identifier { name } = file.data(id) else {
        return None;
    };
    if matches!(*name, "this" | "super") {
        return None;
    }
    let above = file.parent(id)?;
    let is_name = match file.data(above) {
        Data::MethodInvocation { select, .. } => *select == id,
        Data::NewClass { ty, .. } | Data::TypeCast { ty, .. } => *ty == id,
        Data::NewArray { ty, .. } => *ty == Some(id),
        Data::Variable(variable) => variable.init != Some(id),
        Data::Method(method) => method.default_value != Some(id),
        Data::InstanceOf { target, .. } => *target == id,
        Data::Assignment { target, .. } => {
            *target == id
                && file
                    .parent(above)
                    .is_some_and(|owner| matches!(file.data(owner), Data::Annotation { .. }))
        }
        Data::Annotation { ty, .. } => *ty == id,
        Data::MemberReference { type_args, .. } => type_args.contains(&id),
        Data::Class(_)
        | Data::TypeParameter { .. }
        | Data::ArrayType { .. }
        | Data::ParameterizedType { .. }
        | Data::AnnotatedType { .. }
        | Data::UnionType { .. }
        | Data::IntersectionType { .. }
        | Data::Wildcard { .. }
        | Data::DeconstructionPattern { .. }
        | Data::Import { .. }
        | Data::Package { .. }
        | Data::Module { .. }
        | Data::Requires { .. }
        | Data::Exports { .. }
        | Data::Opens { .. }
        | Data::Uses { .. }
        | Data::Provides { .. } => true,
        Data::MemberSelect { name, .. } => matches!(*name, "class" | "this" | "super"),
        _ => false,
    };
    (!is_name).then_some(*name)
}

pub(super) fn is_written(file: &File<'_>, id: Id) -> bool {
    match parent_data(file, id) {
        Some(Data::Assignment { target, .. } | Data::CompoundAssignment { target, .. }) => {
            strip(file, *target) == id
        }
        Some(Data::Unary { op, .. }) => writes(*op),
        _ => false,
    }
}
