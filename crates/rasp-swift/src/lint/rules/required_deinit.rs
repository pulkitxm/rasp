use super::Rule;
use crate::lint::declarations::members_with_conditional;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ClassDeclSyntax, DeinitializerDeclSyntax};

pub const RULE: Rule = Rule::warning("required_deinit", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for class in file.nodes::<ClassDeclSyntax<'_>>() {
        let has_deinitializer = members_with_conditional(class.member_block().members())
            .iter()
            .any(|member| member.is::<DeinitializerDeclSyntax<'_>>());
        if !has_deinitializer {
            report.at(
                class.class_keyword().start_position(),
                "Classes should have an explicit deinit method",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "required_deinit";

    #[test]
    fn a_conditional_deinitializer_is_enough() {
        let source = "class A {\n#if B\ndeinit {}\n#endif\n}\n";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn local_classes_are_checked() {
        let source = "let a = { final class B {} }\n";
        assert_eq!(positions(RULE, source), [(1, 17)]);
    }
}
