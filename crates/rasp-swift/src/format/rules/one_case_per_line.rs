use super::{FormatRule, Promise};
use crate::arena::Arena;
use crate::format::context::Context;
use crate::format::convenience::without_comments;
use crate::syntax::{
    EnumCaseDeclSyntax, EnumCaseElementSyntax, EnumDeclSyntax, Kinds, MemberBlockItemSyntax,
    MemberBlockSyntax, Raw, Syntax, SyntaxCollection, SyntaxKind, SyntaxNode, SyntaxRewriter,
    TriviaPiece,
};

#[derive(Debug)]
pub struct OneCasePerLine<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for OneCasePerLine<'a> {
    const NAME: &'static str = "OneCasePerLine";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::EnumDecl]);
    const PROMISE: Promise = Promise::CopiedWords(&[","]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some(enum_decl) = node.as_::<EnumDeclSyntax<'a>>() else {
            return self.visit_children(node);
        };
        let member_block = enum_decl.member_block();
        let mut new_members: Vec<Option<Raw<'a>>> = Vec::new();
        for member in member_block.members().iter() {
            match member.decl().as_::<EnumCaseDeclSyntax<'a>>() {
                Some(case_decl) if case_decl.elements().len() > 1 => {
                    append_split_cases(member, case_decl, &mut new_members);
                }
                _ => new_members.push(Some(member.raw())),
            }
        }
        let members = collection(
            self.context.arena,
            SyntaxKind::MemberBlockItemList,
            &new_members,
        );
        let member_block = member_block.with(MemberBlockSyntax::MEMBERS, Some(members));
        node.with(EnumDeclSyntax::MEMBER_BLOCK, Some(member_block))
    }
}

fn collection<'a>(arena: &'a Arena, kind: SyntaxKind, elements: &[Option<Raw<'a>>]) -> Syntax<'a> {
    arena.root(arena.raw_layout(kind, elements))
}

fn append_split_cases<'a>(
    member: MemberBlockItemSyntax<'a>,
    case_decl: EnumCaseDeclSyntax<'a>,
    new_members: &mut Vec<Option<Raw<'a>>>,
) {
    let mut append = |decl: Syntax<'a>| {
        let new_member = member.with(MemberBlockItemSyntax::DECL, Some(decl));
        new_members.push(Some(new_member.raw()));
    };
    let mut collector = CaseElementCollector::new(case_decl);
    for element in case_decl.elements().iter() {
        if element.parameter_clause().is_some() || element.raw_value().is_some() {
            if let Some(collected) = collector.make_case_decl_and_reset() {
                append(collected);
            }
            append(collector.make_case_decl_from_basis(&[Some(without_comma(element))]));
        } else {
            collector.elements.push(element);
        }
    }
    if let Some(collected) = collector.make_case_decl_and_reset() {
        append(collected);
    }
}

fn without_comma(element: EnumCaseElementSyntax<'_>) -> Raw<'_> {
    element
        .with(EnumCaseElementSyntax::TRAILING_COMMA, None)
        .raw()
}

struct CaseElementCollector<'a> {
    basis: Syntax<'a>,
    elements: Vec<EnumCaseElementSyntax<'a>>,
    should_keep_leading_trivia: bool,
}

impl<'a> CaseElementCollector<'a> {
    fn new(basis: EnumCaseDeclSyntax<'a>) -> Self {
        Self {
            basis: basis.syntax(),
            elements: Vec::new(),
            should_keep_leading_trivia: true,
        }
    }

    fn make_case_decl_and_reset(&mut self) -> Option<Syntax<'a>> {
        let elements = std::mem::take(&mut self.elements);
        let (last, initial) = elements.split_last()?;
        let mut raws: Vec<_> = initial.iter().map(|element| Some(element.raw())).collect();
        raws.push(Some(without_comma(*last)));
        Some(self.make_case_decl_from_basis(&raws))
    }

    fn make_case_decl_from_basis(&mut self, elements: &[Option<Raw<'a>>]) -> Syntax<'a> {
        let elements = collection(
            self.basis.arena(),
            SyntaxKind::EnumCaseElementList,
            elements,
        );
        let case_decl = self
            .basis
            .with(EnumCaseDeclSyntax::ELEMENTS, Some(elements));
        if self.should_keep_leading_trivia {
            self.should_keep_leading_trivia = false;
            let copied = without_comments(self.basis);
            self.basis = copied.with_leading_trivia(&[TriviaPiece::Newlines(1)]);
        }
        case_decl
    }
}

#[cfg(test)]
mod tests {
    use super::OneCasePerLine;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_exact_formatting;

    const RULE: &str = OneCasePerLine::NAME;

    #[test]
    fn invalid_cases_on_line() {
        assert_exact_formatting(
            RULE,
            r#"public enum Token {
  case arrow
  case comma, identifier(String), semicolon, stringSegment(String)
  case period
  case ifKeyword(String), forKeyword(String)
  indirect case guardKeyword, elseKeyword, contextualKeyword(String)
  var x: Bool
  case leftParen, rightParen = ")", leftBrace, rightBrace = "}"
}"#,
            r#"public enum Token {
  case arrow
  case comma
case identifier(String)
case semicolon
case stringSegment(String)
  case period
  case ifKeyword(String)
case forKeyword(String)
  indirect case guardKeyword, elseKeyword
indirect case contextualKeyword(String)
  var x: Bool
  case leftParen
case rightParen = ")"
case leftBrace
case rightBrace = "}"
}"#,
        );
    }

    #[test]
    fn element_order_is_preserved() {
        assert_exact_formatting(
            RULE,
            "enum Foo: Int {
  case a = 0, b, c, d
}",
            "enum Foo: Int {
  case a = 0
case b, c, d
}",
        );
    }

    #[test]
    fn comments_are_not_repeated() {
        assert_exact_formatting(
            RULE,
            "enum Foo: Int {
  /// This should only be above `a`.
  case a = 0, b, c, d
  // This should only be above `e`.
  case e, f = 100
}",
            "enum Foo: Int {
  /// This should only be above `a`.
  case a = 0
case b, c, d
  // This should only be above `e`.
  case e
case f = 100
}",
        );
    }

    #[test]
    fn comments_between_the_words_are_not_repeated() {
        assert_exact_formatting(
            RULE,
            "enum Foo: Int {
  case /* sides */ a, b = 2
  @x /* why */ indirect /* so */ case c, d(A)
  case // sides
    e, f = 100
  @available(iOS /* old */ 13, *)// when
  case g(A), h
}",
            "enum Foo: Int {
  case /* sides */ a
case  b = 2
  @x /* why */ indirect /* so */ case c
@x  indirect  case d(A)
  case // sides
    e
case f = 100
  @available(iOS /* old */ 13, *)// when
  case g(A)
@available(iOS  13, *)
  case h
}",
        );
    }

    #[test]
    fn attributes_are_propagated() {
        assert_exact_formatting(
            RULE,
            "enum Foo {
  @someAttr case a(String), b, c, d
  case e, f(Int)
  @anotherAttr case g, h(Float)
}",
            "enum Foo {
  @someAttr case a(String)
@someAttr case b, c, d
  case e
case f(Int)
  @anotherAttr case g
@anotherAttr case h(Float)
}",
        );
    }
}
