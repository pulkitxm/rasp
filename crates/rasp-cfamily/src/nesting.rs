use rustc_hash::FxHashMap;

use crate::kinds::Kind;
use crate::style::FormatStyle;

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
        let Self {
            before,
            ends,
            has_an_else,
        } = self;
        let skipped = (!has_an_else).then_some(&before);
        let first = ends
            .iter()
            .chain(skipped)
            .filter(|end| end.last().is_some_and(&comes_first))
            .map(Vec::len)
            .min();
        if let Some(wanted) = first {
            return ends
                .into_iter()
                .chain((!has_an_else).then_some(before))
                .find(|end| end.len() == wanted && end.last().is_some_and(&comes_first))
                .unwrap_or_default();
        }
        let shortest = ends.iter().map(Vec::len).min().unwrap_or_default();
        let longest = ends.iter().map(Vec::len).max().unwrap_or_default();
        let wanted = if shortest < before.len() {
            shortest
        } else {
            longest
        };
        let end = ends.into_iter().rev().find(|end| end.len() == wanted);
        end.unwrap_or(before)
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
    is_a_scope: bool,
}

#[derive(Default)]
struct Definition<'a> {
    name: Option<&'a str>,
    braces: Braces,
}

#[derive(Default)]
pub struct IncludePlaces<'a> {
    levels: Vec<Level>,
    branches: Branches<Level>,
    is_in_a_namespace_header: bool,
    is_in_a_directive: bool,
    is_at_a_directive_name: bool,
    definition: Option<Definition<'a>>,
    macros: FxHashMap<&'a str, Braces>,
    starts_a_line: bool,
    last: &'a str,
    before_last: &'a str,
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
        let starts_a_line = std::mem::take(&mut self.starts_a_line);
        if starts_a_line && kind == Kind::Hash {
            self.is_in_a_directive = true;
            self.is_at_a_directive_name = true;
        } else if std::mem::take(&mut self.is_at_a_directive_name) {
            self.branches
                .read(text, &mut self.levels, |level| level.is_code);
            self.definition = (text == "define").then(Definition::default);
        } else if self.definition.is_some() {
            self.read_definition(text, kind);
        } else if !self.is_in_a_directive {
            match self.macros.get(text).copied() {
                Some(braces) => self.open_or_close(braces),
                None => self.read_code(text, kind, starts_a_line, style),
            }
            self.before_last = std::mem::replace(&mut self.last, text);
        }
    }

    fn read_definition(&mut self, text: &'a str, kind: Kind) {
        let known = self.macros.get(text).copied().unwrap_or_default();
        let Some(definition) = &mut self.definition else {
            return;
        };
        if definition.name.is_none() {
            definition.name = Some(text);
            return;
        }
        let braces = &mut definition.braces;
        braces.is_a_scope |= matches!(text, "namespace" | "extern") || known.is_a_scope;
        braces.left_open += match kind {
            Kind::LBrace => 1,
            Kind::RBrace => -1,
            _ => known.left_open,
        };
    }

    fn end_definition(&mut self) {
        if let Some(Definition {
            name: Some(name),
            braces,
        }) = self.definition.take()
            && braces.left_open != 0
        {
            self.macros.insert(name, braces);
        }
    }

    fn open_or_close(&mut self, braces: Braces) {
        self.is_in_a_namespace_header = false;
        self.set_open(false);
        for _ in 0..braces.left_open.min(MOST_BRACES) {
            self.enter(!braces.is_a_scope);
        }
        for _ in braces.left_open.max(-MOST_BRACES)..0 {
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

    fn read_code(&mut self, text: &'a str, kind: Kind, starts_a_line: bool, style: &FormatStyle) {
        match kind {
            Kind::LBrace => {
                let is_a_linkage = self.before_last == "extern" && self.last.ends_with('"');
                let is_a_scope = std::mem::take(&mut self.is_in_a_namespace_header) || is_a_linkage;
                self.set_open(matches!(self.last, "=" | ","));
                self.enter(!is_a_scope);
            }
            Kind::LParen | Kind::LSquare => {
                if kind == Kind::LSquare || !self.last.ends_with(is_a_name_character) {
                    self.set_open(true);
                }
                self.enter(true);
            }
            Kind::RBrace | Kind::RParen | Kind::RSquare => self.leave(),
            Kind::Semi => {
                self.is_in_a_namespace_header = false;
                self.set_open(false);
            }
            _ if text == "@" => {}
            _ => {
                self.is_in_a_namespace_header |=
                    text == "namespace" || style.namespace_macros.iter().any(|name| name == text);
                let may_be_a_macro = text.starts_with(|c: char| c.is_alphabetic() || c == '_')
                    && !text.ends_with(['"', '\''])
                    && (starts_a_line || matches!(self.last, "" | ";" | "{" | "}" | "@"));
                if !may_be_a_macro {
                    self.set_open(true);
                }
            }
        }
    }
}

fn is_a_name_character(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
