use std::cell::OnceCell;
use std::collections::BTreeMap;

use super::support::receiver;
use crate::ast::{Data, Id};
use crate::lint::pmd::expressions::{constructor_call, variable_access};
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::{File, Violation};

const RULE: Kind = ("AvoidCalendarDateCreation", 3);

#[derive(Debug, Default)]
struct Places<'s>(BTreeMap<&'s str, Vec<u32>>);

impl<'s> Places<'s> {
    fn add(&mut self, name: &'s str, at: u32) {
        self.0.entry(name).or_default().push(at);
    }

    fn has(&self, name: &str, (start, end): Span) -> bool {
        self.0.get(name).is_some_and(|places| {
            let next = places.partition_point(|at| *at < start);
            places.get(next).is_some_and(|at| *at < end)
        })
    }
}

pub(super) fn current_time(file: &File<'_>, found: &mut Vec<Violation>) {
    let changed = OnceCell::new();
    let created = OnceCell::new();
    for (id, _) in file.nodes() {
        let is_wasteful = match tree::called(file, id) {
            Some((Some(target), "getTime" | "getTimeInMillis", [])) => {
                let target = tree::strip(file, target);
                let is_new = is_now(file, target)
                    || variable_access(file, target).is_some_and(|name| {
                        outermost_block(file, id).is_some_and(|block| {
                            created.get_or_init(|| creations(file)).has(name, block)
                                && !changed.get_or_init(|| changes(file)).has(name, block)
                        })
                    });
                is_new && is_time_of_calendar(file, id)
            }
            Some(_) => false,
            None => is_date_of_now(file, id),
        };
        if is_wasteful {
            let message = "A Calendar is used to get the current time, this is expensive.";
            report(file, found, RULE, tree::location(file, id), message);
        }
    }
}

fn is_time_of_calendar(file: &File<'_>, call: Id) -> bool {
    let types = file.types();
    types.matches(call, "java.util.Calendar#getTime()")
        || types.matches(call, "java.util.Calendar#getTimeInMillis()")
}

fn is_now(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    match file.data(id) {
        Data::MethodInvocation { .. } => {
            matches!(tree::called(file, id), Some((_, "getInstance", [])))
                && (types.matches(id, "java.util.Calendar#getInstance()")
                    || types.matches(id, "java.util.GregorianCalendar#getInstance()"))
        }
        Data::NewClass { args, .. } => {
            args.is_empty()
                && constructor_call(file, id).is_some()
                && types.matches(id, "java.util.GregorianCalendar#new()")
        }
        _ => false,
    }
}

fn is_date_of_now(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    constructor_call(file, id).is_some_and(|(_, args)| {
        args.iter().any(|arg| is_now(file, tree::strip(file, *arg)))
            && (types.is_a(id, "org.joda.time.DateTime")
                || types.is_a(id, "org.joda.time.LocalDateTime"))
    })
}

fn outermost_block(file: &File<'_>, id: Id) -> Option<Span> {
    file.ancestors(id)
        .filter(|above| matches!(file.data(*above), Data::Block { .. }))
        .last()
        .map(|block| tree::span(file, block))
}

fn creations<'s>(file: &File<'s>) -> Places<'s> {
    let mut places = Places::default();
    for (id, variable) in tree::variables(file) {
        let is_local = matches!(
            tree::role(file, id),
            Role::Local | Role::ForInit | Role::Resource
        );
        if let Some(init) = variable.init.filter(|_| is_local)
            && is_now(file, tree::strip(file, init))
        {
            places.add(variable.name, file.ast[init].start);
        }
    }
    places
}

fn changes<'s>(file: &File<'s>) -> Places<'s> {
    let mut places = Places::default();
    for (id, _) in file.nodes() {
        let Some((Some(_), name, _)) = tree::called(file, id) else {
            continue;
        };
        let is_change = name.starts_with("set") || matches!(name, "add" | "clear" | "roll");
        if is_change
            && let Some(target) = receiver(file, id)
            && let Some(name) = variable_access(file, target)
        {
            places.add(name, file.ast[target].start);
        }
    }
    places
}
