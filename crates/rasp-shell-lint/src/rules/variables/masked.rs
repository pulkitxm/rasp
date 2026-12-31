use std::collections::BTreeSet;

use rasp_shell::Token;
use rasp_shell::ast::{Command, SubstForm, Word, WordPart};

use super::switches;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};
use crate::words;

pub(super) fn by_declaration(script: &Script<'_>, found: &mut Found) {
    for event in script.events().own(script) {
        if let (Role::DeclArg(_), Some(Node::Assign(assign))) =
            (script.tree.role(event.id), script.tree.node(event.id))
            && !assign.naked
            && event.action.writes()
            && assign.value.as_ref().is_some_and(runs_command)
        {
            found.add(
                2155,
                event.span,
                format!(
                    "a failing command in this value goes unnoticed, because the declaration of {} succeeds; assign it on a line of its own",
                    event.name
                ),
            );
        }
    }
}

fn runs_command(word: &Word) -> bool {
    word.parts.iter().any(|part| match part {
        WordPart::Double(quoted) => quoted.parts.iter().any(is_command),
        part => is_command(part),
    })
}

const fn is_command(part: &WordPart) -> bool {
    matches!(part, WordPart::Cmd(subst)
        if matches!(subst.form, SubstForm::Parens | SubstForm::Backquotes))
}

pub(super) fn without_errexit(script: &Script<'_>, found: &mut Found) {
    if !switches::is_ever_on(script, 'e', "errexit") {
        return;
    }
    let defined: BTreeSet<&str> = script
        .commands()
        .filter_map(|(_, command)| match command {
            Command::Func(func) => func.names.first().map(words::name),
            _ => None,
        })
        .collect();
    let is_inherited = script
        .named(&["shopt"])
        .any(|call| call.args().iter().any(|arg| arg.is("inherit_errexit")));
    for call in script.own_calls() {
        if call.at != 0 || !defined.contains(call.name.as_ref()) {
            continue;
        }
        let Some(command) = call.command() else {
            continue;
        };
        if is_asked(script, call.stmt) {
            found.add(
                2310,
                script.span(command.id),
                format!("set -e does not work in {} here, because its result is a condition; call it on its own if a failure has to stop the script", call.name),
            );
        }
        if !is_inherited && is_in_silent_substitution(script, call.stmt) {
            found.add(
                2311,
                script.span(command.id),
                format!("bash turns set -e off in $( ), so {} goes on after a failure; add set -e inside or turn on inherit_errexit", call.name),
            );
        }
    }
}

fn joins(script: &Script<'_>, command: Id) -> Option<Token> {
    match script.tree.node(command)? {
        Node::Command(Command::Binary(binary))
            if matches!(binary.op, Token::AndAnd | Token::OrOr) =>
        {
            Some(binary.op)
        }
        _ => None,
    }
}

fn is_asked(script: &Script<'_>, stmt: Id) -> bool {
    script
        .tree
        .with_ancestors(stmt)
        .take_while(|id| script.tree.role(*id) != Role::FunctionBody)
        .any(|id| {
            let is_negated =
                matches!(script.tree.node(id), Some(Node::Stmt(stmt)) if stmt.negated);
            is_negated
                || match script.tree.role(id) {
                    Role::Stmt(Place::Condition | Place::LoopCondition) => true,
                    Role::Left => script
                        .tree
                        .parent(id)
                        .is_some_and(|parent| joins(script, parent).is_some()),
                    _ => false,
                }
        })
}

fn is_in_silent_substitution(script: &Script<'_>, stmt: Id) -> bool {
    let around = script.tree.ancestors(stmt).find(|id| {
        matches!(
            script.tree.node(*id),
            Some(Node::Part(WordPart::Cmd(_) | WordPart::Proc(_)))
        )
    });
    around.is_some_and(|around| {
        matches!(
            script.tree.node(around),
            Some(Node::Part(WordPart::Cmd(_)))
        ) && !script.named(&["set"]).any(|call| {
            script.tree.contains(around, call.id) && switches::turns_on(call, 'e', "errexit")
        })
    })
}

const NEVER_MISSED: &[&str] = &["echo", "printf", "basename", "dirname"];

pub(super) fn by_command(script: &Script<'_>, found: &mut Found) {
    let keeps_pipe_status = switches::is_ever_on(script, '\0', "pipefail");
    for call in script.own_calls() {
        if call.is(NEVER_MISSED) || !is_masked(script, call.stmt, keeps_pipe_status) {
            continue;
        }
        found.add(
            2312,
            super::folders::span_of(script, call),
            format!("nothing notices when {} fails here; run it on its own first, or add || true if that is fine", call.name),
        );
    }
}

