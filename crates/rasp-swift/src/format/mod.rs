mod buffer;
mod characters;
mod comment;
pub mod config;
mod config_file;
mod context;
mod convenience;
mod doc_comment;
mod dump;
pub mod ignore;
mod json5;
mod lengths;
mod location;
mod mask;
mod printer;
mod rules;
mod safety;
mod stream;
mod token;
mod verbatim;

use std::fmt;

use crate::arena::Arena;
use crate::operators::fold_all;
use crate::parser::{ParseError, parse_source_file};
use crate::syntax::{Raw, SyntaxNode};
use config::Configuration;
use context::{Context, Repair};
use location::SourceLocations;

const BYTE_ORDER_MARK: char = '\u{feff}';
const MAXIMUM_PASSES: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormatError {
    InvalidSyntax {
        line: usize,
        column: usize,
        message: String,
    },
    Unsafe(String),
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSyntax {
                line,
                column,
                message,
            } => write!(f, "{line}:{column}: {message}"),
            Self::Unsafe(message) => write!(f, "formatting is not safe: {message}"),
        }
    }
}

impl std::error::Error for FormatError {}

impl FormatError {
    fn invalid_syntax(source: &str, error: ParseError) -> Self {
        let locations = SourceLocations::new(source);
        Self::InvalidSyntax {
            line: locations.line(error.offset),
            column: locations.column(error.offset),
            message: error.message,
        }
    }
}

pub fn format(source: &str, config: &Configuration) -> Result<String, FormatError> {
    let result = format_until_stable(source, config, None);
    if !matches!(result, Err(FormatError::Unsafe(_))) {
        return result;
    }
    Repair::ALL
        .iter()
        .find_map(|repair| format_until_stable(source, config, Some(*repair)).ok())
        .map_or(result, Ok)
}

pub fn format_once(source: &str, config: &Configuration) -> Result<String, FormatError> {
    format_with(source, config, None)
}

fn format_until_stable(
    source: &str,
    config: &Configuration,
    repair: Option<Repair>,
) -> Result<String, FormatError> {
    let mut text = format_with(source, config, repair)?;
    if text == without_byte_order_mark(source) {
        return Ok(source.to_owned());
    }
    for _ in 0..MAXIMUM_PASSES {
        let next = format_with(&text, config, repair)?;
        if next == text {
            return Ok(text);
        }
        text = next;
    }
    Err(FormatError::Unsafe(
        "the result changes on every run".to_owned(),
    ))
}

fn format_with(
    source: &str,
    config: &Configuration,
    repair: Option<Repair>,
) -> Result<String, FormatError> {
    with_transformed(source, config, repair, |context, transformed| {
        let tokens = stream::token_stream(context, context.arena.root(transformed));
        if !printer::are_tokens_balanced(&tokens) {
            return Err(FormatError::Unsafe("the layout is not balanced".to_owned()));
        }
        let output = printer::print(context, source, &tokens);
        if output != without_byte_order_mark(source) {
            check_output(transformed, &output)?;
        }
        Ok(output)
    })
}

pub fn format_with_rules_only(source: &str, config: &Configuration) -> Result<String, FormatError> {
    with_transformed(source, config, None, |context, transformed| {
        Ok(context.arena.root(transformed).description())
    })
}

pub fn dump_token_stream(source: &str, config: &Configuration) -> Result<String, FormatError> {
    with_transformed(source, config, None, |context, transformed| {
        let tokens = stream::token_stream(context, context.arena.root(transformed));
        Ok(dump::dump_tokens(config, &tokens))
    })
}

fn with_transformed(
    source: &str,
    config: &Configuration,
    repair: Option<Repair>,
    write: impl FnOnce(&Context<'_>, Raw<'_>) -> Result<String, FormatError>,
) -> Result<String, FormatError> {
    let original = source;
    let source = without_byte_order_mark(source);
    if source.is_empty() {
        return Ok(original.to_owned());
    }
    let arena = Arena::new();
    let source_file = parse_source_file(&arena, source)
        .map_err(|error| FormatError::invalid_syntax(source, error))?;
    let folded = fold_all(source_file.syntax());
    let context = Context::new(&arena, config, source, folded, repair);
    let transformed = rules::rewrite(&context, folded);
    write(&context, transformed.raw())
}

fn without_byte_order_mark(source: &str) -> &str {
    source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source)
}

fn check_output(transformed: Raw<'_>, output: &str) -> Result<(), FormatError> {
    let arena = Arena::new();
    let source_file = parse_source_file(&arena, output).map_err(|error| {
        FormatError::Unsafe(format!(
            "the result has an error: {}",
            FormatError::invalid_syntax(output, error)
        ))
    })?;
    safety::check_same_code(transformed, source_file.syntax().raw()).map_err(FormatError::Unsafe)
}

