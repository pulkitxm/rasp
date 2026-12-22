mod commands;
mod expansions;
mod loops;
mod patterns;
mod printf;
mod syntax;
mod tests;
mod usage;

use std::borrow::Cow;
use std::collections::HashSet;

use super::super::flow::has_braces;
use super::super::shell::{Shell, is_ash, too_many_words};
use super::super::tree::{Id, Tree};
use super::super::words::{part_literal, unescape};
use super::{Header, Lint, Severity};
use crate::ast::{Assign, Command, Stmt, Word, WordPart};
use crate::walk::Node;

struct Posix<'l, 't, 'a> {
    lint: &'l mut Lint<'t, 'a>,
    tree: &'t Tree<'a>,
    shell: Shell,
    assigned: HashSet<Cow<'a, str>>,
}

pub(super) fn shebang(header: &mut Header, line: &str, span: (usize, usize), named: bool) {
    let line = line.trim_start_matches([' ', '\t']);
    let program = line.split_ascii_whitespace().next().unwrap_or_default();
    if too_many_words(line) {
        header.report(
            2096,
            span,
            "Most systems pass the rest of this line as one argument. Use one argument only.",
        );
    }
    if !program.is_empty() && !program.starts_with('/') {
        header.report(
            2239,
            span,
            "Name the program by its full path, such as `/bin/sh`.",
        );
    } else if program.ends_with('/') {
        header.report(2246, span, "The first line names a folder, not a program.");
    }
    if !named && is_ash(line) {
        header.found.push(super::super::Raw {
            code: 2187,
            severity: Severity::Warning,
            start: span.0,
            stop: span.1,
            message: "Scripts for ash are checked as dash. Add a `shell` directive to confirm."
                .to_owned(),
            fix: Vec::new(),
        });
    }
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    usage::run(lint);
    if !matches!(lint.shell, Shell::Sh | Shell::Dash | Shell::Busybox) {
        return;
    }
    let tree = lint.tree;
    let mut posix = Posix {
        tree,
        shell: lint.shell,
        assigned: crate::lint::vars::assigned(tree),
        lint,
    };
    for id in 0..tree.len() {
        posix.node(id);
    }
}

impl<'a> Posix<'_, '_, 'a> {
    fn node(&mut self, id: Id) {
        match self.tree.node(id) {
            Node::Stmt(stmt) => {
                self.command(stmt);
                self.bracket_test(stmt);
            }
            Node::Command(cmd) => self.compound(id, cmd),
            Node::Redirect(redir) => self.redirect(redir),
            Node::Assign(assign) => self.assignment(assign),
            Node::Word(word) => self.word_patterns(id, word),
            Node::Part(part) => self.part(id, part),
            Node::Arithm(expr) => self.arithmetic(id, expr),
            Node::Test(expr) => self.test(expr),
            _ => {}
        }
    }

    const fn level(&self) -> Severity {
        if matches!(self.shell, Shell::Sh) {
            Severity::Warning
        } else {
            Severity::Error
        }
    }

    fn all(&mut self, code: u16, span: (usize, usize), message: impl Into<String>) {
        let level = self.level();
        self.lint.span(code, level, span, message);
    }

    fn not_busybox(&mut self, code: u16, span: (usize, usize), message: &str) {
        if self.shell != Shell::Busybox {
            self.all(code, span, message);
        }
    }

    fn only_sh(&mut self, code: u16, span: (usize, usize), message: impl Into<String>) {
        if self.shell == Shell::Sh {
            self.all(code, span, message);
        }
    }

    fn text(&self, start: usize, stop: usize) -> &'a str {
        self.tree.src.get(start..stop).unwrap_or_default()
    }
}

struct Arg {
    start: usize,
    stop: usize,
    text: Option<String>,
    shape: String,
}

impl Arg {
    const fn span(&self) -> (usize, usize) {
        (self.start, self.stop)
    }
}

const UNKNOWN: char = '\0';

fn has_pattern(text: &str) -> bool {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => _ = chars.next(),
            '*' | '?' => return true,
            _ => {}
        }
    }
    patterns::classes(text).next().is_some()
}

