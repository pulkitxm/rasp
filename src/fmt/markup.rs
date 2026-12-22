use std::borrow::Cow;
use std::num::NonZeroUsize;

use anyhow::{Result, anyhow};
use markup_fmt::Expressions;
use markup_fmt::config::{
    ClosingTagLineBreakForEmpty, FormatOptions, LanguageOptions, LayoutOptions, LineBreak, Quotes,
    WhitespaceSensitivity,
};

use super::options::{EndOfLine, Options, WhitespaceSensitivity as Sensitivity};

#[derive(Debug, Clone, Copy)]
pub(super) struct At {
    pub(super) width: usize,
    pub(super) column: Option<usize>,
}

type Embedded<'a> = dyn Fn(&str, &str, At) -> Option<String> + 'a;

pub(super) fn format_svelte(
    text: &str,
    options: &Options,
    embedded: &Embedded<'_>,
    expressions: &dyn Expressions,
) -> Result<String> {
    const MARK: char = '\u{feff}';
    if let Some(unmarked) = text.strip_prefix(MARK) {
        let mut formatted = format_svelte(unmarked, options, embedded, expressions)?;
        formatted.insert(0, MARK);
        return Ok(formatted);
    }
    let indent = options.svelte_indent_script_and_style.unwrap_or(true);
    let shorthand = Some(options.svelte_allow_shorthand.unwrap_or(true));
    let bracket_same_line = options.bracket_same_line.unwrap_or(false);
    let format = FormatOptions {
        layout: LayoutOptions {
            print_width: usize::from(options.print_width_or(80)),
            use_tabs: options.tabs(),
            indent_width: usize::from(options.tab_width_or(2)),
            line_break: match options.line_ending_for(text) {
                EndOfLine::Crlf => LineBreak::Crlf,
                _ => LineBreak::Lf,
            },
        },
        language: LanguageOptions {
            quotes: Quotes::Double,
            script_indent: indent,
            style_indent: indent,
            closing_bracket_same_line: bracket_same_line,
            closing_tag_line_break_for_empty: if bracket_same_line {
                ClosingTagLineBreakForEmpty::Fit
            } else {
                ClosingTagLineBreakForEmpty::Never
            },
            max_attrs_per_line: options
                .single_attribute_per_line
                .unwrap_or(false)
                .then_some(NonZeroUsize::MIN),
            whitespace_sensitivity: match options.html_whitespace_sensitivity {
                Some(Sensitivity::Strict) => WhitespaceSensitivity::Strict,
                Some(Sensitivity::Ignore) => WhitespaceSensitivity::Ignore,
                _ => WhitespaceSensitivity::Css,
            },
            html_void_self_closing: Some(true),
            svelte_attr_shorthand: shorthand,
            svelte_directive_shorthand: shorthand,
            ignore_comment_directive: "prettier-ignore".to_owned(),
            ..LanguageOptions::default()
        },
    };
    let formatted = markup_fmt::format_svelte(text, &format, expressions, |code, hints| {
        let at = At {
            width: hints.print_width,
            column: hints.start_column,
        };
        Ok(embedded(hints.ext, code, at).map_or(Cow::Borrowed(code), Cow::Owned))
    })
    .map_err(|e| anyhow!("{e:?}"))?;
    Ok(if formatted.contains('\0') && !text.contains('\0') {
        formatted.replace('\0', "")
    } else {
        formatted
    })
}
