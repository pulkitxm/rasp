use std::collections::{HashMap, HashSet};

use super::super::super::flow::{arithm_name, is_assign_op, plain};
use super::super::super::shell::Shell;
use super::super::super::tree::{Id, Tree};
use super::super::super::words::{
    assign_name, is_field, is_name, literal, param_name, part_literal,
};
use super::bracket::{Operand, operands};
use super::flat::{continued, expands_to_files, searched_text};
use super::quoted::prefixes_command;
use super::tool::{Step, steps};
use super::{Lint, Severity, mark};
use crate::ast::{
    ArithmExpr, Assign, Command, DeclClause, Loop, Redirect, TestExpr, Word, WordPart,
};
use crate::lint::words::leading_text;
use crate::token::Token;
use crate::walk::Node;

const BUILTIN_ARRAYS: &[&str] = &[
    "BASH_ALIASES",
    "BASH_ARGC",
    "BASH_ARGV",
    "BASH_CMDS",
    "BASH_LINENO",
    "BASH_REMATCH",
    "BASH_SOURCE",
    "BASH_VERSINFO",
    "COMPREPLY",
    "COMP_WORDS",
    "COPROC",
    "DIRSTACK",
    "FUNCNAME",
    "GROUPS",
    "MAPFILE",
    "PIPESTATUS",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Array,
    Plain,
    Text { at: usize, append: bool },
}

#[derive(Clone, Copy)]
enum Declares {
    Nothing,
    Arrays,
    Values,
}

type Changes = Vec<(String, Change)>;

struct Arrays<'l, 't, 'a> {
    lint: &'l mut Lint<'t, 'a>,
    held: HashSet<String>,
    pending: HashMap<Id, Changes>,
    declaration: Option<(Id, Declares)>,
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let held = if lint.shell == Shell::Bash {
        BUILTIN_ARRAYS.iter().map(|&name| name.to_owned()).collect()
    } else {
        HashSet::new()
    };
    let mut arrays = Arrays {
        lint,
        held,
        pending: HashMap::new(),
        declaration: None,
    };
    for step in steps(tree) {
        match step {
            Step::Enter(id) => arrays.visit(tree, id),
            Step::Leave(id) => arrays.settle(id),
        }
    }
}

impl<'a> Arrays<'_, '_, 'a> {
    fn settle(&mut self, id: Id) {
        for (name, change) in self.pending.remove(&id).unwrap_or_default() {
            match change {
                Change::Array => {
                    _ = self.held.insert(name);
                }
                Change::Plain => {
                    _ = self.held.remove(&name);
                }
                Change::Text { at, append } => self.overwritten(&name, at, append),
            }
        }
    }

    fn overwritten(&mut self, name: &str, at: usize, append: bool) {
        if !self.held.contains(name) {
            return;
        }
        let (code, message) = if append {
            (
                2179,
                "This appends text to the first element only. Use `name+=(value)` to add an element.",
            )
        } else {
            (
                2178,
                "This variable was an array before, and only its first element is assigned here.",
            )
        };
        self.lint
            .span(code, Severity::Warning, (at, at + name.len()), message);
    }

    fn later(&mut self, id: Id, name: &str, change: Change) {
        if is_name(name) {
            self.pending
                .entry(id)
                .or_default()
                .push((name.to_owned(), change));
        }
    }

    fn visit(&mut self, tree: &Tree<'a>, id: Id) {
        match tree.node(id) {
            Node::Part(WordPart::Param(param)) => {
                let Some(name) = param_name(param) else {
                    return;
                };
                if param.simple() && !is_field(param) && self.held.contains(name) {
                    mark(
                        self.lint,
                        2128,
                        Severity::Warning,
                        id,
                        "Without an index this is only the first element of the array.",
                    );
                }
                if param.index.is_none()
                    && let Some(exp) = &param.exp
                    && matches!(exp.op, Token::Assgn | Token::ColAssgn)
                {
                    self.later(id, name, Change::Plain);
                }
            }
            Node::Assign(assign) => self.assign(tree, id, assign),
            Node::Arithm(expr) => self.arithm(id, expr),
            Node::Test(expr) => self.tested(tree, id, expr),
            Node::Redirect(redir) => self.redirect(id, redir),
            Node::Command(Command::TestDecl(_)) => {
                let names = ["lines", "stderr_lines"];
                self.held.extend(names.map(str::to_owned));
            }
            Node::Command(cmd) => self.command(tree, id, cmd),
            _ => {}
        }
    }

