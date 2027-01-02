use std::collections::BTreeSet;

use rasp_shell::Token;
use rasp_shell::ast::{Command, Redirect, SubstForm, WordPart};

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};
use crate::words;

fn redirects<'a>(script: &Script<'a>, stmt: Id) -> Vec<(Id, &'a Redirect)> {
    script
        .tree
        .children(stmt)
        .filter_map(|id| match script.tree.node(id)? {
            Node::Redirect(redirect) => Some((id, redirect)),
            _ => None,
        })
        .collect()
}

fn joins_errors(redirect: &Redirect) -> bool {
    redirect.op == Token::DplOut
        && redirect
            .fd
            .as_ref()
            .is_some_and(|fd| words::name(fd) == "2")
        && words::literal(&redirect.word).as_deref() == Some("1")
}

fn copies_output(redirect: &Redirect) -> bool {
    redirect.op == Token::DplOut && words::literal(&redirect.word).as_deref() == Some("1")
}

fn moves_output(redirect: &Redirect) -> bool {
    matches!(
        redirect.op,
        Token::RdrOut | Token::AppOut | Token::RdrClob | Token::DplOut
    ) && redirect.fd.as_ref().is_none_or(|fd| words::name(fd) == "1")
}

pub(super) fn order(script: &Script<'_>, found: &mut Found) {
    for (id, stmt) in script.stmts().filter(|(_, stmt)| stmt.redirs.len() > 1) {
        let redirects = redirects(script, id);
        let Some(at) = redirects
            .iter()
            .position(|(_, redirect)| joins_errors(redirect))
        else {
            continue;
        };
        let (before, after) = redirects.split_at(at);
        let is_moved_after = after.iter().any(|(_, redirect)| {
            redirect.op == Token::RdrAll
                || redirect.op == Token::AppAll
                || redirect.op != Token::DplOut && moves_output(redirect)
        });
        let is_moved_before = before.iter().any(|(_, redirect)| moves_output(redirect));
        if is_moved_after
            && !is_moved_before
            && !is_read_elsewhere(script, id)
            && stmt.cmd.is_some()
            && let Some((id, _)) = after.first()
        {
            found.add(
                2069,
                script.span(*id),
                "errors still go to the old output, because the output moves only after this; put 2>&1 last to send both to the file",
            );
        }
    }
}

fn is_read_elsewhere(script: &Script<'_>, stmt: Id) -> bool {
    script.tree.with_ancestors(stmt).any(|id| {
        matches!(
            script.tree.role(id),
            Role::Stmt(Place::CommandSubst | Place::ProcessSubst)
        ) || script.tree.role(id) == Role::Left
            && script
                .tree
                .parent(id)
                .is_some_and(|parent| script.is_pipe(parent))
    })
}

pub(super) fn empty_output(script: &Script<'_>, found: &mut Found) {
    for (id, part) in script.parts() {
        let WordPart::Cmd(subst) = part else {
            continue;
        };
        let stmts: Vec<Id> = script.tree.children(id).collect();
        let ([stmt], SubstForm::Parens | SubstForm::Backquotes) = (stmts.as_slice(), subst.form)
        else {
            continue;
        };
        let Some(last) = script.pipeline(*stmt).last().copied() else {
            continue;
        };
        let redirects = redirects(script, last);
        let Some(at) = redirects
            .iter()
            .position(|(_, redirect)| moves_output(redirect))
        else {
            continue;
        };
        let (before, after) = redirects.split_at(at);
        if before.iter().any(|(_, redirect)| copies_output(redirect)) {
            continue;
        }
        if let Some((redirect, _)) = after.first() {
            found.add(
                2327,
                script.span(id),
                "this is always empty, because the output of the command goes somewhere else",
            );
            found.add(
                2328,
                script.span(*redirect),
                "this takes the output away from the substitution around it",
            );
        }
    }
}

