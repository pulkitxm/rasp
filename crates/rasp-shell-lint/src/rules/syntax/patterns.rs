use std::collections::HashMap;

use rasp_shell::ast::{CaseClause, Command, SubstForm, Word, WordPart};

use super::behind_blanks;
use crate::Lines;
use crate::dialect::Dialect;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Role};
use crate::words;

pub(super) fn check(script: &Script<'_>, found: &mut Found) {
    let lines = Lines::new(script.text);
    for (id, command) in script.commands() {
        let Command::Case(clause) = command else {
            continue;
        };
        if let Some(word) = script
            .tree
            .children(id)
            .find(|id| script.tree.role(*id) == Role::CaseWord)
            && words::literal(&clause.word).is_some()
        {
            found.add(
                2194,
                script.span(word),
                "this word never changes, a $ may be missing",
            );
        }
        let (start, end) = script.span(id);
        let mut end = behind_blanks(script, end);
        let rest = script.text.get(end..).unwrap_or_default();
        if rest.starts_with('#') {
            end += rest.find('\n').unwrap_or(rest.len());
        }
        let span = (start, end);
        ends(script, span, clause, found);
        if !patterns(script, id, clause)
            .any(|(_, _, word)| matches!(shape(word).as_slice(), [Piece::Any]))
        {
            found.add(
                2249,
                span,
                "no pattern catches everything else, add *) even if it only reports an error",
            );
        }
        overlaps(script, id, clause, &lines, found);
    }
}

pub(super) fn without_subshell(script: &Script<'_>, found: &mut Found) {
    if matches!(script.dialect, Dialect::Bash | Dialect::Ksh) {
        return;
    }
    for (id, part) in script.parts() {
        if matches!(part, WordPart::Cmd(subst) if matches!(subst.form, SubstForm::TempFile | SubstForm::ReplyVar))
        {
            found.add(
                2127,
                script.span(id),
                "only bash and ksh know ${ command; }, write $(command)",
            );
        }
    }
}

fn ends(script: &Script<'_>, span: (usize, usize), clause: &CaseClause, found: &mut Found) {
    let needs_more = clause.items.iter().any(|item| {
        item.op_pos.is_valid()
            && match item.op.text() {
                ";&" => script.dialect.is_posix(),
                ";;&" => script.dialect != Dialect::Bash,
                _ => false,
            }
    });
    if needs_more {
        found.add(
            2127,
            span,
            "this shell does not know ;& and ;;&, only bash knows both and ksh knows ;&",
        );
    }
}

fn patterns<'c>(
    script: &Script<'_>,
    id: Id,
    clause: &'c CaseClause,
) -> impl Iterator<Item = (bool, Id, &'c Word)> {
    let tree = &script.tree;
    tree.children(id)
        .filter(|id| tree.role(*id) == Role::Item)
        .zip(&clause.items)
        .flat_map(|(id, item)| {
            let stops = !item.op_pos.is_valid() || item.op.text() == ";;";
            tree.children(id)
                .filter(|id| tree.role(*id) == Role::Pattern)
                .zip(&item.patterns)
                .map(move |(id, word)| (stops, id, word))
                .collect::<Vec<_>>()
        })
}

