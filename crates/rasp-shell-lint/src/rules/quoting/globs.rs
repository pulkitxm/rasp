use rasp_shell::Token;
use rasp_shell::ast::{Command, Loop, SubstForm, TestExpr, Word, WordPart};

use crate::commands::Arg;
use crate::found::{Edit, Found};
use crate::script::Script;
use crate::tree::{Id, Node, Role, offset};
use crate::words;

pub(super) fn may_be_options(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls() {
        if call.is(&["echo", "printf", "["]) {
            continue;
        }
        for arg in call.args().iter().take_while(|arg| !arg.is("--")) {
            let Some(WordPart::Lit(lit)) = arg.word.and_then(|word| word.parts.first()) else {
                continue;
            };
            if lit.value.starts_with(['*', '?']) {
                let start = offset(lit.pos);
                found.add(
                    2035,
                    (start, start + 1),
                    "a file whose name starts with - is taken for an option: write ./ in front of the pattern, or -- before it",
                );
            }
        }
    }
}

pub(super) fn assigned(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        let is_value = script.tree.role(id) == Role::Value
            && script.tree.parent(id).is_some_and(|parent| {
                matches!(script.tree.node(parent), Some(Node::Assign(assign)) if !assign.naked)
            });
        if is_value && words::is_glob(word) {
            found.add(
                2125,
                script.span(id),
                "a file pattern is not expanded in an assignment: use an array, or quote it",
            );
        }
    }
}

const TAKES_PATTERN: &[&str] = &[
    "-name",
    "-iname",
    "-path",
    "-ipath",
    "-wholename",
    "-iwholename",
    "-regex",
    "-iregex",
    "-lname",
    "-ilname",
];

pub(super) fn given_to_find(script: &Script<'_>, found: &mut Found) {
    for call in script.utilities(&["find"]) {
        for pair in call.args().windows(2) {
            if let [option, pattern] = pair
                && TAKES_PATTERN.iter().any(|name| option.is(name))
                && pattern.word.is_some_and(words::is_glob)
            {
                found.add(
                    2061,
                    script.span(pattern.id),
                    "the shell expands this pattern before find sees it: quote it",
                );
            }
        }
    }
}

pub(super) fn given_to_tr(script: &Script<'_>, found: &mut Found) {
    for call in script.utilities(&["tr"]) {
        for arg in call.args() {
            if arg.word.is_some_and(words::is_glob) {
                found.add(
                    2060,
                    script.span(arg.id),
                    "the shell expands this pattern before tr sees it: quote it",
                );
            }
        }
    }
}

pub(super) fn given_to_grep(script: &Script<'_>, found: &mut Found) {
    for call in script.utilities(&["grep"]) {
        let parsed = call.parsed();
        let given = parsed
            .flag(&["e", "regexp"])
            .and_then(|flag| flag.value)
            .or_else(|| {
                parsed
                    .operands
                    .first()
                    .copied()
                    .filter(|_| !parsed.has(&["f", "file"]))
            });
        let Some(pattern) = given else {
            continue;
        };
        if pattern.word.is_some_and(words::is_glob) {
            found.add(
                2062,
                script.span(pattern.id),
                "the shell expands this pattern before grep sees it: quote it",
            );
        }
        if !parsed.has(&["F", "fixed-strings"]) && looks_like_glob(pattern) {
            found.add(
                2063,
                script.span(pattern.id),
                "grep reads regular expressions, where * repeats what stands before it: .* matches anything",
            );
        }
    }
}

fn looks_like_glob(arg: &Arg<'_>) -> bool {
    let text = match (&arg.literal, arg.word) {
        (Some(text), _) => text.to_string(),
        (None, Some(word)) => words::with_holes(word, '\0'),
        _ => return false,
    };
    text.starts_with('*') || text == "^*" || {
        let mut letters = text.chars();
        letters
            .next()
            .is_some_and(|first| first.is_alphanumeric() || matches!(first, '/' | '_'))
            && letters.next() == Some('*')
            && letters.next().is_none()
    }
}

pub(super) fn matched(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        if script.tree.role(id) == Role::Pattern && is_expanded(word) && !words::is_glob(word) {
            found.add(
                2254,
                script.span(id),
                "special characters in this value act as a pattern, unless it is in double quotes",
            );
        }
    }
    for (_, test) in script.tests() {
        let TestExpr::Binary(test) = test else {
            continue;
        };
        if matches!(test.op, Token::Assgn | Token::Equal | Token::Nequal)
            && let TestExpr::Word(word) = &test.y
            && let [WordPart::Param(param)] = word.parts.as_slice()
        {
            found.add(
                2053,
                (offset(param.pos()), offset(param.end())),
                "special characters in this value act as a pattern: put it in double quotes to compare the text",
            );
        }
    }
}

fn is_expanded(word: &Word) -> bool {
    word.parts
        .iter()
        .any(|part| matches!(part, WordPart::Param(_) | WordPart::Cmd(_)))
}

