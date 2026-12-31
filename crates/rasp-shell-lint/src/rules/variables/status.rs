use rasp_shell::Token;
use rasp_shell::ast::{ArithmExpr, Command, TestExpr, WordPart};

use super::{ahead, switches};
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};
use crate::words;

#[derive(Debug, Default)]
struct Before {
    stmts: Vec<Id>,
    is_unknown: bool,
    is_sibling: bool,
}

pub(super) fn of_the_wrong_command(script: &Script<'_>, found: &mut Found) {
    for (id, param) in script.params() {
        if words::param_name(param) != Some("?") || is_kept(script, id) {
            continue;
        }
        let Some(stmt) = stmt_around(script, id) else {
            continue;
        };
        if script.flow().is_some_and(|flow| !flow.is_reached(stmt)) {
            continue;
        }
        let before = before(script, stmt);
        if before.is_unknown || before.stmts.is_empty() {
            continue;
        }
        if before.stmts.iter().all(|stmt| is_test(script, *stmt)) {
            if !before.is_sibling || ahead::always_meets_a_subshell(script, id, stmt) {
                found.add(
                    2319,
                    script.span(id),
                    "$? is the result of a test here, not that of the command before the test; keep it in a variable first",
                );
            }
        } else if before.stmts.iter().all(|stmt| prints(script, *stmt)) {
            found.add(
                2320,
                script.span(id),
                "$? is the result of echo or printf here, not that of the command before it; keep it in a variable first",
            );
        }
    }
}

fn is_kept(script: &Script<'_>, id: Id) -> bool {
    let is_assigned = script.tree.ancestors(id).any(
        |id| matches!(script.tree.node(id), Some(Node::Assign(assign)) if !assign.naked),
    );
    is_assigned
        || script
            .tree
            .ancestors(id)
            .take_while(|id| !matches!(script.tree.node(*id), Some(Node::Stmt(_))))
            .any(|id| {
                matches!(
                    script.tree.node(id),
                    Some(Node::Part(WordPart::Param(_)))
                )
            })
}

fn stmt_around(script: &Script<'_>, id: Id) -> Option<Id> {
    script
        .tree
        .ancestors(id)
        .find(|id| matches!(script.tree.node(*id), Some(Node::Stmt(_))))
}

fn before(script: &Script<'_>, stmt: Id) -> Before {
    let mut at = stmt;
    let mut is_near = true;
    let unknown = || Before {
        is_unknown: true,
        ..Before::default()
    };
    loop {
        let Some(parent) = script.tree.parent(at) else {
            return unknown();
        };
        let role = script.tree.role(at);
        let previous = script
            .tree
            .children(parent)
            .take_while(|id| *id != at)
            .filter(|id| script.tree.role(*id) == role && matches!(role, Role::Stmt(_)))
            .last();
        if let Some(previous) = previous {
            let mut before = Before {
                is_sibling: is_near,
                ..Before::default()
            };
            results(script, previous, &mut before);
            return before;
        }
        let mut before = Before::default();
        match role {
            Role::Right => {
                let is_joined = matches!(
                    script.tree.node(parent),
                    Some(Node::Command(Command::Binary(binary)))
                        if matches!(binary.op, Token::AndAnd | Token::OrOr)
                );
                if !is_joined {
                    return unknown();
                }
                if let Some(left) = script.tree.children(parent).next() {
                    results(script, left, &mut before);
                }
                return before;
            }
            Role::Stmt(Place::Then) => {
                conditions(script, parent, Place::Condition, &mut before);
                return before;
            }
            Role::Stmt(Place::LoopBody) => {
                if !matches!(
                    script.tree.node(parent),
                    Some(Node::Command(Command::While(_)))
                ) {
                    return unknown();
                }
                conditions(script, parent, Place::LoopCondition, &mut before);
                return before;
            }
            Role::Stmt(Place::Else | Place::Condition)
                if script.tree.role(parent) == Role::Elif =>
            {
                if let Some(outer) = script.tree.parent(parent) {
                    conditions(script, outer, Place::Condition, &mut before);
                }
                return before;
            }
            Role::Stmt(Place::Condition | Place::Block | Place::CaseBody)
            | Role::Left
            | Role::Timed => {}
            Role::Stmt(Place::Subshell | Place::CommandSubst) => is_near = false,
            _ => return unknown(),
        }
        let Some(outer) = stmt_around(script, at) else {
            return unknown();
        };
        at = outer;
    }
}

