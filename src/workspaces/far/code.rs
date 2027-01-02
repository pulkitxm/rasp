use std::collections::BTreeMap;

use super::Mentions;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Marks {
    Swift,
    Dollar,
    Ruby,
    None,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Language {
    pub(super) comment: &'static str,
    pub(super) marks: Marks,
    pub(super) sites: &'static [&'static str],
    pub(super) doubts: &'static [&'static str],
}

#[derive(Debug, Clone)]
struct Value {
    text: String,
    is_cut: bool,
}

#[derive(Debug)]
enum Piece {
    Text(String),
    Value(String),
}

#[derive(Debug)]
enum Token {
    Text(Vec<Piece>),
    Name(String),
    Sign(char),
}

pub(super) const LONGEST: usize = 4096;

const AT_THE_ROOT: [&str; 7] = [
    "rootDir",
    "settingsDir",
    "rootProject.projectDir",
    "rootProject.rootDir",
    "project.rootDir",
    "settings.rootDir",
    "settings.settingsDir",
];

const FROM_THE_ROOT: [&str; 9] = [
    "isolated.rootProject.projectDirectory.dir",
    "isolated.rootProject.projectDirectory.file",
    "layout.settingsDirectory.dir",
    "layout.settingsDirectory.file",
    "rootDir.resolve",
    "rootProject.file",
    "rootProject.layout.projectDirectory.dir",
    "rootProject.layout.projectDirectory.file",
    "rootProject.projectDir.resolve",
];

const HERE: [&str; 8] = [
    "Context.packageDirectory",
    "filePath",
    "fileURL",
    "projectDir",
    "project.projectDir",
    "__dir__",
    "__DIR__",
    "__dirname",
];

const INSTALLED: [&str; 5] = [
    "expoAutolinking",
    "expoPluginsPath",
    "flutterRoot",
    "flutterSdkPath",
    "reactNativeGradlePlugin",
];

const HELPERS: [&str; 18] = [
    "File",
    "File.dirname",
    "File.expand_path",
    "File.join",
    "Path",
    "Path.expand",
    "Path.join",
    "Pathname.new",
    "URL",
    "appendingPathComponent",
    "file",
    "fileURLWithPath",
    "java.io.File",
    "layout.projectDirectory.dir",
    "layout.settingsDirectory.dir",
    "new",
    "path",
    "rootProject.file",
];

fn after(text: &str, length: usize) -> &str {
    text.get(length..).unwrap_or_default()
}

fn until<'a>(text: &'a str, end: &str) -> (&'a str, &'a str) {
    text.split_once(end).unwrap_or((text, ""))
}

fn closed(text: &str, open: char, close: char) -> (&str, &str) {
    let mut depth = 1_usize;
    for (at, sign) in text.char_indices() {
        if sign == open {
            depth += 1;
        } else if sign == close {
            depth -= 1;
            if depth == 0 {
                return (
                    text.get(..at).unwrap_or_default(),
                    after(text, at + close.len_utf8()),
                );
            }
        }
    }
    (text, "")
}

fn named(text: &str) -> (&str, &str) {
    let end = text
        .find(|sign: char| !(sign.is_alphanumeric() || matches!(sign, '_' | '.')))
        .unwrap_or(text.len());
    let name = text.get(..end).unwrap_or_default();
    (name, after(text, end))
}

fn mark(text: &str, marks: Marks) -> Option<(&str, &str)> {
    match marks {
        Marks::Swift => text
            .strip_prefix("\\(")
            .map(|inner| closed(inner, '(', ')')),
        Marks::Ruby => text.strip_prefix("#{").map(|inner| closed(inner, '{', '}')),
        Marks::Dollar => {
            if let Some(inner) = text.strip_prefix("${") {
                return Some(closed(inner, '{', '}'));
            }
            let (name, rest) = named(text.strip_prefix('$')?);
            let name = name.trim_end_matches('.');
            (!name.is_empty()).then_some((name, rest))
        }
        Marks::None => None,
    }
}

