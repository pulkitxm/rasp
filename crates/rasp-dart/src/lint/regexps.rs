use std::collections::HashSet;

use super::Linter;
use super::libraries::Answer;
use super::scope::Declaration;
use crate::Result;
use crate::ast::{Node, NodeId};

const RULE: &str = "valid_regexps";
const REGEXP: &str = "RegExp";
const LAST_CODE_POINT: u32 = 0x0010_FFFF;
const PROPERTIES: &str = "Alphabetic Emoji Emoji_Presentation Extended_Pictographic L Letter Ll Lowercase Lu M Mark N Nd Number P Punctuation S Script=Arabic Script=Cyrillic Script=Greek Script=Han Script=Hangul Script=Hiragana Script=Katakana Script=Latin Script=Thai Symbol Uppercase White_Space Z Zs";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    Invalid,
    Undecided,
}

use Problem::{Invalid, Undecided};

type Checked<T = ()> = std::result::Result<T, Problem>;

#[derive(Clone, Copy)]
enum Group {
    Plain,
    Ahead,
    Behind,
}

struct Pattern {
    units: Vec<u32>,
    at: usize,
    is_unicode: bool,
    captures: u32,
    names: HashSet<Vec<u32>>,
}

fn is(unit: Option<u32>, c: char) -> bool {
    unit == Some(c.into())
}

fn letter(unit: Option<u32>) -> Option<char> {
    unit.and_then(char::from_u32)
}

const fn valid(is_valid: bool) -> Checked {
    if is_valid { Ok(()) } else { Err(Invalid) }
}

impl Pattern {
    fn new(source: &str, is_unicode: bool) -> Self {
        let units = if is_unicode {
            source.chars().map(u32::from).collect()
        } else {
            source.encode_utf16().map(u32::from).collect()
        };
        Self {
            units,
            at: 0,
            is_unicode,
            captures: 0,
            names: HashSet::new(),
        }
    }

    fn peek(&self, ahead: usize) -> Option<u32> {
        self.units.get(self.at + ahead).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        let found = is(self.peek(0), c);
        self.at += usize::from(found);
        found
    }

