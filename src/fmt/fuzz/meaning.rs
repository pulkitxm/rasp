use super::lexer::{Quote, Syntax, Token, canonical, lex, numeric};
use super::styles::{self, Dialect};
pub(super) use super::tags::{astro, html, svelte, vue};

pub(super) type Check = fn(&str, &str) -> Result<bool, String>;

const DOUBLE: Quote = Quote {
    open: "\"",
    close: "\"",
    escapes: true,
    lines: false,
};
const SINGLE: Quote = Quote {
    open: "'",
    close: "'",
    ..DOUBLE
};
const LINES: Quote = Quote {
    lines: true,
    ..DOUBLE
};
const SINGLE_LINES: Quote = Quote {
    lines: true,
    ..SINGLE
};
const BACKTICK: Quote = Quote {
    open: "`",
    close: "`",
    escapes: false,
    lines: true,
};
const TEMPLATE: Quote = Quote {
    escapes: true,
    ..BACKTICK
};
const TRIPLE: Quote = Quote {
    open: "\"\"\"",
    close: "\"\"\"",
    escapes: true,
    lines: true,
};
const RAW_TRIPLE: Quote = Quote {
    escapes: false,
    ..TRIPLE
};
const SINGLE_TRIPLE: Quote = Quote {
    open: "'''",
    close: "'''",
    ..TRIPLE
};
const C_LIKE: Syntax = Syntax {
    line_comments: &["//"],
    block_comments: &[("/*", "*/")],
    nested_comments: false,
    quotes: &[TRIPLE, DOUBLE, SINGLE],
    lifetimes: false,
    hashed_quotes: false,
    returns_end_lines: false,
    dollars_in_names: false,
};
const JSON: Syntax = Syntax {
    dollars_in_names: true,
    line_comments: &["//", "#"],
    quotes: &[LINES, SINGLE_LINES, TEMPLATE],
    ..C_LIKE
};
const GRAPHQL: Syntax = Syntax {
    returns_end_lines: true,
    line_comments: &["#"],
    block_comments: &[],
    quotes: &[RAW_TRIPLE, DOUBLE],
    ..C_LIKE
};
const GO: Syntax = Syntax {
    quotes: &[BACKTICK, DOUBLE, SINGLE],
    ..C_LIKE
};
const RUST: Syntax = Syntax {
    nested_comments: true,
    quotes: &[LINES, SINGLE],
    lifetimes: true,
    hashed_quotes: true,
    ..C_LIKE
};
const SWIFT: Syntax = Syntax {
    nested_comments: true,
    quotes: &[TRIPLE, DOUBLE],
    hashed_quotes: true,
    ..C_LIKE
};
const DART: Syntax = Syntax {
    nested_comments: true,
    quotes: &[TRIPLE, SINGLE_TRIPLE, DOUBLE, SINGLE],
    ..C_LIKE
};
const KOTLIN: Syntax = Syntax {
    nested_comments: true,
    quotes: &[RAW_TRIPLE, DOUBLE, SINGLE],
    ..C_LIKE
};
const TERRAFORM: Syntax = Syntax {
    line_comments: &["//", "#"],
    quotes: &[DOUBLE],
    ..C_LIKE
};

const ESCAPED_SQL: Syntax = Syntax {
    quotes: &[
        Quote {
            escapes: true,
            ..LINES
        },
        Quote {
            open: "'",
            close: "'",
            escapes: true,
            lines: true,
        },
    ],
    ..SQL
};
const SQL: Syntax = Syntax {
    line_comments: &["--"],
    quotes: &[
        Quote {
            escapes: false,
            ..LINES
        },
        Quote {
            escapes: false,
            ..SINGLE_LINES
        },
        BACKTICK,
    ],
    ..C_LIKE
};

pub(super) fn first_difference(before: &[String], after: &[String]) -> Result<bool, String> {
    let shared = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    if shared == before.len() && shared == after.len() {
        return Ok(true);
    }
    let part = |units: &[String]| {
        units[shared.saturating_sub(3).min(units.len())..units.len().min(shared + 4)].join(" ")
    };
    Err(format!("`{}` became `{}`", part(before), part(after)))
}

fn compare(
    before: &str,
    after: &str,
    read: impl Fn(&str) -> Option<Vec<String>>,
) -> Result<bool, String> {
    let Some(expected) = read(before) else {
        return Ok(false);
    };
    read(after).map_or_else(
        || Err("the output does not parse any more".to_owned()),
        |found| first_difference(&expected, &found),
    )
}

pub(super) fn split_words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
}

fn wordy(text: &str) -> Vec<String> {
    split_words(text).map(str::to_owned).collect()
}

pub(super) fn code_words_of(text: &str) -> Vec<String> {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let mut words = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(|c| part(c) || c == '.').map(|at| &rest[at..]) {
        if let Some(after) = start.strip_prefix("...") {
            rest = after;
            continue;
        }
        let length = numeric(start).unwrap_or(0);
        rest = &start[length..];
        if length > 0 {
            words.push(canonical(&start[..length]));
            continue;
        }
        let end = start.find(|c| !part(c)).unwrap_or(start.len());
        words.extend((end > 0).then(|| start[..end].to_lowercase()));
        rest = &start[end.max(1)..];
    }
    words
}

pub(super) fn code_words_with_sorted_flags(text: &str) -> Vec<String> {
    let sorted = |word: String| {
        if !word.chars().all(|c| "dgimsuvy".contains(c)) {
            return word;
        }
        let mut flags: Vec<char> = word.chars().collect();
        flags.sort_unstable();
        flags.into_iter().collect()
    };
    code_words_of(text).into_iter().map(sorted).collect()
}

pub(super) fn words(before: &str, after: &str) -> Result<bool, String> {
    first_difference(&wordy(before), &wordy(after))
}

fn signs(text: &str, kept: &str) -> Vec<String> {
    text.chars()
        .filter(|&c| kept.contains(c))
        .map(String::from)
        .collect()
}

fn sorted_signs(before: &str, after: &str, kept: &str) -> Result<bool, String> {
    let read = |text: &str| {
        let mut signs = signs(text, kept);
        signs.sort_unstable();
        signs
    };
    first_difference(&read(before), &read(after))
}

pub(super) fn sql(before: &str, after: &str) -> Result<bool, String> {
    let joined = |text: &str| {
        let mut parts = text.split('.');
        let mut joined = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            let named = joined.ends_with(|c: char| c.is_alphabetic() || c == '_');
            let digits = part.trim_start();
            let is_number = digits.starts_with(|c: char| c.is_ascii_digit());
            joined.push('.');
            joined.push_str(if named && is_number { digits } else { part });
        }
        joined
    };
    let (before, after) = (&joined(before), &joined(after));
    _ = first_difference(&code_words_of(before), &code_words_of(after))?;
    let is_escape = |token: &Token| *token == Token::Code("\\".to_owned());
    let escapes = lex(before, &SQL).is_none_or(|tokens| tokens.iter().any(is_escape));
    let syntax = if escapes { &ESCAPED_SQL } else { &SQL };
    lexed(before, after, syntax, |token| match token {
        Token::Code(text) => Some(text.to_lowercase()),
        Token::Number(_) | Token::Text(_) | Token::Comment(_) => verbatim(token),
    })
}

fn without_comments(text: &str, lang: crate::lang::Lang) -> (String, String) {
    let mut code = text.to_owned();
    let mut comments = String::new();
    let lexed = crate::comments::lex(text, lang);
    let mut found: Vec<_> = lexed.every_comment().collect();
    found.sort_by_key(|comment| comment.start);
    for comment in found.into_iter().rev() {
        code.replace_range(comment.start..comment.end, " ");
        comments.insert_str(0, &format!("{}\n", comment.body));
    }
    (code, comments)
}

fn ruby_comments_apart(text: &str) -> (String, bool) {
    let mut apart = text.to_owned();
    let lexed = crate::comments::lex(text, crate::lang::Lang::Ruby);
    let mut hides_comments = ["%i", "%I", "%w", "%W"]
        .iter()
        .any(|open| text.contains(open));
    for (at, _) in text
        .match_indices('#')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let is_value = text[at + 1..].starts_with(['{', '$', '@']);
        if !lexed.in_string(at) {
            apart.insert(at + 1, ' ');
            apart.insert(at, ' ');
        } else if !is_value {
            let mut around = lexed.strings.iter();
            let end = around.find(|&&(start, end)| start <= at && at < end);
            hides_comments |= end.is_some_and(|&(_, end)| text[at..end].contains('\n'));
        }
    }
    (apart, hides_comments)
}

pub(super) fn ruby(before: &str, after: &str) -> Result<bool, String> {
    let read = |text: &str| {
        let (text, hides_comments) = ruby_comments_apart(&text.replace("#{' '}", " "));
        let (code, comments) = without_comments(&text, crate::lang::Lang::Ruby);
        let mut comments = wordy(&comments);
        comments.sort_unstable();
        let mut words = wordy(&code);
        words.push("and the comments".to_owned());
        words.extend(comments);
        if hides_comments {
            words.sort_unstable();
        }
        let kept = "<>=!&|+-*/%^~?@$.:\"'`";
        let mut signs = signs(&code, kept);
        if hides_comments {
            signs = self::signs(&text, kept);
            signs.sort_unstable();
        }
        (words, signs, hides_comments)
    };
    let (before, mut after) = (read(before), read(after));
    if before.2 && !after.2 {
        after.0.sort_unstable();
        after.1.sort_unstable();
    }
    _ = first_difference(&before.0, &after.0)?;
    first_difference(&before.1, &after.1)
}

pub(super) fn markup_words(text: &str) -> Vec<String> {
    let mut text = text
        .replace("&quot;", " ")
        .replace("&apos;", " ")
        .replace("&#39;", " ")
        .replace('_', " ");
    let kinds = text.to_ascii_lowercase();
    for (kind, _) in kinds.rmatch_indices("<!doctype") {
        text.insert(kind + "<!doctype".len(), ' ');
    }
    let mut at = 0;
    while let Some(start) = text[at..].find("</").map(|found| at + found) {
        let name = |c: char| c.is_alphanumeric() || matches!(c, '.' | ':' | '-');
        let after = &text[start + 2..];
        let blank = after.len() - after.trim_start().len();
        let end = after[blank..]
            .find(|c| !name(c))
            .map_or(after.len(), |end| blank + end);
        let closed = after[blank..end].to_ascii_lowercase();
        let is_opened = text
            .to_ascii_lowercase()
            .split('<')
            .skip(1)
            .filter_map(|tag| {
                tag.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
                    .strip_prefix(&closed)
            })
            .any(|rest| rest.starts_with(':') || !rest.starts_with(name));
        let ends = |c: char| {
            c.is_whitespace() || matches!(c, '>' | '<' | '"' | '\'' | '=' | '+' | ')' | ';')
        };
        let rest = &after[end..];
        let is_end = rest.is_empty()
            || rest.starts_with(ends) && !(blank > 0 && rest.trim_start().starts_with('<'))
            || rest.starts_with('/') && (rest.len() == 1 || rest[1..].starts_with(ends));
        let is_code = closed.is_empty() && !rest.starts_with('>');
        if is_code || !is_opened || !is_end {
            at = start + 2;
            continue;
        }
        text.replace_range(start..start + 2 + end, " ");
        at = start + 1;
    }
    code_words_with_sorted_flags(&text)
}

pub(super) fn sorted_markup(before: &str, after: &str) -> Result<bool, String> {
    let read = |text: &str| {
        let mut words = markup_words(text);
        words.sort_unstable();
        words
    };
    let (tags, tags_after) = (tag_names(before), tag_names(after));
    let (mut before, mut after) = (read(before), read(after));
    let is_one_more = |left: &[String], right: &[String], name: &str| {
        let count = |words: &[String]| words.iter().filter(|word| *word == name).count();
        count(left) == count(right) + 1
    };
    for name in tags.iter().chain(&tags_after) {
        let longer = if is_one_more(&before, &after, name) && is_one_more(&tags, &tags_after, name)
        {
            &mut before
        } else if is_one_more(&after, &before, name) && is_one_more(&tags_after, &tags, name) {
            &mut after
        } else {
            continue;
        };
        if let Some(at) = longer.iter().position(|word| word == name) {
            drop(longer.remove(at));
        }
    }
    first_difference(&before, &after)
}

fn tag_names(text: &str) -> Vec<String> {
    let text = text.to_ascii_lowercase();
    let names = text.split('<').skip(1).map(|tag| {
        let tag = tag.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        let end = tag.find(|c: char| !c.is_alphanumeric());
        tag[..end.unwrap_or(tag.len())].to_owned()
    });
    names.filter(|name| !name.is_empty()).collect()
}

