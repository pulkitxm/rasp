use std::collections::HashMap;

use rasp_shell::ast::Command;

use crate::dialect::Dialect;
use crate::flow::Flow;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};
use crate::words;

pub(super) fn never_run(script: &Script<'_>, found: &mut Found) {
    let Some(flow) = script.flow() else {
        return;
    };
    for (id, command) in script.commands() {
        let Command::Func(func) = command else {
            continue;
        };
        if let Some(body) = script.tree.children(id).next()
            && (flow.is_lost(body) || is_after_the_end(script, flow, id))
            && let Some(name) = func.names.first()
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

fn is_after_the_end(script: &Script<'_>, flow: &Flow, function: Id) -> bool {
    script
        .tree
        .parent(function)
        .is_some_and(|stmt| flow.is_seen(stmt) && !flow.is_reached(stmt))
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
    let mut first_of: HashMap<&str, Id> = HashMap::new();
    for (id, command) in script.commands() {
        if let Command::Func(func) = command
            && let Some(name) = func.names.first()
        {
            _ = first_of.entry(words::name(name)).or_insert(id);
        }
    }
    for call in script.own_calls() {
        let called = call.words.first().and_then(|word| word.literal.as_deref());
        let Some((name, first)) = called.and_then(|name| first_of.get_key_value(name)) else {
            continue;
        };
        let is_top_level = script
            .tree
            .parent(*first)
            .is_some_and(|stmt| script.tree.role(stmt) == Role::Stmt(Place::Script));
        if *first > call.id
            && is_top_level
            && !script
                .tree
                .ancestors(call.id)
                .any(|id| matches!(script.tree.role(id), Role::FunctionBody | Role::BatsBody))
            && script.pipeline(call.stmt).len() == 1
            && !ends_before(script, call.stmt, *first)
        {
            found.add(
                2218,
                super::folders::span_of(script, call),
                format!("{name} is defined further down and does not exist yet at this point"),
            );
        }
    }
}

fn ends_before(script: &Script<'_>, stmt: Id, function: Id) -> bool {
    script.tree.parent(stmt).is_some_and(|list| {
        script
            .tree
            .children(list)
            .filter(|next| {
                *next > stmt
                    && *next < function
                    && script.tree.role(*next) == script.tree.role(stmt)
            })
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
        assert_eq!(places(2329, "bash", "exit\nf() { a; }\nf"), ["2:1-2:11"]);
        assert_eq!(
            places(2329, "bash", "f() { return; g() { a; }; }\nf"),
            ["1:15-1:25"]
        );
        assert_eq!(
            places(2329, "bash", "f() { g; exit; }\ng() { a; }\nh() { g; }\nf"),
            ["3:1-3:11"]
        );
    }

    #[test]
    fn a_later_test_replaces_a_function() {
        let text = "@test a {\n f() { b; }\n}\n@test b {\n f() { c; }\n}";
        assert_eq!(places(2329, "bash", text), ["2:2-2:12"]);
    }

    #[test]
    fn a_function_exists_from_its_definition_on() {
        assert_eq!(places(2218, "bash", "f; f() { a; }; f"), ["1:1-1:2"]);
        assert_eq!(places(2218, "bash", "f; f() { a; }; exit"), ["1:1-1:2"]);
        for text in [
            "g() { f; }; f() { a; }",
            "f; if a; then f() { b; }; fi",
            "f() { a; }; f; f() { b; }",
            "f; exit; f() { b; }",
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
