use rasp_shell::Token;
use rasp_shell::ast::{ArithmExpr, ParamExp, ParamPrefix, WordPart};

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role};
use crate::words;

fn joins_all(param: &ParamExp) -> bool {
    param.prefix == ParamPrefix::None
        && (words::param_name(param) == Some("*")
            || matches!(&param.index, Some(ArithmExpr::Word(index))
                if words::literal(index).as_deref() == Some("*")))
}

fn gives_all(param: &ParamExp) -> bool {
    param.prefix != ParamPrefix::Length && words::is_every_element(param)
}

fn gives_only_if_set(param: &ParamExp) -> bool {
    param
        .exp
        .as_ref()
        .is_some_and(|expansion| matches!(expansion.op, Token::Plus | Token::ColPlus))
}

fn is_array_element(script: &Script<'_>, word: Id) -> bool {
    script.tree.role(word) == Role::Value
        && script
            .tree
            .parent(word)
            .is_some_and(|parent| script.tree.role(parent) == Role::Elem)
}

pub(super) fn unquoted(script: &Script<'_>, found: &mut Found) {
    for (id, param) in script.params() {
        if script.tree.role(id) != Role::Part || !script.is_split(id) {
            continue;
        }
        let Some(word) = script.enclosing_word(id) else {
            continue;
        };
        if is_array_element(script, word) {
            continue;
        }
        let is_alone = script
            .word_of(word)
            .is_some_and(|word| word.parts.len() == 1);
        if gives_all(param) && !gives_only_if_set(param) {
            found.add(
                2068,
                script.span(id),
                "each of these values is split again at spaces and expanded as a file pattern: put it in double quotes",
            );
        } else if joins_all(param) && is_alone {
            found.add(
                2048,
                script.span(id),
                "values with spaces fall apart here: \"$@\" (or \"${array[@]}\") keeps each one whole",
            );
        }
    }
}

fn every_in(script: &Script<'_>, word: Id) -> Option<Id> {
    pieces(script, word)
        .into_iter()
        .find(|id| is_every(script, *id))
}

fn is_every(script: &Script<'_>, id: Id) -> bool {
    matches!(script.tree.node(id), Some(Node::Part(WordPart::Param(param))) if gives_all(param))
}

fn pieces(script: &Script<'_>, word: Id) -> Vec<Id> {
    let mut pieces = Vec::new();
    for part in script.tree.children(word) {
        if matches!(
            script.tree.node(part),
            Some(Node::Part(WordPart::Double(_)))
        ) {
            pieces.extend(script.tree.children(part));
        } else {
            pieces.push(part);
        }
    }
    pieces
}

pub(super) fn joined_with_text(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        if !matches!(
            script.tree.role(id),
            Role::Arg(_) | Role::DeclArg(_) | Role::Target
        ) || words::has_braces(word)
        {
            continue;
        }
        let pieces = pieces(script, id);
        if pieces.len() < 2 {
            continue;
        }
        let every = pieces.into_iter().find(|id| {
            matches!(script.tree.node(*id), Some(Node::Part(WordPart::Param(param)))
                if gives_all(param) && !gives_only_if_set(param))
        });
        if let Some(every) = every {
            found.add(
                2145,
                script.span(every),
                "this is a list of values, but the text next to it sticks to the first or last one only: use * to join them, or a word of its own",
            );
        }
    }
}

pub(super) fn assigned(script: &Script<'_>, found: &mut Found) {
    for (id, _) in script.words() {
        let is_value = script.tree.role(id) == Role::Value
            && script
                .tree
                .parent(id)
                .is_some_and(|parent| matches!(script.tree.node(parent), Some(Node::Assign(assign)) if !assign.naked));
        if is_value && every_in(script, id).is_some() {
            found.add(
                2124,
                script.span(id),
                "a string cannot hold a list of values: use an array, or * to join them",
            );
        }
    }
}

const COMPARES: &[&str] = &[
    "=", "==", "!=", "<", ">", "=~", "-eq", "-ne", "-lt", "-le", "-gt", "-ge", "-nt", "-ot", "-ef",
];

pub(super) fn tested(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["["]) {
        let args = call.args();
        let is_operator = |at: usize| {
            args.get(at)
                .and_then(|arg| arg.literal.as_deref())
                .is_some_and(|text| COMPARES.contains(&text))
        };
        for (at, arg) in args.iter().enumerate() {
            let follows_flag = at
                .checked_sub(1)
                .and_then(|at| args.get(at))
                .is_some_and(|flag| {
                    flag.literal.as_deref().is_some_and(|text| {
                        text.len() == 2 && text.starts_with('-') && !matches!(text, "-a" | "-o")
                    })
                });
            let is_compared =
                is_operator(at + 1) || at.checked_sub(1).is_some_and(is_operator) || follows_flag;
            if is_compared && every_in(script, arg.id).is_some() {
                found.add(
                    2198,
                    script.span(arg.id),
                    "[ takes one value here and this is a list: go through it in a loop, or join it with *",
                );
            }
        }
    }
    for (id, _) in script.words() {
        if script.tree.role(id) == Role::TestWord && every_in(script, id).is_some() {
            found.add(
                2199,
                script.span(id),
                "[[ joins a list of values without a word: go through it in a loop, or join it with *",
            );
        }
    }
}

pub(super) fn evaluated(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["eval"]) {
        for arg in call.args() {
            if let Some(every) = every_in(script, arg.id) {
                found.add(
                    2294,
                    script.span(every),
                    "eval joins these values and splits them again: run \"$@\" without eval, or use * if that is wanted",
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn all_values_need_quotes() {
        assert_eq!(
            places(2068, "bash", "a $@ \"$@\" ${b[@]} ${1+$@} ${#@}; x=($@)"),
            ["1:3-1:5", "1:11-1:18"]
        );
        assert_eq!(
            places(
                2048,
                "bash",
                "a $* \"$*\" ${b[*]} x$*; for i in $*; do :; done"
            ),
            ["1:3-1:5", "1:11-1:18", "1:33-1:35"]
        );
    }

    #[test]
    fn a_list_does_not_mix_with_text() {
        assert_eq!(
            places(2145, "bash", "a \"b $@\" \"$@\" x$@"),
            ["1:6-1:8", "1:16-1:18"]
        );
        assert_eq!(
            places(2145, "bash", "x=\"b $@\"; x=(\"b $@\"); a \"b $*\""),
            [""; 0]
        );
    }

    #[test]
    fn a_string_holds_no_list() {
        assert_eq!(
            places(
                2124,
                "bash",
                "x=$@; x=\"a ${b[@]}\"; x=(\"$@\"); x=$*; export y=\"$@\""
            ),
            ["1:3-1:5", "1:9-1:20", "1:47-1:51"]
        );
    }

    #[test]
    fn a_test_takes_one_value() {
        assert_eq!(
            places(2198, "bash", "[ -z \"$@\" ]; [ \"$@\" ]; [ a = \"$@\" ]"),
            ["1:6-1:10", "1:30-1:34"]
        );
        assert_eq!(
            places(2199, "bash", "[[ $@ ]]; [[ a = \"${b[@]}\" ]]; [[ $* ]]"),
            ["1:4-1:6", "1:18-1:27"]
        );
    }

    #[test]
    fn eval_joins_a_list() {
        assert_eq!(
            places(2294, "bash", "eval \"$@\"; eval \"$*\"; a \"$@\""),
            ["1:7-1:9"]
        );
    }
}
