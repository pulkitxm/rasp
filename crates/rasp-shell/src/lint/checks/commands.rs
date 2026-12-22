use super::super::flow::plain;
use super::super::tree::{Id, Tree};
use super::super::words::{literal, part_literal};
use super::{Lint, Severity};
use crate::ast::{Command, ParamExp, SubstForm, Word, WordPart};
use crate::lint::fix::Edit;
use crate::walk::Node;

pub(super) type Arg<'a> = (Id, &'a Word);

pub(super) struct Cmd<'a> {
    pub(super) id: Id,
    pub(super) words: Vec<Arg<'a>>,
    pub(super) name: Option<String>,
    at: usize,
}

impl<'a> Cmd<'a> {
    pub(super) fn new(tree: &Tree<'a>, id: Id) -> Self {
        let words: Vec<Arg<'a>> = tree.words(id).collect();
        let at = resolve(&words);
        let name = words.get(at).and_then(|(_, word)| literal(word));
        Self {
            id,
            words,
            name,
            at,
        }
    }

    pub(super) fn args(&self) -> &[Arg<'a>] {
        self.words.get(self.at + 1..).unwrap_or_default()
    }

    pub(super) fn rest(&self) -> &[Arg<'a>] {
        self.words.get(1..).unwrap_or_default()
    }

    pub(super) fn word(&self, tree: &Tree<'_>) -> (usize, usize) {
        let Some((id, _)) = self.words.get(self.at) else {
            return tree.span(self.id);
        };
        let (start, stop) = word_span(tree, *id);
        (unaliased(tree, self.id, start), stop)
    }

    pub(super) fn first(&self) -> Option<String> {
        literal(self.words.first()?.1)
    }

    pub(super) fn runs(&self, names: &[&str]) -> bool {
        self.name
            .as_deref()
            .is_some_and(|name| names.contains(&name))
            && (self.at == 0 || self.first().as_deref() == Some("builtin"))
    }

    pub(super) fn is(&self, name: &str) -> bool {
        self.name.as_deref() == Some(name)
    }

    pub(super) fn base(&self) -> Option<String> {
        let name = literal(self.words.first()?.1)?;
        Some(name.rsplit('/').next().unwrap_or_default().to_owned())
    }

    pub(super) fn flags(&self) -> Vec<(Id, String)> {
        flags(self.args())
    }

    pub(super) fn has_flag(&self, flag: &str) -> bool {
        self.flags().iter().any(|(_, found)| found == flag)
    }
}

