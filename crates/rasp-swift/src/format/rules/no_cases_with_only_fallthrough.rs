use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::{
    all_following_trivia, all_preceding_trivia, is_newlines_piece, without_last_line,
};
use crate::syntax::{
    FallThroughStmtSyntax, Kinds, SwitchCaseItemSyntax, SwitchCaseLabelSyntax, SwitchCaseSyntax,
    Syntax, SyntaxCollection, SyntaxKind, SyntaxNode, SyntaxRewriter, TokenKind, Trivia,
    TriviaPiece, ValueBindingPatternSyntax,
};

pub struct NoCasesWithOnlyFallthrough<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for NoCasesWithOnlyFallthrough<'a> {
    const NAME: &'static str = "NoCasesWithOnlyFallthrough";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::SwitchCaseList]);
    const PROMISE: Promise = Promise::SameWordsBut(&["case", ",", ":", "fallthrough"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        match node.kind() {
            SyntaxKind::SwitchCaseList => self.visit_switch_case_list(node),
            _ => self.visit_children(node),
        }
    }
}

impl<'a> NoCasesWithOnlyFallthrough<'a> {
    fn visit_switch_case_list(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let mut new_children = Vec::with_capacity(node.raw().children().len());
        let mut fallthrough_only_cases = Vec::new();

        for element in node.children() {
            let Some(switch_case) = element.as_::<SwitchCaseSyntax<'a>>() else {
                self.flush_violations(&mut fallthrough_only_cases, &mut new_children);
                new_children.push(self.visit(element));
                continue;
            };
            if is_mergeable_fallthrough_only(switch_case) {
                fallthrough_only_cases.push(switch_case);
                continue;
            }
            if fallthrough_only_cases.is_empty() {
                new_children.push(self.visit_children(element));
                continue;
            }
            if can_merge_with_previous_cases(switch_case) {
                let new_switch_case = self.visit_children(element);
                fallthrough_only_cases.push(SwitchCaseSyntax::cast_unchecked(new_switch_case));
                self.merge_violations(&mut fallthrough_only_cases, &mut new_children);
            } else {
                self.merge_violations(&mut fallthrough_only_cases, &mut new_children);
                new_children.push(self.visit_children(element));
            }
        }