pub(super) fn sorted_words(before: &str, after: &str) -> Result<bool, String> {
    let read = |text: &str| {
        let mut words = wordy(text);
        words.sort_unstable();
        words
    };
    first_difference(&read(before), &read(after))
}

pub(super) fn yaml(before: &str, after: &str) -> Result<bool, String> {
    _ = sorted_words(before, after)?;
    if libyaml(before, after)? || before.trim().is_empty() && after.is_empty() {
        return Ok(true);
    }
    let compared = compare(before, after, super::yaml_tree::units)?;
    super::OWN_PARSER_ONLY.set(compared);
    Ok(compared)
}

fn libyaml(before: &str, after: &str) -> Result<bool, String> {
    use serde::Deserialize as _;
    let empty_key = |text: &str| {
        ["{ :", "- :", "? \n", "\n:", "[:", "[ :", ", : "]
            .iter()
            .any(|key| text.contains(key))
    };
    let empty_pair = |line: &str| {
        let line = line.trim_start();
        line.starts_with(": ,") || line.starts_with(':') && !line.starts_with(": ")
    };
    let question_beside_comment = before.match_indices("?#").any(|(at, _)| {
        before[..at].ends_with(|c: char| c.is_whitespace() || "{[,".contains(c)) || at == 0
    });
    if question_beside_comment
        || empty_key(after)
        || after.starts_with(':')
        || after.lines().any(empty_pair)
    {
        return Ok(false);
    }
    let colon_ends_anchor = |word: &str| word.starts_with('&') && word.contains(':');
    if opens_with_a_hash(before) || before.split_whitespace().any(colon_ends_anchor) {
        return Ok(false);
    }
    compare(before, after, |text| {
        let text = without_opening_mark(text)
            .replace(['\u{85}', '\u{2028}', '\u{2029}'], "x")
            .replace('\u{feff}', "x");
        serde_yaml_ng::Deserializer::from_str(&text)
            .map(|document| {
                serde_yaml_ng::Value::deserialize(document)
                    .ok()
                    .map(|value| format!("{value:?}"))
            })
            .collect()
    })
}

fn without_opening_mark(text: &str) -> String {
    let marked = text.trim_start_matches('\u{feff}');
    let text = if text.starts_with("\u{feff}\u{feff}") {
        marked.trim_start_matches(' ')
    } else {
        text
    };
    let mut found = String::new();
    let mut opens = true;
    for line in text.split_inclusive('\n') {
        let kept = match line.strip_prefix('\u{feff}') {
            Some(rest) if opens => rest.trim_start_matches('\u{feff}'),
            _ => line,
        };
        let content = kept.trim();
        opens &= content.is_empty() || content == "---" || content.starts_with('#');
        found.push_str(kept);
    }
    found
}

fn opens_with_a_hash(text: &str) -> bool {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let mut open = false;
    lines.any(|line| {
        let found = open && line.starts_with('#');
        let node = line.strip_prefix("---").unwrap_or(line).trim_start();
        open = node.starts_with(['|', '>']);
        found
    })
}

pub(super) fn toml(before: &str, after: &str) -> Result<bool, String> {
    _ = words(before, after)?;
    compare(before, after, |text| {
        let table = text.replace("\r\n", "\n").parse::<toml::Table>().ok()?;
        Some(vec![format!("{table:?}")])
    })
}

fn comment_words(tokens: &[Token]) -> Vec<String> {
    tokens
        .iter()
        .filter_map(|token| match token {
            Token::Comment(text) => Some(wordy(text).join(" ")),
            Token::Code(_) | Token::Number(_) | Token::Text(_) => None,
        })
        .filter(|words| !words.is_empty())
        .collect()
}

fn code(tokens: &[Token], mut unit: impl FnMut(&Token) -> Option<String>) -> Vec<String> {
    let code: Vec<&Token> = tokens
        .iter()
        .filter(|token| !matches!(token, Token::Comment(_)))
        .collect();
    let mut units = Vec::with_capacity(code.len());
    for (at, token) in code.iter().enumerate() {
        let closes = code.get(at + 1).is_none_or(|next| {
            matches!(next, Token::Code(text) if matches!(text.as_str(), ")" | "]" | "}" | ">"))
        });
        if **token == Token::Code(",".to_owned()) && closes {
            continue;
        }
        units.extend(unit(token));
    }
    units
}

fn lexed(
    before: &str,
    after: &str,
    syntax: &Syntax,
    unit: fn(&Token) -> Option<String>,
) -> Result<bool, String> {
    compare(before, after, |text| {
        let tokens = lex(text, syntax)?;
        let mut units = code(&tokens, unit);
        units.push("and the comments".to_owned());
        units.extend(comment_words(&tokens));
        Some(units)
    })
}

fn verbatim(token: &Token) -> Option<String> {
    match token {
        Token::Code(text) | Token::Number(text) | Token::Text(text) => Some(text.clone()),
        Token::Comment(_) => None,
    }
}

fn without(dropped: &[&str], token: &Token) -> Option<String> {
    verbatim(token).filter(|text| !dropped.contains(&text.as_str()))
}

fn unquoted(text: &str) -> &str {
    text.get(1..text.len().saturating_sub(1)).unwrap_or(text)
}

fn json_text(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text.chars().filter(|c| *c != '\r');
    while let Some(c) = rest.next() {
        match (c == '\\').then(|| rest.next()).flatten() {
            Some('"' | '\'') => plain.push('\''),
            Some('\n') => {}
            Some(escaped) => plain.extend([c, escaped]),
            None if c == '"' => plain.push('\''),
            None => plain.push(c),
        }
    }
    plain
}

pub(super) fn json(before: &str, after: &str) -> Result<bool, String> {
    let split = |text: &str| {
        text.replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\u{2028}', "\n\u{2028}")
            .replace('\u{2029}', "\n\u{2029}")
    };
    lexed(&split(before), &split(after), &JSON, |token| match token {
        Token::Text(text) => {
            let text = json_text(unquoted(text));
            let is_fraction = text.contains('.')
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'.')
                && text.parse::<f64>().is_ok();
            Some(if is_fraction { canonical(&text) } else { text })
        }
        Token::Code(_) | Token::Number(_) | Token::Comment(_) => verbatim(token),
    })
}

fn cooked(text: &str) -> String {
    let mut cooked = String::new();
    let mut rest = unquoted(text).chars();
    let mut high = 0;
    while let Some(c) = rest.next() {
        if c != '\\' {
            cooked.push(c);
            continue;
        }
        let code = match rest.next() {
            Some('b') => 8,
            Some('f') => 12,
            Some('n') => 10,
            Some('r') => 13,
            Some('t') => 9,
            Some('u') if rest.as_str().starts_with('{') => {
                let digits: String = rest.by_ref().skip(1).take_while(|c| *c != '}').collect();
                u32::from_str_radix(&digits, 16).unwrap_or_default()
            }
            Some('u') => {
                let digits: String = rest.by_ref().take(4).collect();
                u32::from_str_radix(&digits, 16).unwrap_or_default()
            }
            other => {
                cooked.extend(other);
                continue;
            }
        };
        match code {
            0xD800..0xDC00 => high = code - 0xD800,
            0xDC00..0xE000 => {
                cooked.extend(char::from_u32(0x1_0000 + (high << 10) + (code - 0xDC00)));
            }
            _ => cooked.extend(char::from_u32(code)),
        }
    }
    cooked
}

pub(super) fn graphql(before: &str, after: &str) -> Result<bool, String> {
    let hidden = |text: &str| text.replace("\\\"\"\"", "\u{1}");
    lexed(
        &hidden(before),
        &hidden(after),
        &GRAPHQL,
        |token| match token {
            Token::Text(text) if text.starts_with("\"\"\"") => {
                let value: String = text.split_whitespace().collect();
                Some(value.replace('\u{1}', "\"\"\""))
            }
            Token::Text(text) => Some(cooked(text)),
            Token::Code(_) | Token::Number(_) | Token::Comment(_) => {
                without(&[",", "|", "&", "(", ")"], token)
            }
        },
    )
}

fn styles(before: &str, after: &str, dialect: Dialect) -> Result<bool, String> {
    compare(before, after, |text| {
        let mut read = styles::read(text, dialect)?;
        for at in 0..read.units.len() {
            let next = |on: usize| read.units.get(at + on).map(String::as_str);
            if read.units[at] == "@else"
                && (next(1) == Some("if") || next(1) == Some(" ") && next(2) == Some("if"))
            {
                "@elseif".clone_into(&mut read.units[at]);
                read.units[at + 1].clear();
                if read.units[at + 2] == "if" {
                    read.units[at + 2].clear();
                }
            }
        }
        read.units.retain(|unit| !unit.is_empty());
        read.units.push("and the comments".to_owned());
        let mut comments = wordy(&read.comments);
        comments.sort_unstable();
        read.units.extend(comments);
        Some(read.units)
    })
}

pub(super) fn css(before: &str, after: &str) -> Result<bool, String> {
    styles(before, after, Dialect::Css)
}

pub(super) fn scss(before: &str, after: &str) -> Result<bool, String> {
    styles(before, after, Dialect::Scss)
}

pub(super) fn less(before: &str, after: &str) -> Result<bool, String> {
    styles(before, after, Dialect::Less)
}

fn go_path(path: &str) -> String {
    let mut parts = path.split('\\');
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (skip, length, base) = match part.as_bytes().first() {
            Some(b'x') => (1, 2, 16),
            Some(b'u') => (1, 4, 16),
            Some(b'U') => (1, 8, 16),
            _ => (0, 3, 8),
        };
        let code = part.get(skip..skip + length);
        match code.and_then(|code| char::from_u32(u32::from_str_radix(code, base).ok()?)) {
            Some(c) if c.is_ascii() || base == 16 && length > 2 => {
                plain.push(c);
                plain.push_str(&part[skip + length..]);
            }
            _ => {
                plain.push('\\');
                plain.push_str(part);
            }
        }
    }
    plain
}

pub(super) fn go(before: &str, after: &str) -> Result<bool, String> {
    let as_gofmt_reads = |text: &str| {
        let mut small = text.replace('\r', "");
        for digit in "0123456789+-".chars() {
            small = small.replace(&format!(".E{digit}"), &format!(".e{digit}"));
        }
        small
    };
    compare(before, after, |text| {
        let tokens = lex(&as_gofmt_reads(text), &GO)?;
        let mut units = code(&tokens, |token| match token {
            Token::Text(text) => Some(text.clone()),
            Token::Code(_) | Token::Number(_) | Token::Comment(_) => {
                without(&[";", "(", ")"], token)
            }
        });
        let imports = |unit: &String| unit == "import";
        if let (Some(first), Some(last)) = (
            units.iter().position(imports),
            units.iter().rposition(imports),
        ) {
            let is_path = |unit: &String| unit.starts_with(['"', '`']);
            let end = units[last..]
                .iter()
                .position(|unit| matches!(unit.as_str(), "func" | "var" | "type" | "const"))
                .map_or(units.len(), |end| last + end);
            let end = first
                + units[first..end]
                    .iter()
                    .rposition(is_path)
                    .map_or(0, |path| path + 1);
            for path in units[first..end].iter_mut().filter(|unit| is_path(unit)) {
                *path = go_path(&path.replace('`', "\""));
            }
            units[first..end].sort_unstable();
            units.dedup();
        }
        let is_constraint = |text: &str| {
            let line = text.trim_start_matches('/').trim_start();
            text.starts_with("//go:build") || line.starts_with("+build")
        };
        if tokens
            .iter()
            .any(|token| matches!(token, Token::Comment(text) if is_constraint(text)))
        {
            units.push("limits builds".to_owned());
        }
        let mut comments: Vec<String> = tokens
            .iter()
            .filter_map(|token| match token {
                Token::Comment(text) if !is_constraint(text) => {
                    Some(wordy(&text.replace('\r', "")))
                }
                _ => None,
            })
            .flatten()
            .collect();
        comments.sort_unstable();
        units.append(&mut comments);
        Some(units)
    })
}

fn empty_brackets(text: &str) -> Option<(usize, usize)> {
    text.match_indices('<').find_map(|(start, _)| {
        let inside = &text[start + 1..];
        let rest = inside.trim_start().strip_prefix('>')?;
        Some((start, text.len() - rest.len()))
    })
}

