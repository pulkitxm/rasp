use rasp_shell::Token;
use rasp_shell::ast::{ArithmExpr, TestExpr, Word, WordPart};

use super::direct;
use crate::commands::Call;
use crate::dialect::Dialect;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Node, Role, offset};
use crate::words;

const PATTERN: &str = "this test takes one file, a pattern can stand for none or many";

fn tests_file(operator: &str) -> bool {
    matches!(operator.as_bytes(), [b'-', letter] if b"abcdefghknprstuwxzLOGSN".contains(letter))
}

pub(super) fn patterns_in_tests(script: &Script<'_>, found: &mut Found) {
    for (_, test) in script.tests() {
        if let TestExpr::Unary(unary) = test
            && let TestExpr::Word(word) = &unary.x
            && tests_file(unary.op.text())
            && words::is_glob(word)
        {
            found.add(2144, (offset(word.pos()), offset(word.end())), PATTERN);
        }
    }
    for call in direct(script, &["["]) {
        for pair in call.args().windows(2) {
            let [operator, file] = pair else {
                continue;
            };
            let is_file_test = operator.literal.as_deref().is_some_and(tests_file);
            if is_file_test && file.word.is_some_and(words::is_glob) {
                found.add(2144, script.span(file.id), PATTERN);
            }
        }
    }
}

pub(super) fn escapes(script: &Script<'_>, found: &mut Found) {
    if matches!(script.dialect, Dialect::Dash | Dialect::Busybox) {
        return;
    }
    for call in direct(script, &["echo"]) {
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
        text.split('\\')
            .skip(1)
            .any(|after| after.starts_with(|next| "abefnrtvx01234567".contains(next)))
    };
    word.parts.iter().any(|part| {
        match part {
        WordPart::Lit(lit) => is_escape(&words::unescaped(&lit.value, false)),
        WordPart::Single(quoted) => !quoted.dollar && is_escape(&quoted.value),
        WordPart::Double(quoted) => quoted.parts.iter().any(|part| {
            matches!(part, WordPart::Lit(lit) if is_escape(&words::unescaped(&lit.value, true)))
        }),
        _ => false,
    }
    })
}

const FOLDERS: &[&str] = &[
    "",
    "*",
    "bin",
    "boot",
    "dev",
    "etc",
    "home",
    "lib",
    "media",
    "mnt",
    "opt",
    "proc",
    "root",
    "run",
    "sbin",
    "srv",
    "sys",
    "usr",
    "usr/bin",
    "usr/lib",
    "usr/local",
    "usr/share",
    "var",
];

pub(super) fn removals(script: &Script<'_>, found: &mut Found) {
    for call in script.utilities(&["rm"]) {
        let parsed = call.parsed();
        let removes_folders = parsed.has(&["r", "R", "recursive"]);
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
            WordPart::Cmd(_) => has_value = true,
            _ => return false,
        }
    }
    has_value
        && path.strip_prefix('/').is_some_and(|rest| {
            FOLDERS.contains(
                &rest
                    .strip_suffix("/*")
                    .unwrap_or(rest)
                    .trim_end_matches('/'),
            )
        })
}

pub(super) fn divisions(script: &Script<'_>, found: &mut Found) {
    if script.dialect == Dialect::Ksh {
        return;
    }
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
            && !script.tree.with_ancestors(id).any(|around| {
                matches!(
                    script.tree.role(around),
                    Role::SliceOffset | Role::SliceLength
                )
            })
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
    for call in direct(script, &["["]) {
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
            let text = side.word.map(|word| words::with_holes(word, '\0'));
            let is_number = text.is_none_or(|text| {
                let text = text.replace('\0', "");
                text.is_empty() || text.ends_with(']') || text.trim().parse::<f64>().is_ok()
            });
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
            places(
                2144,
                "bash",
                "[ ! -f $a/*.b ]; [ -f \"*.b\" ]; test -f *.b; [[ -e a* ]]"
            ),
            ["1:8-1:14", "1:51-1:53"]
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
        assert_eq!(
            places(2115, "bash", "rm $(a)/* $a/$b; rm -r $a/lib* $a/usr/lib"),
            ["1:4-1:10", "1:32-1:42"]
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
            places(2170, "bash", "[ \"$a\" -eq \"b\" ]; [ ${a}b -eq 1.5 ]"),
            ["1:12-1:15", "1:21-1:26"]
        );
    }
}
