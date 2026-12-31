use rasp_shell::ast::{ArithmExpr, Command, Loop, WordPart};

use super::switches;
use crate::events::scope_kind;
use crate::found::{Edit, Found};
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};
use crate::words;

pub(super) fn outside_loops(script: &Script<'_>, found: &mut Found) {
    for call in script
        .named(&["break", "continue"])
        .filter(|call| call.at == 0)
    {
        let span = super::folders::span_of(script, call);
        let mut is_in_subshell = false;
        let mut code = Some(2105);
        for id in script.tree.ancestors(call.id) {
            if matches!(script.tree.role(id), Role::FunctionBody) {
                code = Some(2104);
                break;
            }
            if matches!(script.tree.node(id), Some(Node::Command(command)) if is_loop(command)) {
                code = is_in_subshell.then_some(2106);
                break;
            }
            is_in_subshell |= scope_kind(&script.tree, id).is_some();
        }
        match code {
            Some(2104) => found.add(
                2104,
                span,
                format!(
                    "{} has no loop in this function; return leaves the function",
                    call.name
                ),
            ),
            Some(2105) => found.add(2105, span, format!("{} works only in a loop", call.name)),
            Some(_) => found.add(
                2106,
                span,
                format!(
                    "{} ends the subshell here, and the loop around it goes on",
                    call.name
                ),
            ),
            None => {}
        }
    }
}

const fn is_loop(command: &Command) -> bool {
    matches!(
        command,
        Command::For(_) | Command::While(_) | Command::Repeat(_)
    )
}

