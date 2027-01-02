use rasp_shell::ast::{ArithmExpr, Command, ParamExp, ParamPrefix, WordPart};

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role};
use crate::words;

pub(super) fn dollars(script: &Script<'_>, found: &mut Found) {
    for (id, param) in script.params() {
        if is_plain(script, id, param) && needs_no_dollar(script, id) {
            found.add(
                2004,
                script.span(id),
                "a name stands for its value here, $ and ${ } are not needed",
            );
        }
    }
}

fn is_plain(script: &Script<'_>, id: Id, param: &ParamExp) -> bool {
    let changes = param.prefix != ParamPrefix::None
        || param.slice.is_some()
        || param.repl.is_some()
        || param.exp.is_some()
        || param.names.is_some()
        || param.nested.is_some();
    let source = script.source(id);
    let is_name_only = |name: &str| param.short || source.len() == name.len() + 3;
    let index_is_plain = param.index.is_none()
        || (!param.short
            && !source.get(2..).unwrap_or_default().contains([
                '/', '.', ':', '#', '%', '?', '*', '@', '$', '-', '!', '+', '=', '^', ',',
            ]));
    param.dollar.is_valid()
        && words::param_name(param).is_some_and(|name| {
            words::is_name(name) && (param.index.is_some() || is_name_only(name))
        })
        && !changes
        && index_is_plain
}

fn needs_no_dollar(script: &Script<'_>, id: Id) -> bool {
    let tree = &script.tree;
    let Some(word) = tree.parent(id) else {
        return false;
    };
    let is_whole = matches!(tree.node(word), Some(Node::Word(word)) if word.parts.len() == 1);
    let Some(mut at) = tree.parent(word).filter(|_| is_whole) else {
        return false;
    };
    while let Some(Node::Arithm(_)) = tree.node(at) {
        match tree.role(at) {
            Role::Index => {
                return tree
                    .parent(at)
                    .is_some_and(|parent| !is_table(script, parent));
            }
            Role::ParamIndex => {
                let Some(param) = tree.parent(at) else {
                    return false;
                };
                if !is_name_in_arithmetic(script, param) || has_table_name(script, param) {
                    return false;
                }
                let around = tree.parent(param).and_then(|word| tree.parent(word));
                let Some(around) = around else {
                    return false;
                };
                at = around;
            }
            Role::Arithm | Role::Left | Role::Right => {
                let Some(parent) = tree.parent(at) else {
                    return false;
                };
                match tree.node(parent) {
                    Some(Node::Part(WordPart::Arithm(expansion))) => {
                        return !expansion.bracket || is_assigned(script, parent);
                    }
                    Some(Node::Command(command)) => {
                        return !matches!(command, Command::Let(_));
                    }
                    _ => at = parent,
                }
            }
            _ => return false,
        }
    }
    false
}

fn is_assigned(script: &Script<'_>, part: Id) -> bool {
    script
        .tree
        .ancestors(part)
        .find_map(|id| match script.tree.node(id) {
            Some(Node::Assign(_)) => Some(true),
            Some(Node::Command(_)) => Some(false),
            _ => None,
        })
        .unwrap_or_default()
}

fn is_name_in_arithmetic(script: &Script<'_>, part: Id) -> bool {
    matches!(script.tree.node(part), Some(Node::Part(WordPart::Param(param))) if param.naked_index())
}

fn has_table_name(script: &Script<'_>, part: Id) -> bool {
    matches!(script.tree.node(part), Some(Node::Part(WordPart::Param(param)))
        if words::param_name(param).is_some_and(|name| is_table_name(script, name)))
}

fn is_table(script: &Script<'_>, holder: Id) -> bool {
    script
        .tree
        .with_ancestors(holder)
        .find_map(|id| match script.tree.node(id) {
            Some(Node::Assign(assign)) => {
                Some(words::assign_name(assign).is_some_and(|name| is_table_name(script, name)))
            }
            _ => None,
        })
        .unwrap_or_default()
}

