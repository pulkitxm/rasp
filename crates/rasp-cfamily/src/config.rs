/*! Style files and how they are found, ported from `clang/lib/Format/Format.cpp` of LLVM
23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf, is_separator};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use rustc_hash::{FxHashMap, FxHashSet};

pub use crate::match_path::is_ignored;
use crate::match_path::{absolute_path, remove_dots};
use crate::passes::is_likely_objc_header;
use crate::presets::{
    apply_predefined_style, expand_presets_brace_wrapping, expand_presets_space_before_parens,
    expand_presets_spaces_in_parens, llvm_style, no_style,
};
use crate::style::{
    BinPackArgumentsStyle, FormatStyle, LanguageKind, QualifierAlignmentStyle, TrailingCommaStyle,
};
use crate::yaml::{Input, Output, Yaml};

const COMMAND_LINE: &str = "<command-line>";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    Error,
    Unsuitable,
    BinPackTrailingCommaConflict,
    InvalidQualifierSpecified,
    DuplicateQualifierSpecified,
    MissingQualifierType,
    MissingQualifierOrder,
}

impl ParseError {
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Error => "Invalid argument",
            Self::Unsuitable => "Unsuitable",
            Self::BinPackTrailingCommaConflict => {
                "trailing comma insertion cannot be used with bin packing"
            }
            Self::InvalidQualifierSpecified => "Invalid qualifier specified in QualifierOrder",
            Self::DuplicateQualifierSpecified => "Duplicate qualifier specified in QualifierOrder",
            Self::MissingQualifierType => "Missing type in QualifierOrder",
            Self::MissingQualifierOrder => "Missing QualifierOrder",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub kind: ParseError,
    pub diagnostics: String,
}

impl From<ParseError> for ConfigError {
    fn from(kind: ParseError) -> Self {
        Self {
            kind,
            diagnostics: String::new(),
        }
    }
}

fn validate_qualifier_order(style: &FormatStyle) -> Result<(), ParseError> {
    let order = &style.qualifier_order;
    if order.is_empty() {
        return Err(ParseError::MissingQualifierOrder);
    }
    if order.iter().any(|qualifier| {
        !matches!(
            qualifier.as_str(),
            "type"
                | "const"
                | "volatile"
                | "static"
                | "inline"
                | "constexpr"
                | "restrict"
                | "friend"
        )
    }) {
        return Err(ParseError::InvalidQualifierSpecified);
    }
    if order.iter().collect::<FxHashSet<_>>().len() != order.len() {
        return Err(ParseError::DuplicateQualifierSpecified);
    }
    if !order.iter().any(|qualifier| qualifier == "type") {
        return Err(ParseError::MissingQualifierType);
    }
    Ok(())
}

fn read_styles(
    config: &[u8],
    name: &str,
    context: &FormatStyle,
    allow_unknown_options: bool,
) -> Result<Vec<FormatStyle>, ConfigError> {
    let mut styles: Vec<FormatStyle> = Vec::new();
    let mut input = Input::new(config, name, context.language, allow_unknown_options);
    while input.set_current_document() {
        let mut style = match styles.first() {
            Some(first) if first.language == LanguageKind::None => first.clone(),
            _ => FormatStyle {
                language: LanguageKind::None,
                ..context.clone()
            },
        };
        style.yamlize(&mut input);
        styles.push(style);
        if input.error() {
            break;
        }
        input.next_document();
    }
    if input.error() {
        return Err(ConfigError {
            kind: ParseError::Error,
            diagnostics: input.into_diagnostics(),
        });
    }
    Ok(styles)
}

fn has_repeated_language(styles: &[FormatStyle]) -> bool {
    styles.iter().enumerate().skip(1).any(|(index, style)| {
        style.language == LanguageKind::None
            || styles
                .iter()
                .take(index)
                .any(|other| other.language == style.language)
    })
}

fn position_for_language(
    styles: &[FormatStyle],
    language: LanguageKind,
    is_dot_h_file: bool,
) -> Option<usize> {
    let find = |language| styles.iter().position(|style| style.language == language);
    find(language).or_else(|| {
        if styles.first()?.language == LanguageKind::None {
            Some(0)
        } else if is_dot_h_file && language == LanguageKind::Cpp {
            find(LanguageKind::C)
        } else if !is_dot_h_file && language == LanguageKind::C {
            find(LanguageKind::Cpp)
        } else {
            None
        }
    })
}

pub fn parse_configuration(
    config: &[u8],
    name: &str,
    style: &mut FormatStyle,
    allow_unknown_options: bool,
    is_dot_h_file: bool,
) -> Result<(), ConfigError> {
    if config
        .iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r'))
    {
        return Ok(());
    }
    let language = style.language;
    style.style_set = None;
    let mut styles = read_styles(config, name, style, allow_unknown_options)?;
    if styles.is_empty() {
        return Ok(());
    }
    if has_repeated_language(&styles) {
        return Err(ParseError::Error.into());
    }
    let position =
        position_for_language(&styles, language, is_dot_h_file).ok_or(ParseError::Unsuitable)?;

    *style = styles.swap_remove(position);
    if position == 0 {
        if style.language == LanguageKind::None {
            style.language = language;
        }
        style.style_set = Some(Arc::new(vec![(style.language, style.clone())]));
    }

    if style.insert_trailing_commas != TrailingCommaStyle::None
        && matches!(
            style.pack_arguments.bin_pack,
            BinPackArgumentsStyle::BinPack | BinPackArgumentsStyle::UseBreakAfter
        )
    {
        return Err(ParseError::BinPackTrailingCommaConflict.into());
    }
    if style.qualifier_alignment != QualifierAlignmentStyle::Leave {
        validate_qualifier_order(style)?;
    }
    Ok(())
}

#[must_use]
pub fn dump_config(style: &FormatStyle) -> String {
    let mut style = style.clone();
    expand_presets_brace_wrapping(&mut style);
    expand_presets_space_before_parens(&mut style);
    expand_presets_spaces_in_parens(&mut style);
    let mut output = Output::new();
    output.begin_documents();
    style.yamlize(&mut output);
    output.finish()
}

fn without_template_suffix(file_name: &str) -> &str {
    file_name
        .strip_suffix(".in")
        .or_else(|| file_name.strip_suffix(".template"))
        .unwrap_or(file_name)
}

#[must_use]
pub fn language_by_file_name(file_name: &str) -> LanguageKind {
    let name = without_template_suffix(file_name);
    match name.rsplit_once('.') {
        Some((_, "c")) => return LanguageKind::C,
        Some((_, "java")) => return LanguageKind::Java,
        Some((_, "m" | "mm")) => return LanguageKind::ObjC,
        _ => {}
    }
    let lower = name.to_ascii_lowercase();
    let ends_with = |suffixes: &[&str]| suffixes.iter().any(|suffix| lower.ends_with(suffix));
    if ends_with(&[".js", ".mjs", ".cjs", ".ts"]) {
        LanguageKind::JavaScript
    } else if ends_with(&[".proto", ".protodevel"]) {
        LanguageKind::Proto
    } else if ends_with(&[".txtpb", ".textpb", ".pb.txt", ".textproto", ".asciipb"]) {
        LanguageKind::TextProto
    } else if ends_with(&[".td"]) {
        LanguageKind::TableGen
    } else if ends_with(&[".cs"]) {
        LanguageKind::CSharp
    } else if ends_with(&[".json", ".ipynb"]) {
        LanguageKind::Json
    } else if ends_with(&[".sv", ".svh", ".v", ".vh"]) {
        LanguageKind::Verilog
    } else {
        LanguageKind::Cpp
    }
}

fn line_comment_end(bytes: &[u8]) -> usize {
    let mut start = 0;
    while let Some(index) = bytes
        .iter()
        .skip(start)
        .position(|byte| matches!(byte, b'\n' | b'\r'))
    {
        let end = start + index;
        let before = bytes
            .iter()
            .take(end)
            .rfind(|byte| !matches!(byte, b' ' | b'\t' | 0x0B | 0x0C));
        if before != Some(&b'\\') {
            return end;
        }
        let is_pair = matches!(bytes.get(end..end + 2), Some(b"\r\n" | b"\n\r"));
        start = end + 1 + usize::from(is_pair);
    }
    bytes.len()
}

fn escaped_new_line_length(bytes: &[u8]) -> Option<usize> {
    let rest = bytes.strip_prefix(b"\\")?;
    let blanks = rest
        .iter()
        .take_while(|byte| matches!(byte, b' ' | b'\t' | 0x0B | 0x0C))
        .count();
    match rest.get(blanks..) {
        Some([b'\r', b'\n', ..] | [b'\n', b'\r', ..]) => Some(blanks + 3),
        Some([b'\r' | b'\n', ..]) => Some(blanks + 2),
        _ => None,
    }
}

const fn is_lexer_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0B' | '\x0C' | '\0')
}

fn language_by_comment(code: &str) -> Option<LanguageKind> {
    let mut rest = code.strip_prefix('\u{FEFF}').unwrap_or(code);
    let mut follows_escaped_new_line = false;
    loop {
        let trimmed = rest.trim_start_matches(is_lexer_blank);
        if trimmed.len() != rest.len() {
            follows_escaped_new_line = false;
        }
        rest = trimmed;
        let end = if rest.starts_with("//") {
            line_comment_end(rest.as_bytes())
        } else if rest.starts_with("/*") {
            rest.get(2..)?.find("*/")? + 4
        } else {
            rest = rest.get(escaped_new_line_length(rest.as_bytes())?..)?;
            follows_escaped_new_line = true;
            continue;
        };
        let (comment, after) = rest.split_at_checked(end)?;
        if after.is_empty() {
            return None;
        }
        rest = after;
        if std::mem::take(&mut follows_escaped_new_line) {
            continue;
        }
        let language = comment
            .strip_prefix("// clang-format Language:")
            .map(|name| name.trim_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']));
        match language {
            Some("C") => return Some(LanguageKind::C),
            Some("Cpp") => return Some(LanguageKind::Cpp),
            Some("ObjC") => return Some(LanguageKind::ObjC),
            _ => {}
        }
    }
}

