use super::lexer::{Quote, Syntax, Token, canonical, lex, numeric};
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
const URL: Quote = Quote {
    open: "url(",
    close: ")",
    escapes: true,
    lines: true,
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
const CSS: Syntax = Syntax {
    line_comments: &[],
    quotes: &[URL, LINES, SINGLE_LINES],
    ..C_LIKE
};
const SCSS: Syntax = Syntax {
    returns_end_lines: true,
    line_comments: &["//"],
    ..CSS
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

pub(super) fn words(before: &str, after: &str) -> Result<bool, String> {
    first_difference(&wordy(before), &wordy(after))
}

pub(super) fn code_words(before: &str, after: &str) -> Result<bool, String> {
    first_difference(&code_words_of(before), &code_words_of(after))
}

pub(super) fn markup_words(text: &str) -> Vec<String> {
    let mut text = text
        .replace("&quot;", " ")
        .replace("&apos;", " ")
        .replace("&#39;", " ")
        .replace('_', " ");
    if let Some(kind) = text.to_ascii_lowercase().find("<!doctype") {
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
        text.replace_range(start..start + 2 + end, " ");
        at = start + 1;
    }
    code_words_of(&text)
}

pub(super) fn sorted_markup(before: &str, after: &str) -> Result<bool, String> {
    let read = |text: &str| {
        let mut words = markup_words(text);
        words.sort_unstable();
        words
    };
    first_difference(&read(before), &read(after))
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
    use serde::Deserialize as _;
    _ = sorted_words(before, after)?;
    let empty_key = |text: &str| {
        ["{ :", "- :", "? \n", "\n:", "[:", "[ :", ", : "]
            .iter()
            .any(|key| text.contains(key))
    };
    let empty_pair = |line: &str| {
        let line = line.trim_start();
        line.starts_with(": ,") || line.starts_with(':') && !line.starts_with(": ")
    };
    if empty_key(after) || after.starts_with(':') || after.lines().any(empty_pair) {
        return Ok(false);
    }
    if opens_with_a_hash(before) {
        return Ok(false);
    }
    compare(before, after, |text| {
        let text = text.replace(['\u{85}', '\u{2028}', '\u{2029}'], "x");
        let text = &text
            .split_inclusive('\n')
            .map(|line| line.trim_start_matches([' ', '\u{feff}']).len())
            .zip(text.split_inclusive('\n'))
            .map(|(kept, line)| {
                line[..line.len() - kept].replace('\u{feff}', "") + &line[line.len() - kept..]
            })
            .collect::<String>();
        serde_yaml_ng::Deserializer::from_str(text)
            .map(|document| {
                serde_yaml_ng::Value::deserialize(document)
                    .ok()
                    .map(|value| format!("{value:?}"))
            })
            .collect()
    })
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
        text.replace('\u{2028}', "\n\u{2028}")
            .replace('\u{2029}', "\n\u{2029}")
    };
    lexed(&split(before), &split(after), &JSON, |token| match token {
        Token::Text(text) => Some(json_text(unquoted(text))),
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
    lexed(before, after, &GRAPHQL, |token| match token {
        Token::Text(text) if text.starts_with("\"\"\"") => {
            Some(text.split_whitespace().collect::<String>())
        }
        Token::Text(text) => Some(cooked(text)),
        Token::Code(_) | Token::Number(_) | Token::Comment(_) => {
            without(&[",", "|", "&", "(", ")"], token)
        }
    })
}

fn styles(before: &str, after: &str, syntax: &Syntax) -> Result<bool, String> {
    compare(before, after, |text| {
        let text = without_bare_dots(&without_escaped_openers(text));
        let text = with_quoted_urls_apart(&text);
        let tokens = lex(&text, syntax)?;
        let joined = code(&tokens, verbatim).concat().to_lowercase();
        let dropped =
            |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '\\' | ';' | ',' | '.');
        let mut units: Vec<String> = joined
            .chars()
            .filter(|c| !dropped(*c))
            .map(String::from)
            .collect();
        units.push("and the comments".to_owned());
        units.extend(comment_words(&tokens));
        Some(units)
    })
}

fn without_escaped_openers(text: &str) -> String {
    let mut found = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c == '\\').then(|| chars.next()).flatten() {
            Some('/') => found.push('\u{2215}'),
            Some('"' | '\'') => {}
            Some(escaped) => found.extend([c, escaped]),
            None => found.push(c),
        }
    }
    found
}

fn with_quoted_urls_apart(text: &str) -> String {
    let mut found = String::with_capacity(text.len());
    let mut parts = text.split("url(").peekable();
    while let Some(part) = parts.next() {
        found.push_str(part);
        if let Some(after) = parts.peek() {
            let address = after.split(')').next().unwrap_or_default();
            found.push_str(if address.contains(['"', '\'']) {
                "url ("
            } else {
                "url("
            });
        }
    }
    found
}

