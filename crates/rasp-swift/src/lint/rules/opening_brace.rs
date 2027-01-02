use super::Rule;
use crate::characters::character_count;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::{Layout, Report};
use crate::lint::trivia::{has_block_comment, has_comment, length_through};
use crate::lint::written::Brace;
use crate::syntax::{
    ActorDeclSyntax, ClassDeclSyntax, EnumDeclSyntax, ExtensionDeclSyntax, ForStmtSyntax,
    FunctionCallExprSyntax, FunctionDeclSyntax, IfExprSyntax, InitializerDeclSyntax, Keyword,
    MultipleTrailingClosureElementSyntax, ProtocolDeclSyntax, StructDeclSyntax, Syntax, SyntaxKind,
    TokenKind, TokenSyntax, TriviaPiece, WhileStmtSyntax, trivia_text,
};

pub const RULE: Rule = Rule::warning("opening_brace", check);

const REASON: &str =
    "Opening braces should be preceded by a single space and on the same line as the declaration";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let ignored = Ignored {
        type_headers: options.bool("ignore_multiline_type_headers", false),
        conditions: options.bool("ignore_multiline_statement_conditions", false),
        signatures: options.bool("ignore_multiline_function_signatures", false),
    };
    for pair in file.tokens.windows(2) {
        let [previous, brace] = pair else {
            continue;
        };
        if brace.token_kind() != TokenKind::LeftBrace {
            continue;
        }
        let is_relevant = |block| is_checked(block) && !ignored.contains(file, block);
        if brace.parent().is_some_and(is_relevant) {
            check_brace(file, *previous, *brace, report);
        }
    }
}

fn is_checked(block: Syntax<'_>) -> bool {
    let Some(owner) = block.parent() else {
        return false;
    };
    match block.kind() {
        SyntaxKind::ClosureExpr => is_trailing_closure(block, owner),
        SyntaxKind::CodeBlock => owner.kind() != SyntaxKind::DeinitializerDecl,
        SyntaxKind::AccessorBlock => owner.kind() != SyntaxKind::SubscriptDecl,
        _ => true,
    }
}

fn is_trailing_closure(closure: Syntax<'_>, owner: Syntax<'_>) -> bool {
    match owner.kind() {
        SyntaxKind::FunctionCallExpr => {
            closure.index_in_parent() == FunctionCallExprSyntax::TRAILING_CLOSURE
        }
        SyntaxKind::MultipleTrailingClosureElement => {
            closure.index_in_parent() == MultipleTrailingClosureElementSyntax::CLOSURE
        }
        _ => false,
    }
}

struct Ignored {
    type_headers: bool,
    conditions: bool,
    signatures: bool,
}

impl Ignored {
    fn contains(&self, file: &File<'_>, block: Syntax<'_>) -> bool {
        let Some(owner) = block.parent() else {
            return false;
        };
        let Some(keyword) = self.keyword(owner) else {
            return false;
        };
        let body = if owner.kind() == SyntaxKind::IfExpr {
            owner.child(IfExprSyntax::BODY).unwrap_or(block)
        } else {
            block
        };
        let Some(previous) = body.previous_token() else {
            return false;
        };
        let end = file.line_number(previous.end_position_before_trailing_trivia());
        file.line_number(keyword.start_position()) != end
            && file.line_number(body.start_position()) != end
    }

    fn keyword<'a>(&self, owner: Syntax<'a>) -> Option<TokenSyntax<'a>> {
        let (is_ignored, index) = match owner.kind() {
            SyntaxKind::ActorDecl => (self.type_headers, ActorDeclSyntax::ACTOR_KEYWORD),
            SyntaxKind::ClassDecl => (self.type_headers, ClassDeclSyntax::CLASS_KEYWORD),
            SyntaxKind::EnumDecl => (self.type_headers, EnumDeclSyntax::ENUM_KEYWORD),
            SyntaxKind::ExtensionDecl => {
                (self.type_headers, ExtensionDeclSyntax::EXTENSION_KEYWORD)
            }
            SyntaxKind::ProtocolDecl => (self.type_headers, ProtocolDeclSyntax::PROTOCOL_KEYWORD),
            SyntaxKind::StructDecl => (self.type_headers, StructDeclSyntax::STRUCT_KEYWORD),
            SyntaxKind::ForStmt => (self.conditions, ForStmtSyntax::FOR_KEYWORD),
            SyntaxKind::IfExpr => (self.conditions, IfExprSyntax::IF_KEYWORD),
            SyntaxKind::WhileStmt => (self.conditions, WhileStmtSyntax::WHILE_KEYWORD),
            SyntaxKind::FunctionDecl => (self.signatures, FunctionDeclSyntax::FUNC_KEYWORD),
            SyntaxKind::InitializerDecl => (self.signatures, InitializerDeclSyntax::INIT_KEYWORD),
            _ => return None,
        };
        is_ignored.then(|| owner.child_as(index)).flatten()
    }
}

