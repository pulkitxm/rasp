use std::collections::BTreeSet;

use rasp_shell::ast::Command;

use super::switches;
use crate::dialect::Dialect;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};
use crate::words;

pub(super) fn never_run(script: &Script<'_>, found: &mut Found) {
    let Some(flow) = script.flow() else {
        return;
    };
    let handed_on = handed_on(script);
    for (id, command) in script.commands() {
        let Command::Func(func) = command else {
            continue;
        };
        if let Some(body) = script.tree.children(id).next()
            && flow.is_lost(body)
            && let Some(name) = func.names.first()
            && !handed_on.contains(words::name(name))
        {
            found.add(
                2329,
                script.span(id),
                format!(
                    "{} is defined here, but the script ends without a direct call of it",
                    words::name(name)
                ),
            );
        }
    }
}

fn handed_on<'s>(script: &'s Script<'_>) -> BTreeSet<&'s str> {
    let functions = &script.events().functions;
    let mut open: Vec<&str> = script
        .calls
        .iter()
        .filter(|call| {
            switches::is_bats(script) && call.words.first().is_some_and(|word| word.is("run"))
                || call.is(&["export"]) && call.args().first().is_some_and(|arg| arg.is("-f"))
        })
        .flat_map(|call| &call.words)
        .filter_map(|word| word.literal.as_deref())
        .collect();
    let mut names = BTreeSet::new();
    while let Some(name) = open.pop() {
        let Some(bodies) = functions.get(name) else {
            continue;
        };
        if names.insert(name) {
            open.extend(
                script
                    .calls
                    .iter()
                    .filter(|call| bodies.iter().any(|body| script.tree.contains(*body, call.id)))
                    .map(|call| call.name.as_ref()),
            );
        }
    }
    names
}

pub(super) fn local_outside(script: &Script<'_>, found: &mut Found) {
    if matches!(script.dialect, Dialect::Sh | Dialect::Ksh) {
        return;
    }
    for call in script.named(&["local"]) {
        let is_run_by_name = call.words.first().is_some_and(|word| word.is("command"));
        let is_inside = script
            .tree
            .ancestors(call.id)
            .any(|id| matches!(script.tree.role(id), Role::FunctionBody | Role::BatsBody));
        if !is_inside && !is_run_by_name {
            found.add(
                2168,
                word_span(script, call.command().map_or(call.id, |word| word.id)),
                "local works only inside a function, and here it fails",
            );
        }
    }
}

pub(super) fn called_too_early(script: &Script<'_>, found: &mut Found) {
    let defined: Vec<(Id, &str)> = script
        .commands()
        .filter_map(|(id, command)| match command {
            Command::Func(func) => Some((id, words::name(func.names.first()?))),
            _ => None,
        })
        .collect();
    for call in script.own_calls().filter(|call| call.at == 0) {
        let mut bodies = defined.iter().filter(|(_, name)| *name == call.name);
        let Some((first, _)) = bodies.next() else {
            continue;
        };
        let is_top_level = script
            .tree
            .parent(*first)
            .is_some_and(|stmt| script.tree.role(stmt) == Role::Stmt(Place::Script));
        if *first > call.id
            && is_top_level
            && !script.tree.ancestors(call.id).any(|id| {
                matches!(script.tree.role(id), Role::FunctionBody | Role::BatsBody)
            })
            && script.pipeline(call.stmt).len() == 1
            && !ends_next(script, call.stmt)
        {
            found.add(
                2218,
                super::folders::span_of(script, call),
                format!("{} is defined further down and does not exist yet at this point", call.name),
            );
        }
    }
}

fn ends_next(script: &Script<'_>, stmt: Id) -> bool {
    script.tree.parent(stmt).is_some_and(|list| {
        script
            .tree
            .children(list)
            .filter(|next| *next > stmt && script.tree.role(*next) == script.tree.role(stmt))
            .filter_map(|next| script.call_of(next))
            .any(|call| call.is(&["exit", "return"]))
    })
}

fn word_span(script: &Script<'_>, id: Id) -> (usize, usize) {
    match script.tree.node(id) {
        Some(Node::Command(Command::Decl(clause))) => (
            crate::tree::offset(clause.variant.pos),
            crate::tree::offset(clause.variant.end),
        ),
        _ => script.span(id),
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_function_that_cannot_run_is_named() {
        assert_eq!(places(2329, "bash", "f() { a; }\nexit"), ["1:1-1:11"]);
        assert_eq!(places(2329, "bash", "f() { a; }"), [""; 0]);
        assert_eq!(
            places(2329, "bash", "f() { g; exit; }\ng() { a; }\nh() { g; }\nf"),
            ["3:1-3:11"]
        );
    }

    #[test]
    fn a_function_can_be_handed_on() {
        for text in [
            "@test a {\n f() { b; }\n run f\n}",
            "@test a {\n f() { g; }\n g() { b; }\n run f\n}",
            "f() { a; }\nexport -f f\nb\nexit",
        ] {
            assert_eq!(places(2329, "bash", text), [""; 0], "{text}");
        }
        assert_eq!(places(2329, "bash", "@test a {\n f() { b; }\n}"), ["2:2-2:12"]);
    }

    #[test]
    fn a_function_exists_from_its_definition_on() {
        assert_eq!(
            places(2218, "bash", "f; f() { a; }; f"),
            ["1:1-1:2"]
        );
        for text in [
            "g() { f; }; f() { a; }",
            "f; if a; then f() { b; }; fi",
            "f() { a; }; f; f() { b; }",
            "a && { f; exit; }; f() { b; }",
            "@test a {\n f\n}\nf() { b; }",
        ] {
            assert_eq!(places(2218, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn local_belongs_in_a_function() {
        assert_eq!(
            places(2168, "bash", "local a\nf() { local b; }\nx=$(local c)"),
            ["1:1-1:6", "3:5-3:10"]
        );
        assert_eq!(places(2168, "sh", "local a"), [""; 0]);
    }
}