fn conditions(script: &Script<'_>, clause: Id, place: Place, before: &mut Before) {
    let last = script
        .tree
        .children(clause)
        .filter(|id| script.tree.role(*id) == Role::Stmt(place))
        .last();
    match last {
        Some(last) => results(script, last, before),
        None => before.is_unknown = true,
    }
}

fn results(script: &Script<'_>, stmt: Id, before: &mut Before) {
    let Some(Node::Stmt(node)) = script.tree.node(stmt) else {
        before.is_unknown = true;
        return;
    };
    let command = script
        .tree
        .children(stmt)
        .find(|id| script.tree.role(*id) == Role::Command);
    let (Some(id), false) = (command, node.negated || node.background) else {
        before.is_unknown = true;
        return;
    };
    match script.tree.node(id) {
        Some(Node::Command(Command::Binary(binary)))
            if matches!(binary.op, Token::AndAnd | Token::OrOr) =>
        {
            for side in script.tree.children(id) {
                results(script, side, before);
            }
        }
        Some(Node::Command(Command::Block(_))) => match script.tree.children(id).last() {
            Some(last) => results(script, last, before),
            None => before.is_unknown = true,
        },
        Some(Node::Command(Command::If(_))) => branches(script, id, before),
        Some(Node::Command(Command::Call(_) | Command::Test(_) | Command::Decl(_))) => {
            before.stmts.push(stmt);
        }
        _ => before.is_unknown = true,
    }
}

fn branches(script: &Script<'_>, clause: Id, before: &mut Before) {
    let last_of = |place| {
        script
            .tree
            .children(clause)
            .filter(|id| script.tree.role(*id) == Role::Stmt(place))
            .last()
    };
    let elif = script
        .tree
        .children(clause)
        .find(|id| script.tree.role(*id) == Role::Elif);
    if let Some(last) = last_of(Place::Else) {
        results(script, last, before);
        return;
    }
    if let Some(last) = last_of(Place::Then) {
        results(script, last, before);
    }
    match elif {
        Some(elif) => branches(script, elif, before),
        None => conditions(script, clause, Place::Condition, before),
    }
}

fn is_test(script: &Script<'_>, stmt: Id) -> bool {
    let is_double = script
        .tree
        .children(stmt)
        .any(|id| matches!(script.tree.node(id), Some(Node::Command(Command::Test(_)))));
    is_double
        || script
            .call_of(stmt)
            .is_some_and(|call| call.is(&["[", "test"]))
}

fn prints(script: &Script<'_>, stmt: Id) -> bool {
    let is_redirected = script
        .tree
        .children(stmt)
        .any(|id| script.tree.role(id) == Role::Redirect);
    !is_redirected
        && script
            .call_of(stmt)
            .is_some_and(|call| matches!(call.name.rsplit('/').next(), Some("echo" | "printf")))
}

pub(super) fn compared_later(script: &Script<'_>, found: &mut Found) {
    for (id, param) in script.params() {
        if words::param_name(param) != Some("?") || !param.simple() || !is_compared(script, id) {
            continue;
        }
        let Some(stmt) = stmt_around(script, id) else {
            continue;
        };
        if starts_function(script, stmt) {
            continue;
        }
        let place = script.enclosing_word(id).unwrap_or(id);
        found.add(
            2181,
            script.span(place),
            "the status can be tested without $?: put the command itself behind if or in front of && and ||",
        );
    }
}

fn starts_function(script: &Script<'_>, stmt: Id) -> bool {
    let mut at = stmt;
    while let Some(parent) = script.tree.parent(at) {
        if script.tree.role(at) == Role::FunctionBody {
            return true;
        }
        let is_first = script
            .tree
            .children(parent)
            .find(|id| matches!(script.tree.node(*id), Some(Node::Stmt(_) | Node::Elif(_))))
            == Some(at);
        if matches!(script.tree.node(at), Some(Node::Stmt(_) | Node::Elif(_))) && !is_first {
            return false;
        }
        at = parent;
    }
    false
}

fn is_compared(script: &Script<'_>, id: Id) -> bool {
    let Some(word) = script.enclosing_word(id) else {
        return false;
    };
    if script.word_of(word).and_then(words::only_param).is_none() {
        return false;
    }
    let Some(parent) = script.tree.parent(word) else {
        return false;
    };
    match script.tree.role(word) {
        Role::Arg(_) => script.call(parent).is_some_and(|call| {
            let args: Vec<&crate::commands::Arg<'_>> =
                call.args().iter().skip_while(|arg| arg.is("!")).collect();
            call.is(&["["])
                && matches!(args.as_slice(), [left, op, right, end]
                    if end.is("]")
                        && (left.id == word && right.is("0") || right.id == word && left.is("0"))
                        && op.literal.as_deref().is_some_and(compares_with_zero))
        }),
        Role::TestWord => is_compared_in_test(script, parent),
        Role::Arithm => is_compared_in_arithmetic(script, parent),
        _ => false,
    }
}