fn check_brace(
    file: &File<'_>,
    previous: TokenSyntax<'_>,
    brace: TokenSyntax<'_>,
    report: &mut Report<'_, '_>,
) {
    let start = previous.end_position_before_trailing_trivia();
    let position = brace.start_position();
    if file.line_number(start) != file.line_number(position) {
        report.at(position, REASON);
        if has_no_room(file, previous, brace) {
            report.accept_from_formatter(position, asked(previous, brace));
        }
        if let Some((end, replacement)) = joined(previous, brace) {
            report.edit(position, start..end, replacement);
        }
        return;
    }
    let Some(kept) = comments_before(previous, brace) else {
        return;
    };
    if position != start + 1 {
        report.at(position, REASON);
        report.edit(position, start + kept..position, " ");
    }
}

fn asked(previous: TokenSyntax<'_>, brace: TokenSyntax<'_>) -> Layout {
    let gap = previous.end_position_before_trailing_trivia()..brace.start_position();
    let is_item = |node: &Syntax<'_>| {
        matches!(
            node.kind(),
            SyntaxKind::CodeBlockItem | SyntaxKind::MemberBlockItem
        )
    };
    let Some((block, item)) = brace
        .parent()
        .and_then(|block| Some((block, block.ancestors().find(is_item)?)))
    else {
        return Layout::Kept(gap);
    };
    let inside = brace.end_position_before_trailing_trivia();
    let close = block
        .last_token()
        .filter(|close| close.token_kind() == TokenKind::RightBrace)
        .filter(|_| {
            matches!(
                block.kind(),
                SyntaxKind::CodeBlock | SyntaxKind::MemberBlock
            ) && ends_line(brace)
                && !has_comment(brace.trailing_trivia())
        });
    Layout::KeptBrace(Brace {
        gap,
        item: item.start_position()..item.end_position_before_trailing_trivia(),
        body: close.map(|close| inside..close.start_position()),
        is_member: item.kind() == SyntaxKind::MemberBlockItem,
    })
}

fn has_no_room(file: &File<'_>, previous: TokenSyntax<'_>, brace: TokenSyntax<'_>) -> bool {
    let end = previous.end_position_before_trailing_trivia();
    let is_head = |part: &Syntax<'_>| part.kind() != SyntaxKind::AttributeList;
    let starts_above = !previous.is_keyword(Keyword::Else)
        && brace
            .parent()
            .and_then(Syntax::parent)
            .and_then(|owner| {
                owner
                    .children()
                    .filter(is_head)
                    .find_map(Syntax::first_token)
            })
            .is_some_and(|head| file.line_number(head.start_position()) != file.line_number(end));
    let settings = file.written.settings();
    let width = |letter| match letter {
        '\t' => settings.tab_width,
        _ => 1,
    };
    let before = file.part(file.line_start(end)..end).chars().map(width);
    let after = brace.start_position();
    let after = file.part(after..file.line_end(after)).trim_end();
    starts_above || before.chain([1]).sum::<usize>() + character_count(after) > settings.line_length
}

