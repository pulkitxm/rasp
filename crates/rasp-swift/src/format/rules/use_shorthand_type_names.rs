use super::{FormatRule, Promise};
use crate::arena::Arena;
use crate::format::context::Context;
use crate::syntax::{
    AccessorDeclListSyntax, ArrayExprSyntax, ArrayTypeSyntax, DeclReferenceExprSyntax,
    DictionaryExprSyntax, DictionaryTypeSyntax, ExprSyntax, FunctionTypeSyntax,
    GenericArgumentClauseSyntax, GenericArgumentListSyntax, GenericSpecializationExprSyntax,
    IdentifierTypeSyntax, Keyword, Kinds, LabeledExprListSyntax, MemberAccessExprSyntax,
    MemberTypeSyntax, OptionalChainingExprSyntax, OptionalTypeSyntax, PackElementTypeSyntax,
    PatternBindingSyntax, Raw, Syntax, SyntaxCollection, SyntaxKind, SyntaxNode, SyntaxRewriter,
    TokenKind, TokenSyntax, Trivia, TriviaPiece, TupleExprSyntax, TupleTypeElementListSyntax,
    TupleTypeSyntax, TypeAnnotationSyntax, TypeSyntax, VariableDeclSyntax,
};

#[derive(Debug)]
pub struct UseShorthandTypeNames<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for UseShorthandTypeNames<'a> {
    const NAME: &'static str = "UseShorthandTypeNames";
    const CHANGES: Kinds = Kinds::of(&[
        SyntaxKind::IdentifierType,
        SyntaxKind::GenericSpecializationExpr,
    ]);
    const PROMISE: Promise = Promise::SameWordsBut(&[
        "Array",
        "Dictionary",
        "Optional",
        "<",
        ">",
        "[",
        "]",
        "?",
        ":",
        ",",
        "(",
        ")",
    ]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        if let Some(identifier_type) = node.as_::<IdentifierTypeSyntax<'a>>() {
            return self.visit_identifier_type(identifier_type);
        }
        if let Some(specialization) = node.as_::<GenericSpecializationExprSyntax<'a>>() {
            return self.visit_generic_specialization_expr(specialization);
        }
        self.visit_children(node)
    }
}

impl<'a> UseShorthandTypeNames<'a> {
    fn visit_identifier_type(&mut self, node: IdentifierTypeSyntax<'a>) -> Syntax<'a> {
        let is_member_base = node
            .parent()
            .is_none_or(|parent| parent.is::<MemberTypeSyntax<'a>>());
        let Some(clause) = node.generic_argument_clause().filter(|_| !is_member_base) else {
            return self.visit_children(node.syntax());
        };
        let arguments = self.visit_arguments(clause);
        shorthand_type(node, arguments).unwrap_or_else(|| {
            node.with(
                IdentifierTypeSyntax::GENERIC_ARGUMENT_CLAUSE,
                Some(replacing_arguments(clause, arguments)),
            )
        })
    }

    fn visit_generic_specialization_expr(
        &mut self,
        node: GenericSpecializationExprSyntax<'a>,
    ) -> Syntax<'a> {
        let is_member_base = node
            .parent()
            .is_none_or(|parent| parent.is::<MemberAccessExprSyntax<'a>>());
        let expression = node
            .expression()
            .as_::<DeclReferenceExprSyntax<'a>>()
            .filter(|_| !is_member_base);
        let Some(expression) = expression else {
            return self.visit_children(node.syntax());
        };
        let clause = node.generic_argument_clause();
        let arguments = self.visit_arguments(clause);
        self.shorthand_expr(node, expression, arguments)
            .unwrap_or_else(|| {
                node.with(
                    GenericSpecializationExprSyntax::GENERIC_ARGUMENT_CLAUSE,
                    Some(replacing_arguments(clause, arguments)),
                )
            })
    }

    fn visit_arguments(
        &mut self,
        clause: GenericArgumentClauseSyntax<'a>,
    ) -> GenericArgumentListSyntax<'a> {
        GenericArgumentListSyntax::cast_unchecked(self.visit_children(clause.arguments().syntax()))
    }

    fn shorthand_expr(
        &mut self,
        node: GenericSpecializationExprSyntax<'a>,
        expression: DeclReferenceExprSyntax<'a>,
        arguments: GenericArgumentListSyntax<'a>,
    ) -> Option<Syntax<'a>> {
        let arena = self.context.arena;
        let leading_trivia = node.leading_trivia();
        let trailing_trivia = node.trailing_trivia();
        let left_square = arena.punctuation(TokenKind::LeftSquare, leading_trivia, &[]);
        let right_square = arena.punctuation(TokenKind::RightSquare, &[], trailing_trivia);
        let expr = match expression.base_name().text() {
            "Array" => self
                .make_array_type_expression(only_type(arguments)?, left_square, right_square)?
                .syntax(),
            "Dictionary" => {
                let (key, value) = exactly_two_types(arguments)?;
                self.make_dictionary_type_expression(
                    key,
                    value,
                    left_square,
                    colon_with_space(arena),
                    right_square,
                )?
                .syntax()
            }
            "Optional" => self
                .make_optional_type_expression(
                    only_type(arguments)?,
                    leading_trivia,
                    postfix_question_mark(arena, trailing_trivia),
                )?
                .syntax(),
            _ => return None,
        };
        Some(expr)
    }

