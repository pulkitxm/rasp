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
    Includes(Vec<String>),
    Usings(Vec<String>),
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
    let (left, left_qualifiers) = rules.items(before);
    let (right, right_qualifiers) = rules.items(after);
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
        Item::Includes(lines) => format!("the includes {}", lines.join(", ")),
        Item::Usings(lines) => format!("the using declarations {}", lines.join(", ")),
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

    fn is_import(word: &str) -> bool {
        matches!(word, "include" | "import" | "include_next")
    }

    fn ignores(&self, kind: Kind) -> bool {
        match kind {
            Kind::LBrace | Kind::RBrace => self.braces,
            Kind::LParen | Kind::RParen => self.parens,
            Kind::Semi => self.style.remove_semicolon,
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
        loop {
            let token = lexer.lex();
            let start = token.start as usize;
            let gap = text.get(end..start).unwrap_or_default();
            let breaks = has_line_break(gap);
            if directive && (breaks || token.kind == Kind::Eof) {
                items.push(Item::DirectiveEnd);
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
                let closes = items
                    .iter()
                    .rev()
                    .find(|item| **item != Item::Code(";".into()))
                    .is_some_and(|item| *item == Item::Code("}".into()));
                if self.style.fix_namespace_comments
                    && (closes || self.braces)
                    && self.is_namespace_comment(&comment)
                {
                    continue;
                }
                match items.last_mut() {
                    Some(Item::Comment(last)) => last.push_str(&comment),
                    _ => items.push(Item::Comment(comment)),
                }
                continue;
            }
            if token.kind == Kind::Hash && line_start {
                line_start = false;
                if let Some((line, stop)) = self.import_line(text, end) {
                    match items.last_mut() {
                        Some(Item::Includes(lines)) => lines.push(line),
                        _ => items.push(Item::Includes(vec![line])),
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
                }
                if words == 3 && defines && touching && token.kind == Kind::LParen {
                    items.push(Item::FunctionMacro);
                }
            }
            self.push(&mut items, &mut qualifiers, token.kind, code, raw);
        }
        (self.finish(items), qualifiers)
    }

    fn import_line(&self, text: &str, at: usize) -> Option<(String, usize)> {
        let rest = text.get(at..)?;
        let line = rest.split('\n').next()?;
        if line.trim_end().ends_with('\\') {
            return None;
        }
        let trimmed = line.trim();
        let word: &str = trimmed
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()?;
        if !Self::is_import(word) {
            return None;
        }
        let path = trimmed[word.len()..].trim_start();
        let close = match path.chars().next()? {
            '<' => '>',
            '"' => '"',
            _ => return None,
        };
        let length = path[1..].find(close)? + 2;
        let stop = at + (path.as_ptr() as usize - rest.as_ptr() as usize) + length;
        Some((format!("{word} {}", &path[..length]), stop))
    }

    fn push<'a>(
        &self,
        items: &mut Vec<Item<'a>>,
        qualifiers: &mut Vec<&'a str>,
        kind: Kind,
        code: Cow<'a, str>,
        raw: &'a str,
    ) {
        if self.ignores(kind) {
            return;
        }
        if kind.is_string_literal() {
            let raw_string = raw
                .split('"')
                .next()
                .is_some_and(|prefix| prefix.ends_with('R'));
            if raw_string {
                items.push(Item::Text(
                    code.chars().filter(|c| !c.is_whitespace()).collect(),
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
        if self.enum_commas && kind == Kind::RBrace && items.last() == Some(&Item::Code(",".into()))
        {
            items.pop();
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
                Item::Includes(lines) if self.style.sort_includes.enabled => {
                    out.push(Item::Includes(unique(lines)));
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
                        Some(Item::Usings(lines)) => lines.push(line),
                        _ => out.push(Item::Usings(vec![line])),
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
                    attributes.sort_unstable();
                    out.extend(attributes.into_iter().map(|word| Item::Code(word.into())));
                }
                item => out.push(item),
            }
        }
        for item in &mut out {
            if let Item::Usings(lines) = item {
                *lines = unique(std::mem::take(lines));
            }
        }
        out
    }
}
