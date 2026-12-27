use std::borrow::Cow;
use std::cell::OnceCell;
use std::rc::Rc;

use crate::pos::Pos;
use crate::token::Token;
use compact_str::CompactString;

#[derive(Debug, Default)]
pub(crate) struct File {
    pub(crate) stmts: Vec<Stmt>,
    pub(crate) last: Vec<Comment>,
}

#[derive(Debug, Clone)]
pub(crate) struct Comment {
    pub(crate) hash: Pos,
    pub(crate) text: CompactString,
}

impl Comment {
    pub(crate) fn end(&self) -> Pos {
        self.hash.add_len(1 + self.text.len())
    }
}

#[derive(Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one separator or prefix"
)]
pub(crate) struct Stmt {
    pub(crate) comments: Vec<Comment>,
    pub(crate) cmd: Option<Command>,
    pub(crate) position: Pos,
    pub(crate) semicolon: Pos,
    pub(crate) negated: bool,
    pub(crate) background: bool,
    pub(crate) coprocess: bool,
    pub(crate) disown: bool,
    pub(crate) redirs: Vec<Redirect>,
}

impl Stmt {
    pub(crate) fn at(position: Pos) -> Self {
        Self {
            position,
            ..Self::default()
        }
    }

    pub(crate) fn end(&self) -> Pos {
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

pub(crate) fn stmts_pos(stmts: &[Stmt], last: &[Comment]) -> Pos {
    let comment = |coms: &[Comment]| coms.first().map(|com| com.hash);
    let Some(first) = stmts.first() else {
        return comment(last).unwrap_or(Pos::NONE);
    };
    comment(&first.comments)
        .filter(|hash| first.position.after(*hash))
        .unwrap_or(first.position)
}

pub(crate) fn stmts_end(stmts: &[Stmt], last: &[Comment]) -> Pos {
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
pub(crate) enum Command {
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
    pub(crate) fn pos(&self) -> Pos {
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

    pub(crate) fn end(&self) -> Pos {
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
pub(crate) struct Assign {
    pub(crate) append: bool,
    pub(crate) naked: bool,
    pub(crate) name: Option<Lit>,
    pub(crate) index: Option<ArithmExpr>,
    pub(crate) value: Option<Word>,
    pub(crate) array: Option<ArrayExpr>,
}

impl Assign {
    pub(crate) fn pos(&self) -> Pos {
        match (&self.name, &self.value) {
            (Some(name), _) => name.pos,
            (None, Some(value)) => value.pos(),
            (None, None) => Pos::NONE,
        }
    }

    pub(crate) fn end(&self) -> Pos {
        if let Some(value) = &self.value {
            return value.end();
        }
        if let Some(array) = &self.array {
            return array.rparen.add_col(1);
        }
        if let Some(index) = &self.index {
            return index.end().add_col(if self.naked { 1 } else { 2 });
        }
        let end = self.name.as_ref().map_or(Pos::NONE, |name| name.end);
        if self.naked { end } else { end.add_col(1) }
    }
}

#[derive(Debug)]
pub(crate) struct HdocBody {
    pub(crate) word: Option<Word>,
    pub(crate) close_pos: Pos,
}

#[derive(Debug)]
pub(crate) struct Redirect {
    pub(crate) op_pos: Pos,
    pub(crate) op: Token,
    pub(crate) fd: Option<Lit>,
    pub(crate) word: Word,
    pub(crate) hdoc: Option<Rc<OnceCell<HdocBody>>>,
}

impl Redirect {
    pub(crate) fn pos(&self) -> Pos {
        self.fd.as_ref().map_or(self.op_pos, |fd| fd.pos)
    }

    pub(crate) fn end(&self) -> Pos {
        self.body().map_or_else(|| self.word.end(), Word::end)
    }

    pub(crate) fn body(&self) -> Option<&Word> {
        self.hdoc.as_ref()?.get()?.word.as_ref()
    }

    pub(crate) fn close_pos(&self) -> Pos {
        self.hdoc
            .as_ref()
            .and_then(|hdoc| hdoc.get())
            .map_or(Pos::NONE, |body| body.close_pos)
    }

    pub(crate) const fn is_hdoc(&self) -> bool {
        matches!(self.op, Token::Hdoc | Token::DashHdoc)
    }
}

#[derive(Debug, Default)]
pub(crate) struct CallExpr {
    pub(crate) assigns: Vec<Assign>,
    pub(crate) args: Vec<Word>,
}

#[derive(Debug)]
pub(crate) struct Subshell {
    pub(crate) lparen: Pos,
    pub(crate) rparen: Pos,
    pub(crate) stmts: Vec<Stmt>,
    pub(crate) last: Vec<Comment>,
}

impl Subshell {
    pub(crate) fn may_be_arithmetic(&self) -> bool {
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
pub(crate) struct Block {
    pub(crate) lbrace: Pos,
    pub(crate) rbrace: Pos,
    pub(crate) stmts: Vec<Stmt>,
    pub(crate) last: Vec<Comment>,
}

#[derive(Debug)]
pub(crate) struct TryClause {
    pub(crate) body: Block,
    pub(crate) always_pos: Pos,
    pub(crate) always: Block,
}

#[derive(Debug, Default)]
pub(crate) struct IfClause {
    pub(crate) position: Pos,
    pub(crate) then_pos: Pos,
    pub(crate) fi_pos: Pos,
    pub(crate) cond: Vec<Stmt>,
    pub(crate) cond_last: Vec<Comment>,
    pub(crate) then: Vec<Stmt>,
    pub(crate) then_last: Vec<Comment>,
    pub(crate) els: Option<Box<Self>>,
    pub(crate) last: Vec<Comment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoopForm {
    Do,
    Braces,
    Foreach,
    Short,
}

#[derive(Debug)]
pub(crate) struct LoopBody {
    pub(crate) do_pos: Pos,
    pub(crate) done_pos: Pos,
    pub(crate) form: LoopForm,
    pub(crate) stmts: Vec<Stmt>,
    pub(crate) last: Vec<Comment>,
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
pub(crate) struct WhileClause {
    pub(crate) while_pos: Pos,
    pub(crate) until: bool,
    pub(crate) cond: Vec<Stmt>,
    pub(crate) cond_last: Vec<Comment>,
    pub(crate) body: LoopBody,
}

#[derive(Debug)]
pub(crate) struct ForClause {
    pub(crate) for_pos: Pos,
    pub(crate) select: bool,
    pub(crate) header: Loop,
    pub(crate) body: LoopBody,
}

#[derive(Debug)]
pub(crate) struct RepeatClause {
    pub(crate) repeat_pos: Pos,
    pub(crate) count: Word,
    pub(crate) body: LoopBody,
}

#[derive(Debug)]
pub(crate) enum Loop {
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
pub(crate) struct WordIter {
    pub(crate) names: Vec<Lit>,
    pub(crate) in_pos: Pos,
    pub(crate) lparen: Pos,
    pub(crate) rparen: Pos,
    pub(crate) items: Vec<Word>,
}

#[derive(Debug)]
pub(crate) struct CStyleLoop {
    pub(crate) rparen: Pos,
    pub(crate) init: Option<ArithmExpr>,
    pub(crate) cond: Option<ArithmExpr>,
    pub(crate) post: Option<ArithmExpr>,
}

#[derive(Debug)]
pub(crate) struct BinaryCmd {
    pub(crate) op_pos: Pos,
    pub(crate) op: Token,
    pub(crate) x: Stmt,
    pub(crate) y: Stmt,
}

#[derive(Debug)]
pub(crate) struct FuncDecl {
    pub(crate) position: Pos,
    pub(crate) rsrv_word: bool,
    pub(crate) parens: bool,
    pub(crate) names: Vec<Lit>,
    pub(crate) body: Stmt,
    pub(crate) args: Vec<Word>,
}

#[derive(Debug, Default)]
pub(crate) struct Word {
    pub(crate) parts: Vec<WordPart>,
}

impl Word {
    pub(crate) fn pos(&self) -> Pos {
        self.parts.first().map_or(Pos::NONE, WordPart::pos)
    }

    pub(crate) fn end(&self) -> Pos {
        self.parts.last().map_or(Pos::NONE, WordPart::end)
    }

    pub(crate) fn lit(&self) -> Option<Cow<'_, str>> {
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
pub(crate) enum WordPart {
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
    pub(crate) fn pos(&self) -> Pos {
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

    pub(crate) fn end(&self) -> Pos {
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
pub(crate) struct Lit {
    pub(crate) pos: Pos,
    pub(crate) end: Pos,
    pub(crate) value: CompactString,
}

#[derive(Debug)]
pub(crate) struct SglQuoted {
    pub(crate) left: Pos,
    pub(crate) right: Pos,
    pub(crate) dollar: bool,
    pub(crate) value: CompactString,
}

#[derive(Debug)]
pub(crate) struct DblQuoted {
    pub(crate) left: Pos,
    pub(crate) right: Pos,
    pub(crate) dollar: bool,
    pub(crate) parts: Vec<WordPart>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SubstForm {
    Parens,
    Backquotes,
    TempFile,
    ReplyVar,
}

#[derive(Debug)]
pub(crate) struct CmdSubst {
    pub(crate) left: Pos,
    pub(crate) right: Pos,
    pub(crate) form: SubstForm,
    pub(crate) stmts: Vec<Stmt>,
    pub(crate) last: Vec<Comment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum OptState {
    #[default]
    Unset,
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ParamPrefix {
    #[default]
    None,
    Excl,
    Length,
    Width,
    IsSet,
}

#[derive(Debug, Default)]
pub(crate) struct ParamExp {
    pub(crate) dollar: Pos,
    pub(crate) rbrace: Pos,
    pub(crate) short: bool,
    pub(crate) flags: Option<Lit>,
    pub(crate) prefix: ParamPrefix,
    pub(crate) split: OptState,
    pub(crate) glob_subst: OptState,
    pub(crate) rc_expand: OptState,
    pub(crate) param: Option<Lit>,
    pub(crate) nested: Option<WordPart>,
    pub(crate) index: Option<ArithmExpr>,
    pub(crate) subscripts: Vec<ArithmExpr>,
    pub(crate) modifiers: Vec<Lit>,
    pub(crate) slice: Option<Slice>,
    pub(crate) repl: Option<Replace>,
    pub(crate) names: Option<Token>,
    pub(crate) exp: Option<Expansion>,
}

impl ParamExp {
    pub(crate) fn simple(&self) -> bool {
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

    pub(crate) const fn naked_index(&self) -> bool {
        self.short && self.index.is_some() && !self.dollar.is_valid()
    }

    pub(crate) fn pos(&self) -> Pos {
        if self.dollar.is_valid() {
            return self.dollar;
        }
        self.param.as_ref().map_or(Pos::NONE, |param| param.pos)
    }

    pub(crate) fn end(&self) -> Pos {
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
pub(crate) struct Slice {
    pub(crate) offset: Option<ArithmExpr>,
    pub(crate) length: Option<ArithmExpr>,
}

#[derive(Debug)]
pub(crate) struct Replace {
    pub(crate) all: bool,
    pub(crate) orig: Option<Word>,
    pub(crate) with: Option<Word>,
}

#[derive(Debug)]
pub(crate) struct Expansion {
    pub(crate) op: Token,
    pub(crate) word: Option<Word>,
}

#[derive(Debug)]
pub(crate) struct ArithmExp {
    pub(crate) left: Pos,
    pub(crate) right: Pos,
    pub(crate) bracket: bool,
    pub(crate) unsigned: bool,
    pub(crate) x: ArithmExpr,
}

#[derive(Debug)]
pub(crate) struct ArithmCmd {
    pub(crate) left: Pos,
    pub(crate) right: Pos,
    pub(crate) unsigned: bool,
    pub(crate) x: ArithmExpr,
}

#[derive(Debug)]
pub(crate) enum ArithmExpr {
    Word(Word),
    Binary(Box<BinaryArithm>),
    Unary(Box<UnaryArithm>),
    Paren(Box<ParenArithm>),
    Flags(Box<FlagsArithm>),
    Call(Box<CallArithm>),
}

impl ArithmExpr {
    pub(crate) fn pos(&self) -> Pos {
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

    pub(crate) fn end(&self) -> Pos {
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
pub(crate) struct BinaryArithm {
    pub(crate) op: Token,
    pub(crate) x: ArithmExpr,
    pub(crate) y: ArithmExpr,
}

#[derive(Debug)]
pub(crate) struct UnaryArithm {
    pub(crate) op_pos: Pos,
    pub(crate) op: Token,
    pub(crate) post: bool,
    pub(crate) x: ArithmExpr,
}

#[derive(Debug)]
pub(crate) struct ParenArithm {
    pub(crate) lparen: Pos,
    pub(crate) rparen: Pos,
    pub(crate) x: ArithmExpr,
}

#[derive(Debug)]
pub(crate) struct FlagsArithm {
    pub(crate) flags: Lit,
    pub(crate) x: Option<Word>,
}

#[derive(Debug)]
pub(crate) struct CallArithm {
    pub(crate) name: Lit,
    pub(crate) rparen: Pos,
    pub(crate) args: Vec<ArithmExpr>,
}

#[derive(Debug)]
pub(crate) struct CaseClause {
    pub(crate) case: Pos,
    pub(crate) in_pos: Pos,
    pub(crate) esac: Pos,
    pub(crate) braces: bool,
    pub(crate) word: Word,
    pub(crate) items: Vec<CaseItem>,
    pub(crate) last: Vec<Comment>,
}

#[derive(Debug)]
pub(crate) struct CaseItem {
    pub(crate) op: Token,
    pub(crate) op_pos: Pos,
    pub(crate) lparen: Pos,
    pub(crate) comments: Vec<Comment>,
    pub(crate) patterns: Vec<Word>,
    pub(crate) stmts: Vec<Stmt>,
    pub(crate) last: Vec<Comment>,
}

impl CaseItem {
    pub(crate) fn pos(&self) -> Pos {
        if self.lparen.is_valid() {
            return self.lparen;
        }
        self.patterns.first().map_or(Pos::NONE, Word::pos)
    }
}

#[derive(Debug)]
pub(crate) struct TestClause {
    pub(crate) left: Pos,
    pub(crate) right: Pos,
    pub(crate) x: TestExpr,
}

#[derive(Debug)]
pub(crate) enum TestExpr {
    Word(Word),
    Binary(Box<BinaryTest>),
    Unary(Box<UnaryTest>),
    Paren(Box<ParenTest>),
}

impl TestExpr {
    pub(crate) fn pos(&self) -> Pos {
        match self {
            Self::Word(x) => x.pos(),
            Self::Binary(x) => x.x.pos(),
            Self::Unary(x) => x.op_pos,
            Self::Paren(x) => x.lparen,
        }
    }

    pub(crate) fn end(&self) -> Pos {
        match self {
            Self::Word(x) => x.end(),
            Self::Binary(x) => x.y.end(),
            Self::Unary(x) => x.x.end(),
            Self::Paren(x) => x.rparen.add_col(1),
        }
    }
}

#[derive(Debug)]
pub(crate) struct BinaryTest {
    pub(crate) op: Token,
    pub(crate) x: TestExpr,
    pub(crate) y: TestExpr,
}

#[derive(Debug)]
pub(crate) struct UnaryTest {
    pub(crate) op_pos: Pos,
    pub(crate) op: Token,
    pub(crate) x: TestExpr,
}

#[derive(Debug)]
pub(crate) struct ParenTest {
    pub(crate) lparen: Pos,
    pub(crate) rparen: Pos,
    pub(crate) x: TestExpr,
}

#[derive(Debug)]
pub(crate) struct DeclClause {
    pub(crate) variant: Lit,
    pub(crate) args: Vec<Assign>,
    pub(crate) assigns: Vec<Assign>,
}

#[derive(Debug, Default)]
pub(crate) struct ArrayExpr {
    pub(crate) lparen: Pos,
    pub(crate) rparen: Pos,
    pub(crate) elems: Vec<ArrayElem>,
    pub(crate) last: Vec<Comment>,
}

#[derive(Debug, Default)]
pub(crate) struct ArrayElem {
    pub(crate) index: Option<ArithmExpr>,
    pub(crate) value: Option<Word>,
    pub(crate) comments: Vec<Comment>,
}

impl ArrayElem {
    pub(crate) fn pos(&self) -> Pos {
        match (&self.index, &self.value) {
            (Some(index), _) => index.pos(),
            (None, Some(value)) => value.pos(),
            (None, None) => Pos::NONE,
        }
    }

    pub(crate) fn end(&self) -> Pos {
        match (&self.value, &self.index) {
            (Some(value), _) => value.end(),
            (None, Some(index)) => index.end().add_col(2),
            (None, None) => Pos::NONE,
        }
    }
}

#[derive(Debug)]
pub(crate) struct ExtGlob {
    pub(crate) op_pos: Pos,
    pub(crate) op: Token,
    pub(crate) pattern: Lit,
}

#[derive(Debug)]
pub(crate) struct ProcSubst {
    pub(crate) op_pos: Pos,
    pub(crate) rparen: Pos,
    pub(crate) op: Token,
    pub(crate) stmts: Vec<Stmt>,
    pub(crate) last: Vec<Comment>,
}

#[derive(Debug)]
pub(crate) struct TimeClause {
    pub(crate) time: Pos,
    pub(crate) posix_format: bool,
    pub(crate) stmt: Option<Stmt>,
}

#[derive(Debug)]
pub(crate) struct CoprocClause {
    pub(crate) coproc: Pos,
    pub(crate) name: Option<Word>,
    pub(crate) stmt: Stmt,
}

#[derive(Debug)]
pub(crate) struct LetClause {
    pub(crate) let_pos: Pos,
    pub(crate) exprs: Vec<ArithmExpr>,
}

#[derive(Debug)]
pub(crate) struct TestDecl {
    pub(crate) position: Pos,
    pub(crate) description: Word,
    pub(crate) body: Stmt,
}
