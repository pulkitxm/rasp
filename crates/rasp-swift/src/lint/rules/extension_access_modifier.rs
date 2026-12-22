use super::Rule;
use crate::lint::access::AccessLevel;
use crate::lint::declarations::{TypeDeclaration, direct_members, members_with_conditional};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ExtensionDeclSyntax, IfConfigDeclSyntax, MemberBlockItemListSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("extension_access_modifier", check).opt_in();

const REASON: &str = "Prefer to use extension access modifiers";
const MODIFIERS: usize = 1;

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for extension in file.nodes::<ExtensionDeclSyntax<'_>>() {
        let is_nested = extension
            .ancestors()
            .any(|node| TypeDeclaration::new(node).is_some());
        if extension.inheritance_clause().is_none()
            && !is_nested
            && !has_nested_condition(extension.member_block().members())
        {
            check_extension(extension, report);
        }
    }
}

fn has_nested_condition(members: MemberBlockItemListSyntax<'_>) -> bool {
    let conditions = |members| {
        direct_members(members).filter_map(|member| member.as_::<IfConfigDeclSyntax<'_>>())
    };
    conditions(members)
        .flat_map(|condition| condition.clauses().iter())
        .filter_map(|clause| clause.elements()?.as_::<MemberBlockItemListSyntax<'_>>())
        .any(|members| conditions(members).next().is_some())
}

fn check_extension(extension: ExtensionDeclSyntax<'_>, report: &mut Report<'_, '_>) {
    let members: Option<Vec<_>> = members_with_conditional(extension.member_block().members())
        .into_iter()
        .map(|member| Some((AccessLevel::explicit(member.child_as(MODIFIERS)?)?, member)))
        .collect();
    let members = members.unwrap_or_default();
    let Some((level, _)) = members.first() else {
        return;
    };
    let is_mixed = members.iter().any(|(other, _)| other != level);
    let extension_level = AccessLevel::explicit(extension.modifiers());
    if is_mixed || is_allowed(*level, extension_level) {
        return;
    }
    if extension_level.is_none() {
        report.at(extension.extension_keyword().start_position(), REASON);
        return;
    }
    for (_, member) in members {
        report.at(member.start_position(), REASON);
    }
}

fn is_allowed(level: AccessLevel, extension: Option<AccessLevel>) -> bool {
    matches!(
        level,
        AccessLevel::Internal | AccessLevel::Open | AccessLevel::Private
    ) && extension.is_none_or(|extension| extension == level)
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "extension_access_modifier";

    #[test]
    fn members_without_a_level_make_the_levels_differ() {
        let source = "extension A { public func b() {}; #c }\n";
        assert!(positions(RULE, source).is_empty());
        let source = "extension A { public func b() {}; private(set) var c = 1 }\n";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn nested_conditions_are_not_judged() {
        let source = "extension A {\n#if B\n#if C\npublic func d() {}\n#endif\n#endif\n}\n";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn the_same_private_level_is_allowed() {
        let source = "private extension A { private func b() {} }\n";
        assert!(positions(RULE, source).is_empty());
        let source = "fileprivate extension A { @objc private func b() {} }\n";
        assert_eq!(positions(RULE, source), [(1, 27)]);
    }
}
