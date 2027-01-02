use rasp_shell::Token;
use rasp_shell::ast::{ParamExp, ParamPrefix, SubstForm, WordPart};

use super::names::names_variable;
use crate::found::{Edit, Found};
use crate::script::Script;
use crate::tree::{Id, Role};
use crate::words;

pub(super) fn params(script: &Script<'_>, found: &mut Found) {
    for (id, param) in script.params() {
        if !is_open(script, id, param) {
            continue;
        }
        let span = script.span(id);
        if is_known(script, id) {
            found.fixed(
                2248,
                span,
                "this value is safe now, and double quotes keep it safe when it changes",
                Edit::around(span, "\""),
            );
        } else {
            let name = script.source(id);
            if sets_default(param) && is_given_to_colon(script, id) {
                found.add(
                    2223,
                    span,
                    format!("{name} is expanded as a file pattern after it is set, which can read many files, unless it is in double quotes"),
                );
                continue;
            }
            found.fixed(
                2086,
                span,
                format!("{name} is split at spaces and expanded as a file pattern, unless it is in double quotes"),
                Edit::around(span, "\""),
            );
        }
    }
}

fn is_open(script: &Script<'_>, id: Id, param: &ParamExp) -> bool {
    script.is_split(id)
        && !(is_left_open(script, id)
            || is_set(script, id)
            || param.prefix == ParamPrefix::Length
            || param.names.is_some()
            || words::is_every_element(param)
            || matches!(
                words::param_name(param),
                Some("#" | "?" | "$" | "!" | "-") | None
            )
            || param
                .exp
                .as_ref()
                .is_some_and(|expansion| matches!(expansion.op, Token::Plus | Token::ColPlus)))
}

fn is_set(script: &Script<'_>, id: Id) -> bool {
    script.enclosing_word(id).is_some_and(|word| {
        script.tree.role(word) == Role::Arg(0)
            && script
                .word_of(word)
                .is_some_and(|word| names_variable(word).is_some())
    })
}

fn is_known(script: &Script<'_>, id: Id) -> bool {
    script
        .flow()
        .and_then(|flow| flow.facts(id))
        .is_some_and(|facts| facts.shape.is_one_word())
}

fn sets_default(param: &ParamExp) -> bool {
    param.index.is_none()
        && param
            .exp
            .as_ref()
            .is_some_and(|expansion| matches!(expansion.op, Token::Assgn | Token::ColAssgn))
}

fn is_given_to_colon(script: &Script<'_>, id: Id) -> bool {
    script
        .enclosing_word(id)
        .filter(|word| matches!(script.tree.role(*word), Role::Arg(_)))
        .and_then(|word| script.call(script.tree.parent(word)?))
        .is_some_and(|call| call.is(&[":"]))
}

fn names_command(script: &Script<'_>, word: Id) -> bool {
    script
        .tree
        .parent(word)
        .and_then(|command| script.call(command))
        .and_then(|call| call.words.get(call.at))
        .is_some_and(|name| name.id == word)
}

fn is_left_open(script: &Script<'_>, id: Id) -> bool {
    let Some(word) = script.enclosing_word(id) else {
        return false;
    };
    match script.tree.role(word) {
        Role::ForItem => true,
        Role::Arg(_) if names_command(script, word) => script
            .word_of(word)
            .is_some_and(|word| word.parts.len() == 1),
        Role::Value => script
            .tree
            .parent(word)
            .is_some_and(|parent| script.tree.role(parent) == Role::Elem),
        _ => false,
    }
}

fn lists_numbers(script: &Script<'_>, subst: Id) -> bool {
    let mut stmts = script.tree.children(subst);
    matches!((stmts.next(), stmts.next()), (Some(stmt), None)
        if !script.is_negated(stmt) && script.call_of(stmt).is_some_and(|call| call.is(&["seq", "pgrep"])))
}

pub(super) fn substitutions(script: &Script<'_>, found: &mut Found) {
    for (id, part) in script.parts() {
        let WordPart::Cmd(subst) = part else {
            continue;
        };
        if matches!(subst.form, SubstForm::Parens | SubstForm::Backquotes)
            && !subst.stmts.is_empty()
            && script.is_split(id)
            && !is_left_open(script, id)
            && !lists_numbers(script, id)
        {
            found.add(
                2046,
                script.span(id),
                "the output of this command is split at spaces and expanded as a file pattern, unless it is in double quotes",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{fixed, places};

    #[test]
    fn a_value_with_spaces_needs_quotes() {
        assert_eq!(
            places(2086, "bash", "echo $1 a${b}c"),
            ["1:6-1:8", "1:10-1:14"]
        );
        assert_eq!(places(2086, "bash", "echo \"$1\" $# $((a)) ${#a}"), [""; 0]);
        assert_eq!(
            places(2086, "bash", "a=5; echo $a; x=$1; [[ $1 ]]"),
            [""; 0]
        );
        assert_eq!(
            places(2086, "bash", "cat <$1 <<<$1"),
            ["1:6-1:8", "1:12-1:14"]
        );
        assert_eq!(
            places(2086, "bash", "$1 a; b=($1); for x in $1; do :; done"),
            [""; 0]
        );
        assert_eq!(places(2086, "bash", "$1/a b; $1 $EUID"), ["1:1-1:3"]);
        assert_eq!(places(2086, "bash", "echo ${a=1}; : ${b:=1}"), ["1:6-1:12"]);
        assert_eq!(
            places(2223, "bash", "echo ${a=1}; : ${b:=1}"),
            ["1:16-1:23"]
        );
        assert_eq!(
            places(2086, "bash", "exec $1 a; command $1 $*"),
            ["1:23-1:25"]
        );
        assert_eq!(
            places(
                2086,
                "bash",
                "x=; a && x=-b; echo $x; y=; echo $y; z=1; echo ${z%0}"
            ),
            ["1:34-1:36"]
        );
        assert_eq!(fixed(2086, "bash", "echo \"a\"$1"), "echo \"a\"\"$1\"");
    }

    #[test]
    fn a_safe_value_may_have_quotes() {
        assert_eq!(
            places(2248, "bash", "a=5; b $a \"$a\"; c=$a; d $1"),
            ["1:8-1:10"]
        );
    }

    #[test]
    fn only_sh_splits_the_values_of_export() {
        for (shell, count) in [
            ("sh", 1),
            ("dash", 0),
            ("bash", 0),
            ("ksh", 0),
            ("busybox", 0),
        ] {
            assert_eq!(places(2086, shell, "export x=$1").len(), count, "{shell}");
        }
    }

    #[test]
    fn the_output_of_a_command_needs_quotes() {
        assert_eq!(
            places(2046, "bash", "echo $(a) `b` \"$(c)\""),
            ["1:6-1:10", "1:11-1:14"]
        );
        assert_eq!(
            places(
                2046,
                "bash",
                "x=$(a); for i in $(a); do :; done; run $(a); a $(seq 5)"
            ),
            [""; 0]
        );
    }
}
