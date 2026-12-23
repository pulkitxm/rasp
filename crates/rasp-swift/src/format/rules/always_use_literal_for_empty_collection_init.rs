use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::with_children;
use crate::parser::{LanguageMode, Parser};
use crate::syntax::{
    ArrayExprSyntax, ArrayTypeSyntax, DictionaryExprSyntax, DictionaryTypeSyntax,
    FunctionCallExprSyntax, FunctionParameterSyntax, InitializerClauseSyntax, Kinds,
    PatternBindingSyntax, Syntax, SyntaxCollection, SyntaxKind, SyntaxNode, SyntaxRewriter,
    TokenKind, TokenSyntax, TriviaPiece, TypeAnnotationSyntax,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LiteralKind {
    Array,
    Dictionary,
}

pub struct AlwaysUseLiteralForEmptyCollectionInit<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for AlwaysUseLiteralForEmptyCollectionInit<'a> {
    const NAME: &'static str = "AlwaysUseLiteralForEmptyCollectionInit";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::PatternBinding, SyntaxKind::FunctionParameter]);
    const PROMISE: Promise = Promise::DroppedCopies(&["(", ")", "[", "]", ":", "="]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        if let Some(binding) = node.as_::<PatternBindingSyntax<'a>>() {
            return self.visit_pattern_binding(binding);
        }
        if let Some(parameter) = node.as_::<FunctionParameterSyntax<'a>>() {
            return self.visit_function_parameter(parameter);
        }
        self.visit_children(node)
    }
}

