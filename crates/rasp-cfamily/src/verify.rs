mod comments;
mod rewrites;

pub use comments::{labels_only_a_namespace, name_parts};

use crate::budget::{is_spent, vec_for};
use crate::include_sorter::is_header;
use crate::kinds::{Kind, LangOpts};
use crate::macros::{Names, Source, may_quote};
use crate::raw_lexer::{RawLexer, RawToken};
use crate::style::{
    EnumTrailingCommaStyle, FormatStyle, IntegerLiteralSeparatorStyle, LanguageKind,
    NumericLiteralCaseStyle, QualifierAlignmentStyle,
};
use comments::{names_only, push_comment, shown};
use rustc_hash::FxHashSet;
use std::borrow::Cow;
use typed_arena::Arena;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone)]
enum Item<'a> {
    Code(Cow<'a, str>),
    Text(Text<'a>),
    Comment(String),
    Includes(Vec<String>, String),
    Usings(Vec<String>, String),
    FunctionMacro,
    DirectiveEnd,
    LineEnd,
    Unbraced,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone)]
struct Text<'a> {
    prefix: Cow<'a, str>,
    content: String,
}

const BOUNDARY: char = '\u{0}';

impl<'a> Item<'a> {
    fn is(&self, text: &str) -> bool {
        matches!(self, Self::Code(code) if code == text)
    }

    fn code(&self) -> Option<&str> {
        match self {
            Self::Code(code) => Some(code),
            _ => None,
        }
    }

    const fn new(code: &'a str) -> Self {
        Self::Code(Cow::Borrowed(code))
    }
}

struct Rules<'s> {
    style: &'s FormatStyle,
    lang: LangOpts,
    numbers: bool,
}

#[must_use]
pub fn first_difference(style: &FormatStyle, before: &str, after: &str) -> Option<String> {
    let rules = Rules {
        style,
        lang: LangOpts::new(style),
        numbers: style.integer_literal_separator != IntegerLiteralSeparatorStyle::default()
            || style.numeric_literal_case != NumericLiteralCaseStyle::default(),
    };
    let left = rules.scan(before);
    let right = rules.scan(after);
    let difference = if left == right {
        rules
            .numbers
            .then(|| changed_names(rules.lang, before, after))
    } else {
        Some(
            changed_code(&rules, before, left, right)
                .or_else(|| changed_names(rules.lang, before, after)),
        )
    };
    difference
        .flatten()
        .or_else(|| changed_text(rules.lang, before, after))
}

fn changed_code<'a>(
    rules: &Rules<'_>,
    before: &str,
    left: Vec<Item<'a>>,
    right: Vec<Item<'a>>,
) -> Option<String> {
    let strings = Arena::new();
    let names = if rules.reads_macros() {
        Source::read(before, rules.lang, &strings).names()
    } else {
        Names::default()
    };
    rewrites::difference(rules.style, left, right, &names)
}

fn changed_names(lang: LangOpts, before: &str, after: &str) -> Option<String> {
    if !may_quote(before) {
        return None;
    }
    let strings = Arena::new();
    let left = Source::read(before, lang, &strings).pasted_texts();
    let right = Source::read(after, lang, &strings).pasted_texts();
    if let Some((a, b)) = left.iter().zip(&right).find(|(a, b)| a != b) {
        return Some(format!(
            "a macro argument that becomes a part of a name was {} and is now {}",
            shortened(a),
            shortened(b)
        ));
    }
    (left.len() != right.len())
        .then(|| "a macro argument that becomes a part of a name is only on one side".to_owned())
}

