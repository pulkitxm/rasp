use std::collections::{HashMap, HashSet};

use rasp_shell::Token;
use rasp_shell::ast::Command;

use crate::commands::Call;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Role};
use crate::words;

pub(super) fn never_given(script: &Script<'_>, found: &mut Found) {
    let mut by_name: HashMap<&str, Vec<&Call<'_>>> = HashMap::new();
    for call in &script.calls {
        if let Some(name) = call.words.first().and_then(|word| word.literal.as_deref()) {
            by_name.entry(name).or_default().push(call);
        }
    }
    let readers = reading_arguments(script);
    let setters = setting_arguments(script);
    for (id, command) in script.commands() {
        let Command::Func(func) = command else {
            continue;
        };
        let Some(body) = script.tree.children(id).next() else {
            continue;
        };
        let Some(name) = func.names.first().map(words::name) else {
            continue;
        };
        let calls = by_name.get(name).map_or(&[][..], Vec::as_slice);
        if calls.is_empty()
            || calls.iter().any(|call| call.words.len() > 1)
            || !readers.contains(&body)
            || setters.contains(&body)
        {
            continue;
        }
        found.add(
            2120,
            script.span(id),
            format!("{name} reads its arguments, but every call in this script passes none"),
        );
        let is_accepted = script
            .directives
            .iter()
            .any(|directive| directive.disables(2120) && directive.covers(script.span(id).0));
        for call in calls.iter().filter(|_| !is_accepted) {
            if script.tree.file_of(call.id) == 0 {
                found.add(
                    2119,
                    super::folders::span_of(script, call),
                    format!("{name} reads its arguments and gets none here; {name} \"$@\" hands on those of the script"),
                );
            }
        }
    }
}

fn reading_arguments(script: &Script<'_>) -> HashSet<Id> {
    let reads = script.params().filter(|(_, param)| {
        words::param_name(param).is_some_and(|name| {
            matches!(name, "@" | "*" | "#")
                || name != "0" && name.bytes().all(|byte| byte.is_ascii_digit())
        }) && param.exp.as_ref().is_none_or(|expansion| {
            !matches!(
                expansion.op,
                Token::Plus
                    | Token::ColPlus
                    | Token::Minus
                    | Token::ColMinus
                    | Token::Quest
                    | Token::ColQuest
                    | Token::Assgn
                    | Token::ColAssgn
            )
        })
    });
    reads
        .filter_map(|(id, _)| script.function_around(id))
        .collect()
}

fn setting_arguments(script: &Script<'_>) -> HashSet<Id> {
    let sets = script.named(&["set"]).filter(|call| {
        call.args()
            .iter()
            .any(|arg| arg.is("--") || !arg.starts_with("-") && !arg.starts_with("+"))
    });
    sets.filter_map(|call| script.function_around(call.id))
        .collect()
}

pub(super) fn same_value(script: &Script<'_>, found: &mut Found) {
    for (id, assign) in script.assigns() {
        let is_alone = script.tree.role(id) == Role::Assign
            && script
                .tree
                .parent(id)
                .is_some_and(|command| script.call(command).is_none());
        if !is_alone || assign.append || assign.index.is_some() {
            continue;
        }
        let (Some(lit), Some(param)) = (
            assign.name.as_ref(),
            assign.value.as_ref().and_then(words::only_param),
        ) else {
            continue;
        };
        let name = words::name(lit);
        if param.simple() && words::param_name(param) == Some(name) {
            found.add(
                2269,
                (crate::tree::offset(lit.pos), crate::tree::offset(lit.end)),
                format!("{name} gets the value that it has already"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_function_that_reads_arguments_gets_some() {
        let text = "f() { echo $1; }\nf; f >x";
        assert_eq!(places(2120, "bash", text), ["1:1-1:17"]);
        assert_eq!(places(2119, "bash", text), ["2:1-2:2", "2:4-2:8"]);
        for text in [
            "f() { echo $1; }; f; f a",
            "f() { echo $1; }",
            "f() { echo ${1-}; }; f",
            "f() { set -- a; echo $1; }; f",
            "f() { shift; }; f",
        ] {
            assert_eq!(places(2120, "bash", text), [""; 0], "{text}");
        }
        let text = "# shellcheck disable=SC2120\nf() { echo $1; }\nf";
        assert_eq!(places(2119, "bash", text), [""; 0]);
    }

    #[test]
    fn a_variable_set_to_itself_is_named() {
        assert_eq!(
            places(
                2269,
                "bash",
                "a=$a; b=\"${b}\" c=$c; d=$d e; export f=$f; g=${g%h}"
            ),
            ["1:1-1:2", "1:7-1:8", "1:16-1:17"]
        );
    }
}
