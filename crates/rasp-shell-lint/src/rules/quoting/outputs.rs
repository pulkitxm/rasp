use rasp_shell::ast::{CmdSubst, SubstForm, WordPart};

use crate::commands::Call;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node};
use crate::words;

fn subst_at<'a>(script: &Script<'a>, id: Id) -> Option<&'a CmdSubst> {
    match script.tree.node(id)? {
        Node::Part(WordPart::Cmd(subst))
            if matches!(subst.form, SubstForm::Parens | SubstForm::Backquotes) =>
        {
            Some(subst)
        }
        _ => None,
    }
}

fn only_child(script: &Script<'_>, id: Id) -> Option<Id> {
    let mut children = script.tree.children(id);
    children.next().filter(|_| children.next().is_none())
}

pub(super) fn printed(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["echo"]) {
        let [arg] = call.args() else {
            continue;
        };
        if call.at > 0 {
            continue;
        }
        let Some(part) = only_child(script, arg.id) else {
            continue;
        };
        let inner = match script.tree.node(part) {
            Some(Node::Part(WordPart::Double(_))) => only_child(script, part),
            _ => Some(part),
        };
        let runs = inner
            .filter(|id| subst_at(script, *id).is_some())
            .and_then(|id| only_child(script, id))
            .is_some_and(|stmt| {
                script
                    .tree
                    .children(stmt)
                    .any(|id| matches!(script.tree.node(id), Some(Node::Command(_))))
            });
        if runs {
            found.add(
                2005,
                script.span(arg.id),
                "echo only repeats this output: run the command without echo",
            );
        }
    }
}

pub(super) fn repeated(script: &Script<'_>, found: &mut Found) {
    for (id, _) in script.parts() {
        if subst_at(script, id).is_none() {
            continue;
        }
        let Some(stmt) = only_child(script, id) else {
            continue;
        };
        if matches!(script.tree.node(stmt), Some(Node::Stmt(stmt)) if stmt.negated || stmt.background)
        {
            continue;
        }
        if script
            .call_of(stmt)
            .is_some_and(|call| call.is(&["echo"]) && gives_back(script, call))
        {
            found.add(
                2116,
                script.span(id),
                "echo in $(...) gives back its own arguments: use them without it",
            );
        }
    }
}

fn gives_back(script: &Script<'_>, call: &Call<'_>) -> bool {
    let args = call.args();
    let is_changed = args.first().is_none_or(|arg| arg.starts_with("-"))
        || args
            .iter()
            .filter_map(|arg| arg.word)
            .any(|word| words::is_glob(word) || words::has_braces(word));
    let is_output = matches!(args, [arg] if only_child(script, arg.id).is_some_and(|part| {
        subst_at(script, part).is_some()
            || matches!(script.tree.node(part), Some(Node::Part(WordPart::Double(_))))
                && only_child(script, part).is_some_and(|part| subst_at(script, part).is_some())
    }));
    !is_changed && !is_output
}

pub(super) fn run(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls() {
        let [word] = call.words.as_slice() else {
            continue;
        };
        let Some(part) = only_child(script, word.id) else {
            continue;
        };
        let Some(subst) = subst_at(script, part).filter(|subst| !subst.stmts.is_empty()) else {
            continue;
        };
        if subst.form == SubstForm::Backquotes {
            found.add(
                2092,
                script.span(part),
                "the backquotes run the output of this command as another command: remove them",
            );
        } else {
            found.add(
                2091,
                script.span(part),
                "$(...) runs the output of this command as another command: remove it, or use eval if that is wanted",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn echo_repeats_an_output() {
        assert_eq!(
            places(
                2005,
                "bash",
                "echo $(a); echo \"`b`\"; echo $(a) b; echo -n $(a); echo x$(a)"
            ),
            ["1:6-1:10", "1:17-1:22"]
        );
        assert_eq!(
            places(
                2116,
                "bash",
                "a=$(echo $b); a=$(echo -n b); a=$(echo b | c); a=$(echo *)"
            ),
            ["1:3-1:13"]
        );
        assert_eq!(places(2116, "bash", "a=$(echo $(b))"), [""; 0]);
    }

    #[test]
    fn an_output_is_run() {
        assert_eq!(
            places(2091, "bash", "$(a); $(a) b; if $(c); then :; fi"),
            ["1:1-1:5", "1:18-1:22"]
        );
        assert_eq!(places(2092, "bash", "`a`; \"`a`\""), ["1:1-1:4"]);
    }
}
