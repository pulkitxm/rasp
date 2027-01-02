use crate::comments::{Comment, position};

#[derive(Clone, Copy)]
pub(crate) struct Plain {
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    quotes: &'static [u8],
    hole: &'static str,
    stops: &'static [&'static str],
    lone: &'static [u8],
    own_line: bool,
    operators: bool,
    never: &'static [&'static str],
    prefixes: &'static [u8],
    holds_settings: bool,
}

const HASH: Plain = Plain {
    line: &["#"],
    block: None,
    quotes: b"\"'",
    hole: "",
    stops: &[],
    lone: b"",
    own_line: false,
    operators: false,
    never: &[],
    prefixes: b"",
    holds_settings: false,
};

const SLASHES: Plain = Plain {
    line: &["//"],
    block: Some(("/*", "*/")),
    ..HASH
};

pub(crate) const INTERFACE: Plain = Plain {
    line: &["//", "#"],
    ..SLASHES
};

pub(crate) const LUA: Plain = Plain {
    line: &["--"],
    stops: &["--[", "[[", "[=", "`"],
    ..HASH
};

pub(crate) const DART: Plain = Plain {
    hole: "${",
    stops: &["\"\"\"", "'''"],
    ..SLASHES
};

pub(crate) const SCALA: Plain = Plain {
    prefixes: b"sf",
    quotes: b"\"",
    hole: "${",
    stops: &["\"\"\"", "'\"'", "`"],
    never: &["</", "/>"],
    ..SLASHES
};

pub(crate) const GROOVY: Plain = Plain {
    hole: "${",
    stops: &["\"\"\"", "'''"],
    lone: b"/",
    ..SLASHES
};

pub(crate) const ERLANG: Plain = Plain {
    line: &["%"],
    stops: &["\"\"\"", "$\"", "$'", "$%"],
    lone: b"~",
    ..HASH
};

pub(crate) const ELIXIR: Plain = Plain {
    hole: "#{",
    stops: &["\"\"\"", "'''", "?\"", "?'", "?#"],
    lone: b"~",
    ..HASH
};

pub(crate) const LISP: Plain = Plain {
    line: &[";"],
    block: Some(("#|", "|#")),
    quotes: b"\"",
    stops: &[
        "#;",
        "#<<",
        "?\"",
        "-\"",
        "?;",
        "#lang scribble",
        "#lang at-exp",
        "#lang web",
    ],
    lone: b"|",
    ..HASH
};

pub(crate) const NIM: Plain = Plain {
    block: Some(("#[", "]#")),
    quotes: b"\"",
    stops: &["\"\"\"", "'\"'", "'#'", "##["],
    ..HASH
};

pub(crate) const JULIA: Plain = Plain {
    block: Some(("#=", "=#")),
    quotes: b"\"`",
    hole: "$(",
    stops: &["\"\"\"", "```", "'\"'", "'`'", "'#'"],
    ..HASH
};

pub(crate) const R: Plain = Plain {
    quotes: b"\"'`",
    ..HASH
};

pub(crate) const CMAKE: Plain = Plain {
    quotes: b"\"",
    stops: &["#[", "[[", "[="],
    ..HASH
};

pub(crate) const GRAPHQL: Plain = Plain {
    quotes: b"\"",
    stops: &["\"\"\""],
    ..HASH
};

pub(crate) const ZIG: Plain = Plain {
    line: &["//"],
    quotes: b"\"",
    stops: &["\\\\", "'\"'"],
    ..HASH
};

pub(crate) const HASKELL: Plain = Plain {
    line: &["--"],
    block: Some(("{-", "-}")),
    quotes: b"\"",
    stops: &["'\"'"],
    operators: true,
    never: &["|]"],
    ..HASH
};

pub(crate) const INI: Plain = Plain {
    line: &["#", ";"],
    stops: &["\\\"", "\\'", "<<"],
    own_line: true,
    holds_settings: true,
    ..HASH
};

pub(crate) const FISH: Plain = Plain {
    hole: "$(",
    own_line: true,
    ..HASH
};

pub(crate) const JUST: Plain = Plain {
    quotes: b"\"'`",
    stops: &["\"\"\"", "'''", "<<"],
    own_line: true,
    ..HASH
};