    fn declaration(&mut self, id: Id, decl: &DeclClause) -> Declares {
        if let Some((known, declares)) = self.declaration
            && known == id
        {
            return declares;
        }
        let variant = decl.variant.value.as_str();
        let flags = || decl.args.iter().filter_map(flag_word);
        let declares = if variant == "nameref" || shows(variant, flags()) {
            Declares::Nothing
        } else if declares_array(variant, flags()) {
            Declares::Arrays
        } else {
            Declares::Values
        };
        self.declaration = Some((id, declares));
        declares
    }

    fn assign(&mut self, tree: &Tree<'a>, id: Id, assign: &Assign) {
        let quoted = assign.value.as_ref().and_then(plain);
        let Some(name) = assign_name(assign).or_else(|| quoted.filter(|_| assign.naked)) else {
            return;
        };
        if prefixes_command(tree, id) {
            return;
        }
        let declaration = tree.parent(id).and_then(|parent| match tree.node(parent) {
            Node::Command(Command::Decl(decl)) => Some(self.declaration(parent, decl)),
            _ => None,
        });
        let declared = match declaration {
            Some(Declares::Nothing) => return,
            Some(Declares::Arrays) => true,
            Some(Declares::Values) | None => false,
        };
        let change = if assign.array.is_some() || assign.index.is_some() || declared {
            Change::Array
        } else if assign.naked {
            Change::Plain
        } else {
            Change::Text {
                at: tree.span(id).0,
                append: assign.append,
            }
        };
        self.later(tree.parent(id).unwrap_or(id), name, change);
    }

    fn arithm(&mut self, id: Id, expr: &ArithmExpr) {
        let target = match expr {
            ArithmExpr::Binary(expr) if is_assign_op(expr.op) => &expr.x,
            ArithmExpr::Unary(expr) if matches!(expr.op, Token::AddAdd | Token::SubSub) => &expr.x,
            _ => return,
        };
        if let ArithmExpr::Word(word) = target
            && let Some(name) = arithm_name(word)
        {
            self.later(id, name, Change::Plain);
        }
    }

    fn tested(&mut self, tree: &Tree<'a>, id: Id, expr: &TestExpr) {
        match expr {
            TestExpr::Unary(test) => {
                let name = matches!(test.op, Token::TsVarSet);
                if let TestExpr::Word(word) = &test.x
                    && (name || matches!(test.op, Token::TsEmpStr | Token::TsNempStr))
                {
                    self.checked(id, word, name);
                }
            }
            TestExpr::Word(word) => {
                let compared = tree.parent(id).is_some_and(|parent| {
                    matches!(
                        tree.node(parent),
                        Node::Test(TestExpr::Binary(test)) if !matches!(test.op, Token::AndAnd | Token::OrOr)
                    ) || matches!(
                        tree.node(parent),
                        Node::Test(TestExpr::Unary(test)) if test.op != Token::ExclMark
                    )
                });
                if !compared {
                    self.checked(id, word, false);
                }
            }
            _ => {}
        }
    }

    fn bracket(&mut self, tree: &Tree<'a>, id: Id, args: &[Word]) {
        let ids: Vec<Id> = tree.words(id).map(|(word, _)| word).collect();
        for operand in operands(args) {
            let (at, name) = match operand {
                Operand::Unary('v', at) => (at, true),
                Operand::Unary('n' | 'z', at) | Operand::Single(at) => (at, false),
                _ => continue,
            };
            if let (Some(id), Some(word)) = (ids.get(at), args.get(at)) {
                self.checked(*id, word, name);
            }
        }
    }

    fn checked(&mut self, id: Id, word: &Word, name: bool) {
        if name {
            let text = leading_text(word);
            let name = text.split('[').next().unwrap_or_default();
            self.later(id, name, Change::Plain);
            return;
        }
        let mut found = Vec::new();
        for part in &word.parts {
            match part {
                WordPart::Double(double) => found.extend(double.parts.iter()),
                part => found.push(part),
            }
        }
        for part in found {
            if let WordPart::Param(param) = part
                && let Some(name) = param_name(param)
            {
                self.later(id, name, Change::Plain);
            }
        }
    }

    fn redirect(&mut self, id: Id, redir: &Redirect) {
        let closes =
            matches!(redir.op, Token::DplIn | Token::DplOut) && plain(&redir.word) == Some("-");
        if let Some(name) = redir
            .fd
            .as_ref()
            .and_then(|fd| fd.value.strip_prefix('{')?.strip_suffix('}'))
            && !closes
        {
            self.later(id, name, Change::Plain);
        }
    }

