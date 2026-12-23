use crate::hcl::ast::{Expr, ExprKind, For, Link, Operator, Part, Step};
use crate::limit;
use crate::text::Span;

type Visit<'v, 'e, 'a> = &'v mut dyn FnMut(&'e Expr<'a>);

pub(super) fn walk<'e, 'a>(expr: &'e Expr<'a>, visit: Visit<'_, 'e, 'a>) {
    if limit::step() {
        return;
    }
    visit(expr);
    children(expr, &mut |inner| walk(inner, visit));
}

fn children<'e, 'a>(expr: &'e Expr<'a>, visit: Visit<'_, 'e, 'a>) {
    match &expr.kind {
        ExprKind::Number(_) | ExprKind::Bool(_) | ExprKind::Null | ExprKind::Variable(_) => {}
        ExprKind::Template(template) => part_children(&template.parts, visit),
        ExprKind::Access(access) => {
            visit(&access.base);
            indexes(&access.steps, visit);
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
        ExprKind::Binary(chain) => {
            visit(&chain.first);
            chain.rest.iter().for_each(|(_, right)| visit(right));
        }
        ExprKind::Unary(_, inner) | ExprKind::Paren(inner) => visit(inner),
    }
}

fn indexes<'e, 'a>(steps: &'e [Link<'a>], visit: Visit<'_, 'e, 'a>) {
    for link in steps {
        if let Step::Index(index) = &link.step {
            visit(index);
        }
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

#[derive(Debug)]
pub(super) struct Reference<'e, 'a> {
    pub(super) expr: &'e Expr<'a>,
    pub(super) root: &'a str,
    pub(super) base: Span,
    pub(super) steps: &'e [Link<'a>],
    pub(super) guarded: bool,
}

type Meet<'v, 'e, 'a> = &'v mut dyn FnMut(Reference<'e, 'a>);

pub(super) struct Visitor<'v, 'e, 'a> {
    pub(super) bound: Vec<&'a str>,
    pub(super) guarded: bool,
    pub(super) meet: Meet<'v, 'e, 'a>,
}

impl<'v, 'e, 'a> Visitor<'v, 'e, 'a> {
    pub(super) fn new(meet: Meet<'v, 'e, 'a>) -> Self {
        Self {
            bound: Vec::new(),
            guarded: false,
            meet,
        }
    }

    pub(super) fn visit(&mut self, expr: &'e Expr<'a>) {
        if limit::step() {
            return;
        }
        let (base, steps) = match &expr.kind {
            ExprKind::Variable(_) => (expr, &[][..]),
            ExprKind::Access(access) => (&access.base, &access.steps[..]),
            _ => return self.inner(expr),
        };
        let ExprKind::Variable(root) = &base.kind else {
            return self.inner(expr);
        };
        if !self.bound.contains(root) {
            (self.meet)(Reference {
                expr,
                root,
                base: base.span,
                steps,
                guarded: self.guarded,
            });
        }
        indexes(steps, &mut |inner| self.visit(inner));
    }

    fn guard(&mut self, inner: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.guarded, true);
        inner(self);
        self.guarded = outer;
    }

    fn bind(&mut self, names: (Option<&'a str>, &'a str), inner: impl FnOnce(&mut Self)) {
        let outer = self.bound.len();
        self.bound.extend(names.0);
        self.bound.push(names.1);
        self.guard(inner);
        self.bound.truncate(outer);
    }

    fn inner(&mut self, expr: &'e Expr<'a>) {
        match &expr.kind {
            ExprKind::For(for_expr) => {
                self.visit(&for_expr.collection);
                let names = (
                    for_expr.key_name.map(|name| name.text),
                    for_expr.value_name.text,
                );
                self.bind(names, |visitor| {
                    results(for_expr, &mut |inner| visitor.visit(inner));
                });
            }
            ExprKind::Template(template) => self.parts(&template.parts),
            ExprKind::Object(items) => {
                for (key, value) in items {
                    if !matches!(key.kind, ExprKind::Variable(_)) {
                        self.visit(key);
                    }
                    self.visit(value);
                }
            }
            ExprKind::Conditional(parts) => {
                let [condition, then, otherwise] = &**parts;
                self.visit(condition);
                self.guard(|visitor| {
                    visitor.visit(then);
                    visitor.visit(otherwise);
                });
            }
            ExprKind::Binary(chain) => {
                self.visit(&chain.first);
                let outer = self.guarded;
                for (operator, right) in &chain.rest {
                    self.guarded |= matches!(operator, Operator::And | Operator::Or);
                    self.visit(right);
                }
                self.guarded = outer;
            }
            ExprKind::Call(call) if matches!(call.name.text, "try" | "can") => {
                self.guard(|visitor| call.arguments.iter().for_each(|item| visitor.visit(item)));
            }
            _ => children(expr, &mut |inner| self.visit(inner)),
        }
    }

    pub(super) fn parts(&mut self, parts: &'e [Part<'a>]) {
        for part in parts {
            match part {
                Part::Literal(_) => {}
                Part::Interpolation(value) => self.visit(value),
                Part::If {
                    condition,
                    then,
                    otherwise,
                } => {
                    self.visit(condition);
                    self.guard(|visitor| {
                        visitor.parts(then);
                        visitor.parts(otherwise);
                    });
                }
                Part::For {
                    key,
                    value,
                    collection,
                    body,
                } => {
                    self.visit(collection);
                    let names = (key.map(|name| name.text), value.text);
                    self.bind(names, |visitor| visitor.parts(body));
                }
            }
        }
    }
}

pub(super) fn free<'a>(expr: &Expr<'a>, found: &mut Vec<Traversal<'a>>) {
    Visitor::new(&mut |next| found.extend(traversal(next.expr).map(|(next, _)| next))).visit(expr);
}

pub(super) fn free_parts<'a>(parts: &[Part<'a>], found: &mut Vec<Traversal<'a>>) {
    Visitor::new(&mut |next| found.extend(traversal(next.expr).map(|(next, _)| next))).parts(parts);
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
        ExprKind::Binary(chain) if chain.rest.len() == 1 => inside(&chain.first),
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

fn traversal<'e, 'a>(expr: &'e Expr<'a>) -> Option<(Traversal<'a>, &'e [Link<'a>])> {
    let (base, steps) = match &expr.kind {
        ExprKind::Variable(_) => (expr, &[][..]),
        ExprKind::Access(access) => (&access.base, &access.steps[..]),
        _ => return None,
    };
    let ExprKind::Variable(root) = &base.kind else {
        return None;
    };
    let mut found = Traversal {
        root,
        names: Vec::new(),
        ends: vec![base.span.end],
        span: base.span,
    };
    let mut rest = steps;
    while let Some((link, next)) = rest.split_first() {
        match &link.step {
            Step::Attribute(name) | Step::LegacyIndex(name) => found.names.push(name.text),
            Step::Index(index) if is_constant(index) => found.names.push(""),
            _ => break,
        }
        found.ends.push(link.end);
        found.span.end = link.end;
        rest = next;
    }
    Some((found, rest))
}

pub(super) fn references<'a>(expr: &Expr<'a>) -> Vec<Traversal<'a>> {
    let mut found = Vec::new();
    collect(expr, &mut found);
    found
}

fn collect<'a>(expr: &Expr<'a>, found: &mut Vec<Traversal<'a>>) {
    if limit::step() {
        return;
    }
    if let Some((next, rest)) = traversal(expr) {
        found.push(next);
        indexes(rest, &mut |inner| collect(inner, found));
    } else {
        children(expr, &mut |inner| collect(inner, found));
    }
}
