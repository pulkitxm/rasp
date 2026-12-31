use rasp_shell::ast::{Command, Stmt};
use rasp_shell::{Slip, Stop};

use super::unreadable::{Unreadable, around};
use crate::dialect::Dialect;
use crate::directive::{Applies, Directive, Setting, next_code};
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role, offset};

pub(super) fn check(script: &Script<'_>, found: &mut Found) {
    for directive in script.directives {
        for (at, setting) in &directive.settings {
            match setting {
                Setting::Unknown(key) => found.add(
                    1107,
                    (*at, *at),
                    format!("{key} is not a setting and has no effect"),
                ),
                Setting::Shell(name) if Dialect::from_name(name).is_none() => {
                    let at = at + "shell=".len();
                    found.add(
                        1103,
                        (at, at),
                        format!(
                            "{name} is not a shell known here, name sh, bash, dash, ksh or busybox"
                        ),
                    );
                }
                Setting::NoSwitch(key) => {
                    let code = if key == "external-sources" {
                        1145
                    } else {
                        1146
                    };
                    let at = at + key.len() + 1;
                    found.add(code, (at, at), format!("{key} is either true or false"));
                }
                _ => {}
            }
        }
        let span = (directive.start, directive.start);
        match place(script, directive) {
            Place::BeforeKeyword(_) => found.add(
                1123,
                span,
                "this is no start of a command, put the comment above the whole command",
            ),
            Place::BeforePattern(_) => found.add(
                1124,
                span,
                "this is no start of a command, put the comment above the case or inside the branch",
            ),
            Place::Behind(_) | Place::BehindOperator | Place::BehindHead => found.add(
                1126,
                span,
                "put this comment above its command and not behind it",
            ),
            _ => {}
        }
    }
}

enum Place {
    Fine,
    AtEnd,
    BehindGroup,
    BehindOperator,
    BehindHead,
    Behind(Id),
    BeforeKeyword(usize),
    BeforePattern(Id),
}

fn place(script: &Script<'_>, directive: &Directive) -> Place {
    let tree = &script.tree;
    if directive.wrong.is_some() {
        return Place::Fine;
    }
    let start = directive.start;
    let holds = |id: &Id| {
        let (from, to) = script.span(*id);
        from < start && start < to
    };
    if tree
        .ids()
        .filter(holds)
        .any(|id| matches!(tree.node(id), Some(Node::Array(_))))
    {
        return Place::Fine;
    }
    let before = script.text.get(..start).unwrap_or_default();
    let line = before.rsplit('\n').next().unwrap_or_default().trim();
    let code = before.trim_end();
    let next = next_code(script.text, directive.end);
    let is_new = line.is_empty() && !code.ends_with('\\')
        || line.ends_with(['{', '(', ';', '`'])
        || line.ends_with('&') && !line.ends_with("&&")
        || ["then", "do", "else"]
            .iter()
            .any(|word| line.ends_with(word));
    if !is_new && !line.ends_with(";;") {
        return behind(script, start, line);
    }
    if directive.applies != Applies::Nowhere {
        return Place::Fine;
    }
    let case = tree
        .ids()
        .filter(holds)
        .filter(|id| matches!(tree.node(*id), Some(Node::Command(Command::Case(_)))))
        .last();
    let between = code.ends_with(";;") || code.ends_with(";&") || code.ends_with(" in");
    match case.filter(|_| between) {
        Some(case) => Place::BeforePattern(case),
        None if next == script.text.len() => Place::AtEnd,
        None => Place::BeforeKeyword(next),
    }
}

fn behind(script: &Script<'_>, start: usize, line: &str) -> Place {
    if line.ends_with("&&") || line.ends_with('|') {
        return Place::BehindOperator;
    }
    let ends_here = |stmt: &Stmt, id: Id| {
        let end = script.span(id).1;
        !stmt.semicolon.is_valid()
            && script
                .text
                .get(end..start)
                .is_some_and(|gap| gap.trim_matches([' ', '\t', '\\', '\n']).is_empty())
    };
    let ended = script
        .stmts()
        .filter(|(id, stmt)| ends_here(stmt, *id))
        .last();
    match ended {
        Some((id, stmt)) => match &stmt.cmd {
            Some(Command::Call(call)) if call.args.is_empty() => Place::BehindHead,
            Some(Command::Call(_) | Command::Decl(_) | Command::Let(_)) | None => Place::Behind(id),
            Some(_) => Place::BehindGroup,
        },
        None if line.ends_with(" in") => Place::BehindHead,
        None => Place::Fine,
    }
}

pub(super) fn stops(script: &Script<'_>) -> impl Iterator<Item = Unreadable> {
    script
        .directives
        .iter()
        .filter_map(|directive| stop(script, directive))
}