fn compares_with_zero(op: &str) -> bool {
    matches!(op, "=" | "==" | "!=" | "-eq" | "-ne" | "-gt" | "-le")
}

fn is_compared_in_test(script: &Script<'_>, side: Id) -> bool {
    let Some(test) = script.tree.parent(side) else {
        return false;
    };
    let Some(Node::Test(TestExpr::Binary(binary))) = script.tree.node(test) else {
        return false;
    };
    let is_zero = |expr: &TestExpr| matches!(expr, TestExpr::Word(word) if words::literal(word).as_deref() == Some("0"));
    let is_whole = script
        .tree
        .ancestors(test)
        .find_map(|id| match script.tree.node(id) {
            Some(Node::Test(TestExpr::Unary(unary))) if unary.op == Token::ExclMark => None,
            Some(Node::Test(TestExpr::Paren(_))) => None,
            Some(Node::Command(_)) => Some(true),
            _ => Some(false),
        });
    (compares_with_zero(binary.op.text()) || binary.op.text() == ">")
        && (is_zero(&binary.x) || is_zero(&binary.y))
        && is_whole == Some(true)
}

fn is_compared_in_arithmetic(script: &Script<'_>, value: Id) -> bool {
    let mut has_compared = false;
    for id in script.tree.ancestors(value) {
        match script.tree.node(id) {
            Some(Node::Arithm(ArithmExpr::Binary(binary))) => {
                let is_zero = |expr: &ArithmExpr| {
                    matches!(expr, ArithmExpr::Word(word)
                        if words::literal(word).as_deref() == Some("0"))
                };
                if has_compared
                    || !matches!(binary.op.text(), "==" | "!=" | ">" | "<=")
                    || !(is_zero(&binary.x) || is_zero(&binary.y))
                {
                    return false;
                }
                has_compared = true;
            }
            Some(Node::Arithm(ArithmExpr::Paren(_))) => {}
            Some(Node::Arithm(ArithmExpr::Unary(unary))) if unary.op == Token::ExclMark => {}
            Some(Node::Command(Command::Arithm(_))) => return true,
            _ => return false,
        }
    }
    false
}

pub(super) fn of_a_stopped_pipe(script: &Script<'_>, found: &mut Found) {
    if !switches::is_ever_on(script, '\0', "pipefail") {
        return;
    }
    for call in script.utilities(&["grep", "egrep", "fgrep"]) {
        let parsed = call.parsed();
        let is_quiet = parsed.has(&["q", "quiet"]);
        let has_limit = parsed.has(&["m", "max-count"])
            && (super::folders::is_checked(script, call.stmt) || switches::stops_on_errors(script));
        if !(is_quiet || has_limit) || !reads_pipe(script, call.stmt) {
            continue;
        }
        found.add(
            2337,
            super::folders::span_of(script, call),
            format!(
                "{} stops at the first match, which can kill the command before it; with pipefail the pipeline then fails now and then",
                call.name
            ),
        );
    }
}

