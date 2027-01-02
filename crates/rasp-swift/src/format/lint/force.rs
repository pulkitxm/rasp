use super::{Report, imports_a_test_library, is_in_a_test, is_inside};
use crate::lint::attributes::has_attribute;
use crate::lint::file::File;
use crate::syntax::{
    AsExprSyntax, ForceUnwrapExprSyntax, ImplicitlyUnwrappedOptionalTypeSyntax, Syntax,
    SyntaxCollection, SyntaxKind, TokenKind, TokenSyntax, TryExprSyntax, VariableDeclSyntax,
};

const FORCING: [SyntaxKind; 2] = [SyntaxKind::AsExpr, SyntaxKind::ForceUnwrapExpr];

fn is_force(mark: Option<TokenSyntax<'_>>) -> bool {
    mark.is_some_and(|mark| mark.token_kind() == TokenKind::ExclamationMark)
}

fn is_wanted(node: Syntax<'_>, closed: &[SyntaxKind]) -> bool {
    !is_inside(node, closed) && !is_in_a_test(node)
}

pub fn never_force_unwrap(file: &File<'_>, report: &mut Report) {
    if imports_a_test_library(file.root.statements()) {
        return;
    }
    for unwrap in file.folded_nodes::<ForceUnwrapExprSyntax<'_>>() {
        if is_wanted(*unwrap, &FORCING) {
            let name = unwrap.expression().trimmed_description();
            report.at(
                unwrap.start_position(),
                format!("do not force unwrap '{name}'"),
            );
        }
    }
    for cast in file.folded_nodes::<AsExprSyntax<'_>>() {
        if is_force(cast.question_or_exclamation_mark()) && is_wanted(*cast, &FORCING) {
            let name = cast.type_().trimmed_description();
            report.at(
                cast.start_position(),
                format!("do not force cast to '{name}'"),
            );
        }
    }
}

pub fn never_use_force_try(file: &File<'_>, report: &mut Report) {
    if imports_a_test_library(file.root.statements()) {
        return;
    }
    for try_ in file.nodes::<TryExprSyntax<'_>>() {
        if is_force(try_.question_or_exclamation_mark()) && !is_in_a_test(*try_) {
            report.at(try_.try_keyword().start_position(), "do not use force try");
        }
    }
}

pub fn never_use_implicitly_unwrapped_optionals(file: &File<'_>, report: &mut Report) {
    if imports_a_test_library(file.root.statements()) {
        return;
    }
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if has_attribute(variable.attributes(), "IBOutlet")
            || !is_wanted(*variable, &[SyntaxKind::VariableDecl])
        {
            continue;
        }
        let annotations = variable
            .bindings()
            .iter()
            .filter_map(|binding| binding.type_annotation());
        for type_ in annotations.map(|annotation| annotation.type_()) {
            let Some(optional) = type_.as_::<ImplicitlyUnwrappedOptionalTypeSyntax<'_>>() else {
                continue;
            };
            let name = optional.wrapped_type().trimmed_description();
            report.at(
                type_.start_position(),
                format!("use '{name}' or '{name}?' instead of '{name}!'"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::format::lint::testing::assert_found;

    #[test]
    fn a_force_unwrap_and_a_force_cast_are_found_once() {
        let source = "let a = b!\nlet c = (d as! Int) + e!.f!\nlet g = h as? Int\n@Test func i() { j! }\n@Testing.Test func k() { l! }\n";
        assert_found(
            "NeverForceUnwrap",
            source,
            &[
                (1, 9, "do not force unwrap 'b'"),
                (2, 10, "do not force cast to 'Int'"),
                (2, 23, "do not force unwrap 'e!.f'"),
            ],
        );
    }

    #[test]
    fn a_force_try_is_found() {
        let source = "let a = try! b()\nlet c = try? d()\n@Test func e() { try! f() }\n";
        assert_found(
            "NeverUseForceTry",
            source,
            &[(1, 9, "do not use force try")],
        );
    }

    #[test]
    fn an_implicitly_unwrapped_optional_is_found_in_variables_only() {
        let source = "var a: Int!\n@IBOutlet var b: Int!\nfunc c(d: Int!) {}\nvar e: Int?\n";
        assert_found(
            "NeverUseImplicitlyUnwrappedOptionals",
            source,
            &[(1, 8, "use 'Int' or 'Int?' instead of 'Int!'")],
        );
    }

    #[test]
    fn a_file_of_tests_may_force() {
        for import in ["import XCTest", "#if DEBUG\nimport Testing\n#endif"] {
            let source = format!("{import}\nvar a: Int! = try! b()!\n");
            for rule in [
                "NeverForceUnwrap",
                "NeverUseForceTry",
                "NeverUseImplicitlyUnwrappedOptionals",
            ] {
                assert_found(rule, &source, &[]);
            }
        }
    }
}