fn without_empty_imports(text: &str) -> String {
    let mut statements: Vec<String> = text.split_inclusive(';').map(str::to_owned).collect();
    for statement in statements.iter_mut().filter(|statement| {
        let words = without_comments(statement, crate::lang::Lang::Rust).0;
        let mut words = split_words(&words);
        words.any(|word| word == "use")
    }) {
        while let Some((end, open)) = statement.match_indices('}').find_map(|(end, _)| {
            let inside = statement[..end].trim_end_matches(|c: char| c.is_whitespace() || c == ',');
            inside.strip_suffix('{').map(|before| (end, before.len()))
        }) {
            let path = |c: char| c.is_alphanumeric() || c.is_whitespace() || "_:#".contains(c);
            let start = statement[..open].trim_end_matches(path).len();
            let start = statement[start..open]
                .rfind("use")
                .map_or(start, |at| start + at + 3);
            statement.replace_range(start..=end, " ");
        }
    }
    statements.concat()
}

fn with_joined_fields(text: &str) -> String {
    let mut joined = String::new();
    for part in text.split_inclusive('.') {
        let kept = joined.trim_end_matches(char::is_whitespace);
        if part == "." && !kept.ends_with('.') && kept.len() < joined.len() {
            joined.truncate(kept.len());
        }
        let digits = part.trim_start();
        let is_field = joined.ends_with('.')
            && !joined.ends_with("..")
            && digits.starts_with(|c: char| c.is_ascii_digit());
        let part = if is_field { digits } else { part };
        match part.strip_suffix('.') {
            Some(before) if before.ends_with(|c: char| c.is_whitespace()) => {
                let last = before.trim_end().lines().next_back().unwrap_or("");
                let stays = before.trim().is_empty() && joined.ends_with('.');
                if stays || last.contains("//") {
                    joined.push_str(part);
                } else {
                    joined.push_str(before.trim_end());
                    joined.push('.');
                }
            }
            _ => joined.push_str(part),
        }
    }
    joined
}

fn with_one_derive(text: &str) -> String {
    let text = text.replace("derive (", "derive(");
    let mut parts = text.split("#[derive(");
    let mut merged = parts.next().unwrap_or_default().to_owned();
    let mut is_behind_derive = false;
    for part in parts {
        let before = merged.trim_end().strip_suffix(")]");
        if let Some(before) = before.filter(|_| is_behind_derive) {
            merged = format!("{before}, ");
        } else {
            merged.push_str("#[derive(");
        }
        merged.push_str(part);
        is_behind_derive = part.matches(")]").count() == 1;
    }
    merged
}

fn drop_empty_parts(tokens: &mut Vec<Token>) {
    let is = |token: Option<&Token>, words: &[&str]| matches!(token, Some(Token::Code(code)) if words.contains(&code.as_str()));
    let derive = ["#", "[", "derive", "(", ")", "]"];
    for at in (0..tokens.len()).rev() {
        let (here, behind) = (tokens.get(at), tokens.get(at + 1..).unwrap_or(&[]));
        let next = behind
            .iter()
            .find(|token| !matches!(token, Token::Comment(_)));
        let is_empty = is(here, &["where"]) && is(next, &["{", ";"])
            || is(here, &[":"]) && is(next, &["{", ",", ">", "="])
            || is(here, &["in"]) && is(next, &["self", "super", "crate"]);
        let derives_nothing = derive
            .iter()
            .enumerate()
            .all(|(step, word)| is(tokens.get(at + step), &[word]));
        if derives_nothing {
            drop(tokens.drain(at..at + derive.len()));
        } else if is_empty {
            drop(tokens.remove(at));
        }
    }
}

pub(super) fn rust(before: &str, after: &str) -> Result<bool, String> {
    let makes_a_list = before
        .split("vec!")
        .skip(1)
        .any(|rest| rest.trim_start().starts_with(['{', '(']));
    let brackets = |text: &str| text.matches('[').count();
    if brackets(after) + before.matches("#[derive").count() < brackets(before) {
        return Err("fewer square brackets".to_owned());
    }
    compare(before, after, |text| {
        let text = without_empty_imports(text)
            .replace("...", " \u{2026} ")
            .replace("..", " \u{2025} ");
        let text = with_joined_fields(&text);
        let mut text = with_one_derive(&text.replace("#[derive()]", ""))
            .replace("\r\n", "\n")
            .replace("::", " ");
        while let Some(slash) = text.find("\\\n") {
            let rest = &text[slash + 2..];
            let blanks = rest.len() - rest.trim_start().len();
            text.replace_range(slash..slash + 2 + blanks, "");
        }
        while let Some((start, end)) = empty_brackets(&text) {
            text.replace_range(start..end, " ");
        }
        let mut tokens = lex(&text, &RUST)?;
        drop_empty_parts(&mut tokens);
        for at in (0..tokens.len()).rev() {
            let ends = tokens.get(at + 1).is_some_and(
                |next| matches!(next, Token::Code(sign) if ";,={>)".contains(sign.as_str())),
            );
            if ends && tokens[at] == Token::Code("+".to_owned()) {
                drop(tokens.remove(at));
            }
        }
        let mut is_import = false;
        let mut imported = std::collections::BTreeSet::new();
        tokens.retain(|token| {
            is_import |= *token == Token::Code("use".to_owned());
            let kept = !is_import || matches!(token, Token::Comment(_));
            if !kept {
                imported.extend(verbatim(token));
            }
            is_import &= *token != Token::Code(";".to_owned());
            kept
        });
        let marks: &[&str] = if makes_a_list {
            &[",", "{", "}", ";", "|", "(", ")", "[", "]"]
        } else {
            &[",", "{", "}", ";", "|", "(", ")"]
        };
        let mut units = code(&tokens, |token| without(marks, token));
        units.sort_unstable();
        units.retain(|unit| unit != "\"C\"" && unit != "use");
        let mut comments = comment_words(&tokens);
        for comment in &mut comments {
            *comment = comment.replace("/*", " ").replace("*/", " ");
        }
        let mut words: Vec<String> = comments
            .iter()
            .flat_map(|comment| comment.split_whitespace().map(str::to_owned))
            .collect();
        words.sort_unstable();
        units.extend(words);
        let marks = [",", "{", "}", ";", "use"];
        imported.retain(|unit| !marks.contains(&unit.as_str()));
        units.extend(imported);
        Some(units)
    })
}

pub(super) fn swift(before: &str, after: &str) -> Result<bool, String> {
    let count = |text: &str, wanted: &str| {
        let words = text.split(|c: char| !c.is_alphanumeric() && c != '_');
        words
            .filter(|word| word.trim_start_matches("file") == wanted)
            .count()
    };
    for word in ["private", "public", "static"] {
        if count(after, word) < count(before, word) {
            return Err(format!("`{word}` is gone"));
        }
    }
    let splits =
        count(after, "var") + count(after, "let") > count(before, "var") + count(before, "let");
    compare(before, after, |text| {
        let kinds = [
            "typealias",
            "struct",
            "class",
            "enum",
            "protocol",
            "let",
            "var",
            "func",
            "actor",
        ];
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut joined = String::new();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let is_open = words.next() == Some("import")
                && words.next().is_none_or(|word| kinds.contains(&word))
                && words.next().is_none();
            joined.push_str(line);
            joined.push(if is_open { ' ' } else { '\n' });
        }
        let text = joined
            .replace("...", " \u{2026} ")
            .replace("..", " \u{2025} ");
        let text = with_sorted_imports(&text).replace("fileprivate", "private");
        let tokens = lex(&text, &SWIFT)?;
        let mut units = code(&tokens, |token| {
            without(
                &[";", ",", "(", ")", "-", ">", "Void", "let", "var", "case"],
                token,
            )
            .map(|text| text.split_whitespace().collect())
        });
        units.extend(comment_words(&tokens));
        units.sort_unstable();
        units.dedup_by(|a, b| {
            let repeats =
                splits || matches!(a.as_str(), "private" | "public" | "static" | "import");
            a == b && repeats
        });
        Some(units)
    })
}

pub(super) fn dart(before: &str, after: &str) -> Result<bool, String> {
    lexed(before, after, &DART, |token| without(&[","], token))
}

fn dedented(text: &str) -> String {
    let lines = || text.lines().skip(1).filter(|line| !line.trim().is_empty());
    let indent = |line: &str| line.len() - line.trim_start().len();
    let shared = lines().map(indent).min().unwrap_or(0);
    let mut parts = vec![text.lines().next().unwrap_or_default()];
    let all = text.lines().skip(1);
    parts.extend(all.map(|line| {
        let is_blank = line.trim().is_empty();
        line.get(shared..)
            .unwrap_or(if is_blank { "" } else { line })
    }));
    parts.join("\n")
}

fn with_sorted_imports(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let is_import = |line: &&str| {
        let behind = line.trim_start().strip_prefix("import");
        behind.is_some_and(|behind| behind.starts_with([' ', '\t']))
    };
    let comment = |line: &str| {
        [line.find("//"), line.find("/*")]
            .into_iter()
            .flatten()
            .min()
    };
    let imports: Vec<&str> = text.lines().filter(is_import).collect();
    let mut imports: Vec<String> = imports
        .iter()
        .map(|line| &line[..comment(line).unwrap_or(line.len())])
        .map(|line| line.split_whitespace().collect::<String>())
        .map(|line| line.replacen("import", "import ", 1))
        .collect();
    imports.sort_unstable();
    imports.dedup();
    let rest: Vec<&str> = text
        .lines()
        .filter_map(|line| {
            if is_import(&line) {
                comment(line).map(|at| &line[at..])
            } else {
                Some(line)
            }
        })
        .collect();
    format!("{}\n{}", imports.join("\n"), rest.join("\n"))
}

fn take_imports(tokens: Vec<Token>) -> (Vec<Token>, std::collections::BTreeSet<String>) {
    let mut kept = Vec::new();
    let mut imports = std::collections::BTreeSet::new();
    let mut open: Option<Vec<String>> = None;
    for token in tokens {
        let word = match &token {
            Token::Comment(_) => {
                kept.push(token);
                continue;
            }
            Token::Code(word) => word.as_str(),
            _ => "",
        };
        let joins = |last: &str| matches!(last, "import" | "." | "as");
        let goes_on = open
            .as_ref()
            .and_then(|words| words.last())
            .is_some_and(|last| !word.is_empty() && (joins(last) || matches!(word, "." | "as")));
        if let Some(words) = open.as_mut().filter(|_| goes_on) {
            words.push(word.to_owned());
            continue;
        }
        imports.extend(open.take().map(|words| words.concat()));
        if word == "import" {
            open = Some(vec![word.to_owned()]);
        } else {
            kept.push(token);
        }
    }
    imports.extend(open.map(|words| words.concat()));
    (kept, imports)
}

pub(super) fn kotlin(before: &str, after: &str) -> Result<bool, String> {
    let comments_an_import = before
        .lines()
        .any(|line| line.contains("import") && line.contains('/'));
    compare(before, after, |text| {
        let (mut tokens, imports) = take_imports(lex(&text.replace("\r\n", "\n"), &KOTLIN)?);
        for at in 0..tokens.len() {
            let trims = tokens
                .get(at + 2)
                .is_some_and(|name| *name == Token::Code("trimIndent".to_owned()));
            if let Some(Token::Text(text)) = tokens.get_mut(at)
                && trims
            {
                let mut value = dedented(text);
                let quotes = value.trim_end_matches('"').len();
                let blank = value[..quotes].trim_end_matches(' ').len();
                if value[..blank].ends_with('\n') {
                    value.replace_range(blank - 1..quotes, "");
                }
                *text = value;
            }
        }
        let mut units = code(&tokens, |token| without(&[",", ";", "{", "}"], token));
        units.extend(imports);
        let mut comments = comment_words(&tokens);
        if comments_an_import {
            comments.sort_unstable();
        }
        units.extend(comments);
        Some(units)
    })
}

fn unescaped(text: &str) -> String {
    let mut plain = String::new();
    let mut rest = text;
    while let Some((start, behind)) = rest.split_once('\\') {
        plain.push_str(start);
        let code = behind.strip_prefix('u').and_then(|code| code.get(..4));
        let named = code.and_then(|code| char::from_u32(u32::from_str_radix(code, 16).ok()?));
        let (length, c) = match (named, behind.chars().next()) {
            (Some(c), _) => (5, c),
            (None, Some('t')) => (1, '\t'),
            (None, Some('r')) => (1, '\r'),
            (None, Some(c)) => {
                plain.push('\\');
                (c.len_utf8(), c)
            }
            (None, None) => break,
        };
        plain.push(c);
        rest = &behind[length..];
    }
    plain + rest
}

