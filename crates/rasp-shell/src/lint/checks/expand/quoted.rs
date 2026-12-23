use std::collections::{BTreeSet, HashMap};

use super::super::super::context::{Context, context};
use super::super::super::flow::plain;
use super::super::super::tree::{Id, Tree};
use super::super::super::words::{assign_name, is_name, param_name, unescape};
use super::super::tests::chunk;
use super::array::{Braces, brace_parts};
use super::tool::{Step, command_of, steps, utility};
use super::{Lint, Severity, mark};
use crate::ast::{Command, DeclClause, ParamExp, ParamPrefix, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

type Span = (usize, usize);

struct Pending<'a> {
    target: Id,
    name: &'a str,
    words: Vec<Id>,
}

struct Quotes<'t, 'a> {
    tree: &'t Tree<'a>,
    held: HashMap<&'a str, Span>,
    pending: Vec<Pending<'a>>,
    sources: BTreeSet<Span>,
    used: Vec<Id>,
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let mut quotes = Quotes {
        tree,
        held: HashMap::new(),
        pending: Vec::new(),
        sources: BTreeSet::new(),
        used: Vec::new(),
    };
    for step in steps(tree) {
        let id = match step {
            Step::Enter(id) => id,
            Step::Leave(id) => {
                quotes.settle(id);
                continue;
            }
        };
        match tree.node(id) {
            Node::Part(WordPart::Param(param)) => quotes.param(lint, id, param),
            Node::Assign(assign) if assign.array.is_none() && !assign.naked => {
                if let Some(name) = assign_name(assign)
                    && !prefixes_command(tree, id)
                {
                    let words = tree.words(id).map(|(word, _)| word).collect();
                    quotes.later(id, name, words);
                }
            }
            Node::List("in") => quotes.looped(id),
            Node::Command(Command::Call(call)) => quotes.printed(id, &call.args),
            Node::Command(Command::Decl(decl)) => quotes.exported(id, decl),
            _ => {}
        }
    }
    let Quotes { sources, used, .. } = quotes;
    for span in sources {
        lint.span(
            2089,
            Severity::Warning,
            span,
            "Quotes and backslashes in this value are not read as syntax when it is expanded. Use an array.",
        );
    }
    for id in used {
        mark(
            lint,
            2090,
            Severity::Warning,
            id,
            "Quotes and backslashes in this variable are passed on as text.",
        );
    }
}

pub(super) fn prefixes_command(tree: &Tree<'_>, id: Id) -> bool {
    tree.parent(id)
        .is_some_and(|parent| match tree.node(parent) {
            Node::Command(Command::Call(call)) => !call.args.is_empty(),
            Node::Command(Command::Decl(decl)) => {
                tree.span(id).0 < decl.variant.pos.offset() as usize
            }
            _ => false,
        })
}

fn quoted_run((span, text): (Span, String)) -> Option<Span> {
    holds_quotes(&text).then_some(span)
}

fn holds_quotes(text: &str) -> bool {
    if text.contains('"') || text.contains("\\ ") {
        return true;
    }
    let mut before = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\''
            && (matches!(before, None | Some('/' | '=' | ' ' | '\n'))
                || matches!(chars.peek(), None | Some(' ' | '\n')))
        {
            return true;
        }
        before = Some(c);
    }
    false
}

