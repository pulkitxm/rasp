/*! What the command line tool does with one file, ported from
`clang/tools/clang-format/ClangFormat.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::path::Path;

use crate::budget;
use crate::config::{is_ignored, language_name, style_for_file};
use crate::include_sorter::sort_includes;
use crate::line_formatter::FormattingAttemptStatus;
use crate::passes::internal_reformat;
use crate::style::{FormatStyle, LanguageKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Formatted(String),
    Ignored,
}

#[must_use]
pub fn invalid_byte_order_mark(code: &[u8]) -> Option<&'static str> {
    Some(match code {
        [0x00, 0x00, 0xFE, 0xFF, ..] => "UTF-32 (BE)",
        [0xFF, 0xFE, 0x00, 0x00, ..] => "UTF-32 (LE)",
        [0xFE, 0xFF, ..] => "UTF-16 (BE)",
        [0xFF, 0xFE, ..] => "UTF-16 (LE)",
        [0x2B, 0x2F, 0x76, ..] => "UTF-7",
        [0xF7, 0x64, 0x4C, ..] => "UTF-1",
        [0xDD, 0x73, 0x66, 0x73, ..] => "UTF-EBCDIC",
        [0x0E, 0xFE, 0xFF, ..] => "SCSU",
        [0xFB, 0xEE, 0x28, ..] => "BOCU-1",
        [0x84, 0x31, 0x95, 0x33, ..] => "GB-18030",
        _ => return None,
    })
}

const CONFLICT: &str = "the changes contradict each other, the file is left as it is";

pub fn format_with_style(
    style: &FormatStyle,
    code: &str,
    file_name: &str,
) -> Result<String, String> {
    if style.disable_format {
        return Ok(code.to_owned());
    }
    if i32::try_from(code.len()).is_err() {
        return Err("the file is too large to format".to_owned());
    }
    let includes = sort_includes(style, code, file_name);
    let sorted = if includes.is_empty() {
        None
    } else {
        let Some(sorted) = includes.apply(code) else {
            return Err(CONFLICT.to_owned());
        };
        Some(sorted)
    };
    let code = sorted.as_deref().unwrap_or(code);
    let mut status = FormattingAttemptStatus {
        format_complete: true,
        line: 0,
        level_overflow: false,
    };
    let (changes, _) = internal_reformat(style, code, 0, 0, 0, file_name, Some(&mut status));
    if let Some(spent) = budget::spent() {
        return Err(format!("the formatter {spent}"));
    }
    if status.level_overflow {
        return Err(format!(
            "the nesting around line {} has no valid level, the file is left as it is",
            status.line
        ));
    }
    if changes.is_empty() {
        return Ok(code.to_owned());
    }
    changes.apply(code).ok_or_else(|| CONFLICT.to_owned())
}

pub fn resolve(path: &Path, code: &str) -> Result<Option<FormatStyle>, String> {
    if is_ignored(path)? {
        return Ok(None);
    }
    if let Some(mark) = invalid_byte_order_mark(code.as_bytes()) {
        return Err(format!(
            "error: encoding with unsupported byte order mark \"{mark}\" detected."
        ));
    }
    if path.as_os_str().is_empty() {
        return Err("error: empty filenames are not allowed".to_owned());
    }
    let mut style = style_for_file(path, code)?;
    style.may_be_c = style.language == LanguageKind::C
        || path
            .extension()
            .is_some_and(|extension| extension == "h" || extension == "m");
    if !style.disable_format
        && !matches!(
            style.language,
            LanguageKind::C
                | LanguageKind::Cpp
                | LanguageKind::ObjC
                | LanguageKind::Proto
                | LanguageKind::TextProto
        )
    {
        return Err(format!(
            "error: formatting {} is not supported",
            language_name(style.language)
        ));
    }
    Ok(Some(style))
}

pub fn format_once(path: &Path, code: &str) -> Result<Outcome, String> {
    if code.is_empty() {
        return Ok(Outcome::Formatted(String::new()));
    }
    resolve(path, code)?.map_or(Ok(Outcome::Ignored), |style| {
        format_with_style(&style, code, &path.to_string_lossy()).map(Outcome::Formatted)
    })
}
