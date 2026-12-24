/*! Digit separators and letter case of numeric literals, ported from
`clang/lib/Format/IntegerLiteralSeparatorFixer.cpp`, `clang/lib/Format/NumericLiteralCaseFixer.cpp`
and `clang/lib/Format/NumericLiteralInfo.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::analyzer::Env;
use crate::kinds::{Kind, LangOpts};
use crate::lexer::{is_clang_format_off, is_clang_format_on};
use crate::numbers::saturate;
use crate::raw_lexer::RawLexer;
use crate::replacements::{Replacement, Replacements};
use crate::style::{FormatStyle, NumericLiteralComponentStyle};
use crate::verify::{has_line_break, path_in_angles, takes_expressions};

const SEPARATOR: u8 = b'\'';

#[derive(Clone, Copy, PartialEq, Eq)]
enum Base {
    Binary,
    Decimal,
    Hex,
    Other,
}

const fn base_of(literal: &[u8]) -> Base {
    match literal {
        [b'0', b'b' | b'B', ..] => Base::Binary,
        [b'0', b'x' | b'X', ..] => Base::Hex,
        [b'0', ..] => Base::Other,
        _ => Base::Decimal,
    }
}

#[derive(Clone, Copy)]
enum Path {
    None,
    Directive,
    Include,
    Inside,
}

fn names_a_file(code: &str, at: usize) -> bool {
    let text = code.get(at..).unwrap_or_default();
    path_in_angles(text)
        .and_then(|length| text.get(..length))
        .is_some_and(|path| path.contains(['/', '.']))
}

fn for_each_literal(code: &str, lang: LangOpts, mut visit: impl FnMut(usize, &str)) {
    let mut lexer = RawLexer::new(code, lang);
    lexer.set_comment_retention(true);
    let mut skip = false;
    let mut path = Path::None;
    let mut in_directive = false;
    let mut starts_a_directive = false;
    let mut keeps_numbers = false;
    let mut end = 0;
    loop {
        let token = lexer.lex();
        if lexer.position() >= code.len() {
            return;
        }
        let start = token.start as usize;
        let text = code
            .get(start..start + token.len as usize)
            .unwrap_or_default();
        if has_line_break(code.get(end..start).unwrap_or_default()) {
            in_directive = false;
            keeps_numbers = false;
        }
        if std::mem::take(&mut starts_a_directive) {
            keeps_numbers = !takes_expressions(text);
        }
        end = start + token.len as usize;
        starts_a_directive = token.kind == Kind::Hash && !in_directive;
        in_directive |= token.kind == Kind::Hash;
        path = match (path, token.kind) {
            (_, Kind::Hash) => Path::Directive,
            (Path::Directive, _) if matches!(text, "include" | "include_next" | "import") => {
                Path::Include
            }
            (Path::Include, Kind::Less) => Path::Inside,
            (_, Kind::Less) if in_directive && names_a_file(code, start) => Path::Inside,
            (Path::Inside, Kind::Greater) => Path::None,
            (Path::Inside, _) => continue,
            _ => Path::None,
        };
        if token.len < 2 {
            continue;
        }
        if token.kind == Kind::Comment {
            if is_clang_format_off(text) {
                skip = true;
            } else if is_clang_format_on(text) {
                skip = false;
            }
        } else if !skip && !keeps_numbers && token.kind == Kind::NumericConstant {
            let number = text
                .find(|c: char| c.is_ascii_digit() || c == '.')
                .unwrap_or(0);
            visit(start + number, text.get(number..).unwrap_or_default());
        }
    }
}

#[derive(Clone, Copy)]
struct Grouping {
    digits_per_group: i32,
    min_digits_insert: i32,
    max_digits_remove: i32,
}

impl Grouping {
    fn new(digits_per_group: i8, min_digits_insert: i8, max_digits_remove: i8) -> Self {
        let digits_per_group = i32::from(digits_per_group);
        let min_digits_insert = i32::from(min_digits_insert).max(digits_per_group + 1);
        let mut max_digits_remove = i32::from(max_digits_remove);
        if min_digits_insert < 1 {
            max_digits_remove = 0;
        } else if max_digits_remove < 1 || max_digits_remove >= min_digits_insert {
            max_digits_remove = min_digits_insert - 1;
        }
        Self {
            digits_per_group,
            min_digits_insert,
            max_digits_remove,
        }
    }
}

fn find_any(text: &[u8], set: &[u8], from: usize) -> Option<usize> {
    text.iter()
        .skip(from)
        .position(|byte| set.contains(byte))
        .map(|index| index + from)
}

fn has_correct_separators(literal: &[u8], digits_per_group: i32) -> bool {
    let mut index = 0;
    for &byte in literal.iter().rev() {
        if byte == SEPARATOR {
            if index < digits_per_group {
                return false;
            }
            index = 0;
        } else {
            if index == digits_per_group {
                return false;
            }
            index += 1;
        }
    }
    true
}

fn group_digits(
    literal: &[u8],
    digits_per_group: i32,
    digit_count: i32,
    remove_separator: bool,
) -> Vec<u8> {
    let digits = literal.iter().copied().filter(|&byte| byte != SEPARATOR);
    if remove_separator {
        return digits.collect();
    }
    let mut formatted = Vec::with_capacity(literal.len() * 2);
    let mut remainder = digit_count % digits_per_group;
    let mut index = 0;
    for byte in digits {
        let group = if remainder > 0 {
            remainder
        } else {
            digits_per_group
        };
        if index == group {
            formatted.push(SEPARATOR);
            index = 0;
            remainder = 0;
        }
        formatted.push(byte);
        index += 1;
    }
    formatted
}

fn add(result: &mut Replacements, offset: usize, length: usize, text: Vec<u8>) {
    if let Ok(text) = String::from_utf8(text) {
        let _ = result.add(Replacement {
            offset: saturate(offset),
            length: saturate(length),
            text,
        });
    }
}

#[must_use]
pub fn fix_integer_literal_separators(env: &Env<'_>, style: &FormatStyle) -> Replacements {
    let mut result = Replacements::default();
    let lang = LangOpts::new(style);
    if !style.is_cpp() || !lang.allow_literal_digit_separator {
        return result;
    }
    let option = &style.integer_literal_separator;
    if option.binary == 0 && option.decimal == 0 && option.hex == 0 {
        return result;
    }
    let binary = Grouping::new(
        option.binary,
        option.binary_min_digits_insert,
        option.binary_max_digits_remove,
    );
    let decimal = Grouping::new(
        option.decimal,
        option.decimal_min_digits_insert,
        option.decimal_max_digits_remove,
    );
    let hex = Grouping::new(
        option.hex,
        option.hex_min_digits_insert,
        option.hex_max_digits_remove,
    );
    for_each_literal(env.code, lang, |location, text| {
        let mut text = text.as_bytes();
        if text.starts_with(b".") {
            return;
        }
        let base = base_of(text);
        let grouping = match base {
            Base::Binary => binary,
            Base::Decimal => decimal,
            Base::Hex => hex,
            Base::Other => return,
        };
        if grouping.digits_per_group == 0 {
            return;
        }
        let suffixes: &[u8] = if base == Base::Hex {
            b"_himnsuyI"
        } else {
            b"_himnsuydI"
        };
        if let Some(number) = text.split(|byte| suffixes.contains(byte)).next() {
            text = number;
        }
        if (base == Base::Decimal && find_any(text, b".eEfFdDmM", 0).is_some())
            || (base == Base::Hex && find_any(text, b".pP", 0).is_some())
        {
            return;
        }
        let start = if text.starts_with(b"0") { 2 } else { 0 };
        let end = find_any(text, b"uUlLzZn", start).unwrap_or(text.len());
        let text = text.get(start..end).unwrap_or_default();
        let digits = text.iter().filter(|&&byte| byte != SEPARATOR).count();
        let separator_count = text.len() - digits;
        let Ok(digit_count) = i32::try_from(digits) else {
            return;
        };
        if digit_count > grouping.max_digits_remove && digit_count < grouping.min_digits_insert {
            return;
        }
        let remove_separator =
            grouping.digits_per_group < 0 || digit_count <= grouping.max_digits_remove;
        if remove_separator && separator_count == 0 {
            return;
        }
        if !remove_separator
            && separator_count > 0
            && has_correct_separators(text, grouping.digits_per_group)
        {
            return;
        }
        let formatted = group_digits(
            text,
            grouping.digits_per_group,
            digit_count,
            remove_separator,
        );
        add(&mut result, location + start, text.len(), formatted);
    });
    result
}

#[derive(Default)]
struct LiteralInfo {
    base_letter: Option<usize>,
    exponent_letter: Option<usize>,
    suffix: Option<usize>,
}

impl LiteralInfo {
    fn new(text: &[u8]) -> Self {
        let mut info = Self::default();
        let [first, second, ..] = text else {
            return info;
        };
        let mut is_hex = false;
        if *first == b'0' {
            is_hex = matches!(second, b'x' | b'X');
            if is_hex || matches!(second, b'b' | b'B' | b'o' | b'O') {
                info.base_letter = Some(1);
            }
        }
        let digits_start = info.base_letter.map_or(0, |position| position + 1);
        let position = find_any(text, b".", digits_start).unwrap_or(digits_start) + 1;
        let trimmed = text.split(|&byte| byte == b'_').next().unwrap_or_default();
        let letters: &[u8] = if is_hex { b"pP" } else { b"eE" };
        info.exponent_letter = find_any(trimmed, letters, position);
        let digits_only = info.exponent_letter.is_some() || !is_hex;
        let suffix_start = info
            .exponent_letter
            .map_or(position, |position| position + 2)
            .min(text.len());
        info.suffix = text
            .iter()
            .skip(suffix_start)
            .position(|&byte| {
                let is_digit = if digits_only {
                    byte.is_ascii_digit()
                } else {
                    byte.is_ascii_hexdigit()
                };
                !is_digit && byte != SEPARATOR
            })
            .map(|index| index + suffix_start);
        info
    }
}

fn push_component(
    formatted: &mut Vec<u8>,
    component: &[u8],
    component_style: NumericLiteralComponentStyle,
) {
    formatted.extend(component.iter().map(|byte| match component_style {
        NumericLiteralComponentStyle::Upper => byte.to_ascii_uppercase(),
        NumericLiteralComponentStyle::Lower => byte.to_ascii_lowercase(),
        NumericLiteralComponentStyle::Leave => *byte,
    }));
}

fn is_reserved_suffix(suffix: &[u8]) -> bool {
    matches!(
        suffix,
        b"d" | b"h" | b"i" | b"if" | b"il" | b"min" | b"ms" | b"ns" | b"s" | b"us" | b"y"
    )
}

fn slice(text: &[u8], start: usize, end: usize) -> &[u8] {
    let head = text.get(..end).unwrap_or(text);
    head.get(start..).unwrap_or_default()
}

fn format_case(literal: &[u8], style: &FormatStyle) -> Vec<u8> {
    let case = &style.numeric_literal_case;
    let info = LiteralInfo::new(literal);
    let mut formatted = Vec::with_capacity(literal.len());
    let digits_start = info.base_letter.map_or(0, |position| position + 1);
    let suffix_start = info.suffix.unwrap_or(literal.len());
    push_component(&mut formatted, slice(literal, 0, digits_start), case.prefix);
    push_component(
        &mut formatted,
        slice(
            literal,
            digits_start,
            info.exponent_letter.unwrap_or(suffix_start),
        ),
        case.hex_digit,
    );
    if let Some(exponent) = info.exponent_letter {
        push_component(
            &mut formatted,
            slice(literal, exponent, suffix_start),
            case.exponent_letter,
        );
    }
    if let Some(position) = info.suffix {
        let suffix = slice(literal, position, literal.len());
        if is_reserved_suffix(suffix) || suffix.starts_with(b"_") {
            formatted.extend_from_slice(suffix);
        } else {
            push_component(&mut formatted, suffix, case.suffix);
        }
    }
    formatted
}

#[must_use]
pub fn fix_numeric_literal_case(env: &Env<'_>, style: &FormatStyle) -> Replacements {
    let mut result = Replacements::default();
    let case = &style.numeric_literal_case;
    let leave = NumericLiteralComponentStyle::Leave;
    if !style.is_cpp()
        || (case.prefix == leave
            && case.hex_digit == leave
            && case.exponent_letter == leave
            && case.suffix == leave)
    {
        return result;
    }
    for_each_literal(env.code, LangOpts::new(style), |location, text| {
        let formatted = format_case(text.as_bytes(), style);
        if formatted != text.as_bytes() {
            add(&mut result, location, text.len(), formatted);
        }
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{
        IntegerLiteralSeparatorStyle, LanguageKind, LanguageStandard, NumericLiteralCaseStyle,
    };

    fn style() -> FormatStyle {
        FormatStyle {
            language: LanguageKind::Cpp,
            standard: LanguageStandard::Latest,
            integer_literal_separator: IntegerLiteralSeparatorStyle {
                binary: 4,
                decimal: 3,
                decimal_min_digits_insert: 5,
                hex: -1,
                ..IntegerLiteralSeparatorStyle::default()
            },
            numeric_literal_case: NumericLiteralCaseStyle {
                exponent_letter: NumericLiteralComponentStyle::Lower,
                hex_digit: NumericLiteralComponentStyle::Upper,
                prefix: NumericLiteralComponentStyle::Lower,
                suffix: NumericLiteralComponentStyle::Upper,
            },
            ..FormatStyle::default()
        }
    }

    fn texts(replacements: &Replacements) -> Vec<(u32, &str)> {
        replacements
            .iter()
            .map(|replacement| (replacement.offset, replacement.text.as_str()))
            .collect()
    }

    #[test]
    fn separators() {
        let code = "0b101010u 1234 12345ll 1'2 0xab'cdu 1234567.0 12345_km 07777777\n";
        let result = fix_integer_literal_separators(&Env::new(code, "a.cpp"), &style());
        assert_eq!(
            texts(&result),
            [
                (2, "10'1010"),
                (15, "12'345"),
                (23, "12"),
                (29, "abcd"),
                (46, "12'345"),
            ]
        );
    }

    #[test]
    fn letter_case() {
        let code = "0XabUl 1E5f 0xAP3 1_Km 1min\n// clang-format off\n0Xa\n";
        let result = fix_numeric_literal_case(&Env::new(code, "a.cpp"), &style());
        assert_eq!(texts(&result), [(0, "0xABUL"), (7, "1e5F"), (12, "0xAp3")]);
    }

    #[test]
    fn suffixes_outside_ascii() {
        let code = "\u{e9} 12345_\u{e9} 0Xab\u{e9} 1\u{4e2d} 0\u{e9} 12345\u{1f600}\n";
        let env = Env::new(code, "a.cpp");
        let result = fix_integer_literal_separators(&env, &style());
        assert_eq!(
            result.apply(code).as_deref(),
            Some("\u{e9} 12'345_\u{e9} 0Xab\u{e9} 1\u{4e2d} 0\u{e9} 12'345\u{1f600}\n")
        );
        let result = fix_numeric_literal_case(&env, &style());
        assert_eq!(
            result.apply(code).as_deref(),
            Some("\u{e9} 12345_\u{e9} 0xAB\u{e9} 1\u{4e2d} 0\u{e9} 12345\u{1f600}\n")
        );
    }
}