    fn starts_with(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(ahead, c)| is(self.peek(ahead), c))
    }

    fn count_groups(&mut self) -> Checked {
        let mut in_class = false;
        while let Some(unit) = self.peek(0) {
            self.at += 1;
            match char::from_u32(unit) {
                Some('\\') => self.at += 1,
                Some('[') => in_class = true,
                Some(']') => in_class = false,
                Some('(') if !in_class => {
                    if !is(self.peek(0), '?') {
                        self.captures += 1;
                    } else if self.starts_with("?<")
                        && !self.starts_with("?<=")
                        && !self.starts_with("?<!")
                    {
                        self.at += 2;
                        self.captures += 1;
                        let name = self.name()?;
                        if !self.names.insert(name) {
                            return Err(Undecided);
                        }
                    }
                }
                _ => {}
            }
        }
        self.at = 0;
        Ok(())
    }

    fn name(&mut self) -> Checked<Vec<u32>> {
        let mut name = Vec::new();
        while let Some(unit) = self.peek(0) {
            self.at += 1;
            match char::from_u32(unit) {
                Some('>') if !name.is_empty() => return Ok(name),
                Some(c) if c == '_' || c == '$' || c.is_ascii_alphabetic() => name.push(unit),
                Some(c) if c.is_ascii_digit() && !name.is_empty() => name.push(unit),
                Some(c) if c.is_ascii() && c != '\\' => return Err(Invalid),
                _ => return Err(Undecided),
            }
        }
        Err(Invalid)
    }

    fn check(mut self) -> Checked {
        self.count_groups()?;
        let mut groups = Vec::new();
        while let Some(unit) = self.peek(0) {
            self.at += 1;
            let can_repeat = match char::from_u32(unit) {
                Some('^' | '$' | '|') => false,
                Some('(') => {
                    groups.push(self.group()?);
                    false
                }
                Some(')') => match groups.pop().ok_or(Invalid)? {
                    Group::Plain => true,
                    Group::Ahead => !self.is_unicode,
                    Group::Behind => false,
                },
                Some('*' | '+' | '?') => return Err(Invalid),
                Some('{') => {
                    self.at -= 1;
                    valid(!self.is_unicode && self.interval()?.is_none())?;
                    self.at += 1;
                    true
                }
                Some('}' | ']') => {
                    valid(!self.is_unicode)?;
                    true
                }
                Some('[') => {
                    self.class()?;
                    true
                }
                Some('\\') => self.escape()?,
                _ => true,
            };
            if can_repeat {
                self.quantifier()?;
            }
        }
        valid(groups.is_empty())
    }

    fn group(&mut self) -> Checked<Group> {
        if !is(self.peek(0), '?') {
            return Ok(Group::Plain);
        }
        for (start, group) in [
            ("?:", Group::Plain),
            ("?=", Group::Ahead),
            ("?!", Group::Ahead),
            ("?<=", Group::Behind),
            ("?<!", Group::Behind),
        ] {
            if self.starts_with(start) {
                self.at += start.len();
                return Ok(group);
            }
        }
        if self.starts_with("?<") {
            self.at += 2;
            _ = self.name()?;
            return Ok(Group::Plain);
        }
        match letter(self.peek(1)) {
            Some('i' | 'm' | 's' | '-') => Err(Undecided),
            _ => Err(Invalid),
        }
    }

    fn number(&mut self) -> Option<u64> {
        let mut number = None;
        while let Some(digit) = letter(self.peek(0)).and_then(|c| c.to_digit(10)) {
            self.at += 1;
            let value: u64 = number.unwrap_or(0);
            number = Some(value.saturating_mul(10).saturating_add(digit.into()));
        }
        number
    }

    fn interval(&mut self) -> Checked<Option<()>> {
        let start = self.at;
        self.at += 1;
        let found = (|| {
            let least = self.number()?;
            let most = if self.eat(',') {
                self.number().unwrap_or(u64::MAX)
            } else {
                least
            };
            self.eat('}').then_some(least <= most)
        })();
        match found {
            Some(true) => Ok(Some(())),
            Some(false) => Err(Invalid),
            None => {
                self.at = start;
                Ok(None)
            }
        }
    }

    fn quantifier(&mut self) -> Checked {
        match letter(self.peek(0)) {
            Some('*' | '+' | '?') => self.at += 1,
            Some('{') => {
                if self.interval()?.is_none() {
                    return valid(!self.is_unicode);
                }
            }
            _ => return Ok(()),
        }
        _ = self.eat('?');
        Ok(())
    }

    fn escape(&mut self) -> Checked<bool> {
        match letter(self.peek(0)) {
            Some('b' | 'B') => {
                self.at += 1;
                return Ok(false);
            }
            Some('1'..='9') if self.is_unicode => {
                let number = self.number().ok_or(Invalid)?;
                valid(number <= self.captures.into())?;
            }
            Some('k') if self.is_unicode || !self.names.is_empty() => {
                self.at += 1;
                valid(self.eat('<'))?;
                let name = self.name()?;
                valid(self.names.contains(&name))?;
            }
            _ => _ = self.character(false)?,
        }
        Ok(true)
    }

    fn hexadecimal(&mut self, digits: usize) -> Option<u32> {
        let units = self.units.get(self.at..self.at + digits)?;
        let mut value = 0;
        for &unit in units {
            value = value * 16 + letter(Some(unit))?.to_digit(16)?;
        }
        self.at += digits;
        Some(value)
    }

    fn unicode_escape(&mut self) -> Checked<Option<u32>> {
        if !self.is_unicode {
            return Ok(self.hexadecimal(4));
        }
        if self.eat('{') {
            let mut value = 0_u32;
            let start = self.at;
            while let Some(digit) = letter(self.peek(0)).and_then(|c| c.to_digit(16)) {
                self.at += 1;
                value = value.saturating_mul(16).saturating_add(digit);
                valid(value <= LAST_CODE_POINT)?;
            }
            valid(self.at > start && self.eat('}'))?;
            return Ok(Some(value));
        }
        let first = self.hexadecimal(4).ok_or(Invalid)?;
        let start = self.at;
        if (0xD800..0xDC00).contains(&first) && self.starts_with("\\u") {
            self.at += 2;
            match self.hexadecimal(4) {
                Some(second @ 0xDC00..0xE000) => {
                    return Ok(Some(
                        0x1_0000 + ((first - 0xD800) << 10) + (second - 0xDC00),
                    ));
                }
                _ => self.at = start,
            }
        }
        Ok(Some(first))
    }

    fn property(&mut self) -> Checked {
        valid(self.eat('{'))?;
        let mut name = String::new();
        while let Some(c) = letter(self.peek(0)) {
            self.at += 1;
            if c == '}' {
                return if PROPERTIES.split(' ').any(|known| known == name) {
                    Ok(())
                } else {
                    Err(Undecided)
                };
            }
            name.push(c);
        }
        Err(Invalid)
    }

    fn character(&mut self, in_class: bool) -> Checked<Option<u32>> {
        let unit = self.peek(0).ok_or(Invalid)?;
        self.at += 1;
        let Some(c) = char::from_u32(unit) else {
            return Ok(Some(unit));
        };
        Ok(Some(match c {
            'd' | 'D' | 's' | 'S' | 'w' | 'W' => return Ok(None),
            'p' | 'P' if self.is_unicode => {
                self.property()?;
                return Ok(None);
            }
            'b' if in_class => 8,
            't' => 9,
            'n' => 10,
            'v' => 11,
            'f' => 12,
            'r' => 13,
            'c' => match letter(self.peek(0)) {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.at += 1;
                    u32::from(c) % 32
                }
                Some(c) if in_class && !self.is_unicode && (c.is_ascii_digit() || c == '_') => {
                    self.at += 1;
                    u32::from(c) % 32
                }
                _ => {
                    valid(!self.is_unicode)?;
                    self.at -= 1;
                    '\\'.into()
                }
            },
            'x' => match self.hexadecimal(2) {
                Some(value) => value,
                None => valid(!self.is_unicode).map(|()| unit)?,
            },
            'u' => self.unicode_escape()?.unwrap_or(unit),
            '0'..='9' if self.is_unicode => {
                let ends = !matches!(letter(self.peek(0)), Some('0'..='9'));
                valid(c == '0' && ends)?;
                0
            }
            '0'..='7' => {
                let mut value = unit - u32::from('0');
                for _ in 0..2 {
                    match letter(self.peek(0)).and_then(|c| c.to_digit(8)) {
                        Some(digit) if value * 8 + digit <= 0o377 => {
                            self.at += 1;
                            value = value * 8 + digit;
                        }
                        _ => break,
                    }
                }
                value
            }
            'k' if in_class && !self.names.is_empty() => return Err(Undecided),
            _ => {
                let is_syntax = "^$\\.*+?()[]{}|/".contains(c) || in_class && c == '-';
                valid(!self.is_unicode || is_syntax)?;
                unit
            }
        }))
    }

    fn class_atom(&mut self) -> Checked<Option<u32>> {
        let unit = self.peek(0).ok_or(Invalid)?;
        self.at += 1;
        if is(Some(unit), '\\') {
            self.character(true)
        } else {
            Ok(Some(unit))
        }
    }

    fn class(&mut self) -> Checked {
        _ = self.eat('^');
        while !self.eat(']') {
            let first = self.class_atom()?;
            if !is(self.peek(0), '-') || is(self.peek(1), ']') {
                continue;
            }
            self.at += 1;
            let last = self.class_atom()?;
            match first.zip(last) {
                Some((first, last)) => valid(first <= last)?,
                None => valid(!self.is_unicode)?,
            }
        }
        Ok(())
    }
}

