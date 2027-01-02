use std::collections::BTreeMap;

use rasp_shell::Token;
use rasp_shell::ast::{ArithmExpr, Command};

use super::conditions::{self, Condition, Form, Operand, Operator, Term};
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, offset};
use crate::words;

const NEVER: &str =
    "one value cannot equal both of these, so this is never true: use || in place of &&";
const ALWAYS: &str =
    "one value always differs from one of these, so this is always true: use && in place of ||";

pub(super) fn between_tests(script: &Script<'_>, found: &mut Found) {
    let conditions = conditions::all(script);
    let by_command: BTreeMap<Id, &Condition<'_>> = conditions
        .iter()
        .filter(|condition| condition.form != Form::Command)
        .map(|condition| (condition.id, condition))
        .collect();
    for (id, command) in script.commands() {
        let Command::Binary(list) = command else {
            continue;
        };
        let mut sides = script.tree.children(id);
        let (Some(left), Some(right)) = (sides.next(), sides.next()) else {
            continue;
        };
        let only = |stmt: Id| {
            let id = script.tree.children(stmt).next()?;
            match by_command.get(&id)?.terms.as_slice() {
                [Term::Binary(value, operator, other)] if !is_negated(script, stmt) => {
                    Some((*value, operator, *other))
                }
                _ => None,
            }
        };
        let (Some(one), Some(two)) = (only(last_of(script, left, list.op)), only(right)) else {
            continue;
        };
        let at = offset(list.op_pos);
        let span = (at, at + 2);
        match list.op {
            Token::AndAnd if differ(script, one, two, &["=", "==", "-eq"]) => {
                found.add(2333, span, NEVER);
            }
            Token::OrOr if differ(script, one, two, &["!=", "-ne"]) => {
                found.add(2252, span, ALWAYS);
            }
            _ => {}
        }
    }
    for condition in &conditions {
        if condition.form != Form::Command {
            inside(script, condition, found);
        }
    }
}

fn is_negated(script: &Script<'_>, stmt: Id) -> bool {
    matches!(script.tree.node(stmt), Some(Node::Stmt(stmt)) if stmt.negated)
}

fn last_of(script: &Script<'_>, stmt: Id, op: Token) -> Id {
    let command = script.tree.children(stmt).next();
    command
        .filter(|id| {
            matches!(script.tree.node(*id), Some(Node::Command(Command::Binary(list)))
                if list.op == op)
        })
        .and_then(|id| script.tree.children(id).nth(1))
        .unwrap_or(stmt)
}

fn inside(script: &Script<'_>, condition: &Condition<'_>, found: &mut Found) {
    for (at, three) in condition.terms.windows(3).enumerate() {
        let [
            Term::Binary(left, operator, other),
            Term::Join(join),
            Term::Binary(right, second, last),
        ] = three
        else {
            continue;
        };
        let is_and = join.is(&["&&", "-a"]);
        let is_joined = |at: Option<usize>| {
            at.and_then(|at| condition.terms.get(at))
                .is_some_and(|term| matches!(term, Term::Join(_)))
        };
        let follows_and = matches!(condition.terms.get(at + 3), Some(Term::Join(next))
            if !is_and && next.is(&["&&", "-a"]));
        let is_grouped = [(left.id, right.id), (right.id, last.id)]
            .iter()
            .any(|(one, two)| {
                let between = script.text.get(script.span(*one).1..script.span(*two).0);
                between.is_some_and(|text| text.contains(['(', ')']))
            })
            && condition.form == Form::Double;
        if is_joined(at.checked_sub(1)) || follows_and || is_grouped {
            continue;
        }
        let one = (*left, operator, *other);
        let two = (*right, second, *last);
        if is_and && differ(script, one, two, &["=", "==", "-eq"]) {
            found.add(2333, join.span, NEVER);
        } else if !is_and && differ(script, one, two, &["!=", "-ne"]) {
            found.add(2055, join.span, ALWAYS);
        }
    }
}

type Compared<'c, 'a> = (Operand<'a>, &'c Operator<'a>, Operand<'a>);

