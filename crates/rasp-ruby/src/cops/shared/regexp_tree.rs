use std::iter;
use std::ops;

use crate::ast::Node;
use crate::kind::Kind;
use crate::source::Range;

static PROPERTIES: &str = include_str!("../../regexp_properties.txt");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Set,
    SetRange,
    Intersection,
    Posix,
    Escape,
    Literal,
    Other,
    Decoration,
    Alternation,
    Sequence,
    Conditional,
    Group,
    PassiveGroup,
    ImplicitGroup,
    OptionsSwitch,
}

impl Class {
    #[must_use]
    pub fn is_set(self) -> bool {
        matches!(self, Self::Set | Self::SetRange | Self::Intersection)
    }

    fn is_operation(self) -> bool {
        matches!(self, Self::Alternation | Self::Intersection)
    }

    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Posix | Self::Escape | Self::Literal | Self::Other | Self::Decoration
        )
    }

    #[must_use]
    pub fn is_passive_group(self) -> bool {
        matches!(self, Self::PassiveGroup | Self::ImplicitGroup)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    Item(Class),
    Literal,
    CodepointList,
    SetOpen,
    SetClose,
    SetNegate,
    SetRange,
    Intersection,
    GroupOpen(Class),
    GroupClose,
    Alternation,
    ConditionalOpen,
    Condition,
    Separator,
    ConditionalClose,
    Quantifier,
}

struct Lexeme {
    token: Token,
    text: ops::Range<usize>,
    start: usize,
}

#[derive(Clone)]
struct Suffix {
    text: ops::Range<usize>,
    start: usize,
}

struct Item {
    class: Class,
    text: ops::Range<usize>,
    start: usize,
    parent: usize,
    children: Vec<usize>,
    is_negative: bool,
    quantifier: Option<Suffix>,
}

pub struct RegexpTree {
    source: String,
    items: Vec<Item>,
}

#[derive(Clone, Copy)]
pub struct Expression<'t> {
    tree: &'t RegexpTree,
    id: usize,
    pub set_depth: usize,
}

#[derive(Clone, Copy)]
pub struct Quantifier<'t> {
    pub text: &'t str,
    pub start: usize,
}

impl Quantifier<'_> {
    #[must_use]
    pub fn is_greedy(self) -> bool {
        !self.text.chars().skip(1).any(|c| matches!(c, '?' | '+'))
    }

    #[must_use]
    pub fn bounds(self) -> (u64, Option<u64>) {
        match self.text {
            text if text.starts_with('?') => (0, Some(1)),
            text if text.starts_with('*') => (0, None),
            text if text.starts_with('+') => (1, None),
            text => {
                let body = text
                    .trim_start_matches('{')
                    .trim_end_matches(['}', '?', '+']);
                let (least, most) = body.split_once(',').unwrap_or((body, body));
                let number = |digits: &str| digits.parse().unwrap_or(u64::MAX);
                (
                    if least.is_empty() { 0 } else { number(least) },
                    (!most.is_empty()).then(|| number(most)),
                )
            }
        }
    }
}

impl RegexpTree {
    #[must_use]
    pub fn of(node: Node<'_>) -> Option<Self> {
        let options = node.last_child().node()?;
        let mut is_extended = false;
        for option in options.children().filter_map(|child| child.sym()) {
            match option {
                "x" => is_extended = true,
                "e" | "s" => return None,
                _ => {}
            }
        }
        let mut source = String::new();
        for child in node.child_nodes().filter(|child| !child.is(Kind::Regopt)) {
            if child.is(Kind::Begin) {
                source.extend(iter::repeat_n(' ', child.source().chars().count()));
            } else {
                source.push_str(child.source());
            }
        }
        Self::parse(source, is_extended)
    }

    #[must_use]
    pub fn parse(source: String, is_extended: bool) -> Option<Self> {
        let lexemes = split_quantified(&source, Scanner::new(&source, is_extended).scan()?);
        let mut parser = Parser::new();
        for lexeme in lexemes {
            parser.parse(lexeme)?;
        }
        Some(Self {
            source,
            items: parser.items,
        })
    }

    pub fn expressions(&self) -> impl Iterator<Item = Expression<'_>> {
        self.walk(Expression {
            tree: self,
            id: 0,
            set_depth: 0,
        })
    }

    fn char_count(&self, text: &ops::Range<usize>) -> usize {
        self.source[text.clone()].chars().count()
    }

    fn walk<'t>(&'t self, root: Expression<'t>) -> impl Iterator<Item = Expression<'t>> {
        let mut pending = vec![root];
        iter::from_fn(move || {
            let expression = pending.pop()?;
            let from = pending.len();
            pending.extend(expression.children());
            pending[from..].reverse();
            Some(expression)
        })
    }
}