#[cfg(test)]
mod tests {
    use super::config::MultilineStringReflowBehavior;
    use super::{Configuration, FormatError, format};

    fn formatted(source: &str) -> String {
        let text = format(source, &Configuration::default()).expect("the source is formatted");
        assert_eq!(
            format(&text, &Configuration::default()).as_ref(),
            Ok(&text),
            "a second run changes the result"
        );
        text
    }

    #[test]
    fn code_is_laid_out() {
        assert_eq!(
            formatted("func  f( a:Int )->Int{return a+1}"),
            "func f(a: Int) -> Int { return a + 1 }\n"
        );
    }

    #[test]
    fn words_of_attributes_stay_apart() {
        for source in [
            "@_effects(notEscaping self.value**)\nfunc f() {}\n",
            "@_effects(escaping array.** -> return.value**)\nfunc f() {}\n",
            "@differentiable(reverse where T: Differentiable)\nfunc f<T>(_ x: T) -> T { x }\n",
        ] {
            assert_eq!(formatted(source), source);
        }
    }

    #[test]
    fn empty_generic_arguments_do_not_become_an_operator() {
        assert_eq!(formatted("let a = Pack< >()\n"), "let a = Pack< >()\n");
    }

    #[test]
    fn duplicate_imports_keep_their_comments() {
        let source = "import A  // first\n// second\nimport A  // third\n// fourth\nimport A\n";
        let result = formatted(source);
        for comment in ["// first", "// second", "// third", "// fourth"] {
            assert!(result.contains(comment), "{comment} is lost in {result}");
        }
    }

    #[test]
    fn a_return_does_not_take_the_next_statement() {
        assert_eq!(
            formatted("func f() {\n  return;\n  g()\n}\n"),
            "func f() {\n  return;\n  g()\n}\n"
        );
    }

    #[test]
    fn lines_of_interpolations_move_with_their_string() {
        assert_eq!(
            formatted(
                "func f() {\nlet a = \"\"\"\n    one \\(\n      two\n    ) three\n    \"\"\"\n}\n"
            ),
            "func f() {\n  let a = \"\"\"\n    one \\(\n      two\n    ) three\n    \"\"\"\n}\n"
        );
    }

    #[test]
    fn generic_members_keep_their_arguments() {
        assert_eq!(
            formatted("let a = Array<Outer.Inner<Int>>()\n"),
            "let a = Array<Outer.Inner<Int>>()\n"
        );
    }

    #[test]
    fn a_byte_order_mark_stays_when_nothing_else_changes() {
        assert_eq!(formatted("\u{feff}let a = 1\n"), "\u{feff}let a = 1\n");
        assert_eq!(formatted("\u{feff}let a=1\n"), "let a = 1\n");
    }

    #[test]
    fn indented_blank_lines_stay() {
        let config = Configuration {
            indent_blank_lines: true,
            respects_existing_line_breaks: false,
            ..Configuration::default()
        };
        assert_eq!(
            format("struct A {\n  let a = 1\n\n  let b = 2\n}\n", &config).as_deref(),
            Ok("struct A {\n  let a = 1\n  \n  let b = 2\n}\n")
        );
    }

    #[test]
    fn a_long_escaped_line_does_not_grow_on_every_run() {
        let config = Configuration {
            line_length: 20,
            reflow_multiline_string_literals: MultilineStringReflowBehavior::OnlyLinesOverLength,
            ..Configuration::default()
        };
        assert_eq!(
            format(
                "let a = \"\"\"\n  b ccccccccccccccccccccc d\n  \"\"\"\n",
                &config
            )
            .as_deref(),
            Ok("let a = \"\"\"\n  b \\\n  ccccccccccccccccccccc \\\n  d\n  \"\"\"\n")
        );
    }

    #[test]
    fn invalid_code_is_refused_with_its_position() {
        assert_eq!(
            format("let a = 1\nlet = 2\n", &Configuration::default()),
            Err(FormatError::InvalidSyntax {
                line: 2,
                column: 5,
                message: "expected pattern".to_owned(),
            })
        );
        assert!(format("let a\u{a0}= 1\n", &Configuration::default()).is_err());
    }

    #[test]
    fn a_comment_between_a_dot_and_its_name_is_refused() {
        assert!(matches!(
            format("print(a . /*here*/b)\n", &Configuration::default()),
            Err(FormatError::Unsafe(_))
        ));
    }
}
