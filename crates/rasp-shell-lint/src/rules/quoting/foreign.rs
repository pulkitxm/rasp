use crate::found::Found;
use crate::script::Script;
use crate::words;

pub(super) fn expansion(script: &Script<'_>, found: &mut Found) {
    for (id, param) in script.params().filter(|(_, param)| !param.short) {
        let Some(inside) = script.source(id).strip_prefix("${") else {
            continue;
        };
        let inside = inside.strip_suffix('}').unwrap_or(inside);
        let (whole, end) = script.span(id);
        let start = whole + 2;
        let first = inside.chars().next().unwrap_or('}');
        match first {
            '$' | '`' | '_' | 'a'..='z' | 'A'..='Z' => {
                let (is_all, has_expansion) = name_of_parts(inside);
                if is_all && has_expansion {
                    found.add(
                        2082,
                        (whole, end),
                        "a computed name cannot stand here: store it in a variable and read ${!name}",
                    );
                } else if inside.starts_with("$((") {
                    found.add(2301, (start, start + length(inside)), NO_NAME);
                } else if inside.starts_with("$(") || first == '`' {
                    found.add(
                        2300,
                        (start, start + length(inside)),
                        "${ changes variables only: store this output in one first",
                    );
                } else if first == '$' && param.nested.is_some()
                    || inside.get(1..).is_some_and(|rest| {
                        first == '$' && rest.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '{')
                    })
                {
                    found.add(
                        2298,
                        (start, start + length(inside)),
                        "an expansion cannot hold another as its name: take two steps with a variable between",
                    );
                }
            }
            '"' | '\'' => {
                let quoted = inside
                    .strip_prefix('"')
                    .and_then(|rest| rest.split_once('"'));
                if quoted.is_some_and(|(name, _)| words::is_name(name)) {
                    found.add(
                        2297,
                        (start, start + length(inside)),
                        "the quotes belong outside of ${ }, not around the name",
                    );
                } else {
                    found.add(2301, (start, start + length(inside)), NO_NAME);
                }
            }
            '(' | ')' | '^' | '.' | '~' | '{' | '[' | '<' | ',' | ';' | '&' => found.add(
                2296,
                (start, start + length(inside)),
                "bash and sh have no expansion that starts like this: ${ needs a variable name after it",
            ),
            _ => {}
        }
    }
}

const NO_NAME: &str = "${ needs the name of a variable here";

fn name_of_parts(inside: &str) -> (bool, bool) {
    let mut rest = inside;
    let mut has_expansion = false;
    while let Some(first) = rest.chars().next() {
        let len = if first == '$' {
            has_expansion = true;
            expansion_len(rest)
        } else if first == '`' {
            has_expansion = true;
            rest.get(1..)
                .and_then(|text| text.find('`'))
                .map(|end| end + 2)
        } else {
            (first.is_ascii_alphanumeric() || first == '_').then_some(1)
        };
        let Some(after) = len.and_then(|len| rest.get(len..)) else {
            return (false, has_expansion);
        };
        rest = after;
    }
    (true, has_expansion)
}

fn expansion_len(text: &str) -> Option<usize> {
    let rest = text.get(1..)?;
    let (open, close) = match rest.chars().next()? {
        '{' => ('{', '}'),
        '(' => ('(', ')'),
        '@' | '*' | '#' | '?' | '0'..='9' => return Some(2),
        first if first.is_ascii_alphabetic() || first == '_' => {
            let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
            return Some(1 + end.unwrap_or(rest.len()));
        }
        _ => return None,
    };
    let mut depth = 0_usize;
    for (at, letter) in rest.char_indices() {
        if letter == open {
            depth += 1;
        } else if letter == close {
            depth -= 1;
            if depth == 0 {
                return Some(at + 2);
            }
        }
    }
    None
}

fn length(rest: &str) -> usize {
    let mut depth = 0_usize;
    for (at, letter) in rest.char_indices() {
        match letter {
            '{' => depth += 1,
            '}' if depth == 0 => return at,
            '}' => depth -= 1,
            '\n' => return at,
            _ => {}
        }
    }
    rest.len()
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn flags_of_another_shell() {
        assert_eq!(places(2296, "bash", "a=(${(f)b})"), ["1:6-1:10"]);
        assert_eq!(places(2296, "bash", "a ${b} ${b:-$c} ${#b}"), [""; 0]);
        assert_eq!(places(2154, "bash", "a \"${(f)b}\""), [""; 0]);
        for text in ["${^a}", "${.sh.version}", "${{a}}", "${[a]}"] {
            assert_eq!(
                places(2296, "bash", &format!("a \"{text}\"")).len(),
                1,
                "{text}"
            );
        }
    }

    #[test]
    fn expansions_take_a_name() {
        for (code, text) in [
            (2082, "${$a}"),
            (2082, "${`a`}"),
            (2082, "${${a}}"),
            (2082, "${$(a)}"),
            (2082, "${b$a}"),
            (2297, "${\"a\"}"),
            (2297, "${\"a\"%b}"),
            (2298, "${$a#b}"),
            (2298, "${${a}#b}"),
            (2300, "${$(b)%c}"),
            (2301, "${\"$a\"}"),
            (2301, "${'a'}"),
        ] {
            for other in [2082, 2296, 2297, 2298, 2300, 2301] {
                let count = usize::from(code == other);
                let places = places(other, "bash", &format!("c \"{text}\""));
                assert_eq!(places.len(), count, "{other} {text}");
            }
        }
    }
}
