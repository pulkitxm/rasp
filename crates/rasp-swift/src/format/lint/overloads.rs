use std::collections::BTreeMap;

use super::Report;
use super::comments::full_name;
use crate::format::convenience::contains_modifier;
use crate::lint::file::File;
use crate::syntax::{
    CodeBlockItemListSyntax, CodeBlockSyntax, FunctionDeclSyntax, FunctionTypeSyntax, Keyword,
    MemberBlockSyntax, SyntaxCollection,
};

fn takes_only_a_function(function: FunctionDeclSyntax<'_>) -> bool {
    let parameters = function.signature().parameter_clause().parameters();
    parameters
        .only()
        .is_some_and(|parameter| parameter.type_().is::<FunctionTypeSyntax<'_>>())
}

fn check<'a>(functions: impl Iterator<Item = FunctionDeclSyntax<'a>>, report: &mut Report) {
    let mut overloads: BTreeMap<(bool, &str), Vec<FunctionDeclSyntax<'a>>> = BTreeMap::new();
    for function in functions.filter(|function| takes_only_a_function(*function)) {
        let is_static = contains_modifier(function.modifiers(), &[Keyword::Class, Keyword::Static]);
        overloads
            .entry((is_static, function.name().text()))
            .or_default()
            .push(function);
    }
    for functions in overloads.values() {
        if let [first, _, ..] = functions[..] {
            let message = format!(
                "rename '{}' so it is no longer ambiguous when called with a trailing closure",
                full_name(first)
            );
            report.at(first.name().start_position(), message);
        }
    }
}

fn functions<'a>(
    statements: CodeBlockItemListSyntax<'a>,
) -> impl Iterator<Item = FunctionDeclSyntax<'a>> {
    statements.iter().filter_map(|item| item.item().as_())
}

pub fn ambiguous_trailing_closure_overload(file: &File<'_>, report: &mut Report) {
    check(functions(file.root.statements()), report);
    for block in file.nodes::<CodeBlockSyntax<'_>>() {
        check(functions(block.statements()), report);
    }
    for block in file.nodes::<MemberBlockSyntax<'_>>() {
        let members = block.members().iter();
        check(members.filter_map(|member| member.decl().as_()), report);
    }
}

#[cfg(test)]
mod tests {
    use crate::format::lint::testing::assert_found;

    #[test]
    fn overloads_that_only_differ_in_the_label_of_a_closure_are_found() {
        let source = "func paint(wall: () -> Int) {}\nfunc paint(color: (Int) -> Int) {}\nfunc wash(wall: () -> Int) {}\nfunc wash(wall: Int) {}\nstruct A {\n  func dry(a: () -> Int) {}\n  static func dry(b: () -> Int) {}\n}\n";
        assert_found(
            "AmbiguousTrailingClosureOverload",
            source,
            &[(
                1,
                6,
                "rename 'paint(wall:)' so it is no longer ambiguous when called with a trailing closure",
            )],
        );
    }
}
