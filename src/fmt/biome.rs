use std::borrow::Cow;
use std::collections::HashMap;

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
use biome_js_syntax::{JsSyntaxKind, JsSyntaxToken};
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
    let text = with_newlines(text);
    let parsed = biome_js_parser::parse(&text, source, parser);
    if parsed.has_errors() {
        bail!("biome could not parse {path}");
    }
    let c = common(options, &text);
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
    let after = formatted.print()?.into_code();
    if let Some(comment) = lost_comment(&after, &text, source, parser) {
        bail!("biome would lose the comment `{comment}` of {path}");
    }
    if memchr::memmem::find(text.as_bytes(), b"each").is_some()
        && beside_values(&after, source, parser) != beside_values(&text, source, parser)
    {
        bail!("biome would lose text beside the values of a test table of {path}");
    }
    Ok(after)
}

fn lost_comment(
    after: &str,
    before: &str,
    source: JsFileSource,
    parser: JsParserOptions,
) -> Option<String> {
    if has_the_marks(after, before) {
        return None;
    }
    let mut kept: HashMap<String, usize> = HashMap::new();
    for comment in comments(after, source, parser) {
        *kept.entry(comment).or_default() += 1;
    }
    let lost = comments(before, source, parser)
        .into_iter()
        .find(|comment| match kept.get_mut(comment) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            _ => true,
        })?;
    Some(lost.lines().next().unwrap_or_default().to_owned())
}

fn has_the_marks(after: &str, before: &str) -> bool {
    let mut after = after;
    for mut line in before.lines() {
        while let Some((mark, rest)) = next_mark(line) {
            let Some((_, left)) = after.split_once(mark) else {
                return false;
            };
            (after, line) = (left, rest);
        }
    }
    true
}

fn next_mark(line: &str) -> Option<(&str, &str)> {
    let slashes = line.match_indices('/').map(|(at, _)| at);
    let found = slashes
        .filter_map(|at| line.get(at..))
        .find(|text| text.starts_with("//") || text.starts_with("/*"))?;
    let inside = found.strip_prefix("/*").unwrap_or_default();
    let rest = inside.split_once("*/").map_or("", |(_, rest)| rest);
    let mark = found.strip_suffix(rest)?.trim_end();
    Some((mark, rest))
}

fn tokens(
    text: &str,
    source: JsFileSource,
    parser: JsParserOptions,
) -> impl Iterator<Item = JsSyntaxToken> {
    let parsed = biome_js_parser::parse(&with_newlines(text), source, parser);
    std::iter::successors(parsed.syntax().first_token(), JsSyntaxToken::next_token)
}

fn beside_values(text: &str, source: JsFileSource, parser: JsParserOptions) -> String {
    tokens(text, source, parser)
        .filter(|token| token.kind() == JsSyntaxKind::TEMPLATE_CHUNK)
        .flat_map(|chunk| chunk.text().chars().collect::<Vec<char>>())
        .filter(|c| !c.is_whitespace() && *c != '|')
        .collect()
}

fn comments(text: &str, source: JsFileSource, parser: JsParserOptions) -> Vec<String> {
    let mut found = Vec::new();
    for token in tokens(text, source, parser) {
        for side in [token.leading_trivia(), token.trailing_trivia()] {
            for piece in side.pieces() {
                if piece.is_comments() {
                    let lines: Vec<&str> = piece.text().lines().map(str::trim).collect();
                    found.push(lines.join("\n").trim().to_owned());
                }
            }
        }
    }
    found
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
    use super::*;

    #[test]
    fn a_comment_that_is_gone_is_found_and_a_moved_one_is_not() {
        let before = "let a = 1; // one\n/*\n  two\n */\nlet b = \"/*\"; /* three */\n";
        let moved = "let a = 1;\n/*\n * three */\n/* three */\n/*\ntwo\n*/\nlet b = '/*'; // one\n";
        let source = JsFileSource::js_module();
        let lost = |after: &str| lost_comment(after, before, source, JsParserOptions::default());
        assert_eq!(lost(before), None);
        assert_eq!(lost(moved), None);
        assert_eq!(lost(&moved.replace("// one", "")), Some("// one".into()));
        assert_eq!(
            lost(&moved.replace("/* three */", "")),
            Some("/* three */".into())
        );
        let twice = before.replace("/* three */", "// one");
        let once = lost_comment(before, &twice, source, JsParserOptions::default());
        assert_eq!(once, Some("// one".into()));
    }
}
