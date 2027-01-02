use std::collections::HashMap;

use rasp_shell::ast::{ArithmExpr, Assign, WordPart};

use super::tables;
use crate::commands::{Arg, Call};
use crate::found::{Edit, Found};
use crate::script::Script;
use crate::tree::{Id, Node, Role};
use crate::words;

fn name_span(script: &Script<'_>, id: Id, name: &str) -> (usize, usize) {
    let (start, _) = script.span(id);
    (start, start + name.len())
}

fn plain_assign<'a>(script: &Script<'a>, id: Id) -> Option<(&'a Assign, &'a str)> {
    match script.tree.node(id)? {
        Node::Assign(assign) if !assign.naked && assign.index.is_none() => {
            Some((assign, words::assign_name(assign)?))
        }
        _ => None,
    }
}

fn reads_of(script: &Script<'_>, outer: Id, name: &str) -> Vec<Id> {
    script
        .tree
        .inside(outer)
        .filter(|id| {
            matches!(script.tree.node(*id), Some(Node::Part(WordPart::Param(param)))
                if words::param_name(param) == Some(name))
        })
        .filter(|id| {
            !script
                .tree
                .ancestors(*id)
                .take_while(|id| *id != outer)
                .any(|id| matches!(script.tree.node(id), Some(Node::Stmt(_))))
        })
        .collect()
}

pub(super) fn too_late(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls() {
        for id in &call.assigns {
            let Some((_, name)) = plain_assign(script, *id) else {
                continue;
            };
            let others = call.assigns.iter().filter(|other| *other != id).copied();
            let reads: Vec<Id> = others
                .chain(call.words.iter().map(|word| word.id))
                .flat_map(|outer| reads_of(script, outer, name))
                .collect();
            if reads.is_empty() {
                continue;
            }
            found.add(
                2097,
                name_span(script, *id, name),
                format!(
                    "only {} sees this value of {name}, not the rest of this line",
                    call.name
                ),
            );
            for read in reads {
                found.add(
                    2098,
                    script.span(read),
                    format!(
                        "{name} still has its old value here; set it in a command of its own first"
                    ),
                );
            }
        }
    }
}

pub(super) fn same_declaration(script: &Script<'_>, found: &mut Found) {
    let mut reads: Vec<(Id, &str)> = script
        .events()
        .own(script)
        .filter(|event| event.action.reads())
        .map(|event| (event.id, event.name.as_ref()))
        .collect();
    reads.sort_unstable();
    for call in script.own_calls() {
        let sets: Vec<(Id, &str)> = call
            .args()
            .iter()
            .filter_map(|arg| Some((arg.id, plain_assign(script, arg.id)?.1)))
            .collect();
        if call.args().len() < 2 || sets.is_empty() {
            continue;
        }
        let mut last_read: HashMap<&str, Id> = HashMap::new();
        let inside = reads.partition_point(|(id, _)| *id < call.id);
        for (id, name) in reads.get(inside..).unwrap_or_default() {
            if !script.tree.contains(call.id, *id) {
                break;
            }
            _ = last_read.insert(name, *id);
        }
        let args_end = call.args().last().map_or(call.id, |arg| arg.id);
        for (id, name) in sets {
            let is_read_later = last_read.get(name).is_some_and(|read| {
                *read > id
                    && !script.tree.contains(id, *read)
                    && (*read <= args_end || script.tree.contains(args_end, *read))
            });
            if is_read_later {
                found.add(
                    2318,
                    name_span(script, id, name),
                    format!("{name} is read in the same declaration, before it has this value; use two declarations"),
                );
            }
        }
    }
}

const DECLARATIONS: &[&str] = &["export", "local", "declare", "typeset", "readonly", "let"];

pub(super) fn names(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls() {
        if call.is(&["read"]) {
            unread_names(script, call, found);
        } else if call.at == 0 && call.is(&["export", "local", "declare", "typeset", "readonly"]) {
            for arg in call.args() {
                declared_name(script, call, arg, found);
            }
        }
    }
}

fn declared_name(script: &Script<'_>, call: &Call<'_>, arg: &Arg<'_>, found: &mut Found) {
    let text = script.source(arg.id);
    if DECLARATIONS.contains(&text) {
        found.add(
            2316,
            script.span(arg.id),
            format!(
                "{} takes {text} as the name of a variable here; put the command on its own",
                call.name
            ),
        );
    } else if call.is(&["export"])
        && let Some(name) = value_as_name(arg)
    {
        found.add(
            2163,
            script.span(arg.id),
            format!(
                "this exports the variable that {name} names, not {name} itself; leave out the $"
            ),
        );
    }
}

fn value_as_name<'a>(arg: &Arg<'a>) -> Option<&'a str> {
    let word = arg
        .word
        .or_else(|| arg.assign.filter(|assign| assign.naked)?.value.as_ref())?;
    words::only_param(word)
        .filter(|param| param.simple())
        .and_then(words::param_name)
}

