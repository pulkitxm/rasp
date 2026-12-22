use crate::text::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Name<'a> {
    pub text: &'a str,
    pub span: Span,
}

#[derive(Debug, Clone, Default)]
pub struct Body<'a> {
    pub items: Vec<Item<'a>>,
    pub end: usize,
}

#[derive(Debug, Clone)]
pub enum Item<'a> {
    Attribute(Attribute<'a>),
    Block(Block<'a>),
}

#[derive(Debug, Clone)]
pub struct Attribute<'a> {
    pub name: Name<'a>,
    pub value: Expr<'a>,
}

#[derive(Debug, Clone)]
pub struct Block<'a> {
    pub name: Name<'a>,
    pub labels: Vec<Label<'a>>,
    pub open: Span,
    pub body: Body<'a>,
    pub close: Span,
}

#[derive(Debug, Clone, Copy)]
pub struct Label<'a> {
    pub text: &'a str,
    pub span: Span,
    pub quoted: bool,
}

#[derive(Debug, Clone)]
pub struct Expr<'a> {
    pub span: Span,
    pub kind: ExprKind<'a>,
}

#[derive(Debug, Clone)]
pub enum ExprKind<'a> {
    Number(&'a str),
    Bool(bool),
    Null,
    Template(Template<'a>),
    Variable(&'a str),
    Access(Box<Access<'a>>),
    Call(Call<'a>),
    Tuple(Vec<Expr<'a>>),
    Object(Vec<(Expr<'a>, Expr<'a>)>),
    For(Box<For<'a>>),
    Conditional(Box<[Expr<'a>; 3]>),
    Binary(Box<Binary<'a>>),
    Unary(Operator, Box<Expr<'a>>),
    Paren(Box<Expr<'a>>),
}

#[derive(Debug, Clone)]
pub struct Access<'a> {
    pub base: Expr<'a>,
    pub steps: Vec<Link<'a>>,
}

#[derive(Debug, Clone)]
pub struct Link<'a> {
    pub step: Step<'a>,
    pub end: usize,
}

#[derive(Debug, Clone)]
pub struct Binary<'a> {
    pub first: Expr<'a>,
    pub rest: Vec<(Operator, Expr<'a>)>,
}

#[derive(Debug, Clone)]
pub struct Template<'a> {
    pub heredoc: bool,
    pub parts: Vec<Part<'a>>,
}

#[derive(Debug, Clone)]
pub enum Part<'a> {
    Literal(Name<'a>),
    Interpolation(Expr<'a>),
    If {
        condition: Expr<'a>,
        then: Vec<Part<'a>>,
        otherwise: Vec<Part<'a>>,
    },
    For {
        key: Option<Name<'a>>,
        value: Name<'a>,
        collection: Expr<'a>,
        body: Vec<Part<'a>>,
    },
}

#[derive(Debug, Clone)]
pub enum Step<'a> {
    Attribute(Name<'a>),
    LegacyIndex(Name<'a>),
    Index(Box<Expr<'a>>),
    AttributeSplat,
    FullSplat,
}

#[derive(Debug, Clone)]
pub struct Call<'a> {
    pub name: Name<'a>,
    pub arguments: Vec<Expr<'a>>,
    pub expanded: bool,
}

#[derive(Debug, Clone)]
pub struct For<'a> {
    pub object: bool,
    pub key_name: Option<Name<'a>>,
    pub value_name: Name<'a>,
    pub collection: Expr<'a>,
    pub key: Option<Expr<'a>>,
    pub value: Expr<'a>,
    pub grouped: bool,
    pub condition: Option<Expr<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    Not,
    Negate,
}