impl<'t> Expression<'t> {
    fn item(self) -> &'t Item {
        &self.tree.items[self.id]
    }

    #[must_use]
    pub fn class(self) -> Class {
        self.item().class
    }

    #[must_use]
    pub fn start(self) -> usize {
        self.item().start
    }

    #[must_use]
    pub fn text(self) -> &'t str {
        &self.tree.source[self.item().text.clone()]
    }

    #[must_use]
    pub fn range(self, content: Range<'_>) -> Range<'_> {
        let begin = content.begin_pos() + self.start();
        content
            .src
            .range(begin, begin + self.text().chars().count())
    }

    #[must_use]
    pub fn quantifier(self) -> Option<Quantifier<'t>> {
        self.item().quantifier.as_ref().map(|suffix| Quantifier {
            text: &self.tree.source[suffix.text.clone()],
            start: suffix.start,
        })
    }

    #[must_use]
    pub fn is_negative(self) -> bool {
        self.item().is_negative
    }

    #[must_use]
    pub fn only_child(self) -> Option<Self> {
        let mut children = self.children();
        children.next().filter(|_| children.next().is_none())
    }

    #[must_use]
    pub fn is_misplaced(self) -> bool {
        let before = 0..self.item().text.start;
        self.start() != self.tree.char_count(&before)
    }

    #[must_use]
    pub fn decorations_before_quantifier(self) -> usize {
        let Some(quantifier) = self.quantifier() else {
            return 0;
        };
        let items = &self.tree.items;
        let mut id = self.id;
        while items[items[id].parent].class == Class::ImplicitGroup {
            id = items[id].parent;
        }
        items[items[id].parent]
            .children
            .iter()
            .skip_while(|&&sibling| sibling != id)
            .skip(1)
            .map(|&sibling| &items[sibling])
            .take_while(|item| item.class == Class::Decoration && item.start < quantifier.start)
            .map(|item| self.tree.char_count(&item.text))
            .sum()
    }

    #[must_use]
    pub fn is_same(self, other: Self) -> bool {
        self.id == other.id
    }

    #[must_use]
    pub fn is_free_space(self) -> bool {
        self.class() == Class::Decoration && !self.text().starts_with("(?#")
    }

    pub fn children(self) -> impl Iterator<Item = Self> + use<'t> {
        let set_depth = self.set_depth + usize::from(self.class().is_set());
        self.item().children.iter().map(move |&id| Self {
            tree: self.tree,
            id,
            set_depth,
        })
    }

    pub fn descendants(self) -> impl Iterator<Item = Self> + use<'t> {
        self.tree.walk(self).skip(1)
    }
}

fn split_quantified(source: &str, scanned: Vec<Lexeme>) -> Vec<Lexeme> {
    let mut lexemes: Vec<Lexeme> = Vec::with_capacity(scanned.len());
    let mut shift = 0;
    for mut lexeme in scanned {
        if lexeme.token == Token::Quantifier
            && let Some(last) = lexemes.last_mut()
            && let Some((head, tail)) = quantified_tail(source, last)
        {
            let start = last.start + source[last.text.start..head].chars().count();
            let is_list = last.token == Token::CodepointList;
            let second = Lexeme {
                token: last.token,
                text: if is_list { last.text.clone() } else { tail },
                start: start + usize::from(is_list),
            };
            if is_list {
                shift += 3;
            } else {
                last.text.end = head;
            }
            lexemes.push(second);
        }
        lexeme.start += shift;
        lexemes.push(lexeme);
    }
    lexemes
}

fn quantified_tail(source: &str, last: &Lexeme) -> Option<(usize, ops::Range<usize>)> {
    let text = &source[last.text.clone()];
    let at = match last.token {
        Token::Literal => text.char_indices().next_back()?.0,
        Token::CodepointList => text.rfind(' ')?,
        _ => return None,
    };
    let head = last.text.start + at;
    (at > 0).then_some((head, head..last.text.end))
}

struct Scanner<'s> {
    source: &'s str,
    at: usize,
    start: usize,
    literal: Option<usize>,
    lexemes: Vec<Lexeme>,
    is_extended: bool,
    spacing: Vec<(bool, i32)>,
    set_depth: usize,
    group_depth: i32,
    conditionals: Vec<i32>,
    captures: i64,
    named_captures: i64,
}