pub(crate) fn comments(text: &str, plain: &Plain) -> (Vec<Comment>, usize) {
    if plain.never.iter().any(|mark| text.contains(mark)) {
        return (Vec::new(), 0);
    }
    let mut found = Vec::new();
    let certain = read_certain(text, plain, |comment, is_first| {
        if is_first {
            found.push(comment);
        }
    });
    found.retain(|comment| comment.end <= certain);
    (found, certain)
}

pub(crate) fn every_comment(text: &str, plain: &Plain) -> Vec<Comment> {
    let mut found = Vec::new();
    if !plain.holds_settings && !plain.never.iter().any(|mark| text.contains(mark)) {
        let certain = read_certain(text, plain, |comment, _| found.push(comment));
        found.retain(|comment| comment.end <= certain);
    }
    found
}

fn read_certain(text: &str, plain: &Plain, add: impl FnMut(Comment, bool)) -> usize {
    let mut at = 0;
    if read(text, plain, add, &mut at).is_some() {
        return usize::MAX;
    }
    text.get(..at)
        .and_then(|before| before.rfind('\n'))
        .map_or(0, |line| line + 1)
}

fn read(
    text: &str,
    plain: &Plain,
    mut add: impl FnMut(Comment, bool),
    at: &mut usize,
) -> Option<()> {
    let bytes = text.as_bytes();
    let mut is_start = true;
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        *at = i;
        if byte.is_ascii_whitespace() {
            is_start |= byte == b'\n';
            i += 1;
            continue;
        }
        let rest = bytes.get(i..)?;
        let opens = |mark: &&str| rest.starts_with(mark.as_bytes());
        if plain.stops.iter().any(opens) {
            return None;
        }
        let mut comment = |end: usize| {
            let body = text.get(i..end).unwrap_or("").trim_end().to_owned();
            add(
                Comment {
                    start: i,
                    end,
                    body,
                },
                is_start,
            );
        };
        if let Some((open, close)) = plain.block.filter(|(open, _)| opens(open)) {
            let body = i + open.len();
            let end = position(bytes, body, close.as_bytes())?;
            let inside = bytes.get(body..end)?;
            if position(inside, 0, open.as_bytes()).is_some() {
                return None;
            }
            let end = end + close.len();
            if !inside.starts_with(b"#") {
                comment(end);
            }
            i = end;
        } else if (is_start || !plain.own_line)
            && let Some(mark) = plain.line.iter().find(|mark| opens(mark))
        {
            if plain.operators && is_operator(bytes, i, mark) {
                return None;
            }
            let end = position(bytes, i, b"\n").unwrap_or(bytes.len());
            comment(end);
            i = end;
        } else if plain.quotes.contains(&byte) {
            let is_prefixed = i.checked_sub(1).and_then(|at| bytes.get(at));
            let is_letter = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
            if is_prefixed.is_some_and(is_letter) && !is_interpolated(bytes, i, plain) {
                return None;
            }
            i = closed(bytes, i, plain, DEEPEST)?;
        } else if plain.lone.contains(&byte) || ends_in_a_space(rest) {
            return None;
        } else {
            i += if byte == b'\\' && rest.get(1) != Some(&b'\n') {
                2
            } else {
                1
            };
        }
        is_start = false;
    }
    Some(())
}

fn is_interpolated(bytes: &[u8], quote: usize, plain: &Plain) -> bool {
    let before = bytes.get(..quote).unwrap_or(&[]);
    let (before, letter) = before
        .split_last()
        .map_or((before, b' '), |(last, rest)| (rest, *last));
    plain.prefixes.contains(&letter)
        && !before
            .last()
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
}

fn ends_in_a_space(rest: &[u8]) -> bool {
    matches!(rest, [b'$' | b'?', b' ' | b'\t', ..])
        && rest
            .iter()
            .skip(1)
            .find(|byte| !matches!(byte, b' ' | b'\t' | b'\r'))
            .is_none_or(|byte| *byte == b'\n')
}

const DEEPEST: usize = 8;

