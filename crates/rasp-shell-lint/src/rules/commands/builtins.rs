use std::collections::HashSet;

use rasp_shell::Token;
use rasp_shell::ast::{Command, Word, WordPart};

use super::{direct, whole, whole_stmt};
use crate::dialect::Dialect;
use crate::found::{Found, Level};
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};
use crate::words;

pub(super) fn set(script: &Script<'_>, found: &mut Found) {
    for call in direct(script, &["set"]) {
        if let [first, others @ ..] = call.args()
            && let Some(Word { parts }) = first.word
            && let [WordPart::Lit(lit)] = parts.as_slice()
            && match lit.value.split_once('=') {
                Some((name, _)) => words::is_name(name.strip_suffix('+').unwrap_or(name)),
                None => !others.is_empty() && words::is_name(&lit.value),
            }
        {
            found.add(
                2121,
                script.span(first.id),
                "set changes $1, $2 and so on, a variable gets its value with name=value",
            );
        }
    }
}

pub(super) fn sourced(script: &Script<'_>, found: &mut Found) {
    if !matches!(script.dialect, Dialect::Sh | Dialect::Dash) {
        return;
    }
    for call in direct(script, &["."]) {
        let args = match call.args() {
            [first, args @ ..] if first.is("--") => args,
            args => args,
        };
        if let [_, extra, ..] = args {
            found.add(
                2240,
                script.span(extra.id),
                "sh and dash do not pass arguments to a file that is read with .",
            );
        }
    }
}

pub(super) fn calculated(script: &Script<'_>, found: &mut Found) {
    if script.dialect.is_posix() {
        return;
    }
    let message = "((...)) calculates without the quoting that let needs";
    for (id, command) in script.commands() {
        if matches!(command, Command::Let(_))
            && let Some(stmt) = script.tree.parent(id)
        {
            found.add(2219, whole_stmt(script, stmt), message);
        }
    }
    for call in direct(script, &["let"]) {
        found.add(2219, whole(script, call), message);
    }
}

pub(super) fn signals(script: &Script<'_>, found: &mut Found) {
    let sets = direct(script, &["trap"])
        .filter(|call| !call.args().first().is_some_and(|action| action.is("-")));
    for call in sets {
        for arg in call.args().iter().skip(1) {
            let Some(name) = arg.literal.as_deref() else {
                continue;
            };
            let upper = name.to_ascii_uppercase();
            let plain = upper.strip_prefix("SIG").unwrap_or(&upper);
            if matches!(plain, "KILL" | "STOP" | "9") {
                found.add(
                    2173,
                    script.span(arg.id),
                    "no process can catch or ignore this signal",
                );
            } else if name
                .parse::<u32>()
                .is_ok_and(|number| !matches!(number, 0 | 1 | 2 | 3 | 6 | 14 | 15))
            {
                found.add(
                    2172,
                    script.span(arg.id),
                    "this signal number differs between systems, its name does not",
                );
            }
        }
    }
}

fn constants<'a>(script: &Script<'a>) -> HashSet<&'a str> {
    let mut names = HashSet::new();
    for (_, command) in script.commands() {
        let Command::Decl(decl) = command else {
            continue;
        };
        let is_constant = decl.variant.value == "readonly"
            || decl.args.iter().any(|arg| {
                arg.naked
                    && arg
                        .value
                        .as_ref()
                        .and_then(words::literal)
                        .is_some_and(|text| text.starts_with('-') && text.contains('r'))
            });
        if is_constant {
            names.extend(decl.args.iter().filter_map(words::assign_name));
        }
    }
    names
}

pub(super) fn traps(script: &Script<'_>, found: &mut Found) {
    let constants = constants(script);
    for call in direct(script, &["trap"]) {
        let Some(action) = call.args().first() else {
            continue;
        };
        if !action
            .word
            .is_some_and(|word| matches!(word.parts.as_slice(), [WordPart::Double(_)]))
        {
            continue;
        }
        let quoted = script.tree.children(action.id);
        for part in quoted.flat_map(|part| script.tree.children(part)) {
            let changes = match script.tree.node(part) {
                Some(Node::Part(WordPart::Param(param))) => {
                    words::param_name(param).is_none_or(|name| !constants.contains(name))
                }
                Some(Node::Part(WordPart::Cmd(_) | WordPart::Arithm(_))) => true,
                _ => false,
            };
            if changes {
                found.add(
                    2064,
                    script.span(part),
                    "this is replaced now and not when the signal comes, single quotes wait for the signal",
                );
            }
        }
    }
}

pub(super) fn unset(script: &Script<'_>, found: &mut Found) {
    for call in direct(script, &["unset"]) {
        for arg in call.args() {
            let is_element = arg.word.is_some_and(|word| {
                words::is_glob(word) ||
                word.parts.iter().any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains('[')))
                    && matches!(word.parts.last(), Some(WordPart::Lit(lit)) if lit.value.ends_with(']'))
            });
            if is_element {
                found.add(
                    2184,
                    script.span(arg.id),
                    "the brackets are a file pattern here, unless the element is in quotes",
                );
            }
        }
    }
}

