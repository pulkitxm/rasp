use std::borrow::Cow;
use std::collections::HashSet;

use anyhow::{Result, anyhow, bail};
use biome_formatter::{
    AttributePosition, BracketSameLine, BracketSpacing, DelimiterSpacing, Expand, IndentStyle,
    IndentWidth, LineEnding, LineWidth, QuoteStyle, TrailingNewline,
};
use biome_js_formatter::context::{
    ArrowParentheses, JsFormatOptions, OperatorLinebreak, QuoteProperties, Semicolons,
    TrailingCommas,
};
use biome_js_parser::JsParserOptions;
use biome_languages::javascript::LanguageVariant;
use biome_languages::{CssFileSource, JsFileSource, JsonFileSource};
use camino::Utf8Path;

use super::Group;
use super::options::{
    ArrowParens, EndOfLine, OperatorPosition, Options, QuoteProps, TrailingComma,
};

pub(crate) const fn handles(group: Group, ext: &str) -> bool {
    match group {
        Group::Script | Group::Json | Group::Graphql => true,
        Group::Css => matches!(ext.as_bytes(), b"css"),
        _ => false,
    }
}

struct Common {
    indent_style: IndentStyle,
    indent_width: IndentWidth,
    line_width: LineWidth,
    line_ending: LineEnding,
    bracket_spacing: BracketSpacing,
    expand: Expand,
    delimiter_spacing: DelimiterSpacing,
    trailing_newline: TrailingNewline,
}

fn common(options: &Options, text: &str) -> Common {
    let line_ending = match options.end_of_line {
        Some(EndOfLine::Crlf) => LineEnding::Crlf,
        Some(EndOfLine::Cr) => LineEnding::Cr,
        Some(EndOfLine::Auto) if text.contains("\r\n") => LineEnding::Crlf,
        _ => LineEnding::Lf,
    };
    Common {
        indent_style: if options.use_tabs.unwrap_or(true) {
            IndentStyle::Tab
        } else {
            IndentStyle::Space
        },
        indent_width: options
            .tab_width
            .and_then(|w| IndentWidth::try_from(w).ok())
            .unwrap_or_default(),
        line_width: options
            .print_width
            .and_then(|w| LineWidth::try_from(w).ok())
            .unwrap_or_default(),
        line_ending,
        bracket_spacing: BracketSpacing::from(options.bracket_spacing.unwrap_or(true)),
        expand: match options.expand {
            Some(super::options::Expand::Always) => Expand::Always,
            Some(super::options::Expand::Never) => Expand::Never,
            _ => Expand::Auto,
        },
        delimiter_spacing: DelimiterSpacing::from(options.delimiter_spacing.unwrap_or(false)),
        trailing_newline: TrailingNewline::from(options.trailing_newline.unwrap_or(true)),
    }
}

const fn quote(single: Option<bool>) -> QuoteStyle {
    if matches!(single, Some(true)) {
        QuoteStyle::Single
    } else {
        QuoteStyle::Double
    }
}

pub(crate) fn format(path: &str, group: Group, options: &Options, text: &str) -> Result<String> {
    let path = Utf8Path::new(path);
    match group {
        Group::Script => script(path, options, text),
        Group::Json => json(path, options, text),
        Group::Css => css(path, options, text),
        Group::Graphql => graphql(options, text),
        _ => bail!("biome does not format {path}"),
    }
}

fn script(path: &Utf8Path, options: &Options, text: &str) -> Result<String> {
    let mut source = JsFileSource::try_from(path).map_err(|e| anyhow!("{e:?}"))?;
    if source.variant() == LanguageVariant::Standard && !source.is_typescript() {
        source = source.with_variant(LanguageVariant::Jsx);
    }
    script_as(path, source, options, text)
}

