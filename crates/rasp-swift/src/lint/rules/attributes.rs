use super::Rule;
use crate::lint::attributes::attributes;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AttributeListSyntax, AttributeSyntax, ClassDeclSyntax, EnumDeclSyntax, ExtensionDeclSyntax,
    FunctionDeclSyntax, IdentifierTypeSyntax, ImportDeclSyntax, InitializerDeclSyntax,
    MemberTypeSyntax, ProtocolDeclSyntax, StructDeclSyntax, Syntax, SyntaxKind, TokenSyntax,
    VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("attributes", check).opt_in();

const REASON: &str = "Attributes should be on their own lines in functions and types, but on the \
                      same line as variables and imports";
const ARGUMENTS_REASON: &str = "Attributes with arguments or inside always_on_line_above must be \
                                on a new line instead of the same line";

struct Placement {
    on_same_line: Vec<String>,
    on_line_above: Vec<String>,
    arguments_on_line_above: bool,
}

struct Declaration<'a> {
    keyword: TokenSyntax<'a>,
    has_inline_attributes: bool,
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let placement = Placement {
        on_same_line: options
            .strings("always_on_same_line")
            .unwrap_or_else(|| vec!["@IBAction".to_owned(), "@NSManaged".to_owned()]),
        on_line_above: options.strings("always_on_line_above").unwrap_or_default(),
        arguments_on_line_above: options
            .bool("attributes_with_arguments_always_on_line_above", true),
    };
    for list in file.nodes::<AttributeListSyntax<'_>>() {
        let Some(declaration) = list.parent().and_then(declaration) else {
            continue;
        };
        if let Some(reason) = violation(file, list, &declaration, &placement) {
            report.at(declaration.keyword.start_position(), reason);
        }
    }
}

fn violation(
    file: &File<'_>,
    list: AttributeListSyntax<'_>,
    declaration: &Declaration<'_>,
    placement: &Placement,
) -> Option<&'static str> {
    let keyword_line = file.line_number(declaration.keyword.start_position());
    let mut last_start = 0;
    let mut last_end = None;
    for attribute in attributes(list) {
        let start = file.line_number(attribute.start_position());
        let end = end_line(file, *attribute);
        if placement.is_on_same_line(attribute, declaration.has_inline_attributes) {
            if start != keyword_line {
                return Some(REASON);
            }
        } else {
            if placement.arguments_on_line_above
                && declaration.has_inline_attributes
                && (start == keyword_line || start == last_start)
            {
                return Some(ARGUMENTS_REASON);
            }
            if end == keyword_line || start == last_start {
                return Some(REASON);
            }
        }
        last_start = start;
        last_end = Some(end);
    }
    let is_detached = last_end.is_some_and(|end| keyword_line > end + 1);
    (is_detached || has_gap(file, list)).then_some(REASON)
}

fn has_gap(file: &File<'_>, list: AttributeListSyntax<'_>) -> bool {
    list.children().any(|element| {
        element.previous_sibling().is_some_and(|previous| {
            file.line_number(element.start_position()) > end_line(file, previous) + 1
        })
    })
}

fn end_line(file: &File<'_>, node: Syntax<'_>) -> usize {
    file.line_number(node.end_position_before_trailing_trivia())
}

impl Placement {
    fn is_on_same_line(&self, attribute: AttributeSyntax<'_>, is_inline: bool) -> bool {
        let name = qualified_name(*attribute.attribute_name());
        let is_listed = |names: &[String]| {
            names
                .iter()
                .any(|listed| listed.strip_prefix('@') == Some(&name))
        };
        if is_listed(&self.on_same_line) {
            return true;
        }
        let has_arguments = attribute.left_paren().is_some();
        is_inline
            && !is_listed(&self.on_line_above)
            && !(has_arguments && self.arguments_on_line_above)
    }
}

fn qualified_name(name: Syntax<'_>) -> String {
    if let Some(name) = name.as_::<IdentifierTypeSyntax<'_>>() {
        return name.name().text().to_owned();
    }
    match name.as_::<MemberTypeSyntax<'_>>() {
        Some(member) => format!(
            "{}.{}",
            qualified_name(*member.base_type()),
            member.name().text()
        ),
        None => name.trimmed_description(),
    }
}

fn declaration(node: Syntax<'_>) -> Option<Declaration<'_>> {
    let (keyword, has_inline_attributes) = match node.kind() {
        SyntaxKind::ImportDecl => (ImportDeclSyntax::IMPORT_KEYWORD, true),
        SyntaxKind::VariableDecl => (VariableDeclSyntax::BINDING_SPECIFIER, true),
        SyntaxKind::ClassDecl => (ClassDeclSyntax::CLASS_KEYWORD, false),
        SyntaxKind::EnumDecl => (EnumDeclSyntax::ENUM_KEYWORD, false),
        SyntaxKind::ExtensionDecl => (ExtensionDeclSyntax::EXTENSION_KEYWORD, false),
        SyntaxKind::FunctionDecl => (FunctionDeclSyntax::FUNC_KEYWORD, false),
        SyntaxKind::InitializerDecl => (InitializerDeclSyntax::INIT_KEYWORD, false),
        SyntaxKind::ProtocolDecl => (ProtocolDeclSyntax::PROTOCOL_KEYWORD, false),
        SyntaxKind::StructDecl => (StructDeclSyntax::STRUCT_KEYWORD, false),
        _ => return None,
    };
    Some(Declaration {
        keyword: node.child_as(keyword)?,
        has_inline_attributes,
    })
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with, violations};

    #[test]
    fn looks_only_at_the_last_line_of_long_attributes() {
        assert_eq!(positions("attributes", "@A(\n 1\n)\nvar a = 1"), []);
        assert_eq!(positions("attributes", "@A(\n 1\n) func a() {}"), [(3, 3)]);
    }

    #[test]
    fn accepts_no_comment_between_an_attribute_and_the_declaration() {
        let source = "@A\n// comment\nfunc a() {}\n@A\n\n@B\nfunc b() {}";
        assert_eq!(positions("attributes", source), [(3, 1), (7, 1)]);
    }

    #[test]
    fn compares_the_whole_name_with_the_options() {
        let options = "{always_on_line_above: ['@A.B']}";
        let source = "@A.B var a = 1\n@B var b = 1\n@A<Int> var c = 1";
        assert_eq!(positions_with("attributes", options, source), [(1, 6)]);
    }

    #[test]
    fn arguments_on_a_shared_line_above_a_variable_have_a_reason_of_their_own() {
        let reasons = |source| violations("attributes", "{}", source)[0].reason.clone();
        assert!(reasons("@A(1) @B(2)\nlet c: D").starts_with("Attributes with arguments"));
        assert!(reasons("@A(1) @B(2)\nfunc c() {}").starts_with("Attributes should be"));
    }
}
