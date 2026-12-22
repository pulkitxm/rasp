use super::wants_space;
use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::{Found, Source, is_space};
use crate::lint::checkstyle::tree::{Kind, Ref};

const PARENS: &[Kind] = &[
    Kind::Annotation,
    Kind::AnnotationFieldDef,
    Kind::CtorCall,
    Kind::CtorDef,
    Kind::Dot,
    Kind::EnumConstantDef,
    Kind::Expr,
    Kind::LiteralCatch,
    Kind::LiteralDo,
    Kind::LiteralFor,
    Kind::LiteralIf,
    Kind::LiteralNew,
    Kind::LiteralSwitch,
    Kind::LiteralSynchronized,
    Kind::LiteralWhile,
    Kind::MethodCall,
    Kind::MethodDef,
    Kind::Question,
    Kind::ResourceSpecification,
    Kind::SuperCtorCall,
    Kind::Lambda,
    Kind::RecordDef,
    Kind::RecordPatternDef,
];

pub fn paren_pad(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(PARENS, &[]);
    let wants = wants_space(options);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            let kind = source.kind(at);
            let parent = source.parent(at);
            let holder = match kind {
                Kind::MethodCall => Some(at),
                Kind::Lparen | Kind::Rparen => parent,
                _ => None,
            };
            let Some(holder) = holder else {
                continue;
            };
            if !kinds.has(owner(source, holder)) || is_exempt(source, at, holder) {
                continue;
            }
            if kind == Kind::Rparen {
                right(source, at, wants, found);
            } else {
                left(source, at, wants, found);
            }
        }
    })
}

fn owner(source: &Source<'_, '_>, holder: Ref) -> Kind {
    match source.kind(holder) {
        kind if PARENS.contains(&kind) => kind,
        _ => Kind::Expr,
    }
}

fn is_exempt(source: &Source<'_, '_>, paren: Ref, holder: Ref) -> bool {
    let beside = match source.kind(paren) {
        Kind::Rparen => source.previous(paren),
        _ => source.next(paren),
    };
    let Some(beside) = beside else {
        return false;
    };
    match (source.kind(holder), source.kind(beside)) {
        (Kind::LiteralFor, Kind::ForInit | Kind::ForIterator) => source.first(beside).is_none(),
        (Kind::ResourceSpecification, Kind::Semi) | (Kind::Typecast, Kind::Type) => true,
        _ => false,
    }
}

fn left(source: &Source<'_, '_>, paren: Ref, wants: bool, found: &mut Found<'_>) {
    let Some(after) = source.char_after(source.start(paren) + 1) else {
        return;
    };
    if wants && !is_space(after) && after != ')' {
        found.node(source, paren, "Put a space after `(`");
    } else if !wants && is_space(after) {
        found.node(source, paren, "Remove the space after `(`");
    }
}

fn right(source: &Source<'_, '_>, paren: Ref, wants: bool, found: &mut Found<'_>) {
    let Some(before) = source.char_before(source.start(paren)) else {
        return;
    };
    if wants && !is_space(before) && before != '(' {
        found.node(source, paren, "Put a space before `)`");
    } else if !wants && is_space(before) && !source.starts_line(source.start(paren)) {
        found.node(source, paren, "Remove the space before `)`");
    }
}

pub fn typecast_paren_pad(options: &mut Options<'_>) -> Check {
    let wants = wants_space(options);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if source.kind(at) == Kind::Typecast {
                left(source, at, wants, found);
                if let Some(close) = source.child(at, Kind::Rparen) {
                    right(source, close, wants, found);
                }
            }
        }
    })
}

pub fn empty_for_iterator_pad(options: &mut Options<'_>) -> Check {
    let wants = wants_space(options);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if source.kind(at) != Kind::ForIterator || source.first(at).is_some() {
                continue;
            }
            let Some(close) = source.next(at) else {
                continue;
            };
            let start = source.start(close);
            if !source.starts_line(start) && source.is_spaced_before(start) != wants {
                found.node(source, close, "Fix the space in this empty part of `for`");
            }
        }
    })
}

pub fn empty_for_initializer_pad(options: &mut Options<'_>) -> Check {
    let wants = wants_space(options);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if source.kind(at) != Kind::ForInit || source.first(at).is_some() {
                continue;
            }
            let Some(semi) = source.next(at) else {
                continue;
            };
            let start = source.start(semi);
            let Some(before) = source.char_before(start) else {
                continue;
            };
            if is_space(before) != wants && !source.starts_line(start) {
                found.node(
                    source,
                    semi,
                    "Fix the space before this empty part of `for`",
                );
            }
        }
    })
}

pub fn method_param_pad(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::CtorDef,
            Kind::CtorCall,
            Kind::LiteralNew,
            Kind::MethodCall,
            Kind::MethodDef,
            Kind::SuperCtorCall,
            Kind::EnumConstantDef,
            Kind::RecordDef,
            Kind::RecordPatternDef,
        ],
        &[],
    );
    let wants = wants_space(options);
    let allows_break = options.flag("allowLineBreaks", false);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            let kind = source.kind(at);
            if !kinds.has(kind) {
                continue;
            }
            let paren = if kind == Kind::MethodCall {
                Some(at)
            } else {
                source.child(at, Kind::Lparen)
            };
            let Some(paren) = paren else {
                continue;
            };
            let start = source.start(paren);
            let is_spaced = source.is_spaced_before(start);
            if source.starts_line(start) {
                if !allows_break {
                    found.node(source, paren, "Put `(` on the line of the name before it");
                }
            } else if is_spaced != wants {
                found.node(source, paren, "Fix the space before `(`");
            }
        }
    })
}
