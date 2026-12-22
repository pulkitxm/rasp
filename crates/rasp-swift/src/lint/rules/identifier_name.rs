use super::Rule;
use crate::lint::file::File;
use crate::lint::names::{
    Limits, NameOptions, has_modifier, is_private, starts_as_type_name, symbols_reason,
    without_backticks,
};
use crate::lint::options::{Levels, Options};
use crate::lint::report::Report;
use crate::syntax::{
    AccessorParametersSyntax, ClosureParameterSyntax, ClosureShorthandParameterSyntax,
    DeclModifierListSyntax, EnumCaseElementSyntax, EnumCaseParameterSyntax, FunctionDeclSyntax,
    FunctionParameterSyntax, GenericParameterSyntax, IdentifierPatternSyntax, Keyword,
    PatternBindingSyntax, SyntaxCollection, TokenKind, TokenSyntax, TuplePatternElementSyntax,
    TuplePatternSyntax, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("identifier_name", check).with_aliases(&["variable_name"]);

const LIMITS: Limits = Limits {
    min: Levels {
        warning: 3,
        error: Some(2),
    },
    max: Levels {
        warning: 40,
        error: Some(60),
    },
    excluded: &["id"],
};
const OPERATORS: [&str; 15] = [
    "/", "=", "-", "+", "!", "*", "|", "^", "~", "?", ".", "%", "<", ">", "&",
];
const VARIABLE: &str = "Variable";
const ENUM_ELEMENT: &str = "Enum element";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let additional_operators = options.strings("additional_operators").unwrap_or_default();
    let options = NameOptions::new(options, &LIMITS);
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        check_function(function, &additional_operators, &options, report);
    }
    for element in file.nodes::<EnumCaseElementSyntax<'_>>() {
        Name::new(ENUM_ELEMENT, element.name()).check(&options, report);
    }
    for pattern in file.nodes::<IdentifierPatternSyntax<'_>>() {
        let modifiers = variable_of(pattern).map(VariableDeclSyntax::modifiers);
        if !modifiers.is_some_and(|modifiers| has_modifier(modifiers, Keyword::Override)) {
            Name {
                modifiers,
                ..Name::new(VARIABLE, pattern.identifier())
            }
            .check(&options, report);
        }
    }
    for name in closure_parameters(file) {
        let text = name.text();
        Name {
            text: text.strip_prefix('$').unwrap_or(text),
            ..Name::new(VARIABLE, name)
        }
        .check(&options, report);
    }
    for name in other_parameters(file) {
        Name::new(VARIABLE, name).check(&options, report);
    }
}

fn closure_parameters<'a>(file: &File<'a>) -> impl Iterator<Item = TokenSyntax<'a>> {
    let shorthands = file
        .nodes::<ClosureShorthandParameterSyntax<'_>>()
        .map(ClosureShorthandParameterSyntax::name);
    file.nodes::<ClosureParameterSyntax<'_>>()
        .map(|parameter| parameter.second_name().unwrap_or(parameter.first_name()))
        .chain(shorthands)
        .filter(is_named)
}

fn other_parameters<'a>(file: &File<'a>) -> impl Iterator<Item = TokenSyntax<'a>> {
    let cases = file
        .nodes::<EnumCaseParameterSyntax<'_>>()
        .filter_map(|parameter| parameter.second_name().or(parameter.first_name()));
    let accessors = file
        .nodes::<AccessorParametersSyntax<'_>>()
        .map(AccessorParametersSyntax::name);
    let generics = file
        .nodes::<GenericParameterSyntax<'_>>()
        .filter(|parameter| {
            parameter
                .specifier()
                .is_some_and(|specifier| specifier.is_keyword(Keyword::Let))
        })
        .map(GenericParameterSyntax::name);
    file.nodes::<FunctionParameterSyntax<'_>>()
        .map(|parameter| parameter.second_name().unwrap_or(parameter.first_name()))
        .chain(cases)
        .chain(accessors)
        .chain(generics)
        .filter(is_named)
}

fn is_named(name: &TokenSyntax<'_>) -> bool {
    name.token_kind() != TokenKind::Wildcard
}

