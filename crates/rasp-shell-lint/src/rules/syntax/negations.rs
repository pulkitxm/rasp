use super::conditions::{self, Form, Operand, Term};
use crate::dialect::Dialect;
use crate::found::{Edit, Found};
use crate::script::Script;
use crate::tree::{Node, offset};
use rasp_shell::ast::WordPart;

pub(super) fn turned_around(script: &Script<'_>, found: &mut Found) {
    for condition in conditions::all(script) {
        for pair in condition.terms.windows(2) {
            if let [Term::Not(not), term] = pair {
                let span = if condition.form == Form::Command {
                    script.span(condition.id)
                } else {
                    not.span
                };
                simpler(term, condition.form, span, 2236, found);
            }
        }
        let outer = script.tree.parent(condition.id);
        if let (Some(Node::Stmt(stmt)), [term]) = (
            outer.and_then(|stmt| script.tree.node(stmt)),
            condition.terms.as_slice(),
        ) && stmt.negated
        {
            let start = offset(stmt.position);
            simpler(
                term,
                condition.form,
                (start, start + 1),
                2237,
                found,
            );
        }
    }
}

fn simpler(
    term: &Term<'_>,
    form: Form,
    span: (usize, usize),
    code: u16,
    found: &mut Found,
) {
    match term {
        Term::Unary(operator, _) if operator.is(&["-n", "-z"]) => {
            let instead = if operator.is(&["-n"]) { "-z" } else { "-n" };
            found.add(
                code,
                span,
                format!("{instead} says the same as ! {}", operator.text),
            );
        }
        Term::Binary(_, operator, _) if form != Form::Command => {
            let instead = match operator.text.as_ref() {
                "=" | "==" => "!=",
                "!=" => "=",
                "-eq" => "-ne",
                "-ne" => "-eq",
                "-lt" => "-ge",
                "-ge" => "-lt",
                "-gt" => "-le",
                "-le" => "-gt",
                _ => return,
            };
            found.add(
                2335,
                span,
                format!("{instead} says the same as ! and {}", operator.text),
            );
        }
        _ => {}
    }
}

pub(super) fn implicit(script: &Script<'_>, found: &mut Found) {
    for condition in conditions::all(script) {
        if condition.form == Form::Command {
            continue;
        }
        for term in &condition.terms {
            let Term::Word(operand) = term else {
                continue;
            };
            let Some(code) = kind(*operand) else {
                continue;
            };
            let span = script.span(operand.id);
            found.fixed(
                code,
                span,
                "write -n to say that the value must not be empty",
                vec![Edit::insert(span.0, "-n ")],
            );
        }
    }
}

fn kind(operand: Operand<'_>) -> Option<u16> {
    let parts = match operand.word.parts.as_slice() {
        [WordPart::Double(quoted)] => &quoted.parts,
        parts => parts,
    };
    let is_text = |part: &WordPart| {
        matches!(
            part,
            WordPart::Lit(_) | WordPart::Single(_) | WordPart::Double(_)
        )
    };
    match parts {
        [WordPart::Cmd(_)] => Some(2243),
        [] => None,
        parts if parts.iter().any(is_text) => None,
        _ => Some(2244),
    }
}

pub(super) fn brackets(script: &Script<'_>, found: &mut Found) {
    if matches!(script.dialect, Dialect::Sh | Dialect::Dash) {
        return;
    }
    for condition in conditions::all(script) {
        if condition.form == Form::Command {
            continue;
        }
        for term in &condition.terms {
            if let Term::Binary(_, operator, _) = term
                && operator.is(&["="])
                && script.dialect == Dialect::Bash
            {
                found.add(
                    2338,
                    operator.span,
                    "== makes clear that this compares and does not assign",
                );
            }
        }
        if condition.form == Form::Double {
            continue;
        }
        let (start, end) = script.span(condition.id);
        let is_joined = condition
            .terms
            .iter()
            .any(|term| matches!(term, Term::Join(_)));
        let edits = if is_joined {
            Vec::new()
        } else {
            vec![Edit::insert(start, "["), Edit::insert(end, "]")]
        };
        found.fixed(
            2292,
            (start, end),
            "[[ ]] neither splits values nor expands file patterns",
            edits,
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{fixed, places};

    #[test]
    fn a_negation_that_an_operator_can_say_is_reported() {
        assert_eq!(
            places(2236, "bash", "[ ! -z $a ]; [[ $b && ! -n $a ]]"),
            ["1:3-1:4", "1:23-1:24"]
        );
        assert_eq!(places(2237, "bash", "! [ -z $a ]; ! test -n $a"), [
            "1:1-1:2", "1:14-1:15"
        ]);
        assert_eq!(
            places(2335, "bash", "[ ! $a = b ]; ! [[ $a -eq 1 ]]"),
            ["1:3-1:4", "1:15-1:16"]
        );
        assert_eq!(places(2236, "bash", "test ! -z $a"), ["1:1-1:13"]);
        assert_eq!(places(2335, "bash", "test ! $a = b; ! test $a = b"), [""; 0]);
        for code in [2236, 2237, 2335] {
            assert_eq!(
                places(code, "bash", "[ ! -f $a ]; ! [ -n $a -a -n $b ]; [ -z $a ]"),
                [""; 0]
            );
        }
    }

    #[test]
    fn a_value_alone_is_reported() {
        assert_eq!(fixed(2244, "bash", "[ \"$a\" ]"), "[ -n \"$a\" ]");
        assert_eq!(fixed(2243, "bash", "[[ $(a) ]]"), "[[ -n $(a) ]]");
        assert_eq!(places(2244, "bash", "[ a ]; [ -n $a ]; [ $a = b ]"), [""; 0]);
    }

    #[test]
    fn single_brackets_are_reported() {
        assert_eq!(fixed(2292, "bash", "[ $a = b ]"), "[[ $a = b ]]");
        assert_eq!(
            fixed(2292, "bash", "[ $a -o $b ]"),
            "[ $a -o $b ]"
        );
        assert_eq!(places(2292, "sh", "[ $a ]"), [""; 0]);
        assert_eq!(places(2338, "ksh", "[ $a = b ]"), [""; 0]);
        assert_eq!(
            places(2338, "bash", "[ $a = b ]; [[ $a = b ]]; [ $a == b ]; test $a = b"),
            ["1:6-1:7", "1:19-1:20"]
        );
    }
}
