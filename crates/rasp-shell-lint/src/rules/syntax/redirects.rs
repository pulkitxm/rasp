use rasp_shell::ast::{CmdSubst, SubstForm, WordPart};

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};

pub(super) fn without_command(script: &Script<'_>, found: &mut Found) {
    for (id, stmt) in script.stmts() {
        let Some(first) = stmt.redirs.first().filter(|_| stmt.cmd.is_none()) else {
            continue;
        };
        if first
            .fd
            .as_ref()
            .is_some_and(|fd| fd.value.starts_with('{'))
            || is_file_read(script, id)
        {
            continue;
        }
        let Some(redirect) = script
            .tree
            .children(id)
            .find(|id| script.tree.role(*id) == Role::Redirect)
        else {
            continue;
        };
        let span = script.span(redirect);
        if script.pipeline(id).len() > 1 {
            found.add(
                2189,
                span,
                "no command stands here, so nothing goes through this pipe",
            );
        } else {
            found.add(
                2188,
                span,
                "no command uses this redirection, put it behind its command or write : in front",
            );
        }
    }
}

pub(super) fn instead_of_operator(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["test"]) {
        for id in script.tree.children(call.stmt) {
            if let Some(Node::Redirect(redirect)) = script.tree.node(id)
                && redirect.fd.is_none()
                && matches!(redirect.op.text(), "<" | ">")
            {
                found.add(
                    2065,
                    script.span(id),
                    "this names a file and compares nothing, use -lt or -gt or \\< and \\>",
                );
            }
        }
    }
}

fn is_file_read(script: &Script<'_>, stmt: Id) -> bool {
    script.tree.role(stmt) == Role::Stmt(Place::CommandSubst)
        && script.tree.parent(stmt).is_some_and(|parent| {
            matches!(script.tree.node(parent), Some(Node::Part(WordPart::Cmd(subst))) if is_single(subst))
        })
}

const fn is_single(subst: &CmdSubst) -> bool {
    subst.stmts.len() == 1 && matches!(subst.form, SubstForm::Parens | SubstForm::Backquotes)
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_redirection_is_no_comparison() {
        assert_eq!(places(2065, "bash", "test $a > 1"), ["1:9-1:12"]);
        assert_eq!(places(2065, "bash", "test $a 2>b; [ $a > 1 ]"), [""; 0]);
    }

    #[test]
    fn a_redirection_needs_a_command() {
        assert_eq!(
            places(2188, "bash", ">a >b; 2>a; if <<<a; then :; fi"),
            ["1:1-1:3", "1:8-1:11", "1:16-1:20"]
        );
        assert_eq!(
            places(
                2188,
                "bash",
                "x=$(<a); x=`<a`; x=1 >a; >a b; {fd}>a; b | >a"
            ),
            [""; 0]
        );
        assert_eq!(
            places(2189, "bash", "b | >a; x=$(<a | b)"),
            ["1:5-1:7", "1:13-1:15"]
        );
    }
}
