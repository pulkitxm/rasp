use super::Rule;
use crate::lint::access::AccessLevel;
use crate::lint::attributes::is_setter_modifier;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclModifierListSyntax, DeclModifierSyntax, Keyword, Syntax, SyntaxCollection, SyntaxKind,
    TokenSyntax,
};

pub const RULE: Rule = Rule::warning("modifier_order", check).opt_in();

const KEYWORD: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Override,
    Isolation,
    Access,
    SetterAccess,
    Dynamic,
    Mutators,
    Lazy,
    Final,
    Required,
    Convenience,
    TypeMethods,
    Owned,
}

const DEFAULT_ORDER: [Group; 12] = [
    Group::Override,
    Group::Isolation,
    Group::Access,
    Group::SetterAccess,
    Group::Dynamic,
    Group::Mutators,
    Group::Lazy,
    Group::Final,
    Group::Required,
    Group::Convenience,
    Group::TypeMethods,
    Group::Owned,
];

impl Group {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "override" => Self::Override,
            "isolation" => Self::Isolation,
            "acl" => Self::Access,
            "setterACL" => Self::SetterAccess,
            "dynamic" => Self::Dynamic,
            "mutators" => Self::Mutators,
            "lazy" => Self::Lazy,
            "final" => Self::Final,
            "required" => Self::Required,
            "convenience" => Self::Convenience,
            "typeMethods" => Self::TypeMethods,
            "owned" => Self::Owned,
            _ => return None,
        })
    }

    fn of(modifier: DeclModifierSyntax<'_>) -> Option<Self> {
        let keyword = modifier.name().keyword()?;
        let level = AccessLevel::from_keyword(keyword);
        if level.is_some_and(|level| level != AccessLevel::Package) {
            return match modifier.detail() {
                Some(_) if is_setter_modifier(modifier) => Some(Self::SetterAccess),
                Some(_) => None,
                None => Some(Self::Access),
            };
        }
        Some(match keyword {
            Keyword::Override => Self::Override,
            Keyword::Nonisolated => Self::Isolation,
            Keyword::Dynamic => Self::Dynamic,
            Keyword::Mutating | Keyword::Nonmutating => Self::Mutators,
            Keyword::Lazy => Self::Lazy,
            Keyword::Final => Self::Final,
            Keyword::Required => Self::Required,
            Keyword::Convenience => Self::Convenience,
            Keyword::Class | Keyword::Static => Self::TypeMethods,
            Keyword::Weak => Self::Owned,
            _ => return None,
        })
    }
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let order = match options.strings("preferred_modifier_order") {
        Some(names) => groups(&names).unwrap_or_else(|| {
            options.reject("preferred_modifier_order");
            report.severity = RULE.severity;
            DEFAULT_ORDER.to_vec()
        }),
        None => DEFAULT_ORDER.to_vec(),
    };
    for modifiers in file.nodes::<DeclModifierListSyntax<'_>>() {
        if modifiers.len() > 1
            && let Some(declaration) = modifiers.parent()
            && is_checked(declaration)
            && let Some(keyword) = declaration.child_as::<TokenSyntax<'_>>(KEYWORD)
        {
            check_modifiers(file, modifiers, keyword.start_position(), &order, report);
        }
    }
}

fn groups(names: &[String]) -> Option<Vec<Group>> {
    names.iter().map(|name| Group::from_name(name)).collect()
}

fn described<'a>(file: &File<'a>, modifier: DeclModifierSyntax<'a>) -> &'a str {
    if Group::of(modifier) == Some(Group::SetterAccess) {
        file.text(*modifier)
    } else {
        modifier.name().text()
    }
}

fn is_checked(declaration: Syntax<'_>) -> bool {
    matches!(
        declaration.kind(),
        SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::ExtensionDecl
            | SyntaxKind::FunctionDecl
            | SyntaxKind::InitializerDecl
            | SyntaxKind::ProtocolDecl
            | SyntaxKind::StructDecl
            | SyntaxKind::SubscriptDecl
            | SyntaxKind::TypeAliasDecl
            | SyntaxKind::VariableDecl
    )
}

fn check_modifiers<'a>(
    file: &File<'a>,
    modifiers: DeclModifierListSyntax<'a>,
    position: usize,
    order: &[Group],
    report: &mut Report<'_, '_>,
) {
    let declared: Vec<_> = modifiers
        .iter()
        .filter_map(|modifier| {
            let group = Group::of(modifier)?;
            let rank = order.iter().position(|preferred| *preferred == group);
            Some((rank, modifier))
        })
        .collect();
    let preferred = in_preferred_order(&declared);
    let violation = first_moved(&declared, &preferred);
    let Some((declared_first, preferred_first)) = violation else {
        return;
    };
    report.at(
        position,
        format!(
            "{} modifier should come before {}",
            described(file, preferred_first),
            described(file, declared_first)
        ),
    );
    for ((_, declared), (_, preferred)) in declared.into_iter().zip(preferred) {
        if declared != preferred {
            let end = declared.end_position_before_trailing_trivia();
            report.edit(
                position,
                declared.start_position()..end,
                file.text(*preferred),
            );
        }
    }
}

type Ranked<'a> = (Option<usize>, DeclModifierSyntax<'a>);

fn in_preferred_order<'a>(declared: &[Ranked<'a>]) -> Vec<Ranked<'a>> {
    let mut preferred: Vec<Ranked<'a>> = Vec::new();
    for modifier in declared {
        let index = preferred
            .iter()
            .position(|(rank, _)| modifier.0.is_some() && *rank > modifier.0)
            .unwrap_or(preferred.len());
        preferred.insert(index, *modifier);
    }
    preferred
}

fn first_moved<'a>(
    declared: &[Ranked<'a>],
    preferred: &[Ranked<'a>],
) -> Option<(DeclModifierSyntax<'a>, DeclModifierSyntax<'a>)> {
    let declared = declared.iter().filter(|(rank, _)| rank.is_some());
    let preferred = preferred.iter().filter(|(rank, _)| rank.is_some());
    declared
        .zip(preferred)
        .find(|(declared, preferred)| declared.0 != preferred.0)
        .map(|(declared, preferred)| (declared.1, preferred.1))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions, positions_with};

    const RULE: &str = "modifier_order";

    #[test]
    fn the_correction_keeps_comments_and_other_modifiers() {
        let source = "/* a */ final /* b */ package /* c */ override func d() {}\n";
        let expected = "/* a */ override /* b */ package /* c */ final func d() {}\n";
        assert_eq!(fixed(RULE, source), expected);
        assert_eq!(
            fixed(RULE, "static public prefix func !(a: Int) {}\n"),
            "public static prefix func !(a: Int) {}\n"
        );
    }

    #[test]
    fn modifiers_of_one_group_keep_their_order() {
        let source = "final public class static func a() {}\n";
        assert_eq!(
            fixed(RULE, source),
            "public final class static func a() {}\n"
        );
        assert!(positions(RULE, "static class func a() {}\n").is_empty());
    }

    #[test]
    fn groups_outside_of_the_preferred_order_are_ignored() {
        let source = "public override final func a() {}\n";
        let options = "{preferred_modifier_order: [final, acl]}";
        assert_eq!(positions_with(RULE, options, source), [(1, 23)]);
        let options = "{preferred_modifier_order: [acl, final]}";
        assert!(positions_with(RULE, options, source).is_empty());
    }
}
