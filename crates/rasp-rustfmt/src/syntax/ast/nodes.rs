use std::fmt;

use thin_vec::{ThinVec, thin_vec};

use crate::syntax::ast::token::{self, CommentKind, Delimiter};
use crate::syntax::ast::tokenstream::{DelimSpan, TokenStream};
use crate::syntax::ast::util::parser::{ExprPrecedence, Fixity};
use crate::syntax::span::{DUMMY_SP, Ident, Span, Spanned, Symbol, kw, respan, sym};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mutability {
    Not,
    Mut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pinnedness {
    Not,
    Pinned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Movability {
    Static,
    Movable,
}

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub(crate) struct Label {
    pub(crate) ident: Ident,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Lifetime {
    pub(crate) ident: Ident,
}

impl fmt::Display for Lifetime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.ident.name)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Path {
    pub(crate) span: Span,
    pub(crate) segments: ThinVec<PathSegment>,
}

impl Path {
    pub(crate) fn from_ident(ident: Ident) -> Path {
        Path {
            segments: thin_vec![PathSegment::from_ident(ident)],
            span: ident.span,
        }
    }

    pub(crate) fn is_global(&self) -> bool {
        self.segments
            .first()
            .is_some_and(|segment| segment.ident.name == kw::PathRoot)
    }

    pub(crate) fn is_single_argless_ident(&self) -> bool {
        self.segments.len() == 1 && self.segments[0].args.is_none()
    }

    pub(crate) fn as_single_argless_ident(&self) -> Option<Ident> {
        self.is_single_argless_ident()
            .then(|| self.segments[0].ident)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PathSegment {
    pub(crate) ident: Ident,

    pub(crate) args: Option<Box<GenericArgs>>,
}

impl PathSegment {
    pub(crate) fn from_ident(ident: Ident) -> Self {
        PathSegment { ident, args: None }
    }

    pub(crate) fn path_root(span: Span) -> Self {
        PathSegment::from_ident(Ident::new(kw::PathRoot, span))
    }

    pub(crate) fn span(&self) -> Span {
        match &self.args {
            Some(args) => self.ident.span.to(args.span()),
            None => self.ident.span,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum GenericArgs {
    AngleBracketed(AngleBracketedArgs),
    Parenthesized(ParenthesizedArgs),
    ParenthesizedElided(Span),
}

impl GenericArgs {
    pub(crate) fn is_angle_bracketed(&self) -> bool {
        matches!(self, GenericArgs::AngleBracketed(..))
    }

    pub(crate) fn span(&self) -> Span {
        match self {
            GenericArgs::AngleBracketed(data) => data.span,
            GenericArgs::Parenthesized(data) => data.span,
            GenericArgs::ParenthesizedElided(span) => *span,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum GenericArg {
    Lifetime(Lifetime),
    Type(Box<Ty>),
    Const(AnonConst),
}

impl GenericArg {
    pub(crate) fn span(&self) -> Span {
        match self {
            GenericArg::Lifetime(lt) => lt.ident.span,
            GenericArg::Type(ty) => ty.span,
            GenericArg::Const(ct) => ct.value.span,
        }
    }

    pub(crate) fn is_maybe_parenthesised_infer(&self) -> bool {
        match self {
            GenericArg::Lifetime(lt) => lt.ident.name == kw::UnderscoreLifetime,
            GenericArg::Type(ty) => ty.is_maybe_parenthesised_infer(),
            GenericArg::Const(_) => false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct AngleBracketedArgs {
    pub(crate) span: Span,
    pub(crate) args: ThinVec<AngleBracketedArg>,
}

#[derive(Clone, Debug)]
pub(crate) enum AngleBracketedArg {
    Arg(GenericArg),
    Constraint(AssocItemConstraint),
}

impl AngleBracketedArg {
    pub(crate) fn span(&self) -> Span {
        match self {
            AngleBracketedArg::Arg(arg) => arg.span(),
            AngleBracketedArg::Constraint(constraint) => constraint.span,
        }
    }
}

impl From<AngleBracketedArgs> for Box<GenericArgs> {
    fn from(val: AngleBracketedArgs) -> Self {
        Box::new(GenericArgs::AngleBracketed(val))
    }
}

impl From<ParenthesizedArgs> for Box<GenericArgs> {
    fn from(val: ParenthesizedArgs) -> Self {
        Box::new(GenericArgs::Parenthesized(val))
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ParenthesizedArgs {
    pub(crate) span: Span,

    pub(crate) inputs: ThinVec<Param>,

    pub(crate) inputs_span: Span,

    pub(crate) output: FnRetTy,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) struct TraitBoundModifiers {
    pub(crate) constness: BoundConstness,
    pub(crate) asyncness: BoundAsyncness,
    pub(crate) polarity: BoundPolarity,
}

impl TraitBoundModifiers {
    pub(crate) const NONE: Self = Self {
        constness: BoundConstness::Never,
        asyncness: BoundAsyncness::Normal,
        polarity: BoundPolarity::Positive,
    };
}

#[derive(Clone, Debug)]
pub(crate) enum GenericBound {
    Trait(PolyTraitRef),
    Outlives(Lifetime),
    Use(ThinVec<PreciseCapturingArg>, Span),
}

impl GenericBound {
    pub(crate) fn span(&self) -> Span {
        match self {
            GenericBound::Trait(t, ..) => t.span,
            GenericBound::Outlives(l) => l.ident.span,
            GenericBound::Use(_, span) => *span,
        }
    }
}

pub(crate) type GenericBounds = ThinVec<GenericBound>;

#[derive(Clone, Debug)]
pub(crate) enum GenericParamKind {
    Lifetime,
    Type {
        default: Option<Box<Ty>>,
    },
    Const {
        ty: Box<Ty>,
        span: Span,
        default: Option<AnonConst>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct GenericParam {
    pub(crate) ident: Ident,
    pub(crate) attrs: AttrVec,
    pub(crate) bounds: GenericBounds,
    pub(crate) kind: GenericParamKind,
    pub(crate) colon_span: Option<Span>,
}

impl GenericParam {
    pub(crate) fn span(&self) -> Span {
        match &self.kind {
            GenericParamKind::Lifetime | GenericParamKind::Type { default: None } => {
                self.ident.span
            }
            GenericParamKind::Type { default: Some(ty) } => self.ident.span.to(ty.span),
            GenericParamKind::Const { span, .. } => *span,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Generics {
    pub(crate) params: ThinVec<GenericParam>,
    pub(crate) where_clause: WhereClause,
    pub(crate) span: Span,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct WhereClause {
    pub(crate) has_where_token: bool,
    pub(crate) predicates: ThinVec<WherePredicate>,
    pub(crate) span: Span,
}

impl WhereClause {
    pub(crate) fn is_empty(&self) -> bool {
        !self.has_where_token && self.predicates.is_empty()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct WherePredicate {
    pub(crate) attrs: AttrVec,
    pub(crate) kind: WherePredicateKind,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum WherePredicateKind {
    BoundPredicate(WhereBoundPredicate),
    RegionPredicate(WhereRegionPredicate),
}

#[derive(Clone, Debug)]
pub(crate) struct WhereBoundPredicate {
    pub(crate) bound_generic_params: ThinVec<GenericParam>,
    pub(crate) bounded_ty: Box<Ty>,
    pub(crate) bounds: GenericBounds,
}

#[derive(Clone, Debug)]
pub(crate) struct WhereRegionPredicate {
    pub(crate) lifetime: Lifetime,
    pub(crate) bounds: GenericBounds,
}

#[derive(Clone, Debug)]
pub(crate) struct Crate {
    pub(crate) attrs: AttrVec,
    pub(crate) items: ThinVec<Box<Item>>,
    pub(crate) spans: ModSpans,
}

#[derive(Clone, Debug)]
pub(crate) struct MetaItem {
    pub(crate) unsafety: Safety,
    pub(crate) path: Path,
    pub(crate) kind: MetaItemKind,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum MetaItemKind {
    Word,

    List(ThinVec<MetaItemInner>),

    NameValue(MetaItemLit),
}

#[derive(Clone, Debug)]
pub(crate) enum MetaItemInner {
    MetaItem(MetaItem),

    Lit(MetaItemLit),
}

#[derive(Clone, Debug)]
pub(crate) struct Block {
    pub(crate) stmts: ThinVec<Stmt>,
    pub(crate) rules: BlockCheckMode,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) struct Pat {
    pub(crate) kind: PatKind,
    pub(crate) span: Span,
}

impl Pat {
    pub(crate) fn is_rest(&self) -> bool {
        matches!(self.kind, PatKind::Rest)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PatField {
    pub(crate) ident: Ident,
    pub(crate) pat: Box<Pat>,
    pub(crate) is_shorthand: bool,
    pub(crate) attrs: AttrVec,
    pub(crate) span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ByRef {
    Yes(Pinnedness, Mutability),
    No,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BindingMode(pub(crate) ByRef, pub(crate) Mutability);

impl BindingMode {
    pub(crate) const NONE: Self = Self(ByRef::No, Mutability::Not);
    pub(crate) const REF: Self = Self(
        ByRef::Yes(Pinnedness::Not, Mutability::Not),
        Mutability::Not,
    );
    pub(crate) const REF_PIN: Self = Self(
        ByRef::Yes(Pinnedness::Pinned, Mutability::Not),
        Mutability::Not,
    );
    pub(crate) const MUT: Self = Self(ByRef::No, Mutability::Mut);
    pub(crate) const REF_MUT: Self = Self(
        ByRef::Yes(Pinnedness::Not, Mutability::Mut),
        Mutability::Not,
    );
    pub(crate) const REF_PIN_MUT: Self = Self(
        ByRef::Yes(Pinnedness::Pinned, Mutability::Mut),
        Mutability::Not,
    );
    pub(crate) const MUT_REF: Self = Self(
        ByRef::Yes(Pinnedness::Not, Mutability::Not),
        Mutability::Mut,
    );
    pub(crate) const MUT_REF_PIN: Self = Self(
        ByRef::Yes(Pinnedness::Pinned, Mutability::Not),
        Mutability::Mut,
    );
    pub(crate) const MUT_REF_MUT: Self = Self(
        ByRef::Yes(Pinnedness::Not, Mutability::Mut),
        Mutability::Mut,
    );
    pub(crate) const MUT_REF_PIN_MUT: Self = Self(
        ByRef::Yes(Pinnedness::Pinned, Mutability::Mut),
        Mutability::Mut,
    );

    pub(crate) fn prefix_str(self) -> &'static str {
        match self {
            Self::NONE => "",
            Self::REF => "ref ",
            Self::REF_PIN => "ref pin const ",
            Self::MUT => "mut ",
            Self::REF_MUT => "ref mut ",
            Self::REF_PIN_MUT => "ref pin mut ",
            Self::MUT_REF => "mut ref ",
            Self::MUT_REF_PIN => "mut ref pin ",
            Self::MUT_REF_MUT => "mut ref mut ",
            Self::MUT_REF_PIN_MUT => "mut ref pin mut ",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum RangeEnd {
    Included(RangeSyntax),
    Excluded,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum RangeSyntax {
    DotDotDot,
    DotDotEq,
}

#[derive(Clone, Debug)]
pub(crate) enum PatKind {
    Missing,

    Wild,

    Ident(BindingMode, Ident, Option<Box<Pat>>),

    Struct(Option<Box<QSelf>>, Path, ThinVec<PatField>, PatFieldsRest),

    TupleStruct(Option<Box<QSelf>>, Path, ThinVec<Pat>),

    Or(ThinVec<Pat>),

    Path(Option<Box<QSelf>>, Path),

    Tuple(ThinVec<Pat>),

    Deref(Box<Pat>),

    Ref(Box<Pat>, Pinnedness, Mutability),

    Expr(Box<Expr>),

    Range(Option<Box<Expr>>, Option<Box<Expr>>, Spanned<RangeEnd>),

    Slice(ThinVec<Pat>),

    Rest,

    Never,

    Guard(Box<Pat>, Box<Guard>),

    Paren(Box<Pat>),

    MacCall(Box<MacCall>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PatFieldsRest {
    Rest(Span),
    None,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BorrowKind {
    Ref,
    Raw,
    Pin,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum BinOpKind {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    BitXor,
    BitAnd,
    BitOr,
    Shl,
    Shr,
    Eq,
    Lt,
    Le,
    Ne,
    Ge,
    Gt,
}

impl BinOpKind {
    pub(crate) fn as_str(&self) -> &'static str {
        use BinOpKind::*;
        match self {
            Add => "+",
            Sub => "-",
            Mul => "*",
            Div => "/",
            Rem => "%",
            And => "&&",
            Or => "||",
            BitXor => "^",
            BitAnd => "&",
            BitOr => "|",
            Shl => "<<",
            Shr => ">>",
            Eq => "==",
            Lt => "<",
            Le => "<=",
            Ne => "!=",
            Ge => ">=",
            Gt => ">",
        }
    }

    pub(crate) fn is_lazy(&self) -> bool {
        matches!(self, BinOpKind::And | BinOpKind::Or)
    }

    pub(crate) fn precedence(&self) -> ExprPrecedence {
        use BinOpKind::*;
        match *self {
            Mul | Div | Rem => ExprPrecedence::Product,
            Add | Sub => ExprPrecedence::Sum,
            Shl | Shr => ExprPrecedence::Shift,
            BitAnd => ExprPrecedence::BitAnd,
            BitXor => ExprPrecedence::BitXor,
            BitOr => ExprPrecedence::BitOr,
            Lt | Gt | Le | Ge | Eq | Ne => ExprPrecedence::Compare,
            And => ExprPrecedence::LAnd,
            Or => ExprPrecedence::LOr,
        }
    }

    pub(crate) fn fixity(&self) -> Fixity {
        use BinOpKind::*;
        match self {
            Eq | Ne | Lt | Le | Gt | Ge => Fixity::None,
            Add | Sub | Mul | Div | Rem | And | Or | BitXor | BitAnd | BitOr | Shl | Shr => {
                Fixity::Left
            }
        }
    }

    pub(crate) fn is_comparison(self) -> bool {
        use BinOpKind::*;
        match self {
            Eq | Ne | Lt | Le | Gt | Ge => true,
            Add | Sub | Mul | Div | Rem | And | Or | BitXor | BitAnd | BitOr | Shl | Shr => false,
        }
    }

    pub(crate) fn is_by_value(self) -> bool {
        !self.is_comparison()
    }
}

pub(crate) type BinOp = Spanned<BinOpKind>;

impl From<AssignOpKind> for BinOpKind {
    fn from(op: AssignOpKind) -> BinOpKind {
        match op {
            AssignOpKind::AddAssign => BinOpKind::Add,
            AssignOpKind::SubAssign => BinOpKind::Sub,
            AssignOpKind::MulAssign => BinOpKind::Mul,
            AssignOpKind::DivAssign => BinOpKind::Div,
            AssignOpKind::RemAssign => BinOpKind::Rem,
            AssignOpKind::BitXorAssign => BinOpKind::BitXor,
            AssignOpKind::BitAndAssign => BinOpKind::BitAnd,
            AssignOpKind::BitOrAssign => BinOpKind::BitOr,
            AssignOpKind::ShlAssign => BinOpKind::Shl,
            AssignOpKind::ShrAssign => BinOpKind::Shr,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AssignOpKind {
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
    RemAssign,
    BitXorAssign,
    BitAndAssign,
    BitOrAssign,
    ShlAssign,
    ShrAssign,
}

impl AssignOpKind {
    pub(crate) fn as_str(&self) -> &'static str {
        use AssignOpKind::*;
        match self {
            AddAssign => "+=",
            SubAssign => "-=",
            MulAssign => "*=",
            DivAssign => "/=",
            RemAssign => "%=",
            BitXorAssign => "^=",
            BitAndAssign => "&=",
            BitOrAssign => "|=",
            ShlAssign => "<<=",
            ShrAssign => ">>=",
        }
    }

    pub(crate) fn is_by_value(self) -> bool {
        true
    }
}

pub(crate) type AssignOp = Spanned<AssignOpKind>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum UnOp {
    Deref,
    Not,
    Neg,
}

impl UnOp {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            UnOp::Deref => "*",
            UnOp::Not => "!",
            UnOp::Neg => "-",
        }
    }

    pub(crate) fn is_by_value(self) -> bool {
        matches!(self, Self::Neg | Self::Not)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Stmt {
    pub(crate) kind: StmtKind,
    pub(crate) span: Span,
}

impl Stmt {
    pub(crate) fn has_trailing_semicolon(&self) -> bool {
        match &self.kind {
            StmtKind::Semi(_) => true,
            StmtKind::MacCall(mac) => matches!(mac.style, MacStmtStyle::Semicolon),
            _ => false,
        }
    }

    pub(crate) fn add_trailing_semicolon(mut self) -> Self {
        self.kind = match self.kind {
            StmtKind::Expr(expr) => StmtKind::Semi(expr),
            StmtKind::MacCall(mut mac) => {
                mac.style = MacStmtStyle::Semicolon;
                StmtKind::MacCall(mac)
            }
            kind => kind,
        };

        self
    }

    pub(crate) fn is_item(&self) -> bool {
        matches!(self.kind, StmtKind::Item(_))
    }

    pub(crate) fn is_expr(&self) -> bool {
        matches!(self.kind, StmtKind::Expr(_))
    }
}

#[derive(Clone, Debug)]
pub(crate) enum StmtKind {
    Let(Box<Local>),
    Item(Box<Item>),
    Expr(Box<Expr>),
    Semi(Box<Expr>),
    Empty,
    MacCall(Box<MacCallStmt>),
}

#[derive(Clone, Debug)]
pub(crate) struct MacCallStmt {
    pub(crate) mac: Box<MacCall>,
    pub(crate) style: MacStmtStyle,
    pub(crate) attrs: AttrVec,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum MacStmtStyle {
    Semicolon,
    Braces,
    NoBraces,
}

#[derive(Clone, Debug)]
pub(crate) struct Local {
    pub(crate) super_: Option<Span>,
    pub(crate) pat: Box<Pat>,
    pub(crate) ty: Option<Box<Ty>>,
    pub(crate) kind: LocalKind,
    pub(crate) span: Span,
    pub(crate) colon_sp: Option<Span>,
    pub(crate) attrs: AttrVec,
}

#[derive(Clone, Debug)]
pub(crate) enum LocalKind {
    Decl,
    Init(Box<Expr>),
    InitElse(Box<Expr>, Box<Block>),
}

impl LocalKind {
    pub(crate) fn init(&self) -> Option<&Expr> {
        match self {
            Self::Decl => None,
            Self::Init(i) | Self::InitElse(i, _) => Some(i),
        }
    }

    pub(crate) fn init_else_opt(&self) -> Option<(&Expr, Option<&Block>)> {
        match self {
            Self::Decl => None,
            Self::Init(init) => Some((init, None)),
            Self::InitElse(init, els) => Some((init, Some(els))),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Arm {
    pub(crate) attrs: AttrVec,
    pub(crate) pat: Box<Pat>,
    pub(crate) guard: Option<Box<Guard>>,
    pub(crate) body: Option<Box<Expr>>,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) struct ExprField {
    pub(crate) attrs: AttrVec,
    pub(crate) span: Span,
    pub(crate) ident: Ident,
    pub(crate) expr: Box<Expr>,
    pub(crate) is_shorthand: bool,
}

#[derive(Clone, PartialEq, Debug, Copy)]
pub(crate) enum BlockCheckMode {
    Default,
    Unsafe(UnsafeSource),
}

#[derive(Clone, PartialEq, Debug, Copy)]
pub(crate) enum UnsafeSource {
    CompilerGenerated,
    UserProvided,
}

#[derive(Clone, Debug)]
pub(crate) struct AnonConst {
    pub(crate) value: Box<Expr>,
}

#[derive(Clone, Debug)]
pub(crate) struct Expr {
    pub(crate) kind: ExprKind,
    pub(crate) span: Span,
    pub(crate) attrs: AttrVec,
}

impl Expr {
    pub(crate) fn precedence(&self) -> ExprPrecedence {
        fn prefix_attrs_precedence(attrs: &AttrVec) -> ExprPrecedence {
            for attr in attrs {
                if let AttrStyle::Outer = attr.style {
                    return ExprPrecedence::Prefix;
                }
            }
            ExprPrecedence::Unambiguous
        }

        match &self.kind {
            ExprKind::Closure(closure) => match closure.fn_decl.output {
                FnRetTy::Default(_) => ExprPrecedence::Jump,
                FnRetTy::Ty(_) => prefix_attrs_precedence(&self.attrs),
            },

            ExprKind::Break(_, value)
            | ExprKind::Ret(value)
            | ExprKind::Yield(YieldKind::Prefix(value))
            | ExprKind::Yeet(value) => match value {
                Some(_) => ExprPrecedence::Jump,
                None => prefix_attrs_precedence(&self.attrs),
            },

            ExprKind::Become(_) => ExprPrecedence::Jump,

            ExprKind::Range(..) => ExprPrecedence::Range,

            ExprKind::Binary(op, ..) => op.node.precedence(),
            ExprKind::Cast(..) => ExprPrecedence::Cast,

            ExprKind::Assign(..) | ExprKind::AssignOp(..) => ExprPrecedence::Assign,

            ExprKind::AddrOf(..) => ExprPrecedence::Prefix,

            ExprKind::Let(..) | ExprKind::Move(..) | ExprKind::Unary(..) => ExprPrecedence::Prefix,

            ExprKind::Array(_)
            | ExprKind::Await(..)
            | ExprKind::Use(..)
            | ExprKind::Block(..)
            | ExprKind::Call(..)
            | ExprKind::ConstBlock(_)
            | ExprKind::Continue(..)
            | ExprKind::Field(..)
            | ExprKind::ForLoop { .. }
            | ExprKind::Gen(..)
            | ExprKind::If(..)
            | ExprKind::Index(..)
            | ExprKind::Lit(_)
            | ExprKind::Loop(..)
            | ExprKind::MacCall(..)
            | ExprKind::Match(..)
            | ExprKind::MethodCall(..)
            | ExprKind::OffsetOf(..)
            | ExprKind::Paren(..)
            | ExprKind::Path(..)
            | ExprKind::Repeat(..)
            | ExprKind::Struct(..)
            | ExprKind::Try(..)
            | ExprKind::TryBlock(..)
            | ExprKind::Tup(_)
            | ExprKind::Type(..)
            | ExprKind::Underscore
            | ExprKind::UnsafeBinderCast(..)
            | ExprKind::While(..)
            | ExprKind::Yield(YieldKind::Postfix(..)) => prefix_attrs_precedence(&self.attrs),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ForLoop {
    pub(crate) pat: Box<Pat>,
    pub(crate) iter: Box<Expr>,
    pub(crate) body: Box<Block>,
    pub(crate) label: Option<Label>,
    pub(crate) kind: ForLoopKind,
}

#[derive(Clone, Debug)]
pub(crate) struct Closure {
    pub(crate) binder: ClosureBinder,
    pub(crate) capture_clause: CaptureBy,
    pub(crate) constness: Const,
    pub(crate) coroutine_marker: Option<CoroutineMarker>,
    pub(crate) movability: Movability,
    pub(crate) fn_decl: Box<FnDecl>,
    pub(crate) body: Box<Expr>,
    pub(crate) fn_decl_span: Span,
    pub(crate) fn_arg_span: Span,
}

#[derive(Copy, Clone, PartialEq, Debug)]
pub(crate) enum RangeLimits {
    HalfOpen,
    Closed,
}

impl RangeLimits {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            RangeLimits::HalfOpen => "..",
            RangeLimits::Closed => "..=",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct MethodCall {
    pub(crate) seg: PathSegment,
    pub(crate) receiver: Box<Expr>,
    pub(crate) args: ThinVec<Box<Expr>>,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum StructRest {
    Base(Box<Expr>),
    Rest(Span),
    None,
}

#[derive(Clone, Debug)]
pub(crate) struct StructExpr {
    pub(crate) qself: Option<Box<QSelf>>,
    pub(crate) path: Path,
    pub(crate) fields: ThinVec<ExprField>,
    pub(crate) rest: StructRest,
}

#[derive(Clone, Debug)]
pub(crate) enum ExprKind {
    Array(ThinVec<Box<Expr>>),
    ConstBlock(AnonConst),
    Call(Box<Expr>, ThinVec<Box<Expr>>),
    MethodCall(Box<MethodCall>),
    Tup(ThinVec<Box<Expr>>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Unary(UnOp, Box<Expr>),
    Move(Box<Expr>, Span),
    Lit(token::Lit),
    Cast(Box<Expr>, Box<Ty>),
    Type(Box<Expr>, Box<Ty>),
    Let(Box<Pat>, Box<Expr>, Span),
    If(Box<Expr>, Box<Block>, Option<Box<Expr>>),
    While(Box<Expr>, Box<Block>, Option<Label>),
    ForLoop(Box<ForLoop>),
    Loop(Box<Block>, Option<Label>, Span),
    Match(Box<Expr>, ThinVec<Arm>, MatchKind),
    Closure(Box<Closure>),
    Block(Box<Block>, Option<Label>),
    Gen(CaptureBy, Box<Block>, CoroutineKind, Span),
    Await(Box<Expr>, Span),
    Use(Box<Expr>, Span),

    TryBlock(Box<Block>, Option<Box<Ty>>),

    Assign(Box<Expr>, Box<Expr>, Span),
    AssignOp(AssignOp, Box<Expr>, Box<Expr>),
    Field(Box<Expr>, Ident),
    Index(Box<Expr>, Box<Expr>, Span),
    Range(Option<Box<Expr>>, Option<Box<Expr>>, RangeLimits),
    Underscore,

    Path(Option<Box<QSelf>>, Path),

    AddrOf(BorrowKind, Mutability, Box<Expr>),
    Break(Option<Label>, Option<Box<Expr>>),
    Continue(Option<Label>),
    Ret(Option<Box<Expr>>),

    OffsetOf(Box<Ty>, ThinVec<Ident>),

    MacCall(Box<MacCall>),

    Struct(Box<StructExpr>),

    Repeat(Box<Expr>, AnonConst),

    Paren(Box<Expr>),

    Try(Box<Expr>),

    Yield(YieldKind),

    Yeet(Option<Box<Expr>>),

    Become(Box<Expr>),

    UnsafeBinderCast(UnsafeBinderCastKind, Box<Expr>, Option<Box<Ty>>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ForLoopKind {
    For,
    ForAwait,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CoroutineKind {
    Async,
    Gen,
    AsyncGen,
}

impl fmt::Display for CoroutineKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(f)
    }
}

impl CoroutineKind {
    pub(crate) fn is_gen(&self) -> bool {
        match self {
            CoroutineKind::Async => false,
            CoroutineKind::Gen | CoroutineKind::AsyncGen => true,
        }
    }

    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            CoroutineKind::Async => "async",
            CoroutineKind::Gen => "gen",
            CoroutineKind::AsyncGen => "async gen",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum UnsafeBinderCastKind {
    Wrap,
    Unwrap,
}

#[derive(Clone, Debug)]
pub(crate) struct QSelf {
    pub(crate) ty: Box<Ty>,

    pub(crate) path_span: Span,
    pub(crate) position: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum CaptureBy {
    Value { move_kw: Span },
    Ref,
    Use { use_kw: Span },
}

#[derive(Clone, Debug)]
pub(crate) enum ClosureBinder {
    NotPresent,
    For {
        span: Span,

        generic_params: ThinVec<GenericParam>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct MacCall {
    pub(crate) path: Path,
    pub(crate) args: Box<DelimArgs>,
}

impl MacCall {
    pub(crate) fn span(&self) -> Span {
        self.path.span.to(self.args.dspan.entire())
    }
}

#[derive(Clone, Debug)]
pub(crate) enum AttrArgs {
    Empty,
    Delimited(DelimArgs),
    Eq { eq_span: Span, expr: Box<Expr> },
}

impl AttrArgs {
    pub(crate) fn span(&self) -> Option<Span> {
        match self {
            AttrArgs::Empty => None,
            AttrArgs::Delimited(args) => Some(args.dspan.entire()),
            AttrArgs::Eq { eq_span, expr } => Some(eq_span.to(expr.span)),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct DelimArgs {
    pub(crate) dspan: DelimSpan,
    pub(crate) delim: Delimiter,
    pub(crate) tokens: TokenStream,
}

impl DelimArgs {
    pub(crate) fn need_semicolon(&self) -> bool {
        !matches!(
            self,
            DelimArgs {
                delim: Delimiter::Brace,
                ..
            }
        )
    }
}

#[derive(Clone, Debug)]
pub(crate) struct MacroDef {
    pub(crate) body: Box<DelimArgs>,
    pub(crate) macro_rules: bool,
}

#[derive(Clone, Debug, Copy, Hash, Eq, PartialEq)]
pub(crate) enum StrStyle {
    Cooked,
    Raw(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MatchKind {
    Prefix,
    Postfix,
}

#[derive(Clone, Debug)]
pub(crate) enum YieldKind {
    Prefix(Option<Box<Expr>>),
    Postfix(Box<Expr>),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct MetaItemLit {
    pub(crate) lit: token::Lit,
    pub(crate) span: Span,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct StrLit {
    pub(crate) symbol: Symbol,
    pub(crate) suffix: Option<Symbol>,
    pub(crate) symbol_unescaped: Symbol,
    pub(crate) style: StrStyle,
    pub(crate) span: Span,
}

impl StrLit {
    pub(crate) fn as_token_lit(&self) -> token::Lit {
        let token_kind = match self.style {
            StrStyle::Cooked => token::Str,
            StrStyle::Raw(n) => token::StrRaw(n),
        };
        token::Lit::new(token_kind, self.symbol, self.suffix)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct MutTy {
    pub(crate) ty: Box<Ty>,
    pub(crate) mutbl: Mutability,
}

#[derive(Clone, Debug)]
pub(crate) struct FnSig {
    pub(crate) header: FnHeader,
    pub(crate) decl: Box<FnDecl>,
    pub(crate) span: Span,
}

impl FnSig {
    pub(crate) fn header_span(&self) -> Span {
        self.header.span().unwrap_or(self.span.shrink_to_lo())
    }

    pub(crate) fn safety_span(&self) -> Span {
        match self.header.safety {
            Safety::Unsafe(span) | Safety::Safe(span) => span,
            Safety::Default => {
                if let Some(extern_span) = self.header.ext.span() {
                    return extern_span.shrink_to_lo();
                }

                self.header_span().shrink_to_hi()
            }
        }
    }

    pub(crate) fn extern_span(&self) -> Span {
        self.header
            .ext
            .span()
            .unwrap_or(self.safety_span().shrink_to_hi())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct AssocItemConstraint {
    pub(crate) ident: Ident,
    pub(crate) gen_args: Option<GenericArgs>,
    pub(crate) kind: AssocItemConstraintKind,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum Term {
    Ty(Box<Ty>),
    Const(AnonConst),
}

impl From<Box<Ty>> for Term {
    fn from(v: Box<Ty>) -> Self {
        Term::Ty(v)
    }
}

impl From<AnonConst> for Term {
    fn from(v: AnonConst) -> Self {
        Term::Const(v)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum AssocItemConstraintKind {
    Equality { term: Term },
    Bound { bounds: GenericBounds },
}

#[derive(Clone, Debug)]
pub(crate) struct Ty {
    pub(crate) kind: TyKind,
    pub(crate) span: Span,
}

impl Ty {
    pub(crate) fn peel_refs(&self) -> &Self {
        let mut final_ty = self;
        while let TyKind::Ref(_, MutTy { ty, .. }) | TyKind::Ptr(MutTy { ty, .. }) = &final_ty.kind
        {
            final_ty = ty;
        }
        final_ty
    }

    pub(crate) fn is_maybe_parenthesised_infer(&self) -> bool {
        match &self.kind {
            TyKind::Infer => true,
            TyKind::Paren(inner) => inner.is_maybe_parenthesised_infer(),
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct FnPtrTy {
    pub(crate) safety: Safety,
    pub(crate) ext: Extern,
    pub(crate) generic_params: ThinVec<GenericParam>,
    pub(crate) decl: Box<FnDecl>,
    pub(crate) decl_span: Span,
}

impl FnPtrTy {
    pub(crate) fn header(&self) -> FnHeader {
        FnHeader {
            constness: Const::No,
            coroutine_marker: None,
            safety: self.safety,
            ext: self.ext,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct UnsafeBinderTy {
    pub(crate) generic_params: ThinVec<GenericParam>,
    pub(crate) inner_ty: Box<Ty>,
}

#[derive(Clone, Debug)]
pub(crate) enum TyKind {
    Slice(Box<Ty>),
    Array(Box<Ty>, AnonConst),
    Ptr(MutTy),
    Ref(Option<Lifetime>, MutTy),
    PinnedRef(Option<Lifetime>, MutTy),
    FnPtr(Box<FnPtrTy>),
    UnsafeBinder(Box<UnsafeBinderTy>),
    Never,
    Tup(ThinVec<Box<Ty>>),
    Path(Option<Box<QSelf>>, Path),
    TraitObject(GenericBounds, TraitObjectSyntax),
    ImplTrait(GenericBounds),
    Paren(Box<Ty>),
    Infer,
    ImplicitSelf,
    MacCall(Box<MacCall>),
    CVarArgs,
    Pat(Box<Ty>, Box<TyPat>),
    FieldOf(Box<Ty>, Option<Ident>, Ident),
    View(Box<Ty>, ThinVec<Ident>),
}

impl TyKind {
    pub(crate) fn is_implicit_self(&self) -> bool {
        matches!(self, TyKind::ImplicitSelf)
    }

    pub(crate) fn is_unit(&self) -> bool {
        matches!(self, TyKind::Tup(tys) if tys.is_empty())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct TyPat {
    pub(crate) kind: TyPatKind,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum TyPatKind {
    Range(
        Option<Box<AnonConst>>,
        Option<Box<AnonConst>>,
        Spanned<RangeEnd>,
    ),

    NotNull,

    Or(ThinVec<TyPat>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
pub(crate) enum TraitObjectSyntax {
    Dyn = 0,
    None = 1,
}

#[derive(Clone, Debug)]
pub(crate) enum PreciseCapturingArg {
    Lifetime(Lifetime),
    Arg(Path),
}

#[derive(Clone, Debug)]
pub(crate) struct Param {
    pub(crate) attrs: AttrVec,
    pub(crate) ty: Box<Ty>,
    pub(crate) pat: Box<Pat>,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum SelfKind {
    Value(Mutability),
    Region(Option<Lifetime>, Mutability),
    Pinned(Option<Lifetime>, Mutability),
    Explicit(Box<Ty>, Mutability),
}

pub(crate) type ExplicitSelf = Spanned<SelfKind>;

impl Param {
    pub(crate) fn to_self(&self) -> Option<ExplicitSelf> {
        if let PatKind::Ident(BindingMode(ByRef::No, mutbl), ident, _) = self.pat.kind {
            if ident.name == kw::SelfLower {
                return match self.ty.kind {
                    TyKind::ImplicitSelf => Some(respan(self.pat.span, SelfKind::Value(mutbl))),
                    TyKind::Ref(lt, MutTy { ref ty, mutbl }) if ty.kind.is_implicit_self() => {
                        Some(respan(self.pat.span, SelfKind::Region(lt, mutbl)))
                    }
                    TyKind::PinnedRef(lt, MutTy { ref ty, mutbl })
                        if ty.kind.is_implicit_self() =>
                    {
                        Some(respan(self.pat.span, SelfKind::Pinned(lt, mutbl)))
                    }
                    _ => Some(respan(
                        self.pat.span.to(self.ty.span),
                        SelfKind::Explicit(self.ty.clone(), mutbl),
                    )),
                };
            }
        }
        None
    }

    pub(crate) fn is_self(&self) -> bool {
        if let PatKind::Ident(_, ident, _) = self.pat.kind {
            ident.name == kw::SelfLower
        } else {
            false
        }
    }

    pub(crate) fn from_self(attrs: AttrVec, eself: ExplicitSelf, eself_ident: Ident) -> Param {
        let span = eself.span.to(eself_ident.span);
        let infer_ty = Box::new(Ty {
            kind: TyKind::ImplicitSelf,
            span: eself_ident.span,
        });
        let (mutbl, ty) = match eself.node {
            SelfKind::Explicit(ty, mutbl) => (mutbl, ty),
            SelfKind::Value(mutbl) => (mutbl, infer_ty),
            SelfKind::Region(lt, mutbl) => (
                Mutability::Not,
                Box::new(Ty {
                    kind: TyKind::Ref(
                        lt,
                        MutTy {
                            ty: infer_ty,
                            mutbl,
                        },
                    ),
                    span,
                }),
            ),
            SelfKind::Pinned(lt, mutbl) => (
                Mutability::Not,
                Box::new(Ty {
                    kind: TyKind::PinnedRef(
                        lt,
                        MutTy {
                            ty: infer_ty,
                            mutbl,
                        },
                    ),
                    span,
                }),
            ),
        };
        Param {
            attrs,
            pat: Box::new(Pat {
                kind: PatKind::Ident(BindingMode(ByRef::No, mutbl), eself_ident, None),
                span,
            }),
            span,
            ty,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct FnDecl {
    pub(crate) inputs: ThinVec<Param>,
    pub(crate) output: FnRetTy,
}

impl FnDecl {
    pub(crate) fn has_self(&self) -> bool {
        self.inputs.get(0).is_some_and(Param::is_self)
    }

    pub(crate) fn c_variadic(&self) -> bool {
        self.inputs
            .last()
            .is_some_and(|arg| matches!(arg.ty.kind, TyKind::CVarArgs))
    }

    pub(crate) const NO_SPLATTED_ARG_INDEX: u8 = u8::MAX;

    pub(crate) const MAX_VALID_SPLATTED_ARG_INDEX: u8 = Self::NO_SPLATTED_ARG_INDEX - 1;

    pub(crate) fn splatted(&self) -> Option<u8> {
        self.inputs.iter().enumerate().find_map(|(index, arg)| {
            if index >= usize::from(Self::NO_SPLATTED_ARG_INDEX) {
                None
            } else {
                arg.attrs
                    .iter()
                    .any(|attr| attr.has_name(sym::rustc_splat))
                    .then_some(u8::try_from(index).unwrap())
            }
        })
    }
}

#[derive(Copy, Clone, PartialEq, Debug)]
pub(crate) enum IsAuto {
    Yes,
    No,
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Safety {
    Unsafe(Span),
    Safe(Span),
    Default,
}

#[derive(Copy, Clone, Debug)]
pub(crate) struct CoroutineMarker {
    pub(crate) kind: CoroutineKind,
    pub(crate) span: Span,
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Const {
    Yes(Span),
    No,
}

#[derive(Copy, Clone, PartialEq, Debug)]
pub(crate) enum Defaultness {
    Implicit,
    Default(Span),
    Final(Span),
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) enum ImplPolarity {
    Positive,
    Negative(Span),
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Hash)]
pub(crate) enum BoundPolarity {
    Positive,
    Negative(Span),
    Maybe(Span),
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Hash)]
pub(crate) enum BoundConstness {
    Never,
    Always(Span),
    Maybe(Span),
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum BoundAsyncness {
    Normal,
    Async(Span),
}

#[derive(Clone, Debug)]
pub(crate) enum FnRetTy {
    Default(Span),
    Ty(Box<Ty>),
}

impl FnRetTy {
    pub(crate) fn span(&self) -> Span {
        match self {
            &FnRetTy::Default(span) => span,
            FnRetTy::Ty(ty) => ty.span,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Inline {
    Yes,
}

#[derive(Clone, Debug)]
pub(crate) enum ModKind {
    Loaded(ThinVec<Box<Item>>, Inline, ModSpans),
    Unloaded,
}

#[derive(Copy, Clone, Debug, Default)]
pub(crate) struct ModSpans {
    pub(crate) inner_span: Span,
    pub(crate) inject_use_span: Span,
}

#[derive(Clone, Debug)]
pub(crate) struct ForeignMod {
    pub(crate) extern_span: Span,
    pub(crate) safety: Safety,
    pub(crate) abi: Option<StrLit>,
    pub(crate) items: ThinVec<Box<ForeignItem>>,
}

#[derive(Clone, Debug)]
pub(crate) struct EnumDef {
    pub(crate) variants: ThinVec<Variant>,
}

#[derive(Clone, Debug)]
pub(crate) struct Variant {
    pub(crate) attrs: AttrVec,
    pub(crate) span: Span,
    pub(crate) vis: Visibility,
    pub(crate) ident: Ident,

    pub(crate) data: VariantData,
    pub(crate) disr_expr: Option<AnonConst>,
}

#[derive(Clone, Debug)]
pub(crate) enum UseTreeKind {
    Simple(Option<Ident>),
    Nested {
        items: ThinVec<UseTreeAndId>,
        span: Span,
    },
    Glob(Span),
}

#[derive(Clone, Debug)]
pub(crate) struct UseTree {
    pub(crate) prefix: Path,
    pub(crate) kind: UseTreeKind,
}

impl UseTree {
    pub(crate) fn ident(&self) -> Ident {
        match self.kind {
            UseTreeKind::Simple(Some(rename)) => rename,
            UseTreeKind::Simple(None) => {
                self.prefix
                    .segments
                    .last()
                    .expect("empty prefix in a simple import")
                    .ident
            }
            _ => panic!("`UseTree::ident` can only be used on a simple import"),
        }
    }

    pub(crate) fn span(&self) -> Span {
        self.prefix.span.to(self.hi_span())
    }

    pub(crate) fn hi_span(&self) -> Span {
        match self.kind {
            UseTreeKind::Simple(None) => self.prefix.span,
            UseTreeKind::Simple(Some(name)) => name.span,
            UseTreeKind::Nested { span, .. } => span,
            UseTreeKind::Glob(span) => span,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct UseTreeAndId {
    pub(crate) inner: UseTree,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Copy)]
pub(crate) enum AttrStyle {
    Outer,
    Inner,
}

pub(crate) type AttrVec = ThinVec<Attribute>;

#[derive(Clone, Debug)]
pub(crate) struct Attribute {
    pub(crate) kind: AttrKind,
    pub(crate) style: AttrStyle,

    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum AttrKind {
    Normal(Box<AttrItem>),

    DocComment(CommentKind, Symbol),
}

#[derive(Clone, Debug)]
pub(crate) struct AttrItem {
    pub(crate) unsafety: Safety,
    pub(crate) path: Path,
    pub(crate) args: AttrArgs,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) struct TraitRef {
    pub(crate) path: Path,
}

#[derive(Clone, Debug)]
pub(crate) enum Parens {
    Yes,
    No,
}

#[derive(Clone, Debug)]
pub(crate) struct PolyTraitRef {
    pub(crate) bound_generic_params: ThinVec<GenericParam>,

    pub(crate) modifiers: TraitBoundModifiers,

    pub(crate) trait_ref: TraitRef,

    pub(crate) span: Span,

    pub(crate) parens: Parens,
}

impl PolyTraitRef {
    pub(crate) fn new(
        generic_params: ThinVec<GenericParam>,
        path: Path,
        modifiers: TraitBoundModifiers,
        span: Span,
        parens: Parens,
    ) -> Self {
        PolyTraitRef {
            bound_generic_params: generic_params,
            modifiers,
            trait_ref: TraitRef { path },
            span,
            parens,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Visibility {
    pub(crate) kind: VisibilityKind,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum VisibilityKind {
    Public,
    Restricted { path: Box<Path>, shorthand: bool },
    Inherited,
}

impl VisibilityKind {
    pub(crate) fn is_pub(&self) -> bool {
        matches!(self, VisibilityKind::Public)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ImplRestriction {
    pub(crate) kind: RestrictionKind,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) struct MutRestriction {
    pub(crate) kind: RestrictionKind,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum RestrictionKind {
    Unrestricted,
    Restricted { path: Box<Path>, shorthand: bool },
}

#[derive(Clone, Debug)]
pub(crate) struct FieldDef {
    pub(crate) attrs: AttrVec,
    pub(crate) span: Span,
    pub(crate) vis: Visibility,
    pub(crate) extras: Option<Box<FieldDefExtras>>,
    pub(crate) ident: Option<Ident>,

    pub(crate) ty: Box<Ty>,
}

#[derive(Clone, Debug)]
pub(crate) struct FieldDefExtras {
    pub(crate) safety: Safety,
    pub(crate) mut_restriction: MutRestriction,
    pub(crate) default: Option<AnonConst>,
}

impl FieldDef {
    pub(crate) fn mut_restriction(&self) -> Option<&MutRestriction> {
        self.extras.as_ref().map(|extras| &extras.mut_restriction)
    }

    pub(crate) fn default_value(&self) -> Option<&AnonConst> {
        self.extras.as_ref().and_then(|e| e.default.as_ref())
    }

    pub(crate) fn safety(&self) -> Safety {
        self.extras
            .as_ref()
            .map_or(Safety::Default, |extras| extras.safety)
    }
}
#[derive(Clone, Debug)]
pub(crate) enum VariantData {
    Struct { fields: ThinVec<FieldDef> },
    Tuple(ThinVec<FieldDef>),
    Unit,
}

#[derive(Clone, Debug)]
pub(crate) struct Item<K = ItemKind> {
    pub(crate) attrs: AttrVec,
    pub(crate) span: Span,
    pub(crate) vis: Visibility,

    pub(crate) kind: K,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Extern {
    None,
    Implicit(Span),
    Explicit(StrLit, Span),
}

impl Extern {
    pub(crate) fn from_abi(abi: Option<StrLit>, span: Span) -> Extern {
        match abi {
            Some(name) => Extern::Explicit(name, span),
            None => Extern::Implicit(span),
        }
    }

    pub(crate) fn span(self) -> Option<Span> {
        match self {
            Extern::None => None,
            Extern::Implicit(span) | Extern::Explicit(_, span) => Some(span),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FnHeader {
    pub(crate) constness: Const,
    pub(crate) coroutine_marker: Option<CoroutineMarker>,
    pub(crate) safety: Safety,
    pub(crate) ext: Extern,
}

impl FnHeader {
    pub(crate) fn has_qualifiers(&self) -> bool {
        let Self {
            safety,
            coroutine_marker,
            constness,
            ext,
        } = self;
        matches!(safety, Safety::Unsafe(_))
            || coroutine_marker.is_some()
            || matches!(constness, Const::Yes(_))
            || !matches!(ext, Extern::None)
    }

    pub(crate) fn span(&self) -> Option<Span> {
        let ext = match self.ext {
            Extern::Implicit(span) | Extern::Explicit(_, span) => Some(span),
            Extern::None => None,
        };
        let safety = match self.safety {
            Safety::Unsafe(span) | Safety::Safe(span) => Some(span),
            Safety::Default => None,
        };
        let coroutine = self.coroutine_marker.map(|marker| marker.span);
        let constness = match self.constness {
            Const::Yes(span) => Some(span),
            Const::No => None,
        };
        [ext, safety, coroutine, constness]
            .into_iter()
            .flatten()
            .reduce(Span::to)
    }
}

impl Default for FnHeader {
    fn default() -> FnHeader {
        FnHeader {
            safety: Safety::Default,
            coroutine_marker: None,
            constness: Const::No,
            ext: Extern::None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct TraitAlias {
    pub(crate) constness: Const,
    pub(crate) ident: Ident,
    pub(crate) generics: Generics,
    pub(crate) bounds: GenericBounds,
}

#[derive(Clone, Debug)]
pub(crate) struct Trait {
    pub(crate) impl_restriction: ImplRestriction,
    pub(crate) constness: Const,
    pub(crate) safety: Safety,
    pub(crate) is_auto: IsAuto,
    pub(crate) ident: Ident,
    pub(crate) generics: Generics,
    pub(crate) bounds: GenericBounds,
    pub(crate) items: ThinVec<Box<AssocItem>>,
}

#[derive(Clone, Debug)]
pub(crate) struct TyAlias {
    pub(crate) defaultness: Defaultness,
    pub(crate) ident: Ident,
    pub(crate) generics: Generics,
    pub(crate) after_where_clause: WhereClause,
    pub(crate) bounds: GenericBounds,
    pub(crate) ty: Option<Box<Ty>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Impl {
    pub(crate) generics: Generics,
    pub(crate) constness: Const,
    pub(crate) of_trait: Option<Box<TraitImplHeader>>,
    pub(crate) self_ty: Box<Ty>,
    pub(crate) items: ThinVec<Box<AssocItem>>,
}

#[derive(Clone, Debug)]
pub(crate) struct TraitImplHeader {
    pub(crate) defaultness: Defaultness,
    pub(crate) safety: Safety,
    pub(crate) polarity: ImplPolarity,
    pub(crate) trait_ref: TraitRef,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FnContract {
    pub(crate) declarations: ThinVec<Stmt>,
    pub(crate) requires: Option<Box<Expr>>,
    pub(crate) ensures: Option<Box<Expr>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Fn {
    pub(crate) defaultness: Defaultness,
    pub(crate) ident: Ident,
    pub(crate) generics: Generics,
    pub(crate) sig: FnSig,
    pub(crate) contract: Option<Box<FnContract>>,
    pub(crate) body: Option<Box<Block>>,
}

#[derive(Clone, Debug)]
pub(crate) enum DelegationSuffixes {
    List(ThinVec<(Ident, Option<Ident>)>),
    Glob(Span),
}

#[derive(Clone, Debug)]
pub(crate) struct DelegationMac {
    pub(crate) qself: Option<Box<QSelf>>,
    pub(crate) prefix: Path,
    pub(crate) suffixes: DelegationSuffixes,
    pub(crate) body: Option<Box<Block>>,
}

#[derive(Clone, Debug)]
pub(crate) struct StaticItem {
    pub(crate) ident: Ident,
    pub(crate) ty: Box<Ty>,
    pub(crate) safety: Safety,
    pub(crate) mutability: Mutability,
    pub(crate) expr: Option<Box<Expr>>,
}

#[derive(Clone, Debug)]
pub(crate) struct ConstItem {
    pub(crate) defaultness: Defaultness,
    pub(crate) ident: Ident,
    pub(crate) generics: Generics,
    pub(crate) ty: Box<Ty>,
    pub(crate) body: Option<Box<Expr>>,
}

#[derive(Clone, Debug)]
pub(crate) struct ConstBlockItem {
    pub(crate) span: Span,
    pub(crate) block: Box<Block>,
}

#[derive(Clone, Debug)]
pub(crate) struct Guard {
    pub(crate) cond: Expr,
    pub(crate) span_with_leading_if: Span,
}

#[derive(Clone, Debug)]
pub(crate) struct TestBinderConstraints {
    pub(crate) generics: Generics,
    pub(crate) body: Box<TestBinderBody>,
}

#[derive(Clone, Debug)]
pub(crate) struct TestBinderBody {
    pub(crate) foralls: ThinVec<TestBinderForall>,
    pub(crate) exists: ThinVec<TestBinderExists>,
    pub(crate) constraints: Vec<TestBinderConstraint>,
    pub(crate) predicates: Vec<WhereClause>,
}

#[derive(Clone, Debug)]
pub(crate) struct TestBinderForall {
    pub(crate) span: Span,
    pub(crate) generics: Generics,
    pub(crate) body: TestBinderBody,
    pub(crate) assert_on_exit: Option<ThinVec<TestBinderConstraint>>,
}

#[derive(Clone, Debug)]
pub(crate) struct TestBinderExists {
    pub(crate) span: Span,
    pub(crate) params: ThinVec<GenericParam>,
    pub(crate) body: TestBinderBody,
}

#[derive(Clone, Debug)]
pub(crate) enum TestBinderConstraint {
    And {
        items: ThinVec<TestBinderConstraint>,
    },
    Or {
        items: ThinVec<TestBinderConstraint>,
    },
    Lifetime {
        lhs: Lifetime,
        rhs: Lifetime,
    },
    PlaceholderOutlives {
        lhs: Box<Ty>,
        rhs: Lifetime,
    },
    AliasOutlives {
        bound_type_constraint: TestBinderBoundTypeConstraint,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct TestBinderBoundTypeConstraint {
    pub(crate) span: Span,
    pub(crate) params: ThinVec<GenericParam>,
    pub(crate) lhs: Box<Ty>,
    pub(crate) rhs: Lifetime,
}

#[derive(Clone, Debug)]
pub(crate) enum ItemKind {
    ExternCrate(Option<Symbol>, Ident),
    Use(UseTree),
    Static(Box<StaticItem>),
    Const(Box<ConstItem>),
    ConstBlock(ConstBlockItem),
    Fn(Box<Fn>),
    Mod(Safety, Ident, ModKind),
    ForeignMod(ForeignMod),
    TyAlias(Box<TyAlias>),
    Enum(Ident, Generics, EnumDef),
    Struct(Ident, Generics, VariantData),
    Union(Ident, Generics, VariantData),
    Trait(Box<Trait>),
    TraitAlias(Box<TraitAlias>),
    Impl(Impl),
    MacCall(Box<MacCall>),
    MacroDef(Ident, MacroDef),
    DelegationMac(Box<DelegationMac>),
    TestBinderConstraints(Box<TestBinderConstraints>),
}

impl ItemKind {}

pub(crate) type AssocItem = Item<AssocItemKind>;

#[derive(Clone, Debug)]
pub(crate) enum AssocItemKind {
    Const(Box<ConstItem>),
    Fn(Box<Fn>),
    Type(Box<TyAlias>),
    MacCall(Box<MacCall>),
    DelegationMac(Box<DelegationMac>),
}

impl From<AssocItemKind> for ItemKind {
    fn from(assoc_item_kind: AssocItemKind) -> ItemKind {
        match assoc_item_kind {
            AssocItemKind::Const(item) => ItemKind::Const(item),
            AssocItemKind::Fn(fn_kind) => ItemKind::Fn(fn_kind),
            AssocItemKind::Type(ty_alias_kind) => ItemKind::TyAlias(ty_alias_kind),
            AssocItemKind::MacCall(a) => ItemKind::MacCall(a),
            AssocItemKind::DelegationMac(delegation) => ItemKind::DelegationMac(delegation),
        }
    }
}

impl TryFrom<ItemKind> for AssocItemKind {
    type Error = ItemKind;

    fn try_from(item_kind: ItemKind) -> Result<AssocItemKind, ItemKind> {
        Ok(match item_kind {
            ItemKind::Const(item) => AssocItemKind::Const(item),
            ItemKind::Fn(fn_kind) => AssocItemKind::Fn(fn_kind),
            ItemKind::TyAlias(ty_kind) => AssocItemKind::Type(ty_kind),
            ItemKind::MacCall(a) => AssocItemKind::MacCall(a),
            ItemKind::DelegationMac(d) => AssocItemKind::DelegationMac(d),
            _ => return Err(item_kind),
        })
    }
}

#[derive(Clone, Debug)]
pub(crate) enum ForeignItemKind {
    Static(Box<StaticItem>),
    Fn(Box<Fn>),
    TyAlias(Box<TyAlias>),
    MacCall(Box<MacCall>),
}

impl From<ForeignItemKind> for ItemKind {
    fn from(foreign_item_kind: ForeignItemKind) -> ItemKind {
        match foreign_item_kind {
            ForeignItemKind::Static(static_foreign_item) => ItemKind::Static(static_foreign_item),
            ForeignItemKind::Fn(fn_kind) => ItemKind::Fn(fn_kind),
            ForeignItemKind::TyAlias(ty_alias_kind) => ItemKind::TyAlias(ty_alias_kind),
            ForeignItemKind::MacCall(a) => ItemKind::MacCall(a),
        }
    }
}

impl TryFrom<ItemKind> for ForeignItemKind {
    type Error = ItemKind;

    fn try_from(item_kind: ItemKind) -> Result<ForeignItemKind, ItemKind> {
        Ok(match item_kind {
            ItemKind::Static(static_item) => ForeignItemKind::Static(static_item),
            ItemKind::Fn(fn_kind) => ForeignItemKind::Fn(fn_kind),
            ItemKind::TyAlias(ty_alias_kind) => ForeignItemKind::TyAlias(ty_alias_kind),
            ItemKind::MacCall(a) => ForeignItemKind::MacCall(a),
            _ => return Err(item_kind),
        })
    }
}

pub(crate) type ForeignItem = Item<ForeignItemKind>;
