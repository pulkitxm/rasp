use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::LazyLock;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Rescue],
    make: |_| Box::new(ShadowedException),
    ..CopDef::new("Lint/ShadowedException")
};

static CLASSES: LazyLock<HashMap<&str, Class>> = LazyLock::new(|| {
    include_str!("shadowed_exception/classes.txt")
        .lines()
        .filter_map(|line| {
            let at = line.find(['<', '='])?;
            let target = &line[at + 1..];
            let class = if line[at..].starts_with('=') {
                Class::Alias(target)
            } else {
                Class::Parents(target.split('+').filter(|name| !name.is_empty()).collect())
            };
            Some((&line[..at], class))
        })
        .collect()
});

struct ShadowedException;

enum Class {
    Alias(&'static str),
    Parents(Vec<&'static str>),
}

type Group = Vec<Option<&'static str>>;

fn canonical(path: &str) -> Option<&'static str> {
    let (name, class) = CLASSES.get_key_value(path)?;
    match class {
        Class::Alias(target) => Some(target),
        Class::Parents(_) => Some(name),
    }
}

fn parents(name: &str) -> &'static [&'static str] {
    match CLASSES.get(name) {
        Some(Class::Parents(parents)) => parents,
        _ => &[],
    }
}

fn is_descendant(name: &str, ancestor: &str) -> bool {
    parents(name)
        .iter()
        .any(|&parent| parent == ancestor || is_descendant(parent, ancestor))
}

fn constant_in(owner: &'static str, name: &str) -> Option<&'static str> {
    if ["Object", "Kernel", "BasicObject"].contains(&owner) {
        return None;
    }
    canonical(&format!("{owner}::{name}")).or_else(|| {
        parents(owner)
            .iter()
            .find_map(|&parent| constant_in(parent, name))
    })
}

fn resolve(source: &str) -> Option<&'static str> {
    let mut names = source.strip_prefix("::").unwrap_or(source).split("::");
    let first = canonical(names.next()?)?;
    names.try_fold(first, constant_in)
}

fn compare(first: Option<&str>, second: Option<&str>) -> Option<Ordering> {
    if first == second {
        return Some(Ordering::Equal);
    }
    let (first, second) = first.zip(second)?;
    if is_descendant(first, second) {
        Some(Ordering::Less)
    } else if is_descendant(second, first) {
        Some(Ordering::Greater)
    } else {
        None
    }
}

fn compare_groups(first: &Group, second: &Group) -> Option<Ordering> {
    first
        .iter()
        .zip(second)
        .map(|(a, b)| compare(*a, *b))
        .find(|order| *order != Some(Ordering::Equal))
        .unwrap_or_else(|| Some(first.len().cmp(&second.len())))
}

fn is_system_call_error(name: &str) -> bool {
    parents(name) == ["SystemCallError"]
}

fn is_related(first: Option<&str>, second: Option<&str>) -> bool {
    first.zip(second).is_some_and(|(a, b)| {
        !(is_system_call_error(a) && is_system_call_error(b)) && compare(first, second).is_some()
    })
}

fn has_exception(group: &Group) -> bool {
    group.contains(&Some("Exception"))
}

fn has_multiple_levels(group: &Group) -> bool {
    (group.len() > 1 && has_exception(group))
        || group.iter().enumerate().any(|(index, first)| {
            group[index + 1..]
                .iter()
                .any(|second| is_related(*first, *second))
        })
}

fn is_sorted(first: &Group, second: &Group) -> bool {
    if has_exception(first) {
        return false;
    }
    let is_unknown = |group: &Group| group.iter().all(Option::is_none);
    has_exception(second)
        || is_unknown(first)
        || is_unknown(second)
        || compare_groups(first, second) != Some(Ordering::Greater)
}

fn rescued_group(rescue: Node<'_>) -> Group {
    let exceptions = rescue.exceptions();
    if exceptions.is_empty() {
        return vec![Some("StandardError")];
    }
    exceptions
        .into_iter()
        .map(|exception| resolve(exception.source()))
        .collect()
}

impl<'a> Cop<'a> for ShadowedException {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let rescues = node.resbody_branches();
        let groups: Vec<_> = rescues
            .iter()
            .map(|rescue| rescued_group(*rescue))
            .collect();
        let shadowing = groups.iter().position(has_multiple_levels).or_else(|| {
            groups
                .windows(2)
                .position(|pair| !is_sorted(&pair[0], &pair[1]))
        });
        if let Some(rescue) = shadowing.and_then(|index| rescues.get(index)) {
            cx.offense(*rescue, "Do not shadow rescued Exceptions.");
        }
    }
}
