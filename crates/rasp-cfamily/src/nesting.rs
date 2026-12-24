use crate::kinds::Kind;
use crate::style::FormatStyle;

#[derive(Default)]
pub struct Branches<T>(Vec<(Vec<T>, Vec<Vec<T>>)>);

impl<T: Clone> Branches<T> {
    pub fn read(&mut self, directive: &str, open: &mut Vec<T>) {
        match directive {
            "if" | "ifdef" | "ifndef" => self.0.push((open.clone(), Vec::new())),
            "else" | "elif" | "elifdef" | "elifndef" => {
                if let Some((before, ends)) = self.0.last_mut() {
                    ends.push(std::mem::replace(open, before.clone()));
                }
            }
            "endif" => self.end(open),
            _ => {}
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

#[derive(Clone, Copy, Default)]
struct Level {
    is_code: bool,
    has_an_open_statement: bool,
}

#[derive(Default)]
pub struct IncludePlaces<'a> {
    levels: Vec<Level>,
    branches: Branches<Level>,
    is_in_a_namespace_header: bool,
    is_in_a_directive: bool,
    is_at_a_directive_name: bool,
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
            self.branches.read(text, &mut self.levels);
        } else if !self.is_in_a_directive {
            self.read_code(text, kind, starts_a_line, style);
            self.before_last = std::mem::replace(&mut self.last, text);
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
            Kind::RBrace | Kind::RParen | Kind::RSquare => {
                if self.levels.len() > 1 {
                    self.levels.pop();
                }
            }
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
