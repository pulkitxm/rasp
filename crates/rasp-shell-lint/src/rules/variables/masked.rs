use rasp_shell::Token;
use rasp_shell::ast::{Command, SubstForm, Word, WordPart};

use super::switches;
use crate::dialect::Dialect;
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
            && !is_final(script, event.id)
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
    matches!(part, WordPart::Cmd(_))
}

pub(super) fn without_errexit(script: &Script<'_>, found: &mut Found) {
    if !switches::stops_on_errors(script) {
        return;
    }
    let defined = &script.events().functions;
    let is_inherited = !matches!(script.dialect, Dialect::Bash | Dialect::Ksh)
        || script
            .calls
            .iter()
            .filter(|call| call.is(&["shopt"]))
            .any(|call| call.args().iter().any(|arg| arg.is("inherit_errexit")));
    for call in script.own_calls() {
        let Some(command) = call.words.first().filter(|name| {
            name.word.is_none_or(words::is_plain)
                && name
                    .literal
                    .as_deref()
                    .is_some_and(|name| defined.contains_key(name))
        }) else {
            continue;
        };
        let name = script.source(command.id);
        for (at, reason) in reasons(script, call.stmt) {
            let line = script
                .text
                .get(..at)
                .unwrap_or_default()
                .matches('\n')
                .count()
                + 1;
            found.add(
                2310,
                script.span(command.id),
                format!("set -e does not work in {name} here, because of {reason} in line {line}; call it on its own if a failure has to stop the script"),
            );
        }
        if !is_inherited && is_in_silent_substitution(script, call.stmt) {
            found.add(
                2311,
                script.span(command.id),
                format!("bash turns set -e off in $( ), so {name} goes on after a failure; add set -e inside or turn on inherit_errexit"),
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

fn reasons(script: &Script<'_>, stmt: Id) -> Vec<(usize, &'static str)> {
    let mut reasons = Vec::new();
    let mut at = stmt;
    loop {
        let start = script.span(at).0;
        if script.is_negated(at) {
            reasons.push((start, "the !"));
        }
        let mut operators = Vec::new();
        while let Some(list) = script.tree.parent(at) {
            let (Some(operator), Some(outer)) = (joins(script, list), script.tree.parent(list))
            else {
                break;
            };
            operators.push((script.tree.role(at) == Role::Left, operator));
            at = outer;
        }
        let mut left = operators
            .iter()
            .filter(|(is_left, _)| *is_left)
            .map(|(_, operator)| *operator);
        let next = left.next();
        if next == Some(Token::AndAnd) {
            reasons.push((start, "the && after it"));
        }
        if next == Some(Token::OrOr) || left.any(|operator| operator == Token::OrOr) {
            reasons.push((start, "the || after it"));
        }
        if matches!(
            script.tree.role(at),
            Role::Stmt(Place::Condition | Place::LoopCondition)
        ) {
            reasons.push((start, "the condition"));
        }
        let outer = script
            .tree
            .ancestors(at)
            .take_while(|id| script.tree.role(*id) != Role::FunctionBody)
            .find(|id| matches!(script.tree.node(*id), Some(Node::Stmt(_))));
        match outer {
            Some(outer) if script.tree.role(at) != Role::FunctionBody => at = outer,
            _ => return reasons,
        }
    }
}

fn is_in_silent_substitution(script: &Script<'_>, stmt: Id) -> bool {
    let around = script.tree.ancestors(stmt).find(|id| {
        matches!(
            script.tree.node(*id),
            Some(Node::Part(WordPart::Cmd(_) | WordPart::Proc(_)))
        )
    });
    around.is_some_and(|around| {
        matches!(script.tree.node(around), Some(Node::Part(WordPart::Cmd(_))))
            && !script.named(&["set"]).any(|call| {
                script.tree.contains(around, call.id) && switches::turns_on(call, 'e', "errexit")
            })
    })
}

const NEVER_MISSED: &[&str] = &[
    "echo", "printf", "basename", "dirname", "set", "shopt", "declare", "typeset", "local",
    "export", "readonly",
];

pub(super) fn by_command(script: &Script<'_>, found: &mut Found) {
    let keeps_pipe_status = switches::is_ever_on(script, '\0', "pipefail");
    for call in script.own_calls() {
        let name = call.name.rsplit('/').next().unwrap_or_default();
        let is_plain_test = call.is(&["[", "test"]) && is_stage(script, call.stmt);
        if NEVER_MISSED.contains(&name)
            || is_plain_test
            || !is_masked(script, call.stmt, keeps_pipe_status)
        {
            continue;
        }
        found.add(
            2312,
            super::folders::span_of(script, call),
            format!("nothing notices when {} fails here; run it on its own first, or add || true if that is fine", call.name),
        );
    }
    for (id, command) in script.commands() {
        if let Some(stmt) = script.tree.parent(id)
            && matches!(command, Command::Test(_))
            && is_masked(script, stmt, keeps_pipe_status)
        {
            found.add(
                2312,
                script.span(id),
                "nothing notices the result of this test here; run it on its own first",
            );
        }
    }
}

fn is_stage(script: &Script<'_>, stmt: Id) -> bool {
    script
        .tree
        .parent(stmt)
        .is_some_and(|parent| script.is_pipe(parent))
}

fn is_final(script: &Script<'_>, declared: Id) -> bool {
    let options = script
        .tree
        .parent(declared)
        .and_then(|command| script.call(command))
        .filter(|call| {
            call.is(&["local", "declare", "typeset"]) && script.function_around(call.id).is_some()
        })
        .map(|call| call.args().iter().map_while(|arg| arg.literal.as_deref()));
    options.is_some_and(|mut options| {
        options.any(|option| option.starts_with('-') && option.contains('r'))
    })
}

fn is_masked(script: &Script<'_>, stmt: Id, keeps_pipe_status: bool) -> bool {
    let mut is_masked = false;
    for id in script.tree.with_ancestors(stmt) {
        let Some(parent) = script.tree.parent(id) else {
            break;
        };
        match script.tree.role(id) {
            Role::Left | Role::Right if joins(script, parent) == Some(Token::OrOr) => {
                let accepts = script
                    .tree
                    .children(parent)
                    .last()
                    .and_then(|side| script.call_of(side))
                    .is_some_and(|call| call.is(&["true", ":", "echo"]));
                if accepts {
                    return false;
                }
            }
            Role::Left => is_masked |= !keeps_pipe_status && script.is_pipe(parent),
            Role::DeclArg(_) if !is_final(script, id) => return false,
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

fn is_command_part(script: &Script<'_>, id: Id) -> bool {
    matches!(script.tree.node(id), Some(Node::Part(part)) if is_command(part))
}

fn hides_status(script: &Script<'_>, subst: Id) -> bool {
    let mut is_calculated = false;
    for id in script.tree.ancestors(subst) {
        match script.tree.role(id) {
            Role::Value | Role::Elem => {
                let assign = script
                    .tree
                    .with_ancestors(id)
                    .find(|id| matches!(script.tree.node(*id), Some(Node::Assign(_))));
                if assign.is_some_and(|id| matches!(script.tree.role(id), Role::DeclArg(_))) {
                    return script.tree.role(id) == Role::Value;
                }
                let Some(command) = assign.and_then(|assign| script.tree.parent(assign)) else {
                    return false;
                };
                return script.call(command).is_some()
                    || !is_calculated && is_followed(script, command, subst);
            }
            Role::Target => {
                return script.tree.parent(id).is_some_and(|redirect| {
                    matches!(script.tree.node(redirect), Some(Node::Redirect(redirect))
                        if redirect.op == Token::WordHdoc)
                });
            }
            Role::Arg(0) | Role::CaseWord => return is_followed(script, id, subst),
            Role::ForItem | Role::Index => return false,
            Role::Arg(_) => {
                return script
                    .tree
                    .parent(id)
                    .and_then(|command| script.call(command))
                    .is_some_and(|call| !call.is(&["let"]));
            }
            Role::Heredoc | Role::TestWord => return true,
            _ => {}
        }
        match script.tree.node(id) {
            Some(Node::Command(Command::Arithm(_))) => return true,
            Some(Node::Part(WordPart::Arithm(_))) => is_calculated = true,
            Some(Node::Stmt(_)) => return false,
            _ => {}
        }
    }
    false
}

fn is_followed(script: &Script<'_>, outer: Id, subst: Id) -> bool {
    script.tree.inside(outer).any(|part| {
        part > subst && !script.tree.contains(subst, part) && is_command_part(script, part)
    })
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
        assert_eq!(
            places(2155, "bash", "export a=${ b; } c=\"${| d; }\""),
            ["1:8-1:9", "1:18-1:19"]
        );
        assert_eq!(
            places(2155, "bash", "f() { local a; a=$(x); local -r b=$(x); }"),
            [""; 0]
        );
    }

    #[test]
    fn a_function_named_run_is_called_like_any_other() {
        assert_eq!(
            places(2310, "bash", "set -e\nrun() { a; }\nrun cp a b || c\nrun d"),
            ["3:1-3:4"]
        );
    }

    #[test]
    fn a_condition_turns_errexit_off() {
        let head = "set -e\nf() { a; }\n";
        for (text, place) in [
            ("f 1 || b", "3:1-3:2"),
            ("! f", "3:3-3:4"),
            ("if b && f; then c; fi", "3:9-3:10"),
            ("{ f; b; } || c", "3:3-3:4"),
            ("a || f || b || c", "3:6-3:7"),
        ] {
            let text = format!("{head}{text}");
            assert_eq!(places(2310, "bash", &text), [place], "{text}");
        }
        let text = format!("{head}if ! f && b; then c; fi");
        assert_eq!(places(2310, "bash", &text), ["3:6-3:7"; 3]);
        let text = format!("{head}f && a || b");
        assert_eq!(places(2310, "bash", &text), ["3:1-3:2"; 2]);
        for text in ["b || f", "f", "g() { f; }; if g; then b; fi; f() { g; }; f"] {
            let text = format!("set -e\n{text}");
            assert_eq!(
                places(2310, "bash", &text).len(),
                usize::from(text.contains("if g")),
                "{text}"
            );
        }
        assert_eq!(places(2310, "bash", "f() { a; }; f || b"), [""; 0]);
    }

    #[test]
    fn a_substitution_turns_errexit_off() {
        let head = "set -e; f() { a; }\n";
        assert_eq!(places(2311, "bash", &format!("{head}b=$(f)")), ["2:5-2:6"]);
        assert_eq!(places(2311, "sh", &format!("{head}b=$(f)")), [""; 0]);
        for text in [
            "b=$(set -e; f)",
            "shopt -s inherit_errexit; b=$(f)",
            "b <(f)",
        ] {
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
            ("a <<<\"$(b)\"", "1:9-1:10"),
            ("(( $(a) > 1 ))", "1:6-1:7"),
            ("f() { local -r a=$(b); }", "1:20-1:21"),
            ("a=$(b) c=$(d)", "1:5-1:6"),
            ("a=($(b) $(c))", "1:6-1:7"),
            ("case $(a)$(b) in c) ;; esac", "1:8-1:9"),
            ("a \"$([[ b ]])\"", "1:6-1:13"),
            ("a \"$([ b ])\"", "1:6-1:11"),
            ("a=$(b) c", "1:5-1:6"),
            ("a=\"$(b)$(c)\"", "1:6-1:7"),
            ("[[ $(a) = b ]]", "1:6-1:7"),
            ("{ [ a ] && set; } | b", "1:3-1:8"),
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
            "local a=$(b | c)",
            "set | a",
            "[ a ] | b",
            "a \"$(/bin/echo b)\"",
            "a=$(($(b) + $(c)))",
            "a \"$([[ b ]] && echo c || echo d)\"",
        ] {
            assert_eq!(places(2312, "bash", text), [""; 0], "{text}");
        }
    }
}
