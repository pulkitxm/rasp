use std::collections::BTreeMap;

use rasp_shell::Token;
use rasp_shell::ast::Command;

use super::switches;
use crate::commands::Call;
use crate::found::{Edit, Found};
use crate::script::Script;
use crate::tree::{Id, Node, Role};
use crate::words;

pub(super) fn unchecked_change(script: &Script<'_>, found: &mut Found) {
    if switches::stops_on_errors(script) {
        return;
    }
    for call in script.named(&["cd", "pushd", "popd"]) {
        let is_in_test = script
            .tree
            .ancestors(call.id)
            .any(|id| script.tree.role(id) == Role::BatsBody);
        if is_in_test
            || cannot_fail(call)
            || is_checked(script, call.id)
            || is_at_the_end(script, call.id)
        {
            continue;
        }
        let span = span_of(script, call);
        found.fixed(
            2164,
            span,
            format!(
                "if {} fails, the next commands run in the wrong folder; stop there with || exit or || return",
                call.name
            ),
            vec![Edit::insert(span.1, " || exit")],
        );
    }
}

pub(super) fn span_of(script: &Script<'_>, call: &Call<'_>) -> (usize, usize) {
    let (start, end) = script.span(call.id);
    script
        .tree
        .children(call.stmt)
        .filter(|id| matches!(script.tree.node(*id), Some(Node::Redirect(_))))
        .map(|id| script.span(id))
        .fold((start, end), |(start, end), (from, to)| {
            (start.min(from), end.max(to))
        })
}

pub(super) fn needless_return(script: &Script<'_>, found: &mut Found) {
    if switches::stops_on_errors(script) {
        return;
    }
    let mut lists: BTreeMap<Id, (bool, bool)> = BTreeMap::new();
    for call in script.named(&["cd"]) {
        if !matches!(script.tree.role(call.stmt), Role::Stmt(_)) {
            continue;
        }
        let Some(list) = script.tree.parent(call.stmt) else {
            continue;
        };
        let (is_away, is_named) = lists.entry(list).or_default();
        let goes_back = matches!(call.args(), [folder] if folder.is("..") || folder.is("-"));
        if !goes_back {
            *is_away = true;
        } else if *is_away && !*is_named {
            *is_named = true;
            found.add(
                2103,
                span_of(script, call),
                "the way back is easy to miss when something fails; run the commands in between in ( ) and the folder stays",
            );
        }
    }
}

fn cannot_fail(call: &Call<'_>) -> bool {
    let parsed = call.with_options("", &[]);
    if call.is(&["pushd", "popd"]) && parsed.has(&["n"]) {
        return true;
    }
    match parsed.operands.as_slice() {
        [folder] => folder.literal.as_deref().is_some_and(|folder| {
            !folder.is_empty()
                && folder
                    .split('/')
                    .all(|part| matches!(part, "" | "." | ".."))
        }),
        _ => false,
    }
}

pub(super) fn is_checked(script: &Script<'_>, id: Id) -> bool {
    script.is_condition(id)
        || script.tree.with_ancestors(id).any(|id| {
            script.tree.role(id) == Role::Left
                && matches!(
                    script.tree.parent(id).and_then(|parent| script.tree.node(parent)),
                    Some(Node::Command(Command::Binary(binary)))
                        if matches!(binary.op, Token::AndAnd | Token::OrOr)
                )
        })
}

fn is_at_the_end(script: &Script<'_>, id: Id) -> bool {
    let Some(body) = script.function_around(id) else {
        return false;
    };
    let Some(block) = script.tree.children(body).next() else {
        return false;
    };
    if !matches!(
        script.tree.node(block),
        Some(Node::Command(Command::Block(_)))
    ) {
        return false;
    }
    let mut stmts: Vec<Id> = script.tree.children(block).collect();
    if stmts.last().is_some_and(|last| keeps_status(script, *last)) {
        _ = stmts.pop();
    }
    stmts
        .last()
        .is_some_and(|last| script.tree.contains(*last, id))
}

fn keeps_status(script: &Script<'_>, stmt: Id) -> bool {
    script.call_of(stmt).is_some_and(|call| {
        call.is(&["return", "exit"])
            && match call.args() {
                [] => true,
                [status] => status
                    .word
                    .and_then(words::only_param)
                    .is_some_and(|param| {
                        words::param_name(param) == Some("?")
                            && status.word.is_some_and(|word| {
                                matches!(
                                    word.parts.as_slice(),
                                    [rasp_shell::ast::WordPart::Param(_)]
                                )
                            })
                    }),
                _ => false,
            }
    })
}

#[cfg(test)]
mod tests {
    use crate::testing::{fixed, places};

    #[test]
    fn a_way_back_is_named_once_for_each_list() {
        assert_eq!(
            places(
                2103,
                "bash",
                "cd a; b; cd ..; cd c; cd -\nf() { cd a; cd - >b; }"
            ),
            ["1:10-1:15", "2:13-2:20"]
        );
        for text in [
            "cd a || exit; b; cd ..",
            "cd a; b; cd .. || exit",
            "cd ..; b; cd -",
            "cd a; b; cd ../..",
        ] {
            assert_eq!(places(2103, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_failed_change_of_folder_is_checked() {
        assert_eq!(
            places(2164, "bash", "cd a; b\ncd a >b\npopd"),
            ["1:1-1:5", "2:1-2:8", "3:1-3:5"]
        );
        for text in [
            "cd a || exit",
            "if cd a; then b; fi",
            "set -e; cd a",
            "cd ../..",
            "popd -n",
            "f() { cd a; }",
            "f() { cd a; return; }",
            "f() { b; if c; then cd a; fi; }",
        ] {
            assert_eq!(places(2164, "bash", text), [""; 0], "{text}");
        }
        assert_eq!(
            places(2164, "bash", "f() { cd a; return 1; }"),
            ["1:7-1:11"]
        );
        assert_eq!(fixed(2164, "bash", "cd a 2>b; c"), "cd a 2>b || exit; c");
    }
}
