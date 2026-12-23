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
    if let Some(text) = text.strip_prefix('\u{feff}') {
        return Ok(format!(
            "\u{feff}{}",
            format_svelte(text, options, embedded)?
        ));
    }
    let mut broken = None;
    let own = std::cell::LazyCell::new(|| block::Own::of(text));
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
            Some(Ok(formatted)) => Cow::Owned(keeps_script_open(code, formatted)),
            Some(Err(error)) if broken.is_none() && !hints.attr => {
                broken = in_its_place(&own, text, code, hints.ext, embedded, error);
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

fn script_ends(code: &str) -> Vec<usize> {
    const END: &str = "/script";
    code.match_indices('<')
        .map(|(at, _)| at + 1)
        .filter(|at| {
            code.get(*at..at + END.len())
                .is_some_and(|name| name.eq_ignore_ascii_case(END))
        })
        .collect()
}

fn keeps_script_open(code: &str, mut formatted: String) -> String {
    let ends = script_ends(&formatted);
    if !ends.is_empty() && script_ends(code).is_empty() {
        for at in ends.into_iter().rev() {
            formatted.insert(at, '\\');
        }
    }
    formatted
}

fn in_its_place(
    own: &block::Own<'_>,
    text: &str,
    code: &str,
    ext: &str,
    embedded: &Embedded<'_>,
    error: anyhow::Error,
) -> Option<anyhow::Error> {
    let tag = block::tag_of(ext);
    let body = own.body(tag, code)?;
    let mut placed = block::blanked(text.get(..body.start)?);
    placed.push_str(text.get(body)?);
    let placed = embedded(ext, &placed, None).and_then(Result::err);
    Some(placed.unwrap_or(error))
}
