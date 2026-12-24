/*! Sorting of `#include` blocks, ported from `clang/lib/Format/Format.cpp`,
`clang/lib/Tooling/Inclusions/HeaderIncludes.cpp` and `llvm/lib/Support/Path.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::kinds::{Kind, LangOpts};
use crate::lexer::{is_clang_format_off, is_clang_format_on};
use crate::numbers::saturate;
use crate::posix_regex::PosixRegex;
use crate::raw_lexer::RawLexer;
use crate::replacements::{Replacement, Replacements};
use crate::style::{
    FormatStyle, IncludeBlocksStyle, IncludeCategory, IncludeStyle, MainIncludeCharDiscriminator,
};
use crate::token::trim;
use crate::verify::has_line_break;

const MAIN_FILE_EXTENSIONS: [&str; 7] = [".c", ".cc", ".cpp", ".c++", ".cxx", ".m", ".mm"];

const BLANKS: [char; 3] = ['\\', 't', ' '];

struct IncludeDirective<'c> {
    file_name: &'c str,
    text: &'c str,
    offset: usize,
    category: i32,
    priority: i32,
}

pub fn is_likely_xml(code: &str) -> bool {
    code.trim_start_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r'])
        .starts_with('<')
}

pub fn sort_includes(style: &FormatStyle, code: &str, file_name: &str) -> Replacements {
    let mut replaces = Replacements::default();
    if !style.sort_includes.enabled || style.disable_format || is_likely_xml(code) {
        return replaces;
    }
    if style.is_cpp() {
        sort_cpp_includes(style, code, file_name, &mut replaces);
    }
    if !replaces.is_empty() {
        replaces = without_includes_in_code(style, code, &replaces);
    }
    replaces
}

#[derive(Default)]
struct Nesting<'a> {
    open: Vec<bool>,
    branches: Vec<(Vec<bool>, Vec<Vec<bool>>)>,
    is_in_a_namespace_header: bool,
    last: &'a str,
    before_last: &'a str,
}

impl<'a> Nesting<'a> {
    fn keeps_includes(&self) -> bool {
        self.open.last().copied().unwrap_or_default() || matches!(self.last, "=" | ",")
    }

    fn read(&mut self, text: &'a str, kind: Kind, style: &FormatStyle) {
        match kind {
            Kind::LBrace => {
                let is_a_linkage = self.before_last == "extern" && self.last.ends_with('"');
                self.open
                    .push(!self.is_in_a_namespace_header && !is_a_linkage);
            }
            Kind::LParen | Kind::LSquare => self.open.push(true),
            Kind::RBrace | Kind::RParen | Kind::RSquare => {
                self.open.pop();
            }
            _ => {}
        }
        if matches!(kind, Kind::LBrace | Kind::RBrace | Kind::Semi) {
            self.is_in_a_namespace_header = false;
        } else {
            self.is_in_a_namespace_header |=
                text == "namespace" || style.namespace_macros.iter().any(|name| name == text);
        }
        self.before_last = std::mem::replace(&mut self.last, text);
    }

    fn read_condition(&mut self, word: &str) {
        match word {
            "if" | "ifdef" | "ifndef" => self.branches.push((self.open.clone(), Vec::new())),
            "else" | "elif" | "elifdef" | "elifndef" => {
                if let Some((before, ends)) = self.branches.last_mut() {
                    ends.push(std::mem::replace(&mut self.open, before.clone()));
                }
            }
            "endif" => {
                if let Some((before, mut ends)) = self.branches.pop() {
                    ends.push(std::mem::take(&mut self.open));
                    let closes = ends.iter().any(|end| end.len() < before.len());
                    let end = if closes {
                        ends.into_iter().rev().min_by_key(Vec::len)
                    } else {
                        ends.into_iter().max_by_key(Vec::len)
                    };
                    self.open = end.unwrap_or(before);
                }
            }
            _ => {}
        }
    }
}

fn without_includes_in_code(
    style: &FormatStyle,
    code: &str,
    replaces: &Replacements,
) -> Replacements {
    let mut kept = Replacements::default();
    let mut waiting = replaces.iter().peekable();
    let mut nesting = Nesting::default();
    let mut lexer = RawLexer::new(code, LangOpts::new(style));
    let mut end = 0;
    let mut starts_a_line = true;
    let mut in_directive = false;
    let mut is_a_directive_name = false;
    while waiting.peek().is_some() {
        let token = lexer.lex();
        let start = token.start as usize;
        if has_line_break(code.get(end..start).unwrap_or_default()) {
            starts_a_line = true;
            in_directive = false;
        }
        let is_done = token.kind == Kind::Eof;
        while let Some(replacement) = waiting.next_if(|next| is_done || next.offset <= token.start)
        {
            if !nesting.keeps_includes() {
                let _ = kept.add(replacement.clone());
            }
        }
        end = start + token.len as usize;
        let text = code.get(start..end).unwrap_or_default();
        if std::mem::take(&mut starts_a_line) && token.kind == Kind::Hash {
            in_directive = true;
            is_a_directive_name = true;
        } else if std::mem::take(&mut is_a_directive_name) {
            nesting.read_condition(text);
        } else if !in_directive {
            nesting.read(text, token.kind, style);
        }
    }
    kept
}

fn sort_cpp_includes(
    style: &FormatStyle,
    code: &str,
    file_name: &str,
    replaces: &mut Replacements,
) {
    let bytes = code.as_bytes();
    let include_blocks = style.include_style.include_blocks;
    let merges_blocks = matches!(
        include_blocks,
        IncludeBlocksStyle::Merge | IncludeBlocksStyle::Regroup
    );
    let mut previous = if code.starts_with('\u{feff}') { 3 } else { 0 };
    let mut search_from = 0;
    let mut includes: Vec<IncludeDirective<'_>> = Vec::new();
    let mut categories: Option<IncludeCategoryManager<'_>> = None;
    let mut first_include_block = true;
    let mut main_include_found = false;
    let mut formatting_off = false;
    let mut raw_string_termination = ")\"".to_owned();

    let Some(last_directive) = last_include_directive(code) else {
        return;
    };
    let has_raw_strings = code.contains("R\"");

    while let Some(first) = bytes.get(search_from)
        && previous <= last_directive
    {
        let mut pos = Some(search_from);
        if *first != b'\n' {
            pos = find_newline(code, search_from + 1);
            while let Some(newline) = pos
                && bytes
                    .get(..newline)
                    .is_some_and(|before| before.ends_with(b"\\"))
            {
                pos = find_newline(code, newline + 1);
            }
        }

        let mut line = code
            .get(previous..pos.unwrap_or(code.len()))
            .unwrap_or_default();
        let trimmed = trim(line);

        if has_raw_strings && let Some(delimiter) = raw_string_delimiter(trimmed) {
            raw_string_termination = format!("){delimiter}\"");
            formatting_off = true;
        }
        if formatting_off && trimmed.contains(raw_string_termination.as_str()) {
            formatting_off = false;
        }

        let mut is_block_comment = false;
        if is_clang_format_off(trimmed) {
            formatting_off = true;
        } else if is_clang_format_on(trimmed) {
            formatting_off = false;
        } else if trimmed.starts_with("/*") {
            is_block_comment = true;
            pos = find_comment_end(code, search_from + 2);
        }

        let empty_line_skipped = trimmed.is_empty() && merges_blocks;
        let merge_with_next_line = trimmed.ends_with('\\');
        if !formatting_off && !merge_with_next_line {
            let include_name = if is_block_comment {
                None
            } else {
                include_name(trimmed)
            };
            if let Some(include_name) = include_name {
                if trimmed.contains("/*") && !trimmed.contains("*/") {
                    pos = find_comment_end(code, search_from);
                    line = code
                        .get(previous..pos.map_or(code.len(), |pos| pos + 2))
                        .unwrap_or_default();
                }
                let categories = categories.get_or_insert_with(|| {
                    IncludeCategoryManager::new(&style.include_style, file_name)
                });
                let check_main_header = !main_include_found && first_include_block;
                let (category, priority) = categories.priorities(include_name, check_main_header);
                if category == 0 {
                    main_include_found = true;
                }
                includes.push(IncludeDirective {
                    file_name: include_name,
                    text: line,
                    offset: previous,
                    category,
                    priority,
                });
            } else if !includes.is_empty() && !empty_line_skipped {
                sort_block(style, &includes, code, replaces);
                includes.clear();
                first_include_block = trimmed.starts_with("#pragma hdrstop");
            }
        }

        let Some(pos) = pos.filter(|pos| pos + 1 != code.len()) else {
            break;
        };
        if !merge_with_next_line {
            previous = pos + 1;
        }
        search_from = pos + 1;
    }
    if !includes.is_empty() {
        sort_block(style, &includes, code, replaces);
    }
}

