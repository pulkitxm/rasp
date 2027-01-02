use std::borrow::Cow;

use rasp_shell::ast::{Assign, Lit, ParamExp, Word, WordPart};

#[must_use]
pub fn literal(word: &Word) -> Option<Cow<'_, str>> {
    if let [WordPart::Lit(lit)] = word.parts.as_slice() {
        return Some(unescaped(&lit.value, false));
    }
    let mut out = String::new();
    append(&word.parts, false, &mut out).then_some(Cow::Owned(out))
}

fn append(parts: &[WordPart], in_quotes: bool, out: &mut String) -> bool {
    parts.iter().all(|part| match part {
        WordPart::Lit(lit) => {
            out.push_str(&unescaped(&lit.value, in_quotes));
            true
        }
        WordPart::Single(quoted) => {
            if quoted.dollar {
                out.push_str(&ansi(&quoted.value));
            } else {
                out.push_str(&quoted.value);
            }
            true
        }
        WordPart::Double(quoted) => append(&quoted.parts, true, out),
        WordPart::Param(_)
        | WordPart::Cmd(_)
        | WordPart::Arithm(_)
        | WordPart::Proc(_)
        | WordPart::Glob(_) => false,
    })
}

#[must_use]
pub fn with_holes(word: &Word, hole: char) -> String {
    let mut out = String::new();
    fill(&word.parts, false, hole, &mut out);
    out
}

fn fill(parts: &[WordPart], in_quotes: bool, hole: char, out: &mut String) {
    for part in parts {
        match part {
            WordPart::Double(quoted) => fill(&quoted.parts, true, hole, out),
            WordPart::Lit(_) | WordPart::Single(_) => {
                _ = append(std::slice::from_ref(part), in_quotes, out);
            }
            WordPart::Param(_)
            | WordPart::Cmd(_)
            | WordPart::Arithm(_)
            | WordPart::Proc(_)
            | WordPart::Glob(_) => out.push(hole),
        }
    }
}

#[must_use]
pub fn is_plain(word: &Word) -> bool {
    word.parts
        .iter()
        .all(|part| matches!(part, WordPart::Lit(lit) if !lit.value.contains('\\')))
}

#[must_use]
pub fn unescaped(text: &str, in_quotes: bool) -> Cow<'_, str> {
    if !text.contains('\\') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('\n') => _ = chars.next(),
            Some(next) if !in_quotes || matches!(next, '$' | '`' | '"' | '\\') => {
                out.extend(chars.next());
            }
            _ => out.push(c),
        }
    }
    Cow::Owned(out)
}

fn ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('e' | 'E') => out.push('\u{1b}'),
            Some(other @ ('\\' | '\'' | '"' | '?')) => out.push(other),
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

#[must_use]
pub fn is_glob(word: &Word) -> bool {
    word.parts.iter().any(|part| match part {
        WordPart::Lit(lit) => has_glob(&lit.value),
        WordPart::Glob(_) => true,
        _ => false,
    })
}

#[must_use]
pub fn has_glob(raw: &str) -> bool {
    let mut open = false;
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => _ = chars.next(),
            '*' | '?' => return true,
            '[' => open = true,
            ']' if open => return true,
            _ => {}
        }
    }
    false
}

#[must_use]
pub fn bracket(text: &str, from: usize) -> Option<(usize, usize)> {
    let mut open = None;
    let mut is_nested = false;
    let mut letters = text.char_indices().skip_while(|(at, _)| *at < from);
    while let Some((at, letter)) = letters.next() {
        match (letter, open) {
            ('\\', _) => _ = letters.next(),
            ('[', Some(_)) => is_nested = true,
            ('[', None) => open = Some(at),
            (']', Some(_)) if is_nested => (open, is_nested) = (None, false),
            (']', Some(start)) if at > start + 1 => return Some((start, at + 1)),
            _ => {}
        }
    }
    None
}

#[must_use]
pub fn has_braces(word: &Word) -> bool {
    let mut open = Vec::new();
    for part in &word.parts {
        let WordPart::Lit(lit) = part else {
            continue;
        };
        let mut chars = lit.value.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\\' => _ = chars.next(),
                '{' => open.push(false),
                ',' => {
                    if let Some(is_list) = open.last_mut() {
                        *is_list = true;
                    }
                }
                '.' if chars.peek() == Some(&'.') => {
                    if let Some(is_list) = open.last_mut() {
                        *is_list = true;
                    }
                }
                '}' if open.pop() == Some(true) => return true,
                _ => {}
            }
        }
    }
    false
}

#[must_use]
pub fn is_name(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[must_use]
pub fn only_param(word: &Word) -> Option<&ParamExp> {
    match word.parts.as_slice() {
        [WordPart::Param(param)] => Some(param),
        [WordPart::Double(quoted)] => match quoted.parts.as_slice() {
            [WordPart::Param(param)] => Some(param),
            _ => None,
        },
        _ => None,
    }
}

#[must_use]
pub fn param_name(param: &ParamExp) -> Option<&str> {
    param.param.as_ref().map(name)
}

#[must_use]
pub fn assign_name(assign: &Assign) -> Option<&str> {
    assign.name.as_ref().map(name)
}

#[must_use]
pub fn name(lit: &Lit) -> &str {
    lit.value.as_str()
}

#[must_use]
pub fn is_every_element(param: &ParamExp) -> bool {
    param_name(param) == Some("@") || param.index.as_ref().is_some_and(is_every)
}

fn is_every(index: &rasp_shell::ast::ArithmExpr) -> bool {
    matches!(index, rasp_shell::ast::ArithmExpr::Word(word)
        if matches!(literal(word).as_deref(), Some("@")))
}

pub fn mentioned(text: &str) -> impl Iterator<Item = &str> {
    text.split('$').skip(1).filter_map(|rest| {
        let rest = rest.strip_prefix('{').unwrap_or(rest);
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        rest.get(..end).filter(|name| is_name(name))
    })
}

#[cfg(test)]
mod tests {
    use super::mentioned;

    #[test]
    fn a_text_names_the_variables_it_uses() {
        assert_eq!(
            mentioned("echo $a ${b%x} $1 ${#c} $d_e.f").collect::<Vec<_>>(),
            ["a", "b", "d_e"]
        );
    }
}