fn count(text: &str, matches: impl Fn(u8) -> bool) -> usize {
    text.bytes().take_while(|&byte| matches(byte)).count()
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b'\t'..=b'\r' | b' ')
}

fn is_nonprint(byte: u8) -> bool {
    matches!(byte, 0x01..=0x1f | 0x7f)
}

fn digits(text: &str) -> usize {
    count(text, |byte| byte.is_ascii_digit())
}

fn octal(text: &str) -> usize {
    count(text, |byte| matches!(byte, b'0'..=b'7')).min(3)
}

fn is_nonzero_number(text: &str) -> bool {
    digits(text) == text.len() && text.contains(|c| c != '0')
}

fn quoted_name(text: &str, allows_numbers: bool) -> Option<&str> {
    let (closing, forbidden) = match text.bytes().next()? {
        b'<' => ('>', "!=-0123456789"),
        b'\'' => ('\'', "-0123456789"),
        _ => return None,
    };
    let (name, _) = text[1..].split_once(closing)?;
    let is_number = || {
        let unsigned = name.strip_prefix('-').unwrap_or(name);
        let level = &unsigned[digits(unsigned)..];
        digits(unsigned) > 0
            && (level.is_empty()
                || level
                    .strip_prefix(['+', '-'])
                    .is_some_and(|level| !level.is_empty() && digits(level) == level.len()))
    };
    (!name.starts_with(|c| forbidden.contains(c)) || (allows_numbers && is_number()))
        .then_some(name)
}

fn quantifier(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if matches!(bytes.first()?, b'?' | b'*' | b'+') {
        return Some(1 + usize::from(matches!(bytes.get(1), Some(b'?' | b'+'))));
    }
    let body = text.strip_prefix('{')?.split_once('}')?.0;
    let length = body.len() + 2;
    let (least, most) = body.split_once(',').unwrap_or((body, ""));
    if digits(least) != least.len()
        || digits(most) != most.len()
        || body.len() == body.matches(',').count()
    {
        return None;
    }
    let is_reluctant = body.contains(',') && bytes.get(length) == Some(&b'?');
    Some(length + usize::from(is_reluctant))
}

fn codepoints(text: &str) -> Option<(Token, usize)> {
    let is_hex = |part: &str, least: usize| {
        (least..=6).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_hexdigit())
    };
    if let Some(list) = text.strip_prefix("u{") {
        let (list, _) = list.split_once('}')?;
        return list
            .split(|c: char| u8::try_from(c).is_ok_and(is_space))
            .all(|part| is_hex(part, 1))
            .then_some((Token::CodepointList, list.len() + 3));
    }
    is_hex(text.get(1..5)?, 4).then_some((Token::Item(Class::Escape), 5))
}

fn control(text: &str, prefix: usize, nested: &[&str]) -> Option<usize> {
    let mut at = prefix;
    let rest = &text[at..];
    if let Some(inner) = nested.iter().find(|inner| rest.starts_with(**inner)) {
        at += inner.len();
    } else if nested.iter().any(|inner| inner.starts_with(rest)) {
        return None;
    }
    if text[at..].starts_with('\\') {
        at += 1;
    }
    text[at..].chars().next().filter(char::is_ascii)?;
    Some(at + 1)
}

fn property(text: &str) -> Option<(Class, usize)> {
    let Some(rest) = text[1..].strip_prefix('{') else {
        return Some((Class::Escape, 1));
    };
    let caret = usize::from(rest.starts_with('^'));
    let name = &rest[caret..];
    let length = count(name, |byte| {
        byte.is_ascii_alphanumeric() || is_space(byte) || b"_-.=".contains(&byte)
    });
    let next = name[length..].chars().next()?;
    if length == 0 || next != '}' {
        return Some((Class::Escape, 1));
    }
    let name: String = name[..length]
        .chars()
        .filter(|&c| !c.is_ascii_whitespace() && !matches!(c, '\x0b' | '_' | '-'))
        .map(|c| c.to_ascii_lowercase())
        .collect();
    PROPERTIES
        .lines()
        .any(|property| property == name)
        .then_some((Class::Other, caret + length + 3))
}

impl<'s> Scanner<'s> {
    fn new(source: &'s str, is_extended: bool) -> Self {
        Self {
            source,
            at: 0,
            start: 0,
            literal: None,
            lexemes: Vec::new(),
            is_extended,
            spacing: vec![(is_extended, 0)],
            set_depth: 0,
            group_depth: 0,
            conditionals: Vec::new(),
            captures: 0,
            named_captures: 0,
        }
    }

