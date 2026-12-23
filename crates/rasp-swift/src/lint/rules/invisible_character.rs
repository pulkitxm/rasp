use serde_yaml_ng::Value;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::{Options, Severity};
use crate::lint::report::Report;
use crate::syntax::TokenKind;

pub const RULE: Rule = Rule::error("invisible_character", check);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let (severity, additional) = match additional_characters(options) {
        Some(characters) => (options.severity(Severity::Error), characters),
        None => {
            options.reject("additional_code_points");
            (Severity::Error, Vec::new())
        }
    };
    for token in &file.tokens {
        if token.token_kind() != TokenKind::StringSegment {
            continue;
        }
        for (index, character) in token.text().char_indices() {
            let Some(name) = name(character, &additional) else {
                continue;
            };
            let position = token.start_position() + index;
            report.at_with(
                position,
                severity,
                format!("String literal should not contain invisible character {name}"),
            );
            report.edit(position, position..position + character.len_utf8(), "");
        }
    }
}

fn additional_characters(options: &Options) -> Option<Vec<char>> {
    let parse = |value: &Value| {
        let code_point = u32::from_str_radix(value.as_str()?, 16).ok()?;
        char::from_u32(code_point)
    };
    match options.get("additional_code_points") {
        None => Some(Vec::new()),
        Some(Value::Sequence(list)) => list.iter().map(parse).collect(),
        Some(value) => Some(vec![parse(value)?]),
    }
}

fn name(character: char, additional: &[char]) -> Option<String> {
    let known = match character {
        '\u{200b}' => "U+200B (zero-width space)",
        '\u{200c}' => "U+200C (zero-width non-joiner)",
        '\u{feff}' => "U+FEFF (zero-width no-break space)",
        _ => return additional.contains(&character).then(|| escaped(character)),
    };
    Some(known.to_owned())
}

fn escaped(character: char) -> String {
    let code_point = u32::from(character);
    match character {
        '\0' => "\\0".to_owned(),
        '\t' | '\n' | '\r' | '"' | '\'' | '\\' => character.escape_default().to_string(),
        ' '..='~' => character.to_string(),
        '\u{1}'..='\u{7f}' => format!("\\u{{{code_point:02X}}}"),
        '\u{80}'..='\u{ffff}' => format!("\\u{{{code_point:04X}}}"),
        _ => format!("\\u{{{code_point:08X}}}"),
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{findings, fixed, positions};
    use crate::lint::options::Severity;

    #[test]
    fn additional_characters_are_reported_as_escapes() {
        let options =
            "invisible_character: {severity: warning, additional_code_points: [ad, '1F600']}";
        let source = "let a = \"b\u{ad}\u{1F600}\"\n";
        let reasons: Vec<_> = findings("invisible_character", options, source)
            .into_iter()
            .map(|(.., severity, reason)| {
                (
                    severity,
                    reason.replace("String literal should not contain invisible character ", ""),
                )
            })
            .collect();
        assert_eq!(
            reasons,
            [
                (Severity::Warning, "\\u{00AD}".to_owned()),
                (Severity::Warning, "\\u{0001F600}".to_owned()),
            ]
        );
        assert_eq!(
            fixed("invisible_character", options, source),
            "let a = \"b\"\n"
        );
    }

    #[test]
    fn an_invalid_code_point_disables_the_options() {
        let options =
            "invisible_character: {severity: warning, additional_code_points: [ad, D800]}";
        let source = "let a = \"\u{ad}\u{200b}\" // \u{200b}\n";
        let found = findings("invisible_character", options, source);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].2, Severity::Error);
    }

    #[test]
    fn regular_expressions_and_escapes_are_not_checked() {
        let source = "let a = /b\u{200b}/\nlet c = \"\\u{200B}\"\n";
        assert_eq!(positions("invisible_character", "", source), []);
    }
}