fn is_operator(bytes: &[u8], at: usize, mark: &str) -> bool {
    let is_symbol = |byte: Option<&u8>| {
        byte.is_some_and(|byte| b"!#$%&*+./<=>?@\\^|~:".contains(byte) || !byte.is_ascii())
    };
    let first = mark.as_bytes().first();
    let after = bytes
        .get(at..)
        .unwrap_or(&[])
        .iter()
        .find(|byte| Some(*byte) != first);
    is_symbol(at.checked_sub(1).and_then(|at| bytes.get(at))) || is_symbol(after)
}

fn closed(bytes: &[u8], open: usize, plain: &Plain, depth: usize) -> Option<usize> {
    let quote = bytes.get(open)?;
    let mut i = open + 1;
    loop {
        match bytes.get(i)? {
            b'\n' => return None,
            b'\\' if bytes.get(i + 1) == Some(&b'\n') => return None,
            b'\\' => i += 2,
            byte if byte == quote => return Some(i + 1),
            _ if !plain.hole.is_empty() && bytes.get(i..)?.starts_with(plain.hole.as_bytes()) => {
                i = hole_end(bytes, i + plain.hole.len(), plain, depth.checked_sub(1)?)?;
            }
            _ => i += 1,
        }
    }
}

fn hole_end(bytes: &[u8], from: usize, plain: &Plain, depth: usize) -> Option<usize> {
    let (open, close) = if plain.hole.ends_with('(') {
        (b'(', b')')
    } else {
        (b'{', b'}')
    };
    let mut nested = 0_usize;
    let mut i = from;
    loop {
        match *bytes.get(i)? {
            byte if byte == open => nested += 1,
            byte if byte == close && nested == 0 => return Some(i + 1),
            byte if byte == close => nested -= 1,
            byte if plain.quotes.contains(&byte) => {
                i = closed(bytes, i, plain, depth)?;
                continue;
            }
            b'\n' | b'"' | b'\'' | b'`' | b'\\' | b'/' => return None,
            _ => {}
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{ERLANG, GROOVY, HASKELL, INI, LISP, LUA, Plain, SCALA, comments};

    fn found(text: &str, plain: &Plain) -> Option<Vec<String>> {
        let (found, certain) = comments(text, plain);
        (certain == usize::MAX).then(|| found.into_iter().map(|comment| comment.body).collect())
    }

    #[test]
    fn only_a_comment_on_its_own_line_is_found() {
        for (text, plain) in [
            ("a = \"-- b\" -- it's\n  -- c\n", &LUA),
            ("val a = \"${b(\"c\")}\"\n// it's\n", &SCALA),
            ("val a = \"${b}\" /* d */\n/* e */ // it's\n", &SCALA),
            ("a() -> $\\\". % it's\n% c\n", &ERLANG),
            ("a = b; c\n; d\n", &INI),
        ] {
            assert_eq!(
                found(text, plain).map(|found| found.len()),
                Some(1),
                "{text}"
            );
        }
    }

    #[test]
    fn a_file_that_may_hold_a_long_literal_is_doubtful() {
        for (text, plain) in [
            ("a = [====[\nb\n]====]\n", &LUA),
            ("a = \"b\nc\"\n", &LUA),
            ("a = \"b\\\nc\"\n", &LUA),
            ("val a = x.split('\"'); val b = \"\"\"\n\"\"\"\n", &SCALA),
            ("val a = \"${b(\"c\") + \"\n\"}\"\n", &SCALA),
            ("val a = <b>c\nd</b>\n", &SCALA),
            ("/* a /* b */ c */\n", &SCALA),
            ("def a = b /2\n", &GROOVY),
            ("a() ->\n    $ \n    .\n", &ERLANG),
            ("a = b --> \"c\"\n", &HASKELL),
            ("a = [r|b\n-- c|]\n", &HASKELL),
            ("a = b |-- \"c\"\n", &HASKELL),
            ("(a #;1 \"b\")\n", &LISP),
            ("(a '|b\"c|)\n", &LISP),
        ] {
            assert_eq!(found(text, plain), None, "{text}");
        }
    }

    #[test]
    fn what_stands_before_a_long_literal_is_certain() {
        let before = "-- a\nb = 'c' -- d\n";
        let text = format!("{before}e = [[\n-- f\n]]\n-- g\n");
        let (found, certain) = comments(&text, &LUA);
        assert_eq!((found.len(), certain), (1, before.len()));
    }
}
