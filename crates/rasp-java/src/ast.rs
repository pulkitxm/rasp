#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub u32);

#[derive(Debug)]
pub struct Node<'s> {
    pub start: u32,
    pub end: u32,
    pub data: Data<'s>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassKind {
    Class,
    Interface,
    Enum,
    Record,
    Annotation,
    Implicit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Flags(pub u32);

impl Flags {
    pub const PUBLIC: Self = Self(1);
    pub const PROTECTED: Self = Self(1 << 1);
    pub const PRIVATE: Self = Self(1 << 2);
    pub const ABSTRACT: Self = Self(1 << 3);
    pub const DEFAULT: Self = Self(1 << 4);
    pub const STATIC: Self = Self(1 << 5);
    pub const SEALED: Self = Self(1 << 6);
    pub const NON_SEALED: Self = Self(1 << 7);
    pub const FINAL: Self = Self(1 << 8);
    pub const TRANSIENT: Self = Self(1 << 9);
    pub const VOLATILE: Self = Self(1 << 10);
    pub const SYNCHRONIZED: Self = Self(1 << 11);
    pub const NATIVE: Self = Self(1 << 12);
    pub const STRICTFP: Self = Self(1 << 13);

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiteralKind {
    Int,
    Long,
    Float,
    Double,
    Char,
    String,
    TextBlock,
    Boolean,
    Null,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Plus,
    Minus,
    Not,
    Complement,
    PreIncrement,
    PreDecrement,
    PostIncrement,
    PostDecrement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Or,
    And,
    BitOr,
    BitXor,
    BitAnd,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    ShiftLeft,
    ShiftRight,
    UnsignedShiftRight,
    Plus,
    Minus,
    Multiply,
    Divide,
    Remainder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WildcardKind {
    Unbounded,
    Extends,
    Super,
}

#[derive(Debug)]
pub struct Class<'s> {
    pub kind: ClassKind,
    pub modifiers: Id,
    pub name: &'s str,
    pub type_params: Vec<Id>,
    pub extends: Option<Id>,
    pub implements: Vec<Id>,
    pub permits: Vec<Id>,
    pub record_components: Vec<Id>,
    pub members: Vec<Id>,
    pub doc: Option<u32>,
}

#[derive(Debug)]
pub struct Method<'s> {
    pub modifiers: Id,
    pub name: &'s str,
    pub constructor: bool,
    pub compact: bool,
    pub type_params: Vec<Id>,
    pub return_type: Option<Id>,
    pub receiver: Option<Id>,
    pub params: Vec<Id>,
    pub throws: Vec<Id>,
    pub body: Option<Id>,
    pub default_value: Option<Id>,
    pub doc: Option<u32>,
}

#[derive(Debug)]
pub struct Variable<'s> {
    pub modifiers: Id,
    pub name: &'s str,
    pub ty: Option<Id>,
    pub is_var: bool,
    pub receiver_name: Option<Id>,
    pub init: Option<Id>,
    pub enum_constant: bool,
    pub doc: Option<u32>,
}