fn word_shape(word: &Word) -> String {
    let mut out = String::new();
    for part in &word.parts {
        shape(part, false, &mut out);
    }
    out
}

fn shape(part: &WordPart, quoted: bool, out: &mut String) {
    match part {
        WordPart::Lit(lit) if !quoted && (has_pattern(&lit.value) || has_braces(&lit.value)) => {
            out.push_str(&unescape(&lit.value, false));
            out.push(UNKNOWN);
        }
        WordPart::Double(double) => {
            for part in &double.parts {
                shape(part, true, out);
            }
        }
        _ => match part_literal(part, quoted) {
            Some(text) => out.push_str(&text),
            None => out.push(UNKNOWN),
        },
    }
}

fn arg(word: &Word) -> Arg {
    let shape = word_shape(word);
    Arg {
        start: word.pos().offset() as usize,
        stop: word.end().offset() as usize,
        text: (!shape.contains(UNKNOWN)).then(|| shape.clone()),
        shape,
    }
}

fn assign_arg(assign: &Assign, src: &str) -> Arg {
    let Some(name) = &assign.name else {
        return assign.value.as_ref().map_or_else(
            || Arg {
                start: 0,
                stop: 0,
                text: None,
                shape: String::new(),
            },
            arg,
        );
    };
    let (start, stop) = target_span(assign, src);
    Arg {
        start,
        stop,
        text: Some(name.value.clone()),
        shape: name.value.clone(),
    }
}

fn target_span(assign: &Assign, src: &str) -> (usize, usize) {
    let Some(name) = &assign.name else {
        return (0, 0);
    };
    let start = name.pos.offset() as usize;
    let stop = assign.index.as_ref().map_or_else(
        || name.end.offset() as usize,
        |index| {
            let end = index.end().offset() as usize;
            src.get(end..)
                .and_then(|rest| rest.find(']'))
                .map_or(end, |at| end + at + 1)
        },
    );
    (start, stop)
}

struct Simple {
    words: Vec<Arg>,
    start: usize,
    stop: usize,
}

impl Simple {
    fn new(stmt: &Stmt, src: &str) -> Option<Self> {
        let (assigns, words): (&[Assign], Vec<Arg>) = match stmt.cmd.as_ref()? {
            Command::Call(call) => (&call.assigns, call.args.iter().map(arg).collect()),
            Command::Decl(decl) => {
                let start = decl.variant.pos.offset() as usize;
                let name = Arg {
                    start,
                    stop: decl.variant.end.offset() as usize,
                    text: Some(decl.variant.value.clone()),
                    shape: decl.variant.value.clone(),
                };
                let args = decl.args.iter().map(|assign| assign_arg(assign, src));
                (&decl.assigns, std::iter::once(name).chain(args).collect())
            }
            _ => return None,
        };
        let first = words.first()?;
        let mut start = first.start;
        if assigns.is_empty()
            && src
                .get(start..)
                .is_some_and(|rest| rest.starts_with('\\') && !rest.starts_with("\\\n"))
        {
            start += 1;
        }
        let mut stop = words.last()?.stop;
        start = assigns
            .iter()
            .map(|assign| assign.pos().offset() as usize)
            .chain(
                stmt.redirs
                    .iter()
                    .map(|redir| redir.pos().offset() as usize),
            )
            .fold(start, usize::min);
        for redir in &stmt.redirs {
            stop = stop.max(redir.word.end().offset() as usize);
        }
        Some(Self { words, start, stop })
    }

    const fn span(&self) -> (usize, usize) {
        (self.start, self.stop)
    }

    fn name(&self) -> Option<&str> {
        self.words.first()?.text.as_deref()
    }

    fn effective(&self) -> Option<&str> {
        let name = self.name()?;
        if !matches!(name, "command" | "builtin" | "exec" | "run" | "busybox") {
            return Some(name);
        }
        self.words
            .get(1)
            .map_or(Some(name), |word| word.text.as_deref())
    }

    fn args(&self) -> &[Arg] {
        self.words.get(1..).unwrap_or_default()
    }
}