    fn command(&mut self, tree: &Tree<'a>, id: Id, cmd: &'a Command) {
        match cmd {
            Command::Call(call) => {
                let mut args = call.args.as_slice();
                while let [first, rest @ ..] = args
                    && bare(first).as_deref() == Some("builtin")
                {
                    args = rest;
                }
                if let Some((name, args)) = args.split_first()
                    && let Some(name) = bare(name)
                {
                    self.declare(id, &name, args);
                }
                if args.first().and_then(plain) == Some("[") {
                    self.bracket(tree, id, args);
                }
                if let Some((name, args)) = args.split_first()
                    && let Some(name) = literal(name)
                {
                    self.builtin(tree, id, &name, args);
                }
            }
            Command::For(cmd) => {
                if let Loop::Words(iter) = &cmd.header
                    && let Some(name) = iter.names.first()
                {
                    _ = self.held.remove(&name.value);
                }
            }
            Command::Coproc(cmd) => {
                if let Some(name) = cmd.name.as_ref().and_then(plain) {
                    self.later(id, name, Change::Array);
                }
            }
            Command::Let(cmd) => {
                for expr in &cmd.exprs {
                    if let ArithmExpr::Word(word) = expr
                        && let Some(text) = plain(word)
                    {
                        for name in assigned_names(text) {
                            self.later(id, name, Change::Plain);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn declare(&mut self, id: Id, name: &str, args: &[Word]) {
        if !matches!(
            name,
            "declare" | "typeset" | "local" | "export" | "readonly"
        ) || shows(name, args.iter())
        {
            return;
        }
        let array = declares_array(name, args.iter());
        for word in args {
            if let Some(name) = plain(word) {
                let change = if array { Change::Array } else { Change::Plain };
                self.later(id, name, change);
            }
            let bare: String = word
                .parts
                .iter()
                .map_while(|part| match part {
                    WordPart::Lit(lit) => Some(lit.value.as_str()),
                    _ => None,
                })
                .collect();
            let Some((target, _)) = bare.split_once('=') else {
                continue;
            };
            let name = target.strip_suffix('+').unwrap_or(target);
            if let Some((name, _)) = name.split_once('[') {
                self.later(id, name, Change::Array);
            } else if array {
                self.later(id, name, Change::Array);
            } else {
                let change = Change::Text {
                    at: word.pos().offset() as usize,
                    append: target != name,
                };
                self.later(id, name, change);
            }
        }
    }

    fn builtin(&mut self, tree: &Tree<'a>, id: Id, name: &str, args: &'a [Word]) {
        match name {
            "read" => {
                for word in expanded_names(args) {
                    let span = (word.pos().offset() as usize, word.end().offset() as usize);
                    if continued(tree, span.1) != span.1 {
                        continue;
                    }
                    self.lint.span(
                        2229,
                        Severity::Warning,
                        span,
                        "This reads into the variable that the value names. Remove the `$` to read into this one.",
                    );
                }
                for (name, array) in read_names(args) {
                    let change = if array { Change::Array } else { Change::Plain };
                    self.later(id, name, change);
                }
            }
            "mapfile" | "readarray" => {
                let name = mapfile_name(args);
                self.later(id, name, Change::Array);
            }
            "run" => {
                self.later(id, "lines", Change::Array);
                if args
                    .iter()
                    .filter_map(plain)
                    .any(|flag| flag == "--separate-stderr")
                {
                    self.later(id, "stderr_lines", Change::Array);
                }
            }
            "getopts" | "wait" => {
                if let Some(name) = args.get(1).and_then(plain) {
                    self.later(id, name, Change::Plain);
                }
            }
            "printf" => {
                if let [flag, target, ..] = args
                    && plain(flag) == Some("-v")
                {
                    if let Some(name) = plain(target).filter(|name| is_name(name)) {
                        self.later(id, name, Change::Plain);
                    } else if !expands_to_files(target)
                        && let Some((name, _)) = leading_text(target).split_once('[')
                    {
                        let change = (name.to_owned(), Change::Array);
                        self.pending.entry(id).or_default().push(change);
                    }
                }
            }
            _ => {}
        }
    }
}

fn declares_array<'a>(name: &str, words: impl Iterator<Item = &'a Word>) -> bool {
    matches!(name, "declare" | "typeset") && has_letter(words, &['a', 'A'])
}

fn shows<'a>(name: &str, words: impl Iterator<Item = &'a Word>) -> bool {
    let letters: &[char] = match name {
        "declare" | "typeset" => &['f', 'F', 'p'],
        "export" => &['f'],
        "readonly" => &['f', 'p'],
        _ => return false,
    };
    has_letter(words, letters)
}

pub(super) fn bare(word: &Word) -> Option<String> {
    let lits = word
        .parts
        .iter()
        .all(|part| matches!(part, WordPart::Lit(_)));
    literal(word).filter(|_| lits)
}

pub(super) fn flag_word(arg: &Assign) -> Option<&Word> {
    arg.value.as_ref().filter(|_| arg.naked)
}

pub(super) fn has_letter<'a>(words: impl Iterator<Item = &'a Word>, letters: &[char]) -> bool {
    words
        .map(|word| flag_text(&word.parts))
        .take_while(|text| text != "--")
        .any(|text| {
            let long = text.starts_with("--");
            text.starts_with('-') && text.contains(letters) && (!long || text.chars().count() == 3)
        })
}

fn flag_text(parts: &[WordPart]) -> String {
    parts
        .iter()
        .map(|part| match part {
            WordPart::Double(double) if double.dollar => String::new(),
            WordPart::Double(double) => flag_text(&double.parts),
            WordPart::Param(_) | WordPart::Cmd(_) | WordPart::Arithm(_) => "$A".to_owned(),
            part => part_literal(part, false).unwrap_or_default(),
        })
        .collect()
}

fn assigned_names(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| c.is_ascii_alphabetic() || c == '_') {
        let (before, from) = rest.split_at(start);
        let end = from
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(from.len());
        let (name, after) = from.split_at(end);
        let next = after.trim_start();
        let operator = next.trim_start_matches(['+', '-', '*', '/', '%', '&', '|', '^', '<', '>']);
        let assigns = operator.starts_with('=') && !operator.starts_with("==");
        if assigns
            || next.starts_with("++")
            || next.starts_with("--")
            || before.trim_end().ends_with("++")
            || before.trim_end().ends_with("--")
        {
            found.push(name);
        }
        rest = after;
    }
    found
}

struct Options<'a> {
    flags: Vec<(char, Option<&'a Word>)>,
    others: Vec<&'a Word>,
}

fn options<'a>(args: &'a [Word], plain_flags: &str, valued: &str) -> Option<Options<'a>> {
    let mut found = Options {
        flags: Vec::new(),
        others: Vec::new(),
    };
    let mut args = args.iter();
    while let Some(word) = args.next() {
        let text = searched_text(word);
        if text == "--" {
            found.others.extend(args);
            return Some(found);
        }
        let Some(flags) = text.strip_prefix('-').filter(|flags| !flags.is_empty()) else {
            found.others.push(word);
            continue;
        };
        let mut flags = flags.chars();
        while let Some(flag) = flags.next() {
            if valued.contains(flag) {
                let inline = flags.next().is_some();
                let value = if inline { None } else { Some(args.next()?) };
                found.flags.push((flag, value));
                break;
            }
            if !plain_flags.contains(flag) {
                return None;
            }
            found.flags.push((flag, None));
        }
    }
    Some(found)
}