fn resolve(words: &[Arg<'_>]) -> usize {
    let text = |at: usize| words.get(at).and_then(|(_, word)| literal(word));
    match text(0).as_deref() {
        Some("command" | "builtin" | "busybox" | "run")
            if text(1).is_some_and(|word| !word.starts_with('-')) =>
        {
            1
        }
        Some("exec") => {
            let mut at = 1;
            while let Some(word) = text(at)
                && let Some(options) = word.strip_prefix('-')
            {
                at += 1;
                if options == "-" {
                    break;
                }
                match options.find('a') {
                    Some(value) if value + 1 == options.len() => at += 1,
                    Some(_) => {}
                    None if options.chars().all(|c| matches!(c, 'c' | 'l')) => {}
                    None => return 0,
                }
            }
            if at < words.len() { at } else { 0 }
        }
        _ => 0,
    }
}

pub(super) fn leading(word: &Word) -> String {
    let mut out = String::new();
    for part in &word.parts {
        match part_literal(part, false) {
            Some(text) => out.push_str(&text),
            None => break,
        }
    }
    out
}

pub(super) fn flags(args: &[Arg<'_>]) -> Vec<(Id, String)> {
    let mut found = Vec::new();
    for (id, word) in args {
        let text = leading(word);
        if text == "--" {
            break;
        }
        if let Some(name) = text.strip_prefix("--") {
            found.push((*id, name.to_owned()));
        } else if let Some(letters) = text.strip_prefix('-') {
            found.extend(letters.chars().map(|c| (*id, c.to_string())));
        }
    }
    found
}

pub(super) fn flagged(args: &[Arg<'_>], names: &[&str]) -> bool {
    flags(args).iter().any(|(_, flag)| {
        let name = flag.split_once('=').map_or(flag.as_str(), |(name, _)| name);
        names.contains(&name)
    })
}

pub(super) fn options(args: &[Arg<'_>], spec: &str) -> Option<Vec<(char, Option<usize>)>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some((_, word)) = args.get(at) {
        let text = leading(word);
        let Some(letters) = text.strip_prefix('-').filter(|text| !text.is_empty()) else {
            break;
        };
        if letters == "-" {
            break;
        }
        let mut chars = letters.chars();
        while let Some(c) = chars.next() {
            let known = spec.find(c)?;
            if spec
                .get(known + 1..)
                .is_some_and(|rest| rest.starts_with(':'))
            {
                if chars.next().is_none() {
                    at += 1;
                }
                found.push((c, Some(at)));
                break;
            }
            found.push((c, None));
        }
        at += 1;
    }
    Some(found)
}

pub(super) fn operands(args: &[Arg<'_>], spec: &str) -> Option<(Vec<(char, Id)>, usize)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some((id, word)) = args.get(at) {
        let text = leading(word);
        let Some(letters) = text.strip_prefix('-') else {
            break;
        };
        at += 1;
        if letters == "-" {
            break;
        }
        if letters.is_empty() && literal(word).is_none() {
            return None;
        }
        let mut chars = letters.chars();
        while let Some(c) = chars.next() {
            let known = spec.find(c).filter(|_| c != ':')?;
            found.push((c, *id));
            if spec
                .get(known + 1..)
                .is_some_and(|rest| rest.starts_with(':'))
            {
                if chars.next().is_none() && literal(word).is_some() {
                    at += 1;
                    if at > args.len() {
                        return None;
                    }
                }
                break;
            }
        }
    }
    Some((found, at))
}

pub(super) fn has_glob(word: &Word) -> bool {
    word.parts.iter().any(|part| match part {
        WordPart::Glob(_) => true,
        WordPart::Lit(lit) => globs(&lit.value),
        _ => false,
    })
}

pub(super) fn globs(text: &str) -> bool {
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => _ = chars.next(),
            '*' | '?' => return true,
            '[' if text.get(at + 2..).is_some_and(|rest| rest.contains(']')) => return true,
            _ => {}
        }
    }
    false
}

pub(super) fn simple_name(param: &ParamExp) -> Option<&str> {
    param
        .simple()
        .then(|| super::super::words::param_name(param))
        .flatten()
}

pub(super) fn only_param(word: &Word) -> Option<&ParamExp> {
    let part = match word.parts.as_slice() {
        [WordPart::Double(double)] => match double.parts.as_slice() {
            [part] => part,
            _ => return None,
        },
        [part] => part,
        _ => return None,
    };
    match part {
        WordPart::Param(param) => Some(param),
        _ => None,
    }
}

pub(super) fn text<'a>(arg: Option<&Arg<'a>>) -> Option<&'a str> {
    arg.and_then(|(_, word)| plain(word))
}

pub(super) fn joined(tree: &Tree<'_>, stop: usize) -> usize {
    tree.joined(stop)
}

pub(super) fn word_span(tree: &Tree<'_>, id: Id) -> (usize, usize) {
    let (start, stop) = tree.span(id);
    (start, joined(tree, stop))
}

pub(super) fn unaliased(tree: &Tree<'_>, id: Id, start: usize) -> usize {
    let escaped = tree.span(id).0 == start
        && matches!(tree.node(id), Node::Command(Command::Call(call)) if call.assigns.is_empty())
        && tree
            .src
            .get(start..)
            .and_then(|rest| rest.strip_prefix('\\'))
            .is_some_and(|rest| {
                rest.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | ':'))
            });
    start + usize::from(escaped)
}

pub(super) fn stmt_span(tree: &Tree<'_>, id: Id) -> (usize, usize) {
    let (start, mut stop) = tree.span(id);
    let mut start = unaliased(tree, id, start);
    if let Node::Command(Command::Decl(cmd)) = tree.node(id)
        && let Some(name) = cmd.args.last().and_then(|last| last.name.as_ref())
    {
        stop = name.end.offset() as usize;
    }
    let Some(parent) = tree.parent(id) else {
        return (start, stop);
    };
    if let Node::Stmt(stmt) = tree.node(parent) {
        for redir in &stmt.redirs {
            start = start.min(redir.pos().offset() as usize);
            stop = stop.max(redir.word.end().offset() as usize);
        }
    }
    let copied = tree
        .text((start, stop))
        .rsplit_once('&')
        .is_some_and(|(before, rest)| {
            before.ends_with(['>', '<'])
                && (rest == "-" || rest.bytes().all(|byte| byte.is_ascii_digit()))
        });
    if !copied {
        stop = joined(tree, stop);
    }
    let shown = tree.src.get(start..stop).unwrap_or_default();
    (start, start + shown.trim_end_matches('\r').len())
}