    fn make_array_type_expression(
        &mut self,
        element_type: TypeSyntax<'a>,
        left_square: TokenSyntax<'a>,
        right_square: TokenSyntax<'a>,
    ) -> Option<ArrayExprSyntax<'a>> {
        let element = self.expression_representation(element_type)?;
        let arena = self.context.arena;
        let element = arena.raw_layout(SyntaxKind::ArrayElement, &[Some(element.raw()), None]);
        let elements = arena.raw_layout(SyntaxKind::ArrayElementList, &[Some(element)]);
        Some(arena.node(
            SyntaxKind::ArrayExpr,
            &enclosed(left_square, elements, right_square),
        ))
    }

    fn make_dictionary_type_expression(
        &mut self,
        key_type: TypeSyntax<'a>,
        value_type: TypeSyntax<'a>,
        left_square: TokenSyntax<'a>,
        colon: TokenSyntax<'a>,
        right_square: TokenSyntax<'a>,
    ) -> Option<DictionaryExprSyntax<'a>> {
        let key = self.expression_representation(key_type)?;
        let value = self.expression_representation(value_type)?;
        let arena = self.context.arena;
        let element = arena.raw_layout(
            SyntaxKind::DictionaryElement,
            &[Some(key.raw()), Some(colon.raw()), Some(value.raw()), None],
        );
        let elements = arena.raw_layout(SyntaxKind::DictionaryElementList, &[Some(element)]);
        Some(arena.node(
            SyntaxKind::DictionaryExpr,
            &enclosed(left_square, elements, right_square),
        ))
    }

    fn make_optional_type_expression(
        &mut self,
        wrapped_type: TypeSyntax<'a>,
        leading_trivia: Trivia<'a>,
        question_mark: TokenSyntax<'a>,
    ) -> Option<OptionalChainingExprSyntax<'a>> {
        let wrapped = self.expression_representation(wrapped_type)?.syntax();
        let wrapped = if needs_parentheses(wrapped_type) {
            parenthesized_expr(wrapped, leading_trivia)
        } else {
            wrapped.with_leading_trivia(leading_trivia)
        };
        Some(self.context.arena.node(
            SyntaxKind::OptionalChainingExpr,
            &[Some(wrapped.raw()), Some(question_mark.raw())],
        ))
    }

    fn expression_representation(&mut self, node: TypeSyntax<'a>) -> Option<ExprSyntax<'a>> {
        let expr = match node.kind() {
            SyntaxKind::IdentifierType => self.identifier_expression(node.as_()?)?,
            SyntaxKind::MemberType => self.member_access_expression(node.as_()?)?,
            SyntaxKind::ArrayType => {
                let array_type: ArrayTypeSyntax<'a> = node.as_()?;
                self.make_array_type_expression(
                    array_type.element(),
                    array_type.left_square(),
                    array_type.right_square(),
                )?
                .syntax()
            }
            SyntaxKind::DictionaryType => {
                let dictionary_type: DictionaryTypeSyntax<'a> = node.as_()?;
                self.make_dictionary_type_expression(
                    dictionary_type.key(),
                    dictionary_type.value(),
                    dictionary_type.left_square(),
                    dictionary_type.colon(),
                    dictionary_type.right_square(),
                )?
                .syntax()
            }
            SyntaxKind::OptionalType => {
                let optional_type: OptionalTypeSyntax<'a> = node.as_()?;
                self.make_optional_type_expression(
                    optional_type.wrapped_type(),
                    optional_type.leading_trivia(),
                    optional_type.question_mark(),
                )?
                .syntax()
            }
            SyntaxKind::FunctionType => self.make_function_type_expression(node.as_()?)?,
            SyntaxKind::TupleType => {
                let tuple_type: TupleTypeSyntax<'a> = node.as_()?;
                self.tuple_expression(
                    tuple_type.left_paren(),
                    tuple_type.elements(),
                    tuple_type.right_paren(),
                )?
                .syntax()
            }
            SyntaxKind::SomeOrAnyType | SyntaxKind::AttributedType => {
                self.layout(SyntaxKind::TypeExpr, &[Some(node.raw())])
            }
            SyntaxKind::PackElementType => self.pack_element_expression(node.as_()?)?,
            _ => return None,
        };
        expr.as_()
    }

    fn layout(&self, kind: SyntaxKind, children: &[Option<Raw<'a>>]) -> Syntax<'a> {
        let arena = self.context.arena;
        arena.root(arena.raw_layout(kind, children))
    }

    fn decl_reference(&self, name: TokenSyntax<'a>) -> Syntax<'a> {
        self.layout(
            SyntaxKind::DeclReferenceExpr,
            &[None, Some(name.raw()), None],
        )
    }

    fn identifier_expression(&mut self, node: IdentifierTypeSyntax<'a>) -> Option<Syntax<'a>> {
        if node.module_selector().is_some() {
            return None;
        }
        let identifier = self.decl_reference(node.name());
        let Some(clause) = node.generic_argument_clause() else {
            return Some(identifier);
        };
        let clause = self.visit_children(clause.syntax());
        Some(self.layout(
            SyntaxKind::GenericSpecializationExpr,
            &[Some(identifier.raw()), Some(clause.raw())],
        ))
    }

    fn member_access_expression(&mut self, node: MemberTypeSyntax<'a>) -> Option<Syntax<'a>> {
        if node.module_selector().is_some() || node.generic_argument_clause().is_some() {
            return None;
        }
        let base = self.expression_representation(node.base_type())?;
        let name = self.decl_reference(node.name());
        Some(self.layout(
            SyntaxKind::MemberAccessExpr,
            &[
                Some(base.raw()),
                Some(node.period().raw()),
                Some(name.raw()),
            ],
        ))
    }

    fn pack_element_expression(&mut self, node: PackElementTypeSyntax<'a>) -> Option<Syntax<'a>> {
        let pack = self.expression_representation(node.pack())?;
        Some(self.layout(
            SyntaxKind::PackElementExpr,
            &[Some(node.each_keyword().raw()), Some(pack.raw())],
        ))
    }

    fn tuple_expression(
        &mut self,
        left_paren: TokenSyntax<'a>,
        elements: TupleTypeElementListSyntax<'a>,
        right_paren: TokenSyntax<'a>,
    ) -> Option<TupleExprSyntax<'a>> {
        let elements = self.labeled_expressions(elements)?;
        Some(self.context.arena.node(
            SyntaxKind::TupleExpr,
            &enclosed(left_paren, elements.raw(), right_paren),
        ))
    }

    fn labeled_expressions(
        &mut self,
        tuple_type_elements: TupleTypeElementListSyntax<'a>,
    ) -> Option<LabeledExprListSyntax<'a>> {
        if tuple_type_elements.is_empty() {
            return None;
        }
        let arena = self.context.arena;
        let mut elements = Vec::with_capacity(tuple_type_elements.len());
        for element in tuple_type_elements.iter() {
            let is_representable = element.inout_keyword().is_none()
                && element.second_name().is_none()
                && element.ellipsis().is_none();
            if !is_representable {
                return None;
            }
            let expression = self.expression_representation(element.type_())?;
            elements.push(Some(arena.raw_layout(
                SyntaxKind::LabeledExpr,
                &[
                    element.first_name().map(|label| label.raw()),
                    element.colon().map(|colon| colon.raw()),
                    Some(expression.raw()),
                    element.trailing_comma().map(|comma| comma.raw()),
                ],
            )));
        }
        Some(arena.node(SyntaxKind::LabeledExprList, &elements))
    }

    fn make_function_type_expression(
        &mut self,
        node: FunctionTypeSyntax<'a>,
    ) -> Option<Syntax<'a>> {
        let parameters =
            self.tuple_expression(node.left_paren(), node.parameters(), node.right_paren())?;
        let return_type = self.expression_representation(node.return_clause().type_())?;
        let arrow = self.layout(
            SyntaxKind::ArrowExpr,
            &[
                node.effect_specifiers().map(|specifiers| specifiers.raw()),
                Some(node.return_clause().arrow().raw()),
            ],
        );
        Some(self.layout(
            SyntaxKind::InfixOperatorExpr,
            &[
                Some(parameters.raw()),
                Some(arrow.raw()),
                Some(return_type.raw()),
            ],
        ))
    }
}

fn enclosed<'a>(
    left: TokenSyntax<'a>,
    content: Raw<'a>,
    right: TokenSyntax<'a>,
) -> [Option<Raw<'a>>; 3] {
    [Some(left.raw()), Some(content), Some(right.raw())]
}

fn replacing_arguments<'a>(
    clause: GenericArgumentClauseSyntax<'a>,
    arguments: GenericArgumentListSyntax<'a>,
) -> Syntax<'a> {
    clause.with(
        GenericArgumentClauseSyntax::ARGUMENTS,
        Some(arguments.syntax()),
    )
}