    fn scan(mut self) -> Option<Vec<Lexeme>> {
        while self.at < self.source.len() {
            if self.set_depth > 0 {
                self.scan_set()?;
            } else {
                self.scan_main()?;
            }
        }
        self.flush();
        (self.group_depth <= 0 && self.set_depth == 0).then_some(self.lexemes)
    }

    fn rest(&self) -> &'s str {
        &self.source[self.at..]
    }

    fn flush(&mut self) {
        if let Some(begin) = self.literal.take() {
            self.push(Token::Literal, begin..self.at);
        }
    }

    fn push(&mut self, token: Token, text: ops::Range<usize>) {
        let start = self.start;
        self.start += self.source[text.clone()].chars().count();
        self.lexemes.push(Lexeme { token, text, start });
    }

    fn emit(&mut self, token: Token, length: usize) {
        self.flush();
        self.push(token, self.at..self.at + length);
        self.at += length;
    }

    fn append(&mut self, length: usize) {
        self.literal.get_or_insert(self.at);
        self.at += length;
    }

    fn scan_set(&mut self) -> Option<()> {
        let rest = self.rest();
        let last = self.lexemes.last()?.token;
        let first = rest.chars().next()?;
        match first {
            ']' => {
                self.set_depth -= 1;
                self.emit(Token::SetClose, 1);
            }
            '-' => {
                let is_plain = rest.starts_with("-]")
                    || rest.starts_with("-&&")
                    || matches!(
                        last,
                        Token::SetOpen
                            | Token::SetClose
                            | Token::SetNegate
                            | Token::SetRange
                            | Token::Intersection
                    );
                let token = if is_plain {
                    Token::Literal
                } else {
                    Token::SetRange
                };
                self.emit(token, 1);
            }
            '^' if last == Token::SetOpen => self.emit(Token::SetNegate, 1),
            '&' if rest.starts_with("&&") => self.emit(Token::Intersection, 2),
            '\\' => self.scan_set_escape()?,
            '[' => self.scan_set_open()?,
            _ => self.emit(Token::Literal, first.len_utf8()),
        }
        Some(())
    }

    fn scan_set_open(&mut self) -> Option<()> {
        if let Some(body) = self.rest().strip_prefix("[:") {
            let length = body.find(['[', ']'])?;
            if let Some(name) = body[..length].strip_suffix(':')
                && body[length..].starts_with(']')
            {
                let is_known = matches!(
                    name.strip_prefix('^').unwrap_or(name),
                    "alnum"
                        | "alpha"
                        | "ascii"
                        | "blank"
                        | "cntrl"
                        | "digit"
                        | "graph"
                        | "lower"
                        | "print"
                        | "punct"
                        | "space"
                        | "upper"
                        | "word"
                        | "xdigit"
                );
                if is_known {
                    self.emit(Token::Item(Class::Posix), length + 3);
                }
                return is_known.then_some(());
            }
        }
        self.set_depth += 1;
        self.emit(Token::SetOpen, 1);
        Some(())
    }

    fn scan_set_escape(&mut self) -> Option<()> {
        let rest = &self.rest()[1..];
        match rest.chars().next()? {
            '0'..='7' => {
                self.emit(Token::Item(Class::Escape), octal(rest) + 1);
                Some(())
            }
            'p' | 'P' | 'C' | 'M' | 'c' | 'u' | 'x' | 'd' | 'D' | 'h' | 'H' | 's' | 'S' | 'w'
            | 'W' => self.scan_escape(),
            other => {
                self.emit(Token::Item(Class::Escape), other.len_utf8() + 1);
                Some(())
            }
        }
    }

    fn scan_escape(&mut self) -> Option<()> {
        let rest = &self.rest()[1..];
        let escape = Token::Item(Class::Escape);
        let Some(first) = rest.chars().next() else {
            self.flush();
            self.at += 1;
            return Some(());
        };
        let (token, length) = match first {
            '1'..='9' => return self.scan_number(),
            '0' => (escape, octal(rest)),
            'u' => codepoints(rest)?,
            'x' => {
                let length = count(&rest[1..], |byte| byte.is_ascii_hexdigit()).min(2);
                (length > 0).then_some((escape, length + 1))?
            }
            'c' => (escape, self.control(rest, 1, &["\\M-"])?),
            'C' if rest.starts_with("C-") => (escape, self.control(rest, 2, &["\\M-"])?),
            'M' if rest.starts_with("M-") => (escape, self.control(rest, 2, &["\\c", "\\C-"])?),
            'C' | 'M' => return None,
            'p' | 'P' => {
                let (class, length) = property(rest)?;
                (Token::Item(class), length)
            }
            'd' | 'D' | 'h' | 'H' | 's' | 'S' | 'w' | 'W' | 'R' | 'X' => {
                (Token::Item(Class::Other), 1)
            }
            _ => (escape, first.len_utf8()),
        };
        self.emit(token, length + 1);
        Some(())
    }

    fn control(&self, text: &str, prefix: usize, nested: &[&str]) -> Option<usize> {
        control(text, prefix, nested)
            .filter(|_| self.source.as_bytes().last().is_some_and(u8::is_ascii))
    }

    fn scan_number(&mut self) -> Option<()> {
        let rest = &self.rest()[1..];
        let number = &rest[..digits(rest)];
        let is_reference = number.len() == 1
            || number
                .parse::<i64>()
                .is_ok_and(|number| number <= self.captures);
        if is_reference {
            self.emit(Token::Item(Class::Other), number.len() + 1);
        } else if number.bytes().all(|byte| byte < b'8') {
            self.emit(Token::Item(Class::Escape), number.len() + 1);
        } else {
            self.emit(Token::Item(Class::Escape), 2);
            self.emit(Token::Literal, number.len() - 1);
        }
        Some(())
    }

    fn scan_main(&mut self) -> Option<()> {
        let rest = self.rest();
        let first = rest.chars().next()?;
        match first {
            '\0' => return None,
            '.' | '^' | '$' => self.emit(Token::Item(Class::Other), 1),
            '|' => {
                let is_separator = self.conditionals.last() == Some(&self.group_depth);
                let token = if is_separator {
                    Token::Separator
                } else {
                    Token::Alternation
                };
                self.emit(token, 1);
            }
            '[' => {
                self.set_depth += 1;
                self.emit(Token::SetOpen, 1);
            }
            '(' => self.scan_group()?,
            ')' => self.scan_group_close()?,
            '\\' => self.scan_main_escape()?,
            '?' | '*' | '+' | '{' => match quantifier(rest) {
                Some(length) => self.emit(Token::Quantifier, length),
                None => self.append(1),
            },
            '#' if self.is_extended => {
                let length = rest.find('\n').map_or(rest.len(), |at| at + 1);
                self.emit(Token::Item(Class::Decoration), length);
            }
            _ if self.is_extended => {
                let spaces = count(rest, is_space);
                let nonprint = count(rest, is_nonprint);
                if nonprint > spaces {
                    self.append(nonprint);
                } else if spaces > 0 {
                    self.emit(Token::Item(Class::Decoration), spaces);
                } else {
                    self.append(first.len_utf8());
                }
            }
            _ => self.append(first.len_utf8()),
        }
        Some(())
    }

    fn scan_main_escape(&mut self) -> Option<()> {
        let rest = &self.rest()[1..];
        match rest.chars().next() {
            Some('A' | 'b' | 'B' | 'z' | 'Z' | 'G' | 'K') => {
                self.emit(Token::Item(Class::Other), 2);
            }
            Some(kind @ ('k' | 'g')) => {
                let Some(name) = quoted_name(&rest[1..], true) else {
                    return self.scan_escape();
                };
                if !self.is_reference(kind == 'g', name) {
                    return None;
                }
                self.emit(Token::Item(Class::Other), name.len() + 4);
            }
            _ => return self.scan_escape(),
        }
        Some(())
    }

    fn is_reference(&self, is_call: bool, name: &str) -> bool {
        let Some(first) = name.chars().next() else {
            return false;
        };
        let rest = &name[first.len_utf8()..];
        let is_reachable = |number: &str, is_backwards: bool| {
            is_nonzero_number(number)
                && (!is_backwards
                    || number
                        .parse()
                        .is_ok_and(|number: i64| number <= self.captures + self.named_captures))
        };
        if is_call {
            return match first {
                '+' | '-' => is_reachable(&rest[..digits(rest)], first == '-'),
                '0'..='9' => name == "0" || is_nonzero_number(name),
                _ => !rest.contains('\n'),
            };
        }
        if first == '-' || first.is_ascii_digit() {
            let unsigned = name.strip_prefix('-').unwrap_or(name);
            return is_reachable(&unsigned[..digits(unsigned)], first == '-');
        }
        let level = rest.trim_end_matches(|c: char| c.is_ascii_digit());
        !rest.contains(['+', '-'])
            || (level.len() < rest.len() && level.ends_with(['+', '-']) && !rest.contains('\n'))
    }

    fn scan_group(&mut self) -> Option<()> {
        let rest = &self.rest()[1..];
        self.group_depth += 1;
        let group = Token::GroupOpen(Class::Group);
        if !rest.starts_with('?') {
            self.captures += 1;
            self.emit(group, 1);
            return Some(());
        }
        if rest.starts_with("?(") {
            return self.scan_condition();
        }
        if rest.starts_with("?#") {
            self.group_depth -= 1;
            let length = rest.find(')')? + 2;
            self.emit(Token::Item(Class::Decoration), length);
            return Some(());
        }
        if rest.starts_with("?<=") || rest.starts_with("?<!") {
            self.emit(group, 4);
        } else if rest.starts_with("?:") {
            self.emit(Token::GroupOpen(Class::PassiveGroup), 3);
        } else if rest[1..].starts_with(['>', '~', '=', '!']) {
            self.emit(group, 3);
        } else if rest[1..].starts_with(['<', '\'']) {
            let name = quoted_name(&rest[1..], false).filter(|name| !name.is_empty())?;
            self.named_captures += 1;
            self.emit(group, name.len() + 4);
        } else {
            self.scan_options(&rest[1..])?;
        }
        Some(())
    }

    fn scan_options(&mut self, text: &str) -> Option<()> {
        let length = text
            .find(['!', '#', '\'', '(', ')', ':', '<', '=', '>', '~'])
            .unwrap_or(text.len());
        let flags = &text[..length];
        let (enabled, disabled) = flags.split_once('-').unwrap_or((flags, ""));
        if flags.is_empty()
            || enabled.contains(|c| !"mixdau".contains(c))
            || disabled.contains(|c| !"mix-".contains(c))
        {
            return None;
        }
        if enabled.contains('x') {
            self.is_extended = true;
        }
        if disabled
            .rsplit('-')
            .next()
            .is_some_and(|last| last.contains('x'))
        {
            self.is_extended = false;
        }
        if text[length..].starts_with(':') {
            self.spacing.push((self.is_extended, self.group_depth));
            self.emit(Token::GroupOpen(Class::Group), length + 3);
        } else {
            self.spacing.last_mut()?.0 = self.is_extended;
            self.emit(Token::GroupOpen(Class::OptionsSwitch), length + 2);
        }
        Some(())
    }

    fn scan_condition(&mut self) -> Option<()> {
        self.conditionals.push(self.group_depth);
        self.emit(Token::ConditionalOpen, 2);
        let condition = |text: &str| {
            let length = quoted_name(text, false).map_or_else(
                || {
                    let sign = usize::from(text.starts_with('-'));
                    let length = digits(&text[sign..]);
                    (length > 0).then_some(sign + length)
                },
                |name| Some(name.len() + 2),
            )?;
            text[length..].starts_with(')').then_some(length)
        };
        let mut length = 1;
        while let Some(reference) = condition(&self.rest()[length..]) {
            if self.rest()[length..length + reference]
                .bytes()
                .all(|byte| byte == b'0')
            {
                return None;
            }
            length += reference + 1;
        }
        if length == 1 {
            return None;
        }
        self.emit(Token::Condition, length);
        Some(())
    }

    fn scan_group_close(&mut self) -> Option<()> {
        self.group_depth -= 1;
        let closed = self.group_depth + 1;
        if self.conditionals.last() == Some(&closed) {
            self.conditionals.pop();
            self.emit(Token::ConditionalClose, 1);
            return Some(());
        }
        if self.group_depth < 0 {
            return None;
        }
        if self.spacing.len() > 1 && self.spacing.last()?.1 == closed {
            self.spacing.pop();
            self.is_extended = self.spacing.last()?.0;
        }
        self.emit(Token::GroupClose, 1);
        Some(())
    }
}

