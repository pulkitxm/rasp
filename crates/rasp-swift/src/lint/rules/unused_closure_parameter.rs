use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureCaptureSyntax, ClosureExprSyntax, ClosureParameterClauseSyntax,
    ClosureShorthandParameterListSyntax, DeclReferenceExprSyntax, IdentifierPatternSyntax,
    MemberAccessExprSyntax, OptionalBindingConditionSyntax, SyntaxCollection, TokenKind,
    TokenSyntax,
};

pub const RULE: Rule = Rule::warning("unused_closure_parameter", check);

const REASON: &str = "Unused parameter in a closure should be replaced with _";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let references = references(file);
    for closure in file.nodes::<ClosureExprSyntax<'_>>() {
        let statements = closure.statements();
        let first = references.partition_point(|(position, _)| *position < statements.position());
        let last =
            references.partition_point(|(position, _)| *position < statements.end_position());
        let used = references.get(first..last).unwrap_or_default();
        for (name, is_wrapped) in parameters(closure) {
            if used
                .iter()
                .any(|(_, reference)| refers_to(reference, name.text(), is_wrapped))
            {
                continue;
            }
            let start = name.start_position();
            report.at(start, REASON);
            report.edit(start, start..start + name.text().len(), "_");
        }
    }
}

fn parameters(closure: ClosureExprSyntax<'_>) -> Vec<(TokenSyntax<'_>, bool)> {
    let Some(clause) = closure
        .signature()
        .and_then(|signature| signature.parameter_clause())
    else {
        return Vec::new();
    };
    let mut names: Vec<_> = if let Some(clause) = clause.as_::<ClosureParameterClauseSyntax<'_>>() {
        clause
            .parameters()
            .iter()
            .map(|parameter| (parameter.first_name(), !parameter.attributes().is_empty()))
            .collect()
    } else if let Some(list) = clause.as_::<ClosureShorthandParameterListSyntax<'_>>() {
        list.iter()
            .map(|parameter| (parameter.name(), false))
            .collect()
    } else {
        Vec::new()
    };
    names.retain(|(name, _)| name.token_kind() != TokenKind::Wildcard);
    names
}

fn references<'a>(file: &File<'a>) -> Vec<(usize, &'a str)> {
    let expressions = file
        .nodes::<DeclReferenceExprSyntax<'_>>()
        .filter(|node| !is_member(*node))
        .map(|node| node.base_name());
    let captures = file
        .nodes::<ClosureCaptureSyntax<'_>>()
        .filter(|capture| capture.initializer().is_none())
        .map(|capture| capture.name());
    let bindings = file
        .nodes::<OptionalBindingConditionSyntax<'_>>()
        .filter(|binding| binding.initializer().is_none())
        .filter_map(|binding| binding.pattern().as_::<IdentifierPatternSyntax<'_>>())
        .map(|pattern| pattern.identifier());
    let mut found: Vec<_> = expressions
        .chain(captures)
        .chain(bindings)
        .map(|name| (name.position(), plain_name(name.text())))
        .collect();
    found.sort_unstable();
    found
}

fn is_member(node: DeclReferenceExprSyntax<'_>) -> bool {
    node.index_in_parent() == MemberAccessExprSyntax::DECL_NAME
        && node
            .parent()
            .is_some_and(|parent| parent.is::<MemberAccessExprSyntax<'_>>())
}

fn plain_name(name: &str) -> &str {
    name.trim_matches('`').trim_start_matches('$')
}

fn refers_to(reference: &str, parameter: &str, is_wrapped: bool) -> bool {
    let name = plain_name(parameter);
    let is_projected = is_wrapped || parameter.trim_matches('`').starts_with('$');
    reference == name || is_projected && reference.strip_prefix('_') == Some(name)
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "unused_closure_parameter";

    #[test]
    fn counts_shorthand_bindings_and_captures_as_uses() {
        for source in [
            "f { a in if let a { g() } }",
            "f { a in { [weak a] in g() } }",
            "f { $a in g(_a) }",
            "f { (@Binding a: Int) in g(_a) }",
        ] {
            assert!(positions(RULE, "", source).is_empty(), "{source}");
        }
    }

    #[test]
    fn ignores_members_labels_and_new_names() {
        for source in [
            "f { a in b.a }",
            "f { a in g(a: 1) }",
            "f { a in if let a = b { g() } }",
        ] {
            assert_eq!(positions(RULE, "", source), [(1, Some(5))], "{source}");
        }
    }

    #[test]
    fn replaces_only_the_name() {
        assert_eq!(
            fixed(RULE, "", "f { (a: Int /* a */, `b`: Int) in 1 }"),
            "f { (_: Int /* a */, _: Int) in 1 }"
        );
    }
}