fn unread_names(script: &Script<'_>, call: &Call<'_>, found: &mut Found) {
    let parsed = call.parsed();
    let table = parsed.flag(&["a"]).and_then(|flag| flag.value);
    for arg in parsed.operands.iter().copied().chain(table) {
        if let Some(name) = value_as_name(arg).filter(|name| words::is_name(name)) {
            found.add(
                2229,
                script.span(arg.id),
                format!("this reads into the variable that {name} names, not into {name}; leave out the $"),
            );
        }
    }
}

pub(super) fn search_path(script: &Script<'_>, found: &mut Found) {
    for (id, assign) in script.assigns() {
        let is_alone = script.tree.role(id) == Role::Assign
            && script
                .tree
                .parent(id)
                .is_some_and(|command| script.call(command).is_none());
        let is_folder_list = assign.value.as_ref().is_some_and(|word| {
            words::literal(word).is_none_or(|text| {
                text.contains(':') || ["/bin", "/sbin"].iter().any(|folder| text.contains(folder))
            })
        });
        if is_alone
            && !is_folder_list
            && !assign.append
            && assign.array.is_none()
            && let Some((_, "PATH")) = plain_assign(script, id)
        {
            found.add(
                2123,
                name_span(script, id, "PATH"),
                "the shell looks for programs in PATH, and with this value it finds none; use another name",
            );
        }
    }
}

pub(super) fn double_arithmetic(script: &Script<'_>, found: &mut Found) {
    let tables = tables::names(script);
    for (id, assign) in script.assigns() {
        let (Some(ArithmExpr::Word(word)), Role::Assign) = (&assign.index, script.tree.role(id))
        else {
            continue;
        };
        let is_table = words::assign_name(assign).is_some_and(|name| tables.contains(name));
        let [WordPart::Arithm(arithm)] = word.parts.as_slice() else {
            continue;
        };
        if is_table || arithm.bracket {
            continue;
        }
        let part = script
            .tree
            .inside(id)
            .find(|id| matches!(script.tree.node(*id), Some(Node::Part(WordPart::Arithm(_)))));
        if let Some((start, end)) = part.map(|part| script.span(part)) {
            found.fixed(
                2321,
                (start, end),
                "an index is arithmetic already, so it needs no $(( ))",
                vec![
                    Edit::replace((start, start + "$((".len()), ""),
                    Edit::replace((end - "))".len(), end), ""),
                ],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{fixed, places};

    #[test]
    fn a_value_for_one_command_is_not_seen_on_its_line() {
        assert_eq!(places(2097, "bash", "a=1 b=$a c \"${a-d}\""), ["1:1-1:2"]);
        assert_eq!(
            places(2098, "bash", "a=1 b=$a c \"${a-d}\""),
            ["1:7-1:9", "1:13-1:19"]
        );
        for text in ["a=$a b", "a=1 b $(c $a)", "a=1 b >$a", "a=1; b $a"] {
            assert_eq!(places(2097, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_declaration_does_not_see_its_own_values() {
        assert_eq!(
            places(2318, "bash", "f() { local a=1 b=\"${a}x\" c=$(d $b); }"),
            ["1:13-1:14", "1:17-1:18"]
        );
        assert_eq!(places(2318, "bash", "local a=1 b=$((a))"), ["1:7-1:8"]);
        for text in ["local a b=$a", "local a=$a", "local a=1; local b=$a"] {
            assert_eq!(places(2318, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn declarations_and_read_take_names() {
        assert_eq!(places(2316, "bash", "local export a"), ["1:7-1:13"]);
        assert_eq!(places(2316, "bash", "export \"local\" read"), [""; 0]);
        assert_eq!(
            places(2163, "bash", "export $a \"${b}\" ${c?} $d$e $f=1"),
            ["1:8-1:10", "1:11-1:17"]
        );
        assert_eq!(
            places(2229, "bash", "read -r -p $a $b \"$c\" $1 d"),
            ["1:15-1:17", "1:18-1:22"]
        );
        assert_eq!(places(2229, "bash", "read -a $a"), ["1:9-1:11"]);
    }

    #[test]
    fn the_search_path_keeps_its_folders() {
        for text in ["PATH=a", "PATH=", "PATH=/a; b"] {
            assert_eq!(places(2123, "bash", text), ["1:1-1:5"], "{text}");
        }
        for text in [
            "PATH=$a",
            "PATH=a:b",
            "PATH=/a/bin",
            "PATH=/sbin",
            "PATH=a b",
            "export PATH=a",
        ] {
            assert_eq!(places(2123, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn an_index_is_arithmetic() {
        assert_eq!(places(2321, "bash", "a[$((b+1))]=1"), ["1:3-1:11"]);
        assert_eq!(fixed(2321, "bash", "a[$(( b ))]=1"), "a[ b ]=1");
        for text in ["a[$b]=1", "a[$((b))$c]=1", "declare -A a; a[$((b))]=1"] {
            assert_eq!(places(2321, "bash", text), [""; 0], "{text}");
        }
    }
}
