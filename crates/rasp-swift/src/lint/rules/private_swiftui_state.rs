use super::Rule;
use crate::lint::attributes::{has_attribute, has_private_modifier};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ActorDeclSyntax, ClassDeclSyntax, DeclModifierSyntax, IdentifierTypeSyntax,
    InheritanceClauseSyntax, Keyword, StructDeclSyntax, Syntax, SyntaxCollection, SyntaxKind,
    VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("private_swiftui_state", check).opt_in();

const REASON: &str = "SwiftUI state properties should be private";
const CONTAINERS: [&str; 4] = ["App", "Scene", "View", "ViewModifier"];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if (has_attribute(variable.attributes(), "State")
            || has_attribute(variable.attributes(), "StateObject"))
            && !has_private_modifier(variable.modifiers())
            && is_member_of_container(*variable)
        {
            check_state(variable, report);
        }
    }
}

fn check_state(variable: VariableDeclSyntax<'_>, report: &mut Report<'_, '_>) {
    let level = variable
        .modifiers()
        .iter()
        .find(|modifier| is_access_level(*modifier));
    let position = level.map_or_else(
        || variable.binding_specifier().start_position(),
        |level| level.start_position(),
    );
    report.at(position, REASON);
}

fn is_access_level(modifier: DeclModifierSyntax<'_>) -> bool {
    matches!(
        modifier.name().keyword(),
        Some(
            Keyword::Fileprivate
                | Keyword::Internal
                | Keyword::Open
                | Keyword::Package
                | Keyword::Private
                | Keyword::Public
        )
    )
}

fn is_member_of_container(variable: Syntax<'_>) -> bool {
    let owner = variable.ancestors().find(|ancestor| {
        !matches!(
            ancestor.kind(),
            SyntaxKind::IfConfigClause
                | SyntaxKind::IfConfigClauseList
                | SyntaxKind::IfConfigDecl
                | SyntaxKind::MemberBlock
                | SyntaxKind::MemberBlockItem
                | SyntaxKind::MemberBlockItemList
        )
    });
    owner.and_then(inheritance).is_some_and(|clause| {
        clause.inherited_types().iter().any(|inherited| {
            inherited
                .type_()
                .as_::<IdentifierTypeSyntax<'_>>()
                .is_some_and(|name| CONTAINERS.contains(&name.name().text()))
        })
    })
}

fn inheritance(owner: Syntax<'_>) -> Option<InheritanceClauseSyntax<'_>> {
    if let Some(declaration) = owner.as_::<StructDeclSyntax<'_>>() {
        return declaration.inheritance_clause();
    }
    if let Some(declaration) = owner.as_::<ClassDeclSyntax<'_>>() {
        return declaration.inheritance_clause();
    }
    owner.as_::<ActorDeclSyntax<'_>>()?.inheritance_clause()
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_what_only_types_could_rewrite_safely() {
        let source = "struct C: View { @State var count = 0 }\nlet c = C(count: 5)";
        assert_eq!(fixed("private_swiftui_state", source), source);
    }
}