impl Linter<'_> {
    fn is_core_regexp(&mut self, prefix: Option<NodeId>) -> Result<bool> {
        let ast = self.ast;
        let prefix = prefix.map(|prefix| ast.lexeme(ast.begin(prefix)));
        let is_known = prefix.is_none_or(|prefix| self.is_core_through(prefix, REGEXP));
        Ok(is_known && self.imports_as(REGEXP, prefix)? == Answer::No)
    }

    pub(super) fn regexp(&mut self, node: NodeId) -> Result<()> {
        let ast = self.ast;
        if !self.is_enabled(RULE) {
            return Ok(());
        }
        let (name, prefix, arguments) = match ast.node(node) {
            Node::MethodInvocation(call) => {
                (ast.begin(call.method_name), call.target, call.argument_list)
            }
            Node::InstanceCreationExpression(creation) => {
                let Node::ConstructorName(constructor) = ast.node(creation.constructor_name) else {
                    return Ok(());
                };
                let Node::NamedType(ty) = ast.node(constructor.ty) else {
                    return Ok(());
                };
                (ty.name, ty.import_prefix, creation.argument_list)
            }
            _ => return Ok(()),
        };
        if ast.lexeme(name) != REGEXP || self.resolve(node, REGEXP).is_some() && prefix.is_none() {
            return Ok(());
        }
        let is_prefix = |prefix| {
            !matches!(ast.node(prefix), Node::SimpleIdentifier(_))
                || self.resolve(node, ast.text(prefix)) == Some(Declaration::Prefix)
        };
        if prefix.is_some_and(|prefix| !is_prefix(prefix)) {
            return Ok(());
        }
        let Node::ArgumentList(arguments) = ast.node(arguments) else {
            return Ok(());
        };
        let arguments = ast.list(arguments.arguments);
        let Some((&first, source)) = arguments
            .first()
            .and_then(|first| Some((first, ast.string_value(*first)?)))
        else {
            return Ok(());
        };
        let is_unicode = arguments.iter().any(|&argument| {
            matches!(ast.node(argument), Node::NamedArgument(argument)
                if ast.lexeme(argument.name) == "unicode"
                    && ast.text(argument.argument_expression) == "true")
        });
        match Pattern::new(&source, is_unicode).check() {
            Ok(()) => {}
            Err(Invalid) if self.is_core_regexp(prefix)? => {
                self.report_node(RULE, first, "Invalid regular expression syntax.");
            }
            Err(_) => self.mark_uncertain(RULE, first),
        }
        Ok(())
    }
}
