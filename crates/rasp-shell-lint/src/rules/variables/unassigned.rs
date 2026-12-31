use std::collections::BTreeSet;

use rasp_shell::Token;
use rasp_shell::ast::TestExpr;

use super::names;
use crate::commands::{Arg, Call};
use crate::events::{Action, Event};
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role};
use crate::words;

pub(super) fn never_set(script: &Script<'_>, found: &mut Found) {
    let events = script.events();
    let mut settled: BTreeSet<&str> = events
        .all
        .iter()
        .filter(|event| is_set(event) || is_guarded(script, event))
        .map(|event| event.name.as_ref())
        .collect();
    for event in &events.all {
        let name = event.name.as_ref();
        if !event.action.reads()
            || !words::is_name(name)
            || !name.contains(|c: char| c.is_ascii_lowercase())
            || names::is_used_by_the_shell(name)
            || is_in_default(script, event.id)
            || !settled.insert(name)
        {
            continue;
        }
        if script.tree.file_of(event.id) == 0 {
            found.add(
                2154,
                event.span,
                format!("{name} is read here, but nothing in this script gives it a value"),
            );
        }
    }
}

fn is_set(event: &Event<'_>) -> bool {
    !event.prefix
        && !event.attributes.function
        && (event.action.writes() || event.action == Action::Declare)
}

fn is_guarded(script: &Script<'_>, event: &Event<'_>) -> bool {
    event.action == Action::ReadIfSet || event.action.reads() && is_tested(script, event.id)
}

fn is_tested(script: &Script<'_>, id: Id) -> bool {
    let Some(word) = script.enclosing_word(id) else {
        return false;
    };
    let Some(parent) = script.tree.parent(word) else {
        return false;
    };
    match script.tree.role(word) {
        Role::TestWord => is_presence_test(script, parent),
        Role::Arg(_) => script
            .call(parent)
            .is_some_and(|call| call.is(&["["]) && is_presence_check(call, word)),
        _ => false,
    }
}

fn is_presence_test(script: &Script<'_>, test: Id) -> bool {
    match script.tree.parent(test).and_then(|id| script.tree.node(id)) {
        Some(Node::Test(TestExpr::Unary(test))) => matches!(
            test.op,
            Token::TsNempStr | Token::TsEmpStr | Token::ExclMark
        ),
        Some(Node::Test(TestExpr::Binary(test))) => {
            matches!(test.op, Token::AndAnd | Token::OrOr)
        }
        _ => true,
    }
}

const BETWEEN_TESTS: &[&str] = &["!", "-a", "-o", "(", ")", "]"];

fn is_presence_check(call: &Call<'_>, word: Id) -> bool {
    let args = call.args();
    let Some(at) = args.iter().position(|arg| arg.id == word) else {
        return false;
    };
    let is_edge =
        |arg: Option<&Arg<'_>>| arg.is_none_or(|arg| BETWEEN_TESTS.iter().any(|text| arg.is(text)));
    let before = at.checked_sub(1).and_then(|at| args.get(at));
    before.is_some_and(|arg| arg.is("-n") || arg.is("-z"))
        || is_edge(before) && is_edge(args.get(at + 1))
}

fn is_in_default(script: &Script<'_>, id: Id) -> bool {
    script
        .tree
        .with_ancestors(id)
        .take_while(|id| !matches!(script.tree.node(*id), Some(Node::Stmt(_))))
        .any(|id| {
            matches!(
                script.tree.role(id),
                Role::ParamWord(
                    Token::Plus
                        | Token::ColPlus
                        | Token::Minus
                        | Token::ColMinus
                        | Token::Quest
                        | Token::ColQuest
                        | Token::Assgn
                        | Token::ColAssgn
                )
            )
        })
}

#[cfg(test)]
mod tests {
    use crate::testing::{Folder, places, places_with};

    #[test]
    fn a_variable_without_a_value_is_named_once() {
        assert_eq!(
            places(2154, "bash", "echo $a $a $B\nc=1; echo $c; echo $((d + 1))"),
            ["1:6-1:8", "2:23-2:24"]
        );
        assert_eq!(places(2154, "bash", "echo $a; f() { a=1; }"), [""; 0]);
        assert_eq!(places(2154, "bash", "unset a; echo $a"), ["1:15-1:17"]);
        assert_eq!(
            places_with(2154, "bash", ". ./x; echo $a $b", &Folder(&[("x", "a=1")])),
            ["1:16-1:18"]
        );
    }

    #[test]
    fn a_script_that_asks_first_knows_about_it() {
        assert_eq!(
            places(
                2154,
                "bash",
                "echo $a ${a:-1}; [ -n \"$b\" ]; echo $b; [[ $c ]]; echo $c"
            ),
            [""; 0]
        );
        assert_eq!(
            places(2154, "bash", "[ \"$a\" = x ]; [[ $b == 1 ]]; [ -f \"$c\" ]"),
            ["1:4-1:6", "1:18-1:20", "1:36-1:38"]
        );
    }
}