fn read_names(args: &[Word]) -> Vec<(&str, bool)> {
    if let Some(options) = options(args, "erEs", "ainNptu") {
        let array = options.flags.iter().find(|(flag, _)| *flag == 'a');
        match array {
            Some((_, Some(value))) if plain(value).is_some() => {
                return plain(value).map(|name| (name, true)).into_iter().collect();
            }
            Some(_) => {}
            None => return targets(options.others),
        }
    }
    let last = args
        .iter()
        .rposition(|word| literal(word).is_some_and(|text| text.starts_with('-')));
    targets(args.iter().skip(last.map_or(0, |last| last + 1)))
}

fn expanded_names(args: &[Word]) -> Vec<&Word> {
    let Some(options) = options(args, "erEs", "ainNptu") else {
        return Vec::new();
    };
    let array = options
        .flags
        .into_iter()
        .filter(|(flag, _)| *flag == 'a')
        .filter_map(|(_, value)| value);
    options
        .others
        .into_iter()
        .chain(array)
        .filter(|word| {
            let part = match word.parts.as_slice() {
                [WordPart::Double(double)] => double.parts.as_slice(),
                parts => parts,
            };
            matches!(
                part,
                [WordPart::Param(param)] if param.simple() && !is_field(param) && param_name(param).is_some_and(is_name)
            )
        })
        .collect()
}

fn targets<'a>(words: impl IntoIterator<Item = &'a Word>) -> Vec<(&'a str, bool)> {
    words
        .into_iter()
        .filter_map(plain)
        .map(|name| (name, false))
        .collect()
}

fn mapfile_name(args: &[Word]) -> &str {
    options(args, "t", "dnOsuCc")
        .and_then(|options| options.others.into_iter().find_map(plain))
        .unwrap_or("MAPFILE")
}