fn changed_text(lang: LangOpts, before: &str, after: &str) -> Option<String> {
    let quotes = may_quote(before);
    if !quotes && !before.contains("__LINE__") {
        return None;
    }
    let strings = Arena::new();
    let left = Source::read(before, lang, &strings);
    let right = Source::read(after, lang, &strings);
    if quotes {
        let (left, right) = (left.quoted_texts(), right.quoted_texts());
        if let Some((a, b)) = left.iter().zip(&right).find(|(a, b)| a != b) {
            return Some(format!(
                "the text of a macro argument {} became {}",
                shortened(a),
                shortened(b)
            ));
        }
        if left.len() != right.len() {
            return Some("a macro argument that is used as text is only on one side".to_owned());
        }
    }
    let (left, right) = (left.line_numbers(), right.line_numbers());
    if let Some((a, b)) = left.iter().zip(&right).find(|(a, b)| a != b) {
        let ((a, last_a), (b, last_b)) = (a, b);
        return Some(if a == b {
            format!("__LINE__ of the call in line {a} ended in line {last_a} and now in {last_b}")
        } else {
            format!("__LINE__ in line {a} became {b}")
        });
    }
    (left.len() != right.len()).then(|| "__LINE__ is only on one side".to_owned())
}

fn shortened(text: &str) -> String {
    if text.chars().count() > 80 {
        text.chars().take(80).chain("...".chars()).collect()
    } else {
        text.to_owned()
    }
}

fn describe(item: &Item<'_>) -> String {
    let text = match item {
        Item::Code(text) => text.to_string(),
        Item::Text(text) => format!(
            "the string {}\"{}\"",
            text.prefix,
            text.content.replace(BOUNDARY, "")
        ),
        Item::Comment(text) => format!("the comment {}", shown(text)),
        Item::Includes(lines, _) => format!("the includes {}", lines.join(", ")),
        Item::Usings(lines, _) => format!("the using declarations {}", lines.join(", ")),
        Item::FunctionMacro => "a macro parameter list".to_string(),
        Item::DirectiveEnd => "the end of a directive".to_string(),
        Item::LineEnd => "the end of a line of assembly".to_string(),
        Item::Unbraced => "a body without braces".to_string(),
    };
    shortened(&text)
}

fn serialized(item: &Item<'_>) -> String {
    match item {
        Item::Code(code) => code.to_string(),
        Item::Comment(text) => shown(text),
        _ => format!("{item:?}"),
    }
}

fn describe_change(before: &Item<'_>, after: &Item<'_>) -> String {
    match (before, after) {
        (Item::Includes(left, old), Item::Includes(right, new))
        | (Item::Usings(left, old), Item::Usings(right, new))
            if left == right =>
        {
            format!("the comments {} became {}", shown(old), shown(new))
        }
        _ => format!("{} became {}", describe(before), describe(after)),
    }
}

pub fn is_raw_string(kind: Kind, code: &str) -> bool {
    kind.is_string_literal()
        && code
            .split_once('"')
            .is_some_and(|(prefix, _)| prefix.ends_with('R'))
}

