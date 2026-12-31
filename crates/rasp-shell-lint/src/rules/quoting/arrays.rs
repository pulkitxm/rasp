use std::collections::BTreeSet;

use rasp_shell::Token;
use rasp_shell::ast::{ParamExp, ParamPrefix, TestExpr, Word, WordPart};

use crate::Dialect;
use crate::events::{Action, Event, Value};
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role};
use crate::words;

pub(super) fn split_elements(script: &Script<'_>, found: &mut Found) {
    for (id, part) in script.parts() {
        let Some(word) = script
            .tree
            .parent(id)
            .filter(|_| script.tree.role(id) == Role::Part)
        else {
            continue;
        };
        if !is_element(script, word) || is_in_braces(script, word, id) {
            continue;
        }
        match part {
            WordPart::Param(param) if may_split(param) => found.add(
                2206,
                script.span(id),
                "this value is split into elements at spaces and expanded as a file pattern: quote it, or read the elements with mapfile or read -a",
            ),
            WordPart::Cmd(_) => found.add(
                2207,
                script.span(id),
                "this output is split into elements at spaces and expanded as a file pattern: read the elements with mapfile or read -a",
            ),
            _ => {}
        }
    }
}

fn is_element(script: &Script<'_>, word: Id) -> bool {
    script.tree.role(word) == Role::Value
        && script.tree.parent(word).is_some_and(|parent| {
            matches!(script.tree.node(parent), Some(Node::Elem(elem)) if elem.index.is_none())
        })
}

fn may_split(param: &ParamExp) -> bool {
    param.prefix != ParamPrefix::Length
        && !param
            .exp
            .as_ref()
            .is_some_and(|expansion| matches!(expansion.op, Token::Plus | Token::ColPlus))
        && !matches!(words::param_name(param), Some("#" | "?" | "$" | "!" | "-"))
}

fn is_in_braces(script: &Script<'_>, word: Id, id: Id) -> bool {
    let Some(word) = script.word_of(word).filter(|word| words::has_braces(word)) else {
        return false;
    };
    let mut open = 0_i32;
    let at = script.span(id).0;
    let before = word
        .parts
        .iter()
        .take_while(|part| crate::tree::offset(part.pos()) < at);
    for part in before {
        if let WordPart::Lit(lit) = part {
            for letter in lit.value.chars() {
                match letter {
                    '{' => open += 1,
                    '}' => open -= 1,
                    _ => {}
                }
            }
        }
    }
    open > 0
}

const KEPT_BY_BASH: &[&str] = &[
    "BASH_ALIASES",
    "BASH_ARGC",
    "BASH_ARGV",
    "BASH_CMDS",
    "BASH_LINENO",
    "BASH_REMATCH",
    "BASH_SOURCE",
    "BASH_VERSINFO",
    "COMPREPLY",
    "COMP_WORDS",
    "COPROC",
    "DIRSTACK",
    "FUNCNAME",
    "GROUPS",
    "MAPFILE",
    "PIPESTATUS",
];

pub(super) fn without_index(script: &Script<'_>, found: &mut Found) {
    let mut arrays = BTreeSet::new();
    if script.dialect == Dialect::Bash {
        arrays.extend(KEPT_BY_BASH.iter().map(|name| (*name).to_owned()));
    }
    for event in &script.events().all {
        if event.prefix {
            continue;
        }
        let name = event.name.as_ref();
        let is_own = script.tree.file_of(event.id) == 0;
        match effect(script, event) {
            Effect::Becomes => _ = arrays.insert(name.to_owned()),
            Effect::Stops => _ = arrays.remove(name),
            Effect::Uses if is_own && arrays.contains(name) => found.add(
                2128,
                script.span(event.id),
                format!("{name} is an array and this gives its first element only"),
            ),
            Effect::Sets if is_own && arrays.contains(name) => found.add(
                2178,
                event.span,
                format!("{name} was an array, and this sets its first element only"),
            ),
            Effect::Extends if is_own && arrays.contains(name) => found.add(
                2179,
                event.span,
                format!("this extends the first element of the array {name}: write {name}+=(...) to add one"),
            ),
            _ => {}
        }
        if event.action.reads() && is_tested_for_length(script, event.id) {
            _ = arrays.remove(name);
        }
    }
}

enum Effect {
    Becomes,
    Stops,
    Uses,
    Sets,
    Extends,
    Nothing,
}