fn stop(script: &Script<'_>, directive: &Directive) -> Option<Unreadable> {
    let start = directive.start;
    let ends = |at: usize, open: Vec<usize>, text: String| {
        Some(Unreadable {
            until: at,
            stop: Some(Stop { at, open, text }),
            slips: Vec::new(),
        })
    };
    if let Some((at, reason)) = directive.wrong.clone() {
        let rest = script.text.get(at..directive.end).unwrap_or_default();
        let is_value = script
            .text
            .get(..at)
            .is_some_and(|text| text.ends_with('='));
        let value = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let at = at + if is_value { value } else { 0 };
        return ends(at, vec![start], reason);
    }
    let misplaced = "a comment for shellcheck cannot stand here".to_owned();
    match place(script, directive) {
        Place::Fine | Place::BehindHead => None,
        Place::AtEnd => ends(script.text.len(), Vec::new(), misplaced),
        Place::BehindGroup => Some(Unreadable {
            until: start,
            stop: None,
            slips: vec![
                (Slip::Extra, (start, start)),
                (Slip::ExtraWord, (start, start + 1)),
            ],
        }),
        Place::BehindOperator => ends(directive.end, vec![start], misplaced),
        Place::Behind(id) => {
            let outer = around(script, id).into_iter();
            ends(
                directive.end,
                outer.chain([script.span(id).0]).collect(),
                misplaced,
            )
        }
        Place::BeforePattern(case) => ends(start + 2, vec![script.span(case).0, start], misplaced),
        Place::BeforeKeyword(next) => {
            let rest = script.text.get(next..).unwrap_or_default();
            let word = rest
                .find(|letter: char| letter.is_whitespace() || letter == ';')
                .unwrap_or(rest.len());
            let at = super::behind_blanks(script, next + word);
            ends(at, inside(script, start), misplaced)
        }
    }
}

fn inside(script: &Script<'_>, start: usize) -> Vec<usize> {
    let tree = &script.tree;
    let holder = tree
        .ids()
        .filter(|id| {
            let (from, to) = script.span(*id);
            let is_open =
                matches!(tree.node(*id), Some(Node::Command(_))) || tree.role(*id) == Role::Elif;
            is_open && from < start && start < to
        })
        .last();
    let Some(holder) = holder else {
        return Vec::new();
    };
    let from = script.span(holder).0;
    let then = match tree.node(holder) {
        Some(Node::Command(Command::If(clause))) => Some(offset(clause.then_pos)),
        Some(Node::Elif(clause)) => Some(offset(clause.then_pos)),
        _ => None,
    };
    then.map_or_else(
        || around(script, holder).into_iter().chain([from]).collect(),
        |then| vec![from, then],
    )
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    fn all(text: &str) -> Vec<String> {
        [
            1009, 1070, 1072, 1073, 1103, 1107, 1123, 1124, 1126, 1141, 1145, 1146,
        ]
        .iter()
        .flat_map(|code| {
            places(*code, "bash", text)
                .into_iter()
                .map(move |place| format!("{code}@{}", place.split('-').next().unwrap()))
        })
        .collect()
    }

    #[test]
    fn settings_that_are_not_known_are_reported() {
        assert_eq!(all("# shellcheck foo=bar\na"), ["1107@1:14"]);
        assert_eq!(all("# shellcheck shell=foo\na"), ["1103@1:20"]);
        assert_eq!(
            all("# shellcheck disable=foo\na"),
            ["1072@1:25", "1073@1:1"]
        );
        assert_eq!(all("# shellcheck disable\na"), ["1072@1:21", "1073@1:1"]);
        assert_eq!(all("# shellcheck external-sources=x\na"), ["1145@1:31"]);
        assert_eq!(all("# shellcheck extended-analysis=x\na"), ["1146@1:32"]);
        assert_eq!(all("# shellcheck enable=foo\na"), [""; 0]);
    }

    #[test]
    fn a_comment_behind_a_command_is_reported() {
        let line = "# shellcheck disable=SC2086";
        for (text, wanted) in [
            (
                format!("a {line}"),
                vec!["1072@1:30", "1073@1:1", "1126@1:3"],
            ),
            (
                format!("a && {line}\nb"),
                vec!["1072@1:33", "1073@1:6", "1126@1:6"],
            ),
            (
                format!("{{ b {line}\n}}"),
                vec!["1009@1:1", "1072@1:32", "1073@1:3", "1126@1:5"],
            ),
            (format!("{{ b; }} {line}\nc"), vec!["1070@1:8", "1141@1:8"]),
            (format!("a=b {line}"), vec!["1126@1:5"]),
            (
                format!("case $a in {line}\nb) c;;\nesac"),
                vec!["1126@1:12"],
            ),
            (format!("a; {line}\n"), vec!["1072@2:1"]),
            (
                format!("a {line}\nb"),
                vec!["1072@1:30", "1073@1:1", "1126@1:3"],
            ),
            (format!("a & {line}\nb"), vec![]),
        ] {
            assert_eq!(all(&text), wanted, "{text}");
        }
    }

    #[test]
    fn a_comment_inside_a_command_is_reported() {
        let line = "# shellcheck disable=SC2086";
        for (text, wanted) in [
            (
                format!("if a; then b\n{line}\nelif c; then d; fi"),
                vec!["1009@1:1", "1072@3:6", "1073@1:7", "1123@2:1"],
            ),
            (
                format!("while a; do b\n{line}\ndone"),
                vec!["1072@3:5", "1073@1:1", "1123@2:1"],
            ),
            (
                format!("case $a in\nb) c;;\n{line}\nd) e;;\nesac"),
                vec!["1009@1:1", "1072@3:3", "1073@3:1", "1124@3:1"],
            ),
            (format!("{line}\n# b\n"), vec![]),
            (format!("{{ {line}\nb; }}"), vec![]),
            (format!("if a; then {line}\nb; fi"), vec![]),
            (format!("case $a in b) {line}\nc;; esac"), vec![]),
            (format!("a=(\n{line}\nb)"), vec![]),
        ] {
            assert_eq!(all(&text), wanted, "{text}");
        }
    }
}
