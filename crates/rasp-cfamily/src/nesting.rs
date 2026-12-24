use rustc_hash::FxHashMap;

use crate::kinds::Kind;
use crate::style::FormatStyle;
use crate::token::names_a_macro;

const MOST_BRACES: i32 = 64;

#[derive(Default)]
pub struct Branches<T>(Vec<Branch<T>>);

impl<T: Clone> Branches<T> {
    pub fn read(&mut self, directive: &str, open: &mut Vec<T>, comes_first: impl Fn(&T) -> bool) {
        match directive {
            "if" | "ifdef" | "ifndef" => self.0.push(Branch {
                before: open.clone(),
                ends: Vec::new(),
                has_an_else: false,
            }),
            "else" | "elif" | "elifdef" | "elifndef" => {
                if let Some(branch) = self.0.last_mut() {
                    branch.has_an_else |= directive == "else";
                    let end = std::mem::replace(open, branch.before.clone());
                    branch.ends.push(end);
                }
            }
            "endif" => {
                if let Some(mut branch) = self.0.pop() {
                    branch.ends.push(std::mem::take(open));
                    *open = branch.end(comes_first);
                }
            }
            _ => {}
        }
    }
}

struct Branch<T> {
    before: Vec<T>,
    ends: Vec<Vec<T>>,
    has_an_else: bool,
}

impl<T> Branch<T> {
    fn end(self, comes_first: impl Fn(&T) -> bool) -> Vec<T> {
        let known = self.before.len();
        let comes_first = |end: &Vec<T>| end.last().is_some_and(&comes_first);
        let mut ends = self.ends;
        if (!self.has_an_else && comes_first(&self.before)) || ends.iter().any(comes_first) {
            if !self.has_an_else {
                ends.insert(0, self.before);
            }
            ends.retain(comes_first);
        }
        let lengths = || ends.iter().map(Vec::len);
        let wanted = lengths()
            .min()
            .filter(|shortest| *shortest < known)
            .or_else(|| lengths().max());
        let end = ends.into_iter().rev().find(|end| Some(end.len()) == wanted);
        end.unwrap_or_default()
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
    open_code: bool,
}

#[derive(Default)]
struct Definition<'a> {
    name: Option<&'a str>,
    braces: Braces,
    header: Header<'a>,
}

#[derive(Default)]
struct Header<'a> {
    names_a_namespace: bool,
    last: &'a str,
    before_last: &'a str,
}

impl<'a> Header<'a> {
    fn opens_a_scope(&self) -> bool {
        self.names_a_namespace || self.before_last == "extern" && self.last.ends_with('"')
    }

    fn read(&mut self, text: &'a str, kind: Kind, style: &FormatStyle) {
        if matches!(kind, Kind::LBrace | Kind::RBrace | Kind::Semi) {
            self.names_a_namespace = false;
        } else {
            self.names_a_namespace |=
                text == "namespace" || style.namespace_macros.iter().any(|name| name == text);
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
    header: Header<'a>,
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
            match self.macros.get(text).copied() {
                Some(braces) => self.open_or_close(braces),
                None => self.read_code(text, kind),
            }
            self.header.read(text, kind, style);
        }
    }

    fn read_definition(&mut self, text: &'a str, kind: Kind, style: &FormatStyle) {
        let known = self.macros.get(text).copied().unwrap_or_default();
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
            _ => known.left_open,
        };
        braces.open_code |= opened > 0
            && !definition.header.opens_a_scope()
            && (kind == Kind::LBrace || known.open_code);
        braces.left_open = (braces.left_open + opened).clamp(-MOST_BRACES, MOST_BRACES);
        definition.header.read(text, kind, style);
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
        let opens_code = braces.open_code && !self.header.opens_a_scope();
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
        let last = self.header.last;
        match kind {
            Kind::LBrace => {
                self.set_open(matches!(last, "=" | ","));
                self.enter(!self.header.opens_a_scope());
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
                    && !(last == "end" && self.header.before_last == "@");
                if !is_a_name || follows_a_name {
                    self.set_open(true);
                }
            }
        }
    }
}

fn is_a_name_character(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
