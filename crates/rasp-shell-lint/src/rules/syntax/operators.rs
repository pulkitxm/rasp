use rasp_shell::ast::{ParamPrefix, SglQuoted, WordPart};

use super::conditions::{self, Form, Operand, Term};
use crate::events::Action;
use crate::found::{Edit, Found};
use crate::script::Script;
use crate::tree::{Node, offset};
use crate::words;

pub(super) fn files(script: &Script<'_>, found: &mut Found) {
    for condition in conditions::all(script) {
        if condition.form == Form::Command {
            continue;
        }
        for (at, term) in condition.terms.iter().enumerate() {
            let Term::Unary(operator, _) = term else {
                continue;
            };
            if operator.is(&["-a"]) {
                found.add(
                    2331,
                    operator.span,
                    "-a also joins two conditions, write -e to ask whether a file is there",
                );
            }
            let before = at.checked_sub(1).and_then(|at| condition.terms.get(at));
            if let Some(Term::Not(not)) = before
                && condition.form == Form::Single
                && operator.is(&["-a", "-o"])
            {
                found.add(
                    2332,
                    not.span,
                    format!(
                        "! and the word behind it are two texts that {} joins here, write ! in front of [",
                        operator.text
                    ),
                );
            }
        }
    }
}

pub(super) fn joins(script: &Script<'_>, found: &mut Found) {
    for condition in conditions::all(script) {
        if condition.form != Form::Single {
            continue;
        }
        for term in &condition.terms {
            if let Term::Join(operator) = term {
                let instead = if operator.is(&["-a"]) { "&&" } else { "||" };
                found.add(
                    2166,
                    operator.span,
                    format!(
                        "{} is not well defined inside [ ], write [ .. ] {instead} [ .. ]",
                        operator.text
                    ),
                );
            }
        }
    }
}

pub(super) fn comparisons(script: &Script<'_>, found: &mut Found) {
    for condition in conditions::all(script) {
        for term in &condition.terms {
            let Term::Binary(left, operator, right) = term else {
                continue;
            };
            let is_simple = condition.form != Form::Command || condition.terms.len() == 1;
            if operator.is_equality() && is_simple {
                prefix(script, *left, *right, found);
            }
            if condition.form == Form::Command {
                continue;
            }
            if operator.is_order() && (is_number(*left) || is_number(*right)) {
                let instead = match operator.text.trim_start_matches('\\') {
                    "<" => "-lt",
                    ">" => "-gt",
                    "<=" => "-le",
                    _ => "-ge",
                };
                found.add(
                    2071,
                    operator.span,
                    format!(
                        "{} compares text letter by letter, use {instead} for numbers",
                        operator.text
                    ),
                );
            }
            if condition.form != Form::Double {
                if operator.is(&["=~"]) {
                    found.add(2074, operator.span, "=~ works in [[ ]] only");
                }
                continue;
            }
            if operator.is(&["=~"]) && is_quoted_pattern(*right) {
                found.add(
                    2076,
                    script.span(right.id),
                    "in quotes this is compared as plain text and not as a regular expression",
                );
            }
            if operator.is_numeric() {
                for side in [left, right] {
                    if is_unknown_name(script, *side) {
                        found.add(
                            2309,
                            script.span(side.id),
                            format!("{} takes this word for the name of a variable, compare text with = or !=", operator.text),
                        );
                    }
                }
            }
        }
    }
}

fn is_number(operand: Operand<'_>) -> bool {
    if words::literal(operand.word)
        .is_some_and(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return true;
    }
    let parts = match operand.word.parts.as_slice() {
        [WordPart::Double(quoted)] => &quoted.parts,
        parts => parts,
    };
    match parts {
        [WordPart::Arithm(_)] => true,
        [WordPart::Param(param)] => {
            words::param_name(param) == Some("#") && param.prefix == ParamPrefix::None
        }
        _ => false,
    }
}

fn is_quoted_pattern(operand: Operand<'_>) -> bool {
    let special = |text: &str| text.contains(['*', '+', '.', '[', ']', '(', ')', '|']);
    match operand.word.parts.as_slice() {
        [
            WordPart::Single(SglQuoted {
                dollar: false,
                value,
                ..
            }),
        ] => special(value),
        [WordPart::Double(quoted)] if !quoted.dollar => {
            quoted.parts.iter().any(|part| match part {
                WordPart::Lit(lit) => special(&lit.value),
                _ => true,
            })
        }
        _ => false,
    }
}

const OWN_NUMBERS: &[&str] = &[
    "BASHPID",
    "COLUMNS",
    "EPOCHSECONDS",
    "EUID",
    "HISTCMD",
    "LINENO",
    "LINES",
    "OPTIND",
    "PPID",
    "RANDOM",
    "SECONDS",
    "SHLVL",
    "SRANDOM",
    "UID",
];

