use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::{access_level_modifier, removing_modifiers, with_children};
use crate::syntax::{
    ActorDeclSyntax, ClassDeclSyntax, DeclModifierListSyntax, DeclModifierSyntax, EnumDeclSyntax,
    ExtensionDeclSyntax, FunctionDeclSyntax, InitializerDeclSyntax, Keyword, Kinds,
    StructDeclSyntax, SubscriptDeclSyntax, Syntax, SyntaxCollection, SyntaxKind, SyntaxNode,
    SyntaxRewriter, TokenSyntax, Trivia, TriviaPiece, TypeAliasDeclSyntax, VariableDeclSyntax,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    TopLevel,
    InsideExtension(Keyword),
}

pub struct NoAccessLevelOnExtensionDeclaration<'a> {
    context: &'a Context<'a>,
    state: State,
}

impl<'a> FormatRule<'a> for NoAccessLevelOnExtensionDeclaration<'a> {
    const NAME: &'static str = "NoAccessLevelOnExtensionDeclaration";
    const CHANGES: Kinds = Kinds::of(&[
        SyntaxKind::ExtensionDecl,
        SyntaxKind::ActorDecl,
        SyntaxKind::ClassDecl,
        SyntaxKind::EnumDecl,
        SyntaxKind::FunctionDecl,
        SyntaxKind::InitializerDecl,
        SyntaxKind::StructDecl,
        SyntaxKind::SubscriptDecl,
        SyntaxKind::TypeAliasDecl,
        SyntaxKind::VariableDecl,
    ]);
    const PROMISE: Promise = Promise::SameWordsBut(&[
        "open",
        "public",
        "package",
        "internal",
        "fileprivate",
        "private",
    ]);

    fn new(context: &'a Context<'a>) -> Self {
        Self {
            context,
            state: State::TopLevel,
        }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        if let Some(extension) = node.as_::<ExtensionDeclSyntax<'a>>() {
            return self.visit_extension_decl(extension);
        }
        match modifiers_and_keyword(node.kind()) {
            Some((modifiers_index, keyword_index)) => {
                self.applying_access_modifier_if_none(node, modifiers_index, keyword_index)
            }
            None => self.visit_children(node),
        }
    }
}

impl<'a> NoAccessLevelOnExtensionDeclaration<'a> {
    fn visit_extension_decl(&mut self, node: ExtensionDeclSyntax<'a>) -> Syntax<'a> {
        if self.state != State::TopLevel {
            return *node;
        }
        let Some(access_modifier) = access_level_modifier(node.modifiers()) else {
            return *node;
        };
        let Some(keyword) = access_modifier.name().keyword() else {
            return *node;
        };
        let keyword_to_add = match keyword {
            Keyword::Private => Some(Keyword::Fileprivate),
            Keyword::Internal => None,
            _ => Some(keyword),
        };
        let result = match keyword_to_add {
            Some(keyword_to_add) => {
                self.state = State::InsideExtension(keyword_to_add);
                let result = self.visit_children(*node);
                self.state = State::TopLevel;
                ExtensionDeclSyntax::cast_unchecked(result)
            }
            None => node,
        };

        let modifiers = removing_modifiers(result.modifiers(), &[keyword]);
        let extension_keyword = result
            .extension_keyword()
            .with_leading_trivia(access_modifier.leading_trivia());
        with_children(
            *result,
            &[
                (ExtensionDeclSyntax::MODIFIERS, Some(modifiers.syntax())),
                (
                    ExtensionDeclSyntax::EXTENSION_KEYWORD,
                    Some(extension_keyword),
                ),
            ],
        )
    }

    fn applying_access_modifier_if_none(
        &self,
        decl: Syntax<'a>,
        modifiers_index: usize,
        keyword_index: usize,
    ) -> Syntax<'a> {
        let State::InsideExtension(access_keyword) = self.state else {
            return decl;
        };
        let (Some(modifiers), Some(decl_keyword)) = (
            decl.child_as::<DeclModifierListSyntax<'a>>(modifiers_index),
            decl.child_as::<TokenSyntax<'a>>(keyword_index),
        ) else {
            return decl;
        };
        if names_its_access(modifiers) {
            return decl;
        }

        let mut new_modifiers: Vec<_> = modifiers.iter().collect();
        let Some(first_modifier) = new_modifiers.first_mut() else {
            let modifier = self.access_modifier(access_keyword, decl_keyword.leading_trivia());
            let modifiers = modifiers.with_elements(&[modifier]);
            return with_children(
                decl,
                &[
                    (modifiers_index, Some(modifiers.syntax())),
                    (keyword_index, Some(decl_keyword.with_leading_trivia(&[]))),
                ],
            );
        };
        let modifier = self.access_modifier(access_keyword, first_modifier.leading_trivia());
        *first_modifier =
            DeclModifierSyntax::cast_unchecked(first_modifier.with_leading_trivia(&[]));
        new_modifiers.insert(0, modifier);
        let modifiers = modifiers.with_elements(&new_modifiers);
        decl.with(modifiers_index, Some(modifiers.syntax()))
    }

