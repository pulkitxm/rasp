use std::borrow::Cow;
use std::collections::BTreeSet;

use crate::ast::{Command, File, Redirect, Stmt, Word, WordPart};
use crate::token::Token;
use crate::walk::{Node, Visitor, walk, walk_stmts};

const LINE_READERS: [&str; 13] = [
    "awk", "egrep", "fgrep", "gawk", "grep", "head", "mawk", "nawk", "perl", "python", "python3",
    "sed", "tail",
];

const LINE_COUNTERS: [&str; 7] = ["awk", "gawk", "head", "mawk", "nawk", "sed", "tail"];

const BYTE_READERS: [&str; 9] = [
    "b2sum",
    "cksum",
    "cmp",
    "dd",
    "md5sum",
    "sha1sum",
    "sha256sum",
    "sha512sum",
    "sum",
];

const NAME_READERS: [&str; 11] = [
    "[", "basename", "cd", "dirname", "echo", "ls", "printf", "readlink", "realpath", "sudo",
    "test",
];

fn may_read_itself(text: &str) -> bool {
    ["$0", "${0", "BASH_SOURCE"]
        .iter()
        .any(|name| text.contains(name))
}

pub(crate) struct OwnLines {
    reads: Vec<Read>,
    data: Option<String>,
}

impl OwnLines {
    pub(crate) fn of(file: &File, text: &str) -> Option<Self> {
        if !may_read_itself(text) {
            return None;
        }
        let mut finder = Finder::default();
        walk_stmts(&file.stmts, &file.last, &mut finder);
        let data = data(file, text).filter(|_| finder.hands_itself_on);
        Some(Self {
            data: data.map(str::to_owned),
            reads: finder.reads,
        })
    }

    pub(crate) fn stay_the_same(&self, before: &str, after: &str) -> bool {
        self.data
            .as_ref()
            .is_none_or(|data| after.trim_end().ends_with(data.as_str()))
            && self
                .reads
                .iter()
                .all(|read| read.sees_the_same(before, after, self.data.is_some()))
    }
}

fn data<'a>(file: &File, text: &'a str) -> Option<&'a str> {
    let last = file.stmts.iter().find(|stmt| ends_the_script(stmt))?;
    let end = usize::try_from(last.end().offset()).ok()?;
    let rest = text.get(end..)?;
    let (_, data) = rest.split_at_checked(rest.find('\n')?)?;
    let data = data.trim_end();
    (!data.is_empty()).then_some(data)
}

fn ends_the_script(stmt: &Stmt) -> bool {
    let Some(Command::Call(call)) = &stmt.cmd else {
        return false;
    };
    !stmt.background
        && match call.args.first().and_then(Word::lit).as_deref() {
            Some("exit") => true,
            Some("exec") => call.args.len() > 1,
            _ => false,
        }
}

#[derive(Default)]
struct Finder {
    names: BTreeSet<String>,
    reads: Vec<Read>,
    hands_itself_on: bool,
}

struct Read {
    commands: Vec<String>,
    words: String,
}

impl Visitor for Finder {
    fn enter(&mut self, node: Node<'_>) -> bool {
        match node {
            Node::Assign(assign) => {
                if let (Some(name), Some(value)) = (&assign.name, &assign.value)
                    && self.is_itself(value)
                {
                    _ = self.names.insert(name.value.to_string());
                }
            }
            Node::Stmt(stmt) => {
                self.hands_itself_on |= self.goes_to_a_command(stmt);
                let mut commands = Vec::new();
                let commands = if matches!(stmt.cmd, Some(Command::Binary(_))) {
                    pipeline(stmt, &mut commands);
                    commands.as_slice()
                } else {
                    &[stmt]
                };
                if commands.iter().any(|stmt| self.reads_itself(stmt)) {
                    self.reads.push(Read::of(commands));
                }
            }
            _ => {}
        }
        true
    }

    fn leave(&mut self) {}
}

fn pipeline<'a>(stmt: &'a Stmt, commands: &mut Vec<&'a Stmt>) {
    if let Some(Command::Binary(binary)) = &stmt.cmd
        && matches!(binary.op, Token::Or | Token::OrAnd)
    {
        pipeline(&binary.x, commands);
        pipeline(&binary.y, commands);
    } else {
        commands.push(stmt);
    }
}

fn args(stmt: &Stmt) -> &[Word] {
    let Some(Command::Call(call)) = &stmt.cmd else {
        return &[];
    };
    match call.args.first().and_then(Word::lit).as_deref() {
        Some("exec" | "command") => call.args.get(1..).unwrap_or_default(),
        _ => &call.args,
    }
}

fn name(stmt: &Stmt) -> Option<Cow<'_, str>> {
    let word = args(stmt).first()?;
    if let [WordPart::Param(param)] = word.parts.as_slice() {
        return Some(param.param.as_ref()?.value.as_str().to_lowercase().into());
    }
    let name = word.lit()?;
    if !name.contains('/') {
        return Some(name);
    }
    let last = name.rsplit('/').next().unwrap_or_default();
    Some(last.to_owned().into())
}

impl Finder {
    fn goes_to_a_command(&self, stmt: &Stmt) -> bool {
        self.reads_itself(stmt)
            || (name(stmt).is_none_or(|name| !NAME_READERS.contains(&&*name))
                && args(stmt).iter().skip(1).any(|word| self.is_itself(word)))
    }