fn only_type(arguments: GenericArgumentListSyntax<'_>) -> Option<TypeSyntax<'_>> {
    arguments.only()?.argument().as_()
}

fn exactly_two_types(
    arguments: GenericArgumentListSyntax<'_>,
) -> Option<(TypeSyntax<'_>, TypeSyntax<'_>)> {
    if arguments.len() != 2 {
        return None;
    }
    let first = arguments.first()?.argument().as_()?;
    let second = arguments.last()?.argument().as_()?;
    Some((first, second))
}

fn colon_with_space(arena: &Arena) -> TokenSyntax<'_> {
    arena.punctuation(TokenKind::Colon, &[], &[TriviaPiece::Spaces(1)])
}

fn postfix_question_mark<'a>(arena: &'a Arena, trailing_trivia: Trivia<'a>) -> TokenSyntax<'a> {
    arena.punctuation(TokenKind::PostfixQuestionMark, &[], trailing_trivia)
}

fn shorthand_type<'a>(
    node: IdentifierTypeSyntax<'a>,
    arguments: GenericArgumentListSyntax<'a>,
) -> Option<Syntax<'a>> {
    match node.name().text() {
        "Array" => Some(shorthand_array_type(node, only_type(arguments)?)),
        "Dictionary" => {
            let (key, value) = exactly_two_types(arguments)?;
            Some(shorthand_dictionary_type(node, key, value))
        }
        "Optional" if !is_type_of_uninitialized_stored_var(node) => {
            Some(shorthand_optional_type(node, only_type(arguments)?))
        }
        _ => None,
    }
}