fn is_unknown_name(script: &Script<'_>, operand: Operand<'_>) -> bool {
    let Some(text) = words::literal(operand.word) else {
        return false;
    };
    let mut names = text
        .split(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
        .filter(|name| words::is_name(name))
        .peekable();
    names.peek().is_some()
        && names.all(|name| {
            !OWN_NUMBERS.contains(&name)
                && !script.events().all.iter().any(|event| {
                    event.name == name && (event.action.writes() || event.action == Action::Declare)
                })
        })
}

fn prefix(script: &Script<'_>, left: Operand<'_>, right: Operand<'_>, found: &mut Found) {
    if let (Some(first), Some(second)) =
        (without_prefix(script, left), without_prefix(script, right))
    {
        found.fixed(
            2268,
            script.span(left.id),
            "no shell of today needs the x in front of both sides",
            vec![first, second],
        );
    }
}

fn without_prefix(script: &Script<'_>, operand: Operand<'_>) -> Option<Edit> {
    let has = |text: &str| text.starts_with(['x', 'X']);
    let first = script.tree.children(operand.id).next()?;
    let (start, _) = script.span(first);
    let Some(Node::Part(part)) = script.tree.node(first) else {
        return None;
    };
    match part {
        WordPart::Lit(lit) if has(&lit.value) => {
            let is_all = operand.word.parts.len() == 1 && lit.value.len() == 1;
            Some(Edit::replace(
                (start, start + 1),
                if is_all { "\"\"" } else { "" },
            ))
        }
        WordPart::Single(quoted) if !quoted.dollar && has(&quoted.value) => {
            Some(Edit::replace((start, start + 2), "'"))
        }
        WordPart::Double(quoted) if !quoted.dollar => match quoted.parts.first() {
            Some(WordPart::Lit(lit)) if has(&lit.value) => {
                let start = offset(lit.pos);
                Some(Edit::replace((start, start + 1), ""))
            }
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{fixed, places};

    #[test]
    fn a_join_inside_brackets_is_reported() {
        assert_eq!(
            places(2166, "bash", "[ -a b -a ! c -o \\( $d \\) ]"),
            ["1:8-1:10", "1:15-1:17"]
        );
        assert_eq!(
            places(2166, "bash", "test $a -a $b; [ -o a ]; [ $a = -a ]"),
            [""; 0]
        );
    }

    #[test]
    fn a_prefix_for_old_shells_is_removed() {
        assert_eq!(
            places(2268, "bash", "[ x$a = xb ]; [[ $a = xb ]]"),
            ["1:3-1:6"]
        );
        for (text, clean) in [
            ("[ \"x$a\" = x ]", "[ \"$a\" = \"\" ]"),
            ("test 'x' != X\"$a\"", "test '' != \"$a\""),
            ("test x$a = x -a $b", "test x$a = x -a $b"),
            ("test ! x$a = x", "test ! x$a = x"),
            ("[[ x = \"x$b\" && $c ]]", "[[ \"\" = \"$b\" && $c ]]"),
        ] {
            assert_eq!(fixed(2268, "bash", text), clean);
        }
    }

    #[test]
    fn numbers_compared_as_text_are_reported() {
        assert_eq!(
            places(
                2071,
                "bash",
                "[[ $a > 1 ]]; [ $a \\< 1 ]; [ $a > 1 ]; [ $a >= 1 ]"
            ),
            ["1:7-1:8", "1:20-1:22", "1:33-1:34", "1:45-1:47"]
        );
        assert_eq!(
            places(2071, "bash", "[[ $# > $b ]]; [[ $a < \"$((b))\" ]]"),
            ["1:7-1:8", "1:22-1:23"]
        );
        assert_eq!(
            places(2071, "bash", "[[ $a > b ]]; [[ $a > 1$b ]]; [ $a ] >1"),
            [""; 0]
        );
    }

    #[test]
    fn a_quoted_regular_expression_is_reported() {
        assert_eq!(
            places(2076, "bash", "[[ $a =~ \"$b\" ]]; [[ $a =~ '.' ]]"),
            ["1:10-1:14", "1:28-1:31"]
        );
        assert_eq!(
            places(
                2076,
                "bash",
                "[[ $a =~ $b ]]; [[ $a =~ '^b' ]]; [[ $a =~ \".\"b ]]"
            ),
            [""; 0]
        );
        assert_eq!(
            places(2074, "bash", "[ $a =~ b ]; [[ $a =~ b ]]"),
            ["1:6-1:8"]
        );
    }

    #[test]
    fn text_compared_as_a_number_is_reported() {
        assert_eq!(
            places(2309, "bash", "[[ $a -eq \"yes\" ]]; [[ b -lt 1 ]]"),
            ["1:11-1:16", "1:24-1:25"]
        );
        assert_eq!(
            places(
                2309,
                "bash",
                "i=1; [[ i -eq 1+1 ]]; [[ UID -eq 0 ]]; [ a -eq 1 ]; [[ $a -eq 0x1f ]]"
            ),
            [""; 0]
        );
    }
}
