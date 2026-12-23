use crate::ast::{Data, Flags, Id};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::{MethodId, access};
use crate::lint::pmd::typing::is_annotated;
use crate::lint::pmd::{File, Violation};
use std::collections::{BTreeMap, BTreeSet};

const OVERRIDABLE: Kind = ("ConstructorCallsOverridableMethod", 1);

#[derive(Debug, Clone, Copy)]
enum Target {
    Overridable(MethodId),
    Own(Id, MethodId),
}

pub(super) fn overridable_calls(file: &File<'_>, found: &mut Vec<Violation>) {
    let mut entries = Vec::new();
    for (id, method) in tree::methods(file) {
        let is_open = tree::enclosing_class(file, id).is_some_and(|class| {
            !tree::effective(file, class).contains(Flags::FINAL)
                && !is_annotated(file, class, &["lombok.Value"])
        });
        if method.constructor && !method.compact && is_open {
            entries.extend(targets(file, method.body));
        }
    }
    if entries.is_empty() {
        return;
    }
    let mut calls = Calls::reached_from(file, &entries);
    for (call, target) in entries {
        let stack = calls.stack(target);
        let Some(last) = stack.last() else {
            continue;
        };
        let types = file.types();
        let name = types.print_method(*last);
        let sig = types.call(call).sig;
        let message = if sig.sym == *last && types.is_as_declared(&sig) {
            format!("Overridable method called during object construction: {name} ")
        } else {
            let stack: Vec<String> = stack
                .iter()
                .map(|method| types.print_method(*method))
                .collect();
            let stack = stack.join(", ");
            format!(
                "This method may call an overridable method during object construction: {name} (call stack: [{stack}])"
            )
        };
        report(
            file,
            found,
            OVERRIDABLE,
            tree::location(file, call),
            message,
        );
    }
}

fn targets(file: &File<'_>, body: Option<Id>) -> Vec<(Id, Target)> {
    let inside = body.map_or_else(Vec::new, |body| tree::descendants(file, body, false));
    inside
        .into_iter()
        .filter_map(|call| Some((call, target(file, call)?)))
        .collect()
}

fn target(file: &File<'_>, call: Id) -> Option<Target> {
    let (receiver, ..) = tree::called(file, call)?;
    let is_on_this = receiver.is_none_or(|receiver| {
        matches!(
            tree::stripped(file, receiver),
            Data::Identifier { name: "this" }
        )
    });
    if !is_on_this {
        return None;
    }
    let types = file.types();
    let invocation = types.call(call);
    let own = types.declared_class(tree::enclosing_class(file, call)?)?;
    let sym = invocation.sig.sym;
    if invocation.is_failed
        || sym == MethodId::UNRESOLVED
        || !types.is_assignable(types.declared_type(own), invocation.sig.owner)
    {
        return None;
    }
    let method = types.method(sym);
    if method.flags & (access::FINAL | access::PRIVATE | access::STATIC) == 0 {
        return Some(Target::Overridable(sym));
    }
    let declaration = method.declaration?;
    let is_own = method.flags & access::STATIC == 0 && tree::method(file, declaration).is_some();
    is_own.then_some(Target::Own(declaration, sym))
}

struct Calls {
    targets: BTreeMap<Id, Vec<Target>>,
    unsafe_methods: BTreeSet<Id>,
    next: BTreeMap<Id, Target>,
}

impl Calls {
    fn reached_from(file: &File<'_>, entries: &[(Id, Target)]) -> Self {
        let own = |target: &Target| match target {
            Target::Own(id, _) => Some(*id),
            Target::Overridable(_) => None,
        };
        let mut pending: Vec<Id> = entries
            .iter()
            .filter_map(|(_, target)| own(target))
            .collect();
        let mut all: BTreeMap<Id, Vec<Target>> = BTreeMap::new();
        let mut callers: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
        let mut reached = Vec::new();
        while let Some(id) = pending.pop() {
            if all.contains_key(&id) {
                continue;
            }
            let body = tree::method(file, id).and_then(|method| method.body);
            let targets: Vec<Target> = targets(file, body)
                .into_iter()
                .map(|(_, target)| target)
                .collect();
            if targets.iter().any(|target| own(target).is_none()) {
                reached.push(id);
            }
            for callee in targets.iter().filter_map(own) {
                callers.entry(callee).or_default().push(id);
                pending.push(callee);
            }
            drop(all.insert(id, targets));
        }
        let mut unsafe_methods = BTreeSet::new();
        while let Some(id) = reached.pop() {
            if unsafe_methods.insert(id) {
                reached.extend(callers.get(&id).into_iter().flatten());
            }
        }
        Self {
            targets: all,
            unsafe_methods,
            next: BTreeMap::new(),
        }
    }

    fn stack(&mut self, entry: Target) -> Vec<MethodId> {
        let mut stack = Vec::new();
        let mut at = entry;
        loop {
            match at {
                Target::Overridable(sym) => {
                    stack.push(sym);
                    return stack;
                }
                Target::Own(id, sym) => {
                    stack.push(sym);
                    if !self.next.contains_key(&id) {
                        self.explore(id);
                    }
                    match self.next.get(&id) {
                        Some(next) => at = *next,
                        None => return Vec::new(),
                    }
                }
            }
        }
    }

    fn explore(&mut self, start: Id) {
        if !self.unsafe_methods.contains(&start) {
            return;
        }
        let mut seen = BTreeSet::from([start]);
        let mut path = vec![(start, 0)];
        while let Some((id, at)) = path.last_mut() {
            let targets = self.targets.get(id).map_or(&[][..], Vec::as_slice);
            let Some(target) = targets.get(*at) else {
                _ = path.pop();
                continue;
            };
            *at += 1;
            match target {
                Target::Own(callee, _) if !self.next.contains_key(callee) => {
                    if self.unsafe_methods.contains(callee) && seen.insert(*callee) {
                        path.push((*callee, 0));
                    }
                }
                _ => {
                    let steps = path.iter().filter_map(|(id, at)| {
                        let targets = self.targets.get(id)?;
                        Some((*id, *targets.get(at.checked_sub(1)?)?))
                    });
                    self.next.extend(steps);
                    return;
                }
            }
        }
    }
}
