//! Ports Prettier's `parseMediaQueries` and the `media-*` cases of its `genericPrint`.

use cow_utils::CowUtils;
use oxc_formatter_core::{
    arena_cow_str,
    builders::{group, indent, soft_line_break_or_space, space},
    write,
};
use oxc_span::Span;
use smallvec::SmallVec;

use crate::{
    comments::write_whole_text,
    print::{CssFormatter, format_with, trim, value, write_maybe_lowercase},
};

pub(super) fn write_media_queries(region: Span, f: &mut CssFormatter<'_, '_>) -> bool {
    let params = f.context().source_text().text_for(&region).trim_ascii();
    if params.contains("#{")
        || params.get(..3).is_some_and(|name| name.eq_ignore_ascii_case("url"))
        || f.context().template_placeholder().is_some()
        || f.context().comments().iter_before(region.end).any(|comment| comment.inline)
    {
        return false;
    }
    f.context().comments().take_before(region.end);
    write!(f, space());
    let end = end_of_query(params);
    if end == params.len() {
        write!(f, group(&format_with(|f| write_media_query(params, f))));
        return true;
    }
    let body = format_with(move |f: &mut CssFormatter<'_, '_>| {
        write_media_query(&params[..end], f);
        let mut rest = &params[end..];
        while let Some(queries) = rest.strip_prefix(',') {
            let (query, after) = queries.split_at(end_of_query(queries));
            write!(f, ",");
            if !query.trim_ascii().is_empty() {
                write!(f, soft_line_break_or_space());
                write_media_query(query, f);
            }
            rest = after;
        }
    });
    write!(f, group(&indent(&body)));
    true
}

fn end_of_comment(source: &str, at: usize) -> Option<usize> {
    let comment = source.as_bytes()[at..].strip_prefix(b"/*")?;
    let length = comment.windows(2).position(|end| end == b"*/");
    Some(length.map_or(source.len(), |length| at + 2 + length + 2))
}

fn end_of_query(queries: &str) -> usize {
    let bytes = queries.as_bytes();
    let mut depth = 0i32;
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'/' => {
                if let Some(end) = end_of_comment(queries, at) {
                    at = end;
                    continue;
                }
            }
            b'(' => depth += 1,
            b')' => depth -= 1,
            b',' if depth == 0 => break,
            _ => {}
        }
        at += 1;
    }
    at
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WordKind {
    Unknown,
    Expression,
    Keyword,
    Type,
}

fn write_media_query<'a>(query: &'a str, f: &mut CssFormatter<'_, 'a>) {
    let mut words: SmallVec<[&'a str; 8]> = SmallVec::new();
    let mut rest = query.trim_ascii();
    while !rest.is_empty() {
        let (word, after) = rest.split_at(end_of_word(rest));
        words.push(word);
        rest = after.trim_ascii_start();
    }
    let kinds = kinds_of(&words);
    for (i, (word, kind)) in words.iter().zip(kinds).enumerate() {
        if i > 0 {
            write!(f, space());
        }
        match word.strip_prefix('(').and_then(|word| word.strip_suffix(')')) {
            Some(feature) => write_media_feature(feature, f),
            None if kind == WordKind::Type
                || kind == WordKind::Keyword && !word.bytes().any(|byte| byte.is_ascii_digit()) =>
            {
                write_text(word, f);
            }
            None => write_whole_text(word, f),
        }
    }
}

fn write_text<'a>(source: &'a str, f: &mut CssFormatter<'_, 'a>) {
    let adjusted = value::adjust_numbers_and_strings(source, f.options(), f.allocator());
    write_whole_text(arena_cow_str(&adjusted, f), f);
}

