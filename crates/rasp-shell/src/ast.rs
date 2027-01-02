use std::borrow::Cow;
use std::cell::OnceCell;
use std::rc::Rc;

use crate::pos::Pos;
use crate::token::Token;
use compact_str::CompactString;

#[derive(Debug, Default)]
pub struct File {
    pub stmts: Vec<Stmt>,
    pub last: Vec<Comment>,
    pub comments: Vec<(Pos, Pos)>,
}

#[derive(Debug, Clone)]
pub struct Comment {
    pub hash: Pos,
    pub text: CompactString,
}

impl Comment {
    #[must_use]
    pub fn end(&self) -> Pos {
        self.hash.add_len(1 + self.text.len())
    }
}

#[derive(Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one separator or prefix"
)]
pub struct Stmt {
    pub comments: Vec<Comment>,
    pub cmd: Option<Command>,
    pub position: Pos,
    pub semicolon: Pos,
    pub negated: bool,
    pub background: bool,
    pub coprocess: bool,
    pub disown: bool,
    pub redirs: Vec<Redirect>,
}

impl Stmt {
    #[must_use]
    pub fn at(position: Pos) -> Self {
        Self {
            position,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn end(&self) -> Pos {
        let mut end = if self.semicolon.is_valid() {
            let width = if self.coprocess || self.disown { 2 } else { 1 };
            self.semicolon.add_col(width)
        } else if let Some(cmd) = &self.cmd {
            cmd.end()
        } else if self.negated {
            self.position.add_col(1)
        } else {
            self.position
        };
        for redir in &self.redirs {
            end = end.max(redir.end());
        }
        end
    }
}

#[must_use]
pub fn stmts_pos(stmts: &[Stmt], last: &[Comment]) -> Pos {
    let comment = |coms: &[Comment]| coms.first().map(|com| com.hash);
    let Some(first) = stmts.first() else {
        return comment(last).unwrap_or(Pos::NONE);
    };
    comment(&first.comments)
        .filter(|hash| first.position.after(*hash))
        .unwrap_or(first.position)
}

#[must_use]
pub fn stmts_end(stmts: &[Stmt], last: &[Comment]) -> Pos {
    if let Some(comment) = last.last() {
        return comment.end();
    }
    stmts.last().map_or(Pos::NONE, |stmt| {
        let end = stmt.end();
        match stmt.comments.last() {
            Some(comment) if comment.end().after(end) => comment.end(),
            _ => end,
        }
    })
}

#[derive(Debug)]
pub enum Command {
    Call(Box<CallExpr>),
    If(Box<IfClause>),
    While(Box<WhileClause>),
    For(Box<ForClause>),
    Repeat(Box<RepeatClause>),
    Case(Box<CaseClause>),
    Block(Box<Block>),
    Try(Box<TryClause>),
    Subshell(Box<Subshell>),
    Binary(Box<BinaryCmd>),
    Func(Box<FuncDecl>),
    Arithm(Box<ArithmCmd>),
    Test(Box<TestClause>),
    Decl(Box<DeclClause>),
    Let(Box<LetClause>),
    Time(Box<TimeClause>),
    Coproc(Box<CoprocClause>),
    TestDecl(Box<TestDecl>),
}

impl Command {
    #[must_use]
    pub fn pos(&self) -> Pos {
        match self {
            Self::Call(c) => match (c.assigns.first(), c.args.first()) {
                (Some(assign), _) => assign.pos(),
                (None, Some(arg)) => arg.pos(),
                (None, None) => Pos::NONE,
            },
            Self::If(c) => c.position,
            Self::While(c) => c.while_pos,
            Self::For(c) => c.for_pos,
            Self::Repeat(c) => c.repeat_pos,
            Self::Case(c) => c.case,
            Self::Block(c) => c.lbrace,
            Self::Try(c) => c.body.lbrace,
            Self::Subshell(c) => c.lparen,
            Self::Binary(c) => c.x.position,
            Self::Func(c) => c.position,
            Self::Arithm(c) => c.left,
            Self::Test(c) => c.left,
            Self::Decl(c) => c.assigns.first().map_or(c.variant.pos, Assign::pos),
            Self::Let(c) => c.let_pos,
            Self::Time(c) => c.time,
            Self::Coproc(c) => c.coproc,
            Self::TestDecl(c) => c.position,
        }
    }

    #[must_use]
    pub fn end(&self) -> Pos {
        match self {
            Self::Call(c) => match (c.args.last(), c.assigns.last()) {
                (Some(arg), _) => arg.end(),
                (None, Some(assign)) => assign.end(),
                (None, None) => Pos::NONE,
            },
            Self::If(c) => c.fi_pos.add_col(2),
            Self::While(c) => c.body.end().unwrap_or_else(|| {
                c.cond
                    .last()
                    .map_or_else(|| c.while_pos.add_col(5), Stmt::end)
            }),
            Self::For(c) => c.body.end().unwrap_or_else(|| c.header.end()),
            Self::Repeat(c) => c.body.end().unwrap_or_else(|| c.count.end()),
            Self::Case(c) => c.esac.add_col(if c.braces { 1 } else { 4 }),
            Self::Block(c) => c.rbrace.add_col(1),
            Self::Try(c) => c.always.rbrace.add_col(1),
            Self::Subshell(c) => c.rparen.add_col(1),
            Self::Binary(c) => c.y.end(),
            Self::Func(c) => c.args.last().map_or_else(|| c.body.end(), Word::end),
            Self::Arithm(c) => c.right.add_col(2),
            Self::Test(c) => c.right.add_col(2),
            Self::Decl(c) => c.args.last().map_or(c.variant.end, Assign::end),
            Self::Let(c) => c.exprs.last().map_or(Pos::NONE, ArithmExpr::end),
            Self::Time(c) => c.stmt.as_ref().map_or_else(|| c.time.add_col(4), Stmt::end),
            Self::Coproc(c) => c.stmt.end(),
            Self::TestDecl(c) => c.body.end(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Assign {
    pub append: bool,
    pub naked: bool,
    pub name: Option<Lit>,
    pub index: Option<ArithmExpr>,
    pub value: Option<Word>,
    pub array: Option<ArrayExpr>,
}

impl Assign {
    #[must_use]
    pub fn pos(&self) -> Pos {
        match (&self.name, &self.value) {
            (Some(name), _) => name.pos,
            (None, Some(value)) => value.pos(),
            (None, None) => Pos::NONE,
        }
    }

    #[must_use]
    pub fn end(&self) -> Pos {
        if let Some(value) = &self.value {
            return value.end();
        }
        if let Some(array) = &self.array {
            return array.rparen.add_col(1);
        }
        let sign = i32::from(!self.naked) + i32::from(self.append);
        if let Some(index) = &self.index {
            return index.end().add_col(sign + 1);
        }
        let end = self.name.as_ref().map_or(Pos::NONE, |name| name.end);
        if sign == 0 { end } else { end.add_col(sign) }
    }
}

#[derive(Debug)]
pub struct HdocBody {
    pub word: Option<Word>,
    pub close_pos: Pos,
}

#[derive(Debug)]
pub struct Redirect {
    pub op_pos: Pos,
    pub op: Token,
    pub fd: Option<Lit>,
    pub word: Word,
    pub hdoc: Option<Rc<OnceCell<HdocBody>>>,
}

impl Redirect {
    #[must_use]
    pub fn pos(&self) -> Pos {
        self.fd.as_ref().map_or(self.op_pos, |fd| fd.pos)
    }

    #[must_use]
    pub fn end(&self) -> Pos {
        self.body().map_or_else(|| self.word.end(), Word::end)
    }

    #[must_use]
    pub fn body(&self) -> Option<&Word> {
        self.hdoc.as_ref()?.get()?.word.as_ref()
    }

    #[must_use]
    pub fn close_pos(&self) -> Pos {
        self.hdoc
            .as_ref()
            .and_then(|hdoc| hdoc.get())
            .map_or(Pos::NONE, |body| body.close_pos)
    }

    #[must_use]
    pub const fn is_hdoc(&self) -> bool {
        matches!(self.op, Token::Hdoc | Token::DashHdoc)
    }
}

#[derive(Debug, Default)]
pub struct CallExpr {
    pub assigns: Vec<Assign>,
    pub args: Vec<Word>,
}

#[derive(Debug)]
pub struct Subshell {
    pub lparen: Pos,
    pub rparen: Pos,
    pub stmts: Vec<Stmt>,
    pub last: Vec<Comment>,
}

impl Subshell {
    #[must_use]
    pub fn may_be_arithmetic(&self) -> bool {
        let [stmt] = self.stmts.as_slice() else {
            return false;
        };
        let Some(Command::Subshell(inner)) = &stmt.cmd else {
            return false;
        };
        stmt.redirs.is_empty()
            && inner.lparen.offset() == self.lparen.offset() + 1
            && self.rparen.offset() == inner.rparen.offset() + 1
    }
}

#[derive(Debug)]
pub struct Block {
    pub lbrace: Pos,
    pub rbrace: Pos,
    pub stmts: Vec<Stmt>,
    pub last: Vec<Comment>,
}

#[derive(Debug)]
pub struct TryClause {
    pub body: Block,
    pub always_pos: Pos,
    pub always: Block,
}

#[derive(Debug, Default)]
pub struct IfClause {
    pub position: Pos,
    pub then_pos: Pos,
    pub fi_pos: Pos,
    pub cond: Vec<Stmt>,
    pub cond_last: Vec<Comment>,
    pub then: Vec<Stmt>,
    pub then_last: Vec<Comment>,
    pub els: Option<Box<Self>>,
    pub last: Vec<Comment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopForm {
    Do,
    Braces,
    Foreach,
    Short,
}

#[derive(Debug)]
pub struct LoopBody {
    pub do_pos: Pos,
    pub done_pos: Pos,
    pub form: LoopForm,
    pub stmts: Vec<Stmt>,
    pub last: Vec<Comment>,
}

impl LoopBody {
    fn end(&self) -> Option<Pos> {
        match self.form {
            LoopForm::Short => self.stmts.last().map(Stmt::end),
            LoopForm::Braces => Some(self.done_pos.add_col(1)),
            LoopForm::Foreach => Some(self.done_pos.add_col(3)),
            LoopForm::Do => Some(self.done_pos.add_col(4)),
        }
    }
}

#[derive(Debug)]
pub struct WhileClause {
    pub while_pos: Pos,
    pub until: bool,
    pub cond: Vec<Stmt>,
    pub cond_last: Vec<Comment>,
    pub body: LoopBody,
}

#[derive(Debug)]
pub struct ForClause {
    pub for_pos: Pos,
    pub select: bool,
    pub header: Loop,
    pub body: LoopBody,
}

#[derive(Debug)]
pub struct RepeatClause {
    pub repeat_pos: Pos,
    pub count: Word,
    pub body: LoopBody,
}

#[derive(Debug)]
pub enum Loop {
    Words(WordIter),
    CStyle(CStyleLoop),
}

impl Loop {
    fn end(&self) -> Pos {
        match self {
            Self::Words(iter) => {
                if iter.lparen.is_valid() {
                    return iter.rparen.add_col(1);
                }
                iter.items.last().map_or_else(
                    || {
                        iter.names
                            .last()
                            .map_or(Pos::NONE, |name| name.end)
                            .max(iter.in_pos.add_col(2))
                    },
                    Word::end,
                )
            }
            Self::CStyle(loop_) => loop_.rparen.add_col(2),
        }
    }
}

#[derive(Debug, Default)]
pub struct WordIter {
    pub names: Vec<Lit>,
    pub in_pos: Pos,
    pub lparen: Pos,
    pub rparen: Pos,
    pub items: Vec<Word>,
}

#[derive(Debug)]
pub struct CStyleLoop {
    pub rparen: Pos,
    pub init: Option<ArithmExpr>,
    pub cond: Option<ArithmExpr>,
    pub post: Option<ArithmExpr>,
}

#[derive(Debug)]
pub struct BinaryCmd {
    pub op_pos: Pos,
    pub op: Token,
    pub x: Stmt,
    pub y: Stmt,
}

#[derive(Debug)]
pub struct FuncDecl {
    pub position: Pos,
    pub rsrv_word: bool,
    pub parens: bool,
    pub names: Vec<Lit>,
    pub body: Stmt,
    pub args: Vec<Word>,
}

#[derive(Debug, Default)]
pub struct Word {
    pub parts: Vec<WordPart>,
}

impl Word {
    #[must_use]
    pub fn pos(&self) -> Pos {
        self.parts.first().map_or(Pos::NONE, WordPart::pos)
    }

    #[must_use]
    pub fn end(&self) -> Pos {
        self.parts.last().map_or(Pos::NONE, WordPart::end)
    }

    #[must_use]
    pub fn lit(&self) -> Option<Cow<'_, str>> {
        if let [WordPart::Lit(lit)] = self.parts.as_slice() {
            return Some(Cow::Borrowed(&lit.value));
        }
        let mut out = String::new();
        for part in &self.parts {
            let WordPart::Lit(lit) = part else {
                return None;
            };
            out.push_str(&lit.value);
        }
        Some(Cow::Owned(out))
    }
}

#[derive(Debug)]
pub enum WordPart {
    Lit(Lit),
    Single(SglQuoted),
    Double(DblQuoted),
    Param(Box<ParamExp>),
    Cmd(Box<CmdSubst>),
    Arithm(Box<ArithmExp>),
    Proc(Box<ProcSubst>),
    Glob(ExtGlob),
}

impl WordPart {
    #[must_use]
    pub fn pos(&self) -> Pos {
        match self {
            Self::Lit(p) => p.pos,
            Self::Single(p) => p.left,
            Self::Double(p) => p.left,
            Self::Param(p) => p.pos(),
            Self::Cmd(p) => p.left,
            Self::Arithm(p) => p.left,
            Self::Proc(p) => p.op_pos,
            Self::Glob(p) => p.op_pos,
        }
    }

    #[must_use]
    pub fn end(&self) -> Pos {
        match self {
            Self::Lit(p) => p.end,
            Self::Single(p) => p.right.add_col(1),
            Self::Double(p) => p.right.add_col(1),
            Self::Param(p) => p.end(),
            Self::Cmd(p) => p.right.add_col(1),
            Self::Arithm(p) => p.right.add_col(if p.bracket { 1 } else { 2 }),
            Self::Proc(p) => p.rparen.add_col(1),
            Self::Glob(p) => p.pattern.end.add_col(1),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Lit {
    pub pos: Pos,
    pub end: Pos,
    pub value: CompactString,
}

#[derive(Debug)]
pub struct SglQuoted {
    pub left: Pos,
    pub right: Pos,
    pub dollar: bool,
    pub value: CompactString,
}

#[derive(Debug)]
pub struct DblQuoted {
    pub left: Pos,
    pub right: Pos,
    pub dollar: bool,
    pub parts: Vec<WordPart>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubstForm {
    Parens,
    Backquotes,
    TempFile,
    ReplyVar,
}

#[derive(Debug)]
pub struct CmdSubst {
    pub left: Pos,
    pub right: Pos,
    pub form: SubstForm,
    pub stmts: Vec<Stmt>,
    pub last: Vec<Comment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptState {
    #[default]
    Unset,
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParamPrefix {
    #[default]
    None,
    Excl,
    Length,
    Width,
    IsSet,
}

#[derive(Debug, Default)]
pub struct ParamExp {
    pub dollar: Pos,
    pub rbrace: Pos,
    pub short: bool,
    pub flags: Option<Lit>,
    pub prefix: ParamPrefix,
    pub split: OptState,
    pub glob_subst: OptState,
    pub rc_expand: OptState,
    pub param: Option<Lit>,
    pub nested: Option<WordPart>,
    pub index: Option<ArithmExpr>,
    pub subscripts: Vec<ArithmExpr>,
    pub modifiers: Vec<Lit>,
    pub slice: Option<Slice>,
    pub repl: Option<Replace>,
    pub names: Option<Token>,
    pub exp: Option<Expansion>,
}

impl ParamExp {
    #[must_use]
    pub fn simple(&self) -> bool {
        self.param.is_some()
            && self.flags.is_none()
            && self.prefix == ParamPrefix::None
            && self.split == OptState::Unset
            && self.glob_subst == OptState::Unset
            && self.rc_expand == OptState::Unset
            && self.nested.is_none()
            && self.index.is_none()
            && self.subscripts.is_empty()
            && self.modifiers.is_empty()
            && self.slice.is_none()
            && self.repl.is_none()
            && self.names.is_none()
            && self.exp.is_none()
    }

    #[must_use]
    pub const fn naked_index(&self) -> bool {
        self.short && self.index.is_some() && !self.dollar.is_valid()
    }

    #[must_use]
    pub fn pos(&self) -> Pos {
        if self.dollar.is_valid() {
            return self.dollar;
        }
        self.param.as_ref().map_or(Pos::NONE, |param| param.pos)
    }

    #[must_use]
    pub fn end(&self) -> Pos {
        if !self.short {
            return self.rbrace.add_col(1);
        }
        if let Some(index) = &self.index {
            return index.end().add_col(1);
        }
        self.param.as_ref().map_or(Pos::NONE, |param| param.end)
    }
}

#[derive(Debug, Default)]
pub struct Slice {
    pub offset: Option<ArithmExpr>,
    pub length: Option<ArithmExpr>,
}

#[derive(Debug)]
pub struct Replace {
    pub all: bool,
    pub orig: Option<Word>,
    pub with: Option<Word>,
}

#[derive(Debug)]
pub struct Expansion {
    pub op: Token,
    pub word: Option<Word>,
}

#[derive(Debug)]
pub struct ArithmExp {
    pub left: Pos,
    pub right: Pos,
    pub bracket: bool,
    pub unsigned: bool,
    pub x: ArithmExpr,
}

#[derive(Debug)]
pub struct ArithmCmd {
    pub left: Pos,
    pub right: Pos,
    pub unsigned: bool,
    pub x: ArithmExpr,
}

#[derive(Debug)]
pub enum ArithmExpr {
    Word(Word),
    Binary(Box<BinaryArithm>),
    Unary(Box<UnaryArithm>),
    Paren(Box<ParenArithm>),
    Flags(Box<FlagsArithm>),
    Call(Box<CallArithm>),
}

impl ArithmExpr {
    #[must_use]
    pub fn pos(&self) -> Pos {
        match self {
            Self::Word(x) => x.pos(),
            Self::Binary(x) => x.x.pos(),
            Self::Unary(x) => {
                if x.post {
                    x.x.pos()
                } else {
                    x.op_pos
                }
            }
            Self::Paren(x) => x.lparen,
            Self::Flags(x) => x.flags.pos.add_col(-1),
            Self::Call(x) => x.name.pos,
        }
    }

    #[must_use]
    pub fn end(&self) -> Pos {
        match self {
            Self::Word(x) => x.end(),
            Self::Binary(x) => x.y.end(),
            Self::Unary(x) => {
                if x.post {
                    x.op_pos.add_col(2)
                } else {
                    x.x.end()
                }
            }
            Self::Paren(x) => x.rparen.add_col(1),
            Self::Flags(x) => {
                x.x.as_ref()
                    .map_or_else(|| x.flags.end.add_col(1), Word::end)
            }
            Self::Call(x) => x.rparen.add_col(1),
        }
    }
}

#[derive(Debug)]
pub struct BinaryArithm {
    pub op: Token,
    pub x: ArithmExpr,
    pub y: ArithmExpr,
}

#[derive(Debug)]
pub struct UnaryArithm {
    pub op_pos: Pos,
    pub op: Token,
    pub post: bool,
    pub x: ArithmExpr,
}

#[derive(Debug)]
pub struct ParenArithm {
    pub lparen: Pos,
    pub rparen: Pos,
    pub x: ArithmExpr,
}

#[derive(Debug)]
pub struct FlagsArithm {
    pub flags: Lit,
    pub x: Option<Word>,
}

#[derive(Debug)]
pub struct CallArithm {
    pub name: Lit,
    pub rparen: Pos,
    pub args: Vec<ArithmExpr>,
}

#[derive(Debug)]
pub struct CaseClause {
    pub case: Pos,
    pub in_pos: Pos,
    pub esac: Pos,
    pub braces: bool,
    pub word: Word,
    pub items: Vec<CaseItem>,
    pub last: Vec<Comment>,
}

#[derive(Debug)]
pub struct CaseItem {
    pub op: Token,
    pub op_pos: Pos,
    pub lparen: Pos,
    pub comments: Vec<Comment>,
    pub patterns: Vec<Word>,
    pub stmts: Vec<Stmt>,
    pub last: Vec<Comment>,
}

impl CaseItem {
    #[must_use]
    pub fn pos(&self) -> Pos {
        if self.lparen.is_valid() {
            return self.lparen;
        }
        self.patterns.first().map_or(Pos::NONE, Word::pos)
    }
}

#[derive(Debug)]
pub struct TestClause {
    pub left: Pos,
    pub right: Pos,
    pub x: TestExpr,
}

#[derive(Debug)]
pub enum TestExpr {
    Word(Word),
    Binary(Box<BinaryTest>),
    Unary(Box<UnaryTest>),
    Paren(Box<ParenTest>),
}

impl TestExpr {
    #[must_use]
    pub fn pos(&self) -> Pos {
        match self {
            Self::Word(x) => x.pos(),
            Self::Binary(x) => x.x.pos(),
            Self::Unary(x) => x.op_pos,
            Self::Paren(x) => x.lparen,
        }
    }

    #[must_use]
    pub fn end(&self) -> Pos {
        match self {
            Self::Word(x) => x.end(),
            Self::Binary(x) => x.y.end(),
            Self::Unary(x) => x.x.end(),
            Self::Paren(x) => x.rparen.add_col(1),
        }
    }
}

#[derive(Debug)]
pub struct BinaryTest {
    pub op: Token,
    pub x: TestExpr,
    pub y: TestExpr,
}

#[derive(Debug)]
pub struct UnaryTest {
    pub op_pos: Pos,
    pub op: Token,
    pub x: TestExpr,
}

#[derive(Debug)]
pub struct ParenTest {
    pub lparen: Pos,
    pub rparen: Pos,
    pub x: TestExpr,
}

#[derive(Debug)]
pub struct DeclClause {
    pub variant: Lit,
    pub args: Vec<Assign>,
    pub assigns: Vec<Assign>,
}

#[derive(Debug, Default)]
pub struct ArrayExpr {
    pub lparen: Pos,
    pub rparen: Pos,
    pub elems: Vec<ArrayElem>,
    pub last: Vec<Comment>,
}

#[derive(Debug, Default)]
pub struct ArrayElem {
    pub index: Option<ArithmExpr>,
    pub value: Option<Word>,
    pub comments: Vec<Comment>,
}

impl ArrayElem {
    #[must_use]
    pub fn pos(&self) -> Pos {
        match (&self.index, &self.value) {
            (Some(index), _) => index.pos(),
            (None, Some(value)) => value.pos(),
            (None, None) => Pos::NONE,
        }
    }

    #[must_use]
    pub fn end(&self) -> Pos {
        match (&self.value, &self.index) {
            (Some(value), _) => value.end(),
            (None, Some(index)) => index.end().add_col(2),
            (None, None) => Pos::NONE,
        }
    }
}

#[derive(Debug)]
pub struct ExtGlob {
    pub op_pos: Pos,
    pub op: Token,
    pub pattern: Lit,
}

#[derive(Debug)]
pub struct ProcSubst {
    pub op_pos: Pos,
    pub rparen: Pos,
    pub op: Token,
    pub stmts: Vec<Stmt>,
    pub last: Vec<Comment>,
}

#[derive(Debug)]
pub struct TimeClause {
    pub time: Pos,
    pub posix_format: bool,
    pub stmt: Option<Stmt>,
}

#[derive(Debug)]
pub struct CoprocClause {
    pub coproc: Pos,
    pub name: Option<Word>,
    pub stmt: Stmt,
}

#[derive(Debug)]
pub struct LetClause {
    pub let_pos: Pos,
    pub exprs: Vec<ArithmExpr>,
}

#[derive(Debug)]
pub struct TestDecl {
    pub position: Pos,
    pub description: Word,
    pub body: Stmt,
}