    fn reads_itself(&self, stmt: &Stmt) -> bool {
        let from = |redir: &Redirect| {
            matches!(redir.op, Token::RdrIn | Token::RdrInOut) && self.is_itself(&redir.word)
        };
        let reader = name(stmt).is_some_and(|name| {
            name == "cat" || LINE_READERS.contains(&&*name) || BYTE_READERS.contains(&&*name)
        });
        stmt.redirs.iter().any(from)
            || (reader && args(stmt).iter().skip(1).any(|word| self.is_itself(word)))
    }

    fn is_itself(&self, word: &Word) -> bool {
        self.ends_with_itself(&word.parts)
    }

    fn ends_with_itself(&self, parts: &[WordPart]) -> bool {
        let is_pattern = parts
            .iter()
            .rev()
            .nth(1)
            .is_some_and(|part| matches!(part, WordPart::Lit(lit) if lit.value.ends_with('^')));
        !is_pattern && parts.last().is_some_and(|part| self.part_is_itself(part))
    }

    fn part_is_itself(&self, part: &WordPart) -> bool {
        match part {
            WordPart::Double(quoted) => self.ends_with_itself(&quoted.parts),
            WordPart::Param(param) => param.param.as_ref().is_some_and(|name| {
                matches!(name.value.as_str(), "0" | "BASH_SOURCE")
                    || self.names.contains(name.value.as_str())
            }),
            WordPart::Cmd(subst) => subst.stmts.last().is_some_and(|stmt| {
                matches!(
                    name(stmt).as_deref(),
                    Some("basename" | "readlink" | "realpath")
                ) && args(stmt).iter().skip(1).any(|word| self.is_itself(word))
            }),
            _ => false,
        }
    }
}

#[derive(Default)]
struct Literals(String);

impl Visitor for Literals {
    fn enter(&mut self, node: Node<'_>) -> bool {
        if let Node::Part(part) = node {
            match part {
                WordPart::Lit(lit) => self.0.push_str(&lit.value),
                WordPart::Single(quoted) => self.0.push_str(&quoted.value),
                _ => {}
            }
        }
        matches!(
            node,
            Node::Word(_)
                | Node::Part(WordPart::Double(_) | WordPart::Lit(_) | WordPart::Single(_))
        )
    }

    fn leave(&mut self) {}
}

impl Read {
    fn of(commands: &[&Stmt]) -> Self {
        let mut literals = Literals::default();
        for word in commands.iter().flat_map(|stmt| args(stmt).iter().skip(1)) {
            walk(Node::Word(word), &mut literals);
            literals.0.push(' ');
        }
        Self {
            commands: commands
                .iter()
                .filter_map(|stmt| name(stmt))
                .map(Cow::into_owned)
                .collect(),
            words: literals.0,
        }
    }

    fn runs(&self, names: &[&str]) -> bool {
        self.commands
            .iter()
            .any(|command| names.contains(&command.as_str()))
    }

    fn line_numbers(&self) -> Vec<usize> {
        if !self.runs(&LINE_COUNTERS) {
            return Vec::new();
        }
        let plain = self.runs(&["head", "tail"]);
        let mut numbers = Vec::new();
        let mut rest = self.words.as_str();
        let mut previous = ' ';
        while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
            let (before, from) = rest.split_at(at);
            let end = from
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(from.len());
            let (digits, after) = from.split_at(end);
            previous = before.chars().next_back().unwrap_or(previous);
            let address = previous.is_whitespace() || ";,=<>!(-".contains(previous);
            if plain || (address && !after.starts_with('}')) {
                numbers.push(digits.parse().unwrap_or(usize::MAX));
            }
            previous = '0';
            rest = after;
        }
        numbers
    }

    fn lines_with_numbers_stay(&self, before: &str, after: &str, numbers: &[usize]) -> bool {
        let most = numbers.iter().copied().max().unwrap_or_default();
        let least = if self.runs(&["head"]) {
            1
        } else {
            numbers.iter().copied().min().unwrap_or_default().max(1)
        };
        let tail = self.runs(&["tail"]);
        let seen = |text: &str| -> Vec<String> {
            let lines: Vec<&str> = text.trim_end().lines().collect();
            let range = if tail && !self.words.contains('+') {
                lines.len().saturating_sub(most)..lines.len()
            } else if tail || self.words.contains(",$") {
                least.saturating_sub(1)..lines.len()
            } else {
                least.saturating_sub(1)..most.min(lines.len())
            };
            let lines = lines.get(range).unwrap_or_default();
            lines.iter().map(|line| (*line).to_owned()).collect()
        };
        seen(before) == seen(after)
    }

    fn sees_the_same(&self, before: &str, after: &str, has_data: bool) -> bool {
        let counts_bytes = self.runs(&["head", "tail"]) && self.words.contains("-c");
        if self.runs(&BYTE_READERS) || counts_bytes {
            return false;
        }
        if self.words.contains("LINENO") {
            return true;
        }
        let numbers = self.line_numbers();
        let only_comments = self.words.contains('#');
        if !numbers.is_empty() {
            if !self.lines_with_numbers_stay(before, after, &numbers) {
                return false;
            }
            if !only_comments {
                return true;
            }
        }
        if has_data || !self.runs(&LINE_READERS) {
            return true;
        }
        let outer = |text: &str| -> Vec<String> {
            text.lines()
                .filter(|line| !line.is_empty() && !line.starts_with([' ', '\t']))
                .filter(|line| !only_comments || line.starts_with('#'))
                .map(str::to_owned)
                .collect()
        };
        outer(before) == outer(after)
    }
}
