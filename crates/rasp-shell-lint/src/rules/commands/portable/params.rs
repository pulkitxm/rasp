use std::collections::HashSet;

use rasp_shell::Token;
use rasp_shell::ast::{ParamExp, ParamPrefix, TestExpr, WordPart};

use super::Notes;
use crate::events::Action;
use crate::found::Found;
use crate::script::Script;
use crate::tree::Node;
use crate::words;

pub(super) fn expansions(script: &Script<'_>, found: &mut Found) {
    let Some(mut notes) = Notes::of(script, found) else {
        return;
    };
    for (id, param) in script.params() {
        let span = script.span(id);
        if param.short {
            continue;
        }
        if param.prefix == ParamPrefix::Excl {
            notes.add(3053, span, "the indirect expansion ${!...}");
            if param.names.is_some() {
                notes.add(3056, span, "the list of variables ${!name*}");
            } else if param.index.is_some() && is_whole(param) && is_every(param) {
                notes.add(3055, span, "the list of array keys ${!name[@]}");
            }
            continue;
        }
        let is_all = matches!(words::param_name(param), Some("@" | "*"));
        if param.prefix == ParamPrefix::Length {
            if is_all {
                notes.unless_busybox(3058, span, "the length of $@ or $*");
            }
        } else if param.repl.is_some() {
            notes.unless_busybox(3060, span, "the replacement ${name/from/to}");
        } else if param.slice.is_some() {
            if param.index.is_none() {
                notes.unless_busybox(3057, span, "the part ${name:start:length}");
            }
        } else if let Some(expansion) = &param.exp {
            match expansion.op {
                Token::Caret | Token::DblCaret | Token::Comma | Token::DblComma => {
                    notes.add(3059, span, "the change of case ${name^} or ${name,}");
                }
                Token::Perc | Token::DblPerc | Token::Hash | Token::DblHash if is_all => {
                    notes.unless_busybox(3058, span, "removing a part of $@ or $*");
                }
                _ => {}
            }
        } else if param.index.is_some() {
            notes.add(3054, span, "an array element ${name[...]}");
        }
    }
}

const fn is_whole(param: &ParamExp) -> bool {
    param.slice.is_none() && param.repl.is_none() && param.exp.is_none()
}

fn is_every(param: &ParamExp) -> bool {
    use rasp_shell::ast::ArithmExpr;
    matches!(&param.index, Some(ArithmExpr::Word(word))
        if matches!(words::literal(word).as_deref(), Some("@" | "*")))
}

const COMPUTED: &[&str] = &[
    "EPOCHREALTIME",
    "EPOCHSECONDS",
    "RANDOM",
    "SECONDS",
    "SRANDOM",
];

const SET_BY_BASH: &[&str] = &[
    "BASH",
    "BASHOPTS",
    "BASHPID",
    "BASH_ALIASES",
    "BASH_ARGC",
    "BASH_ARGV",
    "BASH_ARGV0",
    "BASH_CMDS",
    "BASH_COMMAND",
    "BASH_EXECUTION_STRING",
    "BASH_LINENO",
    "BASH_LOADABLES_PATH",
    "BASH_REMATCH",
    "BASH_SOURCE",
    "BASH_SUBSHELL",
    "BASH_VERSINFO",
    "COMP_CWORD",
    "COMP_KEY",
    "COMP_LINE",
    "COMP_POINT",
    "COMP_TYPE",
    "COMP_WORDBREAKS",
    "COMP_WORDS",
    "COPROC",
    "DIRSTACK",
    "EUID",
    "FUNCNAME",
    "GROUPS",
    "HISTCMD",
    "HOSTNAME",
    "HOSTTYPE",
    "MACHTYPE",
    "MAPFILE",
    "OSTYPE",
    "PIPESTATUS",
    "SHELLOPTS",
    "SHLVL",
    "UID",
];

pub(super) fn variables(script: &Script<'_>, found: &mut Found) {
    let Some(mut notes) = Notes::of(script, found) else {
        return;
    };
    let is_set = |name: &str| {
        COMPUTED.contains(&name) || SET_BY_BASH.contains(&name) || (name == "_" && notes.is_sh())
    };
    let reads: Vec<_> = script
        .events()
        .own(script)
        .filter(|event| event.action.reads() && is_set(&event.name))
        .collect();
    if reads.is_empty() {
        return;
    }
    let given = given(script);
    for event in reads {
        if COMPUTED.contains(&event.name.as_ref()) || !given.contains(event.name.as_ref()) {
            let what = format!("the variable {}", event.name);
            notes.add(3028, event.span, &what);
        }
    }
}