fn with_newlines(text: &str) -> Cow<'_, str> {
    if text.split("\r\n").any(|part| part.contains('\r')) {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

pub(super) fn script_as(
    path: &Utf8Path,
    source: JsFileSource,
    options: &Options,
    text: &str,
) -> Result<String> {
    let parser = JsParserOptions {
        parse_class_parameter_decorators: options.parameter_decorators == Some(true),
    };
    let parsed = biome_js_parser::parse(&with_newlines(text), source, parser);
    if parsed.has_errors() {
        bail!("biome could not parse {path}");
    }
    let c = common(options, text);
    let format = JsFormatOptions::new(source)
        .with_indent_style(c.indent_style)
        .with_indent_width(c.indent_width)
        .with_line_width(c.line_width)
        .with_line_ending(c.line_ending)
        .with_trailing_newline(c.trailing_newline)
        .with_delimiter_spacing(c.delimiter_spacing)
        .with_bracket_spacing(c.bracket_spacing)
        .with_expand(c.expand)
        .with_quote_style(quote(options.single_quote))
        .with_jsx_quote_style(quote(options.jsx_single_quote))
        .with_quote_properties(match options.quote_props {
            Some(QuoteProps::Preserve) => QuoteProperties::Preserve,
            _ => QuoteProperties::AsNeeded,
        })
        .with_trailing_commas(match options.trailing_comma {
            Some(TrailingComma::None) => TrailingCommas::None,
            Some(TrailingComma::Es5) => TrailingCommas::Es5,
            _ => TrailingCommas::All,
        })
        .with_semicolons(if options.semi == Some(false) {
            Semicolons::AsNeeded
        } else {
            Semicolons::Always
        })
        .with_arrow_parentheses(match options.arrow_parens {
            Some(ArrowParens::Avoid) => ArrowParentheses::AsNeeded,
            _ => ArrowParentheses::Always,
        })
        .with_bracket_same_line(BracketSameLine::from(
            options.bracket_same_line.unwrap_or(false),
        ))
        .with_attribute_position(if options.single_attribute_per_line == Some(true) {
            AttributePosition::Multiline
        } else {
            AttributePosition::Auto
        })
        .with_operator_linebreak(match options.experimental_operator_position {
            Some(OperatorPosition::Start) => OperatorLinebreak::Before,
            _ => OperatorLinebreak::After,
        });
    let formatted = biome_js_formatter::format_node(format, &parsed.syntax(), Vec::new())?;
    let code = formatted.print()?.into_code();
    if text.contains("//") || text.contains("/*") {
        let mut comments = Vec::new();
        let mut next = parsed.syntax().first_token();
        while let Some(token) = next {
            for trivia in [token.leading_trivia(), token.trailing_trivia()] {
                let found = trivia.pieces().filter_map(|piece| {
                    let line = piece.text().lines().next()?.trim();
                    piece.is_comments().then(|| line.to_owned())
                });
                comments.extend(found);
            }
            next = token.next_token();
        }
        if let Some(comment) = lost_comment(&comments, &code) {
            bail!("the biome style would lose the comment `{comment}` of {path}");
        }
    }
    Ok(code)
}

fn lost_comment<'a>(comments: &'a [String], code: &str) -> Option<&'a str> {
    let mut end = 0;
    let mut found = HashSet::new();
    for comment in comments {
        let from = |start: usize| {
            code.get(start..)
                .unwrap_or_default()
                .match_indices(comment.as_str())
                .map(move |(at, _)| start + at)
                .filter(|at| {
                    let rest = code.get(at + comment.len()..).unwrap_or_default();
                    if comment.ends_with("*/") {
                        true
                    } else if comment.starts_with("/*") {
                        rest.trim_start_matches([' ', '\t'])
                            .starts_with(['\n', '\r'])
                    } else {
                        rest.is_empty() || rest.starts_with(char::is_whitespace)
                    }
                })
        };
        let Some(at) = from(end).chain(from(0)).find(|at| !found.contains(at)) else {
            return Some(comment);
        };
        _ = found.insert(at);
        end = at + comment.len();
    }
    None
}

