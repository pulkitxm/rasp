use crate::kinds::{Kind, LangOpts};
use crate::raw_lexer::RawLexer;
use crate::style::{
    EnumTrailingCommaStyle, FormatStyle, IntegerLiteralSeparatorStyle, NumericLiteralCaseStyle,
    QualifierAlignmentStyle, RemoveParenthesesStyle, SortUsingDeclarationsOptions,
};
use std::borrow::Cow;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone)]
enum Item<'a> {
    Code(Cow<'a, str>),
    Text(String),
    Comment(String),
    Includes(Vec<String>, String),
    Usings(Vec<String>, String),
    FunctionMacro,
    DirectiveEnd,
}

struct Rules<'s> {
    style: &'s FormatStyle,
    lang: LangOpts,
    braces: bool,
    parens: bool,
    enum_commas: bool,
    qualifiers: bool,
    usings: bool,
    numbers: bool,
}

#[must_use]
pub fn first_difference(style: &FormatStyle, before: &str, after: &str) -> Option<String> {
    let rules = Rules {
        style,
        lang: LangOpts::new(style),
        braces: style.insert_braces || style.remove_braces_llvm,
        parens: style.remove_parentheses != RemoveParenthesesStyle::Leave,
        enum_commas: style.enum_trailing_comma != EnumTrailingCommaStyle::Leave,
        qualifiers: style.qualifier_alignment != QualifierAlignmentStyle::Leave,
        usings: style.sort_using_declarations != SortUsingDeclarationsOptions::Never,
        numbers: style.integer_literal_separator != IntegerLiteralSeparatorStyle::default()
            || style.numeric_literal_case != NumericLiteralCaseStyle::default(),
    };
    let (left, mut left_qualifiers) = rules.items(before);
    let (right, mut right_qualifiers) = rules.items(after);
    left_qualifiers.sort_unstable();
    right_qualifiers.sort_unstable();
    if let Some((a, b)) = left.iter().zip(&right).find(|(a, b)| a != b) {
        return Some(format!("{} became {}", describe(a), describe(b)));
    }
    if left.len() != right.len() {
        let extra = left.get(right.len()).or_else(|| right.get(left.len()));
        return Some(format!(
            "{} is only on one side",
            extra.map_or_else(String::new, describe)
        ));
    }
    (left_qualifiers != right_qualifiers).then(|| "the qualifiers changed".to_string())
}

fn describe(item: &Item<'_>) -> String {
    let text = match item {
        Item::Code(text) => text.to_string(),
        Item::Text(text) => format!("the string {text}"),
        Item::Comment(text) => format!("the comment {text}"),
        Item::Includes(lines, _) => format!("the includes {}", lines.join(", ")),
        Item::Usings(lines, _) => format!("the using declarations {}", lines.join(", ")),
        Item::FunctionMacro => "a macro parameter list".to_string(),
        Item::DirectiveEnd => "the end of a directive".to_string(),
    };
    if text.chars().count() > 80 {
        text.chars().take(80).chain("...".chars()).collect()
    } else {
        text
    }
}

fn has_line_break(gap: &str) -> bool {
    let mut escaped = false;
    for c in gap.chars() {
        match c {
            '\\' => escaped = true,
            '\n' if !escaped => return true,
            '\n' => escaped = false,
            _ => {}
        }
    }
    false
}

fn without_escaped_newlines(text: &str) -> Cow<'_, str> {
    if !text.contains('\\') || !text.contains('\n') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        let blank = tail.trim_start_matches([' ', '\t', '\r', '\x0b', '\x0c']);
        if let Some(next) = blank.strip_prefix('\n') {
            rest = next;
        } else {
            out.push('\\');
            rest = tail;
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

fn comment_text(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '/' | '*' | '\\' | '!' | '<' | '#'))
        .collect()
}

fn string_text(text: &str) -> Option<&str> {
    let start = text.find('"')? + 1;
    text.get(start..text.len().checked_sub(1)?)
}