pub(super) fn terraform(before: &str, after: &str) -> Result<bool, String> {
    let plain = |text: &str| text.replace("\"${", "{").replace("}\"", "}");
    let marks = [",", "$", "{", "}", "(", ")"];
    let unwraps = before.contains("\"${");
    let dropped = if unwraps { &marks[..] } else { &marks[..4] };
    compare(&plain(before), &plain(after), |text| {
        let tokens = lex(text, &TERRAFORM)?;
        let mut units = code(&tokens, |token| {
            without(dropped, token).map(|text| {
                let text = unescaped(text.trim_matches('"'));
                let mut parts = text.split("${");
                let start = parts.next().unwrap_or_default().to_owned();
                parts.fold(start, |text, part| {
                    let (value, behind) = part.split_once('}').unwrap_or(("", part));
                    let value: String = value.split_whitespace().collect();
                    format!("{text}${{{value}}}{behind}")
                })
            })
        });
        for at in (1..units.len()).rev() {
            if units[at] == "." && units[at - 1].bytes().all(|b| b.is_ascii_digit()) {
                drop(units.remove(at));
            }
        }
        units.retain(|unit| !matches!(unit.as_str(), "(" | ")"));
        for at in (0..units.len()).rev() {
            let is_kind = |at: usize, kinds: &[&str]| {
                units
                    .get(at)
                    .is_some_and(|unit| kinds.contains(&unit.as_str()))
            };
            if is_kind(at, &["string", "any"])
                && at
                    .checked_sub(1)
                    .is_some_and(|at| is_kind(at, &["list", "map", "set"]))
            {
                drop(units.remove(at));
            }
        }
        units.push("and the comments".to_owned());
        units.extend(comment_words(&tokens));
        Some(units)
    })
    .and_then(|compared| {
        let brackets = |text: &str| signs(text, "()").len();
        let has_a_type = ["list", "map", "set"]
            .iter()
            .any(|kind| before.contains(kind));
        if !unwraps && !has_a_type && brackets(before) != brackets(after) {
            return Err("other round brackets".to_owned());
        }
        Ok(compared)
    })
}

fn end_mark(behind: &str) -> String {
    let mark = behind.strip_prefix('-').unwrap_or(behind);
    let line = mark.lines().next().unwrap_or_default();
    line.trim_start().replace(['"', '\'', '\\'], "")
}

fn with_end_marks(before: &str, after: &str) -> String {
    let trimmed = |mark: &'_ str| mark.trim_matches([' ', '\t']).to_owned();
    let mut marks: Vec<&str> = after
        .lines()
        .rev()
        .take_while(|mark| {
            !before.lines().any(|line| line.trim() == trimmed(mark))
                && before.split("<<").skip(1).any(|rest| {
                    !trimmed(mark).is_empty() && end_mark(rest).starts_with(&trimmed(mark))
                })
        })
        .collect();
    marks.reverse();
    format!("{before}\n{}", marks.join("\n"))
}

fn shell_commands(text: &str) -> Vec<String> {
    const KEYWORDS: [&str; 10] = [
        "if", "while", "until", "then", "do", "else", "elif", "fi", "done", "esac",
    ];
    let mut commands = vec![Vec::new()];
    for line in text
        .replace("\\\n", " ")
        .split(['\n', ';', '|', '(', ')', '&'])
    {
        commands.push(Vec::new());
        for word in split_words(line) {
            if KEYWORDS.contains(&word) {
                commands.push(vec![word.to_owned()]);
                commands.push(Vec::new());
            } else if let Some(command) = commands.last_mut() {
                command.push(word.to_owned());
            }
        }
    }
    for command in &mut commands {
        command.sort_unstable();
    }
    commands.concat()
}

pub(super) fn shell(before: &str, after: &str) -> Result<bool, String> {
    let before = &with_end_marks(&before.replace('\0', ""), after);
    let read = |text: &str| {
        let mut text = text.replace("\\\n", "");
        for sign in [")", ";", "&", "|"] {
            text = text.replace(&format!("{sign}#"), &format!("{sign} #"));
        }
        let (code, comments) = without_comments(&text, crate::lang::Lang::Shell);
        wordy(&format!("{code}\n{comments}"))
    };
    let mut found = read(after);
    let mut expected = read(before);
    if before.contains("<<") {
        found.sort_unstable();
        expected.sort_unstable();
        found.retain(|word| expected.binary_search(word).is_ok());
        found.dedup();
        expected.dedup();
    }
    let moves_a_redirection = before.contains(['<', '>'])
        && first_difference(&shell_commands(before), &shell_commands(after)).is_ok();
    if !moves_a_redirection {
        _ = first_difference(&expected, &found)?;
    }
    let strips = |text: &str| vec![text.replace("\\\n", "").matches("<<-").count().to_string()];
    _ = first_difference(&strips(before), &strips(after))?;
    let read = |text: &str| signs(&text.replace("\\\n", ""), "\"'<>=!&|+*%^~?@-");
    let (mut before, mut after) = (read(before), read(after));
    if moves_a_redirection {
        before.sort_unstable();
        after.sort_unstable();
    }
    first_difference(&before, &after)
}

pub(super) fn java(before: &str, after: &str) -> Result<bool, String> {
    let read = |text: &str| {
        let mut text = text.to_owned();
        let lexed = crate::comments::lex(&text, crate::lang::Lang::Java);
        let mut found: Vec<_> = lexed.every_comment().collect();
        found.sort_by_key(|comment| comment.start);
        for comment in found.into_iter().rev() {
            let mut body = comment.body.clone();
            for (at, _) in comment.body.match_indices('<').rev() {
                let tag = comment.body[at + 1..].trim_start_matches('/');
                let is_paragraph = tag
                    .strip_prefix(['p', 'P'])
                    .is_some_and(|behind| !behind.starts_with(char::is_alphanumeric));
                if is_paragraph {
                    let name = comment.body.len() - tag.len();
                    let end = tag[1..].find(['>', '<']).unwrap_or(0);
                    body.replace_range(name..=name + end, " ");
                }
            }
            let ahead = text[..comment.start].rsplit(';').next().unwrap_or("");
            if ahead.trim_start().starts_with("import") {
                " ".clone_into(&mut body);
            }
            text.replace_range(comment.start..comment.end, &body);
        }
        while let Some(start) = text
            .match_indices("import")
            .map(|(at, word)| (at, &text[at + word.len()..]))
            .find(|(_, rest)| rest.starts_with(|c: char| c.is_whitespace() || c == '/'))
            .map(|(at, _)| at)
        {
            let end = text[start..]
                .find(';')
                .map_or(text.len(), |end| start + end);
            text.replace_range(start..end, " ");
        }
        let mut words = wordy(&text);
        words.sort_unstable();
        words
    };
    _ = first_difference(&read(before), &read(after))?;
    sorted_signs(before, after, "=!&|-%^~?")
}

fn php_uses_apart(text: &str) -> String {
    let mut apart = String::new();
    let mut rest = text;
    while let Some(open) = rest.find("\\{") {
        let group = &rest[open + 2..];
        let Some(end) = group.find('}') else {
            break;
        };
        let start = rest[..open]
            .rfind(|c: char| !c.is_alphanumeric() && c != '_' && c != '\\')
            .map_or(0, |at| at + 1);
        let prefix = &rest[start..open];
        apart.push_str(&rest[..start]);
        for name in group[..end]
            .split(',')
            .filter(|name| !name.trim().is_empty())
        {
            apart.push_str(prefix);
            apart.push('\\');
            apart.push_str(name);
            apart.push(' ');
        }
        rest = &group[end + 1..];
    }
    apart + rest
}

fn without_end_tag(text: &str) -> &str {
    let text = text.trim_end();
    text.strip_suffix("?>").unwrap_or(text)
}

pub(super) fn php(before: &str, after: &str) -> Result<bool, String> {
    let (before, after) = (without_end_tag(before), without_end_tag(after));
    let spells_out =
        before.contains('?') && after.matches("|null").count() > before.matches("|null").count();
    let after = if spells_out {
        &after.replace("|null", "")
    } else {
        after
    };
    let before = if spells_out {
        &before.replace("|null", "")
    } else {
        before
    };
    let read = |text: &str| {
        let text = php_uses_apart(text);
        let (code, comments) = without_comments(&text, crate::lang::Lang::Php);
        let mut words = code_words_of(&format!("{code}\n{comments}"));
        let mut modifiers = Vec::new();
        words.retain(|word| {
            if !matches!(word.as_str(), "readonly" | "public" | "static") {
                modifiers.clear();
                return word != "use";
            }
            let is_new = !modifiers.contains(word);
            modifiers.push(word.clone());
            is_new
        });
        words.sort_unstable();
        words
    };
    _ = first_difference(&read(before), &read(after))?;
    sorted_signs(before, after, "<>=!&|+-%^~@$")
}

pub(super) fn proto(before: &str, after: &str) -> Result<bool, String> {
    _ = sorted_words(before, after)?;
    sorted_signs(before, after, "=+-")
}

fn squeezed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn markdown(before: &str, after: &str) -> Result<bool, String> {
    if before.contains("$$") || before.lines().any(opens_note_in_note) {
        return Ok(false);
    }
    let shown = compare(before, after, |text| Some(rendered(&page(text))));
    if shown.is_err() && before.contains('\t') {
        let spaced = |text: &str| Some(rendered(&page(&without_opening_tabs(text))));
        return compare(before, after, spaced).or(shown);
    }
    shown
}

fn opens_note_in_note(line: &str) -> bool {
    let line = line.trim_start_matches(|c: char| c.is_whitespace() || "-*+>".contains(c));
    line.strip_prefix("[^")
        .and_then(|note| note.split_once("]:"))
        .is_some_and(|(_, text)| text.trim_start().starts_with("[^"))
}

fn without_opening_tabs(text: &str) -> String {
    let mut plain = String::new();
    for line in text.split_inclusive('\n') {
        let mut column = 0;
        let mut opens = true;
        for c in line.chars() {
            opens &= c.is_whitespace() || c.is_ascii_digit() || "-*+>.)".contains(c);
            let width = if c == '\t' && opens {
                4 - column % 4
            } else {
                1
            };
            if c == '\t' && opens {
                plain.extend(std::iter::repeat_n(' ', width));
            } else {
                plain.push(c);
            }
            column += width;
        }
    }
    plain
}

fn cells(line: &str) -> usize {
    let line = line.trim_start_matches(['>', ' ']).trim_end();
    if line == "|" {
        return 0;
    }
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);
    line.replace("\\|", "").matches('|').count() + 1
}

fn quotes(line: &str) -> usize {
    line.len() - line.trim_start_matches(['>', ' ']).len()
}

fn is_blank(line: &str) -> bool {
    line.len() == quotes(line)
}

fn without_front_blanks(text: String) -> String {
    let opening = text
        .lines()
        .next()
        .filter(|line| matches!(line.trim_end(), "---" | "---yaml"));
    let rest = opening.map(|line| {
        let blank = text[line.len()..]
            .split_inclusive('\n')
            .take_while(|line| line.trim().is_empty())
            .map(str::len)
            .sum::<usize>();
        &text[line.len() + blank..]
    });
    match rest {
        Some(rest) if rest.starts_with("---") => format!("---\n{rest}"),
        Some(rest)
            if rest
                .trim_start_matches(' ')
                .starts_with(char::is_alphanumeric)
                && rest.lines().next().is_some_and(|line| line.contains(':')) =>
        {
            format!("---\n{rest}")
        }
        _ => text,
    }
}

#[derive(Default)]
struct TagLines {
    after: bool,
    below: bool,
}

#[derive(Default)]
struct Page {
    lines: Vec<String>,
    fence: Option<char>,
    fence_column: usize,
    fence_depth: usize,
    fence_length: usize,
    in_table: bool,
    tag: TagLines,
    written: Option<(usize, String)>,
    item: usize,
    outer_item: usize,
    in_code: bool,
}

fn item_width(inside: &str) -> usize {
    let rest = inside.trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = if rest.len() < inside.len() {
        rest.strip_prefix(['.', ')'])
    } else {
        rest.strip_prefix(['-', '*', '+'])
    };
    match rest {
        Some(rest) if rest.trim().is_empty() => inside.len() - rest.len() + 1,
        Some(rest) if rest.starts_with(' ') => {
            let spaces = rest.len() - rest.trim_start_matches(' ').len();
            inside.len() - rest.len() + if spaces > 4 { 1 } else { spaces }
        }
        _ => 0,
    }
}

fn column_of(line: &str) -> usize {
    line.chars()
        .take_while(|c| matches!(c, ' ' | '\t'))
        .fold(0, |column, c| {
            if c == '\t' {
                (column + 4) & !3
            } else {
                column + 1
            }
        })
}