pub fn is_header(file_name: &str) -> bool {
    let name = file_name.trim_matches(['"', '<', '>']);
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    name.rsplit_once('.').is_none_or(|(_, extension)| {
        matches!(
            extension.to_ascii_lowercase().as_str(),
            "h" | "hh" | "hpp" | "hxx" | "h++" | "cuh"
        )
    })
}

fn sort_block(
    style: &FormatStyle,
    includes: &[IncludeDirective<'_>],
    code: &str,
    replaces: &mut Replacements,
) {
    let (Some(first), Some(last)) = (includes.first(), includes.last()) else {
        return;
    };
    let include_blocks = style.include_style.include_blocks;
    let begin = first.offset;
    let end = last.offset + last.text.len();
    let mut sorted: Vec<(usize, &IncludeDirective<'_>)> = includes.iter().enumerate().collect();
    let options = style.sort_includes;

    if options.enabled {
        sorted.sort_by_cached_key(|(_, include)| {
            let stem = if options.ignore_extension {
                without_extension(include.file_name)
            } else {
                ""
            };
            let lower = |text: &str| {
                if options.ignore_case {
                    text.to_ascii_lowercase()
                } else {
                    String::new()
                }
            };
            (
                include.priority,
                lower(stem),
                stem,
                lower(include.file_name),
                include.file_name,
            )
        });
    }

    sorted.dedup_by(|(_, current), (_, kept)| {
        trim(current.text) == trim(kept.text) && is_header(current.file_name)
    });

    if sorted.len() == includes.len()
        && sorted.is_sorted_by_key(|(index, _)| *index)
        && include_blocks == IncludeBlocksStyle::Preserve
    {
        return;
    }

    let mut current_category = first.category;
    let mut result = String::with_capacity(end - begin);
    for (_, include) in sorted {
        if !result.is_empty() {
            result.push('\n');
            if include_blocks == IncludeBlocksStyle::Regroup && current_category != include.category
            {
                result.push('\n');
            }
        }
        result.push_str(include.text);
        current_category = include.category;
    }

    let Some(original) = code.get(begin..end) else {
        return;
    };
    if result == original || result.replace("\r\n", "\n") == original.replace("\r\n", "\n") {
        return;
    }
    let _ = replaces.add(Replacement::range(saturate(begin), saturate(end), result));
}

fn find_from(code: &str, from: usize, needle: &str) -> Option<usize> {
    let (start, rest) = (from..=code.len()).find_map(|start| Some((start, code.get(start..)?)))?;
    rest.find(needle).map(|index| start + index)
}

fn find_newline(code: &str, from: usize) -> Option<usize> {
    find_from(code, from, "\n")
}

fn find_comment_end(code: &str, from: usize) -> Option<usize> {
    find_from(code, from, "*/")
}

fn last_include_directive(code: &str) -> Option<usize> {
    code.rmatch_indices('#')
        .map(|(index, _)| index)
        .find(|&index| code.get(index..).and_then(strip_include_keyword).is_some())
}

fn raw_string_delimiter(line: &str) -> Option<&str> {
    line.match_indices("R\"").find_map(|(index, prefix)| {
        let rest = line.get(index + prefix.len()..)?;
        let length = rest.bytes().position(|byte| {
            !byte.is_ascii_alphanumeric() && !b"][_{}#<>%:;.?*+/^&\\$|~!=,'-".contains(&byte)
        })?;
        let (delimiter, after) = rest.split_at_checked(length)?;
        after.starts_with('(').then_some(delimiter)
    })
}

fn strip_include_keyword(directive: &str) -> Option<&str> {
    let rest = directive.strip_prefix('#')?.trim_start_matches(BLANKS);
    rest.strip_prefix("import")
        .or_else(|| rest.strip_prefix("include"))
}

fn include_name(line: &str) -> Option<&str> {
    let rest = strip_include_keyword(line.trim_start_matches(BLANKS))?;
    let name = rest.get(rest.find(['"', '<'])?..)?;
    let end = name.get(1..)?.find(['"', '>'])?;
    name.get(..end + 2)
}

struct IncludeCategoryManager<'s> {
    style: &'s IncludeStyle,
    file_name: &'s str,
    is_main_file: bool,
    regexes: Vec<PosixRegex>,
}

impl<'s> IncludeCategoryManager<'s> {
    fn new(style: &'s IncludeStyle, file_name: &'s str) -> Self {
        let mut is_main_file = MAIN_FILE_EXTENSIONS
            .iter()
            .any(|extension| file_name.ends_with(extension));
        if !style.include_is_main_source_regex.is_empty() {
            is_main_file |=
                PosixRegex::cached(&style.include_is_main_source_regex, false).is_match(file_name);
        }
        Self {
            style,
            file_name,
            is_main_file,
            regexes: style
                .include_categories
                .iter()
                .map(|category| {
                    PosixRegex::cached(&category.regex, !category.regex_is_case_sensitive)
                })
                .collect(),
        }
    }

    fn category(&self, include_name: &str) -> Option<&'s IncludeCategory> {
        self.regexes
            .iter()
            .position(|regex| regex.is_match(include_name))
            .and_then(|index| self.style.include_categories.get(index))
    }

    fn priorities(&self, include_name: &str, check_main_header: bool) -> (i32, i32) {
        let (mut category, mut priority) =
            self.category(include_name)
                .map_or((i32::MAX, i32::MAX), |category| {
                    let sort_priority = match category.sort_priority {
                        0 => category.priority,
                        sort_priority => sort_priority,
                    };
                    (category.priority, sort_priority)
                });
        if check_main_header
            && self.is_main_file
            && (category > 0 || priority > 0)
            && self.is_main_header(include_name)
        {
            category = category.min(0);
            priority = priority.min(0);
        }
        (category, priority)
    }

    fn is_main_header(&self, include_name: &str) -> bool {
        let is_candidate = match self.style.main_include_char {
            MainIncludeCharDiscriminator::Quote => include_name.starts_with('"'),
            MainIncludeCharDiscriminator::AngleBracket => include_name.starts_with('<'),
            MainIncludeCharDiscriminator::Any => true,
        };
        if !is_candidate {
            return false;
        }
        let include_name = include_name
            .get(1..include_name.len().saturating_sub(1))
            .unwrap_or_default();
        let header_stem = stem(include_name);
        let file_stem = stem(self.file_name);
        let matching_file_stem = matching_stem(self.file_name);
        let matching = if starts_with_insensitive(matching_file_stem, header_stem) {
            matching_file_stem
        } else if file_stem.eq_ignore_ascii_case(header_stem) {
            file_stem
        } else {
            ""
        };
        !matching.is_empty()
            && PosixRegex::new(
                &format!("{header_stem}{}", self.style.include_is_main_regex),
                true,
            )
            .is_match(matching)
    }
}