fn overlaps(
    script: &Script<'_>,
    id: Id,
    clause: &CaseClause,
    lines: &Lines<'_>,
    found: &mut Found,
) {
    let known: Vec<((usize, usize), Vec<Piece>)> = patterns(script, id, clause)
        .filter(|(stops, ..)| *stops)
        .map(|(_, id, word)| (script.span(id), shape(word)))
        .collect();
    let mut next_same: HashMap<&[Piece], usize> = HashMap::new();
    let mut repeats = vec![None; known.len()];
    for (at, (_, pattern)) in known.iter().enumerate().rev() {
        if let Some(repeat) = repeats.get_mut(at) {
            *repeat = next_same.insert(pattern, at);
        }
    }
    for ((at, (span, pattern)), repeat) in known.iter().enumerate().zip(repeats) {
        if pattern.contains(&Piece::Unknown) || pattern.contains(&Piece::Letter) {
            continue;
        }
        let is_open = pattern
            .iter()
            .any(|piece| matches!(piece, Piece::Any | Piece::One));
        let hidden = if is_open {
            known
                .iter()
                .skip(at + 1)
                .find(|(_, later)| covers(pattern, later))
        } else {
            repeat.and_then(|later| known.get(later))
        };
        if let Some((later, _)) = hidden {
            found.add(
                2221,
                *span,
                format!(
                    "everything the pattern in line {} matches is taken here already",
                    lines.place(later.0).0
                ),
            );
            found.add(
                2222,
                *later,
                format!(
                    "this pattern never matches, the one in line {} comes first",
                    lines.place(span.0).0
                ),
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Piece {
    Exactly(char),
    One,
    Letter,
    Any,
    Unknown,
}

fn shape(word: &Word) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for part in &word.parts {
        match part {
            WordPart::Lit(lit) => open_text(&lit.value, &mut pieces),
            WordPart::Single(quoted) if !quoted.dollar => {
                pieces.extend(quoted.value.chars().map(Piece::Exactly));
            }
            WordPart::Double(quoted) if !quoted.dollar => {
                for part in &quoted.parts {
                    if let WordPart::Lit(lit) = part {
                        pieces.extend(
                            words::unescaped(&lit.value, true)
                                .chars()
                                .map(Piece::Exactly),
                        );
                    } else {
                        pieces.push(Piece::Unknown);
                    }
                }
            }
            _ => pieces.push(Piece::Unknown),
        }
    }
    if matches!(word.parts.first(), Some(WordPart::Lit(lit)) if lit.value.starts_with('~')) {
        pieces.insert(0, Piece::Unknown);
    }
    pieces
}

fn open_text(raw: &str, pieces: &mut Vec<Piece>) {
    let mut rest = raw;
    while let Some(letter) = rest.chars().next() {
        let after = rest.get(letter.len_utf8()..).unwrap_or_default();
        rest = after;
        match letter {
            '\\' => {
                let next = after.chars().next();
                rest = after
                    .get(next.map_or(0, char::len_utf8)..)
                    .unwrap_or_default();
                pieces.extend(next.filter(|next| *next != '\n').map(Piece::Exactly));
            }
            '*' => {
                if pieces.last() != Some(&Piece::Any) {
                    pieces.push(Piece::Any);
                }
            }
            '?' => pieces.push(Piece::One),
            '[' => match closing(after) {
                Some(end) => {
                    rest = after.get(end + 1..).unwrap_or_default();
                    pieces.push(Piece::Letter);
                }
                None => pieces.push(Piece::Exactly('[')),
            },
            _ => pieces.push(Piece::Exactly(letter)),
        }
    }
}

fn closing(inside: &str) -> Option<usize> {
    let negated = usize::from(inside.starts_with(['!', '^']));
    let mut at = negated + usize::from(inside.get(negated..)?.starts_with(']'));
    loop {
        let rest = inside.get(at..)?;
        if let Some(class) = rest.strip_prefix("[:") {
            at += 4 + class.find(":]")?;
        } else if rest.starts_with(']') {
            return Some(at);
        } else {
            at += rest.chars().next()?.len_utf8();
        }
    }
}

fn covers(pattern: &[Piece], other: &[Piece]) -> bool {
    let fixed = pattern
        .iter()
        .take_while(|piece| matches!(piece, Piece::Exactly(_)))
        .count();
    if pattern.get(..fixed) != other.get(..fixed) {
        return false;
    }
    let mut reached = vec![false; other.len() + 1];
    if let Some(start) = reached.first_mut() {
        *start = true;
    }
    for piece in pattern {
        let mut before = false;
        let mut next = Vec::with_capacity(reached.len());
        for (at, is_reached) in reached.iter().enumerate() {
            if *piece == Piece::Any {
                before |= *is_reached;
                next.push(before);
            } else {
                let fits = before
                    && at
                        .checked_sub(1)
                        .and_then(|at| other.get(at))
                        .is_some_and(|other| takes(*piece, *other));
                before = *is_reached;
                next.push(fits);
            }
        }
        reached = next;
    }
    reached.last() == Some(&true)
}

fn takes(piece: Piece, other: Piece) -> bool {
    match piece {
        Piece::One => !matches!(other, Piece::Any | Piece::Unknown),
        _ => piece == other,
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_pattern_behind_a_wider_one_is_reported() {
        for (patterns, wide, hidden) in [
            ("a*) ;; ab) ;; ac", vec!["1:12-1:14"], vec!["1:19-1:21"]),
            (
                "a) ;; b|a|a",
                vec!["1:12-1:13", "1:20-1:21"],
                vec!["1:20-1:21", "1:22-1:23"],
            ),
            ("*a*) ;; *bab*", vec!["1:12-1:15"], vec!["1:20-1:25"]),
            ("?) ;; [ab]", vec!["1:12-1:13"], vec!["1:18-1:22"]),
            ("\"a b\") ;; a\\ b", vec!["1:12-1:17"], vec!["1:22-1:26"]),
            ("a*) ;; a$b", vec!["1:12-1:14"], vec!["1:19-1:22"]),
        ] {
            let text = format!("case $x in {patterns}) ;; esac");
            assert_eq!(places(2221, "bash", &text), wide, "{text}");
            assert_eq!(places(2222, "bash", &text), hidden, "{text}");
        }
        for patterns in [
            "[ab]) ;; a",
            "ab) ;; a?",
            "$a) ;; $a",
            "?*) ;; $a",
            "a*) ;;& ab",
            "?) ;; ''",
            "~) ;; ~",
        ] {
            let text = format!("case $x in {patterns}) ;; esac");
            assert_eq!(places(2221, "bash", &text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_fixed_word_is_reported() {
        assert_eq!(
            places(
                2194,
                "bash",
                "case a in b) ;; esac; case \"a$b\" in c) ;; esac"
            ),
            ["1:6-1:7"]
        );
    }

    #[test]
    fn a_case_without_a_rest_is_reported() {
        assert_eq!(
            places(
                2249,
                "bash",
                "case $a in b) ;; esac; case $a in b|*) ;; esac"
            ),
            ["1:1-1:22"]
        );
    }

    #[test]
    fn endings_that_go_on_need_their_shell() {
        let text = "case $x in a) ;& b) ;; esac";
        assert_eq!(places(2127, "dash", text), ["1:1-1:28"]);
        assert_eq!(places(2127, "ksh", text), [""; 0]);
        assert_eq!(
            places(2127, "ksh", "case $x in a) ;;& b) ;; esac"),
            ["1:1-1:29"]
        );
    }
}
