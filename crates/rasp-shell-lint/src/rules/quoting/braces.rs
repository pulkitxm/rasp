use rasp_shell::Token;
use rasp_shell::ast::{Lit, TestExpr, Word, WordPart};

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role, offset};

pub(super) fn literal(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        if !shows_braces(script, id) || starts_comment(script, id) {
            continue;
        }
        let names_command = script.tree.role(id) == Role::Arg(0);
        let marks = marks(word);
        let mut at = 0;
        while let Some(mark) = marks.get(at) {
            if mark.sign == '{'
                && let Some(end) = expansion(&marks, at)
            {
                at = end;
                continue;
            }
            let starts_command = names_command && mark.is_first;
            if matches!(mark.sign, '{' | '}') && !starts_command {
                found.add(
                    1083,
                    (mark.place, mark.place),
                    format!(
                        "this {} is an ordinary character here: quote it, or end the command before it",
                        mark.sign
                    ),
                );
            }
            at += 1;
        }
    }
}

fn starts_comment(script: &Script<'_>, id: Id) -> bool {
    script.tree.role(id) == Role::Value && script.source(id).starts_with('#')
}

pub(super) fn separates(word: &Word, lit: &Lit) -> bool {
    let marks = marks(word);
    let inside = offset(lit.pos)..offset(lit.end);
    let mut depth = 0_usize;
    let mut at = 0;
    while let Some(mark) = marks.get(at) {
        let is_inside = inside.contains(&mark.place);
        match mark.sign {
            '{' if expansion(&marks, at).is_some() => {
                depth += 1;
                if is_inside {
                    return true;
                }
            }
            ',' | '}' if depth > 0 => {
                if is_inside {
                    return true;
                }
                depth -= usize::from(mark.sign == '}');
            }
            _ => {}
        }
        at += 1;
    }
    false
}

fn shows_braces(script: &Script<'_>, id: Id) -> bool {
    let tree = &script.tree;
    match tree.role(id) {
        Role::Heredoc
        | Role::Arithm
        | Role::Name
        | Role::ParamWord(_)
        | Role::ReplaceFrom
        | Role::ReplaceTo => false,
        Role::TestWord => !tree.ancestors(id).take(2).any(|parent| {
            matches!(tree.node(parent), Some(Node::Test(TestExpr::Binary(test)))
                if test.op == Token::TsReMatch)
        }),
        _ => true,
    }
}

#[derive(Debug, Clone, Copy)]
struct Mark {
    sign: char,
    place: usize,
    is_first: bool,
}

fn marks(word: &Word) -> Vec<Mark> {
    let mut marks = Vec::new();
    for (index, part) in word.parts.iter().enumerate() {
        let start = offset(part.pos());
        let WordPart::Lit(lit) = part else {
            marks.push(Mark {
                sign: 'x',
                place: start,
                is_first: false,
            });
            continue;
        };
        let mut chars = lit.value.char_indices();
        while let Some((at, letter)) = chars.next() {
            let sign = if letter == '\\' {
                _ = chars.next();
                'x'
            } else {
                letter
            };
            marks.push(Mark {
                sign,
                place: start + at,
                is_first: index == 0 && at == 0,
            });
        }
    }
    marks
}

fn expansion(marks: &[Mark], start: usize) -> Option<usize> {
    let sign = |at: usize| marks.get(at).map(|mark| mark.sign);
    if sign(start + 1) == Some('}') {
        return Some(start + 2);
    }
    let mut is_list = false;
    let mut at = start + 1;
    loop {
        match sign(at)? {
            '}' => return is_list.then_some(at + 1),
            '{' => at = expansion(marks, at)?,
            letter => {
                is_list |= letter == ',' || letter == '.' && sign(at + 1) == Some('.');
                at += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_brace_without_a_list_is_literal() {
        assert_eq!(places(1083, "bash", "a }"), ["1:3-1:3"]);
        assert_eq!(
            places(1083, "bash", "a b{c}; x={"),
            ["1:4-1:4", "1:6-1:6", "1:11-1:11"]
        );
        assert_eq!(places(1083, "bash", "a {{b,c}}").len(), 2);
        assert_eq!(places(1083, "bash", "a {b,{c}}").len(), 4);
        assert_eq!(places(1083, "bash", "a} b"), ["1:2-1:2"]);
    }

    #[test]
    fn the_part_before_a_mistake_is_read() {
        assert_eq!(
            places(1083, "bash", "a }\nif b; then\n c {\n (\nfi"),
            ["1:3-1:3", "3:4-3:4"]
        );
    }

    #[test]
    fn lists_ranges_and_quoted_braces_are_fine() {
        for text in [
            "a {} b{} {b,c} {1..3} {$b..c} {b,{c,d}}",
            "a '{' \"}\" \\{ ${b}",
            "[[ a =~ b{2} ]]; }a",
            "a <<b\n{\nb",
            "a=#{b}",
        ] {
            assert_eq!(places(1083, "bash", text), [""; 0], "{text}");
        }
    }
}