fn differ(
    script: &Script<'_>,
    (left, operator, one): Compared<'_, '_>,
    (right, second, two): Compared<'_, '_>,
    operators: &[&str],
) -> bool {
    let is_numeric = operator.is_numeric();
    operator.is(operators)
        && second.is(operators)
        && is_numeric == second.is_numeric()
        && words::literal(left.word).is_none()
        && script.source(left.id) == script.source(right.id)
        && !words::is_glob(one.word)
        && !words::is_glob(two.word)
        && match (words::literal(one.word), words::literal(two.word)) {
            (Some(one), Some(two)) if is_numeric => {
                matches!((one.parse::<i64>(), two.parse::<i64>()), (Ok(one), Ok(two)) if one != two)
            }
            (Some(one), Some(two)) => one != two,
            _ => false,
        }
}

pub(super) fn in_arithmetic(script: &Script<'_>, found: &mut Found) {
    for id in script.tree.ids() {
        let Some(Node::Arithm(ArithmExpr::Binary(both))) = script.tree.node(id) else {
            continue;
        };
        let (code, op, message) = match both.op {
            Token::AndAnd => (2334, Token::Equal, NEVER),
            Token::OrOr => (2056, Token::Nequal, ALWAYS),
            _ => continue,
        };
        let (ArithmExpr::Binary(one), ArithmExpr::Binary(two)) = (&both.x, &both.y) else {
            continue;
        };
        let source = |expr: &ArithmExpr| {
            script
                .text
                .get(offset(expr.pos())..offset(expr.end()))
                .map(str::trim)
        };
        let number = |expr: &ArithmExpr| source(expr)?.parse::<i64>().ok();
        let is_different = matches!((number(&one.y), number(&two.y)), (Some(one), Some(two))
            if one != two);
        if one.op == op && two.op == op && is_different && source(&one.x) == source(&two.x) {
            let start = offset(both.x.end());
            let gap = script.text.get(start..).unwrap_or_default();
            let at = start + gap.find(['&', '|']).unwrap_or_default();
            found.add(code, (at, at + 2), message);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn one_value_is_not_two_things_at_once() {
        for (text, place) in [
            ("[[ $a == b && $a == c ]]", "1:12-1:14"),
            ("[[ $a = b ]] && [[ $a = c ]]", "1:14-1:16"),
            ("[ \"$a\" = b ] && [ \"$a\" = c ]", "1:14-1:16"),
            ("[ \"$a\" = b -a \"$a\" = c ]", "1:12-1:14"),
            ("[ $a -eq 1 ] && [ $a -eq 2 ]", "1:14-1:16"),
            ("[[ $a == b && $a == c && $a == d ]]", "1:12-1:14"),
        ] {
            assert_eq!(places(2333, "bash", text), [place], "{text}");
        }
        for text in [
            "[ $a = b ] && [ $a = b ]",
            "[ $a = b ] && [ $a = $c ]",
            "[ $a = b ] || [ $a = c ]",
            "[ $a = b ] && ! [ $a = c ]",
            "[ $a = b ] && { [ $a = c ]; }",
            "[[ $a == b* && $a == c ]]",
            "[[ $a == b && ( $a == c ) ]]",
            "[[ $a == b && ! $a == c ]]",
            "[[ $a -eq 1 && $a = b ]]",
            "[ $a -eq 01 ] && [ $a -eq 1 ]",
        ] {
            assert_eq!(places(2333, "bash", text), [""; 0], "{text}");
        }
        assert_eq!(
            places(2334, "bash", "(( a == 1 && a == 2 || b == 1 && c == 2 ))"),
            ["1:11-1:13"]
        );
    }

    #[test]
    fn one_value_always_differs_from_one_of_two() {
        assert_eq!(
            places(2252, "bash", "[ $a != b ] || [ $a != c ] || [ $a != d ]"),
            ["1:13-1:15", "1:28-1:30"]
        );
        for (text, place) in [
            ("[[ $a != b || $a != c ]]", "1:12-1:14"),
            ("[ $a != b -o $a != c ]", "1:11-1:13"),
        ] {
            assert_eq!(places(2055, "bash", text), [place], "{text}");
        }
        for text in [
            "[ $a != b ] && [ $a != c ]",
            "[ $a != b ] || [ $a = c ]",
            "[ $a != b ] || [ $d != c ]",
        ] {
            assert_eq!(places(2252, "bash", text), [""; 0], "{text}");
            assert_eq!(places(2055, "bash", text), [""; 0], "{text}");
        }
        assert_eq!(
            places(2056, "bash", "(( a != 1 || a != 2 ))"),
            ["1:11-1:13"]
        );
    }
}
