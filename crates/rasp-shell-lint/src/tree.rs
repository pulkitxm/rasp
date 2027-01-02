use rasp_shell::ast::{
    ArithmExpr, ArrayElem, ArrayExpr, Assign, CaseItem, Command, File, IfClause, Loop, LoopBody,
    ParamExp, Redirect, Stmt, TestExpr, Word, WordPart,
};
use rasp_shell::{Pos, Token};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(u32);

impl Id {
    pub const ROOT: Self = Self(0);

    #[cfg(test)]
    pub(crate) const fn at(index: u32) -> Self {
        Self(index)
    }

    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Node<'a> {
    File(&'a File),
    Stmt(&'a Stmt),
    Command(&'a Command),
    Elif(&'a IfClause),
    Assign(&'a Assign),
    Array(&'a ArrayExpr),
    Elem(&'a ArrayElem),
    Redirect(&'a Redirect),
    Word(&'a Word),
    Part(&'a WordPart),
    Arithm(&'a ArithmExpr),
    Test(&'a TestExpr),
    Item(&'a CaseItem),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Script,
    Block,
    Always,
    Subshell,
    Condition,
    Then,
    Else,
    LoopCondition,
    LoopBody,
    CaseBody,
    CommandSubst,
    ProcessSubst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    File,
    Stmt(Place),
    Command,
    Left,
    Right,
    FunctionBody,
    Timed,
    Coprocess,
    BatsBody,
    Elif,
    Arg(u32),
    Assign,
    DeclArg(u32),
    Value,
    Array,
    Index,
    Elem,
    Redirect,
    Target,
    Heredoc,
    ForItem,
    CaseWord,
    Item,
    Pattern,
    Count,
    Name,
    Part,
    Quoted,
    TestWord,
    TestGroup,
    TestLeft,
    TestRight,
    ParamNested,
    ParamIndex,
    SliceOffset,
    SliceLength,
    ReplaceFrom,
    ReplaceTo,
    ParamWord(Token),
    Arithm,
}

#[derive(Debug, Clone, Copy)]
struct Entry<'a> {
    node: Node<'a>,
    role: Role,
    parent: Id,
    after: u32,
}

#[derive(Debug, Default)]
pub struct Tree<'a> {
    entries: Vec<Entry<'a>>,
    starts: Vec<u32>,
}

impl<'a> Tree<'a> {
    pub(crate) fn new(files: impl IntoIterator<Item = &'a File>) -> Self {
        let mut tree = Self::default();
        for file in files {
            let start = tree.next();
            tree.starts.push(start.0);
            tree.add(Node::File(file), Role::File, start, |tree, id| {
                tree.stmts(&file.stmts, Place::Script, id);
            });
        }
        tree
    }

    fn next(&self) -> Id {
        Id(u32::try_from(self.entries.len()).unwrap_or(u32::MAX))
    }

    #[must_use]
    pub fn file(&self, file: usize) -> Option<Id> {
        self.starts.get(file).copied().map(Id)
    }

    #[must_use]
    pub fn file_of(&self, id: Id) -> usize {
        self.starts
            .partition_point(|start| *start <= id.0)
            .saturating_sub(1)
    }

    pub fn ids(&self) -> impl Iterator<Item = Id> + use<> {
        let end = self.starts.get(1).copied();
        (0..end.unwrap_or_else(|| self.next().0)).map(Id)
    }

    pub fn all_ids(&self) -> impl Iterator<Item = Id> + use<> {
        (0..self.next().0).map(Id)
    }

    #[must_use]
    pub fn node(&self, id: Id) -> Option<Node<'a>> {
        self.entries.get(id.index()).map(|entry| entry.node)
    }

    #[must_use]
    pub fn role(&self, id: Id) -> Role {
        self.entries
            .get(id.index())
            .map_or(Role::File, |entry| entry.role)
    }

    #[must_use]
    pub fn parent(&self, id: Id) -> Option<Id> {
        let entry = self.entries.get(id.index())?;
        (entry.role != Role::File).then_some(entry.parent)
    }

    pub fn ancestors(&self, id: Id) -> impl Iterator<Item = Id> {
        std::iter::successors(self.parent(id), |id| self.parent(*id))
    }

    pub fn with_ancestors(&self, id: Id) -> impl Iterator<Item = Id> {
        std::iter::successors(Some(id), |id| self.parent(*id))
    }

    pub fn inside(&self, id: Id) -> impl Iterator<Item = Id> + use<> {
        let after = self.after(id);
        (id.0 + 1..after).map(Id)
    }

    #[must_use]
    pub fn contains(&self, outer: Id, inner: Id) -> bool {
        outer <= inner && inner.0 < self.after(outer)
    }

    pub fn children(&self, id: Id) -> impl Iterator<Item = Id> {
        let end = self.after(id);
        let at = move |next: u32| (next < end).then_some(Id(next));
        std::iter::successors(at(id.0 + 1), move |id| at(self.after(*id)))
    }

    fn after(&self, id: Id) -> u32 {
        self.entries
            .get(id.index())
            .map_or(id.0 + 1, |entry| entry.after)
    }

    #[must_use]
    pub fn span(&self, id: Id) -> (usize, usize) {
        let Some(node) = self.node(id) else {
            return (0, 0);
        };
        let (start, end) = match node {
            Node::File(file) => (
                rasp_shell::ast::stmts_pos(&file.stmts, &file.last),
                rasp_shell::ast::stmts_end(&file.stmts, &file.last),
            ),
            Node::Stmt(stmt) => (stmt.position, stmt.end()),
            Node::Command(command) => (command.pos(), command.end()),
            Node::Elif(clause) => (clause.position, clause.fi_pos),
            Node::Assign(assign) => (assign.pos(), assign.end()),
            Node::Array(array) => (array.lparen, array.rparen.add_col(1)),
            Node::Elem(elem) => (elem.pos(), elem.end()),
            Node::Redirect(redirect) => (redirect.pos(), redirect.word.end()),
            Node::Word(word) => (word.pos(), word.end()),
            Node::Part(part) => (part.pos(), part.end()),
            Node::Arithm(expr) => (expr.pos(), expr.end()),
            Node::Test(expr) => (expr.pos(), expr.end()),
            Node::Item(item) => (
                item.pos(),
                if item.op_pos.is_valid() {
                    item.op_pos
                } else {
                    item.stmts.last().map_or_else(|| item.pos(), Stmt::end)
                },
            ),
        };
        (offset(start), offset(end))
    }

    fn add(&mut self, node: Node<'a>, role: Role, parent: Id, inside: impl FnOnce(&mut Self, Id)) {
        let id = self.next();
        self.entries.push(Entry {
            node,
            role,
            parent,
            after: id.0 + 1,
        });
        inside(self, id);
        let after = self.next().0;
        if let Some(entry) = self.entries.get_mut(id.index()) {
            entry.after = after;
        }
    }

    fn stmts(&mut self, stmts: &'a [Stmt], place: Place, parent: Id) {
        for stmt in stmts {
            self.stmt(stmt, Role::Stmt(place), parent);
        }
    }

    fn stmt(&mut self, stmt: &'a Stmt, role: Role, parent: Id) {
        self.add(Node::Stmt(stmt), role, parent, |tree, id| {
            if let Some(command) = &stmt.cmd {
                tree.add(Node::Command(command), Role::Command, id, |tree, id| {
                    tree.command(command, id);
                });
            }
            for redirect in &stmt.redirs {
                tree.redirect(redirect, id);
            }
        });
    }

    fn redirect(&mut self, redirect: &'a Redirect, parent: Id) {
        self.add(
            Node::Redirect(redirect),
            Role::Redirect,
            parent,
            |tree, id| {
                tree.word(&redirect.word, Role::Target, id);
                if let Some(body) = redirect.body() {
                    tree.word(body, Role::Heredoc, id);
                }
            },
        );
    }

    fn command(&mut self, command: &'a Command, id: Id) {
        match command {
            Command::Call(call) => {
                for assign in &call.assigns {
                    self.assign(assign, Role::Assign, id);
                }
                self.numbered(&call.args, Role::Arg, id);
            }
            Command::If(clause) => self.if_clause(clause, id),
            Command::While(clause) => {
                self.stmts(&clause.cond, Place::LoopCondition, id);
                self.loop_body(&clause.body, id);
            }
            Command::For(clause) => {
                match &clause.header {
                    Loop::Words(iter) => self.words(&iter.items, Role::ForItem, id),
                    Loop::CStyle(header) => {
                        for expr in [&header.init, &header.cond, &header.post] {
                            self.ariths(expr, Role::Arithm, id);
                        }
                    }
                }
                self.loop_body(&clause.body, id);
            }
            Command::Repeat(clause) => {
                self.word(&clause.count, Role::Count, id);
                self.loop_body(&clause.body, id);
            }
            Command::Case(clause) => {
                self.word(&clause.word, Role::CaseWord, id);
                for item in &clause.items {
                    self.add(Node::Item(item), Role::Item, id, |tree, id| {
                        tree.words(&item.patterns, Role::Pattern, id);
                        tree.stmts(&item.stmts, Place::CaseBody, id);
                    });
                }
            }
            Command::Block(block) => self.stmts(&block.stmts, Place::Block, id),
            Command::Try(clause) => {
                self.stmts(&clause.body.stmts, Place::Block, id);
                self.stmts(&clause.always.stmts, Place::Always, id);
            }
            Command::Subshell(shell) => self.stmts(&shell.stmts, Place::Subshell, id),
            Command::Binary(binary) => {
                self.stmt(&binary.x, Role::Left, id);
                self.stmt(&binary.y, Role::Right, id);
            }
            Command::Func(func) => {
                self.stmt(&func.body, Role::FunctionBody, id);
                self.numbered(&func.args, Role::Arg, id);
            }
            Command::Arithm(command) => self.arith(&command.x, Role::Arithm, id),
            Command::Test(command) => self.test(&command.x, Role::TestGroup, id),
            Command::Decl(clause) => {
                for assign in &clause.assigns {
                    self.assign(assign, Role::Assign, id);
                }
                for (at, assign) in clause.args.iter().enumerate() {
                    self.assign(assign, Role::DeclArg(number(at)), id);
                }
            }
            Command::Let(clause) => self.ariths(&clause.exprs, Role::Arithm, id),
            Command::Time(clause) => {
                if let Some(stmt) = &clause.stmt {
                    self.stmt(stmt, Role::Timed, id);
                }
            }
            Command::Coproc(clause) => {
                self.words(&clause.name, Role::Name, id);
                self.stmt(&clause.stmt, Role::Coprocess, id);
            }
            Command::TestDecl(clause) => {
                self.word(&clause.description, Role::Name, id);
                self.stmt(&clause.body, Role::BatsBody, id);
            }
        }
    }

    fn if_clause(&mut self, clause: &'a IfClause, id: Id) {
        self.stmts(&clause.cond, Place::Condition, id);
        let place = if clause.cond.is_empty() {
            Place::Else
        } else {
            Place::Then
        };
        self.stmts(&clause.then, place, id);
        if let Some(other) = &clause.els {
            self.add(Node::Elif(other), Role::Elif, id, |tree, id| {
                tree.if_clause(other, id);
            });
        }
    }

    fn loop_body(&mut self, body: &'a LoopBody, id: Id) {
        self.stmts(&body.stmts, Place::LoopBody, id);
    }

    fn assign(&mut self, assign: &'a Assign, role: Role, parent: Id) {
        self.add(Node::Assign(assign), role, parent, |tree, id| {
            tree.ariths(&assign.index, Role::Index, id);
            tree.words(&assign.value, Role::Value, id);
            if let Some(array) = &assign.array {
                tree.add(Node::Array(array), Role::Array, id, |tree, id| {
                    for elem in &array.elems {
                        tree.elem(elem, id);
                    }
                });
            }
        });
    }

    fn elem(&mut self, elem: &'a ArrayElem, parent: Id) {
        self.add(Node::Elem(elem), Role::Elem, parent, |tree, id| {
            tree.ariths(&elem.index, Role::Index, id);
            tree.words(&elem.value, Role::Value, id);
        });
    }

    fn numbered(&mut self, words: &'a [Word], role: fn(u32) -> Role, parent: Id) {
        for (at, word) in words.iter().enumerate() {
            self.word(word, role(number(at)), parent);
        }
    }

    fn words(&mut self, words: impl IntoIterator<Item = &'a Word>, role: Role, parent: Id) {
        for word in words {
            self.word(word, role, parent);
        }
    }

    fn word(&mut self, word: &'a Word, role: Role, parent: Id) {
        self.add(Node::Word(word), role, parent, |tree, id| {
            for part in &word.parts {
                tree.part(part, Role::Part, id);
            }
        });
    }

    fn part(&mut self, part: &'a WordPart, role: Role, parent: Id) {
        self.add(Node::Part(part), role, parent, |tree, id| match part {
            WordPart::Lit(_) | WordPart::Single(_) | WordPart::Glob(_) => {}
            WordPart::Double(quoted) => {
                for part in &quoted.parts {
                    tree.part(part, Role::Quoted, id);
                }
            }
            WordPart::Param(param) => tree.param(param, id),
            WordPart::Cmd(subst) => tree.stmts(&subst.stmts, Place::CommandSubst, id),
            WordPart::Arithm(expr) => tree.arith(&expr.x, Role::Arithm, id),
            WordPart::Proc(subst) => tree.stmts(&subst.stmts, Place::ProcessSubst, id),
        });
    }

    fn param(&mut self, param: &'a ParamExp, id: Id) {
        if let Some(nested) = &param.nested {
            self.part(nested, Role::ParamNested, id);
        }
        self.ariths(&param.index, Role::ParamIndex, id);
        self.ariths(&param.subscripts, Role::ParamIndex, id);
        if let Some(slice) = &param.slice {
            self.ariths(&slice.offset, Role::SliceOffset, id);
            self.ariths(&slice.length, Role::SliceLength, id);
        }
        if let Some(replace) = &param.repl {
            self.words(&replace.orig, Role::ReplaceFrom, id);
            self.words(&replace.with, Role::ReplaceTo, id);
        }
        if let Some(expansion) = &param.exp {
            self.words(&expansion.word, Role::ParamWord(expansion.op), id);
        }
    }

    fn ariths(&mut self, exprs: impl IntoIterator<Item = &'a ArithmExpr>, role: Role, parent: Id) {
        for expr in exprs {
            self.arith(expr, role, parent);
        }
    }

    fn arith(&mut self, expr: &'a ArithmExpr, role: Role, parent: Id) {
        self.add(Node::Arithm(expr), role, parent, |tree, id| match expr {
            ArithmExpr::Word(word) => tree.word(word, Role::Arithm, id),
            ArithmExpr::Binary(expr) => {
                tree.arith(&expr.x, Role::Left, id);
                tree.arith(&expr.y, Role::Right, id);
            }
            ArithmExpr::Unary(expr) => tree.arith(&expr.x, Role::Arithm, id),
            ArithmExpr::Paren(expr) => tree.arith(&expr.x, Role::Arithm, id),
            ArithmExpr::Flags(expr) => tree.words(&expr.x, Role::Arithm, id),
            ArithmExpr::Call(expr) => tree.ariths(&expr.args, Role::Arithm, id),
        });
    }

    fn test(&mut self, expr: &'a TestExpr, role: Role, parent: Id) {
        self.add(Node::Test(expr), role, parent, |tree, id| match expr {
            TestExpr::Word(word) => tree.word(word, Role::TestWord, id),
            TestExpr::Binary(expr) => {
                tree.test(&expr.x, Role::TestLeft, id);
                tree.test(&expr.y, Role::TestRight, id);
            }
            TestExpr::Unary(expr) => tree.test(&expr.x, Role::TestGroup, id),
            TestExpr::Paren(expr) => tree.test(&expr.x, Role::TestGroup, id),
        });
    }
}

fn number(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

#[must_use]
pub const fn offset(pos: Pos) -> usize {
    pos.offset() as usize
}
