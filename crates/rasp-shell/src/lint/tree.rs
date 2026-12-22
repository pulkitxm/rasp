use super::sourced::Library;
use crate::ast::{Command, File, Stmt, SubstForm, Word, WordPart};
use crate::pos::Pos;
use crate::walk::{Node, Visitor, walk_stmts};

pub(super) type Id = usize;

pub(super) struct Entry<'a> {
    pub(super) node: Node<'a>,
    parent: Id,
    next: Id,
    start: usize,
    stop: usize,
}

pub(super) struct Tree<'a> {
    pub(super) src: &'a str,
    lines: Vec<usize>,
    blocks: Vec<usize>,
    entries: Vec<Entry<'a>>,
    backquotes: Vec<Backquote>,
    main: usize,
}

struct Backquote {
    start: usize,
    stop: usize,
    quoted: bool,
}

struct Builder<'a> {
    library: &'a Library,
    reading: Vec<usize>,
    entries: Vec<Entry<'a>>,
    open: Vec<Id>,
}

const fn at(pos: Pos) -> usize {
    pos.offset() as usize
}

const BLOCK: usize = 10;
const MAX_ENTRIES: usize = 4 << 20;

fn count_chars(bytes: &[u8]) -> usize {
    bytes.iter().filter(|byte| **byte & 0xC0 != 0x80).count()
}

fn blocks(text: &str) -> Vec<usize> {
    let sizes = text.as_bytes().chunks(1 << BLOCK).map(count_chars);
    std::iter::once(0)
        .chain(sizes.scan(0, |total, size| {
            *total += size;
            Some(*total)
        }))
        .collect()
}

fn first_stmt(stmt: &Stmt) -> &Stmt {
    match &stmt.cmd {
        Some(Command::Binary(cmd)) => first_stmt(&cmd.x),
        _ => stmt,
    }
}

fn last_word(stmt: &Stmt) -> usize {
    let command = stmt.cmd.as_ref().map_or(0, |cmd| match cmd {
        Command::Binary(cmd) => last_word(&cmd.y),
        _ => at(cmd.end()),
    });
    stmt.redirs
        .iter()
        .map(|redir| at(redir.word.end()))
        .fold(command, usize::max)
}

pub(super) const fn advance(column: usize, c: char) -> usize {
    if c == '\t' {
        (column | 7) + 1
    } else {
        column + 1
    }
}

fn unescaped(chars: &[(usize, char)], quoted: bool) -> Vec<(usize, char)> {
    let mut out = Vec::with_capacity(chars.len());
    let mut chars = chars.iter().copied();
    while let Some((at, c)) = chars.next() {
        if c != '\\' {
            out.push((at, c));
            continue;
        }
        match chars.next() {
            Some((_, '\n')) => {}
            Some((at, next)) if matches!(next, '$' | '`' | '\\') || (quoted && next == '"') => {
                out.push((at, next));
            }
            Some(next) => out.extend([(at, c), next]),
            None => out.push((at, c)),
        }
    }
    out
}

fn span(node: Node<'_>) -> (usize, usize) {
    match node {
        Node::List(_) => (0, 0),
        Node::Stmt(stmt) => (at(stmt.position), at(stmt.end())),
        Node::Comment(comment) => (at(comment.hash), at(comment.end())),
        Node::Command(cmd) => (at(cmd.pos()), at(cmd.end())),
        Node::Assign(assign) => (at(assign.pos()), at(assign.end())),
        Node::Array(array) => (at(array.lparen), at(array.rparen) + 1),
        Node::Elem(elem) => (
            at(elem.pos()),
            elem.value
                .as_ref()
                .map_or_else(|| at(elem.pos()), |word| at(word.end())),
        ),
        Node::Redirect(redir) => (at(redir.pos()), at(redir.word.end())),
        Node::Heredoc(redir) => redir
            .body()
            .map_or((0, 0), |word| (at(word.pos()), at(word.end()))),
        Node::Word(word) => (at(word.pos()), at(word.end())),
        Node::Part(part) => (at(part.pos()), at(part.end())),
        Node::Lit(lit) => (at(lit.pos), at(lit.end)),
        Node::Arithm(expr) => (at(expr.pos()), at(expr.end())),
        Node::Test(expr) => (at(expr.pos()), at(expr.end())),
        Node::CaseItem(item) => (at(item.pos()), at(item.op_pos)),
    }
}

impl<'a> Builder<'a> {
    fn follow(&mut self, node: Node<'a>) {
        let library = self.library;
        if library.links.is_empty() || self.entries.len() > MAX_ENTRIES {
            return;
        }
        let Node::Command(Command::Call(call)) = node else {
            return;
        };
        let mut words = call.args.iter().skip(1);
        let Some(link) = words.find_map(|word| library.links.get(&at(word.pos()))) else {
            return;
        };
        if let Some(file) = library.files.get(*link)
            && !self.reading.contains(link)
        {
            self.reading.push(*link);
            walk_stmts(&file.stmts, &file.last, self);
            _ = self.reading.pop();
        }
    }
}