struct Parser {
    items: Vec<Item>,
    node: usize,
    nesting: Vec<usize>,
    conditionals: Vec<usize>,
}

impl Parser {
    fn new() -> Self {
        let mut parser = Self {
            items: Vec::new(),
            node: 0,
            nesting: vec![0],
            conditionals: Vec::new(),
        };
        parser.create(Class::Group, 0..0, 0);
        parser
    }

    fn create(&mut self, class: Class, text: ops::Range<usize>, start: usize) -> usize {
        self.items.push(Item {
            class,
            text,
            start,
            parent: 0,
            children: Vec::new(),
            is_negative: false,
            quantifier: None,
        });
        self.items.len() - 1
    }

    fn adopt(&mut self, parent: usize, child: usize) {
        self.items[child].parent = parent;
        self.items[parent].children.push(child);
    }

    fn class(&self, id: usize) -> Class {
        self.items[id].class
    }

    fn last_child(&self, id: usize) -> Option<usize> {
        self.items[id].children.last().copied()
    }

    fn add(&mut self, child: usize) -> Option<()> {
        let class = self.class(self.node);
        let parent = if class.is_operation() || class == Class::Conditional {
            self.last_child(self.node)?
        } else {
            self.node
        };
        self.adopt(parent, child);
        Some(())
    }

