use rustc_hash::FxHashMap;

use crate::kinds::Kind;
use crate::style::FormatStyle;
use crate::token::names_a_macro;

const MOST_BRACES: i32 = 64;

#[derive(Default)]
pub struct Branches<T> {
    open: Vec<Branch<T>>,
    left_open: Vec<usize>,
}

impl<T: Clone> Branches<T> {
    pub fn read(&mut self, directive: &str, open: &mut Vec<T>, comes_first: impl Fn(&T) -> bool) {
        match directive {
            "if" | "ifdef" | "ifndef" => self.open.push(Branch {
                closes_another: self.left_open.last() == Some(&open.len()),
                before: open.clone(),
                ends: Vec::new(),
                has_an_else: false,
            }),
            "else" | "elif" | "elifdef" | "elifndef" => {
                if let Some(branch) = self.open.last_mut() {
                    branch.has_an_else |= directive == "else";
                    let end = std::mem::replace(open, branch.before.clone());
                    branch.ends.push(end);
                }
            }
            "endif" => {
                if let Some(mut branch) = self.open.pop() {
                    let depth = branch.before.len();
                    branch.ends.push(std::mem::take(open));
                    *open = branch.end(comes_first);
                    self.close(depth.min(open.len()));
                    self.left_open.extend(depth + 1..=open.len());
                }
            }
            _ => {}
        }
    }

    fn close(&mut self, depth: usize) {
        while self.left_open.last().is_some_and(|last| *last > depth) {
            self.left_open.pop();
        }
    }
}

struct Branch<T> {
    closes_another: bool,
    before: Vec<T>,
    ends: Vec<Vec<T>>,
    has_an_else: bool,
}

impl<T> Branch<T> {
    fn end(self, comes_first: impl Fn(&T) -> bool) -> Vec<T> {
        let depth_before = self.before.len();
        let may_be_closed_later = !self.closes_another
            && !self.has_an_else
            && self.before.last().is_some_and(&comes_first);
        let mut ends = self.possible_ends(comes_first);
        if may_be_closed_later {
            ends.retain(|end| end.len() >= depth_before);
        }
        let depths = || ends.iter().map(Vec::len);
        let wanted = depths()
            .min()
            .filter(|shortest| *shortest < depth_before)
            .or_else(|| depths().max());
        let end = ends.into_iter().rev().find(|end| Some(end.len()) == wanted);
        end.unwrap_or_default()
    }

    fn possible_ends(self, comes_first: impl Fn(&T) -> bool) -> Vec<Vec<T>> {
        let ends_first = |end: &Vec<T>| end.last().is_some_and(&comes_first);
        let skipped = (!self.has_an_else).then_some(self.before);
        if skipped.iter().chain(&self.ends).any(ends_first) {
            let ends = skipped.into_iter().chain(self.ends);
            ends.filter(ends_first).collect()
        } else {
            self.ends
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Level {
    is_code: bool,
    has_an_open_statement: bool,
}

#[derive(Clone, Copy, Default)]
struct Braces {
    left_open: i32,
    opens_code: bool,
}

#[derive(Default)]
struct Definition<'a> {
    name: Option<&'a str>,
    braces: Braces,
    preceding: Preceding<'a>,
}

#[derive(Default)]
struct Preceding<'a> {
    names_a_namespace: bool,
    last: &'a str,
    before_last: &'a str,
}

impl<'a> Preceding<'a> {
    fn opens_a_scope(&self) -> bool {
        self.names_a_namespace || self.before_last == "extern" && self.last.ends_with('"')
    }

    fn may_start_a_namespace(&self) -> bool {
        matches!(
            self.last,
            "" | ";" | "{" | "}" | ")" | "]" | "inline" | "export"
        ) || names_a_macro(self.last)
    }

    fn read(&mut self, text: &'a str, kind: Kind, style: &FormatStyle) {
        if matches!(kind, Kind::LBrace | Kind::RBrace | Kind::Semi) {
            self.names_a_namespace = false;
        } else {
            self.names_a_namespace |= text == "namespace" && self.may_start_a_namespace()
                || style.namespace_macros.iter().any(|name| name == text);
        }
        self.before_last = std::mem::replace(&mut self.last, text);
    }
}

#[derive(Default)]
pub struct IncludePlaces<'a> {
    levels: Vec<Level>,
    branches: Branches<Level>,
    is_in_a_directive: bool,
    is_at_a_directive_name: bool,
    definition: Option<Definition<'a>>,
    macros: FxHashMap<&'a str, Braces>,
    starts_a_line: bool,
    preceding: Preceding<'a>,
}

impl<'a> IncludePlaces<'a> {
    pub fn are_in_code(&self) -> bool {
        self.levels
            .last()
            .is_some_and(|level| level.is_code || level.has_an_open_statement)
    }