fn dollar_form(tree: &Tree<'_>, id: Id) -> Option<&'static str> {
    let (start, stop) = tree.span(id);
    let inside = tree.text((start + 1, stop - 1));
    let quoted = tree.parent(id).is_some_and(|id| {
        matches!(tree.node(id), Node::Part(WordPart::Double(_)))
            || tree
                .parent(id)
                .is_some_and(|id| matches!(tree.node(id), Node::Heredoc(_)))
    });
    let mut escaped = false;
    let changes = inside.chars().any(|c| {
        let special = matches!(c, '$' | '`' | '\\') || (quoted && c == '"');
        let found = escaped && special;
        escaped = !escaped && c == '\\';
        found
    });
    let ends_in_comment = tree
        .within(id)
        .any(|id| matches!(tree.node(id), Node::Comment(_)) && tree.span(id).1 + 1 >= stop);
    let nested = tree.in_backquotes(start) && tree.escapes_before(start) > 0;
    let dollar = tree.text((0, start)).ends_with('$');
    let accent = tree.text((start, start + 1)) != "`" || tree.text((stop - 1, stop)) != "`";
    if accent || nested || dollar || changes || ends_in_comment {
        return None;
    }
    Some(if inside.starts_with('(') { "$( " } else { "$(" })
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    super::feed::check(lint);
    super::shapes::sums(lint);
    super::wording::translated(lint);
    super::arith::check(lint);
    let exits = super::status::stops_on_error(tree);
    let pipefail = super::status::has_option(tree, "pipefail");
    let lastpipe = super::status::has_option(tree, "lastpipe");
    let survives = super::status::has_option(tree, "execfail");
    let enabled = super::wording::Enabled::of(lint);
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Part(WordPart::Cmd(subst))
                if subst.form == SubstForm::Backquotes && !subst.stmts.is_empty() =>
            {
                let (start, stop) = tree.span(id);
                let depth = lint.depth(id);
                let fix = dollar_form(tree, id).map_or_else(Vec::new, |opening| {
                    vec![
                        Edit::head(start, 1, opening, depth),
                        Edit::tail(stop, 1, ")", depth),
                    ]
                });
                lint.fixable(
                    2006,
                    Severity::Style,
                    (start, stop),
                    "Write `$(...)` in place of backquotes.",
                    fix,
                );
            }
            Node::Command(Command::Call(_)) => {
                let cmd = Cmd::new(tree, id);
                super::expr::check(lint, &cmd);
                super::status::check(lint, &cmd, exits);
                super::trap::check(lint, &cmd);
                super::output::check(lint, &cmd);
                super::known::check(lint, &cmd);
                super::pipes::from_string(lint, &cmd);
                super::files::check(lint, &cmd);
                super::calls::check(lint, &cmd);
                super::order::prefix(lint, id);
                super::search::check(lint, &cmd);
                super::wording::call(lint, &cmd, &enabled);
            }
            Node::Command(Command::Decl(_)) => super::order::prefix(lint, id),
            Node::Command(Command::Case(_) | Command::While(_)) => super::cases::check(lint, id),
            Node::Command(Command::Binary(_)) => {
                super::pipes::check(lint, id, pipefail.then_some(exits));
                super::status::fallback(lint, id);
                super::streams::piped(lint, id);
                super::wording::piped(lint, id, &enabled);
                super::unread::piped(lint, id);
                super::order::length(lint, id);
            }
            Node::Redirect(_) => super::known::redirect(lint, id),
            Node::Command(Command::For(_)) => super::loops::check(lint, id),
            Node::Stmt(_) | Node::List(_) => {
                super::redirects::check(lint, id);
                super::shared::check(lint, id);
                super::unread::redirected(lint, id);
                super::order::replaced(lint, id, survives);
                super::wording::background(lint, id);
                if let Node::Stmt(stmt) = tree.node(id) {
                    super::streams::repeated(lint, stmt);
                }
            }
            _ => {}
        }
        super::status::code_test(lint, id);
        super::shapes::check(lint, id, lastpipe);
        super::cond::check(lint, id);
        super::nested::check(lint, id, exits);
        super::streams::captured(lint, id);
        super::wording::endless(lint, id);
    }
}
