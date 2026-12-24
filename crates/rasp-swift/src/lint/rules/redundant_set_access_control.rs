use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclModifierListSyntax, DeclSyntax, FunctionDeclSyntax, Keyword, Syntax, SyntaxCollection,
    VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("redundant_set_access_control", check);

const REASON: &str = "Property setter access level shouldn't be explicit if it's the same as the variable access level";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        let modifiers = variable.modifiers();
        let Some(setter) = setter_access(modifiers) else {
            continue;
        };
        let is_redundant = has_duplicates(modifiers)
            || (modifiers.iter().all(|modifier| modifier.detail().is_some())
                && is_implied_by_parent(*variable, setter));
        let is_in_function = || {
            variable
                .ancestors()
                .any(|ancestor| ancestor.is::<FunctionDeclSyntax<'_>>())
        };
        if is_redundant && !is_in_function() {
            report.at(modifiers.start_position(), REASON);
        }
    }
}

fn setter_access(modifiers: DeclModifierListSyntax<'_>) -> Option<Keyword> {
    modifiers
        .iter()
        .filter(|modifier| modifier.detail().is_some())
        .filter_map(|modifier| modifier.name().keyword())
        .find(|keyword| is_access_level(*keyword))
}

const fn is_access_level(keyword: Keyword) -> bool {
    matches!(
        keyword,
        Keyword::Private
            | Keyword::Fileprivate
            | Keyword::Internal
            | Keyword::Package
            | Keyword::Public
            | Keyword::Open
    )
}

fn has_duplicates(modifiers: DeclModifierListSyntax<'_>) -> bool {
    let mut names: Vec<_> = modifiers
        .iter()
        .map(|modifier| modifier.name().text())
        .collect();
    names.sort_unstable();
    names.array_windows().any(|[name, next]| name == next)
}

fn is_implied_by_parent(variable: Syntax<'_>, setter: Keyword) -> bool {
    if !matches!(setter, Keyword::Fileprivate | Keyword::Internal) {
        return false;
    }
    let modifiers = variable
        .ancestors()
        .find(|ancestor| ancestor.is::<DeclSyntax<'_>>())
        .and_then(|parent| {
            parent
                .children()
                .find_map(|child| child.as_::<DeclModifierListSyntax<'_>>())
        });
    modifiers.is_some_and(|modifiers| {
        (setter == Keyword::Internal && modifiers.is_empty())
            || modifiers
                .iter()
                .any(|modifier| modifier.name().is_keyword(setter))
    })
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "redundant_set_access_control";

    #[test]
    fn compares_with_the_enclosing_declaration() {
        let source = "fileprivate class A {\nfileprivate(set) var a: Int\ninternal(set) var b: Int\nstruct C { internal(set) var c: Int }\n}";
        assert_eq!(positions(RULE, source), [(2, 1), (4, 12)]);
    }

    #[test]
    fn other_modifiers_hide_the_enclosing_declaration() {
        assert!(positions(RULE, "struct A { internal(set) static var x = 1 }").is_empty());
        assert_eq!(
            positions(RULE, "struct A { static private(set) private var x = 1 }"),
            [(1, 12)]
        );
    }

    #[test]
    fn skips_functions_and_the_top_level() {
        assert!(positions(RULE, "internal(set) var x = 1").is_empty());
        assert!(positions(RULE, "func f() { private(set) private var x = 1 }").is_empty());
    }
}