pub(super) fn privileged(script: &Script<'_>, found: &mut Found) {
    for call in script.utilities(&["sudo", "doas"]) {
        for child in script.tree.children(call.stmt) {
            let Some(Node::Redirect(redirect)) = script.tree.node(child) else {
                continue;
            };
            if redirect.fd.is_some() {
                continue;
            }
            let target = words::literal(&redirect.word);
            let (start, _) = script.span(child);
            if matches!(
                redirect.op,
                Token::RdrOut | Token::AppOut | Token::RdrIn | Token::RdrAll | Token::AppAll
            ) && target.as_deref() != Some("/dev/null")
            {
                let (level, start) = match redirect.op {
                    Token::RdrIn => (Level::Info, start),
                    Token::RdrAll | Token::AppAll => (Level::Warning, start + 1),
                    _ => (Level::Warning, start),
                };
                let length = redirect.op.text().trim_start_matches('&').len();
                found.at_level(
                    2024,
                    level,
                    (start, start + length),
                    "the shell opens this file itself, without the rights that sudo gives",
                );
            }
        }
    }
}

pub(super) fn aliases(script: &Script<'_>, found: &mut Found) {
    for call in direct(script, &["alias"]) {
        for arg in call.args() {
            let takes_arguments = arg.literal.as_deref().is_some_and(|text| {
                text.contains('=')
                    && text.split('$').skip(1).any(|after| {
                        let after = after.strip_prefix('{').unwrap_or(after);
                        after.starts_with(|letter: char| {
                            letter.is_ascii_digit() || matches!(letter, '@' | '*')
                        })
                    })
            });
            if takes_arguments {
                found.add(
                    2142,
                    script.span(arg.id),
                    "an alias gets no arguments of its own, a function does",
                );
            }
        }
    }
}

pub(super) fn aliases_too_late(script: &Script<'_>, found: &mut Found) {
    for call in direct(script, &["alias"]) {
        let unit = read_at_once(script, call.id);
        for arg in call.args() {
            let Some((name, _)) = arg
                .literal
                .as_deref()
                .and_then(|text| text.split_once('='))
                .filter(|(name, _)| !name.is_empty())
            else {
                continue;
            };
            let used = script.own_calls().find(|other| {
                other.id > arg.id
                    && read_at_once(script, other.id) == unit
                    && other
                        .words
                        .first()
                        .is_some_and(|word| script.source(word.id).trim_start_matches('\\') == name)
            });
            if let Some(used) = used {
                found.add(
                    2262,
                    script.span(arg.id),
                    "the shell reads this line or block as a whole, so the alias is not known in the rest of it: write a function",
                );
                let (start, _) = script.span(used.id);
                found.add(
                    2263,
                    (start, whole(script, used).1),
                    format!("the alias {name} is not known here yet, because it is made on the same line or in the same block"),
                );
            }
        }
    }
}

fn read_at_once(script: &Script<'_>, id: Id) -> Option<usize> {
    let stmt = script
        .tree
        .with_ancestors(id)
        .filter(|id| script.tree.role(*id) == Role::Stmt(Place::Script))
        .last()?;
    let start = script.span(stmt).0;
    let before = script.text.get(..start)?;
    Some(before.rfind('\n').map_or(0, |at| at + 1))
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn an_alias_is_known_from_the_next_line_on() {
        let text = "alias a=b; a c\na d\nf() {\n alias e=f\n e g\n}\ne";
        assert_eq!(places(2262, "bash", text), ["1:7-1:10", "4:8-4:11"]);
        assert_eq!(places(2263, "bash", text), ["1:12-1:15", "5:2-5:5"]);
    }

    #[test]
    fn builtins_have_their_own_rules() {
        for (code, shell, text, place) in [
            (2121, "bash", "set a+=1; set a; set \"a\" b", "1:5-1:9"),
            (2121, "bash", "set a = 1; set -- a b; set $a b", "1:5-1:6"),
            (2240, "sh", ". a b; . a", "1:5-1:6"),
            (2219, "bash", "let a=1 && b", "1:1-1:8"),
            (2173, "bash", "trap a INT SIGKILL", "1:12-1:19"),
            (2172, "bash", "trap a 1 2 13 15", "1:12-1:14"),
            (2184, "bash", "unset a[$b] 'c[1]'", "1:7-1:12"),
            (2024, "bash", "sudo a >b 2>c; sudo a >/dev/null", "1:8-1:9"),
            (
                2184,
                "bash",
                "unset a*; command unset b*; unset 'c*'",
                "1:7-1:9",
            ),
            (2024, "bash", "doas a &> b; command sudo a > b", "1:9-1:10"),
            (2173, "bash", "trap - KILL; trap a STOP 19", "1:21-1:25"),
            (2142, "bash", "alias a='b $1'; alias c='d $e'", "1:7-1:15"),
        ] {
            assert_eq!(places(code, shell, text), [place], "{text}");
        }
        assert_eq!(places(2240, "bash", ". a b"), [""; 0]);
        assert_eq!(places(2219, "sh", "let a=1"), [""; 0]);
    }

    #[test]
    fn a_trap_reads_its_values_when_it_runs() {
        assert_eq!(
            places(
                2064,
                "bash",
                "readonly c=1; trap \"rm $a $(b) $c\" EXIT; trap 'rm $a'\"$b\" EXIT"
            ),
            ["1:24-1:26", "1:27-1:31"]
        );
    }
}