#[must_use]
pub fn guess_language(file_name: &str, code: &str) -> LanguageKind {
    let guessed = language_by_file_name(file_name);
    if guessed != LanguageKind::Cpp || code.is_empty() {
        return guessed;
    }
    let file_name = without_template_suffix(file_name);
    let base = file_name
        .rsplit(std::path::is_separator)
        .next()
        .unwrap_or("");
    let extension = match base.rfind('.') {
        Some(position) if !matches!(base, "." | "..") => base.get(position..).unwrap_or(""),
        _ => "",
    };
    if !matches!(extension, "" | ".h") {
        return guessed;
    }
    if let Some(language) = language_by_comment(code) {
        return language;
    }
    let file_name = if file_name.is_empty() {
        "guess.h"
    } else {
        file_name
    };
    if is_likely_objc_header(code, file_name) {
        LanguageKind::ObjC
    } else {
        guessed
    }
}

#[must_use]
pub const fn language_name(language: LanguageKind) -> &'static str {
    match language {
        LanguageKind::None => "Unknown",
        LanguageKind::C => "C",
        LanguageKind::Cpp => "C++",
        LanguageKind::CSharp => "CSharp",
        LanguageKind::ObjC => "Objective-C",
        LanguageKind::Java => "Java",
        LanguageKind::JavaScript => "JavaScript",
        LanguageKind::Json => "Json",
        LanguageKind::Proto => "Proto",
        LanguageKind::TableGen => "TableGen",
        LanguageKind::TextProto => "TextProto",
        LanguageKind::Verilog => "Verilog",
    }
}

