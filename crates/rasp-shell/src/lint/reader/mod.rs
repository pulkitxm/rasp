mod arithmetic;
mod command;
mod compound;
mod directive;
mod heredoc;
mod notes;
mod quotes;
mod repair;
mod sourced;
mod test;
mod word;

use repair::Repairs;
use std::collections::{HashMap, HashSet};

use super::directive::Directives;
use super::shell::Named;
use super::{Raw, Severity};
use heredoc::Heredoc;

const MAX_DEPTH: u32 = 8_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    Whole,
    Stopped(usize),
    Broken,
}

pub(super) struct Shebang {
    pub(super) line: String,
    pub(super) stop: usize,
}

pub(super) struct Reading {
    pub(super) notes: Vec<Raw>,
    pub(super) directives: Directives,
    pub(super) end: End,
    pub(super) backquotes: Vec<(usize, usize, bool)>,
    pub(super) shebang: Option<Shebang>,
    pub(super) repairs: Repairs,
    pub(super) wanted: HashMap<usize, Wanted>,
    pub(super) too_deep: bool,
}

pub(super) struct Wanted {
    pub(super) path: String,
    pub(super) folders: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
struct Fail {
    at: usize,
    inner: Option<usize>,
    outer: Option<usize>,
}

type Res<T> = Result<T, Fail>;

struct Text {
    chars: Vec<char>,
    offsets: Vec<usize>,
}

pub(super) const UNREAD: [u16; 15] = [
    1001, 1012, 1037, 1063, 1087, 1090, 1091, 1102, 1103, 1105, 1107, 1125, 1144, 1145, 1146,
];

struct Reader {
    text: Text,
    at: usize,
    depth: u32,
    max_depth: u32,
    too_deep: bool,
    nested: usize,
    maps: HashSet<String>,
    separated: bool,
    open: Vec<usize>,
    notes: Vec<Raw>,
    heredocs: Vec<Heredoc>,
    directives: Directives,
    backquotes: Vec<(usize, usize, bool)>,
    shebang: Option<Shebang>,
    commands_at: HashMap<usize, Fail>,
    literal_braces: HashSet<usize>,
    simple_coprocs: HashSet<usize>,
    open_coprocs: Vec<usize>,
    unclosed_braces: HashMap<usize, Fail>,
    broken_brace: Option<(usize, Fail)>,
    broken_word: Option<(usize, Fail)>,
    broken_key: Option<Fail>,
    expansions: HashMap<usize, usize>,
    sums: HashMap<(usize, usize), bool>,
    rereads: u32,
    sources: Vec<String>,
    folders: Vec<String>,
    wanted: HashMap<usize, Wanted>,
    repairs: Repairs,
    config: bool,
    named: Named,
}

pub(super) struct Settings {
    pub(super) folders: Vec<String>,
    pub(super) directives: Directives,
    pub(super) source: Option<String>,
    pub(super) notes: Vec<Raw>,
}

pub(super) fn settings(text: &str) -> Settings {
    let mut reader = Reader::new(text);
    reader.config = true;
    match reader.config() {
        Ok((source, folders)) => Settings {
            directives: reader.directives,
            source,
            folders,
            notes: reader.notes,
        },
        Err(fail) => {
            reader.forget(0, &UNREAD);
            reader.note_offsets(1134, fail.at, fail.at);
            Settings {
                directives: Directives::default(),
                source: None,
                folders: Vec::new(),
                notes: reader.notes,
            }
        }
    }
}

pub(super) fn read(
    text: &str,
    source: Option<String>,
    folders: Vec<String>,
    named: Named,
    max_nesting: u32,
) -> Reading {
    let mut reader = Reader::new(text);
    reader.max_depth = max_nesting.min(MAX_DEPTH);
    reader.named = named;
    reader.sources.extend(source);
    reader.folders = folders;
    reader.visible_nulls(text);
    let end = reader.file();
    reader.directives.annotated.sort_unstable();
    reader.directives.resolved.sort_unstable();
    Reading {
        notes: reader.notes,
        directives: reader.directives,
        end,
        backquotes: reader.backquotes,
        shebang: reader.shebang,
        repairs: reader.repairs,
        wanted: reader.wanted,
        too_deep: reader.too_deep,
    }
}

pub(super) fn is_sum(text: &str) -> bool {
    let mut reader = Reader::new(text);
    reader.arithmetic_sequence().is_ok() && reader.done()
}

fn maps(text: &str) -> HashSet<String> {
    let mut found = HashSet::new();
    for command in text.split(['\n', ';', '&', '|', '(', ')', '{', '}']) {
        let mut words = command.split_ascii_whitespace();
        if !words.any(|word| matches!(word, "declare" | "typeset" | "local" | "readonly")) {
            continue;
        }
        let mut keyed = false;
        for word in words {
            if let Some(flags) = word.strip_prefix('-') {
                keyed |= flags.contains('A');
            } else if keyed {
                let name = word.split(['=', '+']).next().unwrap_or(word);
                _ = found.insert(name.to_owned());
            }
        }
    }
    found
}

const fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t')
}

