use super::Rule;
use crate::lint::access::AccessLevel;
use crate::lint::attributes::has_attribute;
use crate::lint::declarations::TypeDeclaration;
use crate::lint::file::{File, end_of_blanks};
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{DeclModifierSyntax, Keyword, SyntaxKind};

pub const RULE: Rule = Rule::warning("lower_acl_than_parent", check).opt_in();

const REASON: &str =
    "Ensure declarations have a lower access control level than their enclosing parent";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for modifier in file.nodes::<DeclModifierSyntax<'_>>() {
        if !is_higher_than_parent(modifier) {
            continue;
        }
        let start = modifier.start_position();
        let end = modifier.end_position_before_trailing_trivia();
        report.at(start, REASON);
        if may_be_needed(modifier) {
            continue;
        }
        let end_of_blanks = end_of_blanks(file.source, end);
        let replacement = match modifier.name().keyword() {
            Some(Keyword::Open) if end_of_blanks > end => "public ",
            Some(Keyword::Open) => "public",
            _ => "",
        };
        report.edit(start, start..end_of_blanks, replacement);
    }
}

fn is_higher_than_parent(modifier: DeclModifierSyntax<'_>) -> bool {
    let level = modifier
        .name()
        .keyword()
        .and_then(AccessLevel::from_keyword);
    let Some(level @ (AccessLevel::Internal | AccessLevel::Public | AccessLevel::Open)) = level
    else {
        return false;
    };
    let Some(parent) = parent_of(modifier) else {
        return false;
    };
    let parent_level = AccessLevel::explicit(parent.modifiers);
    let is_private = |level: Option<AccessLevel>| {
        matches!(level, Some(AccessLevel::Private | AccessLevel::Fileprivate))
    };
    match level {
        AccessLevel::Internal => {
            is_private(parent_level)
                || (parent_level.is_none() && is_private(level_of_extension(parent)))
        }
        AccessLevel::Public => {
            is_private(parent_level)
                || parent_level == Some(AccessLevel::Internal)
                || (parent_level.is_none()
                    && level_of_extension(parent) != Some(AccessLevel::Public))
        }
        _ => parent_level != Some(AccessLevel::Open),
    }
}

fn parent_of(modifier: DeclModifierSyntax<'_>) -> Option<TypeDeclaration<'_>> {
    modifier
        .ancestors()
        .filter_map(TypeDeclaration::new)
        .find(|declaration| is_nominal(*declaration))
}

fn may_be_needed(modifier: DeclModifierSyntax<'_>) -> bool {
    parent_of(modifier).is_some_and(|parent| {
        has_attribute(parent.attributes, "usableFromInline")
            || AccessLevel::explicit(parent.modifiers).is_none()
                && level_of_extension(parent) == Some(AccessLevel::Package)
    })
}

fn is_nominal(declaration: TypeDeclaration<'_>) -> bool {
    !matches!(
        declaration.node.kind(),
        SyntaxKind::ExtensionDecl | SyntaxKind::ProtocolDecl
    )
}

fn level_of_extension(declaration: TypeDeclaration<'_>) -> Option<AccessLevel> {
    let parent = declaration
        .node
        .ancestors()
        .filter_map(TypeDeclaration::new)
        .find(|parent| parent.node.kind() != SyntaxKind::ProtocolDecl)?;
    if is_nominal(parent) {
        return None;
    }
    AccessLevel::explicit(parent.modifiers)
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    const RULE: &str = "lower_acl_than_parent";

    #[test]
    fn the_correction_keeps_comments() {
        assert_eq!(
            fixed(RULE, "class A { public /* b */ func c() {} }\n"),
            "class A { /* b */ func c() {} }\n"
        );
    }

    #[test]
    fn a_setter_level_above_its_type_is_removed() {
        assert_eq!(
            fixed(RULE, "private struct S { internal(set) var a = 0 }\n"),
            "private struct S { var a = 0 }\n"
        );
    }

    #[test]
    fn open_becomes_public() {
        assert_eq!(
            fixed(RULE, "public class A { open func b() {} }\n"),
            "public class A { public func b() {} }\n"
        );
    }

    #[test]
    fn a_public_extension_does_not_widen_a_private_type() {
        for level in ["private", "fileprivate", "internal"] {
            let source =
                format!("public extension A {{ {level} struct B {{ public init() {{}} }} }}\n");
            assert_eq!(positions(RULE, &source), [(1, 34 + level.len())]);
        }
        let source = "public extension A { struct B { public init() {} } }\n";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn nested_types_are_compared_with_themselves() {
        assert!(positions(RULE, "private class A { public class B {} }\n").is_empty());
        let source = "private class A { public protocol B {} }\n";
        assert_eq!(positions(RULE, source), [(1, 19)]);
    }

    #[test]
    fn keeps_a_level_that_inlinable_code_or_a_package_needs() {
        for source in [
            "@usableFromInline struct S: P { public func f() {} }",
            "package extension Int { struct Y { public func f() {} } }",
        ] {
            assert_eq!(fixed("lower_acl_than_parent", source), source);
        }
        assert_eq!(
            fixed("lower_acl_than_parent", "struct S { public func f() {} }"),
            "struct S { func f() {} }"
        );
    }
}