fn io_error_message(error: &std::io::Error) -> String {
    let text = error.to_string();
    match text.rsplit_once(" (os error ") {
        Some((message, _)) => message.to_owned(),
        None => text,
    }
}

struct Parsed {
    text: Arc<Vec<u8>>,
    context: FormatStyle,
    style: FormatStyle,
}

type Place = (String, LanguageKind, bool);

const MOST_PARSED: usize = 256;

static PARSED: LazyLock<Mutex<FxHashMap<Place, Arc<Parsed>>>> = LazyLock::new(Mutex::default);

fn parsed() -> MutexGuard<'static, FxHashMap<Place, Arc<Parsed>>> {
    PARSED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn parse_once(
    text: Vec<u8>,
    file: &str,
    style: &mut FormatStyle,
    is_dot_h_file: bool,
) -> Result<Arc<Vec<u8>>, ConfigError> {
    let place = (file.to_owned(), style.language, is_dot_h_file);
    let known = parsed().get(&place).cloned();
    if let Some(known) = known.filter(|known| *known.text == text && known.context == *style) {
        style.clone_from(&known.style);
        return Ok(Arc::clone(&known.text));
    }
    let context = style.clone();
    parse_configuration(&text, file, style, false, is_dot_h_file)?;
    let text = Arc::new(text);
    let new = Arc::new(Parsed {
        text: Arc::clone(&text),
        context,
        style: style.clone(),
    });
    let mut parsed = parsed();
    if parsed.len() >= MOST_PARSED {
        parsed.clear();
    }
    parsed.insert(place, new);
    Ok(text)
}

