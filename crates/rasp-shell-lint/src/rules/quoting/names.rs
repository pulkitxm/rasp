use rasp_shell::ast::{Command, ParamExp, ParamPrefix, Word, WordPart};

use crate::found::{Edit, Found};
use crate::script::Script;
use crate::tree::{Id, Node, Role, offset};
use crate::words;

pub(super) fn commands(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls() {
        let Some(name) = call.words.first() else {
            continue;
        };
        let Some(word) = name.word else {
            continue;
        };
        let span = script.span(name.id);
        let raw = script.source(name.id);
        if words::is_glob(word) && !raw.starts_with(['[', '!']) {
            found.add(
                2211,
                span,
                "this pattern names the command: the first file it matches is run",
            );
        }
        if name.is("") {
            found.add(
                2286,
                span,
                "an empty word is no command: use true or : to do nothing",
            );
        }
        if let Some((code, message)) = no_assignment(word, raw, call.words.len() == 1) {
            let end = match code {
                2281 => script
                    .tree
                    .children(name.id)
                    .next()
                    .map_or(span.1, |part| script.span(part).1),
                _ => span.1,
            };
            found.add(code, (span.0, end), message);
        }
        match last_letter(word) {
            Some('/') => found.add(
                2287,
                span,
                "this is run as a command, but a name that ends with / is a folder",
            ),
            Some('.' | ',' | '\'' | '"' | ')' | ']' | '}' | '>' | '%' | '\\')
                if !name.is(".") && !raw.starts_with(['[', '{', '}']) =>
            {
                found.add(
                    2288,
                    span,
                    "this is run as a command, but its last character looks like text",
                );
            }
            _ => {}
        }
    }
}

fn equals_at(word: &Word) -> Option<usize> {
    let start = offset(word.pos());
    word.parts.iter().find_map(|part| match part {
        WordPart::Lit(lit) => lit.value.find('=').map(|at| offset(lit.pos) + at - start),
        _ => None,
    })
}

fn no_assignment(word: &Word, raw: &str, is_alone: bool) -> Option<(u16, &'static str)> {
    let at = equals_at(word)?;
    let (name, rest) = raw.split_at_checked(at)?;
    if name.is_empty() {
        let is_line = raw.len() > 2 && raw.chars().all(|c| c == '=');
        return Some(if is_line && is_alone {
            (
                2273,
                "a line of = is run as a command here, start it with # to make it a comment",
            )
        } else if is_line {
            (
                2274,
                "a row of = is run as a command here, start the line with # to make it a comment",
            )
        } else {
            (
                2275,
                "a command cannot start with =, the line before may need a \\ at its end",
            )
        });
    }
    let param = names_variable(word);
    let is_number = name.chars().all(|c| c.is_ascii_digit());
    if rest.starts_with("==") && (param.is_some() || is_number) {
        return Some((
            2272,
            "this runs a command, a comparison needs [ ... ] around it",
        ));
    }
    let name = name.strip_suffix('+').unwrap_or(name);
    if is_number || param.is_some_and(is_argument) {
        return Some((
            2270,
            "an argument of the script is changed with set --, not with =",
        ));
    }
    if param.is_some() && !raw.starts_with('"') {
        return Some((
            2281,
            "the name on the left of = stands without $ and braces",
        ));
    }
    let is_letter = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(is_letter) {
        return Some((
            2282,
            "a variable name cannot start with a digit, so this is run as a command",
        ));
    }
    if name.starts_with(['-', '!', '{', '[']) {
        return None;
    }
    let literal = literal_part(word, at);
    let literal = match literal.strip_suffix('+') {
        Some(rest) if !rest.contains('+') => rest,
        _ => literal.as_str(),
    };
    let plus = literal.matches('+').count();
    let is_computed = literal.chars().all(|c| is_letter(c) || c == '+')
        && (plus == 0
            || plus == 1
                && name.len() == literal.len()
                && !literal.starts_with('+')
                && !literal.ends_with('+'));
    Some(if is_computed {
        (
            2271,
            "a name that is put together cannot be set with =, use declare or an array",
        )
    } else {
        (
            2276,
            "this is run as a command, because the part before = is no valid variable name",
        )
    })
}

fn literal_part(word: &Word, end: usize) -> String {
    let start = offset(word.pos());
    let mut out = String::new();
    for part in &word.parts {
        match part {
            WordPart::Lit(lit) => {
                let before = end.saturating_sub(offset(lit.pos) - start);
                out.push_str(lit.value.get(..before).unwrap_or(&lit.value));
            }
            WordPart::Single(_) | WordPart::Double(_) => out.push('"'),
            _ => {}
        }
        if offset(part.end()) - start > end {
            break;
        }
    }
    out
}

fn is_argument(param: &ParamExp) -> bool {
    words::param_name(param).is_some_and(|name| name.chars().all(|c| c.is_ascii_digit()))
}

pub(super) fn names_variable(word: &Word) -> Option<&ParamExp> {
    let [first, WordPart::Lit(lit), ..] = word.parts.as_slice() else {
        return None;
    };
    let param = match first {
        WordPart::Param(param) => param,
        WordPart::Double(quoted) => match quoted.parts.as_slice() {
            [WordPart::Param(param)] => param,
            _ => return None,
        },
        _ => return None,
    };
    let is_plain = words::param_name(param).is_some_and(|name| {
        words::is_name(name) || name.len() == 1 && name.chars().all(|c| c.is_ascii_digit())
    }) && param.prefix == ParamPrefix::None
        && param.slice.is_none()
        && param.repl.is_none()
        && param.exp.is_none();
    (is_plain && (lit.value.starts_with('=') || lit.value.starts_with("+="))).then_some(param)
}

const KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
];