fn follows_a_quote_mark(before: &str) -> bool {
    before
        .strip_suffix('>')
        .is_some_and(|rest| rest.is_empty() || rest.ends_with([' ', '>']))
}

fn without_quoted_tabs(line: &str) -> String {
    let mut plain = String::new();
    for c in line.chars() {
        if c == '\t'
            && !plain.starts_with("    ")
            && !plain
                .trim_start()
                .trim_start_matches(['-', '*', '+'])
                .starts_with("     ")
            && follows_a_quote_mark(plain.trim_end_matches(' '))
        {
            let width = 4 - plain.chars().count() % 4;
            plain.extend(std::iter::repeat_n(' ', width));
        } else {
            plain.push(c);
        }
    }
    plain
}

fn with_plain_end(line: &str) -> String {
    let feeds = line.trim_end_matches([' ', '\t']);
    let broken_feed = if line.ends_with("  ") { "  " } else { "" };
    let unfed = feeds.trim_end_matches(['\u{c}', ' ', '\t']).to_owned() + broken_feed;
    let line = if feeds.ends_with('\u{c}') && feeds.len() < line.len() {
        unfed.as_str()
    } else {
        line
    };
    let bare = line.trim_end_matches('\u{c}');
    let marks = bare.len() < line.len()
        && !bare.is_empty()
        && !bare
            .trim_start()
            .contains(|c: char| c.is_alphanumeric() || c.is_whitespace());
    let escaped = format!("\\{}", bare.trim_start());
    let line = if marks { escaped.as_str() } else { bare };
    let end = &line[line.trim_end_matches([' ', '\t']).len()..];
    let breaks = end.contains('\t') && end.ends_with("  ");
    let broken = format!("{}  ", line.trim_end());
    let slashes = line.trim_end().len() - line.trim_end().trim_end_matches('\\').len();
    if end.contains('\t') && !breaks && slashes % 2 == 1 {
        return line.trim_end().to_owned() + "\\";
    }
    if breaks {
        broken
    } else if end.contains('\t') || line.trim_start_matches(['>', ' ', '\t']).starts_with("{%") {
        line.trim_end().to_owned()
    } else {
        line.to_owned()
    }
}

fn opens_html(inside: &str) -> bool {
    let Some(tag) = inside.strip_prefix('<') else {
        return false;
    };
    let name = tag.strip_prefix('/').unwrap_or(tag);
    let end = name
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(name.len());
    let blocks = " address article aside base basefont blockquote body caption center col colgroup \
        dd details dialog dir div dl dt fieldset figcaption figure footer form frame frameset h1 h2 \
        h3 h4 h5 h6 head header hr html iframe legend li link main menu menuitem nav noframes ol \
        optgroup option p param pre script search section style summary table tbody td textarea \
        tfoot th thead title tr track ul ";
    tag.starts_with("!--")
        || tag.starts_with('?')
        || tag
            .strip_prefix('!')
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '['))
        || end > 0 && blocks.contains(&format!(" {} ", name[..end].to_lowercase()))
}

fn opens_tag(inside: &str) -> bool {
    inside.strip_prefix('<').is_some_and(|name| {
        opens_html(inside)
            || inside.trim_end().ends_with('>')
                && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/')
    })
}

fn is_heading(inside: &str) -> bool {
    let text = inside.trim_start_matches('#');
    text.len() < inside.len() && (text.is_empty() || text.starts_with([' ', '\t']))
}

fn is_rule(line: &str) -> bool {
    let line = line.trim_start_matches(['>', ' ']);
    ['-', '*', '_'].iter().any(|mark| {
        line.matches(*mark).count() >= 3
            && line.chars().all(|c| c == *mark || matches!(c, ' ' | '\t'))
    })
}

impl Page {
    fn ends_blank(&self) -> bool {
        self.lines.last().is_none_or(|line| is_blank(line))
    }

    fn fenced(&mut self, line: &str) -> bool {
        let depth = if column_of(line) < 4 {
            line[..quotes(line)].matches('>').count()
        } else {
            0
        };
        let leaves_item = self.item > 0
            && self.fence_column >= self.item
            && column_of(line) < self.item
            && !line.trim().is_empty()
            && self.fence_depth == 0;
        if self.fence.is_some() && (depth < self.fence_depth || leaves_item) {
            self.fence = None;
        }
        let content = line.trim_start().trim_start_matches(['>', ' ']);
        let column = column_of(line);
        let is_deep = column
            >= if column >= self.item {
                self.item + 4
            } else {
                4
            };
        let is_code = is_deep && (self.ends_blank() || self.in_code);
        self.in_code = is_code && self.item == 0 || self.in_code && line.trim().is_empty();
        if ["```", "~~~"].iter().any(|run| content.starts_with(run)) && !is_code {
            let opener = content.chars().next();
            self.in_table = false;
            let after = opener.map_or(content, |mark| content.trim_start_matches(mark));
            let length = content.len() - after.len();
            let closes = length >= self.fence_length && after.trim().is_empty();
            self.fence = match self.fence {
                None => {
                    self.fence_column = column_of(line);
                    self.fence_depth = depth;
                    self.fence_length = length;
                    if self.fence_column < self.item {
                        self.item = 0;
                    }
                    opener
                }
                open if open == opener
                    && closes
                    && column_of(line) < (self.fence_column | 3) + 1 =>
                {
                    None
                }
                open => open,
            };
            return true;
        }
        self.fence.is_some()
    }

    fn is_below_a_deeper_line(&self, header_depth: usize) -> bool {
        let depth = |line: &str| line[..quotes(line)].matches('>').count();
        self.lines
            .iter()
            .rev()
            .take_while(|above| {
                let text = &above[quotes(above)..];
                !is_blank(above)
                    && !["```", "~~~"].iter().any(|fence| text.starts_with(fence))
                    && !is_heading(text)
                    && !above.trim_end().ends_with("]:")
                    && item_width(&above[quotes(above)..]) == 0
                    && !opens_html(&above[quotes(above)..])
            })
            .any(|above| depth(above) > header_depth && !above[quotes(above)..].starts_with("<!--"))
    }

    fn row(&mut self, line: String, indent: usize) -> String {
        if self.in_table {
            let inside = &line[quotes(&line)..];
            let depth = |line: &str| line[..quotes(line)].matches('>').count();
            let opens = self
                .lines
                .last()
                .is_some_and(|last| depth(last) != depth(&line))
                || item_width(inside) > 0
                || is_rule(inside)
                || is_heading(inside)
                || opens_html(inside)
                || ["```", "~~~"].iter().any(|fence| inside.starts_with(fence));
            let inner = if quotes(&line) < self.item {
                indent
            } else {
                indent.saturating_sub(self.item)
            };
            let leaves_item = self.item > 0 && quotes(&line) < self.item;
            if inner < 4 && !is_blank(&line) && !opens && !leaves_item {
                return line;
            }
            self.in_table = false;
            if !opens || opens_html(inside) {
                let is_code = self.item == 0 && line.starts_with("    ");
                let start = if is_code { 0 } else { quotes(&line) };
                self.lines.push(line[..start].to_owned());
            }
        }
        if !is_delimiter_row(&line) {
            return line;
        }
        let inner = if quotes(&line) < self.item {
            indent
        } else {
            indent.saturating_sub(self.item)
        };
        if inner >= 4 {
            let below_block = self.lines.last().is_some_and(|last| {
                let last = &last[quotes(last)..];
                last.starts_with('#') || last.starts_with("<!--") || is_rule(last)
            });
            return if self.ends_blank() || below_block {
                line
            } else {
                line.replace('|', "\\|")
            };
        }
        let Some(shown) = self.lines.pop() else {
            return line;
        };
        let header = match &self.written {
            Some((at, written)) if *at == self.lines.len() => written.clone(),
            _ => shown.clone(),
        };
        let name = header[quotes(&header)..].trim();
        let is_bare = matches!(name, "-" | "*" | "+");
        let is_text = (is_bare || name.starts_with(|c: char| c.is_ascii_digit() && c != '1'))
            && self.item == 0
            && !self.ends_blank();
        let width = if is_text { 0 } else { item_width(name) };
        let is_other = is_bare && !is_text
            || is_heading(name)
            || name.starts_with("-->")
            || name.starts_with("<!--")
            || (header.starts_with("    ") && quotes(&header) >= self.item + 4)
            || is_rule(&header)
            || (item_width(name) > 0 || quotes(&header) >= self.item) && quotes(&line) < self.item;
        let depth = |line: &str| line[..quotes(line)].matches('>').count();
        let is_lazy = self.is_below_a_deeper_line(depth(&header));
        if is_blank(&header)
            || is_other
            || is_lazy
            || (item_width(name) == 0
                && quotes(&header) < self.item
                && !self.ends_blank()
                && !self.ends_in_open_fence()
                && !self.ends_in_empty_item())
            || depth(&header) != depth(&line)
            || cells(&header[quotes(&header) + width.min(name.len())..]) != cells(&line)
        {
            self.lines.push(shown);
            let ticks: usize = self
                .lines
                .iter()
                .rev()
                .take_while(|above| !is_blank(above))
                .map(|above| above.matches('`').count())
                .sum();
            if ticks % 2 == 1 {
                return line;
            }
            return line.replace('|', "\\|");
        }
        self.in_table = true;
        let (start, name) = header.split_at(quotes(&header));
        if !self.ends_blank() && !self.ends_in_empty_item() {
            self.lines.push(start.to_owned());
        }
        let bar = if name.starts_with('|') || width > 0 {
            ""
        } else {
            "|"
        };
        let end = match name.contains('|') {
            true if name.ends_with('\\') => " |",
            true => "",
            false => "|",
        };
        self.lines.push(format!("{start}{bar}{name}{end}"));
        line[..quotes(&line)].to_owned() + &"| - ".repeat(cells(&line)) + "|"
    }

    fn part_blocks(&mut self, line: &str, content: &str, indent: usize) {
        let note = ["!!! ", "??? ", "???+ "]
            .iter()
            .any(|mark| content.starts_with(mark));
        let is_item = |line: &str| item_width(&line[quotes(line)..]) > 0;
        let depth = |line: &str| line[..quotes(line)].matches('>').count();
        let tag_below_false_tag = opens_tag(&content[quotes(content)..])
            && !opens_html(&content[quotes(content)..])
            && self
                .lines
                .iter()
                .rev()
                .take_while(|above| !is_blank(above))
                .any(|above| {
                    let text = &above[quotes(above)..];
                    text.starts_with('<') && !opens_tag(text) && depth(above) > depth(line)
                });
        let item = indent < 4
            && self.outer_item == 0
            && is_item(content)
            && !content[quotes(content)..].starts_with(|c: char| c.is_ascii_digit() && c != '1')
            && content.contains('|')
            && self
                .lines
                .last()
                .is_some_and(|last| last.contains('|') && !is_item(last));
        let below_empty_item = indent < 2 && self.ends_in_empty_item() && content.starts_with('[');
        if (note && !self.ends_blank()) || item || below_empty_item || tag_below_false_tag {
            self.lines.push(line[..quotes(line)].to_owned());
        }
        if self.tag.below && indent < 4 && !is_blank(line) {
            self.lines.push(String::new());
        }
        self.tag.below = indent >= 4 && (self.tag.below || self.tag.after);
        self.tag.after = content.starts_with("{%")
            && content
                .get(2..)
                .is_some_and(|tag| tag.trim_end().ends_with("%}"));
    }

    fn ends_in_open_fence(&self) -> bool {
        self.lines.last().is_some_and(|last| {
            let text = last.trim_start_matches(|c: char| c == ' ' || "-*+>".contains(c));
            text.starts_with("```") || text.starts_with("~~~")
        })
    }

    fn ends_in_empty_item(&self) -> bool {
        let is_bare = |line: &str| {
            let marks = line[quotes(line)..].split_whitespace();
            (1..=2).contains(&marks.clone().count())
                && marks
                    .into_iter()
                    .all(|mark| matches!(mark, "-" | "*" | "+"))
        };
        let Some(last) = self.lines.last().filter(|last| is_bare(last)) else {
            return false;
        };
        self.lines.iter().rev().nth(1).is_none_or(|above| {
            let width = item_width(&above[quotes(above)..]);
            is_blank(above)
                || is_bare(above)
                || quotes(last) == 0 && above.starts_with('>')
                || width > 0 && quotes(last) < quotes(above) + width
        })
    }