    fn access_modifier(
        &self,
        keyword: Keyword,
        leading_trivia: Trivia<'a>,
    ) -> DeclModifierSyntax<'a> {
        let arena = self.context.arena;
        let trailing_trivia = arena.slice(&[TriviaPiece::Spaces(1)]);
        let name = arena.keyword(keyword, leading_trivia, trailing_trivia);
        arena.node(SyntaxKind::DeclModifier, &[Some(name.raw()), None])
    }
}

fn names_its_access(modifiers: DeclModifierListSyntax<'_>) -> bool {
    modifiers.iter().any(|modifier| {
        modifier.detail().is_none()
            && matches!(
                modifier.name().keyword(),
                Some(
                    Keyword::Open
                        | Keyword::Public
                        | Keyword::Package
                        | Keyword::Internal
                        | Keyword::Fileprivate
                        | Keyword::Private
                )
            )
    })
}

const fn modifiers_and_keyword(kind: SyntaxKind) -> Option<(usize, usize)> {
    match kind {
        SyntaxKind::ActorDecl => Some((ActorDeclSyntax::MODIFIERS, ActorDeclSyntax::ACTOR_KEYWORD)),
        SyntaxKind::ClassDecl => Some((ClassDeclSyntax::MODIFIERS, ClassDeclSyntax::CLASS_KEYWORD)),
        SyntaxKind::EnumDecl => Some((EnumDeclSyntax::MODIFIERS, EnumDeclSyntax::ENUM_KEYWORD)),
        SyntaxKind::FunctionDecl => Some((
            FunctionDeclSyntax::MODIFIERS,
            FunctionDeclSyntax::FUNC_KEYWORD,
        )),
        SyntaxKind::InitializerDecl => Some((
            InitializerDeclSyntax::MODIFIERS,
            InitializerDeclSyntax::INIT_KEYWORD,
        )),
        SyntaxKind::StructDecl => Some((
            StructDeclSyntax::MODIFIERS,
            StructDeclSyntax::STRUCT_KEYWORD,
        )),
        SyntaxKind::SubscriptDecl => Some((
            SubscriptDeclSyntax::MODIFIERS,
            SubscriptDeclSyntax::SUBSCRIPT_KEYWORD,
        )),
        SyntaxKind::TypeAliasDecl => Some((
            TypeAliasDeclSyntax::MODIFIERS,
            TypeAliasDeclSyntax::TYPEALIAS_KEYWORD,
        )),
        SyntaxKind::VariableDecl => Some((
            VariableDeclSyntax::MODIFIERS,
            VariableDeclSyntax::BINDING_SPECIFIER,
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::NoAccessLevelOnExtensionDeclaration;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    #[test]
    fn extension_declaration_access_level() {
        assert_formatting(
            NoAccessLevelOnExtensionDeclaration::NAME,
            r#"
        public extension Foo {
          var x: Bool
          // Comment 1
          internal var y: Bool
          // Comment 2
          static var z: Bool
          // Comment 3
          static func someFunc() {}
          init() {}
          subscript(index: Int) -> Element {}
          class SomeClass {}
          struct SomeStruct {}
          enum SomeEnum {}
          typealias Foo = Bar
        }
        "#,
            r#"
        extension Foo {
          public var x: Bool
          // Comment 1
          internal var y: Bool
          // Comment 2
          public static var z: Bool
          // Comment 3
          public static func someFunc() {}
          public init() {}
          public subscript(index: Int) -> Element {}
          public class SomeClass {}
          public struct SomeStruct {}
          public enum SomeEnum {}
          public typealias Foo = Bar
        }
        "#,
        );
    }

    #[test]
    fn remove_redundant_internal() {
        assert_formatting(
            NoAccessLevelOnExtensionDeclaration::NAME,
            r#"
        internal extension Bar {
          var a: Int
          var b: Int
        }
        "#,
            r#"
        extension Bar {
          var a: Int
          var b: Int
        }
        "#,
        );
    }

    #[test]
    fn preserves_comment_on_removed_modifier() {
        assert_formatting(
            NoAccessLevelOnExtensionDeclaration::NAME,
            r#"
        /// This doc comment should stick around.
        public extension Foo {
          func f() {}
          // This should not change.
          func g() {}
        }

        /// So should this one.
        internal extension Foo {
          func f() {}
          // This should not change.
          func g() {}
        }
        "#,
            r#"
        /// This doc comment should stick around.
        extension Foo {
          public func f() {}
          // This should not change.
          public func g() {}
        }

        /// So should this one.
        extension Foo {
          func f() {}
          // This should not change.
          func g() {}
        }
        "#,
        );
    }

    #[test]
    fn package_access_level() {
        assert_formatting(
            NoAccessLevelOnExtensionDeclaration::NAME,
            r#"
        package extension Foo {
          func f() {}
        }
        "#,
            r#"
        extension Foo {
          package func f() {}
        }
        "#,
        );
    }

    #[test]
    fn a_member_that_only_limits_its_setter_gets_the_access_level() {
        assert_formatting(
            NoAccessLevelOnExtensionDeclaration::NAME,
            r#"
        public extension Foo {
          private(set) var x: Int { get { 1 } set {} }
          static internal(set) var y: Int { get { 1 } set {} }
          public private(set) var z: Int { get { 1 } set {} }
          open class Inner {}
        }
        "#,
            r#"
        extension Foo {
          public private(set) var x: Int { get { 1 } set {} }
          public static internal(set) var y: Int { get { 1 } set {} }
          public private(set) var z: Int { get { 1 } set {} }
          open class Inner {}
        }
        "#,
        );
    }

    #[test]
    fn private_is_effectively_fileprivate() {
        assert_formatting(
            NoAccessLevelOnExtensionDeclaration::NAME,
            r#"
        private extension Foo {
          func f() {}
        }
        "#,
            r#"
        extension Foo {
          fileprivate func f() {}
        }
        "#,
        );
    }

    #[test]
    fn extension_with_annotation() {
        assert_formatting(
            NoAccessLevelOnExtensionDeclaration::NAME,
            r#"
        /// This extension has a comment.
        @objc public extension Foo {
        }
        "#,
            r#"
        /// This extension has a comment.
        @objc extension Foo {
        }
        "#,
        );
    }

    #[test]
    fn preserves_inline_annotations_before_added_access_level_modifiers() {
        assert_formatting(
            NoAccessLevelOnExtensionDeclaration::NAME,
            r#"
        /// This extension has a comment.
        public extension Foo {
          /// This property has a doc comment.
          @objc var x: Bool { get { return true }}
          // This property has a developer comment.
          @objc static var z: Bool { get { return false }}
          /// This static function has a doc comment.
          @objc static func someStaticFunc() {}
          @objc init(with foo: Foo) {}
          @objc func someOtherFunc() {}
          @objc class SomeClass : NSObject {}
          @objc typealias SomeType = SomeOtherType
          @objc enum SomeEnum : Int {
            case SomeInt = 32
          }
        }
        "#,
            r#"
        /// This extension has a comment.
        extension Foo {
          /// This property has a doc comment.
          @objc public var x: Bool { get { return true }}
          // This property has a developer comment.
          @objc public static var z: Bool { get { return false }}
          /// This static function has a doc comment.
          @objc public static func someStaticFunc() {}
          @objc public init(with foo: Foo) {}
          @objc public func someOtherFunc() {}
          @objc public class SomeClass : NSObject {}
          @objc public typealias SomeType = SomeOtherType
          @objc public enum SomeEnum : Int {
            case SomeInt = 32
          }
        }
        "#,
        );
    }

    #[test]
    fn preserves_multi_line_annotations_before_added_access_level_modifiers() {
        assert_formatting(
            NoAccessLevelOnExtensionDeclaration::NAME,
            r#"
        /// This extension has a comment.
        public extension Foo {
          /// This property has a doc comment.
          @available(iOS 13, *)
          var x: Bool { get { return true }}
          // This property has a developer comment.
          @available(iOS 13, *)
          static var z: Bool { get { return false }}
          // This static function has a developer comment.
          @objc(someStaticFunction)
          static func someStaticFunc() {}
          @objc(initWithFoo:)
          init(with foo: Foo) {}
          @objc
          func someOtherFunc() {}
          @objc
          class SomeClass : NSObject {}
          @available(iOS 13, *)
          typealias SomeType = SomeOtherType
          @objc
          enum SomeEnum : Int {
            case SomeInt = 32
          }

          // This is a doc comment for a multi-argument method.
          @objc(
            doSomethingThatIsVeryComplicatedWithThisFoo:
            forGoodMeasureUsingThisBar:
            andApplyingThisBaz:
          )
          public func doSomething(_ foo : Foo, bar : Bar, baz : Baz) {}
        }
        "#,
            r#"
        /// This extension has a comment.
        extension Foo {
          /// This property has a doc comment.
          @available(iOS 13, *)
          public var x: Bool { get { return true }}
          // This property has a developer comment.
          @available(iOS 13, *)
          public static var z: Bool { get { return false }}
          // This static function has a developer comment.
          @objc(someStaticFunction)
          public static func someStaticFunc() {}
          @objc(initWithFoo:)
          public init(with foo: Foo) {}
          @objc
          public func someOtherFunc() {}
          @objc
          public class SomeClass : NSObject {}
          @available(iOS 13, *)
          public typealias SomeType = SomeOtherType
          @objc
          public enum SomeEnum : Int {
            case SomeInt = 32
          }

          // This is a doc comment for a multi-argument method.
          @objc(
            doSomethingThatIsVeryComplicatedWithThisFoo:
            forGoodMeasureUsingThisBar:
            andApplyingThisBaz:
          )
          public func doSomething(_ foo : Foo, bar : Bar, baz : Baz) {}
        }
        "#,
        );
    }

    #[test]
    fn if_config_members() {
        assert_formatting(
            NoAccessLevelOnExtensionDeclaration::NAME,
            r#"
        public extension Foo {
          #if os(macOS)
            var x: Bool
          #else
            var y: String
          #endif
        }
        "#,
            r#"
        extension Foo {
          #if os(macOS)
            public var x: Bool
          #else
            public var y: String
          #endif
        }
        "#,
        );
    }

    #[test]
    fn nested_extensions_are_ignored() {
        assert_formatting(
            NoAccessLevelOnExtensionDeclaration::NAME,
            r#"
        public extension Foo {
          var x: Bool
          extension Bar {
            var y: String
          }
          private extension Baz {
            var y: String
          }
          var z: Float
        }
        "#,
            r#"
        extension Foo {
          public var x: Bool
          extension Bar {
            var y: String
          }
          private extension Baz {
            var y: String
          }
          public var z: Float
        }
        "#,
        );
    }
}