fn effect(script: &Script<'_>, event: &Event<'_>) -> Effect {
    let is_table = event.attributes.array || event.attributes.table;
    let assign = match script.tree.node(event.id) {
        Some(Node::Assign(assign)) => Some(assign),
        _ => None,
    };
    match event.action {
        Action::Write {
            value: Value::Array(_),
            ..
        } => Effect::Becomes,
        Action::Write { append, .. } if assign.is_some() => {
            if is_table {
                Effect::Becomes
            } else if append {
                Effect::Extends
            } else {
                Effect::Sets
            }
        }
        Action::Element { .. } if assign.is_some() => Effect::Becomes,
        Action::Declare if script.tree.role(event.id) == Role::Index => Effect::Nothing,
        Action::Declare => {
            let names = event
                .command
                .and_then(|command| script.call(command))
                .is_some_and(|call| call.is(&["declare", "typeset"]));
            if is_table && names {
                Effect::Becomes
            } else if event.attributes.function || names && prints(script, event) {
                Effect::Nothing
            } else {
                Effect::Stops
            }
        }
        Action::Write { .. } => Effect::Stops,
        Action::ReadIfSet if !is_param(script, event.id) => Effect::Stops,
        Action::Read if is_whole(script, event.id) => Effect::Uses,
        _ => Effect::Nothing,
    }
}

fn prints(script: &Script<'_>, event: &Event<'_>) -> bool {
    event
        .command
        .and_then(|command| script.call(command))
        .is_some_and(|call| call.args().iter().any(|arg| arg.is("-p")))
}

fn is_param(script: &Script<'_>, id: Id) -> bool {
    matches!(script.tree.node(id), Some(Node::Part(WordPart::Param(_))))
}

fn is_whole(script: &Script<'_>, id: Id) -> bool {
    matches!(script.tree.node(id), Some(Node::Part(WordPart::Param(param))) if param.simple())
}

fn is_tested_for_length(script: &Script<'_>, id: Id) -> bool {
    if !is_param(script, id) {
        return false;
    }
    let Some(word) = script.enclosing_word(id) else {
        return false;
    };
    let Some(parent) = script.tree.parent(word) else {
        return false;
    };
    if let Some(test) = script.tree.parent(parent)
        && let Some(Node::Test(TestExpr::Unary(test))) = script.tree.node(test)
    {
        return matches!(test.op, Token::TsEmpStr | Token::TsNempStr);
    }
    script.call(parent).is_some_and(|call| {
        call.is(&["[", "test"])
            && call.args().windows(2).any(|pair| {
                matches!(pair, [op, value] if value.id == word && (op.is("-z") || op.is("-n")))
            })
    })
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn elements_are_split_without_quotes() {
        assert_eq!(
            places(2206, "bash", "a=($b \"$c\" [1]=$d ${#e} x{$f,g} $h$1)"),
            ["1:4-1:6", "1:33-1:35", "1:35-1:37"]
        );
        assert_eq!(
            places(2207, "bash", "a=($(b) \"$(c)\" `d`); e=$(f)"),
            ["1:4-1:8", "1:16-1:19"]
        );
    }

    #[test]
    fn an_array_without_an_index_is_its_first_element() {
        assert_eq!(
            places(
                2128,
                "bash",
                "echo $a; a=(1); echo $a \"${a}\" ${a[0]} ${a:-1}; b=$PIPESTATUS"
            ),
            ["1:22-1:24", "1:26-1:30", "1:52-1:63"]
        );
        assert_eq!(places(2128, "sh", "b=$PIPESTATUS"), [""; 0]);
        for text in [
            "a=(1); read a; echo $a",
            "a=(1); f() { local a; echo $a; }",
            "a=(1); [ -z \"${a[*]}\" ]; echo $a",
            "a=(1) b; echo $a",
        ] {
            assert_eq!(places(2128, "bash", text), [""; 0], "{text}");
        }
        assert_eq!(
            places(2128, "bash", "read -a a; echo $a; declare -A b; echo $b").len(),
            2
        );
    }

    #[test]
    fn an_array_is_not_set_with_a_string() {
        assert_eq!(
            places(2178, "bash", "a=5; a=(1); a=5; a=(2); export a=6; a[1]=7"),
            ["1:13-1:14", "1:32-1:33"]
        );
        assert_eq!(places(2179, "bash", "a=(1); a+=5; a+=(6)"), ["1:8-1:9"]);
    }
}
