use rasp_shell::Token;
use rasp_shell::ast::{TestExpr, Word, WordPart};

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Node, Role, offset};
use crate::words;

const COMPARES: &[&str] = &[
    "=", "==", "!=", "\\<", "\\>", "<", ">", "-eq", "-ne", "-lt", "-le", "-gt", "-ge",
];

const MESSAGE: &str =
    "both sides of this are fixed text, so the answer never changes: is a $ missing?";

fn is_plain(word: &Word) -> bool {
    let is_decoded = word
        .parts
        .iter()
        .any(|part| matches!(part, WordPart::Single(quoted) if quoted.dollar));
    !is_decoded
        && !words::has_braces(word)
        && words::literal(word).is_some_and(|text| !text.starts_with('~'))
}

fn is_fixed(word: &Word) -> bool {
    is_plain(word) && !words::is_glob(word)
}

pub(super) fn fixed(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["["]) {
        if !script.source(call.id).starts_with('[') {
            continue;
        }
        for three in call.args().windows(3) {
            let [left, operator, right] = three else {
                continue;
            };
            if COMPARES.contains(&script.source(operator.id))
                && left.word.is_some_and(is_fixed)
                && right.word.is_some_and(is_fixed)
            {
                found.add(2050, script.span(operator.id), MESSAGE);
            }
        }
    }
    for (id, test) in script.tests() {
        let TestExpr::Binary(test) = test else {
            continue;
        };
        let (TestExpr::Word(left), TestExpr::Word(right)) = (&test.x, &test.y) else {
            continue;
        };
        let is_text = matches!(
            test.op,
            Token::Assgn
                | Token::Equal
                | Token::Nequal
                | Token::TsReMatch
                | Token::RdrIn
                | Token::RdrOut
        );
        let is_pattern = test.op == Token::TsReMatch;
        if !is_text
            || !is_fixed(left)
            || !(is_plain(right) && (is_pattern || !words::is_glob(right)))
        {
            continue;
        }
        let base = script.span(id).0;
        let gap = script
            .source(id)
            .get(offset(left.end()) - base..offset(right.pos()) - base);
        if let Some(gap) = gap {
            let operator = gap.trim();
            let start = offset(left.end()) + gap.len() - gap.trim_start().len();
            found.add(2050, (start, start + operator.len()), MESSAGE);
        }
    }
}

pub(super) fn numbers(script: &Script<'_>, found: &mut Found) {
    for (id, redirect) in script.redirects() {
        if redirect.is_hdoc()
            || matches!(redirect.op, Token::WordHdoc | Token::DplIn | Token::DplOut)
        {
            continue;
        }
        let is_test = script
            .tree
            .parent(id)
            .and_then(|stmt| script.call_of(stmt))
            .is_some_and(|call| call.is(&["["]));
        if is_test {
            continue;
        }
        let [WordPart::Lit(lit)] = redirect.word.parts.as_slice() else {
            continue;
        };
        if !lit.value.is_empty() && lit.value.bytes().all(|byte| byte.is_ascii_digit()) {
            let is_both = matches!(redirect.op, Token::RdrAll | Token::AppAll);
            let start = offset(redirect.op_pos) + usize::from(is_both);
            found.add(
                2210,
                (start, offset(lit.end)),
                "this writes to or reads from a file with a number as its name: use -gt or -lt to compare, >&1 for an output",
            );
        }
    }
}

pub(super) fn remote(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["ssh"]) {
        let [_, .., last] = call.args() else {
            continue;
        };
        if call.args().iter().any(|arg| arg.starts_with("-")) {
            continue;
        }
        let Some([WordPart::Double(quoted)]) = last.word.map(|word| word.parts.as_slice()) else {
            continue;
        };
        if quoted.dollar {
            continue;
        }
        let value = quoted
            .parts
            .iter()
            .find(|part| !matches!(part, WordPart::Lit(_)));
        if let Some(value) = value {
            found.add(
                2029,
                (offset(value.pos()), offset(value.end())),
                "this is filled in here, before ssh sends the command: escape the $ to do it on the other side",
            );
        }
    }
}

pub(super) fn one_word(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        if script.tree.role(id) != Role::ForItem {
            continue;
        }
        let is_only = script.tree.parent(id).is_some_and(|parent| {
            script
                .tree
                .children(parent)
                .filter(|id| script.tree.role(*id) == Role::ForItem)
                .count()
                == 1
        });
        let [WordPart::Double(quoted)] = word.parts.as_slice() else {
            continue;
        };
        let every = script.tree.children(id).flat_map(|part| script.tree.children(part)).any(|part| {
            matches!(script.tree.node(part), Some(Node::Part(WordPart::Param(param))) if words::is_every_element(param))
        });
        let is_list = quoted.parts.iter().any(|part| match part {
            WordPart::Lit(lit) => lit.value.contains('*'),
            WordPart::Param(param) => param.names.is_none(),
            WordPart::Cmd(_) => true,
            _ => false,
        });
        if is_only && is_list && !every {
            found.add(
                2066,
                script.span(id),
                "the quotes make this one word, so the loop runs once: leave them out, or use an array",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_comparison_needs_a_value() {
        assert_eq!(
            places(
                2050,
                "bash",
                "[ a = b ]; [ $a = b ]; [[ a != b* ]]; [[ a =~ b ]]; [ 1 -eq 1 ]"
            ),
            ["1:5-1:6", "1:44-1:46", "1:57-1:60"]
        );
        assert_eq!(
            places(2210, "bash", "[ $a > 5 ]; a > 5; b 2>&1; c 2>1"),
            ["1:15-1:18", "1:31-1:33"]
        );
    }

    #[test]
    fn ssh_gets_the_finished_text() {
        assert_eq!(
            places(
                2029,
                "bash",
                "ssh a \"b $c\"; ssh a 'b $c'; ssh a \"b \\$c\"; ssh -p 1 a \"b $c\""
            ),
            ["1:10-1:12"]
        );
    }

    #[test]
    fn quotes_make_one_word() {
        assert_eq!(
            places(
                2066,
                "bash",
                "for i in \"$a\"; do :; done; for i in \"$@\" ; do :; done; for i in \"$a\" b; do :; done"
            ),
            ["1:10-1:14"]
        );
    }
}
