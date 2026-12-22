use std::collections::BTreeSet;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorParametersSyntax, ActorDeclSyntax, AssociatedTypeDeclSyntax, ClassDeclSyntax,
    EnumCaseElementSyntax, EnumDeclSyntax, FunctionDeclSyntax, FunctionParameterSyntax,
    GenericParameterSyntax, IdentifierPatternSyntax, ProtocolDeclSyntax, StructDeclSyntax,
    TokenSyntax, TypeAliasDeclSyntax,
};

pub const RULE: Rule = Rule::warning("inclusive_language", check);

const TERMS: [&str; 4] = ["whitelist", "blacklist", "master", "slave"];
const ALLOWED_TERMS: [&str; 1] = ["mastercard"];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let mut terms = lowercased(options, "override_terms", &TERMS);
    terms.extend(lowercased(options, "additional_terms", &[]));
    let allowed = lowercased(options, "override_allowed_terms", &ALLOWED_TERMS);
    for name in declared_names(file) {
        if let Some(term) = first_term(&name.text().to_lowercase(), &terms, &allowed) {
            report.at(
                name.start_position(),
                format!(
                    "Declaration {} contains the term \"{term}\" which is not considered inclusive",
                    name.text()
                ),
            );
        }
    }
}

fn lowercased(options: &Options, key: &str, defaults: &[&str]) -> BTreeSet<String> {
    options
        .strings(key)
        .unwrap_or_else(|| defaults.iter().map(|&term| term.to_owned()).collect())
        .iter()
        .map(|term| term.to_lowercase())
        .filter(|term| !term.is_empty())
        .collect()
}

fn first_term<'t>(
    name: &str,
    terms: &'t BTreeSet<String>,
    allowed: &BTreeSet<String>,
) -> Option<&'t String> {
    terms.iter().find(|term| {
        name.find(*term).is_some_and(|start| {
            let end = start + term.len();
            !allowed.iter().any(|allowed| {
                name.find(allowed)
                    .is_some_and(|index| index < end && start < index + allowed.len())
            })
        })
    })
}

fn declared_names<'a>(file: &File<'a>) -> Vec<TokenSyntax<'a>> {
    let mut names = Vec::new();
    macro_rules! add_names {
        ($($node:ident)*) => {
            $(names.extend(file.nodes::<$node<'_>>().map(|node| node.name()));)*
        };
    }
    add_names!(
        AccessorParametersSyntax ActorDeclSyntax AssociatedTypeDeclSyntax ClassDeclSyntax
        EnumCaseElementSyntax EnumDeclSyntax FunctionDeclSyntax GenericParameterSyntax
        ProtocolDeclSyntax StructDeclSyntax TypeAliasDeclSyntax
    );
    for pattern in file.nodes::<IdentifierPatternSyntax<'_>>() {
        names.push(pattern.identifier());
    }
    for parameter in file.nodes::<FunctionParameterSyntax<'_>>() {
        names.push(parameter.first_name());
        names.extend(parameter.second_name());
    }
    names
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::linted;

    fn reasons(options: &str, source: &str) -> Vec<String> {
        linted("inclusive_language", options, source)
            .into_iter()
            .map(|violation| violation.reason)
            .collect()
    }

    #[test]
    fn a_term_inside_of_an_allowed_term_is_skipped() {
        let source = "let masterCard = 1, masterCardSlave = 1";
        assert_eq!(
            reasons("", source),
            [
                "Declaration masterCardSlave contains the term \"slave\" which is not considered inclusive"
            ]
        );
    }

    #[test]
    fn additional_terms_extend_the_overridden_ones() {
        let options = "override_terms: [Slave]\nadditional_terms: Foo";
        assert_eq!(
            reasons(options, "let slave = 1, foo = 1, master = 1").len(),
            2
        );
    }
}