fn shorthand_array_type<'a>(node: IdentifierTypeSyntax<'a>, element: TypeSyntax<'a>) -> Syntax<'a> {
    let arena = node.arena();
    let left_square = arena.punctuation(TokenKind::LeftSquare, node.leading_trivia(), &[]);
    let right_square = arena.punctuation(TokenKind::RightSquare, &[], node.trailing_trivia());
    arena.root(arena.raw_layout(
        SyntaxKind::ArrayType,
        &enclosed(left_square, element.raw(), right_square),
    ))
}

fn shorthand_dictionary_type<'a>(
    node: IdentifierTypeSyntax<'a>,
    key: TypeSyntax<'a>,
    value: TypeSyntax<'a>,
) -> Syntax<'a> {
    let arena = node.arena();
    let left_square = arena.punctuation(TokenKind::LeftSquare, node.leading_trivia(), &[]);
    let right_square = arena.punctuation(TokenKind::RightSquare, &[], node.trailing_trivia());
    arena.root(arena.raw_layout(
        SyntaxKind::DictionaryType,
        &[
            Some(left_square.raw()),
            Some(key.raw()),
            Some(colon_with_space(arena).raw()),
            Some(value.raw()),
            Some(right_square.raw()),
        ],
    ))
}

fn shorthand_optional_type<'a>(
    node: IdentifierTypeSyntax<'a>,
    wrapped_type: TypeSyntax<'a>,
) -> Syntax<'a> {
    let arena = node.arena();
    let wrapped = if needs_parentheses(wrapped_type) {
        parenthesized_type(wrapped_type, node.leading_trivia())
    } else {
        wrapped_type.with_leading_trivia(node.leading_trivia())
    };
    let question_mark = postfix_question_mark(arena, node.trailing_trivia());
    arena.root(arena.raw_layout(
        SyntaxKind::OptionalType,
        &[Some(wrapped.raw()), Some(question_mark.raw())],
    ))
}

fn needs_parentheses(wrapped_type: TypeSyntax<'_>) -> bool {
    matches!(
        wrapped_type.kind(),
        SyntaxKind::AttributedType
            | SyntaxKind::CompositionType
            | SyntaxKind::FunctionType
            | SyntaxKind::SomeOrAnyType
            | SyntaxKind::PackElementType
    )
}

fn parenthesized_type<'a>(type_to_wrap: TypeSyntax<'a>, leading_trivia: Trivia<'a>) -> Syntax<'a> {
    let arena = type_to_wrap.arena();
    let element = arena.raw_layout(
        SyntaxKind::TupleTypeElement,
        &[None, None, None, None, Some(type_to_wrap.raw()), None, None],
    );
    let elements = arena.raw_layout(SyntaxKind::TupleTypeElementList, &[Some(element)]);
    parenthesized(arena, SyntaxKind::TupleType, elements, leading_trivia)
}

fn parenthesized_expr<'a>(expr_to_wrap: Syntax<'a>, leading_trivia: Trivia<'a>) -> Syntax<'a> {
    let arena = expr_to_wrap.arena();
    let element = arena.raw_layout(
        SyntaxKind::LabeledExpr,
        &[None, None, Some(expr_to_wrap.raw()), None],
    );
    let elements = arena.raw_layout(SyntaxKind::LabeledExprList, &[Some(element)]);
    parenthesized(arena, SyntaxKind::TupleExpr, elements, leading_trivia)
}