#[derive(Debug)]
pub enum Data<'s> {
    CompilationUnit {
        package: Option<Id>,
        imports: Vec<Id>,
        types: Vec<Id>,
        module: Option<Id>,
    },
    Package {
        annotations: Vec<Id>,
        name: Id,
        doc: Option<u32>,
    },
    Import {
        is_static: bool,
        is_module: bool,
        name: Id,
    },
    Module {
        annotations: Vec<Id>,
        open: bool,
        name: Id,
        directives: Vec<Id>,
        doc: Option<u32>,
    },
    Requires {
        name: Id,
    },
    Exports {
        name: Id,
        targets: Option<Vec<Id>>,
    },
    Opens {
        name: Id,
        targets: Option<Vec<Id>>,
    },
    Uses {
        name: Id,
    },
    Provides {
        name: Id,
        implementations: Vec<Id>,
    },
    Class(Box<Class<'s>>),
    Method(Box<Method<'s>>),
    Variable(Box<Variable<'s>>),
    Modifiers {
        flags: Flags,
        annotations: Vec<Id>,
    },
    Annotation {
        ty: Id,
        args: Vec<Id>,
        type_annotation: bool,
    },
    TypeParameter {
        annotations: Vec<Id>,
        name: &'s str,
        bounds: Vec<Id>,
    },

    Block {
        is_static: bool,
        statements: Vec<Id>,
    },
    EmptyStatement,
    ExpressionStatement {
        expr: Id,
    },
    If {
        condition: Id,
        then: Id,
        otherwise: Option<Id>,
    },
    While {
        condition: Id,
        body: Id,
    },
    DoWhile {
        body: Id,
        condition: Id,
    },
    For {
        init: Vec<Id>,
        condition: Option<Id>,
        update: Vec<Id>,
        body: Id,
    },
    ForEach {
        variable: Id,
        expr: Id,
        body: Id,
    },
    Labeled {
        label: &'s str,
        body: Id,
    },
    Switch {
        selector: Id,
        cases: Vec<Id>,
    },
    SwitchExpression {
        selector: Id,
        cases: Vec<Id>,
    },
    Case {
        labels: Vec<Id>,
        guard: Option<Id>,
        rule: bool,
        statements: Vec<Id>,
        body: Option<Id>,
    },
    DefaultCaseLabel,
    ConstantCaseLabel {
        expr: Id,
    },
    PatternCaseLabel {
        pattern: Id,
    },
    Synchronized {
        expr: Id,
        block: Id,
    },
    Try {
        resources: Vec<Id>,
        block: Id,
        catches: Vec<Id>,
        finally: Option<Id>,
    },
    Catch {
        param: Id,
        block: Id,
    },
    Return {
        expr: Option<Id>,
    },
    Throw {
        expr: Id,
    },
    Break {
        label: Option<&'s str>,
    },
    Continue {
        label: Option<&'s str>,
    },
    Yield {
        expr: Id,
    },
    Assert {
        condition: Id,
        detail: Option<Id>,
    },

    Identifier {
        name: &'s str,
    },
    MemberSelect {
        expr: Id,
        name: &'s str,
    },
    MethodInvocation {
        type_args: Vec<Id>,
        select: Id,
        args: Vec<Id>,
    },
    NewClass {
        enclosing: Option<Id>,
        type_args: Vec<Id>,
        ty: Id,
        args: Vec<Id>,
        body: Option<Id>,
    },
    NewArray {
        ty: Option<Id>,
        dimensions: Vec<Id>,
        annotations: Vec<Id>,
        dim_annotations: Vec<Vec<Id>>,
        initializers: Option<Vec<Id>>,
    },
    ArrayAccess {
        expr: Id,
        index: Id,
    },
    Lambda {
        params: Vec<Id>,
        body: Id,
    },
    MemberReference {
        expr: Id,
        type_args: Vec<Id>,
        name: &'s str,
        is_new: bool,
    },
    Parenthesized {
        expr: Id,
    },
    Assignment {
        target: Id,
        value: Id,
    },
    CompoundAssignment {
        op: BinaryOp,
        target: Id,
        value: Id,
    },
    Unary {
        op: UnaryOp,
        expr: Id,
    },
    Binary {
        op: BinaryOp,
        left: Id,
        right: Id,
    },
    Conditional {
        condition: Id,
        then: Id,
        otherwise: Id,
    },
    TypeCast {
        ty: Id,
        expr: Id,
    },
    InstanceOf {
        expr: Id,
        target: Id,
    },
    Literal {
        kind: LiteralKind,
    },

    BindingPattern {
        variable: Id,
    },
    DeconstructionPattern {
        deconstructor: Id,
        patterns: Vec<Id>,
    },
    AnyPattern,

    PrimitiveType {
        name: &'s str,
    },
    ArrayType {
        element: Id,
    },
    ParameterizedType {
        ty: Id,
        args: Vec<Id>,
    },
    AnnotatedType {
        annotations: Vec<Id>,
        ty: Id,
    },
    UnionType {
        alternatives: Vec<Id>,
    },
    IntersectionType {
        bounds: Vec<Id>,
    },
    Wildcard {
        kind: WildcardKind,
        bound: Option<Id>,
    },
}

#[derive(Debug, Default)]
pub struct Ast<'s> {
    nodes: Vec<Node<'s>>,
}

impl<'s> Ast<'s> {
    #[must_use]
    pub fn with_capacity(nodes: usize) -> Self {
        Self {
            nodes: Vec::with_capacity(nodes),
        }
    }

    pub fn push(&mut self, start: u32, end: u32, data: Data<'s>) -> Id {
        let id = Id(u32::try_from(self.nodes.len()).unwrap_or(u32::MAX));
        self.nodes.push(Node { start, end, data });
        id
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

impl<'s> std::ops::Index<Id> for Ast<'s> {
    type Output = Node<'s>;

    fn index(&self, id: Id) -> &Node<'s> {
        &self.nodes[id.0 as usize]
    }
}

impl std::ops::IndexMut<Id> for Ast<'_> {
    fn index_mut(&mut self, id: Id) -> &mut Self::Output {
        &mut self.nodes[id.0 as usize]
    }
}