fn load_config(
    file: &str,
    path: &Path,
    style: &mut FormatStyle,
    is_dot_h_file: bool,
) -> Result<Arc<Vec<u8>>, Option<String>> {
    let text = rasp_write::read(path).map_err(|error| {
        Some(format!(
            "Error reading {file}: {}",
            io_error_message(&error)
        ))
    })?;
    match parse_once(text, file, style, is_dot_h_file) {
        Ok(text) => Ok(text),
        Err(error) if error.kind == ParseError::Unsuitable => Err(None),
        Err(error) => Err(Some(format!(
            "{}Error reading {file}: {}",
            error.diagnostics,
            error.kind.message()
        ))),
    }
}

fn expand_tilde(path: &str) -> String {
    let home = std::env::home_dir().filter(|home| !home.as_os_str().is_empty());
    match (path.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(is_separator) => {
            format!("{}{rest}", home.display())
        }
        _ => path.to_owned(),
    }
}

fn inherited_folder(directory: &Path, inherit: &str) -> PathBuf {
    directory.join(remove_dots(&PathBuf::from(expand_tilde(inherit))))
}

#[must_use]
pub fn folders_inherited_by(config: &Path) -> Vec<PathBuf> {
    let Some(directory) = config.parent() else {
        return Vec::new();
    };
    let Ok(text) = rasp_write::read(config) else {
        return Vec::new();
    };
    read_styles(&text, "", &llvm_style(LanguageKind::Cpp), true)
        .unwrap_or_default()
        .into_iter()
        .filter(|style| !matches!(style.inherit_config.as_str(), "" | ".."))
        .map(|style| inherited_folder(directory, &style.inherit_config))
        .collect()
}

fn apply_child_configurations(style: &mut FormatStyle, children: &[Arc<Vec<u8>>]) {
    for child in children.iter().rev() {
        let _ = parse_configuration(child, "", style, false, false);
    }
}

struct Search {
    style: FormatStyle,
    fallback: FormatStyle,
    children: Vec<Arc<Vec<u8>>>,
    is_dot_h_file: bool,
}

impl Search {
    fn run(mut self, file_name: &Path) -> Result<FormatStyle, String> {
        let path = absolute_path(file_name).map_err(|error| io_error_message(&error))?;
        self.style.inherit_config.clear();

        let mut visited: FxHashSet<OsString> = FxHashSet::default();
        let mut unsuitable: BTreeMap<usize, String> = BTreeMap::new();
        let mut is_redirected = false;
        let mut next = Some(path);
        while let Some(directory) = next.take() {
            if !directory.is_dir() {
                if is_redirected {
                    return Err(format!(
                        "Failed to inherit configuration directory {}",
                        directory.display()
                    ));
                }
                next = directory.parent().map(Path::to_path_buf);
                continue;
            }
            let mut found = false;
            for name in [".clang-format", "_clang-format"] {
                let config = directory.join(name);
                if !rasp_write::is_there(&config) {
                    continue;
                }
                let file = config.display().to_string();
                let text = match load_config(&file, &config, &mut self.style, self.is_dot_h_file) {
                    Ok(text) => text,
                    Err(Some(message)) => return Err(message),
                    Err(None) => {
                        unsuitable.insert(unsuitable.len(), file);
                        continue;
                    }
                };
                if self.style.inherit_config.is_empty() {
                    apply_child_configurations(&mut self.style, &self.children);
                    return Ok(self.style);
                }
                if !visited.insert(directory.as_os_str().to_owned()) {
                    return Err(format!(
                        "Loop detected when inheriting configuration file in {}",
                        directory.display()
                    ));
                }
                let inherit = std::mem::take(&mut self.style.inherit_config);
                is_redirected = inherit != "..";
                if is_redirected {
                    next = Some(inherited_folder(&directory, &inherit));
                }
                self.children.push(text);
                found = true;
                break;
            }
            if is_redirected && !found {
                if unsuitable.is_empty() {
                    return Err(format!(
                        "Failed to inherit configuration directory {}",
                        directory.display()
                    ));
                }
                break;
            }
            if !is_redirected {
                next = directory.parent().map(Path::to_path_buf);
            }
        }

        if !unsuitable.is_empty() {
            let files: Vec<String> = unsuitable.into_values().collect();
            return Err(format!(
                "Configuration file(s) do(es) not support {}: {}",
                language_name(self.style.language),
                files.join(", ")
            ));
        }
        apply_child_configurations(&mut self.fallback, &self.children);
        Ok(self.fallback)
    }
}