pub(super) fn keywords(script: &Script<'_>, found: &mut Found) {
    for name in script.own_calls().filter_map(|call| call.words.first()) {
        let (Some(text), Some(_)) = (name.literal.as_deref(), name.word) else {
            continue;
        };
        let (start, end) = script.span(name.id);
        if end - start != text.len() {
            continue;
        }
        let small = text.to_ascii_lowercase();
        if small != text && KEYWORDS.contains(&small.as_str()) {
            found.add(
                1081,
                (start, end),
                format!("the shell knows {small} only in small letters"),
            );
        }
    }
}

fn closes_list(script: &Script<'_>, stmt: Id) -> bool {
    let list = script.tree.parent(stmt).filter(|parent| {
        script.tree.role(stmt) == Role::Right
            && matches!(
                script.tree.node(*parent),
                Some(Node::Command(Command::Binary(_)))
            )
    });
    list.and_then(|list| script.tree.children(list).next())
        .and_then(|first| script.call_of(first))
        .is_some_and(|call| {
            call.is(&["[", "[["]) && !call.args().last().is_some_and(|last| last.is("]"))
        })
}

pub(super) fn closing_brackets(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls() {
        let Some(last) = call.words.last() else {
            continue;
        };
        let opens = call.words.iter().any(|word| word.is("[") || word.is("[["));
        if (last.is("]") || last.is("]]"))
            && !opens
            && !closes_list(script, call.stmt)
            && !script.source(last.id).starts_with(['"', '\''])
        {
            found.add(
                2171,
                script.span(last.id),
                "this bracket closes nothing, the opening one is missing",
            );
        }
    }
}

fn last_letter(word: &Word) -> Option<char> {
    match word.parts.last()? {
        WordPart::Lit(lit) => lit.value.chars().last(),
        WordPart::Single(quoted) => quoted.value.chars().last(),
        WordPart::Double(quoted) => match quoted.parts.last()? {
            WordPart::Lit(lit) => lit.value.chars().last(),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn braces(script: &Script<'_>, found: &mut Found) {
    for (id, param) in script.params() {
        if !param.short
            || !script.source(id).starts_with('$')
            || script
                .enclosing_word(id)
                .is_some_and(|word| script.tree.role(word) == Role::Name)
            || !words::param_name(param).is_some_and(words::is_name)
        {
            continue;
        }
        let (start, end) = script.span(id);
        let name = script.source(id).trim_start_matches('$');
        found.fixed(
            2250,
            (start, end),
            format!("write ${{{name}}}: braces show where the name ends"),
            vec![
                Edit::replace((start, start + 1), "${"),
                Edit::insert(end, "}"),
            ],
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn what_looks_like_an_assignment_has_its_own_code() {
        for (text, code) in [
            ("$a=b", 2281),
            ("${a}=b c", 2281),
            ("$a+=b", 2281),
            ("${a[1]}=b", 2281),
            ("$1=b", 2270),
            ("1=b", 2270),
            ("$a==b", 2272),
            ("\"$a\"==b", 2272),
            ("1==b", 2272),
            ("a$b=c", 2271),
            ("${a}b=c", 2271),
            ("$a$b+=c", 2271),
            ("$(a)=b", 2271),
            ("a+b=c", 2271),
            ("1a=b", 2282),
            ("=a", 2275),
            ("== a", 2275),
            ("a && =b", 2275),
            ("====", 2273),
            ("==== a", 2274),
            ("\"$a\"=b", 2276),
            ("a,b=c", 2276),
            ("a+b+=c", 2276),
            ("$a-b=c", 2276),
        ] {
            for other in [2270, 2271, 2272, 2273, 2274, 2275, 2276, 2281, 2282] {
                let count = usize::from(other == code);
                assert_eq!(places(other, "bash", text).len(), count, "{text} {other}");
            }
            if matches!(code, 2270 | 2272 | 2281) {
                assert_eq!(places(2086, "bash", text), [""; 0], "{text}");
            }
        }
        assert_eq!(places(2281, "bash", "$a=b"), ["1:1-1:3"]);
        assert_eq!(places(2276, "bash", "a=b; a==b; --a=b; {a,b}=c"), [""; 0]);
    }

    #[test]
    fn a_bracket_closes_what_is_open() {
        assert_eq!(places(2171, "bash", "a b ]"), ["1:5-1:6"]);
        assert_eq!(places(2171, "bash", "a; ]"), ["1:4-1:5"]);
        assert_eq!(
            places(
                2171,
                "bash",
                "[ a ]; a [ b ]; a \"]\"; echo b ] c; a=(b ]); [ a && b ]"
            ),
            [""; 0]
        );
    }

    #[test]
    fn keywords_are_small() {
        assert_eq!(places(1081, "bash", "If a; Fi"), ["1:1-1:3", "1:7-1:9"]);
        assert_eq!(places(1081, "bash", "IF=a; \"If\"; Function b"), [""; 0]);
    }

    #[test]
    fn a_command_has_a_usual_name() {
        assert_eq!(
            places(2211, "bash", "./*.sh a; [ b ]; c *; x=1 d?"),
            ["1:1-1:7", "1:27-1:29"]
        );
        assert_eq!(
            places(2286, "bash", "\"\"; a \"\"; '' b"),
            ["1:1-1:3", "1:11-1:13"]
        );
        assert_eq!(
            places(2287, "bash", "a/; ./b/ c; d/e; \"$f/\""),
            ["1:1-1:3", "1:5-1:9", "1:18-1:23"]
        );
        assert_eq!(
            places(2276, "bash", "a-b=c; a=b; a@b=c d; --a=b"),
            ["1:1-1:6", "1:13-1:18"]
        );
        assert_eq!(
            places(2288, "bash", "\"a b.\"; . c; \\. c; a d."),
            ["1:1-1:7"]
        );
    }
}
