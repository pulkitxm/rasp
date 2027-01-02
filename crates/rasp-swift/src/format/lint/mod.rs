mod calls;
mod comments;
mod conformances;
mod documentation;
mod force;
mod initializers;
mod names;
mod overloads;
mod static_properties;

use std::path::Path;

use super::mask::RuleMask;
use super::without_byte_order_mark;
use crate::arena::Arena;
use crate::lint::file::File;
use crate::lint::with_line_feeds;
use crate::lint::written::{Formatter, default_settings};
use crate::parser::{LanguageMode, SyntaxError, parse_source_file};
use crate::syntax::{
    AttributeListSyntax, AttributeSyntax, CodeBlockItemListSyntax, FunctionDeclSyntax,
    IdentifierTypeSyntax, IfConfigDeclSyntax, ImportDeclSyntax, MemberTypeSyntax, Syntax,
    SyntaxCollection, SyntaxKind, SyntaxNode,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub rule: &'static str,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

pub struct Report {
    rule: &'static str,
    mask: RuleMask,
    found: Vec<(usize, &'static str, String)>,
}

impl Report {
    fn at(&mut self, position: usize, message: impl Into<String>) {
        self.beside(position, position, message);
    }

    fn beside(&mut self, token: usize, position: usize, message: impl Into<String>) {
        if !self.mask.is_disabled(self.rule, token) {
            self.found.push((position, self.rule, message.into()));
        }
    }
}

type Check = fn(&File<'_>, &mut Report);

const RULES: [(&str, Check); 18] = [
    (
        "AllPublicDeclarationsHaveDocumentation",
        comments::all_public_declarations_have_documentation,
    ),
    (
        "AlwaysUseLowerCamelCase",
        names::always_use_lower_camel_case,
    ),
    (
        "AmbiguousTrailingClosureOverload",
        overloads::ambiguous_trailing_closure_overload,
    ),
    (
        "AvoidRetroactiveConformances",
        conformances::avoid_retroactive_conformances,
    ),
    (
        "BeginDocumentationCommentWithOneLineSummary",
        documentation::begin_documentation_comment_with_one_line_summary,
    ),
    (
        "DontRepeatTypeInStaticProperties",
        static_properties::dont_repeat_type_in_static_properties,
    ),
    ("IdentifiersMustBeASCII", names::identifiers_must_be_ascii),
    ("NeverForceUnwrap", force::never_force_unwrap),
    ("NeverUseForceTry", force::never_use_force_try),
    (
        "NeverUseImplicitlyUnwrappedOptionals",
        force::never_use_implicitly_unwrapped_optionals,
    ),
    ("NoBlockComments", comments::no_block_comments),
    ("NoLeadingUnderscores", names::no_leading_underscores),
    ("NoPlaygroundLiterals", calls::no_playground_literals),
    (
        "OnlyOneTrailingClosureArgument",
        calls::only_one_trailing_closure_argument,
    ),
    (
        "ReplaceForEachWithForLoop",
        calls::replace_for_each_with_for_loop,
    ),
    (
        "TypeNamesShouldBeCapitalized",
        names::type_names_should_be_capitalized,
    ),
    (
        "UseSynthesizedInitializer",
        initializers::use_synthesized_initializer,
    ),
    (
        "ValidateDocumentationComments",
        documentation::validate_documentation_comments,
    ),
];

pub fn rules() -> impl Iterator<Item = &'static str> {
    RULES.iter().map(|(name, _)| *name)
}

pub fn is_reporting(rule: &str) -> bool {
    rules().any(|known| known == rule)
}

pub fn lint(
    path: &Path,
    source: &str,
    is_enabled: impl Fn(&str) -> bool,
) -> Result<Vec<Finding>, SyntaxError> {
    let source = with_line_feeds(without_byte_order_mark(source));
    let source = source.as_ref();
    let arena = Arena::new();
    let root = parse_source_file(&arena, source, LanguageMode::Swift6)
        .map_err(|error| error.at(source))?;
    let formatter = Formatter::new(&default_settings);
    let file = File::new(path, source, root, &formatter);
    let mut report = Report {
        rule: "",
        mask: RuleMask::new(root.syntax(), source),
        found: Vec::new(),
    };
    for (name, check) in RULES.iter().filter(|(name, _)| is_enabled(name)) {
        report.rule = name;
        check(&file, &mut report);
    }
    report.found.sort_unstable();
    let located = |(position, rule, message)| {
        let place = file.location(position);
        Finding {
            rule,
            line: place.line,
            column: place.character.unwrap_or(1),
            message,
        }
    };
    Ok(report.found.into_iter().map(located).collect())
}

fn is_inside(node: Syntax<'_>, kinds: &[SyntaxKind]) -> bool {
    node.ancestors()
        .any(|ancestor| kinds.contains(&ancestor.kind()))
}

const TEST_LIBRARIES: [&str; 2] = ["Testing", "XCTest"];

fn imports_a_test_library(statements: CodeBlockItemListSyntax<'_>) -> bool {
    statements.iter().any(|statement| {
        let item = statement.item();
        if let Some(import) = item.as_::<ImportDeclSyntax<'_>>() {
            return import
                .path()
                .first()
                .is_some_and(|module| TEST_LIBRARIES.contains(&module.name().text()));
        }
        item.as_::<IfConfigDeclSyntax<'_>>().is_some_and(|config| {
            config.clauses().iter().any(|clause| {
                clause
                    .elements()
                    .and_then(|elements| elements.as_::<CodeBlockItemListSyntax<'_>>())
                    .is_some_and(imports_a_test_library)
            })
        })
    })
}

fn has_test_attribute(attributes: AttributeListSyntax<'_>) -> bool {
    attributes
        .iter()
        .filter_map(|element| element.as_::<AttributeSyntax<'_>>())
        .any(|attribute| {
            let name = attribute.attribute_name();
            if let Some(name) = name.as_::<IdentifierTypeSyntax<'_>>() {
                return name.name().text() == "Test";
            }
            name.as_::<MemberTypeSyntax<'_>>().is_some_and(|member| {
                member.name().text() == "Test"
                    && member
                        .base_type()
                        .as_::<IdentifierTypeSyntax<'_>>()
                        .is_some_and(|base| base.name().text() == "Testing")
            })
        })
}

fn is_in_a_test(node: Syntax<'_>) -> bool {
    node.ancestors()
        .filter_map(|ancestor| ancestor.as_::<FunctionDeclSyntax<'_>>())
        .any(|function| has_test_attribute(function.attributes()))
}

#[cfg(test)]
mod testing;
