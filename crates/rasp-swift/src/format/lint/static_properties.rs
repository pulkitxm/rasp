use super::Report;
use crate::characters::characters;
use crate::format::convenience::contains_modifier;
use crate::lint::declarations::enclosing_type;
use crate::lint::file::File;
use crate::syntax::{
    ExtensionDeclSyntax, FunctionCallExprSyntax, IdentifierPatternSyntax, IdentifierTypeSyntax,
    Keyword, MemberAccessExprSyntax, MemberTypeSyntax, Syntax, SyntaxCollection,
    VariableDeclSyntax,
};

fn containing_name(node: Syntax<'_>) -> Option<String> {
    let declaration = enclosing_type(node)?;
    let Some(extension) = declaration.node.as_::<ExtensionDeclSyntax<'_>>() else {
        return Some(declaration.name.trimmed_description());
    };
    let type_ = extension.extended_type();
    if let Some(name) = type_.as_::<IdentifierTypeSyntax<'_>>() {
        return Some(name.name().text().to_owned());
    }
    type_
        .as_::<MemberTypeSyntax<'_>>()
        .map(|member| member.trimmed_description())
}

fn type_name(variable: VariableDeclSyntax<'_>) -> Option<String> {
    let binding = variable.bindings().first()?;
    if let Some(annotation) = binding.type_annotation() {
        return Some(annotation.type_().description());
    }
    let call = binding
        .initializer()?
        .value()
        .as_::<FunctionCallExprSyntax<'_>>()?;
    let called = call.called_expression();
    match called.as_::<MemberAccessExprSyntax<'_>>() {
        Some(member) if member.decl_name().base_name().is_keyword(Keyword::Init) => {
            Some(member.base()?.description())
        }
        _ => Some(called.description()),
    }
}

fn is_uppercase(character: &str) -> bool {
    character.chars().next().is_some_and(char::is_uppercase)
}

fn without_prefix(name: &str) -> &str {
    let letters: Vec<&str> = characters(name).collect();
    if !letters.first().is_some_and(|first| is_uppercase(first)) {
        return name;
    }
    let start = letters.windows(2).position(
        |pair| matches!(pair, [letter, next] if is_uppercase(letter) && !is_uppercase(next)),
    );
    let skipped: usize = letters
        .iter()
        .take(start.unwrap_or_default())
        .map(|letter| letter.len())
        .sum();
    name.get(skipped..).unwrap_or(name)
}

pub fn dont_repeat_type_in_static_properties(file: &File<'_>, report: &mut Report) {
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if !contains_modifier(variable.modifiers(), &[Keyword::Class, Keyword::Static]) {
            continue;
        }
        let Some((container, type_)) = containing_name(*variable).zip(type_name(variable)) else {
            continue;
        };
        if !container.ends_with(&type_) && type_ != "Self" {
            continue;
        }
        let last = container.rsplit('.').next().unwrap_or(&container);
        let bare = without_prefix(last);
        for binding in variable.bindings().iter() {
            let Some(pattern) = binding.pattern().as_::<IdentifierPatternSyntax<'_>>() else {
                continue;
            };
            let name = pattern.identifier().text();
            if name.ends_with(bare) {
                report.at(
                    pattern.start_position(),
                    format!("remove the suffix '{bare}' from the name of the variable '{name}'"),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::without_prefix;
    use crate::format::lint::testing::assert_found;

    #[test]
    fn a_static_property_that_ends_with_its_type_is_found() {
        let source = "extension UIColor {\n  static let redColor: UIColor\n  static let blue: UIColor\n  static var greenColor = UIColor()\n  static var pinkColor = UIColor.init()\n  static var dark: Int\n}\nextension A.Wall { class var blueWall: Self { b } }\nstruct Wall { static let paintedWall: Int }\n";
        assert_found(
            "DontRepeatTypeInStaticProperties",
            source,
            &[
                (
                    2,
                    14,
                    "remove the suffix 'Color' from the name of the variable 'redColor'",
                ),
                (
                    4,
                    14,
                    "remove the suffix 'Color' from the name of the variable 'greenColor'",
                ),
                (
                    5,
                    14,
                    "remove the suffix 'Color' from the name of the variable 'pinkColor'",
                ),
            ],
        );
    }

    #[test]
    fn a_prefix_of_capitals_is_no_part_of_the_name() {
        for (name, bare) in [
            ("UIColor", "Color"),
            ("Color", "Color"),
            ("URL", "URL"),
            ("color", "color"),
            ("X", "X"),
        ] {
            assert_eq!(without_prefix(name), bare);
        }
    }
}