fn starts_with_insensitive(text: &str, prefix: &str) -> bool {
    text.as_bytes()
        .get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix.as_bytes()))
}

fn matching_stem(path: &str) -> &str {
    let name = path_file_name(path);
    name.match_indices('.')
        .find(|(index, _)| *index != 0)
        .and_then(|(index, _)| name.get(..index))
        .unwrap_or(name)
}

const fn is_separator(byte: u8) -> bool {
    byte == b'/' || (cfg!(windows) && byte == b'\\')
}

fn file_name_position(path: &str) -> usize {
    let bytes = path.as_bytes();
    if bytes.last().copied().is_some_and(is_separator) {
        return bytes.len() - 1;
    }
    let mut position = bytes.iter().rposition(|&byte| is_separator(byte));
    if cfg!(windows) && position.is_none() {
        position = bytes.iter().rposition(|&byte| byte == b':');
    }
    match position {
        None => 0,
        Some(1) if bytes.first().copied().is_some_and(is_separator) => 0,
        Some(position) => position + 1,
    }
}

fn root_directory_start(path: &str) -> Option<usize> {
    let bytes = path.as_bytes();
    match bytes {
        [_, b':', separator, ..] if cfg!(windows) && is_separator(*separator) => Some(2),
        [first, second, third, _, ..]
            if is_separator(*first) && first == second && !is_separator(*third) =>
        {
            bytes
                .iter()
                .skip(2)
                .position(|&byte| is_separator(byte))
                .map(|index| index + 2)
        }
        [first, ..] if is_separator(*first) => Some(0),
        _ => None,
    }
}

