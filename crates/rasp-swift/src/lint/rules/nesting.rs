use super::Rule;
use crate::lint::file::File;
use crate::lint::names::inherits;
use crate::lint::options::{Levels, Options};
use crate::lint::report::Report;
use crate::syntax::{
    ActorDeclSyntax, AssociatedTypeDeclSyntax, ClassDeclSyntax, ClosureExprSyntax, EnumDeclSyntax,
    ExtensionDeclSyntax, FunctionDeclSyntax, ProtocolDeclSyntax, StmtSyntax, StructDeclSyntax,
    Syntax, SyntaxKind, SyntaxNode, TokenSyntax, TypeAliasDeclSyntax,
};

pub const RULE: Rule = Rule::warning("nesting", check);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let check = Check {
        types: options.nested("type_level").levels(1, None),
        functions: options.nested("function_level").levels(2, None),
        enters_statements: options.bool("check_nesting_in_closures_and_statements", true),
        allows_type_in_function: options.bool("always_allow_one_type_in_functions", false),
    };
    let ignores_aliases = options.bool("ignore_typealiases_and_associatedtypes", false);
    let ignores_coding_keys = options.bool("ignore_coding_keys", false);
    macro_rules! check_all {
        ($($kind:ident $keyword:ident)*) => {$(
            for node in file.nodes::<$kind<'_>>() {
                check.declaration(node.syntax(), node.$keyword(), report);
            }
        )*};
    }
    check_all!(
        ActorDeclSyntax actor_keyword
        ClassDeclSyntax class_keyword
        ExtensionDeclSyntax extension_keyword
        FunctionDeclSyntax func_keyword
        ProtocolDeclSyntax protocol_keyword
        StructDeclSyntax struct_keyword
    );
    if !ignores_aliases {
        check_all!(
            AssociatedTypeDeclSyntax associatedtype_keyword
            TypeAliasDeclSyntax typealias_keyword
        );
    }
    for node in file.nodes::<EnumDeclSyntax<'_>>() {
        if !(ignores_coding_keys && is_coding_keys(node)) {
            check.declaration(node.syntax(), node.enum_keyword(), report);
        }
    }
}

struct Check {
    types: Levels,
    functions: Levels,
    enters_statements: bool,
    allows_type_in_function: bool,
}

impl Check {
    fn declaration(&self, node: Syntax<'_>, keyword: TokenSyntax<'_>, report: &mut Report<'_, '_>) {
        let of_function = is_function(node);
        let (name, levels) = if of_function {
            ("Functions", self.functions)
        } else {
            ("Types", self.types)
        };
        let level = scopes(node)
            .filter(|scope| is_function(*scope) == of_function)
            .count();
        let Some((severity, limit)) = levels.severity_above(level) else {
            return;
        };
        let is_allowed = !of_function
            && self.allows_type_in_function
            && scopes(node).next().is_some_and(is_function);
        if is_allowed || (!self.enters_statements && is_in_statement(node)) {
            return;
        }
        let plural = if limit > 1 { "s" } else { "" };
        report.at_with(
            keyword.start_position(),
            severity,
            format!("{name} should be nested at most {limit} level{plural} deep"),
        );
    }
}

fn scopes(node: Syntax<'_>) -> impl Iterator<Item = Syntax<'_>> {
    node.ancestors().filter(|ancestor| {
        matches!(
            ancestor.kind(),
            SyntaxKind::ActorDecl
                | SyntaxKind::ClassDecl
                | SyntaxKind::EnumDecl
                | SyntaxKind::ExtensionDecl
                | SyntaxKind::FunctionDecl
                | SyntaxKind::ProtocolDecl
                | SyntaxKind::StructDecl
        )
    })
}

fn is_function(node: Syntax<'_>) -> bool {
    node.kind() == SyntaxKind::FunctionDecl
}

fn is_in_statement(node: Syntax<'_>) -> bool {
    node.ancestors()
        .any(|ancestor| ancestor.is::<StmtSyntax<'_>>() || ancestor.is::<ClosureExprSyntax<'_>>())
}

fn is_coding_keys(node: EnumDeclSyntax<'_>) -> bool {
    node.name().text() == "CodingKeys" && inherits(node.inheritance_clause(), "CodingKey")
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::findings;

    #[test]
    fn expressions_in_values_are_not_statements() {
        let options = "check_nesting_in_closures_and_statements: false\ntype_level: 0";
        let source = "let a = if b { struct C { struct D {} } } else { 1 }\n\
                      if b { struct C { struct D {} } }\n\
                      let e = { struct C { struct D {} } }";
        assert_eq!(findings("nesting", options, source), ["1:27"]);
    }

    #[test]
    fn coding_keys_still_count_as_a_level() {
        let source = "class A { class B { enum CodingKeys: CodingKey { class C {} } } }";
        let found = findings("nesting", "ignore_coding_keys: true", source);
        assert_eq!(found, ["1:50"]);
    }
}
