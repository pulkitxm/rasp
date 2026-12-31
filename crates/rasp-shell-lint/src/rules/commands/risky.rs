use rasp_shell::Token;
use rasp_shell::ast::{ArithmExpr, Word, WordPart};

use crate::commands::Call;
use crate::dialect::Dialect;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Node, offset};
use crate::words;

pub(super) fn patterns_in_tests(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["[", "test"]) {
        for pair in call.args().windows(2) {
            let [operator, file] = pair else {
                continue;
            };
            let tests_file = operator.literal.as_deref().is_some_and(|text| {
                matches!(text.as_bytes(), [b'-', letter] if b"abcdefghkprstuwxLOGSN".contains(letter))
            });
            if tests_file && file.word.is_some_and(words::is_glob) {
                found.add(
                    2144,
                    script.span(file.id),
                    "this test takes one file, a pattern can stand for none or many",
                );
            }
        }
    }
}

pub(super) fn escapes(script: &Script<'_>, found: &mut Found) {
    if script.dialect == Dialect::Dash {
        return;
    }
    for call in script.named(&["echo"]).filter(|call| call.at == 0) {
        let expands = call
            .args()
            .iter()
            .filter_map(|arg| arg.literal.as_deref()?.strip_prefix('-'))
            .any(|letters| {
                letters.contains('e') && letters.bytes().all(|letter| b"neE".contains(&letter))
            });
        if expands {
            continue;
        }
        for arg in call.args().iter().filter(|arg| !arg.starts_with("-")) {
            if arg.word.is_some_and(has_escape) {
                found.add(
                    2028,
                    script.span(arg.id),
                    "echo prints this backslash as it is in some shells, printf always reads it",
                );
            }
        }
    }
}

fn has_escape(word: &Word) -> bool {
    let is_escape = |text: &str| {
        let mut letters = text.chars();
        while let Some(letter) = letters.next() {
            if letter == '\\'
                && letters
                    .next()
                    .is_some_and(|next| "abefnrtv0x".contains(next))
            {
                return true;
            }
        }
        false
    };
    word.parts.iter().any(|part| {
        match part {
        WordPart::Single(quoted) => !quoted.dollar && is_escape(&quoted.value),
        WordPart::Double(quoted) => quoted.parts.iter().any(|part| {
            matches!(part, WordPart::Lit(lit) if is_escape(&words::unescaped(&lit.value, true)))
        }),
        _ => false,
    }
    })
}

const FOLDERS: &[&str] = &[
    "", "*", "bin", "boot", "dev", "etc", "home", "lib", "media", "mnt", "opt", "proc", "root",
    "run", "sbin", "srv", "sys", "usr", "var",
];

pub(super) fn removals(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["rm"]) {
        let parsed = call.parsed();
        let removes_folders = parsed.has(&["r", "R", "recursive"]);
        if !removes_folders && !parsed.has(&["f", "force"]) {
            continue;
        }
        for arg in call.args() {
            if let Some(word) = arg.word
                && can_be_root(word)
                && (removes_folders || words::is_glob(word))
            {
                found.add(
                    2115,
                    script.span(arg.id),
                    "if the value is empty, this removes a folder of the system, a :? behind the name stops before that",
                );
            }
        }
    }
}

fn can_be_root(word: &Word) -> bool {
    let mut parts = Vec::new();
    for part in &word.parts {
        match part {
            WordPart::Double(quoted) => parts.extend(&quoted.parts),
            part => parts.push(part),
        }
    }
    let mut path = String::new();
    let mut has_value = false;
    for part in parts {
        match part {
            WordPart::Lit(lit) => path.push_str(&words::unescaped(&lit.value, false)),
            WordPart::Param(param)
                if !param.exp.as_ref().is_some_and(|expansion| {
                    matches!(
                        expansion.op,
                        Token::Quest | Token::ColQuest | Token::Minus | Token::ColMinus
                    )
                }) =>
            {
                has_value = true;
            }
            _ => return false,
        }
    }
    has_value
        && path
            .strip_prefix('/')
            .is_some_and(|rest| FOLDERS.contains(&rest.trim_end_matches('*').trim_end_matches('/')))
}

pub(super) fn divisions(script: &Script<'_>, found: &mut Found) {
    for id in script.tree.ids() {
        let Some(Node::Arithm(ArithmExpr::Binary(times))) = script.tree.node(id) else {
            continue;
        };
        if times.op != Token::Star {
            continue;
        }
        if let ArithmExpr::Binary(by) = &times.x
            && by.op == Token::Slash
            && !is_same(script, &by.y, &times.y)
        {
            let start = offset(by.x.end());
            let between = script.text.get(start..offset(by.y.pos()));
            if let Some(at) = between.and_then(|text| text.find('/')) {
                found.add(
                    2017,
                    (start + at, start + at + 1),
                    "this division drops its remainder before the multiplication, a * b / c keeps it",
                );
            }
        }
    }
}

fn is_same(script: &Script<'_>, left: &ArithmExpr, right: &ArithmExpr) -> bool {
    let text = |side: &ArithmExpr| script.text.get(offset(side.pos())..offset(side.end()));
    text(left) == text(right)
}

pub(super) fn numbers(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["[", "test"]) {
        numeric(script, found, call);
    }
}

fn numeric(script: &Script<'_>, found: &mut Found, call: &Call<'_>) {
    for three in call.args().windows(3) {
        let [left, operator, right] = three else {
            continue;
        };
        if !matches!(
            operator.literal.as_deref(),
            Some("-eq" | "-ne" | "-lt" | "-le" | "-gt" | "-ge")
        ) {
            continue;
        }
        for side in [left, right] {
            let is_number = side
                .literal
                .as_deref()
                .is_none_or(|text| text.ends_with(']') || text.trim().parse::<i64>().is_ok());
            if !is_number {
                found.add(
                    2170,
                    script.span(side.id),
                    "this comparison is for whole numbers, = compares texts",
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_test_takes_one_file() {
        assert_eq!(
            places(2144, "bash", "[ ! -f $a/*.b ]; [ -f \"*.b\" ]; [ -n *.b ]"),
            ["1:8-1:14"]
        );
    }

    #[test]
    fn echo_does_not_always_read_escapes() {
        assert_eq!(
            places(2028, "bash", "echo \"a\\n\"; echo -e \"a\\n\"; echo 'b\\t'"),
            ["1:6-1:11", "1:33-1:38"]
        );
        assert_eq!(
            places(2028, "sh", "echo '- a\\n'; echo a -e 'b\\n'"),
            [""; 0]
        );
        assert_eq!(places(2028, "dash", "echo 'a\\n'"), [""; 0]);
    }

    #[test]
    fn an_empty_value_must_not_remove_the_system() {
        assert_eq!(
            places(2115, "bash", "rm -rf \"$a\"/* \"$a/$b\" \"$a/c\" ${a:?x}/*"),
            ["1:8-1:14", "1:15-1:22"]
        );
    }

    #[test]
    fn a_division_comes_last() {
        assert_eq!(
            places(
                2017,
                "bash",
                "echo $((a / b * c)) $((a * b / c)) $((a / 8 * 8))"
            ),
            ["1:11-1:12"]
        );
    }

    #[test]
    fn texts_are_not_numbers() {
        assert_eq!(
            places(2170, "bash", "[ \"$a\" -eq \"b\" ]; [ $a -eq 1 ]"),
            ["1:12-1:15"]
        );
    }
}
