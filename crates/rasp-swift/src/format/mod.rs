mod buffer;
mod comment;
pub mod config;
mod config_file;
mod context;
mod convenience;
mod doc_comment;
mod dump;
pub mod ignore;
mod indentation;
pub mod json5;
mod lengths;
pub mod lint;
pub(crate) mod mask;
mod printer;
mod rules;
mod safety;
mod stream;
mod token;
mod verbatim;

use std::fmt;

use crate::arena::Arena;
use crate::operators::fold_all;
use crate::parser::{INCOMPLETE_TREE, LanguageMode, SyntaxError, parse_source_file};
use crate::syntax::{Raw, SourceFileSyntax, SyntaxNode, TokenKind};
use config::Configuration;
use context::{Context, Repair};

const BYTE_ORDER_MARK: char = '\u{feff}';
const FILE_IGNORE_DIRECTIVE: &str = "swift-format-ignore-file";
const MAXIMUM_PASSES: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormatError {
    InvalidSyntax(SyntaxError),
    Unsafe(String),
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSyntax(error) => {
                write!(
                    f,
                    "{}:{}: error: {}",
                    error.line, error.column, error.message
                )
            }
            Self::Unsafe(message) => write!(f, "formatting is not safe: {message}"),
        }
    }
}

impl std::error::Error for FormatError {}

pub fn format(source: &str, config: &Configuration) -> Result<String, FormatError> {
    if source.contains('\r') {
        let text = source.replace("\r\n", "\n").replace('\r', "\n");
        if source.contains(FILE_IGNORE_DIRECTIVE)
            && let Ok(output) = format_with(source, config, &[])
        {
            let written = without_byte_order_mark(source);
            if output == written {
                return Ok(source.to_owned());
            }
            if output.trim_start() == written.trim_start() {
                return Ok(output);
            }
        }
        if source.contains("\\\r") && escapes_a_line_break_in_a_regex(&text) {
            return Err(FormatError::Unsafe(
                "a regular expression may match its carriage returns".to_owned(),
            ));
        }
        return format(&text, config);
    }
    let result = format_until_stable(source, config, &[]);
    if !matches!(result, Err(FormatError::Unsafe(_))) {
        return result;
    }
    Repair::attempts()
        .find_map(|repairs| format_until_stable(source, config, repairs).ok())
        .map_or(result, Ok)
}

fn escapes_a_line_break_in_a_regex(text: &str) -> bool {
    let arena = Arena::new();
    parse_source_file(&arena, text, LanguageMode::Swift6).is_ok_and(|file| {
        file.syntax().tokens().any(|token| {
            token.token_kind() == TokenKind::RegexLiteralPattern && token.text().contains("\\\n")
        })
    })
}

pub fn format_once(source: &str, config: &Configuration) -> Result<String, FormatError> {
    format_with(source, config, &[])
}

fn format_until_stable(
    source: &str,
    config: &Configuration,
    repairs: &'static [Repair],
) -> Result<String, FormatError> {
    let source_text = without_byte_order_mark(source);
    if source_text.is_empty() {
        return Ok(source.to_owned());
    }
    let arena = Arena::new();
    let mut file = parsed(&arena, source_text)?;
    let mut text = source_text;
    for _ in 0..=MAXIMUM_PASSES {
        if text.is_empty() {
            return Ok(String::new());
        }
        let Some(output) = written(&arena, text, file, config, repairs)? else {
            let is_unchanged = text == source_text;
            return Ok(if is_unchanged { source } else { text }.to_owned());
        };
        (text, file) = output;
    }
    Err(FormatError::Unsafe(
        "the result changes on every run".to_owned(),
    ))
}

fn format_with(
    source: &str,
    config: &Configuration,
    repairs: &'static [Repair],
) -> Result<String, FormatError> {
    let text = without_byte_order_mark(source);
    if text.is_empty() {
        return Ok(source.to_owned());
    }
    let arena = Arena::new();
    let output = written(&arena, text, parsed(&arena, text)?, config, repairs)?;
    Ok(output.map_or(text, |(output, _)| output).to_owned())
}

fn written<'a>(
    arena: &'a Arena,
    text: &str,
    file: SourceFileSyntax<'a>,
    config: &Configuration,
    repairs: &'static [Repair],
) -> Result<Option<(&'a str, SourceFileSyntax<'a>)>, FormatError> {
    with_printed(arena, text, file, config, repairs, |transformed, output| {
        if output == text {
            return Ok(None);
        }
        let output = arena.str(&output);
        let file = parse_source_file(arena, output, LanguageMode::Swift6).map_err(|error| {
            FormatError::Unsafe(format!("the result has an error: {}", error.at(output)))
        })?;
        safety::check_same_code(transformed, file.syntax().raw()).map_err(FormatError::Unsafe)?;
        Ok(Some((output, file)))
    })
}