fn sorted_letters(text: &str) -> String {
    let mut letters: Vec<char> = text.chars().collect();
    letters.sort_unstable();
    letters.into_iter().collect()
}

fn skip_blank(text: &str, mut at: usize) -> usize {
    while let Some(rest) = text.get(at..) {
        let blank = rest.trim_start_matches([' ', '\t', '\x0b', '\x0c']);
        at += rest.len() - blank.len();
        let Some(tail) = blank.strip_prefix('\\') else {
            break;
        };
        let line = tail.trim_start_matches([' ', '\t', '\r', '\x0b', '\x0c']);
        let Some(next) = line.strip_prefix('\n') else {
            break;
        };
        at = text.len() - next.len();
    }
    at
}

fn trailing_comma(items: &[Item<'_>]) -> Option<usize> {
    let mut at = items.len();
    while at > 0 {
        at -= 1;
        match &items[at] {
            Item::Comment(_) => {}
            Item::DirectiveEnd => {
                while at > 0 && items[at] != Item::Code("#".into()) {
                    at -= 1;
                }
            }
            Item::Code(code) if code == "," => return Some(at),
            _ => return None,
        }
    }
    None
}

fn unique(mut lines: Vec<String>) -> Vec<String> {
    lines.sort_unstable();
    lines.dedup();
    lines
}

impl Rules<'_> {
    fn is_namespace_comment(&self, text: &str) -> bool {
        let mut rest = text;
        for word in ["end", "of", "anonymous", "unnamed"] {
            rest = rest.strip_prefix(word).unwrap_or(rest);
        }
        rest.starts_with("namespace")
            || self
                .style
                .namespace_macros
                .iter()
                .any(|name| text.starts_with(name.as_str()) || rest.starts_with(name.as_str()))
    }

    fn opens_namespace(&self, items: &[Item<'_>]) -> Option<String> {
        let mut words: Vec<&str> = Vec::new();
        for item in items.iter().rev() {
            match item {
                Item::Code(code) if matches!(code.as_ref(), ";" | "{" | "}") => break,
                Item::Code(code)
                    if code == "namespace"
                        || self.style.namespace_macros.iter().any(|name| name == code) =>
                {
                    words.reverse();
                    return Some(words.concat());
                }
                Item::Code(code) => words.push(code),
                Item::Comment(_) => {}
                _ => break,
            }
        }
        None
    }

    fn is_import(word: &str) -> bool {
        matches!(word, "include" | "import" | "include_next")
    }

    fn ignores(&self, kind: Kind) -> bool {
        match kind {
            Kind::LBrace | Kind::RBrace => self.braces,
            Kind::LParen | Kind::RParen => self.parens,
            _ => false,
        }
    }

    fn items<'a>(&self, text: &'a str) -> (Vec<Item<'a>>, Vec<&'a str>) {
        let mut lexer = RawLexer::new(text, self.lang);
        lexer.set_comment_retention(true);
        let mut items: Vec<Item<'a>> = Vec::with_capacity(text.len() / 4);
        let mut qualifiers = Vec::new();
        let mut end = 0;
        let mut line_start = true;
        let mut directive = false;
        let mut words = 0;
        let mut defines = false;
        let mut namespaces = Vec::new();
        let mut closed: Option<String> = None;
        let mut closes = false;
        let mut after_brace = false;
        let mut continues_label = false;
        let mut branches: Vec<Vec<Option<String>>> = Vec::new();
        loop {
            let token = lexer.lex();
            let start = token.start as usize;
            let gap = text.get(end..start).unwrap_or_default();
            let breaks = has_line_break(gap);
            if directive && (breaks || token.kind == Kind::Eof) {
                match items.pop() {
                    Some(comment @ Item::Comment(_)) => {
                        items.push(Item::DirectiveEnd);
                        items.push(comment);
                    }
                    last => {
                        items.extend(last);
                        items.push(Item::DirectiveEnd);
                    }
                }
                directive = false;
            }
            line_start |= breaks;
            if token.kind == Kind::Eof {
                break;
            }
            let touching = start == end;
            end = start + token.len as usize;
            let raw = text.get(start..end).unwrap_or_default();
            if token.kind == Kind::Comment {
                line_start |= raw.ends_with('\n');
                let comment = comment_text(raw);
                let label_goes_on = continues_label
                    && raw.starts_with("//")
                    && closed
                        .as_deref()
                        .is_some_and(|name| !name.is_empty() && comment.ends_with(name));
                if breaks && !label_goes_on {
                    closes = false;
                }
                if self.style.fix_namespace_comments
                    && closes
                    && (closed.is_some() || label_goes_on || self.is_namespace_comment(&comment))
                {
                    continues_label = comment == "namespace";
                    closes = continues_label;
                    continue;
                }
                closes = false;
                continues_label = false;
                match items.last_mut() {
                    Some(Item::Includes(_, comments)) => comments.push_str(&comment),
                    Some(Item::Comment(last)) => last.push_str(&comment),
                    _ => items.push(Item::Comment(comment)),
                }
                continue;
            }
            if token.kind == Kind::Hash && line_start {
                line_start = false;
                if let Some((line, stop)) = self.import_line(text, end) {
                    match items.last_mut() {
                        Some(Item::Includes(lines, _)) => lines.push(line),
                        _ => items.push(Item::Includes(vec![line], String::new())),
                    }
                    lexer.seek(stop);
                    end = stop;
                    continue;
                }
                directive = true;
                words = 0;
                defines = false;
                items.push(Item::Code("#".into()));
                continue;
            }
            line_start = false;
            let code = without_escaped_newlines(raw);
            if directive {
                words += 1;
                if words == 1 {
                    defines = code == "define";
                    match code.as_ref() {
                        "if" | "ifdef" | "ifndef" => branches.push(namespaces.clone()),
                        "else" | "elif" | "elifdef" | "elifndef" => {
                            if let Some(before) = branches.last() {
                                namespaces.clone_from(before);
                            }
                        }
                        "endif" => {
                            branches.pop();
                        }
                        _ => {}
                    }
                }
                if words == 3 && defines && touching && token.kind == Kind::LParen {
                    items.push(Item::FunctionMacro);
                }
            }
            after_brace = token.kind == Kind::RBrace || (after_brace && token.kind == Kind::Semi);
            if self.style.remove_semicolon && after_brace && token.kind == Kind::Semi {
                continue;
            }
            continues_label = false;
            closes = token.kind == Kind::RBrace || (closes && token.kind == Kind::Semi);
            match token.kind {
                Kind::LBrace => namespaces.push(self.opens_namespace(&items)),
                Kind::RBrace => closed = namespaces.pop().flatten(),
                _ => {}
            }
            self.push(&mut items, &mut qualifiers, token.kind, code, raw);
        }
        (self.finish(items), qualifiers)
    }

    fn import_line(&self, text: &str, at: usize) -> Option<(String, usize)> {
        let word_at = skip_blank(text, at);
        let word = text
            .get(word_at..)?
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()?;
        if !Self::is_import(word) {
            return None;
        }
        let path_at = skip_blank(text, word_at + word.len());
        let path = text.get(path_at..)?;
        let line = path.split('\n').next()?;
        let length = match path.chars().next()? {
            '<' => path.find('>')? + 1,
            '"' => path[1..].find('"')? + 2,
            _ if self.style.sort_includes.enabled && line.contains(['<', '"']) => {
                line.split(['/', ' ', '\t']).next()?.len()
            }
            _ => return None,
        };
        let name = without_escaped_newlines(&path[..length]);
        if name.contains('\n') {
            return None;
        }
        Some((format!("{word} {name}"), path_at + length))
    }

    fn push<'a>(
        &self,
        items: &mut Vec<Item<'a>>,
        qualifiers: &mut Vec<&'a str>,
        kind: Kind,
        code: Cow<'a, str>,
        raw: &'a str,
    ) {
        if self.enum_commas
            && kind == Kind::RBrace
            && let Some(comma) = trailing_comma(items)
        {
            items.remove(comma);
        }
        if self.ignores(kind) {
            return;
        }
        if kind.is_string_literal() {
            let raw_string = raw
                .split('"')
                .next()
                .is_some_and(|prefix| prefix.ends_with('R'));
            if raw_string {
                let content = raw
                    .split_once('(')
                    .and_then(|(_, rest)| rest.rsplit_once(')'))
                    .map_or(raw, |(content, _)| content);
                items.push(Item::Text(
                    content
                        .chars()
                        .filter(|c| !c.is_whitespace() && *c != '#')
                        .collect(),
                ));
                return;
            }
            let content = string_text(&code).unwrap_or(&code).to_string();
            if items.last() == Some(&Item::Code("@".into())) {
                items.pop();
            }
            match items.last_mut() {
                Some(Item::Text(last)) => last.push_str(&content),
                _ => items.push(Item::Text(content)),
            }
            return;
        }
        if kind == Kind::NumericConstant {
            let mut number = code;
            if self.numbers && number.contains('\'') {
                number = number.replace('\'', "").into();
            }
            if self.numbers && number.bytes().any(|b| b.is_ascii_uppercase()) {
                number = number.to_ascii_lowercase().into();
            }
            items.push(Item::Code(number));
            return;
        }
        if code.starts_with('>') && code.bytes().all(|b| b == b'>') {
            for _ in 0..code.len() {
                items.push(Item::Code(">".into()));
            }
            return;
        }
        if self.qualifiers && self.style.qualifier_order.iter().any(|q| *q == code) {
            qualifiers.push(raw);
            return;
        }
        if kind == Kind::Unknown {
            items.push(Item::Code(code.trim().to_string().into()));
        } else {
            items.push(Item::Code(code));
        }
    }

    fn finish<'a>(&self, items: Vec<Item<'a>>) -> Vec<Item<'a>> {
        let mut out: Vec<Item<'a>> = Vec::with_capacity(items.len());
        let mut rest = items.into_iter().peekable();
        while let Some(item) = rest.next() {
            match item {
                Item::Includes(lines, comments) if self.style.sort_includes.enabled => {
                    out.push(Item::Includes(unique(lines), sorted_letters(&comments)));
                }
                Item::Code(ref code) if self.usings && code == "using" => {
                    let mut line = String::new();
                    while let Some(Item::Code(code)) = rest.peek() {
                        let ends = code == ";";
                        line.push_str(code);
                        line.push(' ');
                        rest.next();
                        if ends {
                            break;
                        }
                    }
                    match out.last_mut() {
                        Some(Item::Usings(lines, _)) => lines.push(line),
                        Some(Item::Comment(comment)) => {
                            let comment = std::mem::take(comment);
                            out.pop();
                            out.push(Item::Usings(vec![line], comment));
                        }
                        _ => out.push(Item::Usings(vec![line], String::new())),
                    }
                }
                Item::Code(ref code)
                    if !self.style.objc_property_attribute_order.is_empty()
                        && code == "property" =>
                {
                    out.push(item);
                    let mut attributes = Vec::new();
                    while let Some(Item::Code(code)) = rest.peek() {
                        let ends = code == ")" || code == ";";
                        attributes.push(code.to_string());
                        rest.next();
                        if ends {
                            break;
                        }
                    }
                    attributes.retain(|word| word != ",");
                    out.extend(
                        unique(attributes)
                            .into_iter()
                            .map(|word| Item::Code(word.into())),
                    );
                }
                Item::Comment(comment) => match out.last_mut() {
                    Some(Item::Usings(_, comments)) => comments.push_str(&comment),
                    _ => out.push(Item::Comment(comment)),
                },
                item => out.push(item),
            }
        }
        for item in &mut out {
            if let Item::Usings(lines, comments) = item {
                *lines = unique(std::mem::take(lines));
                *comments = sorted_letters(comments);
            }
        }
        out
    }
}