        self.flush_violations(&mut fallthrough_only_cases, &mut new_children);
        let layout: Vec<_> = new_children.iter().map(|child| Some(child.raw())).collect();
        let arena = self.context.arena;
        arena.root(arena.raw_layout(SyntaxKind::SwitchCaseList, &layout))
    }

    fn flush_violations(
        &mut self,
        fallthrough_only_cases: &mut Vec<SwitchCaseSyntax<'a>>,
        new_children: &mut Vec<Syntax<'a>>,
    ) {
        for switch_case in fallthrough_only_cases.drain(..) {
            new_children.push(self.visit_children(*switch_case));
        }
    }

    fn merge_violations(
        &mut self,
        fallthrough_only_cases: &mut Vec<SwitchCaseSyntax<'a>>,
        new_children: &mut Vec<Syntax<'a>>,
    ) {
        if let Some(merged) = self.merged_cases(fallthrough_only_cases) {
            new_children.push(self.visit_children(merged));
            fallthrough_only_cases.clear();
        } else {
            self.flush_violations(fallthrough_only_cases, new_children);
        }
    }

    fn merged_cases(&self, cases: &[SwitchCaseSyntax<'a>]) -> Option<Syntax<'a>> {
        let first_case = cases.first()?;
        let last_case = cases.last()?;
        if cases.len() == 1 {
            return Some(**first_case);
        }

        let labels: Vec<_> = cases
            .iter()
            .filter_map(|case| case.label().as_::<SwitchCaseLabelSyntax<'a>>())
            .collect();
        let (last_label, other_labels) = labels.split_last()?;
        let mut new_case_items = Vec::new();
        for label in other_labels {
            new_case_items.extend(label.case_items().iter());
            if let Some(last_item) = new_case_items.last_mut() {
                *last_item = self.with_trailing_comma(*last_item);
            }
        }
        new_case_items.extend(last_label.case_items().iter());

        let new_items = last_label.case_items().with_elements(&new_case_items);
        let new_label =
            last_label.with(SwitchCaseLabelSyntax::CASE_ITEMS, Some(new_items.syntax()));
        let new_case = last_case.with(SwitchCaseSyntax::LABEL, Some(new_label));
        let leading_trivia = [
            without_last_line(first_case.leading_trivia()),
            new_case.leading_trivia(),
        ]
        .concat();
        Some(last_case.replacing_self(new_case.with_leading_trivia(&leading_trivia).raw()))
    }

    fn with_trailing_comma(&self, item: SwitchCaseItemSyntax<'a>) -> SwitchCaseItemSyntax<'a> {
        let arena = self.context.arena;
        let trailing_trivia = arena.slice(&[TriviaPiece::Spaces(1)]);
        let comma = arena.punctuation(TokenKind::Comma, &[], trailing_trivia);
        SwitchCaseItemSyntax::cast_unchecked(
            item.with(SwitchCaseItemSyntax::TRAILING_COMMA, Some(*comma)),
        )
    }
}

fn can_merge_with_previous_cases(node: SwitchCaseSyntax<'_>) -> bool {
    node.label().is::<SwitchCaseLabelSyntax<'_>>() && !contains_value_binding_pattern(node.label())
}

fn contains_value_binding_pattern(node: Syntax<'_>) -> bool {
    node.is::<ValueBindingPatternSyntax<'_>>()
        || node.children().any(contains_value_binding_pattern)
}

fn is_mergeable_fallthrough_only(switch_case: SwitchCaseSyntax<'_>) -> bool {
    if !can_merge_with_previous_cases(switch_case) {
        return false;
    }
    let Some(only_statement) = switch_case
        .statements()
        .only()
        .filter(|statement| statement.item().is::<FallThroughStmtSyntax<'_>>())
    else {
        return false;
    };
    !has_comment_after_newline(all_preceding_trivia(*switch_case))
        && !has_comment_after_newline(all_preceding_trivia(*only_statement))
        && !has_comment_before_newline(all_following_trivia(*only_statement))
}

fn has_comment_after_newline(trivia: Trivia<'_>) -> bool {
    trivia
        .iter()
        .skip_while(|piece| !is_newlines_piece(piece))
        .any(|piece| piece.is_comment())
}

fn has_comment_before_newline(trivia: Trivia<'_>) -> bool {
    trivia
        .iter()
        .take_while(|piece| !is_newlines_piece(piece))
        .any(|piece| piece.is_comment())
}

#[cfg(test)]
mod tests {
    use super::NoCasesWithOnlyFallthrough;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    #[test]
    fn fallthrough_cases() {
        assert_formatting(
            NoCasesWithOnlyFallthrough::NAME,
            r#"
        switch numbers {
        case 1: print("one")
        case 2: fallthrough
        case 3: fallthrough
        case 4: print("two to four")
        case 5: fallthrough
        case 7: print("five or seven")
        default: break
        }
        switch letters {
        case "a": fallthrough
        case "b", "c": fallthrough
        case "d": print("abcd")
        case "e": print("e")
        case "f": fallthrough
        case "z": print("fz")
        default: break
        }
        switch tokens {
        case .comma: print(",")
        case .rightBrace: fallthrough
        case .leftBrace: fallthrough
        case .braces: print("{}")
        case .period: print(".")
        case .empty: fallthrough
        default: break
        }
        "#,
            r#"
        switch numbers {
        case 1: print("one")
        case 2, 3, 4: print("two to four")
        case 5, 7: print("five or seven")
        default: break
        }
        switch letters {
        case "a", "b", "c", "d": print("abcd")
        case "e": print("e")
        case "f", "z": print("fz")
        default: break
        }
        switch tokens {
        case .comma: print(",")
        case .rightBrace, .leftBrace, .braces: print("{}")
        case .period: print(".")
        case .empty: fallthrough
        default: break
        }
        "#,
        );
    }

    #[test]
    fn fallthrough_cases_with_comments_are_not_combined() {
        assert_formatting(
            NoCasesWithOnlyFallthrough::NAME,
            r#"
        switch numbers {
        case 1:
          return 0 // This return has an inline comment.
        case 2: fallthrough
        // This case is commented so it should stay.
        case 3:
          fallthrough
        case 4:
          // This fallthrough is commented so it should stay.
          fallthrough
        case 5: fallthrough  // This fallthrough is relevant.
        case 6:
          fallthrough
        // This case has a descriptive comment.
        case 7: print("got here")
        }
        "#,
            r#"
        switch numbers {
        case 1:
          return 0 // This return has an inline comment.
        // This case is commented so it should stay.
        case 2, 3:
          fallthrough
        case 4:
          // This fallthrough is commented so it should stay.
          fallthrough
        case 5: fallthrough  // This fallthrough is relevant.
        // This case has a descriptive comment.
        case 6, 7: print("got here")
        }
        "#,
        );
    }

    #[test]
    fn comments_around_combined_cases_stay_in_place() {
        assert_formatting(
            NoCasesWithOnlyFallthrough::NAME,
            r#"
        switch numbers {
        case 5:
          return 42 // This return is important.
        case 6: fallthrough
        // This case has an important comment.
        case 7: print("6 to 7")
        case 8: fallthrough

        // This case has an extra leading newline for emphasis.
        case 9: print("8 to 9")
        }
        "#,
            r#"
        switch numbers {
        case 5:
          return 42 // This return is important.
        // This case has an important comment.
        case 6, 7: print("6 to 7")

        // This case has an extra leading newline for emphasis.
        case 8, 9: print("8 to 9")
        }
        "#,
        );
    }

    #[test]
    fn nested_switches() {
        assert_formatting(
            NoCasesWithOnlyFallthrough::NAME,
            r#"
        switch x {
        case 1: fallthrough
        case 2: fallthrough
        case 3:
          switch y {
          case 1: fallthrough
          case 2: print(2)
          }
        case 4:
          switch y {
          case 1: fallthrough
          case 2: print(2)
          }
        }
        "#,
            r#"
        switch x {
        case 1, 2, 3:
          switch y {
          case 1, 2: print(2)
          }
        case 4:
          switch y {
          case 1, 2: print(2)
          }
        }
        "#,
        );
    }

    #[test]
    fn cases_inside_conditional_compilation_block() {
        assert_formatting(
            NoCasesWithOnlyFallthrough::NAME,
            r#"
        switch x {
        case 1: fallthrough
        #if FOO
        case 2: fallthrough
        case 3: print(3)
        case 4: print(4)
        #endif
        case 5: fallthrough
        case 6: print(6)
        #if BAR
        #if BAZ
        case 7: print(7)
        case 8: fallthrough
        #endif
        case 9: fallthrough
        #endif
        case 10: print(10)
        }
        "#,
            r#"
        switch x {
        case 1: fallthrough
        #if FOO
        case 2, 3: print(3)
        case 4: print(4)
        #endif
        case 5, 6: print(6)
        #if BAR
        #if BAZ
        case 7: print(7)
        case 8: fallthrough
        #endif
        case 9: fallthrough
        #endif
        case 10: print(10)
        }
        "#,
        );
    }

    #[test]
    fn cases_with_where_clauses() {
        assert_formatting(
            NoCasesWithOnlyFallthrough::NAME,
            r#"
        switch x {
        case 1 where y < 0: fallthrough
        case 2 where y == 0: fallthrough
        case 3 where y < 0: fallthrough
        case 4 where y != 0: print(4)
        case 5: fallthrough
        case 6: fallthrough
        case 7: fallthrough
        case 8: fallthrough
        case 9: fallthrough
        case 10 where y == 0: print(10)
        default: print("?")
        }
        "#,
            r#"
        switch x {
        case 1 where y < 0, 2 where y == 0, 3 where y < 0, 4 where y != 0: print(4)
        case 5, 6, 7, 8, 9, 10 where y == 0: print(10)
        default: print("?")
        }
        "#,
        );
    }

    #[test]
    fn cases_with_value_bindings_are_not_merged() {
        assert_formatting(
            NoCasesWithOnlyFallthrough::NAME,
            r#"
        switch x {
        case .a: fallthrough
        case .b: fallthrough
        case .c(let x): fallthrough
        case .d(let y): fallthrough
        case .e: fallthrough
        case .f: fallthrough
        case (let g, let h): fallthrough
        case .i: fallthrough
        case .j?: fallthrough
        case let k as K: fallthrough
        case .l: break
        }
        "#,
            r#"
        switch x {
        case .a, .b: fallthrough
        case .c(let x): fallthrough
        case .d(let y): fallthrough
        case .e, .f: fallthrough
        case (let g, let h): fallthrough
        case .i, .j?: fallthrough
        case let k as K: fallthrough
        case .l: break
        }
        "#,
        );
    }

    #[test]
    fn fallthrough_only_cases_are_not_merged_with_default() {
        assert_formatting(
            NoCasesWithOnlyFallthrough::NAME,
            r#"
        switch x {
        case .a: fallthrough
        case .b: fallthrough
        default: print("got here")
        }
        "#,
            r#"
        switch x {
        case .a, .b: fallthrough
        default: print("got here")
        }
        "#,
        );
    }

    #[test]
    fn fallthrough_only_cases_are_not_merged_with_unknown_default() {
        assert_formatting(
            NoCasesWithOnlyFallthrough::NAME,
            r#"
        switch x {
        case .a: fallthrough
        case .b: fallthrough
        @unknown default: print("got here")
        }
        "#,
            r#"
        switch x {
        case .a, .b: fallthrough
        @unknown default: print("got here")
        }
        "#,
        );
    }
}
