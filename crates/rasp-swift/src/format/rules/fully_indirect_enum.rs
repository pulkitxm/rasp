use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::{contains_modifier, removing_modifiers, with_children};
use crate::syntax::{
    DeclModifierSyntax, EnumCaseDeclSyntax, EnumDeclSyntax, Keyword, Kinds,
    MemberBlockItemListSyntax, MemberBlockItemSyntax, MemberBlockSyntax, Syntax, SyntaxCollection,
    SyntaxKind, SyntaxNode, SyntaxRewriter, TokenKind, Trivia, TriviaPiece,
};

pub struct FullyIndirectEnum<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for FullyIndirectEnum<'a> {
    const NAME: &'static str = "FullyIndirectEnum";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::EnumDecl]);
    const PROMISE: Promise = Promise::SameWordsBut(&["indirect"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        match node.as_::<EnumDeclSyntax<'a>>() {
            Some(node) => self.visit_enum_decl(node),
            None => self.visit_children(node),
        }
    }
}

impl<'a> FullyIndirectEnum<'a> {
    fn visit_enum_decl(&self, node: EnumDeclSyntax<'a>) -> Syntax<'a> {
        let member_block = node.member_block();
        let members = member_block.members();
        if contains_modifier(node.modifiers(), &[Keyword::Indirect])
            || !are_all_cases_indirect(members)
        {
            return *node;
        }

        let new_members: Vec<_> = members.iter().map(member_without_indirect).collect();
        let new_members = members.with_elements(&new_members);
        let new_member_block =
            member_block.with(MemberBlockSyntax::MEMBERS, Some(new_members.syntax()));

        let enum_keyword = node.enum_keyword();
        let (leading_trivia, new_keyword) = if node.first_token() == Some(enum_keyword) {
            (
                enum_keyword.leading_trivia(),
                enum_keyword.with_leading_trivia(&[]),
            )
        } else {
            (&[] as Trivia<'a>, *enum_keyword)
        };
        let mut new_modifiers: Vec<_> = node.modifiers().iter().collect();
        new_modifiers.push(self.indirect_modifier(leading_trivia));
        let new_modifiers = node.modifiers().with_elements(&new_modifiers);

        with_children(
            *node,
            &[
                (EnumDeclSyntax::MODIFIERS, Some(new_modifiers.syntax())),
                (EnumDeclSyntax::ENUM_KEYWORD, Some(new_keyword)),
                (EnumDeclSyntax::MEMBER_BLOCK, Some(new_member_block)),
            ],
        )
    }

    fn indirect_modifier(&self, leading_trivia: Trivia<'a>) -> DeclModifierSyntax<'a> {
        let arena = self.context.arena;
        let trailing_trivia = arena.slice(&[TriviaPiece::Spaces(1)]);
        let name = arena.token(
            TokenKind::Identifier,
            "indirect",
            leading_trivia,
            trailing_trivia,
        );
        arena.node(SyntaxKind::DeclModifier, &[Some(name.raw()), None])
    }
}

fn are_all_cases_indirect(members: MemberBlockItemListSyntax<'_>) -> bool {
    let mut cases = members
        .iter()
        .filter_map(|member| member.decl().as_::<EnumCaseDeclSyntax<'_>>())
        .peekable();
    cases.peek().is_some()
        && cases.all(|case| {
            case.modifiers()
                .iter()
                .any(|modifier| modifier.name().text() == "indirect")
        })
}

fn member_without_indirect(member: MemberBlockItemSyntax<'_>) -> MemberBlockItemSyntax<'_> {
    let Some(case) = member.decl().as_::<EnumCaseDeclSyntax<'_>>() else {
        return member;
    };
    let modifiers = case.modifiers();
    let Some(first_modifier) = modifiers
        .first()
        .filter(|_| contains_modifier(modifiers, &[Keyword::Indirect]))
    else {
        return member;
    };
    let new_modifiers = removing_modifiers(modifiers, &[Keyword::Indirect]);
    let new_case = case.with(EnumCaseDeclSyntax::MODIFIERS, Some(new_modifiers.syntax()));
    let new_case = rearrange_leading_trivia(
        first_modifier.leading_trivia(),
        EnumCaseDeclSyntax::cast_unchecked(new_case),
    );
    MemberBlockItemSyntax::cast_unchecked(member.with(MemberBlockItemSyntax::DECL, Some(new_case)))
}

fn rearrange_leading_trivia<'a>(
    leading_trivia: Trivia<'a>,
    case: EnumCaseDeclSyntax<'a>,
) -> Syntax<'a> {
    let (index, node) = if case.modifiers().is_empty() {
        (EnumCaseDeclSyntax::CASE_KEYWORD, *case.case_keyword())
    } else {
        (EnumCaseDeclSyntax::MODIFIERS, *case.modifiers())
    };
    case.with(index, Some(node.with_leading_trivia(leading_trivia)))
}

#[cfg(test)]
mod tests {
    use super::FullyIndirectEnum;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    #[test]
    fn all_indirect_cases() {
        assert_formatting(
            FullyIndirectEnum::NAME,
            r#"
        // Comment 1
        public enum DependencyGraphNode {
          internal indirect case userDefined(dependencies: [DependencyGraphNode])
          // Comment 2
          indirect case synthesized(dependencies: [DependencyGraphNode])
          indirect case other(dependencies: [DependencyGraphNode])
          var x: Int
        }
        "#,
            r#"
        // Comment 1
        public indirect enum DependencyGraphNode {
          internal case userDefined(dependencies: [DependencyGraphNode])
          // Comment 2
          case synthesized(dependencies: [DependencyGraphNode])
          case other(dependencies: [DependencyGraphNode])
          var x: Int
        }
        "#,
        );
    }

    #[test]
    fn all_indirect_cases_with_attributes() {
        assert_formatting(
            FullyIndirectEnum::NAME,
            r#"
        // Comment 1
        public enum DependencyGraphNode {
          @someAttr internal indirect case userDefined(dependencies: [DependencyGraphNode])
          // Comment 2
          @someAttr indirect case synthesized(dependencies: [DependencyGraphNode])
          @someAttr indirect case other(dependencies: [DependencyGraphNode])
          var x: Int
        }
        "#,
            r#"
        // Comment 1
        public indirect enum DependencyGraphNode {
          @someAttr internal case userDefined(dependencies: [DependencyGraphNode])
          // Comment 2
          @someAttr case synthesized(dependencies: [DependencyGraphNode])
          @someAttr case other(dependencies: [DependencyGraphNode])
          var x: Int
        }
        "#,
        );
    }

    #[test]
    fn not_all_indirect_cases() {
        assert_formatting(
            FullyIndirectEnum::NAME,
            r#"
      public enum CompassPoint {
        case north
        indirect case south
        case east
        case west
      }
      "#,
            r#"
      public enum CompassPoint {
        case north
        indirect case south
        case east
        case west
      }
      "#,
        );
    }

    #[test]
    fn already_indirect_enum() {
        assert_formatting(
            FullyIndirectEnum::NAME,
            r#"
      indirect enum CompassPoint {
        case north
        case south
        case east
        case west
      }
      "#,
            r#"
      indirect enum CompassPoint {
        case north
        case south
        case east
        case west
      }
      "#,
        );
    }

    #[test]
    fn caseless_enum() {
        assert_formatting(
            FullyIndirectEnum::NAME,
            r#"
      public enum Constants {
        public static let foo = 5
        public static let bar = "bar"
      }
      "#,
            r#"
      public enum Constants {
        public static let foo = 5
        public static let bar = "bar"
      }
      "#,
        );
    }
}