fn given(script: &Script<'_>) -> HashSet<String> {
    let written = script
        .events()
        .all
        .iter()
        .filter(|event| {
            event.action.writes()
                || event.action == Action::Declare
                || (event.attributes.exported || event.attributes.readonly)
        })
        .map(|event| event.name.clone().into_owned());
    let in_brackets = script
        .own_calls()
        .filter(|call| call.is(&["["]))
        .flat_map(|call| {
            let mut args: Vec<_> = call.args().iter().filter_map(|arg| arg.word).collect();
            _ = args.pop();
            let mut names = Vec::new();
            if let [only] = args.as_slice() {
                names.extend(plain_name(only));
            }
            for pair in args.windows(2) {
                let [operator, value] = pair else {
                    continue;
                };
                match words::literal(operator).as_deref() {
                    Some("-n" | "-z") => names.extend(plain_name(value)),
                    Some("-v") => {
                        names.extend(words::literal(value).map(std::borrow::Cow::into_owned));
                    }
                    _ => {}
                }
            }
            names
        });
    let in_tests = script.tests().filter_map(|(id, test)| match test {
        TestExpr::Unary(test) => {
            let TestExpr::Word(word) = &test.x else {
                return None;
            };
            match test.op {
                Token::TsNempStr | Token::TsEmpStr => plain_name(word),
                Token::TsVarSet => words::literal(word).map(std::borrow::Cow::into_owned),
                _ => None,
            }
        }
        TestExpr::Word(word) => {
            let is_operand = script.tree.parent(id).is_some_and(|parent| {
                matches!(script.tree.node(parent), Some(Node::Test(TestExpr::Binary(test)))
                    if !matches!(test.op, Token::AndAnd | Token::OrOr))
            });
            if is_operand { None } else { plain_name(word) }
        }
        _ => None,
    });
    written.chain(in_brackets).chain(in_tests).collect()
}

fn plain_name(word: &rasp_shell::ast::Word) -> Option<String> {
    let part = match word.parts.as_slice() {
        [WordPart::Double(quoted)] => match quoted.parts.as_slice() {
            [part] => part,
            _ => return None,
        },
        [part] => part,
        _ => return None,
    };
    match part {
        WordPart::Param(param) => words::param_name(param).map(str::to_owned),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn expansions_of_bash_are_named() {
        for (code, text, place) in [
            (3053, "echo ${!a}", "1:6-1:11"),
            (3054, "echo ${a[1]} ${#a[1]}", "1:6-1:13"),
            (3055, "echo ${!a[@]}", "1:6-1:14"),
            (3056, "echo ${!a@}", "1:6-1:12"),
            (3057, "echo ${a: -1} ${a:-1}", "1:6-1:14"),
            (3058, "echo ${#@} ${@:-x} $#", "1:6-1:11"),
            (3059, "echo ${a^^}", "1:6-1:12"),
            (3060, "echo ${a//b/c}", "1:6-1:15"),
        ] {
            assert_eq!(places(code, "sh", text), [place], "{code}");
            assert_eq!(places(code, "bash", text), [""; 0], "{code}");
        }
        assert_eq!(places(3060, "busybox", "echo ${a//b/c}"), [""; 0]);
    }

    #[test]
    fn variables_of_bash_are_named() {
        assert_eq!(
            places(3028, "sh", "echo $UID ${BASH_SOURCE[0]:-$0} $PPID"),
            ["1:6-1:10", "1:11-1:32"]
        );
        assert_eq!(places(3028, "sh", "UID=$(id -u); echo $UID"), [""; 0]);
        assert_eq!(places(3028, "sh", "RANDOM=1; echo $RANDOM"), ["1:16-1:23"]);
        assert_eq!(places(3028, "sh", "[ -n \"$UID\" ] && echo $UID"), [""; 0]);
        assert_eq!(places(3028, "dash", "echo $_"), [""; 0]);
    }
}
