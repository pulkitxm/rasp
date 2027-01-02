use rasp_shell::ast::TestExpr;

use super::{Notes, whole};
use crate::commands::{Arg, Call};
use crate::found::Found;
use crate::script::Script;
use crate::tree::offset;

pub(super) fn operators(script: &Script<'_>, found: &mut Found) {
    let Some(mut notes) = Notes::of(script, found) else {
        return;
    };
    for call in script.named(&["[", "test"]) {
        if call.name == "[" {
            brackets(&mut notes, call);
        } else {
            words(&mut notes, call);
        }
    }
    for (_, test) in script.tests() {
        match test {
            TestExpr::Unary(test) => {
                let at = offset(test.op_pos);
                let operator = script.text.get(at..at + 2).unwrap_or_default();
                unary(&mut notes, operator, (at, at + 2));
            }
            TestExpr::Binary(test) => {
                let operator = test.op.text();
                let start = offset(test.x.end());
                let between = script.text.get(start..offset(test.y.pos()));
                if let Some(at) = between.and_then(|text| text.find(operator)) {
                    let at = start + at;
                    binary(&mut notes, operator, (at, at + operator.len()));
                }
            }
            TestExpr::Word(_) | TestExpr::Paren(_) => {}
        }
    }
}

fn words(notes: &mut Notes<'_, '_, '_>, call: &Call<'_>) {
    let span = whole(notes.script, call);
    match call.args() {
        [operator, _] => {
            if let Some(operator) = &operator.literal {
                unary(notes, operator, span);
            }
        }
        [_, operator, _] => {
            if let Some(operator) = &operator.literal {
                binary(notes, operator, span);
            }
        }
        _ => {}
    }
}

fn brackets(notes: &mut Notes<'_, '_, '_>, call: &Call<'_>) {
    let Some((_, args)) = call.args().split_last() else {
        return;
    };
    let script = notes.script;
    let literal = |at: usize| {
        args.get(at)
            .and_then(|arg: &Arg<'_>| arg.literal.as_deref())
    };
    let span = |at: usize| args.get(at).map_or((0, 0), |arg| script.span(arg.id));
    let mut at = 0;
    while at < args.len() {
        while matches!(literal(at), Some("!" | "(")) && at + 1 < args.len() {
            at += 1;
        }
        if let Some(operator) = literal(at + 1).filter(|text| is_binary(text)) {
            binary(notes, operator, span(at + 1));
            at += 3;
        } else if let Some(operator) = literal(at).filter(|text| is_unary(text)) {
            unary(notes, operator, span(at));
            at += 2;
        } else {
            at += 1;
        }
        while literal(at) == Some(")") {
            at += 1;
        }
        if !matches!(literal(at), Some("-a" | "-o")) {
            return;
        }
        at += 1;
    }
}

const fn is_unary(text: &str) -> bool {
    matches!(text.as_bytes(), [b'-', letter] if letter.is_ascii_alphabetic())
}

fn is_binary(text: &str) -> bool {
    matches!(
        text,
        "=" | "=="
            | "!="
            | "=~"
            | "<"
            | ">"
            | "<="
            | ">="
            | "-eq"
            | "-ne"
            | "-lt"
            | "-le"
            | "-gt"
            | "-ge"
            | "-nt"
            | "-ot"
            | "-ef"
    )
}

fn unary(notes: &mut Notes<'_, '_, '_>, operator: &str, span: (usize, usize)) {
    let only_old = match operator {
        "-k" => Some(3065),
        "-G" => Some(3066),
        "-O" => Some(3067),
        _ => None,
    };
    if let Some(code) = only_old {
        notes.only_sh(code, span, &format!("the test {operator}"));
        return;
    }
    let (code, what) = match operator {
        "-N" => (3064, "the test -N"),
        "-v" => (3016, "the test -v"),
        "-a" => (3017, "the test -a for a file"),
        "-o" => (3062, "the test -o for a shell option"),
        "-R" => (3063, "the test -R"),
        _ => return,
    };
    notes.add(code, span, what);
}

fn binary(notes: &mut Notes<'_, '_, '_>, operator: &str, span: (usize, usize)) {
    match operator {
        "<" | ">" => notes.only_sh(3012, span, "comparing the order of texts"),
        "==" => notes.unless_busybox(3014, span, "the test == in place of ="),
        "=~" => notes.add(3015, span, "the test =~"),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn tests_of_bash_are_named() {
        for (code, text, place) in [
            (3012, "[ a \\< b ]", "1:5-1:7"),
            (3014, "[ ! a == b -a c = d ]", "1:7-1:9"),
            (3014, "test a == b", "1:1-1:12"),
            (3015, "[[ a =~ b ]]", "1:6-1:8"),
            (3016, "[ -z a -a -v b ]", "1:11-1:13"),
            (3017, "[ -a b -a c ]", "1:3-1:5"),
            (3062, "test -o b", "1:1-1:10"),
            (3063, "[ -R a ]", "1:3-1:5"),
        ] {
            assert_eq!(places(code, "sh", text), [place], "{text}");
        }
        assert_eq!(places(3012, "dash", "[ a \\< b ]"), [""; 0]);
        assert_eq!(places(3014, "busybox", "[ a == b ]"), [""; 0]);
        assert_eq!(places(3014, "sh", "test \"$a\" == b -a c = d"), [""; 0]);
    }
}
