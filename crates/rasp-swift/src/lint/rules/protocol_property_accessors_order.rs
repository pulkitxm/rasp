use std::ops::Range;

use super::Rule;
use crate::lint::accessors::accessors;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorBlockSyntax, AccessorDeclSyntax, Keyword, Syntax, SyntaxKind, Trivia, TriviaPiece,
};

pub const RULE: Rule = Rule::warning("protocol_property_accessors_order", check);

const REASON: &str =
    "When declaring properties in protocols, the order of accessors should be `get set`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for block in file.nodes::<AccessorBlockSyntax<'_>>() {
        let [first, second] = accessors(block)[..] else {
            continue;
        };
        if !first.accessor_specifier().is_keyword(Keyword::Set)
            || !is_requirement(first)
            || !is_requirement(second)
        {
            continue;
        }
        let position = first.start_position();
        if can_hold_requirements(*block) {
            report.at(position, REASON);
        }
        if can_move_trivia(first, second, block) {
            report.edit(
                position,
                first.position()..first.end_position(),
                second.description(),
            );
            report.edit(
                position,
                second.position()..second.end_position(),
                first.description(),
            );
        } else {
            report.edit(
                position,
                trimmed_range(*first),
                second.trimmed_description(),
            );
            report.edit(
                position,
                trimmed_range(*second),
                first.trimmed_description(),
            );
        }
    }
}

fn is_requirement(accessor: AccessorDeclSyntax<'_>) -> bool {
    accessor.body().is_none() && accessor.effect_specifiers().is_none()
}

fn can_hold_requirements(block: Syntax<'_>) -> bool {
    block
        .ancestors()
        .map(Syntax::kind)
        .find(|kind| is_scope(*kind))
        .is_none_or(|kind| kind == SyntaxKind::ProtocolDecl)
}

const fn is_scope(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::ExtensionDecl
            | SyntaxKind::FunctionDecl
            | SyntaxKind::InitializerDecl
            | SyntaxKind::ProtocolDecl
            | SyntaxKind::StructDecl
            | SyntaxKind::SubscriptDecl
    )
}

fn trimmed_range(node: Syntax<'_>) -> Range<usize> {
    node.start_position()..node.end_position_before_trailing_trivia()
}

fn can_move_trivia(
    first: AccessorDeclSyntax<'_>,
    second: AccessorDeclSyntax<'_>,
    block: AccessorBlockSyntax<'_>,
) -> bool {
    can_follow(second.trailing_trivia(), first.leading_trivia())
        && (!ends_line(first.trailing_trivia())
            || starts_line(block.right_brace().leading_trivia()))
}

fn can_follow(trailing: Trivia<'_>, leading: Trivia<'_>) -> bool {
    if ends_line(trailing) {
        starts_line(leading)
    } else {
        !trailing.is_empty() || !leading.is_empty()
    }
}

fn ends_line(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(|piece| {
        matches!(
            piece,
            TriviaPiece::LineComment(_) | TriviaPiece::DocLineComment(_)
        )
    })
}

fn starts_line(trivia: Trivia<'_>) -> bool {
    trivia.first().is_some_and(|piece| piece.is_newline())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::{assert_marked, fixed};

    const RULE: &str = "protocol_property_accessors_order";

    fn assert_fixed(source: &str, expected: &str) {
        let wrapped = |accessors: &str| format!("protocol A {{ var a: B {accessors} }}");
        assert_eq!(fixed(RULE, "", &wrapped(source)), wrapped(expected));
    }

    #[test]
    fn only_properties_are_findings() {
        assert_marked(RULE, "", "protocol A { var a: B { ↓mutating set get } }");
        assert_marked(
            RULE,
            "",
            "protocol A { subscript(a: Int) -> B { set get } }",
        );
        assert_marked(RULE, "", "enum A { protocol B { var a: C { ↓set get } } }");
    }

    #[test]
    fn comments_move_with_their_accessor() {
        assert_fixed("{ set /* a */ get /* b */ }", "{ get /* b */ set /* a */ }");
        assert_fixed(
            "{\n  set // a\n  get // b\n}",
            "{\n  get // b\n  set // a\n}",
        );
    }

    #[test]
    fn line_comments_never_swallow_code() {
        assert_fixed("{ set // a\n  get }", "{ get // a\n  set }");
        assert_fixed("{ set\n  get // a\n}", "{ get\n  set // a\n}");
    }

    #[test]
    fn accessors_stay_separate_words() {
        assert_fixed("{set get}", "{get set}");
    }
}
