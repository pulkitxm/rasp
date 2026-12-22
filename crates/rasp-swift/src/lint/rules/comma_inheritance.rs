use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{CompositionTypeSyntax, InheritedTypeSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("comma_inheritance", check).opt_in();

const REASON: &str = "Use commas to separate types in inheritance lists";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for inherited in file.nodes::<InheritedTypeSyntax<'_>>() {
        let Some(composition) = inherited.type_().as_::<CompositionTypeSyntax<'_>>() else {
            continue;
        };
        for element in composition.elements().iter() {
            let Some(ampersand) = element.ampersand() else {
                continue;
            };
            let start = element.type_().end_position_before_trailing_trivia();
            let end = ampersand.end_position();
            report.at(start, REASON);
            if file.comments_between(start, end).is_empty() {
                report.edit(start, start..end, ", ");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    const RULE: &str = "comma_inheritance";

    #[test]
    fn only_the_list_itself_is_changed() {
        assert_eq!(
            fixed(RULE, "class A<B: C & D>: E<F & G>&H, (I & J) {}"),
            "class A<B: C & D>: E<F & G>, H, (I & J) {}"
        );
    }

    #[test]
    fn comments_are_never_removed() {
        let source = "class A: B /* b */ & C {}";
        assert_eq!(fixed(RULE, source), source);
    }
}
