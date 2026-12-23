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
    pub const fn len(&self) -> usize {
        self.nodes.len()
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

impl<'s> std::ops::Index<Id> for Ast<'s> {
    type Output = Node<'s>;

    #[expect(
        clippy::indexing_slicing,
        reason = "an id is only made by the parser of the tree it reads"
    )]
    fn index(&self, id: Id) -> &Node<'s> {
        &self.nodes[id.0 as usize]
    }
}

impl std::ops::IndexMut<Id> for Ast<'_> {
    #[expect(
        clippy::indexing_slicing,
        reason = "an id is only made by the parser of the tree it reads"
    )]
    fn index_mut(&mut self, id: Id) -> &mut Self::Output {
        &mut self.nodes[id.0 as usize]
    }
}

impl Data<'_> {
    #[must_use]
    pub const fn is_expression(&self) -> bool {
        matches!(
            self,
            Self::Identifier { .. }
                | Self::MemberSelect { .. }
                | Self::MethodInvocation { .. }
                | Self::NewClass { .. }
                | Self::NewArray { .. }
                | Self::ArrayAccess { .. }
                | Self::Lambda { .. }
                | Self::MemberReference { .. }
                | Self::Parenthesized { .. }
                | Self::Assignment { .. }
                | Self::CompoundAssignment { .. }
                | Self::Unary { .. }
                | Self::Binary { .. }
                | Self::Conditional { .. }
                | Self::TypeCast { .. }
                | Self::InstanceOf { .. }
                | Self::Literal { .. }
                | Self::SwitchExpression { .. }
        )
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one flat table of cases reads best in one place"
    )]
    pub fn children(&self, visit: &mut dyn FnMut(Id)) {
        let mut all = |ids: &[Id]| ids.iter().for_each(|id| visit(*id));
        match self {
            Self::CompilationUnit {
                package,
                imports,
                types,
                module,
            } => {
                all(package.as_slice());
                all(imports);
                all(types);
                all(module.as_slice());
            }
            Self::Package {
                annotations, name, ..
            } => {
                all(annotations);
                all(&[*name]);
            }
            Self::Import { name, .. } | Self::Requires { name } | Self::Uses { name } => {
                all(&[*name]);
            }
            Self::Module {
                annotations,
                name,
                directives,
                ..
            } => {
                all(annotations);
                all(&[*name]);
                all(directives);
            }
            Self::Exports { name, targets } | Self::Opens { name, targets } => {
                all(&[*name]);
                all(targets.as_deref().unwrap_or_default());
            }
            Self::Provides {
                name,
                implementations,
            } => {
                all(&[*name]);
                all(implementations);
            }
            Self::Class(class) => {
                all(&[class.modifiers]);
                all(&class.type_params);
                all(class.extends.as_slice());
                all(&class.implements);
                all(&class.permits);
                all(&class.record_components);
                all(&class.members);
            }
            Self::Method(method) => {
                all(&[method.modifiers]);
                all(method.return_type.as_slice());
                all(&method.type_params);
                all(&method.params);
                all(method.receiver.as_slice());
                all(&method.throws);
                all(method.body.as_slice());
                all(method.default_value.as_slice());
            }
            Self::Variable(variable) => {
                all(&[variable.modifiers]);
                all(variable.ty.as_slice());
                all(variable.receiver_name.as_slice());
                all(variable.init.as_slice());
            }
            Self::Modifiers { annotations, .. } => all(annotations),
            Self::Annotation { ty, args, .. } | Self::ParameterizedType { ty, args } => {
                all(&[*ty]);
                all(args);
            }
            Self::TypeParameter {
                annotations,
                bounds,
                ..
            } => {
                all(annotations);
                all(bounds);
            }
            Self::Block { statements, .. } => all(statements),
            Self::ExpressionStatement { expr }
            | Self::ConstantCaseLabel { expr }
            | Self::Throw { expr }
            | Self::Yield { expr }
            | Self::MemberSelect { expr, .. }
            | Self::Parenthesized { expr }
            | Self::Unary { expr, .. } => all(&[*expr]),
            Self::If {
                condition,
                then,
                otherwise,
            } => {
                all(&[*condition, *then]);
                all(otherwise.as_slice());
            }
            Self::While { condition, body } => all(&[*condition, *body]),
            Self::DoWhile { body, condition } => all(&[*body, *condition]),
            Self::For {
                init,
                condition,
                update,
                body,
            } => {
                all(init);
                all(condition.as_slice());
                all(update);
                all(&[*body]);
            }
            Self::ForEach {
                variable,
                expr,
                body,
            } => all(&[*variable, *expr, *body]),
            Self::Labeled { body, .. } => all(&[*body]),
            Self::Switch { selector, cases } | Self::SwitchExpression { selector, cases } => {
                all(&[*selector]);
                all(cases);
            }
            Self::Case {
                labels,
                guard,
                rule,
                statements,
                body,
            } => {
                all(labels);
                all(guard.as_slice());
                if *rule {
                    all(body.as_slice());
                } else {
                    all(statements);
                }
            }
            Self::PatternCaseLabel { pattern } => all(&[*pattern]),
            Self::Synchronized { expr, block } => all(&[*expr, *block]),
            Self::Try {
                resources,
                block,
                catches,
                finally,
            } => {
                all(resources);
                all(&[*block]);
                all(catches);
                all(finally.as_slice());
            }
            Self::Catch { param, block } => all(&[*param, *block]),
            Self::Return { expr } => all(expr.as_slice()),
            Self::Assert { condition, detail } => {
                all(&[*condition]);
                all(detail.as_slice());
            }
            Self::MethodInvocation {
                type_args,
                select,
                args,
            } => {
                all(type_args);
                all(&[*select]);
                all(args);
            }
            Self::NewClass {
                enclosing,
                type_args,
                ty,
                args,
                body,
            } => {
                all(enclosing.as_slice());
                all(&[*ty]);
                all(type_args);
                all(args);
                all(body.as_slice());
            }
            Self::NewArray {
                ty,
                dimensions,
                annotations,
                dim_annotations,
                initializers,
            } => {
                all(ty.as_slice());
                all(dimensions);
                all(initializers.as_deref().unwrap_or_default());
                all(annotations);
                for dim in dim_annotations {
                    all(dim);
                }
            }
            Self::ArrayAccess { expr, index } => all(&[*expr, *index]),
            Self::Lambda { params, body } => {
                all(params);
                all(&[*body]);
            }
            Self::MemberReference {
                expr, type_args, ..
            } => {
                all(&[*expr]);
                all(type_args);
            }
            Self::Assignment { target, value } | Self::CompoundAssignment { target, value, .. } => {
                all(&[*target, *value]);
            }
            Self::Binary { left, right, .. } => all(&[*left, *right]),
            Self::Conditional {
                condition,
                then,
                otherwise,
            } => all(&[*condition, *then, *otherwise]),
            Self::TypeCast { ty, expr } => all(&[*ty, *expr]),
            Self::InstanceOf { expr, target } => all(&[*expr, *target]),
            Self::BindingPattern { variable } => all(&[*variable]),
            Self::DeconstructionPattern {
                deconstructor,
                patterns,
            } => {
                all(&[*deconstructor]);
                all(patterns);
            }
            Self::ArrayType { element } => all(&[*element]),
            Self::AnnotatedType { annotations, ty } => {
                all(annotations);
                all(&[*ty]);
            }
            Self::UnionType { alternatives } => all(alternatives),
            Self::IntersectionType { bounds } => all(bounds),
            Self::Wildcard { bound, .. } => all(bound.as_slice()),
            Self::EmptyStatement
            | Self::DefaultCaseLabel
            | Self::Break { .. }
            | Self::Continue { .. }
            | Self::Identifier { .. }
            | Self::Literal { .. }
            | Self::AnyPattern
            | Self::PrimitiveType { .. } => {}
        }
    }

    #[must_use]
    pub fn doc(&self) -> Option<u32> {
        match self {
            Self::Package { doc, .. } | Self::Module { doc, .. } => *doc,
            Self::Class(class) => class.doc,
            Self::Method(method) => method.doc,
            Self::Variable(variable) => variable.doc,
            _ => None,
        }
    }
}

impl Ast<'_> {
    pub fn walk(&self, root: Id, visit: &mut dyn FnMut(Id, Option<Id>) -> bool) {
        let mut pending = vec![(root, None)];
        while let Some((id, parent)) = pending.pop() {
            if visit(id, parent) {
                let first = pending.len();
                self[id]
                    .data
                    .children(&mut |child| pending.push((child, Some(id))));
                if let Some(added) = pending.get_mut(first..) {
                    added.reverse();
                }
            }
        }
    }
}
