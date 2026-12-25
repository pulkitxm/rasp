use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::{
    contains_newlines, has_line_comment, with_layout, without_leading_spaces,
};
use crate::syntax::{
    CodeBlockItemSyntax, DoStmtSyntax, Kinds, MemberBlockItemSyntax, Syntax, SyntaxKind,
    SyntaxNode, SyntaxRewriter, TokenKind, TokenSyntax, TriviaPiece, WhileStmtSyntax,
};

pub struct DoNotUseSemicolons<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for DoNotUseSemicolons<'a> {
    const NAME: &'static str = "DoNotUseSemicolons";
    const CHANGES: Kinds = Kinds::SEMICOLON;
    const PROMISE: Promise = Promise::SameWordsBut(&[";"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        match node.kind() {
            SyntaxKind::CodeBlockItemList | SyntaxKind::MemberBlockItemList => {
                self.node_by_removing_semicolons(node)
            }
            _ => self.visit_children(node),
        }
    }
}

impl<'a> DoNotUseSemicolons<'a> {
    fn node_by_removing_semicolons(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let items: Vec<_> = node.children().collect();
        let mut new_items = node.raw().children().to_vec();
        let mut pending_trivia: Vec<TriviaPiece<'a>> = Vec::new();

        for (index, item) in items.iter().enumerate() {
            let mut new_item = self.visit(*item);
            if !pending_trivia.is_empty() {
                pending_trivia.extend_from_slice(new_item.leading_trivia());
                new_item = new_item.with_leading_trivia(&pending_trivia);
                pending_trivia.clear();
            }

            if let Some(semicolon) = semicolon(*item)
                && !separates_do_from_while(*item, items.get(index + 1).copied())
            {
                let has_next_statement = has_next_statement(semicolon);
                if has_next_statement {
                    pending_trivia.push(TriviaPiece::Newlines(1));
                }
                let trailing_trivia = new_item.trailing_trivia();
                new_item = without_semicolon(new_item);
                if has_line_comment(trailing_trivia) || !has_next_statement {
                    new_item = new_item.with_trailing_trivia(trailing_trivia);
                } else {
                    pending_trivia.extend_from_slice(without_leading_spaces(trailing_trivia));
                }
            }
            node.arena()
                .set_child(&mut new_items, index, Some(new_item.raw()));
        }

        with_layout(node, &new_items)
    }
}

const fn semicolon_index(item: Syntax<'_>) -> usize {
    match item.kind() {
        SyntaxKind::CodeBlockItem => CodeBlockItemSyntax::SEMICOLON,
        _ => MemberBlockItemSyntax::SEMICOLON,
    }
}

fn semicolon(item: Syntax<'_>) -> Option<TokenSyntax<'_>> {
    item.child_as(semicolon_index(item))
}

fn without_semicolon(item: Syntax<'_>) -> Syntax<'_> {
    item.with(semicolon_index(item), None)
}

fn separates_do_from_while<'a>(item: Syntax<'a>, next: Option<Syntax<'a>>) -> bool {
    next.is_some_and(|next| {
        is_code_block_item::<DoStmtSyntax<'a>>(item)
            && is_code_block_item::<WhileStmtSyntax<'a>>(next)
    })
}

fn is_code_block_item<'a, T: SyntaxNode<'a>>(node: Syntax<'a>) -> bool {
    node.as_::<CodeBlockItemSyntax<'a>>()
        .is_some_and(|item| item.item().is::<T>())
}

fn has_next_statement(semicolon: TokenSyntax<'_>) -> bool {
    semicolon.next_token().is_some_and(|next| {
        !matches!(
            next.token_kind(),
            TokenKind::RightBrace | TokenKind::EndOfFile
        ) && !contains_newlines(next.leading_trivia())
    })
}

#[cfg(test)]
mod tests {
    use super::DoNotUseSemicolons;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    #[test]
    fn semicolon_use() {
        assert_formatting(
            DoNotUseSemicolons::NAME,
            r#"
        print("hello"); print("goodbye");
        print("3")
        "#,
            r#"
        print("hello")
        print("goodbye")
        print("3")
        "#,
        );
    }

    #[test]
    fn semicolons_in_nested_statements() {
        assert_formatting(
            DoNotUseSemicolons::NAME,
            r#"
        guard let someVar = Optional(items.filter ({ a in foo(a); return true; })) else {
          items.forEach { a in foo(a); }; return;
        }
        "#,
            r#"
        guard let someVar = Optional(items.filter ({ a in foo(a)
        return true })) else {
          items.forEach { a in foo(a) }
        return
        }
        "#,
        );
    }

    #[test]
    fn semicolons_in_member_lists() {
        assert_formatting(
            DoNotUseSemicolons::NAME,
            r#"
        struct Foo {
          func foo() {
            code()
          };

          let someVar = 5;let someOtherVar = 6;
        }
        "#,
            r#"
        struct Foo {
          func foo() {
            code()
          }

          let someVar = 5
        let someOtherVar = 6
        }
        "#,
        );
    }

    #[test]
    fn newlines_after_semicolons() {
        assert_formatting(
            DoNotUseSemicolons::NAME,
            r#"
        print("hello");
        /// This is a doc comment for printing "goodbye".
        print("goodbye");

        /// This is a doc comment for printing "3".
        print("3");

        print("4"); /** Inline comment. */ print("5");

        print("6");  // This is an important statement.
        print("7");
        "#,
            r#"
        print("hello")
        /// This is a doc comment for printing "goodbye".
        print("goodbye")

        /// This is a doc comment for printing "3".
        print("3")

        print("4")
        /** Inline comment. */ print("5")

        print("6")  // This is an important statement.
        print("7")
        "#,
        );
    }

    #[test]
    fn block_comment_at_end_of_block() {
        assert_formatting(
            DoNotUseSemicolons::NAME,
            r#"
        print("hello"); /* block comment */
        "#,
            r#"
        print("hello") /* block comment */
        "#,
        );
        assert_formatting(
            DoNotUseSemicolons::NAME,
            r#"
        if x {
          print("hello"); /* block comment */
        }
        "#,
            r#"
        if x {
          print("hello") /* block comment */
        }
        "#,
        );
    }

    #[test]
    fn block_comment_after_semicolon_preceding_other_statement() {
        assert_formatting(
            DoNotUseSemicolons::NAME,
            r#"
        print("hello"); /* block comment */ print("world")
        "#,
            r#"
        print("hello")
        /* block comment */ print("world")
        "#,
        );
        assert_formatting(
            DoNotUseSemicolons::NAME,
            r#"
        if x {
          print("hello"); /* block comment */
        }
        "#,
            r#"
        if x {
          print("hello") /* block comment */
        }
        "#,
        );
    }

    #[test]
    fn semicolons_separating_do_while() {
        assert_formatting(
            DoNotUseSemicolons::NAME,
            r#"
        do { f() };
        while someCondition { g() }

        do {
          f()
        };

        // Comment and whitespace separating blocks.
        while someCondition {
          g()
        }

        do { f() };
        for _ in 0..<10 { g() }
        "#,
            r#"
        do { f() };
        while someCondition { g() }

        do {
          f()
        };

        // Comment and whitespace separating blocks.
        while someCondition {
          g()
        }

        do { f() }
        for _ in 0..<10 { g() }
        "#,
        );
    }
}