fn joined(previous: TokenSyntax<'_>, brace: TokenSyntax<'_>) -> Option<(usize, String)> {
    if has_comment(brace.leading_trivia()) {
        return None;
    }
    let end = brace.end_position_before_trailing_trivia();
    let trailing = trivia_text(previous.trailing_trivia());
    let comment = trailing.trim_matches([' ', '\t']);
    if comment.is_empty() {
        return Some((end, " {".to_owned()));
    }
    let is_line_comment = previous.trailing_trivia().iter().any(|piece| {
        matches!(
            piece,
            TriviaPiece::LineComment(_) | TriviaPiece::DocLineComment(_)
        )
    });
    if !is_line_comment || ends_line(brace) {
        return Some((end, format!(" {{ {comment}")));
    }
    let close = brace
        .next_token()
        .filter(|next| next.token_kind() == TokenKind::RightBrace)
        .filter(|close| close.position() == end && close.leading_trivia().is_empty())
        .filter(|close| close.trailing_trivia().is_empty() && ends_line(*close))?;
    Some((close.end_position(), format!(" {{}} {comment}")))
}

fn ends_line(brace: TokenSyntax<'_>) -> bool {
    let is_last = brace.next_token().is_none_or(|next| {
        next.leading_trivia()
            .first()
            .is_some_and(|piece| piece.is_newline())
    });
    is_last && !has_block_comment(brace.trailing_trivia())
}

fn comments_before(previous: TokenSyntax<'_>, brace: TokenSyntax<'_>) -> Option<usize> {
    let trivia = [previous.trailing_trivia(), brace.leading_trivia()].concat();
    let Some(last) = trivia.iter().rposition(|piece| piece.is_comment()) else {
        return Some(0);
    };
    (trivia.last() != Some(&TriviaPiece::Spaces(1))).then(|| length_through(&trivia, last))
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    #[test]
    fn an_empty_body_joins_the_line_before_its_comment() {
        let fixed = |source| fixed("opening_brace", "", source);
        assert_eq!(
            fixed("func a()  // b\n{}\nfunc c()  // d\n  {}\n"),
            "func a() {} // b\nfunc c() {} // d\n"
        );
        for source in [
            "func a()  // b\n{} // c\n",
            "func a()  // b\n{};\n",
            "if a // b\n{} else { c }\n",
        ] {
            assert_eq!(fixed(source), source);
        }
    }

    #[test]
    fn a_fix_keeps_comments_and_code_apart() {
        let source = "if a // b\n{ c }\nif d\n// e\n{ f }\n";
        assert_eq!(
            positions("opening_brace", "", source),
            [(2, Some(1)), (5, Some(1))]
        );
        assert_eq!(fixed("opening_brace", "", source), source);
    }

    #[test]
    fn a_comment_moves_behind_the_brace() {
        let source = "if a // b\n{\n  c\n}\n";
        assert_eq!(fixed("opening_brace", "", source), "if a { // b\n  c\n}\n");
    }

    #[test]
    fn deinitializers_and_subscripts_are_not_checked() {
        let source =
            "class A {\n  deinit{}\n  subscript(a: B) -> C{ d }\n}\nlet e = [f{}, { g }]\n";
        assert_eq!(positions("opening_brace", "", source), [(5, Some(11))]);
    }

    #[test]
    fn headers_over_several_lines_can_be_ignored() {
        let source = "struct A:\n  B\n{\n}\nif a,\n  b\n{\n} else\n{}\nif c {} else\n{}\nfunc c(\n)\n{\n}\nstruct D\n{\n}\n";
        let lines = |option: &str| -> Vec<_> {
            positions(
                "opening_brace",
                &format!("opening_brace: {{{option}: true}}"),
                source,
            )
            .into_iter()
            .map(|(line, _)| line)
            .collect()
        };
        assert_eq!(lines("ignore_multiline_type_headers"), [7, 9, 11, 14, 17]);
        assert_eq!(
            lines("ignore_multiline_statement_conditions"),
            [3, 11, 14, 17]
        );
        assert_eq!(
            lines("ignore_multiline_function_signatures"),
            [3, 7, 9, 11, 17]
        );
    }

    #[test]
    fn many_braces_of_one_statement_take_little_time() {
        let call = format!("  {}()\n  {{\n    b\n  }},\n", "call".repeat(25));
        let text = |count| format!("let all = [\n{}]\n", call.repeat(count));
        crate::growth::in_a_straight_line("braces", 1_500, text, |text| {
            let config = crate::lint::Configuration::default();
            let found = crate::lint::lint(std::path::Path::new("a.swift"), text, &config);
            assert!(found.is_ok());
        });
    }
}