    fn note(&mut self, mut line: String, content: &str, indent: usize) -> Option<String> {
        let inside = &content[quotes(content)..];
        let indent = [self.item, self.outer_item, 0]
            .iter()
            .find_map(|&item| indent.checked_sub(item))
            .unwrap_or(indent);
        let label = inside
            .strip_prefix("[^")
            .and_then(|rest| rest.split_once("]:"));
        let below_definition = self
            .lines
            .iter()
            .rev()
            .take_while(|above| !is_blank(above))
            .map(|above| &above[quotes(above)..])
            .take_while(|above| !above.starts_with("<!--"))
            .scan(false, |closed, above| {
                *closed |= above.contains("]:");
                let is_name = !["[^", "[]"].iter().any(|start| above.starts_with(start))
                    && above.trim_end() != "[";
                Some(*closed && above.starts_with('[') && is_name)
            })
            .any(|opens| opens);
        let continues = !below_definition
            && self.lines.last().is_some_and(|last| {
                let text = last[quotes(last)..].trim_end();
                !is_blank(last)
                    && item_width(text) <= text.len()
                    && !last.contains("]:")
                    && !last.contains("-->")
                    && !last[quotes(last)..].starts_with("<!--")
                    && !last.trim_start().starts_with("```")
                    && !last.trim_start().starts_with("~~~")
                    && !last[quotes(last)..].starts_with('#')
                    && !is_rule(last)
            });
        if label.is_some_and(|(label, _)| label.contains('\u{c}')) {
            line = line.replace('\u{c}', "f");
        }
        if label.is_some_and(|(label, _)| label.contains([' ', '\t'])) {
            let mark = if label.is_some_and(|(label, _)| label.contains('[')) {
                "\\[^"
            } else {
                "[x"
            };
            line = line.replacen("[^", mark, 1);
        } else if label.is_some_and(|(label, _)| !label.is_empty())
            && indent >= 4
            && continues
            && let Some(last) = self.lines.last_mut()
        {
            last.push(' ');
            last.push_str(inside);
            return None;
        } else if label.is_some_and(|(label, _)| !label.is_empty())
            && indent >= 4
            && below_definition
            && !self
                .lines
                .last()
                .is_some_and(|last| last.trim_end().ends_with("]:"))
        {
            line = line.replacen("[^", "\\[^", 1);
            if label.is_some_and(|(_, target)| !target.trim().contains(char::is_whitespace)) {
                line = line.replacen("]:", "]: ", 1);
            }
        }
        Some(line)
    }

    fn track_item(&mut self, line: &str, inside: &str, indent: usize) {
        let is_code =
            indent >= 4 && self.item == 0 && self.lines.last().is_none_or(|l| is_blank(l));
        let width = if is_code { 0 } else { item_width(inside) };
        self.outer_item = self.item;
        let depth = |line: &str| line[..quotes(line)].matches('>').count();
        if indent < 4
            && self
                .lines
                .last()
                .is_none_or(|last| depth(last) < depth(line))
        {
            self.item = 0;
        }
        let below_bare_item = self.lines.last().is_some_and(|last| {
            let last = last[quotes(last)..].trim_end();
            item_width(last) > last.len()
                || last
                    .trim_start_matches(['-', '*', '+'])
                    .starts_with("     ")
        });
        if below_bare_item && width == 0 && quotes(line) < self.item {
            self.item = 0;
        }
        if width > 0 || (self.ends_blank() && !is_blank(line) && quotes(line) < self.item) {
            self.item = if width > 0 { quotes(line) + width } else { 0 };
        }
    }

    fn add(&mut self, line: &str) {
        let spaced = if self.fence.is_none() && line.trim_start_matches(['>', ' ']).starts_with('#')
        {
            line.replace('\t', " ")
        } else if self.fence.is_none() {
            without_quoted_tabs(line)
        } else {
            line.to_owned()
        };
        let line = spaced.as_str();
        let ended = with_plain_end(line);
        let line = ended.as_str();
        let content = line.trim_start_matches([' ', '\t']);
        let fenced = self.fenced(line);
        let is_plain = self.item == 0 && self.fence_depth == 0;
        if fenced && is_plain && self.fence_column > 0 && line.starts_with('\t') {
            self.lines.push(line.replacen('\t', "    ", 1));
            return;
        }
        if fenced && (is_plain || !line.starts_with("  ")) {
            self.lines.push(line.to_owned());
            return;
        }
        let indent = column_of(line);
        let line = " ".repeat(indent) + content;
        if fenced {
            self.lines.push(line);
            return;
        }
        let inside = &content[quotes(content)..];
        let Some(mut line) = self.note(line, content, indent) else {
            return;
        };
        if !inside.is_empty() && inside.chars().all(|c| matches!(c, '\u{b}' | '\u{c}')) {
            line = line.replace(['\u{b}', '\u{c}'], "x");
        }
        let ends_in_address = line.ends_with('\\')
            && line.rsplit([' ', '>', '\t']).next().is_some_and(|word| {
                ["http://", "https://"]
                    .iter()
                    .any(|start| word.starts_with(start))
            });
        if inside.starts_with("\\)") {
            line = line.replacen("\\)", "&#41;", 1);
        }
        let bare = inside.trim_matches([' ', '\t', '\u{c}']);
        if matches!(bare, "[^" | "\\[^") {
            line = line.replace("\\[^", "[^").replace("[^", "[x");
        }
        line = line.replace("[^ ", "[x ");
        if ends_in_address {
            line.push('\\');
        }
        let written = line.clone();
        let is_row = |c: char| matches!(c, '|' | '-' | ':') || c.is_whitespace();
        let below_rule = indent >= 4
            && (self.lines.last().is_some_and(|last| is_rule(last))
                || self.item == 0 && (self.lines.is_empty() || self.ends_blank()));
        if !inside.starts_with("- ")
            && !below_rule
            && inside.contains('-')
            && inside.chars().all(is_row)
            && !is_delimiter_row(&line)
            && !self.in_table
        {
            line = line.replace('|', "\\|");
        }
        let indent_inside = content[..quotes(content)]
            .rfind('>')
            .map_or(indent, |at| quotes(content).saturating_sub(at + 2));
        self.track_item(&line, inside, indent);
        let line = if below_rule && indent_inside < indent {
            self.in_table = false;
            line
        } else {
            self.row(line, indent_inside)
        };
        let underlines = ['-', '=']
            .iter()
            .any(|mark| inside.trim_end().chars().all(|c| c == *mark));
        let below_note = !inside.is_empty()
            && self.lines.last().is_some_and(|last| {
                let target = last
                    .strip_prefix("    \\[^")
                    .and_then(|note| note.split_once("]: "));
                target.is_some_and(|(_, target)| !target.contains(char::is_whitespace))
            });
        let below_open_note =
            below_note && self.lines.last().is_some_and(|last| last.ends_with("]: "));
        if below_open_note && let Some(last) = self.lines.last_mut() {
            last.push_str(inside);
            return;
        }
        let line = if below_note {
            self.lines.push(String::new());
            line.trim_start().to_owned()
        } else {
            line
        };
        let line = if below_note && underlines {
            line.replacen(inside, &format!("\\{inside}"), 1)
        } else {
            line
        };
        self.part_blocks(&line, content, indent_inside);
        if line != written {
            self.written = Some((self.lines.len(), written));
        }
        self.lines.push(line);
    }

    fn finish(mut self) -> String {
        for at in (1..self.lines.len()).rev() {
            let text = self.lines[at].trim_start_matches(['>', ' ']).to_owned();
            let above = &self.lines[at - 1];
            let opens = above.trim_start_matches(['>', ' ']);
            let is_open = ["[ ]", "[x]", "[X]"].iter().any(|task| {
                opens.ends_with(' ')
                    && opens.trim_end().strip_suffix(task).is_some_and(|marker| {
                        item_width(marker) == marker.len() && !marker.is_empty()
                    })
            });
            let continues = !text.is_empty()
                && item_width(&text) == 0
                && !text.starts_with(['#', '`', '~'])
                && !opens_html(&text);
            if is_open && continues {
                let joined = format!("{} {text}", above.trim_end());
                self.lines[at - 1] = joined;
                drop(self.lines.remove(at));
            }
        }
        let bare = |line: &str| matches!(line[quotes(line)..].trim(), "-" | "*" | "+");
        for at in 1..self.lines.len() {
            let line = self.lines[at].trim();
            let ends = self.lines.get(at + 1).is_none_or(|next| {
                let next = &next[quotes(next)..];
                next.is_empty() || item_width(next) > 0
            });
            if ends && matches!(line, "[x]" | "[X]" | "[ ]") && bare(&self.lines[at - 1]) {
                self.lines[at] = self.lines[at]
                    .replace('[', "(")
                    .replace(']', ")")
                    .replace('X', "x");
            }
        }
        for line in &mut self.lines {
            for (task, word) in [("[x]", "(x)"), ("[X]", "(x)"), ("[ ]", "( )")] {
                if let Some(marker) = line.trim_end().strip_suffix(task)
                    && marker.ends_with(' ')
                    && !is_blank(marker)
                    && marker.trim_start_matches(['>', ' ']).trim_end().len() < 5
                {
                    *line = marker.to_owned() + word;
                }
            }
        }
        self.lines.join("\n") + "\n"
    }
}

fn page(text: &str) -> String {
    if text.trim().is_empty() {
        return String::new();
    }
    let text = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{85}', "x")
        .replace("[^]", "[\\^]");
    let mut text = without_front_blanks(text);
    let is_mark = |line: &str| line.trim_end_matches([' ', '\t']) == "+++";
    if text.lines().next().is_some_and(is_mark)
        && let Some(end) = text.lines().skip(1).position(is_mark)
    {
        let lines = |from: usize, count: usize| {
            let lines: Vec<&str> = text.lines().skip(from).take(count).collect();
            lines.join("\n")
        };
        let front = lines(1, end);
        let front = if front.trim().is_empty() {
            "+++\n\n+++\n\n".to_owned()
        } else {
            format!("```\n{front}\n```\n\n")
        };
        text = front + &lines(end + 2, usize::MAX) + "\n";
    }
    if !text.starts_with('\u{feff}') {
        text = text.replace('\u{feff}', "x");
    }
    let text = if column_of(text.trim_start_matches('\n')) < 4 {
        text.trim_start()
    } else {
        ""
    }
    .strip_prefix('\u{feff}')
    .map_or(text.as_str(), |rest| {
        let rest = rest.trim_start_matches('\u{feff}');
        if column_of(rest) < 4 {
            rest.trim_start_matches(' ')
        } else {
            rest
        }
    });
    let mut page = Page::default();
    let front = front_lines(text);
    for (at, line) in text.lines().enumerate() {
        let is_shown = page.fence.is_none();
        let shown = line.trim_end_matches([' ', '\t']);
        let end = &line[shown.len()..];
        let is_broken = !end.contains('\t') || end.ends_with("  ");
        let line = if is_broken || !shown.ends_with('>') {
            line
        } else {
            shown
        };
        let line = if is_shown {
            line.replace("<!\u{b}", "<!.")
                .replace('\u{b}', "x")
                .replace("[\t]", "[ ]")
        } else {
            line.to_owned()
        };
        if at > front && is_shown && page.ends_blank() && line.trim_end() == "---" {
            page.add("***");
        } else if is_shown
            && !line.is_empty()
            && line.contains('\u{c}')
            && line[quotes(&line)..]
                .chars()
                .all(|c| matches!(c, '\u{c}' | ' '))
        {
            page.lines.push(line[..quotes(&line)].to_owned() + "&#32;");
        } else {
            page.add(&line);
        }
    }
    page.finish()
}

fn front_lines(text: &str) -> usize {
    let mut lines = text.lines().enumerate();
    let opens = lines
        .next()
        .is_some_and(|(_, line)| line.trim_end() == "---")
        && text
            .lines()
            .nth(1)
            .is_some_and(|line| !line.trim().is_empty());
    let mut ends = lines.filter(|(_, line)| matches!(line.trim_end(), "---" | "..."));
    ends.next().map_or(0, |(at, _)| if opens { at } else { 0 })
}

fn is_delimiter_row(line: &str) -> bool {
    let line = line.trim_start_matches(['>', ' ']).trim_end();
    let inside = line.strip_prefix('|').unwrap_or(line);
    let inside = inside.strip_suffix('|').unwrap_or(inside);
    line.contains(['|', ':'])
        && !line.starts_with("- ")
        && inside.split('|').all(|cell| {
            let cell = cell.trim_matches([' ', '\t']);
            let cell = cell.strip_prefix(':').unwrap_or(cell);
            let cell = cell.strip_suffix(':').unwrap_or(cell);
            !cell.is_empty() && cell.bytes().all(|byte| byte == b'-')
        })
}

