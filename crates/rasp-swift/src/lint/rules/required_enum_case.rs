use serde_yaml_ng::Value;

use super::Rule;
use crate::lint::declarations::inherited_names;
use crate::lint::file::File;
use crate::lint::options::{Options, Severity};
use crate::lint::report::Report;
use crate::syntax::{EnumCaseDeclSyntax, EnumDeclSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("required_enum_case", check).opt_in();

struct RequiredCase {
    protocol: String,
    name: String,
    severity: Severity,
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let required = required_cases(options).unwrap_or_default();
    if required.is_empty() {
        return;
    }
    for declaration in file.nodes::<EnumDeclSyntax<'_>>() {
        let protocols: Vec<_> = inherited_names(declaration.inheritance_clause()).collect();
        let cases = case_names(declaration);
        for case in &required {
            if protocols.contains(&case.protocol.as_str()) && !cases.contains(&case.name.as_str()) {
                report.at_with(
                    declaration.start_position(),
                    case.severity,
                    format!(
                        "Enums conforming to \"{}\" must have a \"{}\" case",
                        case.protocol, case.name
                    ),
                );
            }
        }
    }
}

fn required_cases(options: &Options) -> Option<Vec<RequiredCase>> {
    let mut required = Vec::new();
    for (protocol, cases) in options.value().as_mapping()? {
        let protocol = protocol.as_str()?;
        _ = options.get(protocol);
        let Some(cases) = cases_of(protocol, cases) else {
            options.reject(protocol);
            return None;
        };
        required.extend(cases);
    }
    Some(required)
}

fn cases_of(protocol: &str, cases: &Value) -> Option<Vec<RequiredCase>> {
    let case = |(name, severity): (&Value, &Value)| {
        Some(RequiredCase {
            protocol: protocol.to_owned(),
            name: name.as_str()?.to_owned(),
            severity: severity_of(severity)?,
        })
    };
    cases.as_mapping()?.iter().map(case).collect()
}

fn severity_of(value: &Value) -> Option<Severity> {
    let is_error = value.as_str()? == Severity::Error.name();
    Some(if is_error {
        Severity::Error
    } else {
        Severity::Warning
    })
}

fn case_names(declaration: EnumDeclSyntax<'_>) -> Vec<&str> {
    declaration
        .member_block()
        .members()
        .iter()
        .filter_map(|member| member.decl().as_::<EnumCaseDeclSyntax<'_>>())
        .flat_map(|case| case.elements().iter())
        .map(|element| element.name().text())
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::lint::options::Severity;
    use crate::lint::testing::violations;

    #[test]
    fn every_missing_case_has_its_severity() {
        let options = "{P: {a: warning, b: error}, Q: {c: warning}}";
        let found = violations("required_enum_case", options, "enum E: P { case d }\n");
        let found: Vec<_> = found
            .iter()
            .map(|violation| (violation.severity, violation.reason.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (
                    Severity::Warning,
                    "Enums conforming to \"P\" must have a \"a\" case"
                ),
                (
                    Severity::Error,
                    "Enums conforming to \"P\" must have a \"b\" case"
                ),
            ]
        );
    }
}