fn loop_name(command: &Command) -> Option<&str> {
    let Command::For(clause) = command else {
        return None;
    };
    if clause.select {
        return None;
    }
    match &clause.header {
        Loop::Words(iter) => iter.names.first().map(words::name),
        Loop::CStyle(header) => match header.init.as_ref()? {
            ArithmExpr::Binary(binary) => match &binary.x {
                ArithmExpr::Word(word) => match word.parts.as_slice() {
                    [WordPart::Lit(lit)] => Some(words::name(lit)),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        },
    }
}

pub(super) fn same_loop_name(script: &Script<'_>, found: &mut Found) {
    let place = |id: Id| {
        let (start, _) = script.span(id);
        (start, start + "for".len())
    };
    for (id, command) in script.commands() {
        let Some(name) = loop_name(command) else {
            continue;
        };
        let outer = script.tree.ancestors(id).find(|id| {
            matches!(script.tree.node(*id), Some(Node::Command(command)) if loop_name(command) == Some(name))
        });
        if let Some(outer) = outer {
            found.add(
                2165,
                place(id),
                format!("this loop counts with {name}, which the loop around it uses as well"),
            );
            found.add(
                2167,
                place(outer),
                format!("a loop inside this one changes {name} as well"),
            );
        }
    }
}

const MAY_FOLLOW_EXEC: &[&str] = &["exit", "return", "echo", "printf", ":"];

pub(super) fn replaced_shell(script: &Script<'_>, found: &mut Found) {
    let survives = script
        .calls
        .iter()
        .any(|call| call.is(&["shopt"]) && call.args().iter().any(|arg| arg.is("execfail")));
    if survives {
        return;
    }
    for call in script.own_calls() {
        let role = script.tree.role(call.stmt);
        let is_exec = call.words.first().is_some_and(|word| word.is("exec"));
        if !is_exec
            || call.words.len() < 2
            || !matches!(
                role,
                Role::Stmt(
                    Place::Script | Place::Block | Place::Then | Place::Else | Place::LoopBody
                )
            )
            || matches!(script.tree.node(call.stmt), Some(Node::Stmt(stmt)) if stmt.background)
        {
            continue;
        }
        let rest: Vec<Id> = script
            .tree
            .parent(call.stmt)
            .into_iter()
            .flat_map(|parent| script.tree.children(parent))
            .filter(|id| *id > call.stmt && script.tree.role(*id) == role)
            .collect();
        let Some(next) = rest.first() else {
            continue;
        };
        if !(ends_quietly(script, &rest) || sets_only(script, *next)) {
            found.add(
                2093,
                super::folders::span_of(script, call),
                "exec replaces the shell, so the commands after this line never run; without exec they do",
            );
        }
    }
}

fn ends_quietly(script: &Script<'_>, rest: &[Id]) -> bool {
    rest.iter().all(|stmt| {
        script
            .call_of(*stmt)
            .is_some_and(|call| call.is(MAY_FOLLOW_EXEC))
    })
}

fn sets_only(script: &Script<'_>, stmt: Id) -> bool {
    matches!(script.tree.node(stmt), Some(Node::Stmt(stmt))
        if matches!(&stmt.cmd, Some(Command::Call(call)) if call.args.is_empty()))
}

pub(super) fn ignored_not(script: &Script<'_>, found: &mut Found) {
    let stops_on_errors = switches::is_ever_on(script, 'e', "errexit");
    for (id, _) in script.stmts().filter(|(_, stmt)| stmt.negated) {
        let (start, end) = script.span(id);
        let end = script
            .tree
            .children(id)
            .map(|id| script.span(id).1)
            .max()
            .unwrap_or(end);
        let span = (start, start + 1);
        let role = script.tree.role(id);
        if is_directly_in_test(script, id) {
            if !is_test(script, id) {
                found.fixed(
                    2314,
                    span,
                    "bats does not notice a failure behind !; run ! does (bats 1.5 and later)",
                    vec![Edit::insert(start, "run ")],
                );
            }
        } else if stops_on_errors
            && matches!(role, Role::Stmt(place) if !matches!(place, Place::Condition | Place::LoopCondition | Place::CommandSubst))
            && !ends_its_body(script, id)
        {
            found.fixed(
                2251,
                span,
                "set -e ignores a failure behind !, so the script goes on; add && exit 1 without the !",
                vec![
                    Edit::replace(span, ""),
                    Edit::insert(end, " && exit 1"),
                ],
            );
        }
    }
}

fn ends_its_body(script: &Script<'_>, stmt: Id) -> bool {
    if is_followed(script, stmt) {
        return false;
    }
    match script.tree.role(stmt) {
        Role::Stmt(Place::Script | Place::Subshell | Place::CaseBody) => true,
        Role::Stmt(Place::Block) => script
            .tree
            .parent(stmt)
            .and_then(|block| script.tree.parent(block))
            .is_some_and(|body| script.tree.role(body) == Role::FunctionBody),
        _ => false,
    }
}

fn is_followed(script: &Script<'_>, stmt: Id) -> bool {
    script.tree.parent(stmt).is_some_and(|parent| {
        script
            .tree
            .children(parent)
            .any(|id| id > stmt && script.tree.role(id) == script.tree.role(stmt))
    })
}

fn is_directly_in_test(script: &Script<'_>, stmt: Id) -> bool {
    script
        .tree
        .parent(stmt)
        .and_then(|block| script.tree.parent(block))
        .is_some_and(|body| script.tree.role(body) == Role::BatsBody)
}

fn is_test(script: &Script<'_>, stmt: Id) -> bool {
    script.call_of(stmt).is_some_and(|call| call.is(&["["]))
        || script
            .tree
            .children(stmt)
            .any(|id| matches!(script.tree.node(id), Some(Node::Command(Command::Test(_)))))
}

#[cfg(test)]
mod tests {
    use crate::testing::{fixed, places};

    #[test]
    fn break_belongs_in_a_loop() {
        for (code, text, place) in [
            (2105, "if a; then break; fi", "1:12-1:17"),
            (2104, "f() { continue; }", "1:7-1:15"),
            (2106, "while a; do (break); done", "1:14-1:19"),
        ] {
            assert_eq!(places(code, "bash", text), [place], "{text}");
        }
        for code in [2104, 2105, 2106] {
            let text = "for a in b; do if c; then break; fi; done";
            assert_eq!(places(code, "bash", text), [""; 0], "{code}");
        }
    }

    #[test]
    fn loops_have_names_of_their_own() {
        let text = "for a in 1; do for ((a=1;;)); do b; done; done";
        assert_eq!(places(2165, "bash", text), ["1:16-1:19"]);
        assert_eq!(places(2167, "bash", text), ["1:1-1:4"]);
        assert_eq!(
            places(2165, "bash", "for a in 1; do for b in 2; do c; done; done"),
            [""; 0]
        );
    }

    #[test]
    fn nothing_runs_after_exec() {
        assert_eq!(places(2093, "bash", "exec a >b\nc"), ["1:1-1:10"]);
        for text in [
            "exec a",
            "exec >a; b",
            "exec a; exit 1",
            "exec a; echo b; exit",
            "exec a || b",
            "(exec a; b)",
        ] {
            assert_eq!(places(2093, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_not_hides_a_failure() {
        assert_eq!(places(2251, "bash", "set -e\n! a\nb"), ["2:1-2:2"]);
        for text in [
            "! a\nb",
            "set -e; ! a",
            "set -e; f() { ! a; }",
            "set -e; (! a)",
        ] {
            assert_eq!(places(2251, "bash", text), [""; 0], "{text}");
        }
        for text in ["set -e; { ! a; }", "set -e; if ! a; then ! b; fi"] {
            assert_eq!(places(2251, "bash", text).len(), 1, "{text}");
        }
        assert_eq!(
            fixed(2251, "bash", "set -e\n! a | b >c\nd"),
            "set -e\n a | b >c && exit 1\nd"
        );
        assert_eq!(
            fixed(2314, "bash", "@test a {\n ! b\n}"),
            "@test a {\n run ! b\n}"
        );
        assert_eq!(places(2314, "bash", "@test a {\n ! [ b ]\n}"), [""; 0]);
    }
}