fn rendered(text: &str) -> Vec<String> {
    use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
    let mut options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS;
    options.set(
        Options::ENABLE_YAML_STYLE_METADATA_BLOCKS,
        text.lines()
            .next()
            .is_some_and(|line| line.trim_end() == "---")
            && !text.starts_with("---\n---"),
    );
    let mut units = Vec::new();
    let mut run = String::new();
    let mut code = false;
    let mut embedded = false;
    let mut is_page = false;
    let mut is_style = false;
    for event in Parser::new_ext(text, options) {
        match event {
            Event::Text(text) if code => run.push_str(&text),
            Event::Text(text) => run.push_str(&text),
            Event::SoftBreak => run.push(' '),
            Event::Code(text) => {
                units.extend(flushed(&mut run));
                units.push(format!("Code {}", squeezed(&text)));
            }
            Event::Start(tag) => {
                units.extend(flushed(&mut run));
                if let Tag::CodeBlock(kind) = &tag {
                    code = true;
                    embedded = matches!(kind, CodeBlockKind::Fenced(info) if !info.is_empty());
                    is_style = matches!(kind, CodeBlockKind::Fenced(info) if matches!(info.trim(), "css" | "scss" | "less"));
                    is_page = matches!(kind, CodeBlockKind::Fenced(info) if matches!(info.trim(), "md" | "markdown"));
                }
                if matches!(tag, Tag::MetadataBlock(_)) {
                    code = true;
                    embedded = true;
                }
                units.push(match tag {
                    Tag::Link {
                        dest_url, title, ..
                    } => format!("Link {dest_url} {title}"),
                    Tag::Image {
                        dest_url, title, ..
                    } => format!("Image {dest_url} {title}"),
                    Tag::CodeBlock(CodeBlockKind::Indented) => "CodeBlock".to_owned(),
                    Tag::CodeBlock(CodeBlockKind::Fenced(info)) if info.is_empty() => {
                        "CodeBlock".to_owned()
                    }
                    Tag::FootnoteDefinition(label) => format!("Footnote {label}"),
                    Tag::CodeBlock(CodeBlockKind::Fenced(info)) => {
                        format!("CodeBlock {}", squeezed(&info))
                    }
                    other => squeezed(&format!("{other:?}")),
                });
            }
            Event::End(end) => {
                if matches!(end, TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) {
                    if std::mem::take(&mut is_page) {
                        units.extend(rendered(&page(&run)));
                    } else if embedded {
                        if is_style {
                            run = run.replace("<!--", " ").replace("-->", " ");
                        }
                        let mut words = code_words_of(&run);
                        if run.contains("<!--") {
                            words.sort_unstable();
                        }
                        units.extend(words);
                    } else {
                        units.extend(
                            run.trim_end()
                                .lines()
                                .map(|line| line.trim_end().to_owned()),
                        );
                    }
                    run.clear();
                    code = false;
                }
                units.extend(flushed(&mut run));
                units.push(format!("/{end:?}"));
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                units.extend(flushed(&mut run));
                let html = html.split_whitespace().collect::<String>().replace('>', "");
                units.extend((!html.is_empty()).then_some(html));
            }
            Event::FootnoteReference(label) => {
                units.extend(flushed(&mut run));
                units.push(format!("FootnoteReference {label}"));
            }
            other => {
                units.extend(flushed(&mut run));
                units.push(squeezed(&format!("{other:?}")));
            }
        }
    }
    units.extend(flushed(&mut run));
    while let Some(at) = units
        .windows(2)
        .position(|pair| pair[0] == "Paragraph" && pair[1] == "/Paragraph")
    {
        drop(units.drain(at..at + 2));
    }
    units
}

fn flushed(run: &mut String) -> Option<String> {
    let text = squeezed(&std::mem::take(run)).replace("]: ", "]:");
    (!text.is_empty()).then_some(text)
}

#[cfg(feature = "python")]
struct Docstrings;

#[cfg(feature = "python")]
impl ruff_python_ast::visitor::transformer::Transformer for Docstrings {
    fn visit_body(&self, body: &mut [ruff_python_ast::Stmt]) {
        use ruff_python_ast::{Expr, Stmt};
        if let Some(Stmt::Expr(statement)) = body.first_mut()
            && let Expr::StringLiteral(text) = statement.value.as_mut()
        {
            for part in &mut text.value {
                part.value = part
                    .value
                    .split_whitespace()
                    .collect::<String>()
                    .replace('\\', "")
                    .into();
            }
        }
        for statement in body.iter_mut() {
            if let Stmt::Delete(delete) = statement
                && let [Expr::Tuple(tuple)] = delete.targets.as_mut_slice()
            {
                delete.targets = std::mem::take(&mut tuple.elts);
            }
        }
        ruff_python_ast::visitor::transformer::walk_body(self, body);
    }

    fn visit_expr(&self, expr: &mut ruff_python_ast::Expr) {
        use ruff_python_ast::{Expr, FStringPart, FStringPartRef, FStringValue};
        ruff_python_ast::visitor::transformer::walk_expr(self, expr);
        if let Expr::FString(text) = expr
            && text.value.is_implicit_concatenated()
        {
            let mut parts: Vec<FStringPart> = text
                .value
                .iter()
                .map(|part| match part {
                    FStringPartRef::Literal(part) => FStringPart::Literal(part.clone()),
                    FStringPartRef::FString(part) => FStringPart::FString(part.clone()),
                })
                .filter(|part| !matches!(part, FStringPart::Literal(part) if part.is_empty()))
                .collect();
            text.value = match (parts.len(), parts.pop()) {
                (1, Some(FStringPart::FString(only))) => FStringValue::single(only),
                (0 | 1, last) => match last {
                    Some(last) => FStringValue::concatenated(vec![last.clone(), last]),
                    None => return,
                },
                (_, last) => {
                    parts.extend(last);
                    FStringValue::concatenated(parts)
                }
            };
        }
    }
}

#[cfg(feature = "python")]
struct Contexts;

#[cfg(feature = "python")]
impl ruff_python_ast::visitor::transformer::Transformer for Contexts {
    fn visit_stmt(&self, statement: &mut ruff_python_ast::Stmt) {
        use ruff_python_ast::{Expr, Stmt, WithItem};
        if let Stmt::With(with) = statement
            && let [item] = with.items.as_mut_slice()
            && item.optional_vars.is_none()
            && let Expr::Tuple(tuple) = &mut item.context_expr
            && !tuple.elts.is_empty()
        {
            let manager = |value: Expr| WithItem {
                range: item.range,
                node_index: ruff_python_ast::AtomicNodeIndex::default(),
                context_expr: value,
                optional_vars: None,
            };
            with.items = std::mem::take(&mut tuple.elts)
                .into_iter()
                .map(manager)
                .collect();
        }
        ruff_python_ast::visitor::transformer::walk_stmt(self, statement);
    }
}

#[cfg(feature = "python")]
pub(super) fn python(before: &str, after: &str) -> Result<bool, String> {
    use ruff_python_ast::comparable::ComparableStmt;
    use ruff_python_ast::visitor::transformer::Transformer as _;
    use ruff_text_size::Ranged;
    let read = |text: &str| {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut module = ruff_python_parser::parse_module(&text).ok()?.into_syntax();
        Docstrings.visit_body(&mut module.body);
        Some(module)
    };
    let Some(expected) = read(before) else {
        return Ok(false);
    };
    let Some(found) = read(after) else {
        return Err("the output does not parse any more".to_owned());
    };
    if expected.body.len() != found.body.len() {
        return Err("the number of statements changed".to_owned());
    }
    let without_tuple = |module: &ruff_python_ast::ModModule| {
        let mut module = module.clone();
        Contexts.visit_body(&mut module.body);
        Some(module)
    };
    let readings: Vec<_> = std::iter::successors(Some(expected), without_tuple)
        .take(4)
        .collect();
    for (at, other) in found.body.iter().enumerate() {
        let other = ComparableStmt::from(other);
        let mut same = readings.iter().filter_map(|module| module.body.get(at));
        if !same.any(|one| ComparableStmt::from(one) == other) {
            let place = readings.first().and_then(|module| module.body.get(at));
            return Err(format!(
                "the statement at {:?} changed",
                place.map(Ranged::range)
            ));
        }
    }
    let comments = |text: &str| {
        let module = ruff_python_parser::parse_module(text).ok()?;
        let mut found: Vec<String> = module
            .tokens()
            .iter()
            .filter(|token| token.kind().is_comment())
            .flat_map(|token| wordy(&text[token.range()]))
            .collect();
        found.sort_unstable();
        Some(found)
    };
    compare(before, after, comments)
}

#[cfg(feature = "python")]
#[test]
fn the_python_check_finds_what_turns_a_context_manager_into_a_tuple() {
    for (before, after) in [
        ("with ((a, b)): pass\n", "with a, b:\n    pass\n"),
        ("with ((((a,),))): pass\n", "with (\n    a,\n):\n    pass\n"),
        ("with (((),)): pass\n", "with (\n    (),\n):\n    pass\n"),
    ] {
        assert_eq!(python(before, after), Ok(true), "{before:?}");
    }
    for (before, after) in [
        ("with ((a := b),): pass\n", "with (a := b,):\n    pass\n"),
        ("with a, b: pass\n", "with ((a, b)):\n    pass\n"),
        ("with ((a, b)) as c: pass\n", "with a, b as c:\n    pass\n"),
        ("with ((a, b)): pass\n", "with a:\n    pass\n"),
        ("with ((a, b)): pass\n", "with b, a:\n    pass\n"),
    ] {
        assert!(python(before, after).is_err(), "{before:?}");
    }
}

#[test]
fn the_shell_check_finds_what_changes_a_command() {
    for (before, after) in [
        ("<<d-", "<<d-\nd-\n"),
        ("<<--", "<<--\n-\n"),
        (
            "if a ->\"l\" 1;then b\nfi",
            "if a - 1 >\"l\"; then\n\tb\nfi\n",
        ),
        ("t&#k\ne", "t & #k\ne\n"),
        ("-|#k\nA", "- | #k\n\tA\n"),
        ("z\\\no", "zo\n"),
        ("a \\\n b", "a \\\n\tb\n"),
        ("<<='s'", "<<='s'\n=s\n"),
        ("<<\\|", "<<\\|\n|\n"),
        ("<<\0~", "<<~\n~\n"),
    ] {
        assert_eq!(shell(before, after), Ok(true), "{before:?}");
    }
    for (before, after) in [
        ("cat << -E\nfoo\n-E\n", "cat <<-E\n\tfoo\n\t-E\nE\n"),
        ("a b c\n", "a c b\n"),
        ("a b >c; d\n", "a >c; d b\n"),
        ("a >b\n", "a <b\n"),
        ("a b >c\n", "a >c\n"),
        ("a <<b\nc\nb\n", "a <<b\nb\n"),
    ] {
        assert!(shell(before, after).is_err(), "{before:?}");
    }
}

#[test]
fn the_php_check_finds_what_changes_the_code() {
    for (before, after) in [
        ("<??>", "<?\n"),
        (
            "<?function _(public//\npublic$s){}",
            "<?\nfunction _(public $s //\n) {}\n",
        ),
    ] {
        assert_eq!(php(before, after), Ok(true), "{before:?}");
    }
    for (before, after) in [
        ("<?php a();?>b", "<?php a();\nb"),
        ("<?php a(public $a);", "<?php a($a);"),
        ("<?php a() ?><?php b();", "<?php a()\nb();"),
    ] {
        assert!(php(before, after).is_err(), "{before:?}");
    }
}