impl<'a> Visitor<'a> for Builder<'a> {
    fn enter(&mut self, node: Node<'a>) -> bool {
        let id = self.entries.len();
        let (start, stop) = span(node);
        self.entries.push(Entry {
            node,
            parent: self.open.last().copied().unwrap_or_default(),
            next: id + 1,
            start,
            stop,
        });
        self.open.push(id);
        true
    }

    fn leave(&mut self) {
        let next = self.entries.len();
        let Some(entry) = self.open.pop().and_then(|id| self.entries.get_mut(id)) else {
            return;
        };
        entry.next = next;
        let node = entry.node;
        self.follow(node);
    }
}

impl<'a> Tree<'a> {
    pub(super) fn new(src: &'a str, file: &'a File, library: &'a Library) -> Self {
        let mut builder = Builder {
            library,
            reading: Vec::new(),
            entries: Vec::new(),
            open: Vec::new(),
        };
        walk_stmts(&file.stmts, &file.last, &mut builder);
        let lines = std::iter::once(0)
            .chain(src.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        let mut tree = Self {
            src,
            lines,
            blocks: blocks(src),
            entries: builder.entries,
            backquotes: Vec::new(),
            main: library.main.unwrap_or(src.len()),
        };
        tree.backquotes = (0..tree.len())
            .filter_map(|id| tree.backquote(id))
            .collect();
        tree
    }

    pub(super) fn with_backquotes(mut self, quotes: &[(usize, usize, bool)]) -> Self {
        self.backquotes = quotes
            .iter()
            .map(|(start, stop, quoted)| Backquote {
                start: *start,
                stop: *stop,
                quoted: *quoted,
            })
            .collect();
        self
    }

    fn backquote(&self, id: Id) -> Option<Backquote> {
        let Node::Part(WordPart::Cmd(subst)) = self.node(id) else {
            return None;
        };
        if subst.form != SubstForm::Backquotes {
            return None;
        }
        let quoted = self
            .parent(id)
            .is_some_and(|id| matches!(self.node(id), Node::Part(WordPart::Double(_))));
        let left = at(subst.left);
        let escapes = self.src.get(left..)?.find('`')?;
        Some(Backquote {
            start: left + escapes + 1,
            stop: at(subst.right),
            quoted,
        })
    }

    fn line(&self, line: usize) -> &'a str {
        self.lines
            .get(line - 1)
            .and_then(|start| self.src.get(*start..))
            .and_then(|rest| rest.split('\n').next())
            .unwrap_or_default()
    }

    fn shown_column(&self, line: usize, target: usize) -> usize {
        let mut column = 0;
        let mut shown = 1;
        for c in self.line(line).chars() {
            if column + 1 >= target {
                return shown;
            }
            column = advance(column, c);
            shown += 1;
        }
        shown + target.saturating_sub(column + 1)
    }

    fn inside_backquotes(&self, offset: usize) -> Option<(usize, usize)> {
        let mut around = self
            .backquotes
            .iter()
            .filter(|quote| (quote.start..=quote.stop).contains(&offset));
        let mut quote = around.next()?;
        let mut chars: Vec<(usize, char)> = self
            .src
            .get(quote.start..=quote.stop)?
            .char_indices()
            .map(|(at, c)| (quote.start + at, c))
            .collect();
        let (mut line, column) = self.plain_position(quote.start);
        let mut column = 1 + self.line(line).chars().take(column - 1).fold(0, advance);
        loop {
            chars = unescaped(&chars, quote.quoted);
            let next = around.next();
            let until = next.map_or(offset, |next| next.start);
            let inside = chars.partition_point(|(at, _)| *at < until);
            for (_, c) in chars.drain(..inside) {
                if c == '\n' {
                    line += 1;
                    column = 1;
                } else {
                    column = 1 + advance(column - 1, c);
                }
            }
            let Some(next) = next else {
                return Some((line, self.shown_column(line, column)));
            };
            quote = next;
        }
    }

    pub(super) fn has_tests(&self) -> bool {
        (0..self.len()).any(|id| matches!(self.node(id), Node::Command(Command::TestDecl(_))))
    }

