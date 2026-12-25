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
            let at = line.find(['<', '=', '!'])?;
            let target = &line[at + 1..];
            let class = match &line[at..=at] {
                "=" => Class::Alias(target),
                "!" => Class::Value,
                _ => Class::Parents(target.split('+').filter(|name| !name.is_empty()).collect()),
            };
            Some((&line[..at], class))
        })
        .collect()
});

struct ShadowedException;

enum Class {
    Alias(&'static str),
    Parents(Vec<&'static str>),
    Value,
}

struct NotAClass;

type Group = Vec<Option<&'static str>>;

fn canonical(path: &str) -> Option<&'static str> {
    let (name, class) = CLASSES.get_key_value(path)?;
    match class {
        Class::Alias(target) => Some(target),
        Class::Parents(_) | Class::Value => Some(name),
    }
}

fn parents(name: &str) -> &'static [&'static str] {
    match CLASSES.get(name) {
        Some(Class::Parents(parents)) => parents,
        _ => &[],
    }
}

fn is_value(name: &str) -> bool {
    matches!(CLASSES.get(name), Some(Class::Value))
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

fn resolve(source: &str) -> Result<Option<&'static str>, NotAClass> {
    let mut names = source.strip_prefix("::").unwrap_or(source).split("::");
    let mut found = names.next().and_then(canonical);
    for name in names {
        if found.is_some_and(is_value) {
            return Err(NotAClass);
        }
        found = found.and_then(|owner| constant_in(owner, name));
    }
    Ok(found)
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

fn is_related(first: Option<&str>, second: Option<&str>) -> Result<bool, NotAClass> {
    let Some(name) = first else {
        return Ok(false);
    };
    let is_system = is_system_call_error(name);
    if is_value(name) || (is_system && second.is_some_and(is_value)) {
        return Err(NotAClass);
    }
    let are_system = is_system && second.is_some_and(is_system_call_error);
    Ok(!are_system && second.is_some() && compare(first, second).is_some())
}

fn has_exception(group: &Group) -> bool {
    group.contains(&Some("Exception"))
}

fn has_multiple_levels(group: &Group) -> Result<bool, NotAClass> {
    if group.len() > 1 && has_exception(group) {
        return Ok(true);
    }
    for (index, first) in group.iter().enumerate() {
        for second in &group[index + 1..] {
            if is_related(*first, *second)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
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

fn rescued_group(rescue: Node<'_>) -> Result<Group, NotAClass> {
    let exceptions = rescue.exceptions();
    if exceptions.is_empty() {
        return Ok(vec![Some("StandardError")]);
    }
    exceptions
        .into_iter()
        .map(|exception| resolve(exception.source()))
        .collect()
}

fn shadowing_rescue<'a>(rescues: &[Node<'a>]) -> Result<Option<Node<'a>>, NotAClass> {
    let groups = rescues
        .iter()
        .map(|rescue| rescued_group(*rescue))
        .collect::<Result<Vec<_>, _>>()?;
    for (group, rescue) in groups.iter().zip(rescues) {
        if has_multiple_levels(group)? {
            return Ok(Some(*rescue));
        }
    }
    let unsorted = groups
        .windows(2)
        .zip(rescues)
        .find(|(pair, _)| !is_sorted(&pair[0], &pair[1]));
    Ok(unsorted.map(|(_, rescue)| *rescue))
}

impl<'a> Cop<'a> for ShadowedException {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Ok(Some(rescue)) = shadowing_rescue(&node.resbody_branches()) {
            cx.offense(rescue, "Do not shadow rescued Exceptions.");
        }
    }
}