pub fn style_from_name(
    style_name: &str,
    file_name: &Path,
    fallback_name: &str,
    code: &str,
) -> Result<FormatStyle, String> {
    let name = file_name.to_string_lossy();
    let mut style = llvm_style(guess_language(&name, code));
    let mut fallback = no_style();
    if !apply_predefined_style(fallback_name, style.language, &mut fallback) {
        return Err(format!("Invalid fallback style: {fallback_name}"));
    }
    let mut file_name = file_name;
    let mut children = Vec::new();
    let is_dot_h_file = name.ends_with(".h");

    if style_name.starts_with('{') {
        let text = style_name.as_bytes();
        if let Err(error) = parse_configuration(text, COMMAND_LINE, &mut style, false, false) {
            return Err(format!(
                "{}Error parsing -style: {}",
                error.diagnostics,
                error.kind.message()
            ));
        }
        if style.inherit_config.is_empty() {
            return Ok(style);
        }
        children.push(Arc::new(text.to_vec()));
    } else if let Some(file) = style_name
        .get(..5)
        .filter(|prefix| prefix.eq_ignore_ascii_case("file:"))
        .and_then(|_| style_name.get(5..))
    {
        let text =
            load_config(file, Path::new(file), &mut style, is_dot_h_file).map_err(|message| {
                message.unwrap_or_else(|| {
                    format!("Error reading {file}: {}", ParseError::Unsuitable.message())
                })
            })?;
        if style.inherit_config.is_empty() {
            return Ok(style);
        }
        file_name = Path::new(file);
        children.push(text);
    } else if !style_name.eq_ignore_ascii_case("file") {
        let language = style.language;
        if !apply_predefined_style(style_name, language, &mut style) {
            return Err("Invalid value for -style".to_owned());
        }
        if style.inherit_config.is_empty() {
            return Ok(style);
        }
    }

    Search {
        style,
        fallback,
        children,
        is_dot_h_file,
    }
    .run(file_name)
}

pub fn style_for_file(path: &Path, code: &str) -> Result<FormatStyle, String> {
    style_from_name("file", path, "LLVM", code)
}

#[cfg(test)]
mod tests {
    use super::{ParseError, dump_config, guess_language, parse_configuration};
    use crate::presets::{llvm_style, predefined_style};
    use crate::style::{FormatStyle, LanguageKind};

    fn parse(config: &str, language: LanguageKind) -> Result<FormatStyle, (ParseError, String)> {
        let mut style = llvm_style(language);
        parse_configuration(config.as_bytes(), "file", &mut style, false, false)
            .map_err(|error| (error.kind, error.diagnostics))?;
        Ok(style)
    }

    #[test]
    fn dumped_styles_read_back_the_same() {
        for name in [
            "LLVM",
            "Google",
            "Chromium",
            "Mozilla",
            "WebKit",
            "GNU",
            "Microsoft",
            "none",
        ] {
            for language in [
                LanguageKind::C,
                LanguageKind::Cpp,
                LanguageKind::ObjC,
                LanguageKind::Proto,
            ] {
                let dumped = predefined_style(name, language).map(|style| dump_config(&style));
                let read = dumped
                    .as_deref()
                    .map(|text| parse(text, language).map(|style| dump_config(&style)));
                assert_eq!(read, dumped.map(Ok), "{name}");
            }
        }
    }

    #[test]
    fn picks_the_document_for_the_language() {
        let config = "ColumnLimit: 90\n---\nLanguage: ObjC\nColumnLimit: 70\n";
        let limit = |language| parse(config, language).map(|style| style.column_limit);
        assert_eq!(limit(LanguageKind::Cpp), Ok(90));
        assert_eq!(limit(LanguageKind::ObjC), Ok(70));
        let only_java = parse("Language: Java\n", LanguageKind::Cpp);
        assert_eq!(
            only_java.map_err(|error| error.0).err(),
            Some(ParseError::Unsuitable)
        );
    }

    #[test]
    fn reports_unknown_keys_with_their_place() {
        let error = parse("TabWidth: 4\nFoo: 1\n", LanguageKind::Cpp).err();
        let expected = "file:2:1: error: unknown key 'Foo'\nFoo: 1\n^~~\n".to_owned();
        assert_eq!(error, Some((ParseError::Error, expected)));
    }

    #[test]
    fn language_comments_decide_for_headers() {
        let code = "/* a */\n// clang-format Language: C\nint a;\n";
        assert_eq!(guess_language("a.h", code), LanguageKind::C);
        assert_eq!(guess_language("a.hpp", code), LanguageKind::Cpp);
        assert_eq!(guess_language("a.mm", code), LanguageKind::ObjC);
    }
}
