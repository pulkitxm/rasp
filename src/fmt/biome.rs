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
use biome_js_syntax::JsSyntaxNode;
use biome_languages::javascript::LanguageVariant;
use biome_languages::{CssFileSource, JsFileSource, JsonFileSource};
use camino::Utf8Path;

use self::kept::{Guarded, Signs, lost_comment, with_newlines};
use super::Group;
use super::options::{
    ArrowParens, EndOfLine, OperatorPosition, Options, QuoteProps, TrailingComma,
};

mod kept;

pub(super) use self::kept::Lost;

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
    script_as("", source, options, text)
}

const NO_TAILWIND: &str = "Tailwind-specific syntax is disabled";
const ALLOW_TAILWIND: &str = "set `tailwindDirectives` to true under `css.parser` in biome.json, or `css_tailwind = true` beside `style = \"biome\"` under [fmt]";

fn refused(text: &str, first: Option<(String, Option<usize>)>) -> anyhow::Error {
    let Some((message, offset)) = first else {
        return anyhow!("biome could not parse it");
    };
    let message = message.trim_end().trim_end_matches('.');
    let place = offset.map_or_else(
        || message.to_owned(),
        |offset| super::oxc::located(message, offset, text),
    );
    if message == NO_TAILWIND {
        anyhow!("{place}; {ALLOW_TAILWIND}")
    } else {
        anyhow!("{place}")
    }
}

macro_rules! first_error {
    ($parsed:expr) => {
        $parsed.diagnostics().first().map(|error| {
            let start = error.span().map(|span| usize::from(span.start()));
            (error.message.to_string(), start)
        })
    };
}

pub(super) fn script_as(
    before: &str,
    source: JsFileSource,
    options: &Options,
    text: &str,
) -> Result<String> {
    let parser = JsParserOptions {
        parse_class_parameter_decorators: options.parameter_decorators == Some(true),
    };
    let parse = |text: &str| biome_js_parser::parse(text, source, parser);
    let read = with_newlines(text);
    let parsed = parse(&read);
    if parsed.has_errors() {
        let first = first_error!(parsed)
            .map(|(message, start)| (message, start.map(|start| before.len() + start)));
        return Err(refused(&format!("{before}{read}"), first));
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
    let print = |root: &JsSyntaxNode| -> Result<String> {
        let formatted = biome_js_formatter::format_node(format.clone(), root, Vec::new())?;
        Ok(formatted.print()?.into_code())
    };
    let root = parsed.syntax();
    let after = print(&root)?;
    if after == text {
        return Ok(after);
    }
    let lost_from = |after: &str| {
        lost_comment(Signs::Script, &read, &root, after, |text| {
            parse(text).syntax()
        })
    };
    let Some(lost) = lost_from(&after).or_else(|| kept::text_beside_values(&read, &root)) else {
        return Ok(after);
    };
    let Some(guarded) = Guarded::new(&read, &root) else {
        return Err(lost.into());
    };
    let again = parse(&guarded.text);
    if again.has_errors() {
        return Err(lost.into());
    }
    let Some(after) = guarded.without_marks(&print(&again.syntax())?) else {
        return Err(lost.into());
    };
    if let Some(lost) = lost_from(&after) {
        return Err(lost.into());
    }
    let result = parse(&with_newlines(&after));
    if result.has_errors() || !kept::same_text_beside_values(&root, &result.syntax()) {
        return Err(lost.into());
    }
    Ok(after)
}

fn checked(after: String, text: &str, lost: impl FnOnce(&str) -> Option<Lost>) -> Result<String> {
    if after != text
        && let Some(lost) = lost(&after)
    {
        return Err(lost.into());
    }
    Ok(after)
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
    let parse = |text: &str| biome_json_parser::parse_json(text, parser);
    let parsed = parse(text);
    if parsed.has_errors() {
        return Err(refused(text, first_error!(parsed)));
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
    let root = parsed.syntax();
    let formatted = biome_json_formatter::format_node(format, &root)?;
    let after = formatted.print()?.into_code();
    checked(after, text, |after| {
        lost_comment(Signs::Slashes, text, &root, after, |text| {
            parse(text).syntax()
        })
    })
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
    let parse = |text: &str| biome_css_parser::parse_css(text, source, parser);
    let parsed = parse(text);
    if parsed.has_errors() {
        return Err(refused(text, first_error!(parsed)));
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
    let root = parsed.syntax();
    let formatted = biome_css_formatter::format_node(format, &root)?;
    let after = formatted.print()?.into_code();
    checked(after, text, |after| {
        lost_comment(Signs::Slashes, text, &root, after, |text| {
            parse(text).syntax()
        })
    })
}

fn graphql(options: &Options, text: &str) -> Result<String> {
    use biome_graphql_formatter::context::GraphqlFormatOptions;

    let parse = biome_graphql_parser::parse_graphql;
    let parsed = parse(text);
    if parsed.has_errors() {
        return Err(refused(text, first_error!(parsed)));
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
    let root = parsed.syntax();
    let formatted = biome_graphql_formatter::format_node(format, &root)?;
    let after = formatted.print()?.into_code();
    checked(after, text, |after| {
        lost_comment(Signs::Hash, text, &root, after, |text| parse(text).syntax())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_that_is_gone_is_found_and_a_moved_one_is_not() {
        let before = "let a = 1; // one\n/*\n  two\n */\nlet b = \"/*\"; /* three */\n";
        let moved = "let a = 1;\n/*\n * three */\n/* three */\n/*\ntwo\n*/\nlet b = '/*'; // one\n";
        let tree = |text: &str| {
            let options = JsParserOptions::default();
            biome_js_parser::parse(text, JsFileSource::js_module(), options).syntax()
        };
        let lost = |after: &str, before: &str| {
            let root = tree(before);
            lost_comment(Signs::Script, before, &root, after, tree).map(|lost| lost.to_string())
        };
        assert_eq!(lost(before, before), None);
        assert_eq!(lost(moved, before), None);
        for (comment, line) in [("// one", 1), ("/* three */", 5)] {
            let said = lost(&moved.replace(comment, ""), before).unwrap();
            assert!(
                said.contains(&format!("the comment `{comment}` on line {line}")),
                "{said}"
            );
        }
        let twice = before.replace("/* three */", "// one");
        assert!(lost(before, &twice).unwrap().contains("`// one`"));
    }
}