pub fn has_line_break(gap: &str) -> bool {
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

pub fn is_only_joined_lines(gap: &str) -> bool {
    gap.contains('\\') && without_escaped_newlines(gap).is_empty()
}

pub fn without_escaped_newlines(text: &str) -> Cow<'_, str> {
    if !text.contains('\\') || !text.contains('\n') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, tail)) = rest.split_once('\\') {
        out.push_str(before);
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

fn escape_goes_on(content: &str, next: &str) -> bool {
    let Some(next) = next.chars().next() else {
        return false;
    };
    let mut chars = content.chars().peekable();
    let mut open = None;
    let mut is_named = false;
    while let Some(c) = chars.next() {
        is_named = false;
        if c != '\\' {
            open = open.filter(|&(radix, left)| left > 0 && c.is_digit(radix));
            open = open.map(|(radix, left): (u32, u32)| (radix, left - 1));
            continue;
        }
        let letter = chars.next();
        is_named = matches!(letter, Some('x' | 'o' | 'u' | 'N'));
        if is_named && chars.next_if_eq(&'{').is_some() {
            if !chars.any(|c| c == '}') {
                return true;
            }
            is_named = false;
            open = None;
            continue;
        }
        open = match letter {
            Some('x') => Some((16, u32::MAX)),
            Some('0'..='7') => Some((8, 2)),
            None => return true,
            Some(_) => None,
        };
    }
    is_named && next == '{' || open.is_some_and(|(radix, left)| left > 0 && next.is_digit(radix))
}

fn number_without_layout(code: &str) -> String {
    let lower = code.to_ascii_lowercase();
    let digits = lower.replace('\'', "");
    let Some((before, after)) = lower.split_once("'i") else {
        return digits;
    };
    if before.ends_with(|c: char| c.is_ascii_hexdigit()) && after.starts_with(['8', '1', '3', '6'])
    {
        return lower;
    }
    digits
}

pub fn takes_expressions(directive: &str) -> bool {
    matches!(directive, "define" | "if" | "elif" | "embed")
}

fn is_import(word: &str) -> bool {
    matches!(word, "include" | "import" | "include_next")
}

struct Namespace(Vec<String>);

impl Namespace {
    fn parts(&self) -> Vec<&str> {
        self.0.iter().map(String::as_str).collect()
    }
}

#[derive(Default)]
struct Closing {
    closes: bool,
    namespace: Option<Namespace>,
    goes_on: bool,
}

#[derive(Default)]
struct Directive {
    is_open: bool,
    words: usize,
    defines: bool,
    names_files: bool,
    keeps_numbers: bool,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Assembly {
    #[default]
    None,
    Keyword,
    Line,
    Block(usize),
}

fn starts_a_trigraph(text: &str) -> bool {
    text.strip_prefix("??")
        .is_some_and(|rest| rest.starts_with(['=', '/', '\'', '(', ')', '!', '<', '>', '-']))
}

pub fn path_in_angles(text: &str) -> Option<usize> {
    let end = text
        .find(|c: char| !matches!(c, '<' | '/' | '.' | '-' | '+' | '_') && !c.is_alphanumeric())?;
    let is_path = end > 1 && text.get(end..)?.starts_with('>') && !text.get(1..end)?.contains('<');
    is_path.then_some(end + 1)
}

#[derive(Default)]
struct Branches<T>(Vec<(Vec<T>, Vec<Vec<T>>)>);

impl<T: Clone> Branches<T> {
    fn start(&mut self, open: &[T]) {
        self.0.push((open.to_vec(), Vec::new()));
    }

    fn next(&mut self, open: &mut Vec<T>) {
        if let Some((before, ends)) = self.0.last_mut() {
            ends.push(std::mem::replace(open, before.clone()));
        }
    }

    fn end(&mut self, open: &mut Vec<T>) {
        let Some((before, mut ends)) = self.0.pop() else {
            return;
        };
        ends.push(std::mem::take(open));
        let shortest = ends.iter().map(Vec::len).min().unwrap_or_default();
        let longest = ends.iter().map(Vec::len).max().unwrap_or_default();
        let wanted = if shortest < before.len() {
            shortest
        } else {
            longest
        };
        let end = ends.into_iter().rev().find(|end| end.len() == wanted);
        *open = end.unwrap_or(before);
    }
}

#[derive(Default)]
struct Scan<'a> {
    items: Vec<Item<'a>>,
    namespaces: Vec<Option<Vec<String>>>,
    namespace_branches: Branches<Option<Vec<String>>>,
    keeps_includes: Vec<bool>,
    include_branches: Branches<bool>,
    closing: Closing,
    closed_names: Vec<String>,
    noted: FxHashSet<(String, &'a str)>,
    directive: Directive,
    assembly: Assembly,
    last_piece: usize,
    last_prefix: Cow<'a, str>,
    wide_piece: usize,
}

impl<'a> Scan<'a> {
    fn has_a_file_argument(&self, text: &str, start: usize, length: usize) -> bool {
        text.get(start..start + length)
            .is_some_and(|path| path.contains(['/', '.']))
            && self
                .items
                .last()
                .is_some_and(|last| last.is("(") || last.is(","))
    }

    fn keeps_the_order_of_includes(&self) -> bool {
        let last = self
            .items
            .iter()
            .rev()
            .find(|item| !matches!(item, Item::Comment(_) | Item::Includes(..)));
        self.keeps_includes.last().copied().unwrap_or_default()
            || last.is_some_and(|last| last.is("=") || last.is(","))
    }

    fn follow_brackets(&mut self, kind: Kind) {
        if self.directive.is_open {
            return;
        }
        match kind {
            Kind::LBrace => {
                let is_a_namespace = self.namespaces.last().is_some_and(Option::is_some);
                let mut before = self.items.iter().rev();
                let is_a_linkage = matches!(before.next(), Some(Item::Text(_)))
                    && before.next().is_some_and(|item| item.is("extern"));
                self.keeps_includes.push(!is_a_namespace && !is_a_linkage);
            }
            Kind::LParen | Kind::LSquare => self.keeps_includes.push(true),
            Kind::RBrace | Kind::RParen | Kind::RSquare => {
                self.keeps_includes.pop();
            }
            _ => {}
        }
    }

    fn end_directive(&mut self) {
        if !std::mem::take(&mut self.directive.is_open) {
            return;
        }
        let comment = match self.items.last() {
            Some(Item::Comment(_)) => self.items.pop(),
            _ => None,
        };
        self.items.push(Item::DirectiveEnd);
        self.items.extend(comment);
    }

    fn push_comment(&mut self, raw: &str) {
        if let Some(Item::Includes(_, comments) | Item::Comment(comments)) = self.items.last_mut() {
            push_comment(comments, raw);
        } else {
            let mut comments = String::new();
            push_comment(&mut comments, raw);
            self.items.push(Item::Comment(comments));
        }
    }

    fn start_directive(&mut self) {
        self.directive = Directive {
            is_open: true,
            ..Directive::default()
        };
        self.items.push(Item::new("#"));
    }

    fn read_directive_word(&mut self, code: &str, kind: Kind, touches: bool) {
        let directive = &mut self.directive;
        directive.words += 1;
        if directive.words == 1 {
            directive.defines = code == "define";
            directive.keeps_numbers = !takes_expressions(code);
            directive.names_files = is_import(code) || code == "embed";
            match code {
                "if" | "ifdef" | "ifndef" => {
                    self.namespace_branches.start(&self.namespaces);
                    self.include_branches.start(&self.keeps_includes);
                }
                "else" | "elif" | "elifdef" | "elifndef" => {
                    self.namespace_branches.next(&mut self.namespaces);
                    self.include_branches.next(&mut self.keeps_includes);
                }
                "endif" => {
                    self.namespace_branches.end(&mut self.namespaces);
                    self.include_branches.end(&mut self.keeps_includes);
                }
                _ => {}
            }
        } else if directive.words == 3 && directive.defines && touches && kind == Kind::LParen {
            self.items.push(Item::FunctionMacro);
        } else if directive.words == 2 && code == "include_alias" {
            directive.names_files = true;
        }
        if directive.names_files && directive.words > 2 && !touches {
            let is_separator = |code: &str| matches!(code, "/" | "-" | ".");
            if is_separator(code)
                || self
                    .items
                    .last()
                    .and_then(Item::code)
                    .is_some_and(is_separator)
            {
                self.items.push(Item::new(" "));
            }
        }
    }

    fn starts_macro_body(&self) -> bool {
        if !self.directive.is_open || !self.directive.defines {
            return false;
        }
        if self.directive.words == 2 {
            return true;
        }
        self.items.last().is_some_and(|item| item.is(")"))
            && self
                .items
                .iter()
                .rev()
                .skip(1)
                .find(|item| item.is("(") || item.is(")") || item.is("#"))
                .is_some_and(|item| item.is("("))
            && self
                .items
                .iter()
                .rposition(|item| item.is("("))
                .and_then(|open| self.items.get(open.checked_sub(1)?))
                == Some(&Item::FunctionMacro)
    }

    fn read_assembly(&mut self, code: &str, breaks: bool) {
        let is_word = code
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_');
        if matches!(self.assembly, Assembly::Line | Assembly::Block(_)) && breaks {
            let last = self
                .items
                .iter()
                .rev()
                .find(|item| !matches!(item, Item::Comment(_)));
            let is_marked = code == "}"
                || last.is_some_and(|last| last.is(";") || last.is("{") || *last == Item::LineEnd);
            if !is_marked {
                self.items.push(Item::LineEnd);
            }
            if self.assembly == Assembly::Line {
                self.assembly = Assembly::None;
            }
        }
        self.assembly = match (self.assembly, code) {
            (Assembly::None, "asm" | "_asm" | "__asm" | "__asm__") if !self.directive.is_open => {
                Assembly::Keyword
            }
            (
                Assembly::Keyword,
                "volatile" | "__volatile" | "__volatile__" | "inline" | "__inline" | "__inline__"
                | "goto",
            ) => Assembly::Keyword,
            (Assembly::Keyword | Assembly::Line, "{") => Assembly::Block(1),
            (Assembly::Keyword, _) if is_word => Assembly::Line,
            (Assembly::Keyword, _) | (Assembly::Line | Assembly::Block(1), "}") => Assembly::None,
            (Assembly::Block(depth), "{") => Assembly::Block(depth + 1),
            (Assembly::Block(depth), "}") => Assembly::Block(depth - 1),
            (state, _) => state,
        };
    }

    fn push_text(&mut self, prefix: Cow<'a, str>, content: &str, suffix: &str) {
        let mut prefix = prefix;
        if self.items.last().is_some_and(|item| item.is("@")) {
            self.items.pop();
            prefix = format!("@{prefix}").into();
        }
        let is_pragma = matches!(
            self.items.as_slice(),
            [.., name, open, Item::Text(_)] if name.is("_Pragma") && open.is("(")
        );
        let last_piece = self.last_piece;
        self.last_piece = 0;
        let last_prefix = std::mem::replace(&mut self.last_prefix, prefix.clone());
        let text = if let Some(Item::Text(last)) = self.items.last_mut() {
            if last_prefix != prefix {
                last.content.push(BOUNDARY);
                last.content.push_str(&prefix);
                last.content.push(BOUNDARY);
            } else if is_pragma
                || escape_goes_on(last.content.get(last_piece..).unwrap_or_default(), content)
            {
                last.content.push(BOUNDARY);
            }
            self.last_piece = if content.is_empty() {
                last_piece
            } else {
                last.content.len()
            };
            last.content.push_str(content);
            last
        } else {
            self.items.push(Item::Text(Text {
                prefix,
                content: content.to_owned(),
            }));
            match self.items.last_mut() {
                Some(Item::Text(text)) => text,
                _ => return,
            }
        };
        if !suffix.is_empty() {
            text.content.push(BOUNDARY);
            text.content.push_str(suffix);
            text.content.push(BOUNDARY);
        }
    }

    fn join_wide_macros(&mut self) {
        let first_piece = std::mem::replace(&mut self.wide_piece, self.last_piece);
        let [
            ..,
            first_name,
            first_open,
            Item::Text(first),
            first_close,
            name,
            open,
            Item::Text(second),
            close,
        ] = self.items.as_mut_slice()
        else {
            return;
        };
        let is_call = |name: &Item<'_>, open: &Item<'_>, close: &Item<'_>| {
            name.is("_T") && open.is("(") && close.is(")")
        };
        if !is_call(first_name, first_open, first_close)
            || !is_call(name, open, close)
            || first.prefix != second.prefix
        {
            return;
        }
        if escape_goes_on(
            first.content.get(first_piece..).unwrap_or_default(),
            &second.content,
        ) {
            first.content.push(BOUNDARY);
        }
        self.wide_piece = if second.content.is_empty() {
            first_piece
        } else {
            first.content.len() + self.last_piece
        };
        first.content.push_str(&second.content);
        self.items.truncate(self.items.len() - 4);
    }

    fn closes_template(&self, count: usize) -> bool {
        let mut open = count;
        let mut nested = 0_usize;
        let nearby = self.items.len().saturating_sub(4096);
        let items = self.items.get(nearby..).unwrap_or_default();
        let mut end = items.len();
        while let Some((item, before)) = items.get(..end).and_then(<[_]>::split_last) {
            end = before.len();
            if *item == Item::DirectiveEnd {
                end = rewrites::start_of_directive(before).unwrap_or(0);
                continue;
            }
            match item.code() {
                Some(")" | "]" | "}") => nested += 1,
                Some("(" | "[" | "{") if nested > 0 => nested -= 1,
                Some("(" | "[" | "{") => return false,
                _ if nested > 0 => {}
                Some(";") => return false,
                Some(">") => open += 1,
                Some("<") if open == 1 => return true,
                Some("<") => open -= 1,
                _ => {}
            }
        }
        false
    }
}

impl Rules<'_> {
    fn reads_macros(&self) -> bool {
        self.style.insert_braces
            || self.style.remove_braces_llvm
            || self.style.qualifier_alignment != QualifierAlignmentStyle::Leave
            || trailing_commas_may_change(self.style)
    }

    fn namespace_name(&self, items: &[Item<'_>]) -> Option<Vec<String>> {
        let mut words = Vec::new();
        for item in items.iter().rev() {
            match item {
                Item::Code(code) if matches!(code.as_ref(), ";" | "{" | "}") => break,
                Item::Code(code)
                    if code == "namespace"
                        || self.style.namespace_macros.iter().any(|name| name == code) =>
                {
                    return Some(words);
                }
                Item::Code(code) => words.extend(name_parts(code).into_iter().map(str::to_owned)),
                Item::Text(text) => {
                    words.extend(name_parts(&text.content).into_iter().map(str::to_owned));
                }
                Item::Comment(_) => {}
                _ => break,
            }
        }
        None
    }

    fn is_label(&self, closing: &mut Closing, raw: &str, breaks: bool) -> bool {
        if !self.style.fix_namespace_comments {
            return false;
        }
        let name = closing.namespace.as_ref().map(Namespace::parts);
        let known = name.as_deref().unwrap_or_default();
        if breaks {
            let goes_on = std::mem::take(&mut closing.goes_on) && names_only(raw, known);
            closing.closes = false;
            return goes_on;
        }
        if !std::mem::take(&mut closing.closes)
            || !labels_only_a_namespace(raw, &self.style.namespace_macros, known)
        {
            return false;
        }
        let parts = name_parts(raw);
        if name.is_none()
            && !parts.contains(&"namespace")
            && !self
                .style
                .namespace_macros
                .iter()
                .any(|name| parts.contains(&name.as_str()))
        {
            return false;
        }
        closing.goes_on = !known.iter().all(|part| parts.contains(part));
        true
    }

    fn scan<'a>(&self, text: &'a str) -> Vec<Item<'a>> {
        let mut lexer = RawLexer::new(text, self.lang);
        lexer.set_comment_retention(true);
        let mut scan = Scan {
            items: vec_for(text.len() / 4),
            ..Scan::default()
        };
        let mut end = 0;
        let mut line_start = true;
        loop {
            let token = lexer.lex();
            let start = token.start as usize;
            let breaks = has_line_break(text.get(end..start).unwrap_or_default());
            if breaks || token.kind == Kind::Eof {
                scan.end_directive();
            }
            line_start |= breaks;
            if token.kind == Kind::Eof || is_spent() {
                return scan.items;
            }
            let touches = start == end;
            end = start + token.len as usize;
            let raw = text.get(start..end).unwrap_or_default();
            if token.kind == Kind::Comment {
                line_start |= raw.ends_with('\n');
                if !self.is_label(&mut scan.closing, raw, breaks) {
                    scan.closing = Closing::default();
                    scan.push_comment(raw);
                }
                continue;
            }
            if token.kind == Kind::Hash && line_start {
                line_start = false;
                scan.closing = Closing::default();
                if let Some((line, stop)) = self.import_line(text, end) {
                    end = stop;
                    let rest = text.get(stop..).unwrap_or_default();
                    let note = rest.split('\n').next().unwrap_or_default().trim();
                    let keeps_order = scan.keeps_the_order_of_includes();
                    let is_repeated = self.style.sort_includes.enabled
                        && !keeps_order
                        && matches!(scan.items.last(), Some(Item::Includes(..)))
                        && (note.starts_with("//") && !note.ends_with('\\')
                            || note.starts_with("/*")
                                && note.find("*/").is_some_and(|end| end + 2 == note.len()))
                        && line
                            .split_once(' ')
                            .is_some_and(|(_, name)| is_header(name))
                        && scan.noted.contains(&(line.clone(), note));
                    if is_repeated {
                        end += rest.find('\n').unwrap_or(rest.len());
                    }
                    if keeps_order || !matches!(scan.items.last(), Some(Item::Includes(..))) {
                        scan.noted.clear();
                        scan.items.push(Item::Includes(Vec::new(), String::new()));
                    }
                    scan.noted.insert((line.clone(), note));
                    if let Some(Item::Includes(lines, _)) = scan.items.last_mut() {
                        lines.push(line);
                    }
                    lexer.seek(end);
                    continue;
                }
                scan.start_directive();
                continue;
            }
            line_start = false;
            if token.kind == Kind::Less
                && scan.directive.is_open
                && let Some(length) = text.get(start..).and_then(path_in_angles)
                && (scan.starts_macro_body() || scan.has_a_file_argument(text, start, length))
            {
                end = start + length;
                scan.directive.words += 1;
                scan.items
                    .push(Item::new(text.get(start..end).unwrap_or_default()));
                lexer.seek(end);
                continue;
            }
            if text.get(start..).is_some_and(starts_a_trigraph) {
                end = start + 3;
                scan.items
                    .push(Item::new(text.get(start..end).unwrap_or_default()));
                lexer.seek(end);
                continue;
            }
            scan.read_assembly(raw, breaks);
            self.push_token(&mut scan, token, raw, touches);
        }
    }

    fn push_token<'a>(&self, scan: &mut Scan<'a>, token: RawToken, raw: &'a str, touches: bool) {
        let code = if is_raw_string(token.kind, raw) {
            Cow::Borrowed(raw)
        } else {
            without_escaped_newlines(raw)
        };
        if scan.directive.is_open {
            scan.read_directive_word(&code, token.kind, touches);
        }
        if token.kind != Kind::RBrace {
            scan.closed_names.clear();
        }
        match token.kind {
            Kind::LBrace => {
                let name = self.namespace_name(&scan.items);
                scan.namespaces.push(name);
                scan.closing = Closing::default();
            }
            Kind::RBrace => {
                let mut name = scan.namespaces.pop().flatten();
                if self.style.compact_namespaces {
                    if let Some(name) = &mut name {
                        scan.closed_names.extend(name.iter().cloned());
                        name.clone_from(&scan.closed_names);
                    } else {
                        scan.closed_names.clear();
                    }
                }
                scan.closing = Closing {
                    closes: true,
                    namespace: name.map(Namespace),
                    goes_on: false,
                };
            }
            Kind::Semi if scan.closing.closes => {}
            _ => scan.closing = Closing::default(),
        }
        scan.follow_brackets(token.kind);
        self.push(scan, token.kind, code);
    }

    fn import_line(&self, text: &str, at: usize) -> Option<(String, usize)> {
        let word_at = skip_blank(text, at);
        let word = text
            .get(word_at..)?
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()?;
        if !is_import(word) {
            return None;
        }
        let path_at = skip_blank(text, word_at + word.len());
        let path = text.get(path_at..)?;
        let line = path.split('\n').next()?;
        let length = match path.chars().next()? {
            '<' => path.find('>')? + 1,
            '"' => path.get(1..)?.find('"')? + 2,
            _ if self.style.sort_includes.enabled && line.contains(['<', '"']) => {
                let length = line.split(['/', ' ', '\t']).next()?.len();
                if length == 0 {
                    return None;
                }
                length
            }
            _ => return None,
        };
        let name = without_escaped_newlines(path.get(..length)?);
        if name.contains('\n') {
            return None;
        }
        Some((format!("{word} {name}"), path_at + length))
    }

    fn formatted_language(&self, items: &[Item<'_>], delimiter: &str) -> Option<LanguageKind> {
        let formats = &self.style.raw_string_formats;
        if formats.is_empty() {
            return None;
        }
        if let Some(format) = formats.iter().find(|format| {
            !delimiter.is_empty() && format.canonical_delimiter == delimiter
                || format.delimiters.iter().any(|known| known == delimiter)
        }) {
            return Some(format.language);
        }
        let mut nested = 0_usize;
        let mut before = items.iter().rev().filter_map(Item::code);
        while let Some(code) = before.next() {
            match code {
                ")" => nested += 1,
                "(" if nested > 0 => nested -= 1,
                "(" => {
                    let name = before.next()?;
                    return formats
                        .iter()
                        .find(|format| format.enclosing_functions.iter().any(|known| known == name))
                        .map(|format| format.language);
                }
                ";" | "{" | "}" if nested == 0 => return None,
                _ => {}
            }
        }
        None
    }

    fn push_string<'a>(&self, scan: &mut Scan<'a>, code: Cow<'a, str>) {
        let Some((prefix, rest)) = code.split_once('"') else {
            scan.items.push(Item::Code(code));
            return;
        };
        if prefix.ends_with('R') {
            let content = rest
                .split_once('(')
                .and_then(|(delimiter, rest)| Some((delimiter, rest.rsplit_once(')')?.0)))
                .and_then(|(delimiter, content)| {
                    Some((self.formatted_language(&scan.items, delimiter)?, content))
                });
            let item = match content {
                Some((LanguageKind::Cpp | LanguageKind::C, content)) => {
                    let inner =
                        rewrites::normalized(self.style, self.scan(content), &Names::default());
                    let inner: Vec<String> = inner.iter().map(serialized).collect();
                    Item::Code(format!("R\"({})\"", inner.join(" ")).into())
                }
                Some((_, content)) => Item::Code(
                    content
                        .chars()
                        .filter(|c| !c.is_whitespace() && *c != '#')
                        .collect::<String>()
                        .into(),
                ),
                None => Item::Code(code),
            };
            scan.items.push(item);
            return;
        }
        let (content, suffix) = rest.rsplit_once('"').unwrap_or((rest, ""));
        scan.push_text(Cow::Owned(prefix.to_owned()), content, suffix);
    }

    fn push<'a>(&self, scan: &mut Scan<'a>, kind: Kind, code: Cow<'a, str>) {
        if kind.is_string_literal() {
            self.push_string(scan, code);
            return;
        }
        if kind == Kind::NumericConstant
            && self.numbers
            && !(scan.directive.is_open && scan.directive.keeps_numbers)
        {
            let number = number_without_layout(&code);
            scan.items.push(Item::Code(number.into()));
            return;
        }
        if code.len() > 1
            && code.bytes().all(|byte| byte == b'>')
            && scan.closes_template(code.len())
        {
            scan.items
                .extend(std::iter::repeat_n(Item::new(">"), code.len()));
            return;
        }
        if kind == Kind::Unknown {
            scan.items.push(Item::Code(code.trim().to_owned().into()));
            return;
        }
        scan.items.push(Item::Code(code));
        if kind == Kind::RParen {
            scan.join_wide_macros();
        }
    }
}