fn json(path: &Utf8Path, options: &Options, text: &str) -> Result<String> {
    use biome_json_formatter::context::{JsonFormatOptions, TrailingCommas as JsonCommas};
    use biome_json_parser::JsonParserOptions;

    let source = JsonFileSource::try_from(path).unwrap_or_else(|_| JsonFileSource::json());
    let parser = JsonParserOptions {
        allow_comments: options.json_comments == Some(true) || source.allow_comments(),
        allow_trailing_commas: options.json_trailing_commas == Some(true)
            || source.allow_trailing_commas(),
    };
    let parsed = biome_json_parser::parse_json(text, parser);
    if parsed.has_errors() {
        bail!("biome could not parse {path}");
    }
    let mut c = common(options, text);
    if options.expand.is_none() && path.file_name() == Some("package.json") {
        c.expand = Expand::Always;
    }
    let commas = if source.allow_trailing_commas()
        && matches!(options.trailing_comma, Some(TrailingComma::All))
    {
        JsonCommas::All
    } else {
        JsonCommas::None
    };
    let format = JsonFormatOptions::new()
        .with_indent_style(c.indent_style)
        .with_indent_width(c.indent_width)
        .with_line_width(c.line_width)
        .with_line_ending(c.line_ending)
        .with_trailing_newline(c.trailing_newline)
        .with_delimiter_spacing(c.delimiter_spacing)
        .with_bracket_spacing(c.bracket_spacing)
        .with_expand(c.expand)
        .with_trailing_commas(commas);
    let formatted = biome_json_formatter::format_node(format, &parsed.syntax())?;
    Ok(formatted.print()?.into_code())
}

fn css(path: &Utf8Path, options: &Options, text: &str) -> Result<String> {
    use biome_css_formatter::context::CssFormatOptions;
    use biome_css_parser::CssParserOptions;

    let source = CssFileSource::try_from(path).unwrap_or_else(|_| CssFileSource::css());
    let mut parser = CssParserOptions::default();
    if options.css_modules != Some(false) {
        parser = parser.allow_css_modules();
    }
    if options.css_tailwind == Some(true) {
        parser = parser.allow_tailwind_directives();
    }
    if options.css_line_comments == Some(true) {
        parser = parser.allow_wrong_line_comments();
    }
    let parsed = biome_css_parser::parse_css(text, source, parser);
    if parsed.has_errors() {
        bail!("biome could not parse {path}");
    }
    let c = common(options, text);
    let format = CssFormatOptions::new(source)
        .with_indent_style(c.indent_style)
        .with_indent_width(c.indent_width)
        .with_line_width(c.line_width)
        .with_line_ending(c.line_ending)
        .with_trailing_newline(c.trailing_newline)
        .with_delimiter_spacing(c.delimiter_spacing)
        .with_quote_style(quote(options.single_quote));
    let formatted = biome_css_formatter::format_node(format, &parsed.syntax())?;
    Ok(formatted.print()?.into_code())
}

fn graphql(options: &Options, text: &str) -> Result<String> {
    use biome_graphql_formatter::context::GraphqlFormatOptions;

    let parsed = biome_graphql_parser::parse_graphql(text);
    if parsed.has_errors() {
        bail!("biome could not parse graphql");
    }
    let c = common(options, text);
    let format = GraphqlFormatOptions::new()
        .with_indent_style(c.indent_style)
        .with_indent_width(c.indent_width)
        .with_line_width(c.line_width)
        .with_line_ending(c.line_ending)
        .with_trailing_newline(c.trailing_newline)
        .with_bracket_spacing(c.bracket_spacing)
        .with_quote_style(quote(options.single_quote));
    let formatted = biome_graphql_formatter::format_node(format, &parsed.syntax())?;
    Ok(formatted.print()?.into_code())
}

#[cfg(test)]
mod tests {
    use super::lost_comment;

    fn lost(comments: &[&str], code: &str) -> Option<String> {
        let comments: Vec<String> = comments.iter().map(ToString::to_string).collect();
        lost_comment(&comments, code).map(str::to_owned)
    }

    #[test]
    fn a_comment_that_is_gone_is_found() {
        for (comments, code, gone) in [
            (&["// c"][..], "a;\n", "// c"),
            (&["// c", "// c"], "a; // c\n", "// c"),
            (&["// c", "// c d"], "a; // c d\n", "// c d"),
            (&["// c"], "a; // cd\n", "// c"),
            (&["/* c", "/* c */"], "a; /* c */\n", "/* c"),
        ] {
            assert_eq!(lost(comments, code).as_deref(), Some(gone), "{code:?}");
        }
    }

    #[test]
    fn a_comment_that_moved_or_shares_its_line_is_no_loss() {
        for (comments, code) in [
            (&["// c"][..], "a; // c"),
            (&["// c", "// d"], "a; // d // c\n"),
            (&["/* c", "/* c */"], "/* c */ a;\n/* c \r\n d */\n"),
            (&["/* é */", "// é"], "/* é */ a; // é\r\n"),
        ] {
            assert_eq!(lost(comments, code), None, "{code:?}");
        }
    }
}
