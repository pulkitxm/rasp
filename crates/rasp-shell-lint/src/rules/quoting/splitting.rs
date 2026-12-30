use rasp_shell::ast::{ParamExp, ParamPrefix, SubstForm, WordPart};

use crate::found::{Edit, Found};
use crate::script::Script;
use crate::tree::{Id, Role};
use crate::words;

pub(super) fn params(script: &Script<'_>, found: &mut Found) {
    for (id, param) in script.params() {
        if is_risky(script, id, param) {
            let span = script.span(id);
            let name = script.source(id);
            found.fixed(
                2086,
                span,
                format!("{name} is split at spaces and expanded as a file pattern, unless it is in double quotes"),
                Edit::around(span, "\""),
            );
        }
    }
}

fn is_risky(script: &Script<'_>, id: Id, param: &ParamExp) -> bool {
    if !script.is_split(id)
        || is_left_open(script, id)
        || param.prefix == ParamPrefix::Length
        || param.names.is_some()
        || words::is_all_elements(param)
        || matches!(
            words::param_name(param),
            Some("#" | "?" | "$" | "!" | "-") | None
        )
        || param
            .exp
            .as_ref()
            .is_some_and(|expansion| matches!(expansion.op.text(), "+" | ":+" | "=" | ":="))
    {
        return false;
    }
    let is_known = script
        .flow()
        .and_then(|flow| flow.facts(id))
        .is_some_and(|facts| facts.shape.is_one_word());
    !(is_known && param.simple())
}

fn is_left_open(script: &Script<'_>, id: Id) -> bool {
    let Some(word) = script.enclosing_word(id) else {
        return false;
    };
    match script.tree.role(word) {
        Role::ForItem => true,
        Role::Arg(at) => {
            at == 0
                || script
                    .word_of(word)
                    .is_some_and(|_| script.tree.parent(word).is_none())
        }
        Role::Value => script
            .tree
            .parent(word)
            .is_some_and(|parent| script.tree.role(parent) == Role::Elem),
        _ => false,
    }
}

pub(super) fn substitutions(script: &Script<'_>, found: &mut Found) {
    for (id, part) in script.parts() {
        let WordPart::Cmd(subst) = part else {
            continue;
        };
        if matches!(subst.form, SubstForm::Parens | SubstForm::Backquotes)
            && script.is_split(id)
            && !is_left_open(script, id)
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
        assert_eq!(fixed(2086, "bash", "echo \"a\"$1"), "echo \"a\"\"$1\"");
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
            places(2046, "bash", "x=$(a); for i in $(a); do :; done"),
            [""; 0]
        );
    }
}