    fn nest(&mut self, id: usize) -> Option<()> {
        self.nesting.push(id);
        self.add(id)?;
        self.node = id;
        Some(())
    }

    fn add_sequence(&mut self, parent: usize) -> usize {
        let sequence = self.create(Class::Sequence, 0..0, 0);
        self.adopt(parent, sequence);
        sequence
    }

    fn decrease_nesting(&mut self) -> Option<usize> {
        while self.class(*self.nesting.last()?).is_operation() {
            self.nesting.pop();
        }
        let closed = self.nesting.pop()?;
        self.node = *self.nesting.last()?;
        if let Some(last) = self.last_child(self.node)
            && self.class(last).is_operation()
        {
            self.node = last;
        }
        Some(closed)
    }

    fn operation(&mut self, class: Class, lexeme: Lexeme) -> Option<()> {
        if self.class(self.node) != class {
            let operation = self.create(class, lexeme.text, lexeme.start);
            let sequence = self.add_sequence(operation);
            for child in std::mem::take(&mut self.items[self.node].children) {
                self.adopt(sequence, child);
            }
            self.nest(operation)?;
        }
        self.add_sequence(self.node);
        Some(())
    }

    fn branch(&mut self) -> Option<usize> {
        let conditional = *self.conditionals.last()?;
        let branches = self.items[conditional]
            .children
            .iter()
            .filter(|&&child| self.class(child) == Class::Sequence)
            .count();
        (branches < 2).then(|| self.add_sequence(conditional))
    }