fn kinds_of(words: &[&str]) -> SmallVec<[WordKind; 8]> {
    use WordKind::{Expression, Keyword, Type, Unknown};
    let mut kinds: SmallVec<[WordKind; 8]> = words
        .iter()
        .map(|word| match *word {
            "not" | "only" | "and" => Keyword,
            _ if word.starts_with('(') => Expression,
            _ => Unknown,
        })
        .collect();
    for i in 0..kinds.len() {
        if kinds[i] != Unknown {
            continue;
        }
        let kind_at = |at: usize| kinds.get(at).copied();
        let next = kind_at(i + 1);
        kinds[i] = if let Some(before) = i.checked_sub(1) {
            match (kinds[before], words[before]) {
                (Expression, _) => Keyword,
                (_, "not" | "only") => Type,
                (_, "and") => Expression,
                (Type, _) if next == Some(Expression) => Keyword,
                (Type, _) => Expression,
                _ => Unknown,
            }
        } else if matches!(next, None | Some(Expression | Keyword)) {
            Type
        } else {
            match (kind_at(2), kind_at(3)) {
                (Some(Expression), _) => {
                    kinds[1] = Keyword;
                    Type
                }
                (Some(Keyword), _) => {
                    kinds[1] = Type;
                    Keyword
                }
                (_, Some(Expression)) => {
                    kinds[1] = Type;
                    kinds[2] = Keyword;
                    Keyword
                }
                _ => Unknown,
            }
        };
    }
    kinds
}

fn end_of_word(rest: &str) -> usize {
    let bytes = rest.as_bytes();
    let mut depth = i32::from(bytes[0] == b'(');
    let mut at = usize::from(bytes[0] == b'(');
    while let Some(byte) = bytes.get(at) {
        if let Some(end) = end_of_comment(rest, at) {
            at = end;
        } else {
            match byte {
                b'(' | b'{' if at > 0 => depth += 1,
                b')' | b'}' if at > 0 => depth -= 1,
                _ => {}
            }
            at += 1;
            if depth == 0 && *byte == b')' {
                return at;
            }
        }
        if depth == 0 && bytes.get(at).is_none_or(u8::is_ascii_whitespace) {
            return at;
        }
    }
    bytes.len()
}

fn write_media_feature<'a>(feature: &'a str, f: &mut CssFormatter<'_, 'a>) {
    let colon = colon_of(feature);
    let mut name = trim(&feature[..colon.unwrap_or(feature.len())]);
    write!(f, "(");
    while let Some(start) = name.find("/*") {
        let end = end_of_comment(name, start).unwrap_or(name.len());
        write_feature_name(&name[..start], f);
        write_whole_text(&name[start..end], f);
        name = &name[end..];
    }
    write_feature_name(name, f);
    if let Some(colon) = colon {
        write!(f, [":", space()]);
        write_text(trim(&feature[colon + 1..]), f);
    }
    write!(f, ")");
}

fn write_feature_name<'a>(name: &'a str, f: &mut CssFormatter<'_, 'a>) {
    if name.is_empty() {
        return;
    }
    let mut name = name;
    if name.contains("  ") {
        let mut joined = String::with_capacity(name.len());
        for letter in name.chars() {
            if letter != ' ' || !joined.ends_with(' ') {
                joined.push(letter);
            }
        }
        name = f.allocator().alloc_str(&joined);
    }
    if !name.contains('\n') {
        write_maybe_lowercase(name, f);
    } else if name.contains(['$', '@', '#']) || name.starts_with("--") {
        write_whole_text(name, f);
    } else {
        write_whole_text(arena_cow_str(&name.cow_to_ascii_lowercase(), f), f);
    }
}

fn colon_of(feature: &str) -> Option<usize> {
    let bytes = feature.as_bytes();
    let mut quote = None;
    let mut depth = 0i32;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if quote.is_none()
            && let Some(end) = end_of_comment(feature, at)
        {
            at = end;
            continue;
        }
        match (byte, quote) {
            (b'"' | b'\'', None) => quote = Some(byte),
            (_, Some(open)) if open == byte && bytes[at - 1] != b'\\' => quote = None,
            (b'{', None) => depth += 1,
            (b'}', None) => depth -= 1,
            (b':', None) if depth == 0 => return Some(at),
            _ => {}
        }
        at += 1;
    }
    None
}
