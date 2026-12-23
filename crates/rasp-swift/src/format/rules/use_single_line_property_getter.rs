use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::{
    all_following_trivia, all_preceding_trivia, has_any_comments, joined,
    trimming_superfluous_newlines,
};
use crate::syntax::{
    AccessorBlockSyntax, AccessorDeclListSyntax, AccessorDeclSyntax, CodeBlockItemListSyntax,
    Keyword, Kinds, PatternBindingSyntax, Syntax, SyntaxCollection, SyntaxKind, SyntaxNode,
    SyntaxRewriter, TriviaPiece,
};

#[derive(Debug)]
pub struct UseSingleLinePropertyGetter<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for UseSingleLinePropertyGetter<'a> {
    const NAME: &'static str = "UseSingleLinePropertyGetter";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::PatternBinding]);
    const PROMISE: Promise = Promise::SameWordsBut(&["get", "{", "}"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some(binding) = node.as_::<PatternBindingSyntax<'a>>() else {
            return self.visit_children(node);
        };
        let Some(accessor_block) = binding.accessor_block() else {
            return node;
        };
        match single_getter(accessor_block) {
            Some((getter, statements)) => node.with(
                PatternBindingSyntax::ACCESSOR_BLOCK,
                Some(moving_statements(accessor_block, getter, statements)),
            ),
            None => node,
        }
    }
}

fn single_getter(
    accessor_block: AccessorBlockSyntax<'_>,
) -> Option<(AccessorDeclSyntax<'_>, CodeBlockItemListSyntax<'_>)> {
    let accessor = accessor_block
        .accessors()
        .as_::<AccessorDeclListSyntax<'_>>()?
        .only()?;
    let statements = accessor.body()?.statements();
    (accessor.accessor_specifier().is_keyword(Keyword::Get)
        && accessor.attributes().is_empty()
        && accessor.modifiers().is_empty()
        && accessor.effect_specifiers().is_none())
    .then_some((accessor, statements))
}

fn moving_statements<'a>(
    accessor_block: AccessorBlockSyntax<'a>,
    getter: AccessorDeclSyntax<'a>,
    statements: CodeBlockItemListSyntax<'a>,
) -> Syntax<'a> {
    let arena = accessor_block.arena();
    let accessors = accessor_block.accessors();
    let specifier_trivia = getter.accessor_specifier().trailing_trivia();
    let mut before = all_preceding_trivia(accessors);
    if has_any_comments(specifier_trivia) {
        before = joined(arena, before, specifier_trivia);
        before = joined(arena, before, &[TriviaPiece::Newlines(1)]);
    }
    before = joined(arena, before, all_preceding_trivia(statements.syntax()));
    let (before, _) = trimming_superfluous_newlines(arena, before, false);
    let after = joined(
        arena,
        all_following_trivia(statements.syntax()),
        all_following_trivia(accessors),
    );
    let (after, _) = trimming_superfluous_newlines(arena, after, true);
    let left_brace = accessor_block.left_brace().with_trailing_trivia(before);
    let statements = statements.trimmed().with_trailing_trivia(after);
    let right_brace = accessor_block.right_brace().with_leading_trivia(&[]);
    accessor_block
        .with(AccessorBlockSyntax::LEFT_BRACE, Some(left_brace))
        .with(AccessorBlockSyntax::ACCESSORS, Some(statements))
        .with(AccessorBlockSyntax::RIGHT_BRACE, Some(right_brace))
}

#[cfg(test)]
mod tests {
    use super::UseSingleLinePropertyGetter;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_exact_formatting;

    const RULE: &str = UseSingleLinePropertyGetter::NAME;

    #[test]
    fn multi_line_property_getter() {
        assert_exact_formatting(
            RULE,
            r#"var g: Int { return 4 }
var h: Int {
  get {
      return 4
  }
}
var i: Int {
  get { return 0 }
  set { print("no set, only get") }
}
var j: Int {
  mutating get { return 0 }
}
var k: Int {
  get async {
    return 4
  }
}
var l: Int {
  get throws {
    return 4
  }
}
var m: Int {
  get async throws {
    return 4
  }
}"#,
            r#"var g: Int { return 4 }
var h: Int {
      return 4
}
var i: Int {
  get { return 0 }
  set { print("no set, only get") }
}
var j: Int {
  mutating get { return 0 }
}
var k: Int {
  get async {
    return 4
  }
}
var l: Int {
  get throws {
    return 4
  }
}
var m: Int {
  get async throws {
    return 4
  }
}"#,
        );
    }

    #[test]
    fn single_line_getter_with_inline_comments() {
        assert_exact_formatting(
            RULE,
            "var x: Int {
  // A comment
  get { 1 }
}
var y: Int {
  get { 1 } // A comment
}
var z: Int {
  get { 1 }
  // A comment
}",
            "var x: Int {
  // A comment
   1\x20
}
var y: Int {
   1  // A comment
}
var z: Int {
   1\x20
  // A comment
}",
        );
    }

    #[test]
    fn multi_line_getter_with_comments_inside_body() {
        assert_exact_formatting(
            RULE,
            "var x: Int {
  get {
    // A comment
    1
  }
}
var x: Int {
  get {
    1 // A comment
  }
}
var x: Int {
  get {
    1
    // A comment
  }
}",
            "var x: Int {
    // A comment
    1
}
var x: Int {
    1 // A comment
}
var x: Int {
    1
    // A comment
}",
        );
    }

    #[test]
    fn getter_with_comments_after_get_keyword() {
        assert_exact_formatting(
            RULE,
            "var x: Int {
  get // hello
  { 1 }
}

var x: Int {
  get /* hello */ { 1 }
}",
            "var x: Int {
   // hello
 1\x20
}

var x: Int {
   /* hello */\x20
 1\x20
}",
        );
    }

    #[test]
    fn getter_with_comments_around_braces_and_body() {
        assert_exact_formatting(
            RULE,
            "var x: Int { // A comment
  // B comment
  get /* C comment */ { // D comment
    // E comment
    1 // F comment
    // G comment
  } // H comment
  // I comment
}",
            "var x: Int { // A comment
  // B comment
   /* C comment */\x20
 // D comment
    // E comment
    1 // F comment
    // G comment
   // H comment
  // I comment
}",
        );
    }

    #[test]
    fn getter_with_attributed_accessor_should_be_preserved() {
        assert_exact_formatting(
            RULE,
            "struct Foo {
  var value: Int {
    @_lifetime(borrow self)
    get {
      return 1
    }
  }
}",
            "struct Foo {
  var value: Int {
    @_lifetime(borrow self)
    get {
      return 1
    }
  }
}",
        );
    }
}