fn quoted(text: &str, marks: Marks) -> (Vec<Piece>, &str) {
    let quote = ["\"\"\"", "'''", "\"", "'"]
        .into_iter()
        .find(|quote| text.starts_with(quote))
        .unwrap_or("\"");
    let mut rest = after(text, quote.len());
    let mut pieces = Vec::new();
    let mut plain = String::new();
    while !rest.is_empty() {
        if let Some(left) = rest.strip_prefix(quote) {
            rest = left;
            break;
        }
        if let Some((value, left)) = mark(rest, marks) {
            pieces.push(Piece::Text(std::mem::take(&mut plain)));
            pieces.push(Piece::Value(value.trim().to_owned()));
            rest = left;
            continue;
        }
        if let Some(escaped) = rest.strip_prefix('\\') {
            rest = escaped;
        } else if rest.starts_with('\n') && quote.len() == 1 {
            break;
        }
        let Some(sign) = rest.chars().next() else {
            break;
        };
        plain.push(sign);
        rest = after(rest, sign.len_utf8());
    }
    pieces.push(Piece::Text(plain));
    (pieces, rest)
}

fn tokens(text: &str, language: Language) -> Vec<Token> {
    let mut rest = text;
    let mut found = Vec::new();
    while let Some(sign) = rest.chars().next() {
        if rest.starts_with(language.comment) {
            rest = rest.find('\n').map_or("", |end| after(rest, end));
        } else if language.comment == "//" && rest.starts_with("/*") {
            rest = until(after(rest, 2), "*/").1;
        } else if matches!(sign, '"' | '\'') {
            let (pieces, left) = quoted(rest, language.marks);
            found.push(Token::Text(pieces));
            rest = left;
        } else if sign.is_alphanumeric() || sign == '_' {
            let (name, left) = named(rest);
            found.push(Token::Name(name.to_owned()));
            rest = left;
        } else {
            if sign == '\n' || !sign.is_whitespace() {
                found.push(Token::Sign(sign));
            }
            rest = after(rest, sign.len_utf8());
        }
    }
    found
}

fn without_signs(text: &str) -> impl Iterator<Item = char> {
    text.chars().map(|sign| match sign {
        '(' | ')' | '[' | ']' | '{' | '}' | ';' | '\n' => ' ',
        sign => sign,
    })
}

fn pattern(text: &str, before: Option<char>) -> Option<&str> {
    let starts = before.is_none_or(|sign| "(,=~[{:;&|!?".contains(sign));
    let inner = text.strip_prefix('/').filter(|_| starts)?;
    let mut is_escaped = false;
    let mut end = None;
    for (at, sign) in inner.char_indices() {
        if sign == '\n' || sign == '/' && !is_escaped {
            end = (sign == '/').then_some(at);
            break;
        }
        is_escaped = sign == '\\' && !is_escaped;
    }
    text.get(..end? + 2)
}

pub(super) fn bare(text: &str, language: Language) -> String {
    let mut rest = text;
    let mut found = String::with_capacity(text.len());
    let mut before = None;
    while let Some(sign) = rest.chars().next() {
        if rest.starts_with(language.comment) {
            rest = rest.find('\n').map_or("", |end| after(rest, end));
        } else if language.comment == "//" && rest.starts_with("/*") {
            rest = until(after(rest, 2), "*/").1;
            found.push(' ');
        } else if matches!(sign, '"' | '\'') {
            let left = quoted(rest, language.marks).1;
            let whole = rest.get(..rest.len() - left.len()).unwrap_or(rest);
            found.extend(without_signs(whole));
            before = Some(sign);
            rest = left;
        } else if let Some(whole) = pattern(rest, before) {
            found.extend(without_signs(whole));
            before = Some(sign);
            rest = after(rest, whole.len());
        } else {
            found.push(sign);
            before = if sign.is_whitespace() {
                before
            } else {
                Some(sign)
            };
            rest = after(rest, sign.len_utf8());
        }
    }
    found
}

#[derive(Debug, Default)]
struct Known {
    values: BTreeMap<String, String>,
    root: Option<String>,
}

