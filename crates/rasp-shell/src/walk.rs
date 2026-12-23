use crate::ast::{
    ArithmExpr, ArrayElem, ArrayExpr, Assign, Block, CaseItem, Command, Comment, IfClause, Lit,
    Loop, LoopBody, ParamExp, Redirect, Stmt, TestExpr, Word, WordPart,
};

#[derive(Clone, Copy)]
pub(crate) enum Node<'a> {
    List(&'static str),
    Stmt(&'a Stmt),
    Comment(&'a Comment),
    Command(&'a Command),
    Assign(&'a Assign),
    Array(&'a ArrayExpr),
    Elem(&'a ArrayElem),
    Redirect(&'a Redirect),
    Heredoc(&'a Redirect),
    Word(&'a Word),
    Part(&'a WordPart),
    Lit(&'a Lit),
    Arithm(&'a ArithmExpr),
    Test(&'a TestExpr),
    CaseItem(&'a CaseItem),
}

pub(crate) trait Visitor<'a> {
    fn enter(&mut self, node: Node<'a>) -> bool;
    fn leave(&mut self);
}

struct Walker<'v, V>(&'v mut V);

pub(crate) fn walk<'a, V: Visitor<'a>>(node: Node<'a>, visitor: &mut V) {
    Walker(visitor).node(node);
}

pub(crate) fn walk_stmts<'a, V: Visitor<'a>>(
    stmts: &'a [Stmt],
    last: &'a [Comment],
    visitor: &mut V,
) {
    Walker(visitor).stmts("list", stmts, last);
}

impl<'a, V: Visitor<'a>> Walker<'_, V> {
    fn node(&mut self, node: Node<'a>) {
        if !self.0.enter(node) {
            return;
        }
        match node {
            Node::List(_) | Node::Comment(_) | Node::Lit(_) => {}
            Node::Stmt(stmt) => {
                self.comments(&stmt.comments);
                if let Some(cmd) = &stmt.cmd {
                    self.node(Node::Command(cmd));
                }
                for redir in &stmt.redirs {
                    self.node(Node::Redirect(redir));
                }
            }
            Node::Command(cmd) => self.command(cmd),
            Node::Assign(assign) => {
                self.literals(&assign.name);
                self.arithms(&assign.index);
                self.words(&assign.value);
                if let Some(array) = &assign.array {
                    self.node(Node::Array(array));
                }
            }
            Node::Array(array) => {
                for elem in &array.elems {
                    self.node(Node::Elem(elem));
                }
                self.comments(&array.last);
            }
            Node::Elem(elem) => {
                self.comments(&elem.comments);
                self.arithms(&elem.index);
                self.words(&elem.value);
            }
            Node::Redirect(redir) => {
                self.literals(&redir.fd);
                self.node(Node::Word(&redir.word));
                if redir.is_hdoc() {
                    self.node(Node::Heredoc(redir));
                }
            }
            Node::Heredoc(redir) => {
                for part in redir.body().into_iter().flat_map(|word| &word.parts) {
                    self.node(Node::Part(part));
                }
            }
            Node::Word(word) => {
                for part in &word.parts {
                    self.node(Node::Part(part));
                }
            }
            Node::Part(part) => self.part(part),
            Node::Arithm(expr) => self.arithm(expr),
            Node::Test(expr) => match expr {
                TestExpr::Word(word) => self.node(Node::Word(word)),
                TestExpr::Binary(expr) => {
                    self.node(Node::Test(&expr.x));
                    self.node(Node::Test(&expr.y));
                }
                TestExpr::Unary(expr) => self.node(Node::Test(&expr.x)),
                TestExpr::Paren(expr) => self.node(Node::Test(&expr.x)),
            },
            Node::CaseItem(item) => {
                self.comments(&item.comments);
                self.words(&item.patterns);
                self.stmts("list", &item.stmts, &item.last);
            }
        }
        self.0.leave();
    }

    fn comments(&mut self, coms: &'a [Comment]) {
        for com in coms {
            self.node(Node::Comment(com));
        }
    }

    fn literals(&mut self, literals: impl IntoIterator<Item = &'a Lit>) {
        for lit in literals {
            self.node(Node::Lit(lit));
        }
    }

    fn words(&mut self, words: impl IntoIterator<Item = &'a Word>) {
        for word in words {
            self.node(Node::Word(word));
        }
    }

    fn arithms(&mut self, exprs: impl IntoIterator<Item = &'a ArithmExpr>) {
        for expr in exprs {
            self.node(Node::Arithm(expr));
        }
    }

    fn list(&mut self, name: &'static str, body: impl FnOnce(&mut Self)) {
        if self.0.enter(Node::List(name)) {
            body(self);
            self.0.leave();
        }
    }

    fn stmts(&mut self, name: &'static str, stmts: &'a [Stmt], last: &'a [Comment]) {
        self.list(name, |walker| {
            for stmt in stmts {
                walker.node(Node::Stmt(stmt));
            }
            walker.comments(last);
        });
    }

    fn block(&mut self, block: &'a Block) {
        self.stmts("block", &block.stmts, &block.last);
    }

    fn loop_body(&mut self, body: &'a LoopBody) {
        self.stmts("do", &body.stmts, &body.last);
    }

    fn if_clause(&mut self, cmd: &'a IfClause) {
        self.stmts("cond", &cmd.cond, &cmd.cond_last);
        self.stmts("then", &cmd.then, &cmd.then_last);
        self.comments(&cmd.last);
        if let Some(els) = &cmd.els {
            self.list("else", |walker| walker.if_clause(els));
        }
    }

    fn command(&mut self, cmd: &'a Command) {
        match cmd {
            Command::Call(cmd) => {
                self.assigns(&cmd.assigns);
                self.words(&cmd.args);
            }
            Command::If(cmd) => self.if_clause(cmd),
            Command::While(cmd) => {
                self.stmts("cond", &cmd.cond, &cmd.cond_last);
                self.loop_body(&cmd.body);
            }
            Command::For(cmd) => {
                match &cmd.header {
                    Loop::Words(iter) => {
                        self.literals(&iter.names);
                        self.list("in", |walker| walker.words(&iter.items));
                    }
                    Loop::CStyle(header) => {
                        for expr in [&header.init, &header.cond, &header.post] {
                            self.list("expr", |walker| walker.arithms(expr));
                        }
                    }
                }
                self.loop_body(&cmd.body);
            }
            Command::Repeat(cmd) => {
                self.node(Node::Word(&cmd.count));
                self.loop_body(&cmd.body);
            }
            Command::Case(cmd) => {
                self.node(Node::Word(&cmd.word));
                for item in &cmd.items {
                    self.node(Node::CaseItem(item));
                }
                self.comments(&cmd.last);
            }
            Command::Block(cmd) => self.block(cmd),
            Command::Try(cmd) => {
                self.block(&cmd.body);
                self.block(&cmd.always);
            }
            Command::Subshell(cmd) => self.stmts("subshell", &cmd.stmts, &cmd.last),
            Command::Binary(cmd) => {
                self.node(Node::Stmt(&cmd.x));
                self.node(Node::Stmt(&cmd.y));
            }
            Command::Func(cmd) => {
                self.literals(&cmd.names);
                self.node(Node::Stmt(&cmd.body));
                self.words(&cmd.args);
            }
            Command::Arithm(cmd) => self.node(Node::Arithm(&cmd.x)),
            Command::Test(cmd) => self.node(Node::Test(&cmd.x)),
            Command::Decl(cmd) => {
                self.assigns(&cmd.assigns);
                self.node(Node::Lit(&cmd.variant));
                self.assigns(&cmd.args);
            }
            Command::Let(cmd) => self.arithms(&cmd.exprs),
            Command::Time(cmd) => {
                if let Some(stmt) = &cmd.stmt {
                    self.node(Node::Stmt(stmt));
                }
            }
            Command::Coproc(cmd) => {
                self.words(&cmd.name);
                self.node(Node::Stmt(&cmd.stmt));
            }
            Command::TestDecl(cmd) => {
                self.node(Node::Word(&cmd.description));
                self.node(Node::Stmt(&cmd.body));
            }
        }
    }

    fn assigns(&mut self, assigns: &'a [Assign]) {
        for assign in assigns {
            self.node(Node::Assign(assign));
        }
    }

    fn part(&mut self, part: &'a WordPart) {
        match part {
            WordPart::Lit(_) | WordPart::Single(_) => {}
            WordPart::Glob(glob) => {
                for part in glob.word.iter().flat_map(|word| &word.parts) {
                    self.node(Node::Part(part));
                }
            }
            WordPart::Double(part) => {
                for part in &part.parts {
                    self.node(Node::Part(part));
                }
            }
            WordPart::Param(part) => self.param(part),
            WordPart::Cmd(part) => self.stmts("list", &part.stmts, &part.last),
            WordPart::Arithm(part) => self.node(Node::Arithm(&part.x)),
            WordPart::Proc(part) => self.stmts("list", &part.stmts, &part.last),
        }
    }

    fn param(&mut self, param: &'a ParamExp) {
        self.literals(&param.flags);
        self.literals(&param.param);
        if let Some(nested) = &param.nested {
            self.node(Node::Part(nested));
        }
        self.arithms(&param.index);
        self.arithms(&param.subscripts);
        self.literals(&param.modifiers);
        if let Some(slice) = &param.slice {
            self.list("offset", |walker| walker.arithms(&slice.offset));
            self.list("length", |walker| walker.arithms(&slice.length));
        }
        if let Some(replace) = &param.repl {
            self.list("orig", |walker| walker.words(&replace.orig));
            self.list("with", |walker| walker.words(&replace.with));
        }
        if let Some(exp) = &param.exp {
            self.words(&exp.word);
        }
    }

    fn arithm(&mut self, expr: &'a ArithmExpr) {
        match expr {
            ArithmExpr::Word(word) => self.node(Node::Word(word)),
            ArithmExpr::Binary(expr) => {
                self.node(Node::Arithm(&expr.x));
                self.node(Node::Arithm(&expr.y));
            }
            ArithmExpr::Unary(expr) => self.node(Node::Arithm(&expr.x)),
            ArithmExpr::Paren(expr) => self.node(Node::Arithm(&expr.x)),
            ArithmExpr::Flags(expr) => {
                self.node(Node::Lit(&expr.flags));
                self.words(&expr.x);
            }
            ArithmExpr::Call(expr) => {
                self.node(Node::Lit(&expr.name));
                self.arithms(&expr.args);
            }
        }
    }
}
