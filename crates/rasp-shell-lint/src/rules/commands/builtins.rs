use rasp_shell::Token;
use rasp_shell::ast::{Command, WordPart};

use super::{whole, whole_stmt};
use crate::dialect::Dialect;
use crate::found::Found;
use crate::script::Script;
use crate::tree::Node;
use crate::words;

pub(super) fn set(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["set"]) {
        if let [first, _, ..] = call.args()
            && first.literal.as_deref().is_some_and(words::is_name)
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
    for call in script.named(&["."]) {
        if let [_, extra, ..] = call.args() {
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
    for call in script.named(&["let"]) {
        found.add(2219, whole(script, call), message);
    }
}

pub(super) fn signals(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["trap"]) {
        for arg in call.args().iter().skip(1) {
            let Some(name) = arg.literal.as_deref() else {
                continue;
            };
            let upper = name.to_ascii_uppercase();
            let plain = upper.strip_prefix("SIG").unwrap_or(&upper);
            if matches!(plain, "KILL" | "STOP" | "9" | "19") {
                found.add(
                    2173,
                    script.span(arg.id),
                    "no process can catch or ignore this signal",
                );
            } else if !call.args().first().is_some_and(|action| action.is("-"))
                && name
                    .parse::<u32>()
                    .is_ok_and(|number| !matches!(number, 0 | 1 | 2 | 3 | 6 | 9 | 14 | 15))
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

pub(super) fn traps(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["trap"]) {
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
            if matches!(
                script.tree.node(part),
                Some(Node::Part(
                    WordPart::Param(_) | WordPart::Cmd(_) | WordPart::Arithm(_)
                ))
            ) {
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
    for call in script.named(&["unset"]) {
        for arg in call.args() {
            let is_element = arg.word.is_some_and(|word| {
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
    for call in script.named(&["sudo"]) {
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
                Token::RdrOut | Token::AppOut | Token::RdrIn | Token::RdrAll
            ) && target.as_deref() != Some("/dev/null")
            {
                found.add(
                    2024,
                    (start, start + redirect.op.text().len()),
                    "the shell opens this file itself, without the rights that sudo gives",
                );
            }
        }
    }
}

pub(super) fn aliases(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["alias"]) {
        for arg in call.args() {
            let takes_arguments = arg.literal.as_deref().is_some_and(|text| {
                text.contains('=')
                    && text.split('$').skip(1).any(|after| {
                        let after = after.strip_prefix('{').unwrap_or(after);
                        after.starts_with(|letter: char| {
                            letter.is_ascii_digit() || matches!(letter, '@' | '*' | '#')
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

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn builtins_have_their_own_rules() {
        for (code, shell, text, place) in [
            (2121, "bash", "set a = 1; set -- a b; set $a b", "1:5-1:6"),
            (2240, "sh", ". a b; . a", "1:5-1:6"),
            (2219, "bash", "let a=1 && b", "1:1-1:8"),
            (2173, "bash", "trap a INT SIGKILL", "1:12-1:19"),
            (2172, "bash", "trap a 1 2 13 15", "1:12-1:14"),
            (2184, "bash", "unset a[$b] 'c[1]'", "1:7-1:12"),
            (2024, "bash", "sudo a >b 2>c; sudo a >/dev/null", "1:8-1:9"),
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
                "trap \"rm $a $(b)\" EXIT; trap 'rm $a'\"$b\" EXIT"
            ),
            ["1:10-1:12", "1:13-1:17"]
        );
    }
}