#[must_use]
pub fn touches_only_comment_space(style: &FormatStyle, before: &str, after: &str) -> bool {
    let lang = LangOpts::new(style);
    let mut left = Pieces::new(before, lang);
    let mut right = Pieces::new(after, lang);
    loop {
        match (left.next(), right.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) if a.is_comment && b.is_comment => {
                if !a.text.split_whitespace().eq(b.text.split_whitespace())
                    || a.gap.matches('\n').count() != b.gap.matches('\n').count()
                {
                    return false;
                }
            }
            (Some(a), Some(b)) if a.is_comment == b.is_comment => {
                if a.text != b.text || a.gap != b.gap {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

struct Piece<'a> {
    gap: &'a str,
    text: &'a str,
    is_comment: bool,
}

struct Pieces<'a> {
    text: &'a str,
    lexer: RawLexer<'a>,
    end: usize,
    is_done: bool,
}

impl<'a> Pieces<'a> {
    fn new(text: &'a str, lang: LangOpts) -> Self {
        let mut lexer = RawLexer::new(text, lang);
        lexer.set_comment_retention(true);
        Self {
            text,
            lexer,
            end: 0,
            is_done: false,
        }
    }
}

impl<'a> Iterator for Pieces<'a> {
    type Item = Piece<'a>;

    fn next(&mut self) -> Option<Piece<'a>> {
        if self.is_done {
            return None;
        }
        let token = self.lexer.lex();
        let start = token.start as usize;
        let gap = self.text.get(self.end..start).unwrap_or_default();
        self.end = start + token.len as usize;
        self.is_done = token.kind == Kind::Eof;
        Some(Piece {
            gap,
            text: self.text.get(start..self.end).unwrap_or_default(),
            is_comment: token.kind == Kind::Comment,
        })
    }
}

fn trailing_commas_may_change(style: &FormatStyle) -> bool {
    style.enum_trailing_comma != EnumTrailingCommaStyle::Leave
}