    pub fn read(&mut self, text: &'a str, kind: Kind, breaks: bool, style: &FormatStyle) {
        self.starts_a_line |= breaks || self.levels.is_empty();
        if self.levels.is_empty() {
            self.levels.push(Level::default());
        }
        if self.starts_a_line {
            self.is_in_a_directive = false;
            self.is_at_a_directive_name = false;
            self.end_definition();
        }
        if kind == Kind::Comment {
            self.starts_a_line |= text.ends_with('\n');
            return;
        }
        if std::mem::take(&mut self.starts_a_line) && kind == Kind::Hash {
            self.is_in_a_directive = true;
            self.is_at_a_directive_name = true;
        } else if std::mem::take(&mut self.is_at_a_directive_name) {
            self.branches
                .read(text, &mut self.levels, |level| level.is_code);
            self.definition = matches!(text, "define" | "undef").then(Definition::default);
        } else if self.definition.is_some() {
            self.read_definition(text, kind, style);
        } else if !self.is_in_a_directive {
            if let Some(braces) = self.macros.get(text).copied() {
                self.open_or_close(braces);
                self.preceding = Preceding::default();
            } else {
                self.read_code(text, kind);
                self.preceding.read(text, kind, style);
            }
        }
    }

    fn read_definition(&mut self, text: &'a str, kind: Kind, style: &FormatStyle) {
        let nested = self.macros.get(text).copied().unwrap_or_default();
        let Some(definition) = &mut self.definition else {
            return;
        };
        if definition.name.is_none() {
            definition.name = Some(text);
            return;
        }
        let braces = &mut definition.braces;
        let opened = match kind {
            Kind::LBrace => 1,
            Kind::RBrace => -1,
            _ => nested.left_open,
        };
        braces.opens_code |= opened > 0
            && !definition.preceding.opens_a_scope()
            && (kind == Kind::LBrace || nested.opens_code);
        braces.left_open = (braces.left_open + opened).clamp(-MOST_BRACES, MOST_BRACES);
        definition.preceding.read(text, kind, style);
    }

    fn end_definition(&mut self) {
        if let Some(Definition {
            name: Some(name),
            braces,
            ..
        }) = self.definition.take()
        {
            if braces.left_open == 0 {
                self.macros.remove(name);
            } else {
                self.macros.insert(name, braces);
            }
        }
    }

    fn open_or_close(&mut self, braces: Braces) {
        let opens_code = braces.opens_code && !self.preceding.opens_a_scope();
        self.set_open(false);
        for _ in 0..braces.left_open {
            self.enter(opens_code);
        }
        for _ in braces.left_open..0 {
            self.leave();
        }
    }

    fn leave(&mut self) {
        if self.levels.len() > 1 {
            self.levels.pop();
            self.branches.close(self.levels.len());
        }
    }

    fn set_open(&mut self, has_an_open_statement: bool) {
        if let Some(level) = self.levels.last_mut() {
            level.has_an_open_statement = has_an_open_statement;
        }
    }

    fn enter(&mut self, is_code: bool) {
        self.levels.push(Level {
            is_code,
            has_an_open_statement: false,
        });
    }

    fn read_code(&mut self, text: &'a str, kind: Kind) {
        let last = self.preceding.last;
        match kind {
            Kind::LBrace => {
                self.set_open(matches!(last, "=" | ","));
                self.enter(!self.preceding.opens_a_scope());
            }
            Kind::LParen | Kind::LSquare => {
                if kind == Kind::LSquare || !last.ends_with(is_a_name_character) {
                    self.set_open(true);
                }
                self.enter(true);
            }
            Kind::RBrace | Kind::RParen | Kind::RSquare => self.leave(),
            Kind::Semi => self.set_open(false),
            _ if last == "@" => self.set_open(text != "end"),
            _ if text == "@" => {}
            _ => {
                let is_a_name = text.starts_with(|c: char| c.is_alphabetic() || c == '_')
                    && text.ends_with(is_a_name_character);
                let follows_a_name = last.ends_with(is_a_name_character)
                    && !names_a_macro(last)
                    && !(last == "end" && self.preceding.before_last == "@");
                if !is_a_name || follows_a_name || is_a_word_of_a_declaration(text) {
                    self.set_open(true);
                }
            }
        }
    }
}

fn is_a_name_character(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_a_word_of_a_declaration(word: &str) -> bool {
    matches!(
        word,
        "static"
            | "extern"
            | "typedef"
            | "const"
            | "volatile"
            | "enum"
            | "struct"
            | "union"
            | "class"
            | "auto"
            | "void"
            | "bool"
            | "char"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "signed"
            | "unsigned"
    )
}
