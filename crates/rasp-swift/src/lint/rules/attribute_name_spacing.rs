use super::Rule;
use crate::lint::file::File;
use crate::lint::layout::starts_line;
use crate::lint::options::Options;
use crate::lint::report::{Layout, Report};
use crate::lint::trivia::edit_unless_commented;
use crate::syntax::{AttributeSyntax, DeclModifierSyntax, Syntax};

pub const RULE: Rule = Rule::error("attribute_name_spacing", check);

const SCOPE: &str = "There must not be any space between access control modifier and scope";
const AT_SIGN: &str = "Attributes must not have trivia between `@` and the identifier";
const ARGUMENTS: &str = "Attribute declarations with arguments must not have trailing trivia";
const ESCAPING: &str = "`@escaping` must have a trailing space before the associated type";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for modifier in file.nodes::<DeclModifierSyntax<'_>>() {
        if modifier.detail().is_some() {
            check_space_after(file, *modifier.name(), SCOPE, report);
        }
    }
    for attribute in file.nodes::<AttributeSyntax<'_>>() {
        check_space_after(file, *attribute.at_sign(), AT_SIGN, report);
        let name = attribute.attribute_name();
        if attribute.arguments().is_some() {
            check_space_after(file, *name, ARGUMENTS, report);
        }
        if name.trailing_trivia().is_empty() && name.trimmed_description() == "escaping" {
            let end = name.end_position();
            report.at(end, ESCAPING);
            if let Some(next) = attribute.next_token().filter(|next| starts_line(*next)) {
                let start = name.start_position();
                report.accept_from_formatter(end, Layout::Kept(start..next.start_position()));
            }
            report.edit(end, end..end, " ");
        }
    }
}

fn check_space_after(file: &File<'_>, name: Syntax<'_>, reason: &str, report: &mut Report<'_, '_>) {
    let start = name.end_position_before_trailing_trivia();
    let end = name.end_position();
    if start == end {
        return;
    }
    report.at(end, reason);
    edit_unless_commented(file, report, end, start..end, "");
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{findings, fixed};

    #[test]
    fn every_kind_of_space_has_its_own_reason() {
        let source = "private  (set) var a: @ escaping() -> B\n";
        let found: Vec<_> = findings("attribute_name_spacing", "", source)
            .into_iter()
            .map(|(_, character, _, reason)| (character, reason))
            .collect();
        assert_eq!(
            found,
            [
                (Some(10), super::SCOPE.to_owned()),
                (Some(25), super::AT_SIGN.to_owned()),
                (Some(33), super::ESCAPING.to_owned()),
            ]
        );
        assert_eq!(
            fixed("attribute_name_spacing", "", source),
            "private(set) var a: @escaping () -> B\n"
        );
    }

    #[test]
    fn a_comment_before_the_scope_stays() {
        let source = "private /* a */ (set) var b: C\n";
        assert_eq!(fixed("attribute_name_spacing", "", source), source);
    }
}
