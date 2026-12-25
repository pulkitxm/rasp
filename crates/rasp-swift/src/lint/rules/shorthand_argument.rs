use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureExprSyntax, DeclReferenceExprSyntax, MemberAccessExprSyntax, Syntax, SyntaxVisitor,
    TokenSyntax, VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("shorthand_argument", check).opt_in();

const TOO_FAR: &str =
    "References to shorthand arguments too far away from the closure's beginning should be avoided";
const TOO_MANY: &str = "Multiple different shorthand arguments should be avoided";
const MEMBER: &str = "Accessing members of shorthand arguments should be avoided";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let allowed_lines = options
        .usize("allow_until_line_after_opening_brace")
        .unwrap_or(4);
    let disallows_many = options.bool("always_disallow_more_than_one", false);
    let disallows_members = options.bool("always_disallow_member_access", false);
    for closure in file.nodes::<ClosureExprSyntax<'_>>() {
        let mut arguments = ShorthandArguments(Vec::new());
        walk(&mut arguments, *closure.statements());
        let names = arguments.0;
        let has_many = names
            .array_windows()
            .any(|[name, next]| name.text() != next.text());
        let last_line = file.line_number(closure.left_brace().start_position()) + allowed_lines;
        for name in names {
            let start = name.start_position();
            if disallows_many && has_many {
                report.at(start, TOO_MANY);
            } else if has_member_access(name) {
                if disallows_members {
                    report.at(start, MEMBER);
                }
            } else if file.line_number(start) > last_line {
                report.at(start, TOO_FAR);
            }
        }
    }
}

struct ShorthandArguments<'a>(Vec<TokenSyntax<'a>>);

impl<'a> SyntaxVisitor<'a> for ShorthandArguments<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if node.is::<ClosureExprSyntax<'_>>() {
            return VisitorContinueKind::SkipChildren;
        }
        if let Some(reference) = node.as_::<DeclReferenceExprSyntax<'_>>() {
            let name = reference.base_name();
            let is_shorthand = name
                .text()
                .strip_prefix('$')
                .is_some_and(|index| index.bytes().all(|digit| digit.is_ascii_digit()));
            if is_shorthand {
                self.0.push(name);
            }
        }
        VisitorContinueKind::VisitChildren
    }
}

fn has_member_access(name: TokenSyntax<'_>) -> bool {
    let Some(reference) = name.parent() else {
        return false;
    };
    reference
        .parent()
        .and_then(|parent| parent.as_::<MemberAccessExprSyntax<'_>>())
        .and_then(|access| access.base())
        .is_some_and(|base| *base == reference)
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn counts_lines_from_the_brace_of_each_closure() {
        assert_marked(
            "shorthand_argument",
            "",
            "a {\n  1\n  b { $0 }\n  2\n  3\n  ↓$0\n}",
        );
    }

    #[test]
    fn allows_members_far_away() {
        assert_marked(
            "shorthand_argument",
            "",
            "a {\n  1\n  2\n  3\n  4\n  $0.b\n}",
        );
    }
}
