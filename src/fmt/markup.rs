use std::borrow::Cow;
use std::num::NonZeroUsize;

use anyhow::{Result, anyhow};
use markup_fmt::Language;
use markup_fmt::config::{
    ClosingTagLineBreakForEmpty, FormatOptions, LanguageOptions, LayoutOptions, LineBreak, Quotes,
    WhitespaceSensitivity,
};

use super::block;
use super::options::{EndOfLine, Options, WhitespaceSensitivity as Sensitivity};

#[derive(Debug, Clone, Copy)]
pub(super) struct At {
    pub(super) width: usize,
    pub(super) column: usize,
}

type Embedded<'a> = dyn Fn(&str, &str, Option<At>) -> Option<Result<String>> + 'a;

pub(super) fn format_svelte(
    text: &str,
    options: &Options,
    embedded: &Embedded<'_>,
) -> Result<String> {
    let mut broken = None;
    let indent = options.svelte_indent_script_and_style.unwrap_or(true);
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
            closing_bracket_same_line: options.bracket_same_line.unwrap_or(false),
            closing_tag_line_break_for_empty: ClosingTagLineBreakForEmpty::Never,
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
            ignore_comment_directive: "prettier-ignore".to_owned(),
            ..LanguageOptions::default()
        },
    };
    let formatted = markup_fmt::format_text(text, Language::Svelte, &format, |code, hints| {
        let at = hints.start_column.map(|column| At {
            width: hints.print_width,
            column,
        });
        Ok(match embedded(hints.ext, code, at) {
            Some(Ok(formatted)) => Cow::Owned(formatted),
            Some(Err(error)) if broken.is_none() && !hints.attr => {
                broken = in_its_place(text, code, hints.ext, embedded, error);
                Cow::Borrowed(code)
            }
            _ => Cow::Borrowed(code),
        })
    })
    .map_err(|e| anyhow!("{e:?}"))?;
    if let Some(error) = broken {
        return Err(error);
    }
    Ok(if formatted.contains('\0') && !text.contains('\0') {
        formatted.replace('\0', "")
    } else {
        formatted
    })
}

fn in_its_place(
    text: &str,
    code: &str,
    ext: &str,
    embedded: &Embedded<'_>,
    error: anyhow::Error,
) -> Option<anyhow::Error> {
    let bodies = block::holding(text, block::tag_of(ext), code);
    if bodies
        .first()
        .is_some_and(|body| block::is_foreign(text, body))
    {
        return None;
    }
    let placed = bodies.into_iter().find_map(|body| {
        let blank = |c: char| match c {
            '\n' => "\n".to_owned(),
            _ => " ".repeat(c.len_utf8()),
        };
        let mut placed: String = text.get(..body.start)?.chars().map(blank).collect();
        placed.push_str(text.get(body)?);
        embedded(ext, &placed, None)?.err()
    });
    Some(placed.unwrap_or(error))
}