fn with_printed<T>(
    arena: &Arena,
    text: &str,
    file: SourceFileSyntax<'_>,
    config: &Configuration,
    repairs: &'static [Repair],
    finish: impl FnOnce(Raw<'_>, String) -> Result<T, FormatError>,
) -> Result<T, FormatError> {
    let folded = fold_all(file.syntax());
    let context = Context::new(arena, config, text, folded, repairs);
    let transformed = rules::rewrite(&context, folded).raw();
    let tokens = stream::token_stream(&context, arena.root(transformed));
    if !printer::are_tokens_balanced(&tokens) {
        return Err(FormatError::Unsafe("the layout is not balanced".to_owned()));
    }
    let output = printer::print(&context, text, &tokens);
    if arena.has_broken_tree() {
        return Err(FormatError::Unsafe(INCOMPLETE_TREE.to_owned()));
    }
    finish(transformed, output)
}

pub(crate) fn layout(text: &str, config: &Configuration) -> Result<String, FormatError> {
    let arena = Arena::new();
    let file = parsed(&arena, text)?;
    with_printed(&arena, text, file, config, &[], |_, output| Ok(output))
}

fn parsed<'a>(arena: &'a Arena, text: &'a str) -> Result<SourceFileSyntax<'a>, FormatError> {
    parse_source_file(arena, text, LanguageMode::Swift6)
        .map_err(|error| FormatError::InvalidSyntax(error.at(text)))
}

pub fn format_with_rules_only(source: &str, config: &Configuration) -> Result<String, FormatError> {
    with_transformed(source, config, &[], |context, transformed| {
        Ok(context.arena.root(transformed).description())
    })
}

pub fn dump_token_stream(source: &str, config: &Configuration) -> Result<String, FormatError> {
    with_transformed(source, config, &[], |context, transformed| {
        let tokens = stream::token_stream(context, context.arena.root(transformed));
        dump::dump_tokens(config, &tokens).map_err(|error| FormatError::Unsafe(error.to_string()))
    })
}

fn with_transformed(
    source: &str,
    config: &Configuration,
    repairs: &'static [Repair],
    write: impl FnOnce(&Context<'_>, Raw<'_>) -> Result<String, FormatError>,
) -> Result<String, FormatError> {
    let original = source;
    let source = without_byte_order_mark(source);
    if source.is_empty() {
        return Ok(original.to_owned());
    }
    let arena = Arena::new();
    let folded = fold_all(parsed(&arena, source)?.syntax());
    let context = Context::new(&arena, config, source, folded, repairs);
    let transformed = rules::rewrite(&context, folded);
    write(&context, transformed.raw())
}

fn without_byte_order_mark(source: &str) -> &str {
    source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source)
}

#[cfg(test)]
mod tests {
    use super::config::MultilineStringReflowBehavior;
    use super::{Configuration, FormatError, SyntaxError, format};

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
    fn only_the_first_byte_order_mark_goes_away() {
        for source in [
            "\u{feff}\u{feff}let a=1\n",
            "\n\u{feff}let a=1\n",
            " \u{feff}let a=1\n",
        ] {
            assert_eq!(formatted(source), "\u{feff}let a = 1\n");
        }
    }

    #[test]
    fn a_file_of_blank_lines_keeps_one() {
        assert_eq!(formatted("\n\n"), "\n");
    }

    #[test]
    fn spaces_around_a_composition_change_nothing() {
        assert_eq!(formatted("let a: A& B = 1\n"), "let a: A & B = 1\n");
    }

    #[test]
    fn a_string_with_windows_line_breaks_is_formatted() {
        let source = "let  a = \"\"\"\n    b\n\n      c\n    \"\"\"\n";
        assert_eq!(formatted(&source.replace('\n', "\r\n")), formatted(source));
    }

    #[test]
    fn an_ignored_file_keeps_its_carriage_returns() {
        for source in [
            "// swift-format-ignore-file\r\nlet  a = 1\r\n",
            "// swift-format-ignore-file\rlet  a = 1\r",
        ] {
            assert_eq!(formatted(source), source);
        }
        assert_eq!(
            formatted("// swift-format-ignore-file: OrderedImports\r\nlet  a = 1\r\n"),
            "// swift-format-ignore-file: OrderedImports\nlet a = 1\n"
        );
    }

    #[test]
    fn an_escaped_carriage_return_of_a_regular_expression_is_not_lost() {
        let source = "let a = #/\r\n  b\\\r\n/#\r\n";
        let result = format(source, &Configuration::default());
        assert!(matches!(result, Err(FormatError::Unsafe(_))));
        assert_eq!(
            formatted("// a.b/#/c\r\nlet  t = \"\"\"\r\n  x \\\r\n  y\r\n  \"\"\"\r\n"),
            "// a.b/#/c\nlet t = \"\"\"\n  x \\\n  y\n  \"\"\"\n"
        );
    }