const fn is_wide_space(c: char) -> bool {
    matches!(
        c,
        '\u{a0}' | '\u{2000}'..='\u{200b}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

const fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

const fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

impl Reader {
    fn new(text: &str) -> Self {
        let mut offsets: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        offsets.push(text.len());
        Self {
            text: Text {
                chars: text.chars().collect(),
                offsets,
            },
            at: 0,
            depth: 0,
            max_depth: MAX_DEPTH,
            too_deep: false,
            nested: 0,
            maps: maps(text),
            separated: true,
            open: Vec::new(),
            notes: Vec::new(),
            heredocs: Vec::new(),
            directives: Directives::default(),
            backquotes: Vec::new(),
            shebang: None,
            commands_at: HashMap::new(),
            literal_braces: HashSet::new(),
            simple_coprocs: HashSet::new(),
            open_coprocs: Vec::new(),
            unclosed_braces: HashMap::new(),
            broken_brace: None,
            broken_word: None,
            broken_key: None,
            expansions: HashMap::new(),
            sums: HashMap::new(),
            rereads: 0,
            sources: Vec::new(),
            folders: Vec::new(),
            wanted: HashMap::new(),
            repairs: Repairs::default(),
            config: false,
            named: Named::default(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.look(0)
    }

    fn look(&self, ahead: usize) -> Option<char> {
        self.text.chars.get(self.at + ahead).copied()
    }

    fn char_at(&self, at: usize) -> Option<char> {
        self.text.chars.get(at).copied()
    }

    fn rest(&self) -> &[char] {
        self.text.chars.get(self.at..).unwrap_or_default()
    }

    fn slice(&self, start: usize, stop: usize) -> &[char] {
        self.text.chars.get(start..stop).unwrap_or_default()
    }

    const fn done(&self) -> bool {
        self.at >= self.text.chars.len()
    }

    const fn end_at(&self) -> usize {
        self.text.chars.len()
    }

    fn sees(&self, text: &str) -> bool {
        let mut chars = self.rest().iter();
        text.chars().all(|c| chars.next() == Some(&c))
    }

    fn eat(&mut self, text: &str) -> bool {
        let found = self.sees(text);
        if found {
            self.at += text.chars().count();
        }
        found
    }

    fn eat_while(&mut self, test: impl Fn(char) -> bool) -> usize {
        let count = self.rest().iter().take_while(|c| test(**c)).count();
        self.at += count;
        count
    }

    fn offset(&self, at: usize) -> usize {
        self.text
            .offsets
            .get(at)
            .or_else(|| self.text.offsets.last())
            .copied()
            .unwrap_or_default()
    }

    fn note(&mut self, code: u16, start: usize, stop: usize) {
        let (start, stop) = (self.offset(start), self.offset(stop));
        self.note_offsets(code, start, stop);
    }

    fn note_at(&mut self, code: u16, at: usize) {
        self.note(code, at, at);
    }

    fn note_offsets(&mut self, code: u16, start: usize, stop: usize) {
        let (severity, message) = notes::describe(code);
        self.notes.push(Raw {
            code,
            severity,
            start,
            stop,
            message: message.to_owned(),
            fix: Vec::new(),
        });
    }

    fn fail_at(&self, at: usize) -> Fail {
        let body = self.directive_body().filter(|_| at == self.at);
        let at = body.unwrap_or(at);
        let mut open = self.open.iter().rev().copied();
        Fail {
            at: self.offset(at),
            inner: open.next(),
            outer: open.next(),
        }
    }

    fn fail(&self) -> Fail {
        let ahead = usize::from(matches!(self.peek(), Some('<' | '>')));
        self.fail_at(self.at + ahead)
    }

    fn within<T>(&mut self, start: usize, read: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        let start = self.offset(start);
        self.within_offset(start, read)
    }

    fn within_offset<T>(&mut self, start: usize, read: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        self.open.push(start);
        let read = self.deeper(read);
        _ = self.open.pop();
        read
    }

    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        if self.depth >= self.max_depth {
            self.too_deep = true;
            return Err(self.fail());
        }
        self.depth += 1;
        let read = read(self);
        self.depth -= 1;
        read
    }

    fn report(&mut self, fail: Fail) {
        let fail = self
            .broken_brace
            .filter(|(start, brace)| {
                let same = brace.at == fail.at && brace.inner == fail.inner;
                same && fail.outer.is_none_or(|outer| outer < *start)
            })
            .or_else(|| self.broken_word.filter(|(start, _)| *start == fail.at))
            .map_or(fail, |(_, earlier)| earlier);
        self.note_offsets(1072, fail.at, fail.at);
        if let Some(inner) = fail.inner {
            self.note_offsets(1073, inner, inner);
        }
        if let Some(outer) = fail.outer {
            self.note_offsets(1009, outer, outer);
        }
    }

    fn attempt<T>(&mut self, read: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        let (at, notes, heredocs, backquotes) = (
            self.at,
            self.notes.len(),
            self.heredocs.len(),
            self.backquotes.len(),
        );
        let open = self.open.len();
        let repairs = self.repairs.lengths();
        let read = read(self);
        if read.is_err() {
            self.open.truncate(open);
            self.repairs.truncate(repairs);
            self.at = at;
            let tail = self.notes.split_off(notes.min(self.notes.len()));
            self.notes
                .extend(tail.into_iter().filter(|note| note.code == 1106));
            self.heredocs.truncate(heredocs);
            self.backquotes.truncate(backquotes);
        }
        read
    }

    fn file(&mut self) -> End {
        self.first_line();
        let end = self.whole_script();
        let fail = self.broken_key.filter(|_| end != End::Broken);
        fail.map_or(end, |fail| self.broken(fail))
    }

    fn whole_script(&mut self) -> End {
        match self.script(true) {
            Ok(()) if self.done() => End::Whole,
            Ok(()) => {
                let at = self.offset(self.at);
                if !self.heredocs.is_empty() {
                    if let Err(fail) = self.leftover_line() {
                        return self.broken(fail);
                    }
                    if self.done() {
                        return End::Stopped(at);
                    }
                }
                self.leftover();
                End::Stopped(at)
            }
            Err(fail) => self.broken(fail),
        }
    }

    fn broken(&mut self, fail: Fail) -> End {
        self.report(fail);
        self.forget(0, &UNREAD);
        End::Broken
    }

    fn leftover_line(&mut self) -> Res<()> {
        let word = self.closing_word().map(str::len);
        let bare = word.is_some_and(|length| self.look(length) == Some('\n'));
        self.rest_of_line();
        _ = self.eat("\r");
        self.at = (self.at + 1).min(self.end_at());
        let first = self.heredocs.first().map(Heredoc::context);
        let first = first.filter(|_| !(bare && self.done()));
        self.heredoc_bodies().map_err(|mut fail| {
            if let (None, Some((op, outer))) = (fail.inner, first) {
                fail.inner = Some(op);
                fail.outer = outer;
            }
            fail
        })
    }

    fn forget(&mut self, from: usize, codes: &[u16]) {
        let tail = self.notes.split_off(from.min(self.notes.len()));
        self.notes
            .extend(tail.into_iter().filter(|note| !codes.contains(&note.code)));
    }

    fn first_line(&mut self) {
        if self.sees("\u{feff}") {
            self.note_at(1082, 0);
            self.at += 1;
        }
        let start = self.at;
        if let Some(stop) = self.shebang(true) {
            self.at = stop;
            return;
        }
        let first = self.rest();
        if first.first() == Some(&'#')
            && first.iter().skip(1).find(|c| !is_space(**c)) == Some(&'/')
        {
            self.note_at(1113, start + 1);
        }
        loop {
            let line = self.at;
            _ = self.eat_while(is_space);
            let is_blank = self.sees("\n") || self.sees("\r\n");
            if !is_blank && self.peek() != Some('#') {
                break;
            }
            self.at = line;
            if line > start && self.shebang(false).is_some() {
                self.at = start;
                while self.at < line {
                    self.rest_of_line();
                    if !matches!(self.newline(), Ok(true)) {
                        return;
                    }
                }
                self.note_at(1128, line);
                return;
            }
            _ = self.eat_while(|c| c != '\n');
            self.at += 1;
        }
        self.at = start;
    }

    fn shebang(&mut self, first: bool) -> Option<usize> {
        let start = self.at;
        let indent = self.eat_while(is_space);
        let hash = self.at;
        let mut note = None;
        if self.eat("!#") && first && indent == 0 {
            note = Some((1084, start, start + 2));
        } else if !self.eat("#!") {
            let commented = self.eat("#");
            let gap = self.eat_while(is_space);
            let bang = self.eat("!");
            _ = self.eat_while(is_space);
            if !bang || self.peek() != Some('/') || (!commented && (!first || indent + gap > 0)) {
                self.at = start;
                return None;
            }
            note = Some(if commented {
                (1115, hash + 1, hash + 1)
            } else {
                (1104, start, start)
            });
        }
        let body = self.at;
        self.rest_of_line();
        self.shebang = Some(Shebang {
            line: self.slice(body, self.at).iter().collect(),
            stop: self.offset(self.at),
        });
        if indent > 0 {
            self.note_at(1114, start);
        }
        if let Some((code, start, stop)) = note {
            self.note(code, start, stop);
        }
        let stop = self.at;
        self.at = start;
        Some(stop)
    }

    fn leftover(&mut self) {
        let at = self.at;
        if self.peek() == Some('(') {
            self.note_at(1088, at);
        } else if matches!(self.peek(), Some(')' | '}')) || self.sees(";;") {
            self.note_at(1089, at);
        } else if let Some(word) = self.closing_word() {
            self.note_at(1089, at);
            _ = self.keyword(word);
        } else {
            self.note_at(1070, at);
        }
    }
}