impl Known {
    fn of(&self, name: &str) -> Option<String> {
        let name = name.trim_start_matches("this.");
        let first = name.split('.').next().unwrap_or(name);
        if AT_THE_ROOT.contains(&name) {
            return Some(self.root.clone().unwrap_or_else(|| ".".to_owned()));
        }
        if HERE.contains(&name) {
            return Some(".".to_owned());
        }
        if INSTALLED.contains(&first) {
            return Some("node_modules".to_owned());
        }
        self.values.get(name).cloned()
    }

    fn value(&self, pieces: &[Piece]) -> Value {
        let mut text = String::new();
        for piece in pieces {
            match piece {
                Piece::Text(plain) => text.push_str(plain),
                Piece::Value(name) => match self.of(name) {
                    Some(value) => text.push_str(&value),
                    None => return Value { text, is_cut: true },
                },
            }
        }
        Value {
            text,
            is_cut: false,
        }
    }
}

fn joined<'a>(parts: impl Iterator<Item = &'a Value>, between: &str) -> Value {
    let mut all = Value {
        text: String::new(),
        is_cut: false,
    };
    for part in parts {
        if !all.text.is_empty() {
            all.text.push_str(between);
        }
        all.text.push_str(&part.text);
        if part.is_cut {
            all.is_cut = true;
            break;
        }
    }
    all
}

fn whole_folders(value: &Value) -> Option<String> {
    if !value.is_cut {
        return Some(value.text.clone());
    }
    let end = value.text.rfind('/')?;
    value.text.get(..=end).map(str::to_owned)
}

const fn is_end(token: &Token, next: Option<&Token>, depth: usize) -> bool {
    match token {
        Token::Sign(',' | ')' | ']' | '}' | ';') => depth == 0,
        Token::Sign('\n') => {
            depth == 0 && !matches!(next, Some(Token::Sign('+' | '?' | '.' | '|')))
        }
        _ => false,
    }
}

