use crate::hcl::ast::{Expr, ExprKind, For, Part, Step};
use crate::text::Span;

type Visit<'v, 'e, 'a> = &'v mut dyn FnMut(&'e Expr<'a>);

pub(super) fn walk<'e, 'a>(expr: &'e Expr<'a>, visit: Visit<'_, 'e, 'a>) {
    visit(expr);
    children(expr, &mut |inner| walk(inner, visit));
}

fn children<'e, 'a>(expr: &'e Expr<'a>, visit: Visit<'_, 'e, 'a>) {
    match &expr.kind {
        ExprKind::Number(_) | ExprKind::Bool(_) | ExprKind::Null | ExprKind::Variable(_) => {}
        ExprKind::Template(template) => part_children(&template.parts, visit),
        ExprKind::Access(base, step) => {
            visit(base);
            if let Step::Index(index) = step {
                visit(index);
            }
        }
        ExprKind::Call(call) => call.arguments.iter().for_each(visit),
        ExprKind::Tuple(items) => items.iter().for_each(visit),
        ExprKind::Object(items) => {
            for (key, value) in items {
                visit(key);
                visit(value);
            }
        }
        ExprKind::For(for_expr) => {
            visit(&for_expr.collection);
            results(for_expr, visit);
        }
        ExprKind::Conditional(parts) => parts.iter().for_each(visit),
        ExprKind::Binary(_, parts) => parts.iter().for_each(visit),
        ExprKind::Unary(_, inner) | ExprKind::Paren(inner) => visit(inner),
    }
}

fn results<'e, 'a>(for_expr: &'e For<'a>, visit: Visit<'_, 'e, 'a>) {
    let optional = [&for_expr.key, &for_expr.condition].into_iter().flatten();
    optional.for_each(&mut *visit);
    visit(&for_expr.value);
}

fn part_children<'e, 'a>(parts: &'e [Part<'a>], visit: Visit<'_, 'e, 'a>) {
    for part in parts {
        match part {
            Part::Literal(_) => {}
            Part::Interpolation(value) => visit(value),
            Part::If {
                condition,
                then,
                otherwise,
            } => {
                visit(condition);
                part_children(then, visit);
                part_children(otherwise, visit);
            }
            Part::For {
                collection, body, ..
            } => {
                visit(collection);
                part_children(body, visit);
            }
        }
    }
}

pub(super) fn free<'a>(expr: &Expr<'a>, bound: &mut Vec<&'a str>, found: &mut Vec<Traversal<'a>>) {
    if let Some(next) = traversal(expr) {
        if !bound.contains(&next.root) {
            found.push(next);
        }
        return;
    }
    match &expr.kind {
        ExprKind::For(for_expr) => {
            free(&for_expr.collection, bound, found);
            let outer = bound.len();
            bound.extend(for_expr.key_name.map(|name| name.text));
            bound.push(for_expr.value_name.text);
            results(for_expr, &mut |inner| free(inner, bound, found));
            bound.truncate(outer);
        }
        ExprKind::Template(template) => free_parts(&template.parts, bound, found),
        ExprKind::Object(items) => {
            for (key, value) in items {
                if !matches!(key.kind, ExprKind::Variable(_)) {
                    free(key, bound, found);
                }
                free(value, bound, found);
            }
        }
        _ => children(expr, &mut |inner| free(inner, bound, found)),
    }
}

pub(super) fn free_parts<'a>(
    parts: &[Part<'a>],
    bound: &mut Vec<&'a str>,
    found: &mut Vec<Traversal<'a>>,
) {
    for part in parts {
        match part {
            Part::Literal(_) => {}
            Part::Interpolation(value) => free(value, bound, found),
            Part::If {
                condition,
                then,
                otherwise,
            } => {
                free(condition, bound, found);
                free_parts(then, bound, found);
                free_parts(otherwise, bound, found);
            }
            Part::For {
                key,
                value,
                collection,
                body,
            } => {
                free(collection, bound, found);
                let outer = bound.len();
                bound.extend(key.map(|name| name.text));
                bound.push(value.text);
                free_parts(body, bound, found);
                bound.truncate(outer);
            }
        }
    }
}

pub(super) fn start(expr: &Expr<'_>) -> Span {
    if let ExprKind::Template(template) = &expr.kind {
        let first = match template.parts.first() {
            Some(Part::Literal(name)) => Some(name.span),
            Some(Part::Interpolation(value)) => Some(value.span),
            _ => None,
        };
        return first.unwrap_or(expr.span);
    }
    let from = match &expr.kind {
        ExprKind::Binary(_, parts) => parts.first().map_or(expr.span.start, inside),
        ExprKind::Conditional(parts) => parts.first().map_or(expr.span.start, inside),
        _ => expr.span.start,
    };
    Span::new(from, expr.span.end)
}

fn inside(expr: &Expr<'_>) -> usize {
    match &expr.kind {
        ExprKind::Paren(inner) => inside(inner),
        _ => expr.span.start,
    }
}

#[derive(Debug, Clone)]
pub(super) struct Traversal<'a> {
    pub(super) root: &'a str,
    pub(super) names: Vec<&'a str>,
    pub(super) ends: Vec<usize>,
    pub(super) span: Span,
}

impl<'a> Traversal<'a> {
    pub(super) fn name(&self, index: usize) -> Option<&'a str> {
        self.names.get(index).copied()
    }
}

fn is_constant(expr: &Expr<'_>) -> bool {
    match &expr.kind {
        ExprKind::Number(_) => true,
        ExprKind::Template(template) => {
            !template.heredoc && matches!(template.parts[..], [] | [Part::Literal(_)])
        }
        _ => false,
    }
}

pub(super) fn traversal<'a>(expr: &Expr<'a>) -> Option<Traversal<'a>> {
    match &expr.kind {
        ExprKind::Variable(root) => Some(Traversal {
            root,
            names: Vec::new(),
            ends: vec![expr.span.end],
            span: expr.span,
        }),
        ExprKind::Access(base, step) => {
            let mut found = traversal(base)?;
            match step {
                Step::Attribute(name) | Step::LegacyIndex(name) => found.names.push(name.text),
                Step::Index(index) if is_constant(index) => found.names.push(""),
                _ => return None,
            }
            found.ends.push(expr.span.end);
            found.span = expr.span;
            Some(found)
        }
        _ => None,
    }
}

pub(super) fn references<'a>(expr: &Expr<'a>) -> Vec<Traversal<'a>> {
    let mut found: Vec<Traversal<'a>> = Vec::new();
    walk(expr, &mut |inner| {
        if let Some(next) = traversal(inner)
            && !found
                .iter()
                .any(|known| known.span.start == next.span.start && known.span.end >= next.span.end)
        {
            found.push(next);
        }
    });
    found
}