fn check_function(
    function: FunctionDeclSyntax<'_>,
    additional_operators: &[String],
    options: &NameOptions,
    report: &mut Report<'_, '_>,
) {
    let modifiers = function.modifiers();
    let name = function.name().text();
    let is_operator = |name: &str| {
        OPERATORS
            .into_iter()
            .chain(additional_operators.iter().map(String::as_str))
            .any(|operator| name.starts_with(operator))
    };
    if is_operator(name) || has_modifier(modifiers, Keyword::Override) || options.excludes(name) {
        return;
    }
    let visible = visible(name, Some(modifiers));
    if visible != "_"
        && let Some(severity) = options.case_severity(visible)
        && starts_as_type_name(visible)
        && !is_operator(visible)
    {
        report.at_with(
            function.name().start_position(),
            severity,
            case_reason("Function", &function_name(function)),
        );
    }
}

fn function_name(function: FunctionDeclSyntax<'_>) -> String {
    let mut name = function.name().text().to_owned();
    name.push('(');
    for parameter in function.signature().parameter_clause().parameters().iter() {
        name.push_str(parameter.first_name().text());
        name.push(':');
    }
    name.push(')');
    name
}

fn case_reason(kind: &str, name: &str) -> String {
    format!("{kind} name '{name}' should start with a lowercase character")
}

fn visible<'a>(name: &'a str, modifiers: Option<DeclModifierListSyntax<'_>>) -> &'a str {
    let name = without_backticks(name);
    if modifiers.is_some_and(is_private) {
        name.strip_prefix('_').unwrap_or(name)
    } else {
        name
    }
}

fn variable_of(pattern: IdentifierPatternSyntax<'_>) -> Option<VariableDeclSyntax<'_>> {
    let parent = pattern.parent()?;
    let binding = if parent.is::<TuplePatternElementSyntax<'_>>() {
        parent
            .parent()?
            .parent()?
            .as_::<TuplePatternSyntax<'_>>()?
            .parent()?
    } else {
        parent
    };
    binding
        .as_::<PatternBindingSyntax<'_>>()?
        .parent()?
        .parent()?
        .as_()
}

struct Name<'a> {
    kind: &'static str,
    position: usize,
    text: &'a str,
    modifiers: Option<DeclModifierListSyntax<'a>>,
}

impl<'a> Name<'a> {
    fn new(kind: &'static str, token: TokenSyntax<'a>) -> Self {
        Self {
            kind,
            position: token.start_position(),
            text: token.text(),
            modifiers: None,
        }
    }

    fn check(&self, options: &NameOptions, report: &mut Report<'_, '_>) {
        let &Self {
            kind,
            position,
            text,
            modifiers,
        } = self;
        if text.is_empty() || options.excludes(text) {
            return;
        }
        let name = visible(text, modifiers);
        if name == "_" {
            return;
        }
        let is_static = modifiers.is_some_and(|modifiers| has_modifier(modifiers, Keyword::Static));
        if !options.allows_symbols_of(name) {
            let reason = symbols_reason(kind, text);
            report.at_with(position, options.unallowed_symbols, reason);
        } else if let Some(severity) = options.length_severity(name) {
            report.at_with(position, severity, options.length_reason(kind, text));
        } else if let Some(severity) = options.case_severity(name)
            && !is_static
            && starts_as_type_name(name)
        {
            report.at_with(position, severity, case_reason(kind, text));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::findings;

    #[test]
    fn regular_expressions_match_from_start_to_end() {
        let options = "excluded: [x, \"`.+`\"]";
        let source = "let x = 1, xy = 1, `ab` = 1, id = 1";
        assert_eq!(
            findings("identifier_name", options, source),
            ["1:12", "1:30"]
        );
    }

    #[test]
    fn projected_closure_parameters_lose_their_dollar_sign() {
        let source = "a { $abc in }\na { ($ab: Int) in }\nfunc b($abc: Int) {}";
        assert_eq!(findings("identifier_name", "", source), ["2:6", "3:8"]);
    }

    #[test]
    fn letters_outside_of_the_basic_plane_are_alphanumeric() {
        let source = "let a\u{1d44e}b = 1, a\u{1d6c1}b = 1, a\u{1f914}b = 1";
        assert_eq!(findings("identifier_name", "", source), ["1:15", "1:25"]);
    }

    #[test]
    fn a_sentence_that_begins_like_an_operator_is_allowed() {
        let allowed = "func `.taskLocal trait`() {}\nfunc `-x y`() {}";
        assert_eq!(
            findings("identifier_name", "", allowed),
            Vec::<String>::new()
        );
        let source = "func `Task local trait`() {}\nfunc `9 lives`() {}";
        assert_eq!(findings("identifier_name", "", source), ["1:6", "2:6"]);
    }
}
