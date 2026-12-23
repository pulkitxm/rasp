use super::Rule;
use crate::lint::attributes::has_modifier;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ExprSyntax, FunctionCallExprSyntax, Keyword, MemberAccessExprSyntax, SyntaxCollection,
    SyntaxKind, TryExprSyntax, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("explicit_type_interface", check).opt_in();

const REASON: &str = "Properties should have a type interface";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VariableKind {
    Instance,
    Local,
    Static,
    Class,
}

impl VariableKind {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "instance" => Self::Instance,
            "local" => Self::Local,
            "static" => Self::Static,
            "class" => Self::Class,
            _ => return None,
        })
    }

    fn of(variable: VariableDeclSyntax<'_>) -> Self {
        if has_modifier(variable.modifiers(), Keyword::Class) {
            Self::Class
        } else if has_modifier(variable.modifiers(), Keyword::Static) {
            Self::Static
        } else if variable
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::MemberBlockItem)
        {
            Self::Instance
        } else {
            Self::Local
        }
    }
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let names = options
        .names("excluded", &["instance", "local", "static", "class"])
        .unwrap_or_default();
    let excluded: Option<Vec<_>> = names
        .iter()
        .map(|name| VariableKind::from_name(name))
        .collect();
    let is_valid = excluded.is_some();
    if !is_valid {
        report.severity = RULE.severity;
    }
    let excluded = excluded.unwrap_or_default();
    let allows_redundancy = is_valid && options.bool("allow_redundancy", false);
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if excluded.contains(&VariableKind::of(variable)) {
            continue;
        }
        for binding in variable.bindings().iter() {
            let is_redundant = binding
                .initializer()
                .is_some_and(|initializer| names_its_type(initializer.value()));
            if binding.type_annotation().is_none() && !(allows_redundancy && is_redundant) {
                report.at(binding.start_position(), REASON);
            }
        }
    }
}

fn names_its_type(value: ExprSyntax<'_>) -> bool {
    if let Some(attempt) = value.as_::<TryExprSyntax<'_>>() {
        return attempt.expression().is::<FunctionCallExprSyntax<'_>>();
    }
    value.is::<FunctionCallExprSyntax<'_>>()
        || value
            .as_::<MemberAccessExprSyntax<'_>>()
            .is_some_and(|access| access.decl_name().base_name().is_keyword(Keyword::SelfKw))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with};

    const RULE: &str = "explicit_type_interface";

    #[test]
    fn redundant_types_are_calls_and_metatypes() {
        let source = "let a = try B(), c = D.self, e = f, g = B.h\n";
        let options = "{allow_redundancy: true}";
        assert_eq!(positions_with(RULE, options, source), [(1, 30), (1, 37)]);
        assert_eq!(positions(RULE, source).len(), 4);
    }

    #[test]
    fn variables_without_a_value_are_checked() {
        assert_eq!(
            positions(RULE, "@A(b) var c\nlet d, e: Int\n"),
            [(1, 11), (2, 5)]
        );
    }

    #[test]
    fn kinds_of_variables_can_be_excluded() {
        let source = "let a = 1\nclass B { let c = 1; static let d = 1; class var e = 1 }\n";
        for (kind, expected) in [
            ("local", vec![(2, 15), (2, 33), (2, 50)]),
            ("instance", vec![(1, 5), (2, 33), (2, 50)]),
            ("static", vec![(1, 5), (2, 15), (2, 50)]),
            ("class", vec![(1, 5), (2, 15), (2, 33)]),
        ] {
            let options = format!("{{excluded: [{kind}]}}");
            assert_eq!(positions_with(RULE, &options, source), expected);
        }
    }
}
