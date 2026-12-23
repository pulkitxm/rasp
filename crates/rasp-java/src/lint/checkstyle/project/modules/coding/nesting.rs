use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

pub(super) fn nested_if_depth(options: &mut Options<'_>) -> Check {
    nested(options, Kind::LiteralIf, "if")
}

pub(super) fn nested_for_depth(options: &mut Options<'_>) -> Check {
    nested(options, Kind::LiteralFor, "for")
}

pub(super) fn nested_try_depth(options: &mut Options<'_>) -> Check {
    nested(options, Kind::LiteralTry, "try")
}

fn nested(options: &mut Options<'_>, kind: Kind, name: &'static str) -> Check {
    let most = options.number("max", 1);
    Box::new(move |source, found| {
        let mut open = vec![(source.tree.root(), 0)];
        while let Some((at, mut depth)) = open.pop() {
            if source.kind(at) == kind && !is_else_if(source, at) {
                if depth > most {
                    let message = format!("Nest `{name}` less, it is {depth} deep");
                    found.node(source, at, message);
                }
                depth += 1;
            }
            open.extend(source.children(at).map(|child| (child, depth)));
        }
    })
}

fn is_else_if(source: &Source<'_, '_>, at: Ref) -> bool {
    if source.kind(at) != Kind::LiteralIf {
        return false;
    }
    let is_alone = source.previous(at).is_none() && source.is(source.next(at), Kind::Rcurly);
    source.parent(at).is_some_and(|parent| {
        source.kind(parent) == Kind::LiteralElse
            || ((is_alone || source.kind(parent) == Kind::LabeledStat)
                && source.parent_kind(parent) == Some(Kind::LiteralElse))
    })
}

pub(super) fn inline_conditionals(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.all(Kind::Question) {
            found.node(source, at, "Use `if` instead of `? :`");
        }
    })
}

struct Returns {
    owner: Ref,
    count: usize,
    is_empty: bool,
}

pub(super) fn return_count(options: &mut Options<'_>) -> Check {
    let most = options.number("max", 2);
    let most_empty = options.number("maxForVoid", 1);
    let skipped = options.pattern("format", "^equals$");
    let tokens = options.tokens(&[Kind::CtorDef, Kind::MethodDef, Kind::Lambda], &[]);
    Box::new(move |source, found| {
        let mut owners: Vec<Returns> = Vec::new();
        let mut open = vec![(source.tree.root(), None)];
        while let Some((at, mut owner)) = open.pop() {
            let kind = source.kind(at);
            if tokens.has(kind) {
                owner = Some(owners.len());
                owners.push(Returns {
                    owner: at,
                    count: 0,
                    is_empty: false,
                });
            }
            if let Some(owner) = owner.filter(|_| kind == Kind::LiteralReturn)
                && let Some(returns) = owners.get_mut(owner)
            {
                returns.count += 1;
                returns.is_empty = !source.has(at, Kind::Expr);
            }
            let first = open.len();
            open.extend(source.children(at).map(|child| (child, owner)));
            if let Some(added) = open.get_mut(first..) {
                added.reverse();
            }
        }
        for returns in owners {
            let at = returns.owner;
            let is_skipped = source.kind(at) != Kind::Lambda && skipped.finds(source.name(at));
            let most = if returns.is_empty { most_empty } else { most };
            let count = returns.count;
            if count > most && !is_skipped {
                found.node(source, at, format!("Return fewer than {count} times"));
            }
        }
    })
}
