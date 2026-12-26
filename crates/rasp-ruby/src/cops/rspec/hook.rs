use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

use crate::ast::{Child, Node};
use crate::cops::rspec::language::is_hook_scope;
use crate::kind::Kind;

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Setting<'a> {
    order: u64,
    key: Node<'a>,
    value: Option<Node<'a>>,
}

impl<'a> Setting<'a> {
    fn new(key: Node<'a>, value: Option<Node<'a>>) -> Self {
        Self {
            order: BuildHasherDefault::<DefaultHasher>::default().hash_one(key),
            key,
            value: value.filter(|value| !value.is(Kind::True)),
        }
    }
}

fn scope_argument(hook: Node<'_>) -> Option<Node<'_>> {
    hook.send_node()?.first_argument()
}

#[must_use]
pub fn hook_scope(hook: Node<'_>) -> Option<&'static str> {
    let Some(argument) = scope_argument(hook).filter(|argument| !argument.is(Kind::Hash)) else {
        return Some("each");
    };
    match argument.child(0) {
        Child::None | Child::Sym("each" | "example") => Some("each"),
        Child::Sym("context" | "all") => Some("context"),
        Child::Sym("suite") => Some("suite"),
        _ => None,
    }
}

#[must_use]
pub fn is_scope_knowable(hook: Node<'_>) -> bool {
    scope_argument(hook).is_none_or(|argument| argument.is_any(&[Kind::Sym, Kind::Hash]))
}

#[must_use]
pub fn hook_metadata(hook: Node<'_>) -> Option<Vec<Setting<'_>>> {
    let mut settings: Vec<Setting<'_>> = Vec::new();
    if !hook.is(Kind::Block) {
        return Some(settings);
    }
    let arguments = hook.send_node()?.arguments();
    let scopes = usize::from(arguments.first().copied().is_some_and(is_hook_scope));
    for argument in arguments.into_iter().skip(scopes) {
        if argument.is(Kind::Sym) {
            settings.push(Setting::new(argument, None));
        } else if argument.is(Kind::Hash) {
            settings.extend(
                argument
                    .pairs()
                    .iter()
                    .filter_map(|pair| Some(Setting::new(pair.key()?, pair.value()))),
            );
        } else {
            return None;
        }
    }
    settings.reverse();
    settings.sort_by_key(|setting| setting.order);
    settings.dedup_by(|later, kept| later.key == kept.key);
    Some(settings)
}

#[must_use]
pub fn is_in_class_method(hook: Node<'_>) -> bool {
    let is_inside_singleton_class = |node: Node<'_>| {
        node.parent()
            .filter(|parent| !parent.is(Kind::Begin))
            .or_else(|| node.parent()?.parent())
            .is_some_and(|outer| outer.is(Kind::Sclass))
    };
    hook.parent().is_some_and(|parent| {
        parent.is(Kind::Defs) || (parent.is(Kind::Def) && is_inside_singleton_class(parent))
    })
}