    fn quantify(&mut self, suffix: Suffix) -> Option<()> {
        let mut target = self.node;
        loop {
            target = *self.items[target]
                .children
                .iter()
                .rev()
                .find(|&&child| self.class(child) != Class::Decoration)?;
            if self.class(target) != Class::Sequence {
                break;
            }
        }
        if self.class(target) == Class::OptionsSwitch {
            return None;
        }
        if self.items[target].quantifier.is_some() {
            let parent = self.items[target].parent;
            let group = self.create(Class::ImplicitGroup, 0..0, self.items[target].start);
            self.items[group].parent = parent;
            for child in &mut self.items[parent].children {
                if *child == target {
                    *child = group;
                }
            }
            self.adopt(group, target);
            target = group;
        }
        self.items[target].quantifier = Some(suffix);
        Some(())
    }

    fn set_range(&mut self, lexeme: Lexeme) -> Option<()> {
        let range = self.create(Class::SetRange, lexeme.text, lexeme.start);
        let scope = self
            .last_child(self.node)
            .filter(|&last| self.class(last) == Class::Sequence)
            .unwrap_or(self.node);
        let first = self.items[scope].children.pop()?;
        self.items[range].start = self.items[first].start;
        self.items[range].text.start = self.items[first].text.start;
        self.adopt(range, first);
        self.nest(range)
    }