fn is_masked(script: &Script<'_>, stmt: Id, keeps_pipe_status: bool) -> bool {
    let mut is_masked = false;
    for id in script.tree.with_ancestors(stmt) {
        let Some(parent) = script.tree.parent(id) else {
            break;
        };
        match script.tree.role(id) {
            Role::Left if joins(script, parent) == Some(Token::OrOr) => {
                let accepts = script
                    .tree
                    .children(parent)
                    .filter_map(|side| script.call_of(side))
                    .any(|call| call.stmt != id && call.is(&["true", ":"]));
                if accepts {
                    return false;
                }
            }
            Role::Left => is_masked |= !keeps_pipe_status && script.is_pipe(parent),
            _ => {}
        }
        match script.tree.node(id) {
            Some(Node::Part(WordPart::Proc(_))) => is_masked = true,
            Some(Node::Part(WordPart::Cmd(subst)))
                if matches!(subst.form, SubstForm::Parens | SubstForm::Backquotes) =>
            {
                is_masked |= hides_status(script, id);
            }
            _ => {}
        }
    }
    is_masked
}

fn hides_status(script: &Script<'_>, subst: Id) -> bool {
    for id in script.tree.ancestors(subst) {
        match script.tree.role(id) {
            Role::Value => {
                let has_later = script.tree.inside(id).any(|part| {
                    part > subst
                        && !script.tree.contains(subst, part)
                        && matches!(script.tree.node(part), Some(Node::Part(WordPart::Cmd(_))))
                });
                let is_prefix = script
                    .tree
                    .parent(id)
                    .filter(|assign| script.tree.role(*assign) == Role::Assign)
                    .and_then(|assign| script.tree.parent(assign))
                    .is_some_and(|command| script.call(command).is_some());
                return has_later || is_prefix;
            }
            Role::Arg(0) | Role::ForItem | Role::CaseWord | Role::Target | Role::Index | Role::Elem => {
                return false;
            }
            Role::Arg(_) => {
                return script
                    .tree
                    .parent(id)
                    .and_then(|command| script.call(command))
                    .is_some();
            }
            Role::Heredoc | Role::TestWord => return true,
            _ => {}
        }
        if matches!(script.tree.node(id), Some(Node::Stmt(_))) {
            return false;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_declaration_hides_the_status_of_its_command() {
        assert_eq!(
            places(
                2155,
                "bash",
                "export a=$(x) b=\"c`y`\" d=$((1)) e=(\"$(x)\")"
            ),
            ["1:8-1:9", "1:15-1:16"]
        );
        assert_eq!(places(2155, "bash", "f() { local a; a=$(x); }"), [""; 0]);
    }

    #[test]
    fn a_condition_turns_errexit_off() {
        let head = "set -e\nf() { a; }\n";
        for (text, place) in [
            ("f 1 || b", "3:1-3:2"),
            ("! f", "3:3-3:4"),
            ("if b && f; then c; fi", "3:9-3:10"),
            ("{ f; b; } || c", "3:3-3:4"),
        ] {
            let text = format!("{head}{text}");
            assert_eq!(places(2310, "bash", &text), [place], "{text}");
        }
        for text in ["b || f", "f", "g() { f; }; if g; then b; fi; f() { g; }; f"] {
            let text = format!("set -e\n{text}");
            assert_eq!(places(2310, "bash", &text).len(), usize::from(text.contains("if g")), "{text}");
        }
        assert_eq!(places(2310, "bash", "f() { a; }; f || b"), [""; 0]);
    }

    #[test]
    fn a_substitution_turns_errexit_off() {
        let head = "set -e; f() { a; }\n";
        assert_eq!(places(2311, "bash", &format!("{head}b=$(f)")), ["2:5-2:6"]);
        for text in ["b=$(set -e; f)", "shopt -s inherit_errexit; b=$(f)", "b <(f)"] {
            let text = format!("{head}{text}");
            assert_eq!(places(2311, "bash", &text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_failure_inside_another_command_is_missed() {
        for (text, place) in [
            ("a \"$(b c)\"", "1:6-1:9"),
            ("a | b", "1:1-1:2"),
            ("a <(b)", "1:5-1:6"),
            ("a=$(b) c", "1:5-1:6"),
            ("a=\"$(b)$(c)\"", "1:6-1:7"),
            ("[[ $(a) = b ]]", "1:6-1:7"),
        ] {
            assert_eq!(places(2312, "bash", text), [place], "{text}");
        }
        for text in [
            "a=$(b)",
            "export a=\"$(b)\"",
            "a \"$(b)\" || true",
            "a \"$(b || :)\"",
            "a \"$(echo b)\"",
            "set -o pipefail; a | b",
            "for a in $(b); do c; done",
            "$(a) b",
            "a=($(b))",
        ] {
            assert_eq!(places(2312, "bash", text), [""; 0], "{text}");
        }
    }
}
