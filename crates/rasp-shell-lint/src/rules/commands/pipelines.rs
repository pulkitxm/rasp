use rasp_shell::Token;
use rasp_shell::ast::{Word, WordPart};

use super::whole;
use crate::commands::Call;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node};
use crate::words;

fn pipelines(script: &Script<'_>) -> Vec<Vec<Id>> {
    let tree = &script.tree;
    script
        .commands()
        .filter(|(id, _)| script.is_pipe(*id))
        .filter_map(|(id, _)| tree.parent(id))
        .filter(|stmt| {
            tree.parent(*stmt)
                .is_none_or(|command| !script.is_pipe(command))
        })
        .map(|stmt| script.pipeline(stmt))
        .collect()
}

fn direct<'s, 'a>(script: &'s Script<'a>, stmt: Id, name: &str) -> Option<&'s Call<'a>> {
    script
        .call_of(stmt)
        .filter(|call| call.at == 0 && call.name == name)
}

pub(super) fn neighbours(script: &Script<'_>, found: &mut Found) {
    for stages in pipelines(script) {
        for pair in stages.windows(2) {
            let [stmt, next] = pair else {
                continue;
            };
            if let Some(ps) = direct(script, *stmt, "ps") {
                if direct(script, *next, "grep").is_some()
                    && !ps.with_options("", &[]).has(&["p", "q", "pid"])
                {
                    found.add(
                        2009,
                        whole(script, ps),
                        "searching the output of ps also finds the search itself, pgrep does not",
                    );
                }
            } else if let Some(ls) = direct(script, *stmt, "ls") {
                listed(script, found, ls, *next);
            } else if let Some(grep) = direct(script, *stmt, "grep") {
                counted(script, found, grep, *next);
            }
        }
    }
}

fn listed(script: &Script<'_>, found: &mut Found, ls: &Call<'_>, next: Id) {
    if direct(script, next, "grep").is_some() {
        if let Some(name) = ls.command() {
            found.add(
                2010,
                script.span(name.id),
                "ls changes unusual file names on the way to grep, a file pattern keeps them",
            );
        }
    } else if direct(script, next, "xargs").is_none() && !ls.with_options("", &[]).has(&["N"]) {
        found.add(
            2012,
            whole(script, ls),
            "ls changes unusual file names in its output, find passes them on as they are",
        );
    }
}

fn counted(script: &Script<'_>, found: &mut Found, grep: &Call<'_>, next: Id) {
    let Some(wc) = direct(script, next, "wc") else {
        return;
    };
    let counts = wc.with_options("", &[]).flags;
    let only_lines = !counts.is_empty()
        && counts
            .iter()
            .all(|flag| matches!(flag.name.as_ref(), "l" | "lines"));
    let finds_other_lines = grep.with_options("", &[]).has(&[
        "A",
        "B",
        "C",
        "L",
        "R",
        "l",
        "o",
        "r",
        "after-context",
        "before-context",
        "context",
        "files-with-matches",
        "files-without-match",
        "only-matching",
        "recursive",
    ]);
    if only_lines && !finds_other_lines {
        found.add(
            2126,
            whole(script, grep),
            "grep -c counts the lines itself, without wc",
        );
    }
}

pub(super) fn single_files(script: &Script<'_>, found: &mut Found) {
    for stages in pipelines(script) {
        let Some((_, before)) = stages.split_last() else {
            continue;
        };
        for cat in before
            .iter()
            .filter_map(|stmt| direct(script, *stmt, "cat"))
        {
            if let [file] = cat.args()
                && file.word.is_some_and(|word| !words::is_glob(word))
                && !file.is_split()
                && !file.word.is_some_and(is_many)
                && !file.starts_with("-")
            {
                found.add(
                    2002,
                    script.span(file.id),
                    "the next command can read this file itself, with < file or as its argument",
                );
            }
        }
    }
}

fn is_many(word: &Word) -> bool {
    words::only_param(word).is_some_and(words::is_every_element)
}

pub(super) fn lists_of_files(script: &Script<'_>, found: &mut Found) {
    for stages in pipelines(script) {
        for pair in stages.windows(2) {
            let [stmt, next] = pair else {
                continue;
            };
            let Some(xargs) = direct(script, *next, "xargs") else {
                continue;
            };
            if xargs.parsed().has(&["0", "null", "d", "delimiter"]) {
                continue;
            }
            if let Some(find) = direct(script, *stmt, "find") {
                let is_safe = find.args().iter().any(|arg| {
                    arg.literal
                        .as_deref()
                        .is_some_and(|text| text == "-print0" || text.starts_with("-printf"))
                });
                if !is_safe {
                    found.add(
                        2038,
                        whole(script, find),
                        "xargs splits file names at spaces, find -print0 with xargs -0 keeps them whole",
                    );
                }
            } else if let Some(ls) = direct(script, *stmt, "ls")
                && let Some(name) = ls.command()
            {
                found.add(
                    2011,
                    script.span(name.id),
                    "xargs splits the names that ls prints at spaces, find -print0 with xargs -0 keeps them whole",
                );
            }
        }
    }
}