fn reads_pipe(script: &Script<'_>, stmt: Id) -> bool {
    let stages = script.pipeline(stmt);
    stages.len() > 1 && stages.first() != Some(&stmt)
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_status_is_tested_directly() {
        for (text, place) in [
            ("a; if [ $? -eq 0 ]; then b; fi", "1:9-1:11"),
            ("a; [[ $? != 0 ]] && b", "1:7-1:9"),
            ("a; (( $? > 0 ))", "1:7-1:9"),
            ("a; if (( ! $? )); then b; fi", "1:12-1:14"),
            ("a; [ \"$?\" = \"0\" ]", "1:6-1:10"),
        ] {
            assert_eq!(places(2181, "bash", text), [place], "{text}");
        }
        for text in [
            "a; [ $? -eq 1 ]",
            "a; [ $? -lt 1 ]",
            "f() { [ $? -eq 0 ]; }",
            "a; [[ $? == 0 && b ]]",
            "a; b=$(( $? == 0 ))",
        ] {
            assert_eq!(places(2181, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn the_status_of_a_test_replaces_the_one_before() {
        for (text, place) in [
            ("[ a ] || exit $?", "1:15-1:17"),
            ("if [ a ]; then b; else exit $?; fi", "1:29-1:31"),
            (
                "if a; then b; elif [ c ]; then d; elif [ $? = 2 ]; then e; fi",
                "1:42-1:44",
            ),
            ("[ a ]; (exit $?)", "1:14-1:16"),
            ("e \"$([ a ] || c $?)\"", "1:17-1:19"),
        ] {
            assert_eq!(places(2319, "bash", text), [place], "{text}");
        }
        for text in [
            "[ a ]; echo $?",
            "a && exit $?",
            "[ a ] && b; echo $?",
            "if ! [ a ]; then echo $?; fi",
            "exit; [ a ] || c $?",
            "x=$([ a ] || c $?)",
            "export x=$([ a ] || c $?)",
            "x=($([ a ] || c $?))",
        ] {
            assert_eq!(places(2319, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_test_beside_its_reader_counts_before_a_subshell() {
        for text in [
            "[ a ]; c $?; x=$(d)",
            "[ a ]; c $? `d`",
            "[ a ]; c $?; if y; then x=$(d); else ( z ); fi",
            "[ a ]; c $?; case x in x) y=$(d);; *) z=$(d);; esac",
            "[ a ]; c $?; for i in $(d); do y; done",
            "[ a ]; c $?; e > $(d)",
            "[ a ]; c $?; die; x=$(d)",
            "f() { [ a ]; c $?; x=$(d); }",
            "( [ a ]; c $? ); x=$(d)",
            "( [ a ]; c $? ) &",
            "( [ a ]; c $?; exit 1 ) &",
            "[ a ]; c $?; if y; then x=$(d); elif z; then x=$(d); else x=$(d); fi",
            "{ [ a ]; c $?; } | e",
            "e <([ a ]; c $?)",
            "e $([ a ]; c $?) $(d)",
            "while x=$(d); do [ a ]; c $?; done",
            "for ((i=0;i<$(d);i++)); do [ a ]; c $?; done",
            "while y; do [ a ]; c $?; z && break; x=$(d); done",
            "if [ a ]; c $?; then b; fi; x=$(d)",
        ] {
            assert_eq!(places(2319, "bash", text).len(), 1, "{text}");
        }
        for text in [
            "x=$(d); [ a ]; c $(e) $?",
            "[ a ]; c $?; y && x=$(d)",
            "[ a ]; c $?; if y; then x=$(d); fi",
            "[ a ]; c $?; if y; then x=$(d); elif z; then x=$(d); fi",
            "[ a ]; c $?; if y; then x=$(d); else z; fi",
            "f() { [ a ]; c $?; } | e",
            "[ a ]; c $?; case x in x) y=$(d);; esac",
            "[ a ]; c $?; while y; do x=$(d); done",
            "[ a ]; c $?; ( d ) &",
            "[ a ]; c $?; x=$(d) | e",
            "[ a ]; c $?; e <(d)",
            "[ a ]; c $?; [[ a && $(d) ]]",
            "[ a ]; c $?; y || exit 1; x=$(d)",
            "[ a ]; c $?; if y; then exit; fi; x=$(d)",
            "f() { [ a ]; c $?; }; f; x=$(d)",
            "( [ a ]; c $? )",
            "for i in $(d); do [ a ]; c $?; done",
            "exit; [ a ]; c $?; x=$(d)",
        ] {
            assert_eq!(places(2319, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn the_status_of_echo_replaces_the_one_before() {
        assert_eq!(places(2320, "bash", "echo a; exit $?"), ["1:14-1:16"]);
        assert_eq!(
            places(2320, "bash", "a || { echo b; exit $?; }"),
            ["1:21-1:23"]
        );
        assert_eq!(places(2320, "bash", "echo a >b; exit $?"), [""; 0]);
        assert_eq!(places(2320, "bash", "echo a; b=$?"), [""; 0]);
        assert_eq!(places(2320, "bash", "b=$(echo a; c $?)"), [""; 0]);
    }

    #[test]
    fn a_quiet_grep_can_break_its_pipeline() {
        assert_eq!(
            places(
                2337,
                "bash",
                "set -o pipefail\na | grep -q b\na | grep -m1 b\ngrep -q a"
            ),
            ["2:5-2:14"]
        );
        assert_eq!(
            places(2337, "bash", "set -eo pipefail\na | grep -m1 b"),
            ["2:5-2:15"]
        );
        assert_eq!(places(2337, "bash", "a | grep -q b"), [""; 0]);
    }
}
