use super::rewrite;
use crate::arena::Arena;
use crate::format::config::Configuration;
use crate::format::context::Context;
use crate::operators::fold_all;
use crate::parser::{LanguageMode, parse_source_file};

pub fn assert_formatting(rule: &str, input: &str, expected: &str) {
    assert_formatting_with(&Configuration::default(), rule, input, expected);
}

pub fn assert_formatting_with(
    configuration: &Configuration,
    rule: &str,
    input: &str,
    expected: &str,
) {
    let (input, expected) = (unindented(input), unindented(expected));
    assert_exact_formatting_with(configuration, rule, &input, &expected);
}

pub fn assert_exact_formatting(rule: &str, input: &str, expected: &str) {
    assert_exact_formatting_with(&Configuration::default(), rule, input, expected);
}

pub fn assert_exact_formatting_with(
    configuration: &Configuration,
    rule: &str,
    source: &str,
    expected: &str,
) {
    let configuration = Configuration {
        rules: std::iter::once((rule.to_owned(), true)).collect(),
        ..configuration.clone()
    };
    let arena = Arena::new();
    let source_file = parse_source_file(&arena, arena.str(source), LanguageMode::Swift6)
        .expect("the input parses");
    let folded = fold_all(*source_file);
    let context = Context::new(&arena, &configuration, source, folded, None);
    let actual = rewrite(&context, folded).description();
    assert_eq!(actual, expected, "{rule} on:\n{source}");
}

fn unindented(literal: &str) -> String {
    let body = literal.strip_prefix('\n').unwrap_or(literal);
    let Some((text, indentation)) = body.rsplit_once('\n') else {
        return body.to_owned();
    };
    let lines: Vec<_> = text
        .split('\n')
        .map(|line| line.strip_prefix(indentation).unwrap_or(line))
        .collect();
    lines.join("\n")
}