fn with_custom_slashes_apart(text: &str) -> String {
    let mut found = String::with_capacity(text.len());
    let mut depth = None;
    let mut starts = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if starts && depth.is_none() && c == '-' && chars.peek() == Some(&'-') {
            depth = Some(0_usize);
        }
        depth = match c {
            ';' if depth == Some(0) => None,
            '{' => depth.map(|depth| depth + 1),
            '}' => depth.and_then(|depth| depth.checked_sub(1)),
            _ => depth,
        };
        starts = matches!(c, '\n' | ';' | '{') || (starts && c.is_whitespace());
        found.push(c);
        if c == '/' && depth.is_some() && chars.peek() == Some(&'/') {
            found.push(' ');
        }
    }
    found
}

fn without_bare_dots(text: &str) -> String {
    let is_bare = |at: usize| {
        let power = text[at + 1..]
            .strip_prefix(['e', 'E'])
            .map(|power| power.strip_prefix(['+', '-']).unwrap_or(power));
        text[..at].ends_with(|c: char| c.is_ascii_digit())
            && power.is_some_and(|power| power.starts_with(|c: char| c.is_ascii_digit()))
    };
    text.char_indices()
        .filter(|&(at, c)| c != '.' || !is_bare(at))
        .map(|(_, c)| c)
        .collect()
}

pub(super) fn css(before: &str, after: &str) -> Result<bool, String> {
    styles(before, after, &CSS)
}

pub(super) fn scss(before: &str, after: &str) -> Result<bool, String> {
    let [before, after] = [before, after].map(with_custom_slashes_apart);
    styles(&before, &after, &SCSS)
}

pub(super) fn less(before: &str, after: &str) -> Result<bool, String> {
    styles(before, after, &SCSS)
}