impl<'a> AlwaysUseLiteralForEmptyCollectionInit<'a> {
    fn visit_pattern_binding(&self, node: PatternBindingSyntax<'a>) -> Syntax<'a> {
        let Some(initializer) = node.initializer() else {
            return *node;
        };
        let Some((kind, literal_type)) = self.rewritable_type(initializer) else {
            return *node;
        };
        let new_initializer = (
            PatternBindingSyntax::INITIALIZER,
            Some(self.with_empty_literal(initializer, kind)),
        );
        if node.type_annotation().is_some() {
            return with_children(*node, &[new_initializer]);
        }
        with_children(
            *node,
            &[
                (
                    PatternBindingSyntax::PATTERN,
                    Some(node.pattern().with_trailing_trivia(&[])),
                ),
                (
                    PatternBindingSyntax::TYPE_ANNOTATION,
                    Some(self.type_annotation(literal_type)),
                ),
                new_initializer,
            ],
        )
    }

    fn visit_function_parameter(&self, node: FunctionParameterSyntax<'a>) -> Syntax<'a> {
        let Some(initializer) = node.default_value() else {
            return *node;
        };
        let Some((kind, _)) = self.rewritable_type(initializer) else {
            return *node;
        };
        with_children(
            *node,
            &[(
                FunctionParameterSyntax::DEFAULT_VALUE,
                Some(self.with_empty_literal(initializer, kind)),
            )],
        )
    }

    fn rewritable_type(
        &self,
        initializer: InitializerClauseSyntax<'a>,
    ) -> Option<(LiteralKind, Syntax<'a>)> {
        let call = initializer.value().as_::<FunctionCallExprSyntax<'a>>()?;
        if !call.arguments().is_empty() {
            return None;
        }
        let called = call.called_expression();
        if let Some(array) = called.as_::<ArrayExprSyntax<'a>>() {
            return self
                .array_literal_type(array)
                .map(|literal_type| (LiteralKind::Array, literal_type));
        }
        self.dictionary_literal_type(called.as_()?)
            .map(|literal_type| (LiteralKind::Dictionary, literal_type))
    }

    fn array_literal_type(&self, literal: ArrayExprSyntax<'a>) -> Option<Syntax<'a>> {
        if literal.elements().len() != 1 {
            return None;
        }
        self.parsed_type(*literal)
            .filter(|node| node.is::<ArrayTypeSyntax<'a>>())
    }

    fn dictionary_literal_type(&self, literal: DictionaryExprSyntax<'a>) -> Option<Syntax<'a>> {
        self.parsed_type(*literal)
            .filter(|node| node.is::<DictionaryTypeSyntax<'a>>())
    }

    fn parsed_type(&self, literal: Syntax<'a>) -> Option<Syntax<'a>> {
        let arena = self.context.arena;
        let mut parser = Parser::new(
            arena,
            arena.str(&literal.description()),
            LanguageMode::Swift6,
        );
        let parsed = parser.parse_type().ok()?;
        if !parser.at(TokenKind::EndOfFile) {
            return None;
        }
        parser.finish().ok()?;
        Some(arena.root(parsed))
    }

    fn punctuation(&self, kind: TokenKind) -> TokenSyntax<'a> {
        self.context.arena.punctuation(kind, &[], &[])
    }

    fn type_annotation(&self, literal_type: Syntax<'a>) -> Syntax<'a> {
        let spaced = literal_type
            .with_leading_trivia(&[TriviaPiece::Spaces(1)])
            .with_trailing_trivia(&[TriviaPiece::Spaces(1)]);
        self.context
            .arena
            .node::<TypeAnnotationSyntax<'a>>(
                SyntaxKind::TypeAnnotation,
                &[
                    Some(self.punctuation(TokenKind::Colon).raw()),
                    Some(spaced.raw()),
                ],
            )
            .syntax()
    }

    fn with_empty_literal(
        &self,
        initializer: InitializerClauseSyntax<'a>,
        kind: LiteralKind,
    ) -> Syntax<'a> {
        let arena = self.context.arena;
        let (kind, content) = match kind {
            LiteralKind::Array => (
                SyntaxKind::ArrayExpr,
                arena.raw_layout(SyntaxKind::ArrayElementList, &[]),
            ),
            LiteralKind::Dictionary => (
                SyntaxKind::DictionaryExpr,
                self.punctuation(TokenKind::Colon).raw(),
            ),
        };
        let literal = arena.raw_layout(
            kind,
            &[
                Some(self.punctuation(TokenKind::LeftSquare).raw()),
                Some(content),
                Some(self.punctuation(TokenKind::RightSquare).raw()),
            ],
        );
        initializer.with(InitializerClauseSyntax::VALUE, Some(arena.root(literal)))
    }
}

#[cfg(test)]
mod tests {
    use super::AlwaysUseLiteralForEmptyCollectionInit;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    #[test]
    fn array() {
        assert_formatting(
            AlwaysUseLiteralForEmptyCollectionInit::NAME,
            r#"
        public struct Test {
          var value1 = [Int]()

          func test(v: [Double] = [Double]()) {
            let _ = [String]()
          }
        }

        var _: [Category<Int>] = [Category<Int>]()
        let _ = [(Int, Array<String>)]()
        let _: [(String, Int, Float)] = [(String, Int, Float)]()

        let _ = [(1, 2, String)]()

        class TestSubscript {
          subscript(_: [A] = [A](), x: [(Int, B)] = [(Int, B)]()) -> Int {
          }
        }

        // All of the examples in this block could be re-written to use leading-dot syntax: `.init(...)`
        do {
          let _ = [Int](repeating: 0, count: 10)
          let _: [Int] = [Int](repeating: 0, count: 10)

          func testDefault(_ x: [String] = [String](repeating: "a", count: 42)) {
          }

          class TestSubscript {
            subscript(_: Int = 42, x: [(Int, B)] = [(Int, B)](repeating: (0, B()), count: 1)) -> Int {
            }
          }
        }
        "#,
            r#"
        public struct Test {
          var value1: [Int] = []

          func test(v: [Double] = []) {
            let _: [String] = []
          }
        }

        var _: [Category<Int>] = []
        let _: [(Int, Array<String>)] = []
        let _: [(String, Int, Float)] = []

        let _ = [(1, 2, String)]()

        class TestSubscript {
          subscript(_: [A] = [], x: [(Int, B)] = []) -> Int {
          }
        }

        // All of the examples in this block could be re-written to use leading-dot syntax: `.init(...)`
        do {
          let _ = [Int](repeating: 0, count: 10)
          let _: [Int] = [Int](repeating: 0, count: 10)

          func testDefault(_ x: [String] = [String](repeating: "a", count: 42)) {
          }

          class TestSubscript {
            subscript(_: Int = 42, x: [(Int, B)] = [(Int, B)](repeating: (0, B()), count: 1)) -> Int {
            }
          }
        }
        "#,
        );
    }

    #[test]
    fn dictionary() {
        assert_formatting(
            AlwaysUseLiteralForEmptyCollectionInit::NAME,
            r#"
        public struct Test {
          var value1 = [Int: String]()

          func test(v: [Double: Int] = [Double: Int]()) {
            let _ = [String: Int]()
          }
        }

        var _: [Category<Int>: String] = [Category<Int>: String]()
        let _ = [(Int, Array<String>): Int]()
        let _: [String: (String, Int, Float)] = [String: (String, Int, Float)]()

        let _ = [String: (1, 2, String)]()

        class TestSubscript {
          subscript(_: [A: Int] = [A: Int](), x: [(Int, B): String] = [(Int, B): String]()) -> Int {
          }
        }

        // All of the examples in this block could be re-written to use leading-dot syntax: `.init(...)`
        do {
          let _ = [String: Int](minimumCapacity: 42)
          let _: [String: Int] = [String: Int](minimumCapacity: 42)

          func testDefault(_ x: [Int: String] = [String](minimumCapacity: 1)) {
          }

          class TestSubscript {
            subscript(_: Int = 42, x: [String: (Int, B)] = [String: (Int, B)](minimumCapacity: 2)) -> Int {
            }
          }
        }
        "#,
            r#"
        public struct Test {
          var value1: [Int: String] = [:]

          func test(v: [Double: Int] = [:]) {
            let _: [String: Int] = [:]
          }
        }

        var _: [Category<Int>: String] = [:]
        let _: [(Int, Array<String>): Int] = [:]
        let _: [String: (String, Int, Float)] = [:]

        let _ = [String: (1, 2, String)]()

        class TestSubscript {
          subscript(_: [A: Int] = [:], x: [(Int, B): String] = [:]) -> Int {
          }
        }

        // All of the examples in this block could be re-written to use leading-dot syntax: `.init(...)`
        do {
          let _ = [String: Int](minimumCapacity: 42)
          let _: [String: Int] = [String: Int](minimumCapacity: 42)

          func testDefault(_ x: [Int: String] = [String](minimumCapacity: 1)) {
          }

          class TestSubscript {
            subscript(_: Int = 42, x: [String: (Int, B)] = [String: (Int, B)](minimumCapacity: 2)) -> Int {
            }
          }
        }
        "#,
        );
    }
}