fn expression(tokens: &[Token]) -> &[Token] {
    let skipped = tokens
        .iter()
        .take_while(|token| matches!(token, Token::Sign('\n')))
        .count();
    let tokens = tokens.get(skipped..).unwrap_or_default();
    let mut depth = 0_usize;
    for (at, token) in tokens.iter().enumerate() {
        let is_a_condition = at > 0
            && depth == 0
            && matches!(token, Token::Name(name) if matches!(name.as_str(), "if" | "unless"));
        if is_a_condition || is_end(token, tokens.get(at + 1), depth) {
            return tokens.get(..at).unwrap_or_default();
        }
        match token {
            Token::Sign('(' | '[' | '{') => depth += 1,
            Token::Sign(')' | ']' | '}') => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    tokens
}

fn parts(tokens: &[Token], known: &Known) -> (Vec<Value>, bool) {
    let mut found = Vec::new();
    let mut is_known = true;
    for (at, token) in tokens.iter().enumerate() {
        match token {
            Token::Text(pieces) => {
                let value = known.value(pieces);
                is_known &= whole_folders(&value).is_some();
                found.push(value);
            }
            Token::Name(name) => {
                if let Some(text) = known.of(name) {
                    found.push(Value {
                        text,
                        is_cut: false,
                    });
                } else if !matches!(tokens.get(at + 1), Some(Token::Sign(':')))
                    && !HELPERS.contains(&name.as_str())
                {
                    is_known = false;
                    found.push(Value {
                        text: String::new(),
                        is_cut: true,
                    });
                }
            }
            Token::Sign(_) => {}
        }
    }
    (found, is_known)
}

fn candidates(tokens: &[Token], known: &Known) -> (Vec<Vec<String>>, bool) {
    let mut all = Vec::new();
    let mut is_known = true;
    for group in tokens.split(|token| matches!(token, Token::Sign('?' | '|'))) {
        let (values, is_clear) = parts(group, known);
        is_known &= is_clear;
        let ways = [
            joined(values.iter(), ""),
            joined(values.iter(), "/"),
            joined(values.iter().rev(), "/"),
        ];
        let mut ordered: Vec<String> = ways.iter().filter_map(whole_folders).collect();
        let texts = values.iter().filter(|value| !value.text.is_empty());
        ordered.extend(texts.filter_map(whole_folders));
        ordered.retain(|text| !text.is_empty());
        if !ordered.is_empty() {
            all.push(ordered);
        }
    }
    (all, is_known)
}

fn is_installed(token: &Token) -> bool {
    let Token::Text(pieces) = token else {
        return false;
    };
    pieces.iter().any(|piece| match piece {
        Piece::Text(text) => text.contains("require.resolve") || text.contains("node_modules"),
        Piece::Value(_) => false,
    })
}

fn last_name(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

fn value_of<'a>(tokens: &'a [Token], at: usize, sites: &[&str]) -> Option<&'a [Token]> {
    let Some(Token::Name(name)) = tokens.get(at) else {
        return None;
    };
    if !sites.contains(&last_name(name)) {
        return None;
    }
    let rest = tokens.get(at + 1..)?;
    match rest {
        [Token::Sign('='), Token::Sign('='), ..] => None,
        [Token::Sign('='), Token::Sign('>'), rest @ ..]
        | [Token::Sign(':' | '=' | '('), rest @ ..]
        | rest @ [Token::Text(_), ..] => Some(expression(rest)),
        _ => None,
    }
}

fn is_in_a_call(tokens: &[Token], at: usize, names: &[&str]) -> bool {
    let is_one = |place: usize| matches!(tokens.get(place), Some(Token::Name(name)) if names.contains(&last_name(name)));
    let mut depth = 0_usize;
    let before = tokens.iter().enumerate().take(at).rev();
    for (place, token) in before {
        match token {
            Token::Sign(')') => depth += 1,
            Token::Sign('(') if depth > 0 => depth -= 1,
            Token::Sign('(') => return is_one(at) || place.checked_sub(1).is_some_and(is_one),
            _ => {}
        }
    }
    is_one(at)
}

fn set(tokens: &[Token], at: usize, known: &mut Known) {
    let Some(Token::Name(name)) = tokens.get(at) else {
        return;
    };
    let rest = tokens.get(at + 1..).unwrap_or_default();
    let value = match rest {
        [
            Token::Sign(':'),
            Token::Name(_),
            Token::Sign('='),
            rest @ ..,
        ]
        | [Token::Sign('='), rest @ ..] => expression(rest),
        _ => return,
    };
    if matches!(value.first(), Some(Token::Sign('=' | '>' | '['))) {
        return;
    }
    let (values, is_known) = parts(value, known);
    let text = joined(values.iter(), "");
    if is_known && !text.is_cut && (1..=LONGEST).contains(&text.text.len()) {
        drop(known.values.insert(name.clone(), text.text));
    }
}

fn is_from_the_root(tokens: &[Token], at: usize) -> bool {
    let before = tokens.get(..at).unwrap_or_default();
    match before {
        [.., Token::Name(name), Token::Sign('(')] => FROM_THE_ROOT.contains(&name.as_str()),
        [.., Token::Name(name), Token::Sign(',')] => AT_THE_ROOT.contains(&name.as_str()),
        _ => false,
    }
}

pub(super) fn read(text: &str, language: Language, found: &mut Mentions) {
    let tokens = tokens(text, language);
    let mut known = Known {
        root: found.root.clone(),
        ..Known::default()
    };
    for at in 0..tokens.len() {
        set(&tokens, at, &mut known);
        let Some(value) = value_of(&tokens, at, language.sites) else {
            continue;
        };
        let (groups, is_known) = candidates(value, &known);
        let is_installed = value.iter().any(is_installed);
        let may_doubt = !is_known && !is_installed && is_in_a_call(&tokens, at, language.doubts);
        let is_of_the_top = matches!(
            tokens.get(at),
            Some(Token::Name(name)) if last_name(name) == "relativeToRoot"
        );
        found.one_of(groups, is_of_the_top, may_doubt);
    }
    for (at, token) in tokens.iter().enumerate() {
        if let Token::Text(pieces) = token
            && let Some(text) = whole_folders(&known.value(pieces))
        {
            let root = known.root.as_ref();
            let root = root.filter(|_| is_from_the_root(&tokens, at));
            let text = root.map_or_else(|| text.clone(), |root| format!("{root}/{text}"));
            found.below_the_root(&text);
        }
    }
}