pub(super) fn go(before: &str, after: &str) -> Result<bool, String> {
    compare(before, after, |text| {
        let tokens = lex(text, &GO)?;
        let mut units = code(&tokens, |token| match token {
            Token::Text(text) => Some(text.replace('\r', "")),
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
            units[first..end].sort_unstable();
            units.dedup();
        }
        let mut comments: Vec<String> = tokens
            .iter()
            .filter_map(|token| match token {
                Token::Comment(text) => Some(wordy(text)),
                Token::Code(_) | Token::Number(_) | Token::Text(_) => None,
            })
            .flatten()
            .collect();
        comments.sort_unstable();
        units.append(&mut comments);
        Some(units)
    })
}

pub(super) fn rust(before: &str, after: &str) -> Result<bool, String> {
    compare(before, after, |text| {
        let text = text
            .replace("\r\n", "\n")
            .replace("::", " ")
            .replace("<>", " ");
        let tokens = lex(&text, &RUST)?;
        let mut units = code(&tokens, |token| {
            without(&[",", "{", "}", ";", "|", "(", ")"], token)
        });
        units.sort_unstable();
        units.retain(|unit| unit != "\"C\"" && unit != "use");
        units.extend(comment_words(&tokens));
        Some(units)
    })
}

pub(super) fn swift(before: &str, after: &str) -> Result<bool, String> {
    compare(before, after, |text| {
        let tokens = lex(text, &SWIFT)?;
        let mut units = code(&tokens, |token| {
            without(
                &[";", ",", "(", ")", "-", ">", "Void", "let", "var", "case"],
                token,
            )
            .map(|text| text.split_whitespace().collect())
        });
        units.extend(comment_words(&tokens));
        units.sort_unstable();
        Some(units)
    })
}

pub(super) fn dart(before: &str, after: &str) -> Result<bool, String> {
    lexed(before, after, &DART, |token| without(&[","], token))
}

pub(super) fn kotlin(before: &str, after: &str) -> Result<bool, String> {
    lexed(before, after, &KOTLIN, |token| {
        without(&[",", ";", "{", "}"], token)
    })
}

pub(super) fn terraform(before: &str, after: &str) -> Result<bool, String> {
    let plain = |text: &str| text.replace("\"${", "{").replace("}\"", "}");
    lexed(&plain(before), &plain(after), &TERRAFORM, |token| {
        without(&[",", "$", "{", "}"], token).map(|text| text.trim_matches('"').to_owned())
    })
}

pub(super) fn shell(before: &str, after: &str) -> Result<bool, String> {
    let mut found = wordy(after);
    let mut expected = wordy(before);
    if before.contains("<<") {
        found.sort_unstable();
        expected.sort_unstable();
        found.retain(|word| expected.binary_search(word).is_ok());
        found.dedup();
        expected.dedup();
    }
    first_difference(&expected, &found)
}

pub(super) fn java(before: &str, after: &str) -> Result<bool, String> {
    let read = |text: &str| {
        let mut text = text.to_owned();
        for tag in ["<p>", "</p>", "<P>", "</P>"] {
            text = text.replace(tag, " ");
        }
        while let Some(start) = text.find("import ") {
            let end = text[start..]
                .find(';')
                .map_or(text.len(), |end| start + end);
            text.replace_range(start..end, " ");
        }
        let mut words = wordy(&text);
        words.sort_unstable();
        words
    };
    first_difference(&read(before), &read(after))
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

pub(super) fn php(before: &str, after: &str) -> Result<bool, String> {
    let read = |text: &str| {
        let text = php_uses_apart(text);
        let mut words: Vec<String> = code_words_of(&text)
            .into_iter()
            .filter(|word| word != "use")
            .collect();
        words.sort_unstable();
        words
    };
    first_difference(&read(before), &read(after))
}

pub(super) fn proto(before: &str, after: &str) -> Result<bool, String> {
    sorted_words(before, after)
}

fn squeezed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn markdown(before: &str, after: &str) -> Result<bool, String> {
    compare(before, after, |text| {
        (!text.contains("$$") && !is_read_in_two_ways(text)).then(|| rendered(&page(text)))
    })
}

fn is_read_in_two_ways(text: &str) -> bool {
    let follows =
        |line: &str| line.contains('|') || line.trim_start_matches(['>', ' ']).starts_with("{%");
    let indented = |line: &str| line.starts_with("    ") || line.starts_with('\t');
    let one_column = |line: &str| line.split('|').filter(|cell| cell.contains('-')).count() < 2;
    text.lines()
        .zip(text.lines().skip(1))
        .any(|(above, below)| {
            follows(above) && indented(below) || is_delimiter_row(below) && one_column(below)
        })
}

fn page(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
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
    let text = match rest {
        Some(rest)
            if rest.starts_with(char::is_alphanumeric)
                && rest.lines().next().is_some_and(|line| line.contains(':')) =>
        {
            format!("---\n{rest}")
        }
        _ => text,
    };
    let mut page: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\u{c}');
        let line = match line.as_bytes() {
            [.., b'\t', b' '] | [.., b'\t'] => line.trim_end(),
            _ => line,
        };
        let content = line.trim_start_matches([' ', '\t']);
        let indent = line[..line.len() - content.len()]
            .chars()
            .fold(0, |column, c| {
                if c == '\t' {
                    (column + 4) & !3
                } else {
                    column + 1
                }
            });
        let mut line = " ".repeat(indent) + content;
        let label = content
            .trim_start_matches(['>', ' '])
            .strip_prefix("[^")
            .and_then(|rest| rest.split_once("]:"));
        if label.is_some_and(|(label, _)| label.contains(char::is_whitespace)) {
            line = line.replacen("[^", "[", 1);
        }
        let quotes = |line: &str| line.len() - line.trim_start_matches(['>', ' ']).len();
        if (content.starts_with("!!!") || content.starts_with("???"))
            && page.last().is_some_and(|last| last.len() > quotes(last))
        {
            page.push(line[..quotes(&line)].to_owned());
        }
        if is_delimiter_row(&line) {
            line = line.replace('\t', " ");
        }
        if is_delimiter_row(&line)
            && let [.., above, header] = page.as_slice()
            && header.contains('|')
            && above.len() > quotes(above)
        {
            page.insert(page.len() - 1, header[..quotes(header)].to_owned());
        }
        match page.last_mut().filter(|last| {
            last.ends_with("- [x]") || last.ends_with("- [X]") || last.ends_with("- [ ]")
        }) {
            Some(last) if content.starts_with(char::is_alphanumeric) => {
                last.push(' ');
                last.push_str(content);
            }
            _ => page.push(line),
        }
    }
    page.join("\n") + "\n"
}

fn is_delimiter_row(line: &str) -> bool {
    line.contains('|')
        && !line.trim_start_matches(['>', ' ']).starts_with("- ")
        && line.contains('-')
        && line
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t' | '>'))
}

fn rendered(text: &str) -> Vec<String> {
    use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
    let mut options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS;
    options.set(
        Options::ENABLE_YAML_STYLE_METADATA_BLOCKS,
        text.starts_with("---") && !text.starts_with("---\n---"),
    );
    let mut units = Vec::new();
    let mut run = String::new();
    let mut code = false;
    let mut embedded = false;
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
                    if embedded {
                        units.extend(code_words_of(&run));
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
            other => {
                units.extend(flushed(&mut run));
                units.push(squeezed(&format!("{other:?}")));
            }
        }
    }
    units.extend(flushed(&mut run));
    units
}

fn flushed(run: &mut String) -> Option<String> {
    let text = squeezed(&std::mem::take(run));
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
}

#[cfg(feature = "python")]
pub(super) fn python(before: &str, after: &str) -> Result<bool, String> {
    use ruff_python_ast::comparable::ComparableStmt;
    use ruff_python_ast::visitor::transformer::Transformer as _;
    use ruff_text_size::Ranged as _;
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
    for (one, other) in expected.body.iter().zip(&found.body) {
        if ComparableStmt::from(one) != ComparableStmt::from(other) {
            return Err(format!("the statement at {:?} changed", one.range()));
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