pub(super) fn same_file(script: &Script<'_>, found: &mut Found) {
    let mut named = BTreeSet::new();
    for (id, redirect) in script.redirects() {
        let is_file = matches!(
            redirect.op,
            Token::RdrIn
                | Token::RdrOut
                | Token::AppOut
                | Token::RdrClob
                | Token::RdrAll
                | Token::RdrAllClob
                | Token::AppAll
        );
        let Some(target) = script.tree.children(id).next().filter(|_| is_file) else {
            continue;
        };
        let text = script.source(target);
        if text.starts_with("/dev/") || text.is_empty() || is_printed(script, id) {
            continue;
        }
        let Some(stmt) = script.tree.parent(id) else {
            continue;
        };
        let mut top = stmt;
        while let Some(parent) = script
            .tree
            .parent(top)
            .filter(|parent| script.is_pipe(*parent))
        {
            let Some(outer) = script.tree.parent(parent) else {
                break;
            };
            top = outer;
        }
        for word in script.tree.inside(top) {
            if matches!(script.tree.node(word), Some(Node::Word(_)))
                && word != target
                && script.source(word) == text
                && is_read(script, word)
                && !is_printed(script, word)
            {
                _ = named.insert(script.span(word));
                _ = named.insert(script.span(target));
            }
        }
    }
    for span in named {
        found.add(
            2094,
            span,
            "this file is read and written at the same time, which can empty it before it is read",
        );
    }
}

fn is_printed(script: &Script<'_>, id: Id) -> bool {
    script
        .tree
        .ancestors(id)
        .filter_map(|id| script.call(id).or_else(|| script.call_of(id)))
        .any(|call| call.is(&["echo", "printf"]))
}

fn is_read(script: &Script<'_>, word: Id) -> bool {
    let Some(parent) = script.tree.parent(word) else {
        return false;
    };
    match script.tree.role(word) {
        Role::Target => matches!(script.tree.node(parent), Some(Node::Redirect(redirect))
            if matches!(redirect.op, Token::RdrIn | Token::WordHdoc)),
        Role::Arg(at) => at > 0,
        Role::ForItem | Role::CaseWord => matches!(
            script.tree.node(parent),
            Some(Node::Command(Command::For(_) | Command::Case(_)))
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn errors_follow_the_output_only_afterwards() {
        assert_eq!(places(2069, "bash", "a 2>&1 >b"), ["1:3-1:7"]);
        assert_eq!(places(2069, "bash", "a | b 2>&1 >c"), ["1:7-1:11"]);
        for text in ["a >b 2>&1", "a 2>&1 >b | c", "a=$(b 2>&1 >c)", "a 2>&1 >&3"] {
            assert_eq!(places(2069, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_substitution_without_output_is_empty() {
        assert_eq!(places(2327, "bash", "a=$(b | c >d 2>&1)"), ["1:3-1:19"]);
        assert_eq!(places(2328, "bash", "a=$(b | c >d 2>&1)"), ["1:11-1:13"]);
        for text in [
            "a=$(b 2>c)",
            "a=$(b 2>&1 >c)",
            "a=$(b >c; d)",
            "a=$(b >c | d)",
            "a=$(b 3>&1 1>&2)",
        ] {
            assert_eq!(places(2327, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_file_is_not_read_and_written_at_once() {
        assert_eq!(
            places(2094, "bash", "a \"$b\" | c >\"$b\""),
            ["1:3-1:7", "1:13-1:17"]
        );
        assert_eq!(
            places(2094, "bash", "while read a; do b c; done <c"),
            ["1:20-1:21", "1:29-1:30"]
        );
        for text in [
            "echo \"$a\" >\"$a\"",
            "echo \"$(a b)\" >b",
            "while read a; do echo $a >b; done <b",
            "a b | tee b",
            "a /dev/null >/dev/null",
            "a b && c >b",
        ] {
            assert_eq!(places(2094, "bash", text), [""; 0], "{text}");
        }
    }
}