fn parenthesized<'a>(
    arena: &'a Arena,
    kind: SyntaxKind,
    elements: Raw<'a>,
    leading_trivia: Trivia<'a>,
) -> Syntax<'a> {
    let left_paren = arena.punctuation(TokenKind::LeftParen, leading_trivia, &[]);
    let right_paren = arena.punctuation(TokenKind::RightParen, &[], &[]);
    arena.root(arena.raw_layout(kind, &enclosed(left_paren, elements, right_paren)))
}

fn is_type_of_uninitialized_stored_var(node: IdentifierTypeSyntax<'_>) -> bool {
    let binding = node
        .parent()
        .filter(|parent| parent.is::<TypeAnnotationSyntax<'_>>())
        .and_then(nearest_ancestor::<PatternBindingSyntax<'_>>);
    binding.is_some_and(|binding| {
        is_stored_property(binding)
            && binding.initializer().is_none()
            && nearest_ancestor::<VariableDeclSyntax<'_>>(binding.syntax())
                .is_some_and(|variable| variable.binding_specifier().is_keyword(Keyword::Var))
    })
}

fn is_stored_property(node: PatternBindingSyntax<'_>) -> bool {
    let Some(accessor_block) = node.accessor_block() else {
        return true;
    };
    accessor_block
        .accessors()
        .as_::<AccessorDeclListSyntax<'_>>()
        .and_then(AccessorDeclListSyntax::first)
        .is_some_and(|accessor| {
            !matches!(
                accessor.accessor_specifier().keyword(),
                Some(
                    Keyword::Get
                        | Keyword::Set
                        | Keyword::UnsafeAddress
                        | Keyword::UnsafeMutableAddress
                        | Keyword::URead
                        | Keyword::UModify
                )
            )
        })
}

fn nearest_ancestor<'a, T: SyntaxNode<'a>>(node: Syntax<'a>) -> Option<T> {
    node.ancestors_or_self().find_map(Syntax::as_)
}

#[cfg(test)]
mod tests {
    use super::UseShorthandTypeNames;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_exact_formatting;

    const RULE: &str = UseShorthandTypeNames::NAME;

    #[test]
    fn names_in_type_contexts_are_shortened() {
        assert_exact_formatting(
            RULE,
            "var a: Array<Int> = []
var b: Dictionary<String, Int> = [:]
var c: Optional<Foo> = nil",
            "var a: [Int] = []
var b: [String: Int] = [:]
var c: Foo? = nil",
        );
    }

    #[test]
    fn nested_names_in_type_contexts_are_shortened() {
        assert_exact_formatting(
            RULE,
            "var a: Array<Array<Int>>
var b: Array<[Int]>
var c: [Array<Int>]",
            "var a: [[Int]]
var b: [[Int]]
var c: [[Int]]",
        );
        assert_exact_formatting(
            RULE,
            "var a: Dictionary<Dictionary<String, Int>, Int>
var b: Dictionary<String, Dictionary<String, Int>>
var c: Dictionary<Dictionary<String, Int>, Dictionary<String, Int>>
var d: Dictionary<[String: Int], Int>
var e: Dictionary<String, [String: Int]>",
            "var a: [[String: Int]: Int]
var b: [String: [String: Int]]
var c: [[String: Int]: [String: Int]]
var d: [[String: Int]: Int]
var e: [String: [String: Int]]",
        );
        assert_exact_formatting(
            RULE,
            "var f: Dictionary<[String: Int], [String: Int]>
var g: [Dictionary<String, Int>: Int]
var h: [String: Dictionary<String, Int>]
var i: [Dictionary<String, Int>: Dictionary<String, Int>]",
            "var f: [[String: Int]: [String: Int]]
var g: [[String: Int]: Int]
var h: [String: [String: Int]]
var i: [[String: Int]: [String: Int]]",
        );
        assert_exact_formatting(
            RULE,
            "let a: Optional<Array<Int>>
let b: Optional<Dictionary<String, Int>>
let c: Optional<Optional<Int>>
let d: Array<Int>?
let e: Dictionary<String, Int>?
let f: Optional<Int>?
let g: Optional<Int?>",
            "let a: [Int]?
let b: [String: Int]?
let c: Int??
let d: [Int]?
let e: [String: Int]?
let f: Int??
let g: Int??",
        );
        assert_exact_formatting(
            RULE,
            "var a: Array<Optional<Int>>
var b: Dictionary<Optional<String>, Optional<Int>>
var c: Array<Int?>
var d: Dictionary<String?, Int?>",
            "var a: [Int?]
var b: [String?: Int?]
var c: [Int?]
var d: [String?: Int?]",
        );
    }

    #[test]
    fn names_in_non_member_access_expression_contexts_are_shortened() {
        assert_exact_formatting(
            RULE,
            "var a = Array<Int>()
var b = Dictionary<String, Int>()
var c = Optional<String>(from: decoder)",
            "var a = [Int]()
var b = [String: Int]()
var c = String?(from: decoder)",
        );
    }

    #[test]
    fn nested_names_in_non_member_access_expression_contexts_are_shortened() {
        assert_exact_formatting(
            RULE,
            "var a = Array<Array<Int>>()
var b = Array<[Int]>()
var c = [Array<Int>]()",
            "var a = [[Int]]()
var b = [[Int]]()
var c = [[Int]]()",
        );
        assert_exact_formatting(
            RULE,
            "var a = Dictionary<Dictionary<String, Int>, Int>()
var b = Dictionary<String, Dictionary<String, Int>>()
var c = Dictionary<Dictionary<String, Int>, Dictionary<String, Int>>()
var d = Dictionary<[String: Int], Int>()
var e = Dictionary<String, [String: Int]>()",
            "var a = [[String: Int]: Int]()
var b = [String: [String: Int]]()
var c = [[String: Int]: [String: Int]]()
var d = [[String: Int]: Int]()
var e = [String: [String: Int]]()",
        );
        assert_exact_formatting(
            RULE,
            "var f = Dictionary<[String: Int], [String: Int]>()
var g = [Dictionary<String, Int>: Int]()
var h = [String: Dictionary<String, Int>]()
var i = [Dictionary<String, Int>: Dictionary<String, Int>]()",
            "var f = [[String: Int]: [String: Int]]()
var g = [[String: Int]: Int]()
var h = [String: [String: Int]]()
var i = [[String: Int]: [String: Int]]()",
        );
        assert_exact_formatting(
            RULE,
            "var a = Optional<Array<Int>>(from: decoder)
var b = Optional<Dictionary<String, Int>>(from: decoder)
var c = Optional<Optional<Int>>(from: decoder)
var d = Array<Int>?(from: decoder)
var e = Dictionary<String, Int>?(from: decoder)
var f = Optional<Int>?(from: decoder)
var g = Optional<Int?>(from: decoder)",
            "var a = [Int]?(from: decoder)
var b = [String: Int]?(from: decoder)
var c = Int??(from: decoder)
var d = [Int]?(from: decoder)
var e = [String: Int]?(from: decoder)
var f = Int??(from: decoder)
var g = Int??(from: decoder)",
        );
        assert_exact_formatting(
            RULE,
            "var a = Array<Optional<Int>>()
var b = Dictionary<Optional<String>, Optional<Int>>()
var c = Array<Int?>()
var d = Dictionary<String?, Int?>()",
            "var a = [Int?]()
var b = [String?: Int?]()
var c = [Int?]()
var d = [String?: Int?]()",
        );
    }

    #[test]
    fn types_with_member_accesses_are_not_shortened() {
        assert_exact_formatting(RULE, "var a: Array<Int>.Index = Array<Int>.Index()
var b: Dictionary<String, Int>.Index = Dictionary<String, Int>.Index()
var c: Array<Optional<Int>>.Index = Array<Optional<Int>>.Index()
var d: Dictionary<Optional<String>, Array<Int>>.Index = Dictionary<Optional<String>, Array<Int>>.Index()
var e: Array<Array<Int>.Index> = Array<Array<Int>.Index>()", "var a: Array<Int>.Index = Array<Int>.Index()
var b: Dictionary<String, Int>.Index = Dictionary<String, Int>.Index()
var c: Array<Int?>.Index = Array<Int?>.Index()
var d: Dictionary<String?, [Int]>.Index = Dictionary<String?, [Int]>.Index()
var e: [Array<Int>.Index] = [Array<Int>.Index]()");
        assert_exact_formatting(
            RULE,
            "var f: Foo<Array<Int>>.Bar = Foo<Array<Int>>.Bar()
var g: Foo<Array<Int>.Index>.Bar = Foo<Array<Int>.Index>.Bar()
var h: Foo.Bar<Array<Int>> = Foo.Bar<Array<Int>>()
var i: Foo.Bar<Array<Int>.Index> = Foo.Bar<Array<Int>.Index>()",
            "var f: Foo<[Int]>.Bar = Foo<[Int]>.Bar()
var g: Foo<Array<Int>.Index>.Bar = Foo<Array<Int>.Index>.Bar()
var h: Foo.Bar<[Int]> = Foo.Bar<[Int]>()
var i: Foo.Bar<Array<Int>.Index> = Foo.Bar<Array<Int>.Index>()",
        );
        assert_exact_formatting(
            RULE,
            "var j: Optional<Array<Int>>.Publisher = Optional<Array<Int>>.Publisher()
var k: Optional<Dictionary<String, Int>>.Publisher = Optional<Dictionary<String, Int>>.Publisher()
var l: Optional<Optional<Int>>.Publisher = Optional<Optional<Int>>.Publisher()",
            "var j: Optional<[Int]>.Publisher = Optional<[Int]>.Publisher()
var k: Optional<[String: Int]>.Publisher = Optional<[String: Int]>.Publisher()
var l: Optional<Int?>.Publisher = Optional<Int?>.Publisher()",
        );
    }

    #[test]
    fn function_types_are_only_wrapped_when_shortened_as_optionals() {
        assert_exact_formatting(
            RULE,
            "var a: Array<(Foo) -> Bar> = Array<(Foo) -> Bar>()
var b: Dictionary<(Foo) -> Bar, (Foo) -> Bar> = Dictionary<(Foo) -> Bar, (Foo) -> Bar>()
var c: Optional<(Foo) -> Bar> = Optional<(Foo) -> Bar>(from: decoder)
var d: Optional<((Foo) -> Bar)> = Optional<((Foo) -> Bar)>(from: decoder)",
            "var a: [(Foo) -> Bar] = [(Foo) -> Bar]()
var b: [(Foo) -> Bar: (Foo) -> Bar] = [(Foo) -> Bar: (Foo) -> Bar]()
var c: ((Foo) -> Bar)? = ((Foo) -> Bar)?(from: decoder)
var d: ((Foo) -> Bar)? = ((Foo) -> Bar)?(from: decoder)",
        );
    }

    #[test]
    fn types_with_empty_tuple_as_generic_argument_are_not_shortened_in_expression_contexts() {
        assert_exact_formatting(
            RULE,
            "var a: Optional<()> = Optional<()>(from: decoder)
var b: Array<()> = Array<()>()
var c: Dictionary<(), ()> = Dictionary<(), ()>()
var d: Array<(Optional<()>) -> Optional<()>> = Array<(Optional<()>) -> Optional<()>>()",
            "var a: ()? = Optional<()>(from: decoder)
var b: [()] = Array<()>()
var c: [(): ()] = Dictionary<(), ()>()
var d: [(()?) -> ()?] = Array<(()?) -> ()?>()",
        );
    }

    #[test]
    fn preserves_nested_generics_for_unshortened_types() {
        assert_exact_formatting(
            RULE,
            "var a: Array<Range<Foo>> = Array<Range<Foo>>()
var b: Dictionary<Range<Foo>, Range<Foo>> = Dictionary<Range<Foo>, Range<Foo>>()
var c: Optional<Range<Foo>> = Optional<Range<Foo>>(from: decoder)",
            "var a: [Range<Foo>] = [Range<Foo>]()
var b: [Range<Foo>: Range<Foo>] = [Range<Foo>: Range<Foo>]()
var c: Range<Foo>? = Range<Foo>?(from: decoder)",
        );
    }

    #[test]
    fn types_with_incorrect_numbers_of_generic_arguments_are_not_changed() {
        assert_exact_formatting(
            RULE,
            "var a: Array<Array<Foo>, Bar> = Array<Array<Foo>, Bar>()
var b: Dictionary<Dictionary<Foo, Bar>> = Dictionary<Dictionary<Foo, Bar>>()
var c: Optional<Optional<Foo>, Bar> = Optional<Optional<Foo>, Bar>(from: decoder)",
            "var a: Array<[Foo], Bar> = Array<[Foo], Bar>()
var b: Dictionary<[Foo: Bar]> = Dictionary<[Foo: Bar]>()
var c: Optional<Foo?, Bar> = Optional<Foo?, Bar>(from: decoder)",
        );
    }

    #[test]
    fn module_qualified_names_are_not_shortened() {
        assert_exact_formatting(RULE, "var a: Swift.Array<Array<Foo>> = Swift.Array<Array<Foo>>()
var b: Swift.Dictionary<Dictionary<Foo, Bar>, Dictionary<Foo, Bar>> = Swift.Dictionary<Dictionary<Foo, Bar>, Dictionary<Foo, Bar>>()
var c: Swift.Optional<Optional<Foo>> = Swift.Optional<Optional<Foo>>(from: decoder)", "var a: Swift.Array<[Foo]> = Swift.Array<[Foo]>()
var b: Swift.Dictionary<[Foo: Bar], [Foo: Bar]> = Swift.Dictionary<[Foo: Bar], [Foo: Bar]>()
var c: Swift.Optional<Foo?> = Swift.Optional<Foo?>(from: decoder)");
    }

    #[test]
    fn types_we_do_not_care_about_are_unchanged() {
        assert_exact_formatting(
            RULE,
            "var a: Larry<Int> = Larry<Int>()
var b: Pictionary<String, Int> = Pictionary<String, Int>()
var c: Sectional<Couch> = Sectional<Couch>(from: warehouse)",
            "var a: Larry<Int> = Larry<Int>()
var b: Pictionary<String, Int> = Pictionary<String, Int>()
var c: Sectional<Couch> = Sectional<Couch>(from: warehouse)",
        );
    }

    #[test]
    fn optional_stored_vars_without_initializers_are_not_changed_unless_immutable() {
        assert_exact_formatting(
            RULE,
            "var a: Optional<Int>
var b: Optional<Int> {
  didSet {}
}
let c: Optional<Int>",
            "var a: Optional<Int>
var b: Optional<Int> {
  didSet {}
}
let c: Int?",
        );
    }

    #[test]
    fn optional_computed_vars_are_changed() {
        assert_exact_formatting(
            RULE,
            "var a: Optional<Int> { nil }
var b: Optional<Int> {
  get { 0 }
}
var c: Optional<Int> {
  _read {}
}
var d: Optional<Int> {
  unsafeAddress {}
}",
            "var a: Int? { nil }
var b: Int? {
  get { 0 }
}
var c: Int? {
  _read {}
}
var d: Int? {
  unsafeAddress {}
}",
        );
    }

    #[test]
    fn optional_stored_vars_with_initializers_are_changed() {
        assert_exact_formatting(
            RULE,
            "var a: Optional<Int> = nil
var b: Optional<Int> = nil {
  didSet {}
}
let c: Optional<Int> = nil",
            "var a: Int? = nil
var b: Int? = nil {
  didSet {}
}
let c: Int? = nil",
        );
    }

    #[test]
    fn optionals_nested_in_other_types_in_stored_vars_are_still_changed() {
        assert_exact_formatting(
            RULE,
            "var c: Generic<Optional<Int>>
var d: [Optional<Int>]
var e: [String: Optional<Int>]",
            "var c: Generic<Int?>
var d: [Int?]
var e: [String: Int?]",
        );
    }

    #[test]
    fn some_any_types_in_optionals_are_parenthesized() {
        assert_exact_formatting(
            RULE,
            "func f(_: Optional<some P>) {}
func g(_: Optional<any P>) {}
var x: Optional<some P> = S()
var y: Optional<any P> = S()
var z = [Optional<any P>]([S()])

func f(_: Optional<(some P)>) {}
func g(_: Optional<(any P)>) {}
var x: Optional<(some P)> = S()
var y: Optional<(any P)> = S()
var z = [Optional<(any P)>]([S()])",
            "func f(_: (some P)?) {}
func g(_: (any P)?) {}
var x: (some P)? = S()
var y: (any P)? = S()
var z = [(any P)?]([S()])

func f(_: (some P)?) {}
func g(_: (any P)?) {}
var x: (some P)? = S()
var y: (any P)? = S()
var z = [(any P)?]([S()])",
        );
    }

    #[test]
    fn attributed_types_in_optionals_are_parenthesized() {
        assert_exact_formatting(
            RULE,
            "var x: Optional<consuming P> = S()
var y: Optional<@Sendable (Int) -> Void> = S()
var z = [Optional<consuming P>]([S()])
var a = [Optional<@Sendable (Int) -> Void>]([S()])

var x: Optional<(consuming P)> = S()
var y: Optional<(@Sendable (Int) -> Void)> = S()
var z = [Optional<(consuming P)>]([S()])
var a = [Optional<(@Sendable (Int) -> Void)>]([S()])",
            "var x: (consuming P)? = S()
var y: (@Sendable (Int) -> Void)? = S()
var z = [(consuming P)?]([S()])
var a = [(@Sendable (Int) -> Void)?]([S()])

var x: (consuming P)? = S()
var y: (@Sendable (Int) -> Void)? = S()
var z = [(consuming P)?]([S()])
var a = [(@Sendable (Int) -> Void)?]([S()])",
        );
    }

    #[test]
    fn pack_element_types_in_optionals_are_parenthesized() {
        assert_exact_formatting(
            RULE,
            "var x: (repeat Optional<each T>)
var y = [(repeat Optional<each T>)]()

var x: (repeat Optional<(each T)>)
var y = [(repeat Optional<(each T)>)]()",
            "var x: (repeat (each T)?)
var y = [(repeat (each T)?)]()

var x: (repeat (each T)?)
var y = [(repeat (each T)?)]()",
        );
    }

    #[test]
    fn an_optional_composition_gets_parentheses() {
        assert_exact_formatting(
            RULE,
            "var a: Optional<P & Q> = nil",
            "var a: (P & Q)? = nil",
        );
    }
}