pub(super) fn looped_over(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        if script.tree.role(id) != Role::ForItem || !words::is_glob(word) {
            continue;
        }
        for part in script.tree.children(id) {
            if let Some(Node::Part(WordPart::Param(_) | WordPart::Cmd(_))) = script.tree.node(part)
            {
                found.add(
                    2231,
                    script.span(part),
                    "a path with spaces falls apart here: put this in double quotes and leave the pattern outside",
                );
            }
        }
    }
}

pub(super) fn cut_off(script: &Script<'_>, found: &mut Found) {
    for (id, part) in script.parts() {
        if !matches!(part, WordPart::Param(_) | WordPart::Cmd(_))
            || script.tree.role(id) != Role::Part
        {
            continue;
        }
        let is_cut = script.tree.parent(id).is_some_and(|word| {
            matches!(
                script.tree.role(word),
                Role::ParamWord(Token::Hash | Token::DblHash | Token::Perc | Token::DblPerc)
            )
        });
        if is_cut {
            let span = script.span(id);
            found.fixed(
                2295,
                span,
                "special characters in this value act as a pattern, unless it has double quotes of its own",
                Edit::around(span, "\""),
            );
        }
    }
}

pub(super) fn loops(script: &Script<'_>, found: &mut Found) {
    for (id, command) in script.commands() {
        let Command::For(clause) = command else {
            continue;
        };
        let Loop::Words(iter) = &clause.header else {
            continue;
        };
        let [word] = iter.items.as_slice() else {
            continue;
        };
        let Some(item) = script
            .tree
            .children(id)
            .find(|id| script.tree.role(*id) == Role::ForItem)
            .filter(|_| !clause.select)
        else {
            continue;
        };
        if let [WordPart::Cmd(_)] = word.parts.as_slice() {
            output(script, item, found);
        } else if stays_whole(&word.parts) && !is_other_list(word) {
            found.add(
                2043,
                script.span(item),
                "this loop runs once, because its list is one fixed word",
            );
        }
    }
}

fn is_other_list(word: &Word) -> bool {
    words::is_glob(word)
        || words::has_braces(word)
        || match word.parts.as_slice() {
            [WordPart::Lit(lit)] => lit.value.contains(','),
            [WordPart::Single(_)] => true,
            [WordPart::Double(quoted)] => quoted.parts.iter().any(|part| match part {
                WordPart::Lit(lit) => lit.value.contains('*'),
                WordPart::Param(_) | WordPart::Cmd(_) => true,
                _ => false,
            }),
            _ => false,
        }
}

fn stays_whole(parts: &[WordPart]) -> bool {
    parts.iter().all(|part| match part {
        WordPart::Lit(_) | WordPart::Single(_) | WordPart::Arithm(_) => true,
        WordPart::Double(quoted) => !quoted.parts.iter().any(|part| {
            matches!(part, WordPart::Param(param)
                if words::is_every_element(param) || param.names.is_some())
        }),
        _ => false,
    })
}

const READS_LINES: &[&str] = &["awk", "cat", "cut", "egrep", "fgrep", "grep", "sed", "sort"];

fn output(script: &Script<'_>, item: Id, found: &mut Found) {
    let Some(part) = script.tree.children(item).next() else {
        return;
    };
    let mut stmts = script.tree.children(part);
    let (Some(stmt), None) = (stmts.next(), stmts.next()) else {
        return;
    };
    let span = script.span(item);
    let stages = script.pipeline(stmt);
    let calls: Vec<_> = stages
        .iter()
        .filter_map(|stmt| script.call_of(*stmt))
        .collect();
    if calls.len() != stages.len() || calls.iter().any(|call| call.at > 0) {
        return;
    }
    if let [call] = calls.as_slice() {
        if script.is_negated(stmt) {
            return;
        }
        if call.is(&["find"]) {
            found.add(
                2044,
                span,
                "file names with spaces fall apart in this loop: use find -exec, or read the names in a while loop",
            );
            return;
        }
        if call.is(&["ls"]) {
            let has_option = call.args().iter().any(|arg| arg.starts_with("-"));
            let level = if has_option {
                crate::Level::Warning
            } else {
                crate::Level::Error
            };
            found.at_level(
                2045,
                level,
                span,
                "file names with spaces fall apart in this loop: go through a pattern such as ./* in place of ls",
            );
            return;
        }
    }
    if calls.iter().all(|call| call.is(READS_LINES)) {
        found.add(
            2013,
            span,
            "this loop goes through words, not lines: use a while read loop for lines",
        );
    }
}

const RUNS: &[&str] = &["-exec", "-execdir", "-ok", "-okdir"];

pub(super) fn run_too_early(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["find"]) {
        let mut is_run = false;
        for arg in call.args() {
            if RUNS.iter().any(|name| arg.is(name)) {
                is_run = true;
            } else if arg.is(";") || arg.is("+") {
                is_run = false;
            } else if is_run {
                for part in script.tree.children(arg.id) {
                    if let Some(Node::Part(WordPart::Cmd(_))) = script.tree.node(part) {
                        found.add(
                            2014,
                            script.span(part),
                            "this runs once, before find starts, and not for each file: use -exec sh -c for that",
                        );
                    }
                }
            }
        }
    }
}

