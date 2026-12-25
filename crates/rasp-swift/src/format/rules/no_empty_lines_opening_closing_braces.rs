use super::FormatRule;
use crate::format::context::Context;
use crate::format::convenience::{contains_newlines, trimming_superfluous_newlines, with_children};
use crate::syntax::{
    AccessorBlockSyntax, ClosureExprSyntax, CodeBlockSyntax, Kinds, MemberBlockSyntax,
    PrecedenceGroupDeclSyntax, SwitchExprSyntax, Syntax, SyntaxKind, SyntaxRewriter, TokenKind,
    TokenSyntax, trivia_len,
};

pub struct NoEmptyLinesOpeningClosingBraces<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for NoEmptyLinesOpeningClosingBraces<'a> {
    const NAME: &'static str = "NoEmptyLinesOpeningClosingBraces";
    const CHANGES: Kinds = Kinds::of(&[
        SyntaxKind::AccessorBlock,
        SyntaxKind::CodeBlock,
        SyntaxKind::MemberBlock,
        SyntaxKind::ClosureExpr,
        SyntaxKind::SwitchExpr,
        SyntaxKind::PrecedenceGroupDecl,
    ]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some((collection_index, brace_index)) = collection_and_right_brace(node.kind()) else {
            return self.visit_children(node);
        };
        let (Some(collection), Some(right_brace)) = (
            node.child(collection_index),
            node.child_as::<TokenSyntax<'a>>(brace_index),
        ) else {
            return node;
        };
        with_children(
            node,
            &[
                (
                    collection_index,
                    Some(self.rewritten_collection(collection)),
                ),
                (brace_index, Some(rewritten_token(right_brace))),
            ],
        )
    }
}

impl<'a> NoEmptyLinesOpeningClosingBraces<'a> {
    fn rewritten_collection(&mut self, collection: Syntax<'a>) -> Syntax<'a> {
        let trimmed = trimmed_first_element(collection).map_or(collection, |first| {
            collection.replacing_self(collection.with(0, Some(first)).raw())
        });
        self.visit(trimmed)
    }
}

const fn collection_and_right_brace(kind: SyntaxKind) -> Option<(usize, usize)> {
    match kind {
        SyntaxKind::AccessorBlock => Some((
            AccessorBlockSyntax::ACCESSORS,
            AccessorBlockSyntax::RIGHT_BRACE,
        )),
        SyntaxKind::CodeBlock => Some((CodeBlockSyntax::STATEMENTS, CodeBlockSyntax::RIGHT_BRACE)),
        SyntaxKind::MemberBlock => {
            Some((MemberBlockSyntax::MEMBERS, MemberBlockSyntax::RIGHT_BRACE))
        }
        SyntaxKind::ClosureExpr => Some((
            ClosureExprSyntax::STATEMENTS,
            ClosureExprSyntax::RIGHT_BRACE,
        )),
        SyntaxKind::SwitchExpr => Some((SwitchExprSyntax::CASES, SwitchExprSyntax::RIGHT_BRACE)),
        SyntaxKind::PrecedenceGroupDecl => Some((
            PrecedenceGroupDeclSyntax::ATTRIBUTES,
            PrecedenceGroupDeclSyntax::RIGHT_BRACE,
        )),
        _ => None,
    }
}

fn trimmed_first_element(collection: Syntax<'_>) -> Option<Syntax<'_>> {
    let first = collection.child(0)?;
    let trivia = first.leading_trivia();
    if !contains_newlines(trivia) {
        return None;
    }
    let (trimmed, _) = trimming_superfluous_newlines(collection.arena(), trivia, false);
    (trivia_len(trimmed) != trivia_len(trivia)).then(|| first.with_leading_trivia(trimmed))
}

fn rewritten_token(token: TokenSyntax<'_>) -> Syntax<'_> {
    let trivia = token.leading_trivia();
    let is_right_brace = token.token_kind() == TokenKind::RightBrace;
    let (trimmed, _) = trimming_superfluous_newlines(token.arena(), trivia, is_right_brace);
    if trivia_len(trimmed) == trivia_len(trivia) {
        *token
    } else {
        token.with_leading_trivia(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::NoEmptyLinesOpeningClosingBraces;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    #[test]
    fn no_empty_lines_opening_closing_braces_in_code_block() {
        assert_formatting(
            NoEmptyLinesOpeningClosingBraces::NAME,
            r#"
        func f() {

          //
          return


        }
        "#,
            r#"
        func f() {
          //
          return
        }
        "#,
        );
    }

    #[test]
    fn no_empty_lines_opening_closing_braces_in_member_block() {
        assert_formatting(
            NoEmptyLinesOpeningClosingBraces::NAME,
            r#"
        struct S {

          let x: Int

          let y: Int

        }
        "#,
            r#"
        struct S {
          let x: Int

          let y: Int
        }
        "#,
        );
    }

    #[test]
    fn no_empty_lines_opening_closing_braces_in_accessor_block() {
        assert_formatting(
            NoEmptyLinesOpeningClosingBraces::NAME,
            r#"
        var x: Int {

        //
          return _x

        }

        var y: Int {

          get {

          //
            return _y

          }

          set {

          //
            _x = newValue

          }

        }
        "#,
            r#"
        var x: Int {
        //
          return _x
        }

        var y: Int {
          get {
          //
            return _y
          }

          set {
          //
            _x = newValue
          }
        }
        "#,
        );
    }

    #[test]
    fn no_empty_lines_opening_closing_braces_in_closure_expr() {
        assert_formatting(
            NoEmptyLinesOpeningClosingBraces::NAME,
            r#"
        let closure = {

          //
          return

        }
        "#,
            r#"
        let closure = {
          //
          return
        }
        "#,
        );
    }

    #[test]
    fn no_empty_lines_opening_closing_braces_in_function_beginning_and_ending_with_comment() {
        assert_formatting(
            NoEmptyLinesOpeningClosingBraces::NAME,
            r#"
        func myFunc() {
            // Some comment here

            // Do a thing
            var x = doAThing()

            // Do a thing

            var y = doAThing()

            // Some other comment here
        }
        "#,
            r#"
        func myFunc() {
            // Some comment here

            // Do a thing
            var x = doAThing()

            // Do a thing

            var y = doAThing()

            // Some other comment here
        }
        "#,
        );
    }

    #[test]
    fn no_empty_lines_opening_closing_braces_in_function_with_empty_lines_only() {
        assert_formatting(
            NoEmptyLinesOpeningClosingBraces::NAME,
            r#"
        func myFunc() {





        }
        "#,
            r#"
        func myFunc() {
        }
        "#,
        );
    }
}