fn path_file_name(path: &str) -> &str {
    let bytes = path.as_bytes();
    let root = root_directory_start(path);
    let end = bytes
        .iter()
        .enumerate()
        .rfind(|(index, byte)| Some(*index) == root || !is_separator(**byte))
        .map_or(0, |(index, _)| index + 1);
    if bytes.last().copied().is_some_and(is_separator)
        && root.is_none_or(|root| end.wrapping_sub(1) > root)
    {
        return ".";
    }
    let path = path.get(..end).unwrap_or(path);
    path.get(file_name_position(path)..).unwrap_or(path)
}

fn extension_position(name: &str) -> Option<usize> {
    name.rfind('.').filter(|_| name != "." && name != "..")
}

fn stem(path: &str) -> &str {
    let name = path_file_name(path);
    extension_position(name)
        .and_then(|end| name.get(..end))
        .unwrap_or(name)
}

fn without_extension(path: &str) -> &str {
    match path.rfind('.') {
        Some(position) if position >= file_name_position(path) => {
            path.get(..position).unwrap_or(path)
        }
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::{path_file_name, sort_includes, stem};
    use crate::style::{
        FormatStyle, IncludeBlocksStyle, IncludeCategory, LanguageKind,
        MainIncludeCharDiscriminator, SortIncludesOptions,
    };

    fn style(
        blocks: IncludeBlocksStyle,
        main_regex: &str,
        categories: &[(&str, i32, i32)],
    ) -> FormatStyle {
        let mut style = FormatStyle {
            language: LanguageKind::Cpp,
            ..FormatStyle::default()
        };
        style.sort_includes = SortIncludesOptions {
            enabled: true,
            ..SortIncludesOptions::default()
        };
        style.include_style.include_blocks = blocks;
        style.include_style.main_include_char = MainIncludeCharDiscriminator::Quote;
        style.include_style.include_is_main_regex = main_regex.to_owned();
        style.include_style.include_categories = categories
            .iter()
            .map(|&(regex, priority, sort_priority)| IncludeCategory {
                regex: regex.to_owned(),
                priority,
                sort_priority,
                regex_is_case_sensitive: false,
            })
            .collect();
        style
    }

    fn llvm(blocks: IncludeBlocksStyle) -> FormatStyle {
        style(
            blocks,
            "(Test)?$",
            &[
                ("^\"(llvm|llvm-c|clang|clang-c)/", 2, 0),
                ("^(<|\"(gtest|gmock|isl|json)/)", 3, 0),
                (".*", 1, 0),
            ],
        )
    }

    fn google() -> FormatStyle {
        style(
            IncludeBlocksStyle::Regroup,
            "([-_](test|unittest))?$",
            &[
                ("^<ext/.*\\.h>", 2, 0),
                ("^<.*\\.h>", 1, 0),
                ("^<.*", 2, 0),
                (".*", 3, 0),
            ],
        )
    }

    fn sort(style: &FormatStyle, code: &str, file_name: &str) -> String {
        sort_includes(style, code, file_name)
            .apply(code)
            .unwrap_or_default()
    }

    fn check(style: &FormatStyle, file_name: &str, before: &str, after: &str) {
        let expand = |names: &str| {
            names
                .split(' ')
                .map(|name| match name {
                    "|" => String::new(),
                    name => format!("#include {name}"),
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(sort(style, &expand(before), file_name), expand(after));
        assert!(sort_includes(style, &expand(after), file_name).is_empty());
    }

    #[test]
    fn names_with_wide_characters() {
        let regroup = llvm(IncludeBlocksStyle::Regroup);
        assert_eq!(
            sort(
                &regroup,
                "\u{feff}/*\u{e9}*/\n#include \"\u{e9}.h\"\n#include \"a\u{4e2d}\"\nR\"\u{e9}(\n",
                "\u{e9}.cpp"
            ),
            "\u{feff}/*\u{e9}*/\n#include \"\u{e9}.h\"\n\n#include \"a\u{4e2d}\"\nR\"\u{e9}(\n"
        );
        for code in [
            "\u{e9}#include \"b\"\n#include <\u{e9}",
            "#include \"\u{e9}\\\n\u{4e2d}\"\n#include \"a\" /*\u{e9}",
            "/\u{e9}*/\n#include \"b\"\n/*\u{e9}",
            "#include \"b\"\n#include \"a\"\u{e9}\n#\u{e9}",
            "/*",
        ] {
            let _ = sort(&regroup, code, "\u{4e2d}/.\u{e9}.");
        }
        for (path, name, stem_of) in [
            ("\u{e9}/\u{4e2d}.h", "\u{4e2d}.h", "\u{4e2d}"),
            ("//\u{e9}", "//\u{e9}", "//\u{e9}"),
            ("/\u{e9}/", ".", "."),
            ("/", "/", "/"),
            ("", "", ""),
            (".\u{e9}", ".\u{e9}", ""),
        ] {
            assert_eq!(path_file_name(path), name, "{path}");
            assert_eq!(stem(path), stem_of, "{path}");
        }
    }

    #[test]
    fn sorts_and_removes_duplicates() {
        let preserve = llvm(IncludeBlocksStyle::Preserve);
        let merge = llvm(IncludeBlocksStyle::Merge);
        let regroup = llvm(IncludeBlocksStyle::Regroup);
        check(
            &preserve,
            "input.h",
            r#""a.h" "c.h" "b.h""#,
            r#""a.h" "b.h" "c.h""#,
        );
        check(
            &preserve,
            "input.h",
            r#""clang/F.h" "llvm/N.h" "F.h" "gtest/g.h" "llvm/D.h""#,
            r#""F.h" "clang/F.h" "llvm/D.h" "llvm/N.h" "gtest/g.h""#,
        );
        check(
            &preserve,
            "input.h",
            "<a> <b> | <c> <b> <b>",
            "<a> <b> | <b> <c>",
        );
        check(&merge, "input.h", "<a> <b> | <b> | <b> <c>", "<a> <b> <c>");
        check(
            &regroup,
            "input.h",
            r#"<d.h> <b.h> "c.h" | | "a.h""#,
            r#""a.h" "c.h" | <b.h> <d.h>"#,
        );
        check(
            &google(),
            "input.h",
            r#"<vector> <d.h> <array> <b.h> "c.h" "a.h""#,
            r#"<b.h> <d.h> | <array> <vector> | "a.h" "c.h""#,
        );
    }

    #[test]
    fn puts_the_main_header_first() {
        let mut style = llvm(IncludeBlocksStyle::Preserve);
        style.include_style.include_is_main_regex = "([-_](test|unittest))?$".to_owned();
        let main = r#""llvm/a.h" "b.h" "c.h""#;
        let other = r#""b.h" "c.h" "llvm/a.h""#;
        let before = r#""llvm/a.h" "c.h" "b.h""#;
        check(&style, "a.cc", before, main);
        check(&style, "src/a_test.mm", before, main);
        check(&style, "a_main.cc", before, other);
        check(&style, "a.h", before, other);
        check(
            &style,
            "a.cc",
            r#""b.h" "a.h" "c.h" "llvm/a.h""#,
            r#""a.h" "b.h" "c.h" "llvm/a.h""#,
        );
        check(
            &style,
            "a.cc",
            r#"<a> | "llvm/a.h" "c.h" "b.h""#,
            r#"<a> | "b.h" "c.h" "llvm/a.h""#,
        );
        check(
            &style,
            "foo.bar.cc",
            r#""a.h" "foo.bar.h""#,
            r#""foo.bar.h" "a.h""#,
        );
        check(&style, "a_test.xxx", before, other);
        style.include_style.include_is_main_source_regex = "\\.xxx$".to_owned();
        check(&style, "a_test.xxx", before, main);

        let mut style = llvm(IncludeBlocksStyle::Preserve);
        let code = r#"<a> "q/input.h" <b/input.h>"#;
        check(&style, "input.cc", code, r#""q/input.h" <a> <b/input.h>"#);
        style.include_style.main_include_char = MainIncludeCharDiscriminator::AngleBracket;
        check(&style, "input.cc", code, r#"<b/input.h> "q/input.h" <a>"#);
    }

    #[test]
    fn follows_categories() {
        let priorities = [(".*os.*", -1, 0), (".*", 1, 0)];
        check(
            &style(IncludeBlocksStyle::Regroup, "", &priorities),
            "c_main.cc",
            r#""c_main.h" "a.h" "os.h""#,
            r#""os.h" | "c_main.h" | "a.h""#,
        );
        check(
            &style(
                IncludeBlocksStyle::Regroup,
                "",
                &[
                    ("^<sys/p", 1, 0),
                    ("^<sys", 1, 2),
                    ("^<net", 5, 6),
                    ("^<", 8, 3),
                ],
            ),
            "input.c",
            "<net/if.h> <sys/a.h> <stdio.h> <sys/p.h>",
            "<sys/p.h> <sys/a.h> | <stdio.h> | <net/if.h>",
        );
        let mut by_case = llvm(IncludeBlocksStyle::Preserve);
        by_case.sort_includes.ignore_case = true;
        check(
            &by_case,
            "a.h",
            r#""B/a.h" "B/A.h" "A/B.h" "a/b.h" "A/b.h""#,
            r#""A/B.h" "A/b.h" "a/b.h" "B/A.h" "B/a.h""#,
        );
        let mut by_stem = llvm(IncludeBlocksStyle::Preserve);
        by_stem.sort_includes.ignore_extension = true;
        check(
            &by_stem,
            "input.h",
            "<a.inc> <a-util.h> <a.h>",
            "<a.h> <a.inc> <a-util.h>",
        );
    }

    #[test]
    fn keeps_what_is_not_an_include_block() {
        let merge = llvm(IncludeBlocksStyle::Merge);
        for (before, after) in [
            (
                "#include \"c.h\"\r\n#include \"b\\\r\n.h\"\r\n#include \"a.h\"\r\n",
                "#include \"a.h\"\r\n#include \"b\\\r\n.h\"\r\n#include \"c.h\"\r\n",
            ),
            (
                "\u{feff}#include \"d\"\n#include \"b\"\n",
                "\u{feff}#include \"b\"\n#include \"d\"\n",
            ),
            (
                "#include \"c\"\n#include \"b\" /* x\n * y */\n#include \"a\"\n",
                "#include \"b\" /* x\n * y */\n#include \"c\"\n#include \"a\"\n",
            ),
            (
                "/* #include \"b\"\n#include \"a\" */\n#include <c>\n",
                "/* #include \"b\"\n#include \"a\" */\n#include <c>\n",
            ),
            (
                "#include <b>\n#include <a>\nR\"-x(\n#include <b>\n#include <a>\n)-x\";\n#include <d>\n#import <c>",
                "#include <a>\n#include <b>\nR\"-x(\n#include <b>\n#include <a>\n)-x\";\n#import <c>\n#include <d>",
            ),
            (
                "<!--;\n#include <b>\n#include <a>\n-->",
                "<!--;\n#include <b>\n#include <a>\n-->",
            ),
            (
                "#include \"d\"\n#include \"b\"\n#pragma hdrstop\n\n#include \"c\"\n#include \"e.h\"\n",
                "#include \"b\"\n#include \"d\"\n#pragma hdrstop\n\n#include \"e.h\"\n#include \"c\"\n",
            ),
        ] {
            assert_eq!(sort(&merge, before, "e.cpp"), after);
        }
        let mut disabled = merge;
        disabled.disable_format = true;
        assert!(sort_includes(&disabled, "#include <b>\n#include <a>\n", "a.c").is_empty());
    }

    #[test]
    fn splits_paths() {
        for (path, name, expected_stem) in [
            ("a/b.tar.gz", "b.tar.gz", "b.tar"),
            ("/", "/", "/"),
            ("a/", ".", "."),
            ("a/..", "..", ".."),
            (".x", ".x", ""),
            ("//net/a.h", "a.h", "a"),
            ("", "", ""),
        ] {
            assert_eq!(path_file_name(path), name, "{path}");
            assert_eq!(stem(path), expected_stem, "{path}");
        }
    }
}