pub(super) fn ranges(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        let is_evaluated = matches!(script.tree.role(id), Role::Arg(_))
            && script
                .tree
                .parent(id)
                .and_then(|command| script.call(command))
                .is_some_and(|call| call.is(&["eval"]));
        if is_evaluated {
            continue;
        }
        let mut open = None;
        let mut dots = false;
        let mut is_changing = false;
        for part in &word.parts {
            let WordPart::Lit(lit) = part else {
                is_changing |= match part {
                    WordPart::Cmd(subst) => subst.form != SubstForm::Backquotes,
                    _ => true,
                };
                continue;
            };
            let base = offset(lit.pos);
            let mut letters = lit.value.char_indices().peekable();
            while let Some((at, letter)) = letters.next() {
                match letter {
                    '\\' => _ = letters.next(),
                    '{' => (open, dots, is_changing) = (Some(base + at), false, false),
                    ',' => open = None,
                    '.' if letters.peek().is_some_and(|(_, next)| *next == '.') => dots = true,
                    '}' => {
                        if let Some(start) = open.take()
                            && dots
                            && is_changing
                        {
                            found.add(
                                2051,
                                (start, base + at + 1),
                                "a list in braces is made before values are filled in: use a counting for loop, or seq",
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{Folder, findings, fixed, places};

    #[test]
    fn a_pattern_may_name_an_option() {
        assert_eq!(
            places(2035, "bash", "a *.b -- *; rm c ?d; echo *; ls ./* \"\"*"),
            ["1:3-1:4", "1:18-1:19"]
        );
    }

    #[test]
    fn patterns_belong_in_quotes() {
        assert_eq!(
            places(2125, "bash", "x=*.a; x=\"*\"; x=(*); export y=a?"),
            ["1:3-1:6", "1:31-1:33"]
        );
        assert_eq!(
            places(2061, "bash", "find *a -name *.b -o -path '*c'"),
            ["1:15-1:18"]
        );
        assert_eq!(places(2060, "bash", "tr [a-z] '[A-Z]'"), ["1:4-1:9"]);
        assert_eq!(
            places(2062, "bash", "grep a* b*; grep -e c* d; grep -f e f*"),
            ["1:6-1:8", "1:21-1:23"]
        );
    }

    #[test]
    fn grep_does_not_read_file_patterns() {
        for (text, count) in [
            ("grep '*a' b", 1),
            ("grep 'a*' b", 1),
            ("grep \"*$a\" b", 1),
            ("grep 'ab*' b", 0),
            ("grep '^a*' b", 0),
            ("grep -F '*a' b", 0),
            ("grep 'a.*b' b", 0),
        ] {
            assert_eq!(places(2063, "bash", text).len(), count, "{text}");
        }
    }

    #[test]
    fn a_value_acts_as_a_pattern() {
        assert_eq!(
            places(2254, "bash", "case a in $b|\"$c\"|$d*|e$f) ;; esac"),
            ["1:11-1:13", "1:23-1:26"]
        );
        assert_eq!(
            places(2053, "bash", "[[ a = $b && a != \"$c\" && $d = e$f ]]"),
            ["1:8-1:10"]
        );
        assert_eq!(
            places(2231, "bash", "for i in $a/* \"$b\"/* $c; do :; done"),
            ["1:10-1:12"]
        );
        assert_eq!(
            fixed(2295, "bash", "echo \"${a#$b}${a%\"$c\"}\""),
            "echo \"${a#\"$b\"}${a%\"$c\"}\""
        );
    }

    #[test]
    fn values_come_too_late_or_too_early() {
        assert_eq!(
            places(2014, "bash", "find $(a) -exec b $(c {}) \\; -name $(d)"),
            ["1:19-1:26"]
        );
        assert_eq!(
            places(2051, "bash", "a {1..$b} {1..5} {$c,d} \"{1..$b}\""),
            ["1:3-1:10"]
        );
    }

    #[test]
    fn some_lists_do_not_fit_a_loop() {
        for (code, list, count) in [
            (2043, "a", 1),
            (2043, "\"a b\"", 1),
            (2043, "'a b'", 0),
            (2043, "a,b", 0),
            (2043, "a b", 0),
            (2043, "\"$a\"", 0),
            (2043, "*.a", 0),
            (2044, "$(find .)", 1),
            (2044, "$(find . | sort)", 0),
            (2045, "`ls a`", 1),
            (2013, "$(cat a | grep b)", 1),
            (2013, "$(cat a | tr b c)", 0),
        ] {
            let text = format!("for i in {list}; do :; done");
            assert_eq!(places(code, "bash", &text).len(), count, "{text}");
        }
        let level = |text| findings(2045, "bash", text, &Folder(&[]))[0].level;
        assert_eq!(
            level("for i in $(ls -1); do :; done"),
            crate::Level::Warning
        );
        assert_eq!(level("for i in $(ls a); do :; done"), crate::Level::Error);
    }
}