pub(super) fn lengths(script: &Script<'_>, found: &mut Found) {
    for stages in pipelines(script) {
        if let [first, last] = stages.as_slice()
            && let Some(echo) = direct(script, *first, "echo")
            && let [text] = echo.args()
            && text.word.is_some_and(is_one_value)
            && let Some(wc) = direct(script, *last, "wc")
            && let [option] = wc.args()
            && (option.is("-c") || option.is("-m"))
        {
            let (start, _) = whole(script, echo);
            let (_, end) = whole(script, wc);
            found.add(
                2000,
                (start, end),
                "the shell knows the length of a value, as ${#name}",
            );
        }
    }
}

pub(super) fn replacements(script: &Script<'_>, found: &mut Found) {
    if script.dialect.is_posix() {
        return;
    }
    let message = "the shell can replace text itself, with ${name/from/to}";
    for stages in pipelines(script) {
        if let [first, last] = stages.as_slice()
            && let Some(echo) = direct(script, *first, "echo")
            && let [text] = echo.args()
            && text.word.is_some_and(is_one_value)
            && let Some(sed) = direct(script, *last, "sed")
            && replaces_once(sed)
        {
            let (start, _) = whole(script, echo);
            let (_, end) = whole(script, sed);
            found.add(2001, (start, end), message);
        }
    }
    for sed in script.named(&["sed"]).filter(|call| call.at == 0) {
        let reads_text = script.tree.children(sed.stmt).any(|child| {
            matches!(script.tree.node(child), Some(Node::Redirect(redirect))
                if redirect.op == Token::WordHdoc)
        });
        if reads_text && replaces_once(sed) {
            found.add(2001, whole(script, sed), message);
        }
    }
}

fn is_one_value(word: &Word) -> bool {
    let is_value = |part: &WordPart| {
        matches!(
            part,
            WordPart::Param(_) | WordPart::Cmd(_) | WordPart::Arithm(_)
        )
    };
    match word.parts.as_slice() {
        [WordPart::Double(quoted)] => matches!(quoted.parts.as_slice(), [part] if is_value(part)),
        [part] => is_value(part),
        _ => false,
    }
}

fn replaces_once(sed: &Call<'_>) -> bool {
    let program = match sed.args() {
        [program] => program,
        [option, program] if option.is("-e") => program,
        _ => return false,
    };
    let Some(text) = program.word.map(|word| words::with_holes(word, '\0')) else {
        return false;
    };
    let mut letters = text.chars();
    if letters.next() != Some('s') {
        return false;
    }
    letters.next().is_some_and(|separator| {
        separator != '\0' && !text.contains('\n') && letters.as_str().split(separator).count() == 3
    })
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn ps_and_ls_are_not_for_searching() {
        assert_eq!(
            places(
                2009,
                "bash",
                "ps aux 2>&1 | grep a; ps -fp 1 | grep a; ps | a"
            ),
            ["1:1-1:12"]
        );
        assert_eq!(
            places(2010, "bash", "a | ls -l | grep b; ls | egrep a"),
            ["1:5-1:7"]
        );
        assert_eq!(
            places(
                2012,
                "bash",
                "ls -l a | wc -l; ls | xargs b; ls -N | b; ls | grep b; a | ls"
            ),
            ["1:1-1:8"]
        );
    }

    #[test]
    fn grep_counts_lines_itself() {
        assert_eq!(
            places(
                2126,
                "sh",
                "a | grep b 2>c | wc -l; grep a | wc -lw; grep -o a | wc -l"
            ),
            ["1:5-1:15"]
        );
        assert_eq!(places(2126, "sh", "grep a | sort | wc -l"), [""; 0]);
    }

    #[test]
    fn one_replacement_needs_no_sed() {
        assert_eq!(
            places(2001, "bash", "a=$(echo \"$b\" | sed -e 's/c/d/g')"),
            ["1:5-1:33"]
        );
        assert_eq!(places(2001, "bash", "sed s/a/b/ <<< $c | d"), ["1:1-1:18"]);
        for text in [
            "echo a$b | sed 's/a/b/'",
            "echo $b | sed 's/a/b/;s/c/d/'",
            "echo $b | sed -n 's/a/b/p'",
            "echo $b | sed 's/a/b/' | c",
            "echo $b | sed '/a/d'",
        ] {
            assert_eq!(places(2001, "bash", text), [""; 0], "{text}");
        }
        assert_eq!(places(2001, "sh", "echo $a | sed 's/a/b/'"), [""; 0]);
    }
}