impl<'a> Quotes<'_, 'a> {
    fn settle(&mut self, id: Id) {
        while self.pending.last().is_some_and(|next| next.target == id) {
            if let Some(done) = self.pending.pop() {
                let source = done.words.into_iter().find_map(|word| self.source(word));
                match source {
                    Some(source) => drop(self.held.insert(done.name, source)),
                    None => drop(self.held.remove(done.name)),
                }
            }
        }
    }

    fn later(&mut self, id: Id, name: &'a str, words: Vec<Id>) {
        self.pending.push(Pending {
            target: id,
            name,
            words,
        });
    }

    fn source(&self, word_id: Id) -> Option<Span> {
        let Node::Word(word) = self.tree.node(word_id) else {
            return None;
        };
        self.first_source(word_id, &word.parts, &brace_parts(word), false)
    }

    fn first_source(
        &self,
        id: Id,
        parts: &[WordPart],
        braces: &Braces,
        quoted: bool,
    ) -> Option<Span> {
        let mut last = quoted.then(|| self.tree.span(id).0 + 1);
        let mut run: Option<(Span, String)> = None;
        for (at, (id, part)) in self.tree.children(id).zip(parts).enumerate() {
            let skipped = braces.hold(at);
            let (start, stop) = self.tree.span(id);
            let begin = last.replace(stop).unwrap_or(start);
            let text = self.tree.text((start, stop));
            let split = !quoted
                && matches!(part, WordPart::Lit(_))
                && text.contains(['!', '@', '{', '}', '[', '*', '?', '+']);
            if let WordPart::Lit(lit) = part
                && !skipped
                && !split
            {
                let (span, text) = run.get_or_insert_with(|| ((begin, stop), String::new()));
                span.1 = stop;
                text.push_str(&unescape(&lit.value, quoted));
                continue;
            }
            if let Some(found) = run.take().and_then(quoted_run) {
                return Some(found);
            }
            let found = match part {
                WordPart::Lit(_) => chunk(text, |text| holds_quotes(&unescape(text, false)))
                    .map(|(from, to)| (start + from, start + to)),
                _ if skipped => None,
                WordPart::Param(param) if param.simple() => {
                    param_name(param).and_then(|name| self.held.get(name).copied())
                }
                WordPart::Single(single) => holds_quotes(&single.value).then_some((start, stop)),
                WordPart::Double(double) if !double.dollar => {
                    self.first_source(id, &double.parts, &Braces::default(), true)
                }
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        run.and_then(quoted_run)
    }

    fn uses(&mut self, id: Id, name: &str) {
        if let Some(source) = self.held.get(name) {
            _ = self.sources.insert(*source);
            self.used.push(id);
        }
    }

    fn param(&mut self, lint: &Lint<'_, '_>, id: Id, param: &'a ParamExp) {
        let Some(name) = param_name(param) else {
            return;
        };
        if self.held.contains_key(name)
            && param.prefix != ParamPrefix::Length
            && match context(self.tree, lint.shell, id) {
                Context::Argument | Context::CommandName => !evaluated(self.tree, id),
                Context::Redirect => true,
                _ => false,
            }
        {
            self.uses(id, name);
        }
        if let Some(exp) = &param.exp
            && matches!(exp.op, Token::Assgn | Token::ColAssgn)
            && is_name(name)
        {
            let words = self.tree.words(id).map(|(word, _)| word).collect();
            self.later(id, name, words);
        }
    }

    fn looped(&mut self, id: Id) {
        let name = self
            .tree
            .parent(id)
            .and_then(|parent| self.tree.children(parent).next())
            .map(|name| self.tree.node(name));
        let words: Vec<Id> = self.tree.words(id).map(|(word, _)| word).collect();
        if let Some(Node::Lit(name)) = name
            && !words.is_empty()
        {
            self.later(id, &name.value, words);
        }
    }

    fn printed(&mut self, id: Id, args: &'a [Word]) {
        if let [command, flag, name, ..] = args
            && plain(command) == Some("printf")
            && plain(flag) == Some("-v")
            && let Some(name) = plain(name)
        {
            let words = self.tree.words(id).skip(3).map(|(word, _)| word).collect();
            self.later(id, name, words);
        }
    }

    fn exported(&mut self, id: Id, decl: &DeclClause) {
        let tree = self.tree;
        let exports = match decl.variant.value.as_str() {
            "export" => true,
            "declare" | "typeset" | "local" => decl
                .args
                .iter()
                .filter_map(|arg| arg.value.as_ref().and_then(plain))
                .any(|flags| flags.starts_with('-') && flags.contains('x')),
            _ => false,
        };
        if !exports {
            return;
        }
        for child in tree.children(id) {
            if let Node::Assign(assign) = tree.node(child)
                && assign.naked
                && let Some(name) = assign_name(assign)
            {
                self.uses(child, name);
            }
        }
    }
}

fn evaluated(tree: &Tree<'_>, id: Id) -> bool {
    command_of(tree, id).is_some_and(|command| {
        matches!(
            tree.node(command),
            Node::Command(Command::Call(call))
                if utility(&call.args).is_some_and(|name| name == "eval")
        )
    })
}
