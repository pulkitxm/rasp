use std::num::NonZeroU32;
use std::sync::OnceLock;

use crate::options::Features;
use crate::scanner::position;
use crate::token::{Comment, LanguageVersionComment, Token, TokenId, TokenKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(NonZeroU32);

impl NodeId {
    pub fn new(index: usize) -> Self {
        let raw = u32::try_from(index).unwrap_or(u32::MAX - 1);
        Self(NonZeroU32::MIN.saturating_add(raw))
    }

    pub fn index(self) -> usize {
        self.0.get() as usize - 1
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeList {
    pub start: u32,
    pub len: u32,
}

impl NodeList {
    pub fn is_empty(self) -> bool {
        self.len == 0
    }

    pub fn len(self) -> usize {
        self.len as usize
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TokenList {
    pub start: u32,
    pub len: u32,
}

impl TokenList {
    pub fn is_empty(self) -> bool {
        self.len == 0
    }

    pub fn len(self) -> usize {
        self.len as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterKind {
    RequiredPositional,
    OptionalPositional,
    RequiredNamed,
    OptionalNamed,
}

impl ParameterKind {
    pub fn is_named(self) -> bool {
        matches!(self, Self::RequiredNamed | Self::OptionalNamed)
    }

    pub fn is_optional_positional(self) -> bool {
        matches!(self, Self::OptionalPositional)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entity {
    Node(NodeId),
    Token(TokenId),
}

trait Field: Copy {
    fn visit(self, ast: &Ast, f: &mut dyn FnMut(Entity));
}

impl Field for NodeId {
    fn visit(self, _: &Ast, f: &mut dyn FnMut(Entity)) {
        f(Entity::Node(self));
    }
}

impl Field for TokenId {
    fn visit(self, _: &Ast, f: &mut dyn FnMut(Entity)) {
        f(Entity::Token(self));
    }
}

impl<T: Field> Field for Option<T> {
    fn visit(self, ast: &Ast, f: &mut dyn FnMut(Entity)) {
        if let Some(value) = self {
            value.visit(ast, f);
        }
    }
}

impl Field for NodeList {
    fn visit(self, ast: &Ast, f: &mut dyn FnMut(Entity)) {
        for &node in ast.list(self) {
            f(Entity::Node(node));
        }
    }
}

impl Field for TokenList {
    fn visit(self, ast: &Ast, f: &mut dyn FnMut(Entity)) {
        for &token in ast.token_list(self) {
            f(Entity::Token(token));
        }
    }
}

impl Field for ParameterKind {
    fn visit(self, _: &Ast, _: &mut dyn FnMut(Entity)) {}
}

macro_rules! field_type {
    (N) => { NodeId };
    (ON) => { Option<NodeId> };
    (T) => { TokenId };
    (OT) => { Option<TokenId> };
    (L) => { NodeList };
    (TL) => { TokenList };
    (K) => { ParameterKind };
}

macro_rules! nodes {
    ($($name:ident { $($field:ident : $kind:ident),* $(,)? })*) => {
        $(
            #[derive(Clone, Copy, Debug)]
            pub struct $name {
                $(pub $field: field_type!($kind),)*
            }

            impl From<$name> for Node {
                fn from(node: $name) -> Self {
                    Self::$name(node)
                }
            }
        )*

        #[derive(Clone, Copy, Debug)]
        pub enum Node {
            $($name($name),)*
        }

        impl Node {
            pub fn name(&self) -> &'static str {
                match self {
                    $(Self::$name(_) => stringify!($name),)*
                }
            }

            pub fn entities(&self, ast: &Ast, f: &mut dyn FnMut(Entity)) {
                match self {
                    $(Self::$name(node) => { $(node.$field.visit(ast, f);)* })*
                }
            }
        }
    };
}

nodes! {
    CompilationUnit { script_tag: ON, directives: L, declarations: L, eof: T }
    ScriptTag { script_tag: T }

    LibraryDirective { metadata: L, library_keyword: T, name: ON, semicolon: T }
    ImportDirective {
        metadata: L, import_keyword: T, uri: N, configurations: L, deferred_keyword: OT,
        as_keyword: OT, prefix: ON, combinators: L, semicolon: T,
    }
    ExportDirective {
        metadata: L, export_keyword: T, uri: N, configurations: L, combinators: L, semicolon: T,
    }
    PartDirective { metadata: L, part_keyword: T, uri: N, configurations: L, semicolon: T }
    PartOfDirective {
        metadata: L, part_keyword: T, of_keyword: T, uri: ON, library_name: ON, semicolon: T,
    }
    Configuration {
        if_keyword: T, left_parenthesis: T, name: N, equal_token: OT, value: ON,
        right_parenthesis: T, uri: N,
    }
    ShowCombinator { keyword: T, names: L }
    HideCombinator { keyword: T, names: L }
    DottedName { tokens: TL }

    ClassDeclaration {
        metadata: L, augment_keyword: OT, abstract_keyword: OT, sealed_keyword: OT,
        base_keyword: OT, interface_keyword: OT, final_keyword: OT, mixin_keyword: OT,
        class_keyword: T, name_part: N, extends_clause: ON, with_clause: ON,
        implements_clause: ON, native_clause: ON, body: N,
    }
    ClassTypeAlias {
        metadata: L, augment_keyword: OT, abstract_keyword: OT, sealed_keyword: OT,
        base_keyword: OT, interface_keyword: OT, final_keyword: OT, mixin_keyword: OT,
        typedef_keyword: T, name: T, type_parameters: ON, equals: T, superclass: N,
        with_clause: N, implements_clause: ON, semicolon: T,
    }
    MixinDeclaration {
        metadata: L, augment_keyword: OT, base_keyword: OT, mixin_keyword: T, name: T,
        type_parameters: ON, on_clause: ON, implements_clause: ON, body: N,
    }
    EnumDeclaration {
        metadata: L, augment_keyword: OT, enum_keyword: T, name_part: N, with_clause: ON,
        implements_clause: ON, body: N,
    }
    ExtensionDeclaration {
        metadata: L, augment_keyword: OT, extension_keyword: T, type_keyword: OT, name: OT,
        type_parameters: ON, on_clause: ON, body: N,
    }
    ExtensionTypeDeclaration {
        metadata: L, augment_keyword: OT, extension_keyword: T, type_keyword: T, name_part: N,
        implements_clause: ON, body: N,
    }
    NameWithTypeParameters { type_name: T, type_parameters: ON }
    PrimaryConstructorDeclaration {
        const_keyword: OT, type_name: T, type_parameters: ON, constructor_name: ON,
        formal_parameters: N,
    }
    PrimaryConstructorName { period: T, name: T }
    BlockClassBody { left_bracket: T, members: L, right_bracket: T }
    EmptyClassBody { semicolon: T }
    BlockEnumBody {
        left_bracket: T, constants: L, semicolon: OT, members: L, right_bracket: T,
    }
    EmptyEnumBody { semicolon: T }
    EnumConstantDeclaration { metadata: L, augment_keyword: OT, name: T, arguments: ON }
    EnumConstantArguments { type_arguments: ON, constructor_selector: ON, argument_list: N }
    ConstructorSelector { period: T, name: N }
    ExtendsClause { extends_keyword: T, superclass: N }
    WithClause { with_keyword: T, mixin_types: L }
    ImplementsClause { implements_keyword: T, interfaces: L }
    MixinOnClause { on_keyword: T, superclass_constraints: L }
    ExtensionOnClause { on_keyword: T, extended_type: N }
    NativeClause { native_keyword: T, name: ON }

    FunctionTypeAlias {
        metadata: L, augment_keyword: OT, typedef_keyword: T, return_type: ON, name: T,
        type_parameters: ON, parameters: N, semicolon: T,
    }
    GenericTypeAlias {
        metadata: L, augment_keyword: OT, typedef_keyword: T, name: T, type_parameters: ON,
        equals: T, ty: N, semicolon: T,
    }
    TopLevelVariableDeclaration {
        metadata: L, augment_keyword: OT, external_keyword: OT, variables: N, semicolon: T,
    }
    FunctionDeclaration {
        metadata: L, augment_keyword: OT, external_keyword: OT, return_type: ON,
        property_keyword: OT, name: T, function_expression: N,
    }

    FieldDeclaration {
        metadata: L, augment_keyword: OT, external_keyword: OT, static_keyword: OT,
        abstract_keyword: OT, covariant_keyword: OT, fields: N, semicolon: T,
    }
    MethodDeclaration {
        metadata: L, augment_keyword: OT, external_keyword: OT, modifier_keyword: OT,
        return_type: ON, property_keyword: OT, operator_keyword: OT, name: T,
        type_parameters: ON, parameters: ON, body: N,
    }
    ConstructorDeclaration {
        metadata: L, augment_keyword: OT, external_keyword: OT, const_keyword: OT,
        factory_keyword: OT, new_keyword: OT, type_name: ON, period: OT, name: OT, parameters: N,
        separator: OT, initializers: L, redirected_constructor: ON, body: N,
    }
    PrimaryConstructorBody {
        metadata: L, augment_keyword: OT, this_keyword: T, colon: OT, initializers: L, body: N,
    }
    ConstructorFieldInitializer {
        this_keyword: OT, period: OT, field_name: N, equals: T, expression: N,
    }
    SuperConstructorInvocation {
        super_keyword: T, period: OT, constructor_name: ON, argument_list: N,
    }
    RedirectingConstructorInvocation {
        this_keyword: T, period: OT, constructor_name: ON, argument_list: N,
    }
    AssertInitializer {
        assert_keyword: T, left_parenthesis: T, condition: N, comma: OT, message: ON,
        right_parenthesis: T,
    }

    VariableDeclarationList {
        metadata: L, late_keyword: OT, keyword: OT, ty: ON, variables: L,
    }
    VariableDeclaration { name: T, equals: OT, initializer: ON }

    Annotation {
        at_sign: T, name: N, type_arguments: ON, period: OT, constructor_name: ON, arguments: ON,
    }

    FormalParameterList {
        left_parenthesis: T, left_delimiter: OT, parameters: L, right_delimiter: OT,
        right_parenthesis: T,
    }
    RegularFormalParameter {
        kind: K, metadata: L, required_keyword: OT, covariant_keyword: OT,
        const_final_or_var_keyword: OT, ty: ON, name: OT, function_typed_suffix: ON,
        default_clause: ON,
    }
    FieldFormalParameter {
        kind: K, metadata: L, required_keyword: OT, covariant_keyword: OT,
        const_final_or_var_keyword: OT, ty: ON, this_keyword: T, period: T, name: T,
        function_typed_suffix: ON, default_clause: ON,
    }
    SuperFormalParameter {
        kind: K, metadata: L, required_keyword: OT, covariant_keyword: OT,
        const_final_or_var_keyword: OT, ty: ON, super_keyword: T, period: T, name: T,
        function_typed_suffix: ON, default_clause: ON,
    }
    FunctionTypedFormalParameterSuffix {
        type_parameters: ON, formal_parameters: N, question: OT,
    }
    FormalParameterDefaultClause { separator: T, value: N }

    TypeParameterList { left_bracket: T, type_parameters: L, right_bracket: T }
    TypeParameter {
        metadata: L, variance_keyword: OT, name: T, extends_keyword: OT, bound: ON,
    }
    TypeArgumentList { left_bracket: T, arguments: L, right_bracket: T }
    NamedType { import_prefix: ON, name: T, type_arguments: ON, question: OT }
    ImportPrefixReference { name: T, period: T }
    GenericFunctionType {
        return_type: ON, function_keyword: T, type_parameters: ON, parameters: N, question: OT,
    }
    RecordTypeAnnotation {
        left_parenthesis: T, positional_fields: L, named_fields: ON, right_parenthesis: T,
        question: OT,
    }
    RecordTypeAnnotationNamedFields { left_bracket: T, fields: L, right_bracket: T }
    RecordTypeAnnotationPositionalField { metadata: L, ty: N, name: OT }
    RecordTypeAnnotationNamedField { metadata: L, ty: N, name: T }

    BlockFunctionBody { keyword: OT, star: OT, block: N }
    ExpressionFunctionBody {
        keyword: OT, star: OT, function_definition: T, expression: N, semicolon: OT,
    }
    EmptyFunctionBody { semicolon: T }
    NativeFunctionBody { native_keyword: T, string_literal: ON, semicolon: T }

    Block { left_bracket: T, statements: L, right_bracket: T }
    AssertStatement {
        assert_keyword: T, left_parenthesis: T, condition: N, comma: OT, message: ON,
        right_parenthesis: T, semicolon: T,
    }
    BreakStatement { break_keyword: T, label: ON, semicolon: T }
    ContinueStatement { continue_keyword: T, label: ON, semicolon: T }
    DoStatement {
        do_keyword: T, body: N, while_keyword: T, left_parenthesis: T, condition: N,
        right_parenthesis: T, semicolon: T,
    }
    EmptyStatement { semicolon: T }
    ExpressionStatement { expression: N, semicolon: OT }
    ForStatement {
        await_keyword: OT, for_keyword: T, left_parenthesis: T, for_loop_parts: N,
        right_parenthesis: T, body: N,
    }
    ForPartsWithDeclarations {
        variables: N, left_separator: T, condition: ON, right_separator: T, updaters: L,
    }
    ForPartsWithExpression {
        initialization: ON, left_separator: T, condition: ON, right_separator: T, updaters: L,
    }
    ForPartsWithPattern {
        variables: N, left_separator: T, condition: ON, right_separator: T, updaters: L,
    }
    ForEachPartsWithDeclaration { loop_variable: N, in_keyword: T, iterable: N }
    ForEachPartsWithIdentifier { identifier: N, in_keyword: T, iterable: N }
    ForEachPartsWithPattern { metadata: L, keyword: T, pattern: N, in_keyword: T, iterable: N }
    DeclaredIdentifier { metadata: L, keyword: OT, ty: ON, name: T }
    FunctionDeclarationStatement { function_declaration: N }
    IfStatement {
        if_keyword: T, left_parenthesis: T, expression: N, case_clause: ON, right_parenthesis: T,
        then_statement: N, else_keyword: OT, else_statement: ON,
    }
    LabeledStatement { labels: L, statement: N }
    Label { name: T, colon: T }
    LabelReference { name: T }
    PatternVariableDeclarationStatement { declaration: N, semicolon: T }
    PatternVariableDeclaration {
        metadata: L, keyword: T, pattern: N, equals: T, expression: N,
    }
    ReturnStatement { return_keyword: T, expression: ON, semicolon: T }
    SwitchStatement {
        switch_keyword: T, left_parenthesis: T, expression: N, right_parenthesis: T,
        left_bracket: T, members: L, right_bracket: T,
    }
    SwitchCase { labels: L, keyword: T, expression: N, colon: T, statements: L }
    SwitchPatternCase { labels: L, keyword: T, guarded_pattern: N, colon: T, statements: L }
    SwitchDefault { labels: L, keyword: T, colon: T, statements: L }
    TryStatement {
        try_keyword: T, body: N, catch_clauses: L, finally_keyword: OT, finally_block: ON,
    }
    CatchClause {
        on_keyword: OT, exception_type: ON, catch_keyword: OT, left_parenthesis: OT,
        exception_parameter: ON, comma: OT, stack_trace_parameter: ON, right_parenthesis: OT,
        body: N,
    }
    CatchClauseParameter { name: T }
    VariableDeclarationStatement { variables: N, semicolon: T }
    WhileStatement {
        while_keyword: T, left_parenthesis: T, condition: N, right_parenthesis: T, body: N,
    }
    YieldStatement { yield_keyword: T, star: OT, expression: N, semicolon: T }

    AdjacentStrings { strings: L }
    ArgumentList { left_parenthesis: T, arguments: L, right_parenthesis: T }
    NamedArgument { name: T, colon: T, argument_expression: N }
    AsExpression { expression: N, as_operator: T, ty: N }
    AssignmentExpression { left_hand_side: N, operator: T, right_hand_side: N }
    AwaitExpression { await_keyword: T, expression: N }
    BinaryExpression { left_operand: N, operator: T, right_operand: N }
    BooleanLiteral { literal: T }
    CascadeExpression { target: N, cascade_sections: L }
    ConditionalExpression {
        condition: N, question: T, then_expression: N, colon: T, else_expression: N,
    }
    ConstructorName { ty: N, period: OT, name: ON }
    ConstructorReference { constructor_name: N }
    DotShorthandConstructorInvocation {
        const_keyword: OT, period: T, constructor_name: N, type_arguments: ON, argument_list: N,
    }
    DotShorthandInvocation { period: T, member_name: N, type_arguments: ON, argument_list: N }
    DotShorthandPropertyAccess { period: T, property_name: N }
    DoubleLiteral { literal: T }
    FunctionExpression { type_parameters: ON, parameters: ON, body: N }
    FunctionExpressionInvocation { function: N, type_arguments: ON, argument_list: N }
    FunctionReference { function: N, type_arguments: ON }
    IndexExpression {
        target: ON, period: OT, question: OT, left_bracket: T, index: N, right_bracket: T,
    }
    InstanceCreationExpression { keyword: OT, constructor_name: N, argument_list: N }
    IntegerLiteral { literal: T }
    IsExpression { expression: N, is_operator: T, not_operator: OT, ty: N }
    ListLiteral {
        const_keyword: OT, type_arguments: ON, left_bracket: T, elements: L, right_bracket: T,
    }
    SetOrMapLiteral {
        const_keyword: OT, type_arguments: ON, left_bracket: T, elements: L, right_bracket: T,
    }
    MapLiteralEntry { key_question: OT, key: N, separator: T, value_question: OT, value: N }
    SpreadElement { spread_operator: T, expression: N }
    NullAwareElement { question: T, value: N }
    IfElement {
        if_keyword: T, left_parenthesis: T, expression: N, case_clause: ON, right_parenthesis: T,
        then_element: N, else_keyword: OT, else_element: ON,
    }
    ForElement {
        await_keyword: OT, for_keyword: T, left_parenthesis: T, for_loop_parts: N,
        right_parenthesis: T, body: N,
    }
    MethodInvocation {
        target: ON, operator: OT, method_name: N, type_arguments: ON, argument_list: N,
    }
    NullLiteral { literal: T }
    ParenthesizedExpression { left_parenthesis: T, expression: N, right_parenthesis: T }
    PatternAssignment { pattern: N, equals: T, expression: N }
    PostfixExpression { operand: N, operator: T }
    PrefixExpression { operator: T, operand: N }
    PrefixedIdentifier { prefix: N, period: T, identifier: N }
    PropertyAccess { target: ON, operator: T, property_name: N }
    RecordLiteral { const_keyword: OT, left_parenthesis: T, fields: L, right_parenthesis: T }
    RecordLiteralNamedField { name: T, colon: T, field_expression: N }
    RethrowExpression { rethrow_keyword: T }
    SimpleIdentifier { token: T }
    SimpleStringLiteral { literal: T }
    StringInterpolation { elements: L }
    InterpolationString { contents: T }
    InterpolationExpression { left_bracket: T, expression: N, right_bracket: OT }
    SuperExpression { super_keyword: T }
    SwitchExpression {
        switch_keyword: T, left_parenthesis: T, expression: N, right_parenthesis: T,
        left_bracket: T, cases: L, right_bracket: T,
    }
    SwitchExpressionCase { guarded_pattern: N, arrow: T, expression: N }
    SymbolLiteral { pound_sign: T, components: TL }
    ThisExpression { this_keyword: T }
    ThrowExpression { throw_keyword: T, expression: N }
    TypeLiteral { ty: N }

    CaseClause { case_keyword: T, guarded_pattern: N }
    GuardedPattern { pattern: N, when_clause: ON }
    WhenClause { when_keyword: T, expression: N }
    AssignedVariablePattern { name: T }
    CastPattern { pattern: N, as_token: T, ty: N }
    ConstantPattern { const_keyword: OT, expression: N }
    DeclaredVariablePattern { keyword: OT, ty: ON, name: T }
    ListPattern { type_arguments: ON, left_bracket: T, elements: L, right_bracket: T }
    LogicalAndPattern { left_operand: N, operator: T, right_operand: N }
    LogicalOrPattern { left_operand: N, operator: T, right_operand: N }
    MapPattern { type_arguments: ON, left_bracket: T, elements: L, right_bracket: T }
    MapPatternEntry { key: N, separator: T, value: N }
    NullAssertPattern { pattern: N, operator: T }
    NullCheckPattern { pattern: N, operator: T }
    ObjectPattern { ty: N, left_parenthesis: T, fields: L, right_parenthesis: T }
    ParenthesizedPattern { left_parenthesis: T, pattern: N, right_parenthesis: T }
    PatternField { name: ON, pattern: N }
    PatternFieldName { name: OT, colon: T }
    RecordPattern { left_parenthesis: T, fields: L, right_parenthesis: T }
    RelationalPattern { operator: T, operand: N }
    RestPatternElement { operator: T, pattern: ON }
    WildcardPattern { keyword: OT, ty: ON, name: T }
}

impl Node {
    pub fn is_expression(&self) -> bool {
        matches!(
            self,
            Self::AdjacentStrings(_)
                | Self::AsExpression(_)
                | Self::AssignmentExpression(_)
                | Self::AwaitExpression(_)
                | Self::BinaryExpression(_)
                | Self::BooleanLiteral(_)
                | Self::CascadeExpression(_)
                | Self::ConditionalExpression(_)
                | Self::ConstructorReference(_)
                | Self::DotShorthandConstructorInvocation(_)
                | Self::DotShorthandInvocation(_)
                | Self::DotShorthandPropertyAccess(_)
                | Self::DoubleLiteral(_)
                | Self::FunctionExpression(_)
                | Self::FunctionExpressionInvocation(_)
                | Self::FunctionReference(_)
                | Self::IndexExpression(_)
                | Self::InstanceCreationExpression(_)
                | Self::IntegerLiteral(_)
                | Self::IsExpression(_)
                | Self::ListLiteral(_)
                | Self::MethodInvocation(_)
                | Self::NullLiteral(_)
                | Self::ParenthesizedExpression(_)
                | Self::PatternAssignment(_)
                | Self::PostfixExpression(_)
                | Self::PrefixExpression(_)
                | Self::PrefixedIdentifier(_)
                | Self::PropertyAccess(_)
                | Self::RecordLiteral(_)
                | Self::RethrowExpression(_)
                | Self::SetOrMapLiteral(_)
                | Self::SimpleIdentifier(_)
                | Self::SimpleStringLiteral(_)
                | Self::StringInterpolation(_)
                | Self::SuperExpression(_)
                | Self::SwitchExpression(_)
                | Self::SymbolLiteral(_)
                | Self::ThisExpression(_)
                | Self::ThrowExpression(_)
                | Self::TypeLiteral(_)
        )
    }
}

#[derive(Debug)]
pub struct Ast {
    pub source: String,
    pub line_starts: Vec<u32>,
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
    pub language_version: Option<LanguageVersionComment>,
    pub first_token: TokenId,
    pub root: NodeId,
    pub(crate) nodes: Vec<Node>,
    pub(crate) children: Vec<NodeId>,
    pub(crate) token_children: Vec<TokenId>,
    pub(crate) parents: Vec<Option<NodeId>>,
    pub(crate) spans: Vec<(TokenId, TokenId)>,
    pub(crate) height: usize,
    pub(crate) wide_chars: OnceLock<Vec<(u32, u32)>>,
}

impl Ast {
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.index()]
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.parents[id.index()]
    }

    pub fn list(&self, list: NodeList) -> &[NodeId] {
        &self.children[list.start as usize..list.start as usize + list.len()]
    }

    pub fn token_list(&self, list: TokenList) -> &[TokenId] {
        &self.token_children[list.start as usize..list.start as usize + list.len()]
    }

    pub fn token(&self, id: TokenId) -> &Token {
        &self.tokens[id.index()]
    }

    pub fn kind(&self, id: TokenId) -> TokenKind {
        self.token(id).kind
    }

    pub fn next(&self, id: TokenId) -> TokenId {
        self.token(id).next
    }

    pub fn previous(&self, id: TokenId) -> TokenId {
        self.token(id).previous
    }

    pub fn lexeme(&self, id: TokenId) -> &str {
        let token = self.token(id);
        &self.source[token.offset as usize..token.end as usize]
    }

    pub fn comments_before(&self, id: TokenId) -> &[Comment] {
        let token = self.token(id);
        let start = token.first_comment as usize;
        &self.comments[start..start + token.comment_count as usize]
    }

    pub fn comment_text(&self, comment: &Comment) -> &str {
        &self.source[comment.offset as usize..comment.end as usize]
    }

    pub fn begin(&self, id: NodeId) -> TokenId {
        self.spans[id.index()].0
    }

    pub fn end(&self, id: NodeId) -> TokenId {
        self.spans[id.index()].1
    }

    pub fn offset(&self, id: NodeId) -> u32 {
        self.token(self.begin(id)).offset
    }

    pub fn end_offset(&self, id: NodeId) -> u32 {
        self.token(self.end(id)).end
    }

    pub fn text(&self, id: NodeId) -> &str {
        &self.source[self.offset(id) as usize..self.end_offset(id) as usize]
    }

    pub fn line(&self, offset: u32) -> usize {
        self.line_starts.partition_point(|&start| start <= offset)
    }

    pub fn column(&self, offset: u32) -> usize {
        let start = self.line_starts[self.line(offset) - 1];
        let units = |offset: u32| offset - self.bytes_without_units(offset);
        (units(offset) - units(start) + 1) as usize
    }

    fn bytes_without_units(&self, offset: u32) -> u32 {
        let wide = self.wide_chars.get_or_init(|| {
            let mut total = 0;
            let chars = self.source.char_indices().filter(|(_, c)| !c.is_ascii());
            chars
                .map(|(at, c)| {
                    total += position(c.len_utf8() - c.len_utf16());
                    (position(at), total)
                })
                .collect()
        });
        let before = wide.partition_point(|&(at, _)| at < offset);
        before.checked_sub(1).map_or(0, |last| wide[last].1)
    }

    pub fn metadata(&self, id: NodeId) -> NodeList {
        match self.node(id) {
            Node::LibraryDirective(n) => n.metadata,
            Node::ImportDirective(n) => n.metadata,
            Node::ExportDirective(n) => n.metadata,
            Node::PartDirective(n) => n.metadata,
            Node::PartOfDirective(n) => n.metadata,
            Node::ClassDeclaration(n) => n.metadata,
            Node::ClassTypeAlias(n) => n.metadata,
            Node::MixinDeclaration(n) => n.metadata,
            Node::EnumDeclaration(n) => n.metadata,
            Node::ExtensionDeclaration(n) => n.metadata,
            Node::ExtensionTypeDeclaration(n) => n.metadata,
            Node::EnumConstantDeclaration(n) => n.metadata,
            Node::FunctionTypeAlias(n) => n.metadata,
            Node::GenericTypeAlias(n) => n.metadata,
            Node::TopLevelVariableDeclaration(n) => n.metadata,
            Node::FunctionDeclaration(n) => n.metadata,
            Node::FieldDeclaration(n) => n.metadata,
            Node::MethodDeclaration(n) => n.metadata,
            Node::ConstructorDeclaration(n) => n.metadata,
            Node::PrimaryConstructorBody(n) => n.metadata,
            Node::VariableDeclarationList(n) => n.metadata,
            Node::RegularFormalParameter(n) => n.metadata,
            Node::FieldFormalParameter(n) => n.metadata,
            Node::SuperFormalParameter(n) => n.metadata,
            Node::TypeParameter(n) => n.metadata,
            Node::RecordTypeAnnotationPositionalField(n) => n.metadata,
            Node::RecordTypeAnnotationNamedField(n) => n.metadata,
            Node::ForEachPartsWithPattern(n) => n.metadata,
            Node::DeclaredIdentifier(n) => n.metadata,
            Node::PatternVariableDeclaration(n) => n.metadata,
            _ => NodeList::default(),
        }
    }

    pub fn for_each_child(&self, id: NodeId, f: &mut dyn FnMut(NodeId)) {
        self.node(id).entities(self, &mut |entity| {
            if let Entity::Node(child) = entity {
                f(child);
            }
        });
    }
}

#[derive(Debug, Default)]
pub struct AstBuilder {
    pub nodes: Vec<Node>,
    pub children: Vec<NodeId>,
    pub token_children: Vec<TokenId>,
}

impl Ast {
    fn span_of(&self, id: NodeId) -> (TokenId, TokenId) {
        let mut span: Option<(TokenId, TokenId)> = None;
        self.node(id).entities(self, &mut |entity| {
            let (first, last) = match entity {
                Entity::Node(child) => self.spans[child.index()],
                Entity::Token(token) => (token, token),
            };
            let (begin, end) = span.unwrap_or((first, last));
            let earlier = self.token(first).offset < self.token(begin).offset;
            let later = self.token(last).offset >= self.token(end).offset;
            span = Some((
                if earlier { first } else { begin },
                if later { last } else { end },
            ));
        });
        span.unwrap_or(self.spans[id.index()])
    }

    fn adopt(&mut self, id: NodeId) {
        let mut parents = std::mem::take(&mut self.parents);
        self.for_each_child(id, &mut |child| parents[child.index()] = Some(id));
        self.parents = parents;
    }
}

impl AstBuilder {
    pub fn add(&mut self, node: impl Into<Node>) -> NodeId {
        self.nodes.push(node.into());
        NodeId::new(self.nodes.len() - 1)
    }

    pub fn list(&mut self, nodes: &[NodeId]) -> NodeList {
        let start = u32::try_from(self.children.len()).unwrap_or(u32::MAX);
        self.children.extend_from_slice(nodes);
        NodeList {
            start,
            len: u32::try_from(nodes.len()).unwrap_or(0),
        }
    }

    pub fn token_list(&mut self, tokens: &[TokenId]) -> TokenList {
        let start = u32::try_from(self.token_children.len()).unwrap_or(u32::MAX);
        self.token_children.extend_from_slice(tokens);
        TokenList {
            start,
            len: u32::try_from(tokens.len()).unwrap_or(0),
        }
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.index()]
    }

    pub fn finish(self, scanned: Scanned, root: NodeId) -> Ast {
        let count = self.nodes.len();
        let eof = scanned.eof;
        let mut ast = Ast {
            source: scanned.source,
            line_starts: scanned.line_starts,
            wide_chars: OnceLock::new(),
            tokens: scanned.tokens,
            comments: scanned.comments,
            language_version: scanned.language_version,
            first_token: scanned.first_token,
            root,
            nodes: self.nodes,
            children: self.children,
            token_children: self.token_children,
            parents: vec![None; count],
            spans: vec![(eof, eof); count],
            height: 0,
        };
        let mut stack = vec![(root, false)];
        let mut open = 0;
        while let Some((id, done)) = stack.pop() {
            if done {
                open -= 1;
                ast.spans[id.index()] = ast.span_of(id);
                ast.adopt(id);
                continue;
            }
            stack.push((id, true));
            open += 1;
            ast.height = ast.height.max(open);
            ast.for_each_child(id, &mut |child| stack.push((child, false)));
        }
        ast
    }
}

#[derive(Debug)]
pub struct Scanned {
    pub source: String,
    pub line_starts: Vec<u32>,
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
    pub language_version: Option<LanguageVersionComment>,
    pub first_token: TokenId,
    pub eof: TokenId,
    pub groups: Vec<Option<TokenId>>,
    pub features: Features,
}