    pub(super) const fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn node(&self, id: Id) -> Node<'a> {
        self.entries
            .get(id)
            .map_or(Node::List(""), |entry| entry.node)
    }

    pub(super) fn parent(&self, id: Id) -> Option<Id> {
        let entry = self.entries.get(id)?;
        (id > 0).then_some(entry.parent)
    }

    pub(super) fn ancestors(&self, id: Id) -> impl Iterator<Item = Id> {
        std::iter::successors(self.parent(id), |id| self.parent(*id))
    }

    pub(super) fn after(&self, id: Id) -> Id {
        self.entries.get(id).map_or(id + 1, |entry| entry.next)
    }

    pub(super) fn children(&self, id: Id) -> impl Iterator<Item = Id> {
        let stop = self.after(id);
        std::iter::successors((id + 1 < stop).then_some(id + 1), move |id| {
            let next = self.after(*id);
            (next < stop).then_some(next)
        })
    }

    pub(super) fn follows(&self, stmt: Id) -> bool {
        self.children(stmt)
            .any(|id| matches!(self.node(id), Node::List(_)))
    }

    pub(super) fn within(&self, id: Id) -> std::ops::Range<Id> {
        id + 1..self.after(id)
    }

    pub(super) fn span(&self, id: Id) -> (usize, usize) {
        self.entries
            .get(id)
            .map_or((0, 0), |entry| (entry.start, entry.stop))
    }

    pub(super) fn joined(&self, stop: usize) -> usize {
        let rest = self.src.get(stop..).unwrap_or_default();
        stop + rest.len() - rest.trim_start_matches("\\\n").len()
    }

    pub(super) fn text(&self, (start, stop): (usize, usize)) -> &'a str {
        self.src.get(start..stop).unwrap_or_default()
    }

    pub(super) fn line_start(&self, offset: usize) -> usize {
        let line = self.lines.partition_point(|start| *start <= offset);
        self.lines
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn stop(&self, id: Id) -> usize {
        self.within(id)
            .map(|id| self.span(id).1)
            .filter(|stop| *stop <= self.main || self.span(id).0 > self.main)
            .fold(self.span(id).1, usize::max)
    }

    pub(super) fn statement(&self, id: Id) -> (usize, usize) {
        let Node::Stmt(stmt) = self.node(id) else {
            return self.span(id);
        };
        let stop = at(stmt.position).max(last_word(stmt));
        (at(stmt.position), self.after_blanks(stop))
    }

    pub(super) fn command(&self, id: Id) -> (usize, usize) {
        let (start, stop) = self.span(id);
        let Some(Node::Stmt(stmt)) = self.parent(id).map(|id| self.node(id)) else {
            return (start, stop);
        };
        let first = stmt.redirs.iter().map(|redir| at(redir.pos()));
        (first.fold(start, usize::min), last_word(stmt))
    }

    pub(super) fn function(&self, id: Id) -> (usize, usize) {
        let (start, stop) = self.span(id);
        let Node::Command(Command::Func(cmd)) = self.node(id) else {
            return (start, stop);
        };
        let body = first_stmt(&cmd.body).cmd.as_ref();
        (
            start,
            self.after_blanks(body.map_or(stop, |body| at(body.end()))),
        )
    }

    pub(super) fn after_blanks(&self, stop: usize) -> usize {
        let rest = self.src.get(stop..).unwrap_or_default();
        let mut tail = rest;
        loop {
            let next = tail.trim_start_matches([' ', '\t']);
            let next = next.strip_prefix("\\\n").unwrap_or(next);
            if next.len() == tail.len() {
                break;
            }
            tail = next;
        }
        if tail.starts_with('#') {
            tail = tail
                .find('\n')
                .and_then(|at| tail.get(at..))
                .unwrap_or_default();
        }
        stop + rest.len() - tail.len()
    }

    pub(super) fn position(&self, offset: usize) -> (usize, usize) {
        self.inside_backquotes(offset)
            .unwrap_or_else(|| self.plain_position(offset))
    }

    fn chars_before(&self, offset: usize) -> usize {
        let block = offset >> BLOCK;
        let inside = self.src.as_bytes().get(block << BLOCK..offset);
        self.blocks.get(block).copied().unwrap_or_default() + inside.map_or(0, count_chars)
    }

    fn plain_position(&self, offset: usize) -> (usize, usize) {
        let line = self.lines.partition_point(|start| *start <= offset);
        let start = self
            .lines
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or_default();
        let column = self.chars_before(offset) - self.chars_before(start);
        (line, column + 1)
    }

    pub(super) fn leads(&self, call: Id) -> bool {
        let first = self.words(call).next().map(|(id, _)| self.span(id).0);
        let assigned = self
            .children(call)
            .next()
            .is_some_and(|id| matches!(self.node(id), Node::Assign(_)));
        let redirected = self.parent(call).is_some_and(|stmt| {
            matches!(self.node(stmt), Node::Stmt(stmt) if stmt
                .redirs
                .iter()
                .any(|redir| Some(at(redir.pos())) < first))
        });
        !assigned && !redirected
    }

    pub(super) fn words(&self, id: Id) -> impl Iterator<Item = (Id, &'a Word)> {
        self.children(id).filter_map(|id| match self.node(id) {
            Node::Word(word) => Some((id, word)),
            _ => None,
        })
    }
}