const SAME_CODE: &[(Check, &str, &str)] = &[
    (kotlin, "import a.b  .c\nimport a.b.c\n", "import a.b.c\n"),
    (
        kotlin,
        "import a.b as c  class D ",
        "import a.b as c\n\nclass D\n",
    ),
    (kotlin, "import a.c\timport a.b", "import a.b\nimport a.c\n"),
    (
        kotlin,
        "package a\timport c\nimport b",
        "package a\timport b\nimport c\n",
    ),
    (
        kotlin,
        "import a \n.c\nimport a/* b */.b import a.a",
        "import a.a\nimport a/* b */.b\nimport a\n    .c\n",
    ),
    (
        kotlin,
        "a = \"\"\"\r\nb{}\"\"\".trimIndent()",
        "a =\n    \"\"\"\n    b{}\n    \"\"\".trimIndent()\n",
    ),
    (
        kotlin,
        "import a// b\n.c\nimport a.b",
        "import a.b\nimport a // b\n    .c\n",
    ),
    (ruby, "unless# a\nb(c\n)\nend", "unless b(c) # a\nend\n"),
    (
        rust,
        "fn f(){match[.. 4]{}}",
        "fn f() {\n    match [..4] {}\n}\n",
    ),
    (rust, "use s::{};use b;", "use b;\n"),
    (
        rust,
        "use{m/*C*/,//m\ne};",
        "use {\n    //m\n    e,\n    m, /*C*/\n};\n",
    ),
    (
        rust,
        "impl r{type I=r<>+;}",
        "impl r {\n    type I = r;\n}\n",
    ),
    (
        terraform,
        "a{\ne=\"${n((e))}\"\n}",
        "a {\n  e = (n((e)))\n}",
    ),
    (
        terraform,
        "a\"\t\"{\ntype=\"list\"\n}",
        "a \"\\t\" {\n  type = list(string)\n}",
    ),
    (java, "import\tn.e;class e/**/{}", "class e /**/ {}\n"),
    (swift, "import A\nimport A", "import A\n"),
    (swift, "//y\rt", "//y\nt\n"),
    (swift, "import struct\nL", "import struct L\n"),
    (rust, "a. 0 .1 .b..4", "a.0.1.b..4"),
    (
        php,
        "<?php function a((?b)$c){}",
        "<?php\nfunction a((b|null) $c) {}\n",
    ),
    (php, "<?php a(); # b", "<?php\na(); // b\n"),
    (
        go,
        "package p\nconst(_=0X1.P3)",
        "package p\n\nconst (\n\t_ = 0x1.p3\n)\n",
    ),
    (
        go,
        "package p\nimport\"\\x61\"",
        "package p\n\nimport \"a\"\n",
    ),
    (rust, "m{1. ... 5=>()}", "m{\n    1. ...5 => (),\n}"),
    (rust, "{||.. .d}", "{ (|| ..).d }"),
    (rust, "(p//\n.h).a", "(\n    p //\n        .h,\n)\n.a"),
    (rust, "{0. .g()}", "{ (0.).g() }"),
    (rust, "a[1 .. 2]", "a[1..2]"),
    (rust, "struct Bwhere{}", "struct Bwhere {}\n"),
    (rust, "fn i()//\nwhere {}", "fn i() //\nwhere\n{\n}\n"),
    (rust, "fn i() where {}", "fn i() {}\n"),
    (rust, "pub(in self)struct F{}", "pub(self) struct F {}\n"),
    (rust, "trait S:\n{\n}", "trait S {}\n"),
    (
        rust,
        "trait r<>where J:{}",
        "trait r where\n    J:,\n{\n}\n",
    ),
    (rust, "struct S<T: /* */> {\n}", "struct S<T /* */> {}\n"),
    (rust, "fn n(){//4\n;/*k*/}", "fn n() { //4 /*k*/\n}\n"),
    (
        rust,
        "#[e()\t]#[derive (g)]mod o{}",
        "#[e()]\n#[derive(g)]\nmod o {}\n",
    ),
    (
        rust,
        "#[e()]# [derive()]enum o{}",
        "#[e()]\n#[derive()]\nenum o {}\n",
    ),
    (ruby, "5#0", "5 # 0\n"),
    (ruby, "a = \"b\n\"#{c} d\n", "a = \"b\n\" # {c} d\n"),
    (ruby, "a(\"b#{c(d # e\n)}\")\nf", "a(\"b#{c(d)}\") # e\nf\n"),
    (ruby, "a = %i[b # c\n].d\ne", "a = %i[b # c].d\ne\n"),
    (terraform, "e {\n a=\"${0. o}\"\n}", "e {\n  a = 0.o\n}"),
    (
        terraform,
        "e {\n a=\" ${v/**/}!\"\n}",
        "e {\n  a = \" ${v /**/}!\"\n}",
    ),
    (
        php,
        "<?php class a{function _(readonly public readonly$e){}}",
        "<?php class a{function _(public readonly $e){}}",
    ),
    (
        php,
        "<?php function t(public#n\npublic$n){}",
        "<?php function t(public $n // n\n){}",
    ),
    (
        go,
        "package p\nvar a = 3.E-1",
        "package p\n\nvar a = 3.e-1\n",
    ),
    (java, "/** <p >a</P\t> */", "/** a */"),
    (java, "/**<p/>*/", "/** */"),
    (java, "/**<p\ne>*/", "/** */"),
    (java, "/**{@<p\n>*/", "/**{@<p\n * >*/"),
    (java, "package t;import/**/a.b//;5\n;", "package t;\n"),
    (swift, "fileprivate let e", "private let e"),
    (swift, "import\tstruct i\n{}", "import struct i\n\n{}\n"),
    (swift, "//import\r\nA", "//import\nA\n"),
    (swift, "l..0", "l .. 0\n"),
    (swift, "l...0", "l... 0\n"),
    (
        swift,
        "@()var t:[T] = [],t",
        "@() var t: [T] = []\n@() var t\n",
    ),
    (swift, "1/*/*/ */ *//\nt", "1 /*/*/ */ */ / t"),
    (
        rust,
        "#[derive(d)]#[derive(e)]struct e{}",
        "#[derive(d, e)]\nstruct e {}\n",
    ),
    (
        swift,
        "private var e = [],()",
        "private var e = []\nprivate var ()\n",
    ),
];

#[test]
fn the_other_tool_checks_find_what_changes_the_code() {
    for &(check, before, after) in SAME_CODE {
        assert_eq!(check(before, after), Ok(true), "{before:?}");
    }
    let changed: &[(Check, &str, &str)] = &[
        (kotlin, "import a.b\nimport a.c", "import a.b\n"),
        (
            kotlin,
            "a = \"\"\"\nb\n\n\"\"\".trimIndent()",
            "a = \"\"\"\nb\n\"\"\".trimIndent()\n",
        ),
        (
            kotlin,
            "fun a(): B // c\n= d(e)",
            "fun a(): B // c = d(e)\n",
        ),
        (ruby, "a { | # b\nc| d }", "a { |c| d }"),
        (ruby, "a - b # c", "a + b # c"),
        (rust, "fn f(){ a..4 }", "fn f() { a.4 }"),
        (rust, "use a::{b, c};", "use a::{b};"),
        (rust, "fn f() { a + b }", "fn f() { a b }"),
        (rust, "use a; // b\n", "use a;\n"),
        (
            terraform,
            "a {\n b = (c + d) * e\n}",
            "a {\n b = c + d * e\n}",
        ),
        (terraform, "a \"b\" {}", "a \"c\" {}"),
        (terraform, "a = \"b ${c} d\"", "a = \"b ${c}  d\""),
        (java, "class a { b c; }", "class a { c; }"),
        (swift, "import A\nimport B", "import A\n"),
        (swift, "e /*k\n*/ ()", "e /*k\n*/\n() /*k\n*/"),
        (
            swift,
            "private var a\nprivate var b",
            "private var a\nvar b",
        ),
        (rust, "use s::{};use b;", ""),
        (rust, "use s::{a::{}, c};", "use s::{};"),
        (
            kotlin,
            "import a // b\nval c = 1\nval d = c",
            "import a // b\nval d = c\nval c = 1",
        ),
        (php, "<?php a(); # b", "<?php\na();\n"),
        (php, "<?php a(b|null $c)", "<?php a(b $c)"),
        (go, "var a = 0x1.P3", "var a = 0x1.p4"),
        (go, "package p\n\n// +build a\n", "package p\n"),
        (go, "package p\nimport\"\\x61\"", "package p\nimport \"b\""),
    ];
    for &(check, before, after) in changed {
        assert!(check(before, after).is_err(), "{before:?}");
    }
}

#[test]
fn the_markdown_check_finds_what_changes_a_page() {
    for (before, after) in [
        (
            "<404>\n| a | b |\n| - | - |\n| 1 | 2 |\n",
            "<404>\n| a | b |\n\n| - | - |\n| 1 | 2 |\n",
        ),
        ("- Step\n<1>\n===\n", "- Step\n<1>\n    ===\n"),
        ("<1>\n*\n", "<1>\n\n-\n"),
        ("<1>\n2. x\n", "<1>\n\n2. x\n"),
        ("g|h\n-|-\n1|2\n", "g|h\n\n-|-\n1|2\n"),
        ("g|h\n-|-\n1|2\n", "| g | h |\n| - | - |\n\n1|2\n"),
        ("g|h\n-|-\n<b\n", "| g | h |\n| - | - |\n\n<b\n"),
        ("g|h\n-|-|-\n", "| g | h |\n| - | - |\n"),
        ("e\\|f|g\n-|-\n", "| e | f |\n| - | - |\n"),
        ("1. a\n{% x %}\nb\n2. c\n", "1. a\n   {% x %}\n   b 2. c\n"),
        ("- a\n- b\n", "- a\n  - b\n"),
        ("-     1\n-\n\n      a\n", "-     1\n  -\n\n      a\n"),
        ("- > t\n  >\n  u\n", "- > t\n  > u\n"),
        ("> a\n\nb\n", "> a\n> b\n"),
        ("**t*>*>\n", "**t\\*>_>\n"),
        ("*a* b\n", "a b\n"),
        ("*a* b\n", "**a** b\n"),
        ("a [^1]\n\n[^1]: b\n", "a [^1]\n\n[^1]: c\n"),
        ("a [^1]\n\n[^1]: b\n", "a \\[^1]\n\n[^1]: b\n"),
        ("[a](b)\n", "[a](c)\n"),
        ("[a]\n\n[a]: b\n", "[a]\n\n[a]: c\n"),
        ("```\n```\n    [^1]:\n", "```\n```\n\n[^1]:\n"),
        ("```md\n*a*\n```\n", "```md\n**a**\n```\n"),
        ("```md\n- a\n- b\n```\n", "```md\n- a b\n```\n"),
        ("```\na\n```\nb\n", "```\na\nb\n```\n"),
        ("- a\n  ```\n  b\n  ```\n", "- a\n\n```\nb\n```\n"),
        ("a\n    ??? b\n", "a b\n"),
        ("text\n***\n", "text\n---\n"),
        ("{% x %}\n***\n", "{% x %}\n"),
        ("+++\na = 1\n+++\nb\n", "+++\na = 2\n+++\nb\n"),
        ("- [x] a\n", "- [ ] a\n"),
        ("a  \nb\n", "a\nb\n"),
        ("# a\n", "## a\n"),
        ("```\n\ta\n```\n", "```\na\n```\n"),
        ("-\n\t\t\tf\n", "-       f\n"),
        ("```\na\tb\n```\n", "```\na   b\n```\n"),
        ("[r]: x\n    [^1]: y\n-\n", "[r]: x\n    [^1]: y\n\n---\n"),
        ("---\n\n}\n\n---\n.\n---\n", "---\n\n}\n\n---\n\n.\n"),
        (
            "```json\n{\u{b}\"a\": 1}\n```\n",
            "```json\n{ \"b\": 1 }\n```\n",
        ),
        (
            "- | g | h |\n  |-|-|\n|\nx\n",
            "- | g | h |\n  |-|-|\n  |\n  x\n",
        ),
        ("a\n\n\u{c}b\n", "a\n"),
        ("- [ ]\n  a\n", "- [ ] a\n"),
        ("a\\\nb\n", "a\\ b\n"),
        ("# a\n|-\n", "| # a |\n| --- |\n"),
        ("><0>\n<0>\n", "> <0>\n\n<0>\n"),
        ("-\n  [x] a\n", "- [x] a\n"),
    ] {
        assert!(markdown(before, after).is_err(), "{before:?} -> {after:?}");
    }
    for (before, after) in [
        ("g|h\n-|-\n1|2\n", "| g | h |\n| - | - |\n| 1 | 2 |\n"),
        ("- > t\n  >\n  u\n", "- > t\n  >\n  u\n"),
        ("*a* b\n", "_a_ b\n"),
        ("* a\n* b\n", "- a\n- b\n"),
        ("```md\n*a*\n```\n", "```md\n_a_\n```\n"),
        ("{% x %}\n***\n", "{% x %}\n***\n"),
        ("-\n\t\t\tf\n", "-       \tf\n"),
        ("[r]:x\n    [^1]:y\n-\n", "[r]: x\n    [^1]: y\n\n\\-\n"),
        ("[r]:x\n    [^][r]:\n", "[r]: x\n\n[^][r]:\n"),
        ("---\n\n}\n\n---\n.\n---\n", "---\n\n}\n\n---\n\n.\n---\n"),
        (
            "```json\n{\u{b}\"a\": 1}\n```\n",
            "```json\n{ \"a\": 1 }\n```\n",
        ),
        ("---\n    |-\n", "***\n\n    |-\n"),
        (" \u{c}\n>\n", ">\n"),
    ] {
        assert_eq!(markdown(before, after), Ok(true), "{before:?} -> {after:?}");
    }
}