fn is_table_name(script: &Script<'_>, name: &str) -> bool {
    script
        .events()
        .all
        .iter()
        .any(|event| event.attributes.table && event.name == name)
}

pub(super) fn parentheses(script: &Script<'_>, found: &mut Found) {
    for id in script.tree.ids() {
        let Some(Node::Arithm(ArithmExpr::Paren(group))) = script.tree.node(id) else {
            continue;
        };
        let is_in_expansion = script
            .tree
            .with_ancestors(id)
            .take_while(|id| matches!(script.tree.node(*id), Some(Node::Arithm(_))))
            .any(|id| {
                matches!(
                    script.tree.role(id),
                    Role::ParamIndex | Role::SliceOffset | Role::SliceLength
                )
            });
        if matches!(group.x, ArithmExpr::Paren(_))
            && !is_in_expansion
            && let Some(inner) = script.tree.children(id).next()
        {
            found.add(
                2322,
                script.span(inner),
                "one pair of these parentheses is enough",
            );
        }
        let is_whole = match script.tree.role(id) {
            Role::Index => true,
            Role::Arithm => script.tree.parent(id).is_some_and(|parent| {
                matches!(
                    script.tree.node(parent),
                    Some(Node::Part(WordPart::Arithm(_)) | Node::Command(Command::Arithm(_)))
                )
            }),
            _ => false,
        };
        if is_whole {
            found.add(
                2323,
                script.span(id),
                "parentheses around the whole calculation change nothing",
            );
        }
    }
}

pub(super) fn old_brackets(script: &Script<'_>, found: &mut Found) {
    for (id, part) in script.parts() {
        if matches!(part, WordPart::Arithm(expansion) if expansion.bracket) {
            found.add(2007, script.span(id), "write $((..)) in place of $[..]");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_name_needs_no_dollar_in_arithmetic() {
        for (text, places_of) in [
            ("echo $(($a+${b}))", vec!["1:9-1:11", "1:12-1:16"]),
            ("(( ($a) + b[$i] ))", vec!["1:5-1:7", "1:13-1:15"]),
            ("for ((i=$a;;)); do b; done", vec!["1:9-1:11"]),
            ("a[$i+1]=1; a=([$i]=1)", vec!["1:3-1:5", "1:16-1:18"]),
            ("echo $((${a[1]}))", vec!["1:9-1:16"]),
            ("echo ${a:$((${b}))}", vec!["1:13-1:17"]),
            ("b=$[$a+1]; echo $[$a]", vec!["1:5-1:7"]),
        ] {
            assert_eq!(places(2004, "bash", text), places_of, "{text}");
        }
        for text in [
            "echo $(($1 + $# + $? + ${a-1} + ${#a} + $a$b + 10#$a))",
            "echo $((${a[$i]} + \"$a\"))",
            "echo $((${#a:-0}))",
            "echo ${a[$i]} ${a:$b}; let a=$b; [[ $a -eq $b ]]",
            "declare -A a; a[$i]=1; ((a[$i]++)); a=([$i]=1)",
        ] {
            assert_eq!(places(2004, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn parentheses_around_everything_change_nothing() {
        let text = "(( (i + 1) )); a[((i))]=1; b $(( (i) )) $(( (i + 1) * 2 )); (( x = (1) ))";
        assert_eq!(
            places(2323, "bash", text),
            ["1:4-1:11", "1:18-1:23", "1:34-1:37"]
        );
        assert_eq!(places(2322, "bash", text), ["1:19-1:22"]);
        assert_eq!(places(2322, "bash", "a ${b[((1))]} ${@:((1))}"), [""; 0]);
    }

    #[test]
    fn old_brackets_are_reported() {
        assert_eq!(places(2007, "bash", "echo $[a+1] $((a))"), ["1:6-1:12"]);
    }
}