    fn parse(&mut self, lexeme: Lexeme) -> Option<()> {
        match lexeme.token {
            Token::Item(class) => {
                let item = self.create(class, lexeme.text, lexeme.start);
                self.add(item)?;
            }
            Token::Literal => {
                let item = self.create(Class::Literal, lexeme.text, lexeme.start);
                self.add(item)?;
            }
            Token::CodepointList => {
                let item = self.create(Class::Escape, lexeme.text, lexeme.start);
                self.add(item)?;
            }
            Token::SetOpen => {
                let set = self.create(Class::Set, lexeme.text, lexeme.start);
                self.nest(set)?;
            }
            Token::GroupOpen(class) => {
                let group = self.create(class, lexeme.text, lexeme.start);
                self.nest(group)?;
            }
            Token::SetClose => {
                let set = self.decrease_nesting()?;
                self.items[set].text.end = lexeme.text.end;
            }
            Token::GroupClose => {
                self.decrease_nesting()?;
            }
            Token::SetNegate => self.items[self.node].is_negative = true,
            Token::SetRange => self.set_range(lexeme)?,
            Token::Intersection => self.operation(Class::Intersection, lexeme)?,
            Token::Alternation => self.operation(Class::Alternation, lexeme)?,
            Token::ConditionalOpen => {
                let conditional = self.create(Class::Conditional, lexeme.text, lexeme.start);
                self.conditionals.push(conditional);
                self.nest(conditional)?;
            }
            Token::Condition => {
                let condition = self.create(Class::Other, lexeme.text, lexeme.start);
                self.adopt(*self.conditionals.last()?, condition);
                self.branch()?;
            }
            Token::Separator => self.node = self.branch()?,
            Token::ConditionalClose => {
                self.conditionals.pop();
                self.decrease_nesting()?;
                self.node = match self.conditionals.last() {
                    Some(&conditional) => conditional,
                    None => *self.nesting.last()?,
                };
            }
            Token::Quantifier => self.quantify(Suffix {
                text: lexeme.text,
                start: lexeme.start,
            })?,
        }
        if self.class(self.node) == Class::SetRange
            && let [_, last] = *self.items[self.node].children
        {
            self.items[self.node].text.end = self.items[last].text.end;
            self.decrease_nesting()?;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Class, RegexpTree};

    fn found(source: &str, is_extended: bool, class: Class) -> Option<Vec<(usize, usize, String)>> {
        let tree = RegexpTree::parse(source.to_owned(), is_extended)?;
        Some(
            tree.expressions()
                .filter(|expression| expression.class() == class)
                .map(|expression| {
                    let text = expression.text().to_owned();
                    (expression.start(), expression.set_depth, text)
                })
                .collect(),
        )
    }

    fn assert_found(source: &str, class: Class, expected: &[(usize, usize, &str)]) {
        let expected = expected
            .iter()
            .map(|&(start, depth, text)| (start, depth, text.to_owned()))
            .collect();
        assert_eq!(found(source, false, class), Some(expected), "{source}");
    }

    #[test]
    fn finds_sets_and_escapes() {
        assert_found("é[a][^b]", Class::Set, &[(1, 0, "[a]"), (4, 0, "[^b]")]);
        assert_found(r"\@[\-a]", Class::Escape, &[(0, 0, r"\@"), (3, 1, r"\-")]);
        assert_found(r"(a)\1\12", Class::Escape, &[(5, 0, r"\12")]);
        assert_found("()(?(1)a|[b])", Class::Set, &[(9, 0, "[b]")]);
        assert_found(
            "[a-z&&[b]]",
            Class::Set,
            &[(0, 0, "[a-z&&[b]]"), (6, 2, "[b]")],
        );
        assert_found("[xa-z]", Class::SetRange, &[(2, 1, "a-z")]);
    }

    #[test]
    fn moves_the_places_after_a_split_codepoint_list() {
        assert_found(r"\u{61 62}+[a]", Class::Set, &[(13, 0, "[a]")]);
        assert_found(r"\u{61 62}[a]", Class::Set, &[(9, 0, "[a]")]);
    }

    #[test]
    fn counts_the_decorations_before_a_quantifier() {
        let tree = RegexpTree::parse("[a] (?#b)+".to_owned(), true).unwrap();
        let set = tree
            .expressions()
            .find(|expression| expression.class() == Class::Set)
            .unwrap();
        assert_eq!(set.decorations_before_quantifier(), 6);
    }

    #[test]
    fn reads_quantifiers() {
        let quantifier = |source: &str| {
            let tree = RegexpTree::parse(source.to_owned(), false).unwrap();
            let expression = tree.expressions().nth(1).unwrap();
            let quantifier = expression.quantifier().unwrap();
            (
                quantifier.start,
                quantifier.is_greedy(),
                quantifier.bounds(),
            )
        };
        assert_eq!(quantifier("a+"), (1, true, (1, None)));
        assert_eq!(quantifier("[ab]*?"), (4, false, (0, None)));
        assert_eq!(quantifier("(?:a)?"), (5, true, (0, Some(1))));
        assert_eq!(quantifier("a{,3}"), (1, true, (0, Some(3))));
        assert_eq!(quantifier("a{2}"), (1, true, (2, Some(2))));
    }

    #[test]
    fn rejects_unknown_syntax() {
        for source in [
            "(a",
            "[a",
            ")",
            "+",
            r"\u12",
            r"\xg",
            r"\p{foo}",
            r"\k<a-b>",
            r"\k<-1>",
            "(?z)",
            "[[:foo:]]",
            "(?(<1>)a)",
            "a|*",
            "(?i)+",
        ] {
            assert!(found(source, false, Class::Set).is_none(), "{source}");
        }
    }
}