    #[test]
    fn a_file_that_ignores_only_some_code_is_formatted_with_windows_line_ends() {
        for source in [
            "// swift-format-ignore-file: X\nimport A\n\nlet  a = 1\n// swift-format-ignore\nlet   c = 1\n",
            "// swift-format-ignore-file: NoBlockComments\nlet a = 1 // x\nlet  b = 2 /* c */\nlet c = f { a in\n b()\n c()\n}\n",
            "import A\n\n// swift-format-ignore-file\n\nlet  a = 1\nlet  b = 2\n",
        ] {
            let expected = formatted(source);
            assert_eq!(formatted(&source.replace('\n', "\r\n")), expected);
            assert_eq!(formatted(&source.replace('\n', "\r")), expected);
        }
    }

    #[test]
    fn every_carriage_return_is_a_line_break() {
        let source = "import B\r\r/// Doc\rlet a = \"\"\"\r\n  b\r\r\n  c\r  \"\"\"\n";
        let expected = "import B\n\n/// Doc\nlet a = \"\"\"\n  b\n\n  c\n  \"\"\"\n";
        assert_eq!(formatted(source), expected);
    }

    #[test]
    fn windows_line_ends_give_the_same_result() {
        for source in [
            "import B\n\n// MARK: - Item\n\n/// Doc of item.\nstruct Item {\n  let a = 1\n}\n\n/// Doc of other.\nstruct Other {}\n",
            "struct S {\n    var description: String {\n        \"\"\"\n        /* Type at \\(range) */\n        \\(tokens.string)\n\n        b\n        \"\"\"\n    }\n}\n",
        ] {
            assert_eq!(formatted(&source.replace('\n', "\r\n")), formatted(source));
        }
    }

    #[test]
    fn a_returned_operator_that_has_a_value_stays() {
        for source in [
            "func a(b: B) -> Int? {\n  return b += {}\n}\n",
            "var a: Int? {\n  return b += {}\n}\n",
            "let a = {\n  return b += {}\n}\n",
            "let a = {\n  return b?.c = 1\n}\n",
            "let a = {\n  return b?[\"c\"] = 1\n}\n",
        ] {
            assert_eq!(formatted(source), source);
        }
        for start in [
            "func a()",
            "func a() -> Swift.Void",
            "var a: Void",
            "init()",
        ] {
            let source = format!("{start} {{\n  return b += 1\n}}\n");
            let expected = format!("{start} {{\n  b += 1\n  return\n}}\n");
            assert_eq!(formatted(&source), expected);
        }
    }

    #[test]
    fn case_patterns_keep_their_labels() {
        assert_eq!(
            formatted("switch a {\ncase let .m(b, c: c): break\ncase .n(d: let d): break\n}\n"),
            "switch a {\ncase .m(let b, c: let c): break\ncase .n(d: let d): break\n}\n"
        );
    }

    #[test]
    fn attributes_in_conditions_keep_their_lines() {
        for source in [
            "#if A\n  @inline(always)\n#else\n  @inline(__always)\n#endif\n@inlinable\nfunc f() {}\n",
            "#if A\n  @preconcurrency\n#endif\nimport B\nimport C\n",
            "#if A\n  @preconcurrency\n#elseif B\n  @testable @_spi(C)\n#endif\n@_exported import B\n",
            "struct A {\n  #if A\n    @objc\n  #endif\n  @B\n  var a: Int\n}\n",
            "#if A\n#else\n  // Note\n  @_spi(C)\n#endif\nimport B\n",
            "#if A\n  // Note\n#elseif B\n#else\n  @_spi(C)\n#endif\n\nimport B\n",
            "#if A\n  @objc\n#else\n#endif\n@B\nfunc f() {}\n",
            "#if A\n  @objc\n\n#else\n\n  // Note\n#endif\nfunc f() {}\n",
        ] {
            assert_eq!(formatted(source), source);
        }
    }

    #[test]
    fn a_comment_does_not_join_the_first_line_of_a_script() {
        for comment in ["// one", "/* one */", "/*\n one\n */"] {
            let source = format!("#!/usr/bin/swift\n{comment}\nimport A\n");
            assert_eq!(formatted(&source), source);
        }
    }

    #[test]
    fn a_long_range_does_not_become_two_statements() {
        let (short, long) = (
            "a.lowerBound + aLongName",
            "anotherValue.lowerBound + another",
        );
        for operator in ["...", "..<"] {
            assert_eq!(
                formatted(&format!(
                    "let range = ({short} + {long}){operator}({short} - 1)\n"
                )),
                format!("let range =\n  ({short} + {long})...({short} - 1)\n")
                    .replace("...", operator)
            );
        }
    }

    #[test]
    fn a_range_next_to_a_comment_keeps_its_spaces() {
        for source in [
            "for a in 1 /* one */ ..< end {}\n",
            "let a = b[1 /* one */ ... c]\nlet d = 1...2\n",
            "let a = 1 ... /* two */ 2\n",
        ] {
            assert_eq!(formatted(source), source);
        }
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
            Err(FormatError::InvalidSyntax(SyntaxError {
                line: 2,
                column: 5,
                message: "expected pattern".to_owned(),
            }))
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
