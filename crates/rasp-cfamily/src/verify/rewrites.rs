use super::calls::EndedCalls;
use super::comments::{append, sorted_words};
use super::{Item, describe, describe_change, trailing_commas_may_change};
use crate::budget::{is_spent, is_too_deep_to_lay_out};
use crate::include_sorter::is_header;
use crate::style::{
    EnumTrailingCommaStyle, FormatStyle, QualifierAlignmentStyle, RemoveParenthesesStyle,
    SortUsingDeclarationsOptions,
};
use crate::token::{
    follows_a_result_type, holds_an_angle, is_in_angles, names_a_macro, starts_a_declaration,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::ops::Range;

pub(super) fn difference<'a>(
    style: &FormatStyle,
    left: Vec<Item<'a>>,
    right: Vec<Item<'a>>,
    ended: &EndedCalls<'_>,
) -> Option<String> {
    let may_change_braces = style.insert_braces || style.remove_braces_llvm;
    let left = normalized(style, left);
    let right = normalized(style, right);
    if may_change_braces {
        return compared(&without_braces(&left), &without_braces(&right)).or_else(|| {
            match (braced(style, &left, ended), braced(style, &right, ended)) {
                (Some(left), Some(right)) => compared(&left, &right),
                _ => Some("the braces are nested too deep".to_owned()),
            }
        });
    }
    compared(&left, &right)
}

fn compared(left: &[Item<'_>], right: &[Item<'_>]) -> Option<String> {
    if let Some((a, b)) = left.iter().zip(right).find(|(a, b)| a != b) {
        return Some(describe_change(a, b));
    }
    let extra = left.get(right.len()).or_else(|| right.get(left.len()))?;
    Some(format!("{} is only on one side", describe(extra)))
}

pub(super) fn normalized<'a>(style: &FormatStyle, mut items: Vec<Item<'a>>) -> Vec<Item<'a>> {
    if style.remove_semicolon {
        items = without_empty_statements(items);
    }
    if trailing_commas_may_change(style) {
        let keeps_lists = style.enum_trailing_comma != EnumTrailingCommaStyle::Remove;
        items = without_trailing_commas(items, keeps_lists);
    }
    if style.remove_parentheses != RemoveParenthesesStyle::Leave {
        items = without_double_parentheses(style, items);
    }
    if style.qualifier_alignment != QualifierAlignmentStyle::Leave {
        items = with_qualifiers_in_front(&style.qualifier_order, items);
    }
    if !style.objc_property_attribute_order.is_empty() {
        items = with_sorted_attributes(items);
    }
    if style.sort_using_declarations != SortUsingDeclarationsOptions::Never {
        items = with_sorted_usings(items);
    }
    if style.sort_includes.enabled {
        for item in &mut items {
            if let Item::Includes(lines, comments) = item {
                lines.sort_unstable();
                lines.dedup_by(|current, kept| {
                    current == kept
                        && current
                            .split_once(' ')
                            .is_some_and(|(_, name)| is_header(name))
                });
                *comments = sorted_words(comments);
            }
        }
    }
    items
}

fn partners(items: &[Item<'_>]) -> Vec<usize> {
    let mut partners = vec![usize::MAX; items.len()];
    let mut open: Vec<(usize, &str)> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let opener = match item.code() {
            Some(code @ ("(" | "[" | "{")) => {
                open.push((index, code));
                continue;
            }
            Some(")") => "(",
            Some("]") => "[",
            Some("}") => "{",
            _ => continue,
        };
        if let Some(at) = open.iter().rposition(|&(_, code)| code == opener) {
            let (start, _) = open[at];
            open.truncate(at);
            partners[start] = index;
            partners[index] = start;
        }
    }
    partners
}

fn starts_with_a_letter(code: &str) -> bool {
    code.chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
}

fn kept<'a>(items: Vec<Item<'a>>, is_dropped: &[bool]) -> Vec<Item<'a>> {
    items
        .into_iter()
        .zip(is_dropped)
        .filter(|(_, is_dropped)| !**is_dropped)
        .map(|(item, _)| item)
        .collect()
}

fn may_lose_its_semicolon(items: &[Item<'_>], partners: &[usize], open: usize) -> bool {
    let mut has_parameters = false;
    let mut is_after_parameters = true;
    let mut is_empty = true;
    let mut has_colon = false;
    let mut index = open;
    while index > 0 {
        index -= 1;
        let Some(code) = items[index].code() else {
            continue;
        };
        match code {
            ";" | "{" => break,
            "}" if is_empty || partners[index] == usize::MAX => break,
            "}" if items
                .get(index + 1)
                .and_then(Item::code)
                .is_some_and(|next| {
                    starts_with_a_letter(next)
                        && !matches!(
                            next,
                            "const"
                                | "volatile"
                                | "noexcept"
                                | "override"
                                | "final"
                                | "else"
                                | "while"
                                | "catch"
                        )
                }) =>
            {
                break;
            }
            "struct" | "class" | "union" | "enum"
                if has_colon
                    && !index
                        .checked_sub(1)
                        .and_then(|before| items[before].code())
                        .is_some_and(|before| matches!(before, "<" | ",")) =>
            {
                return false;
            }
            ")" if is_after_parameters && partners[index] != usize::MAX => {
                index = partners[index];
                if !has_parameters && starts_with_a_macro(&items[..index]) {
                    return false;
                }
                has_parameters = true;
            }
            ")" | "]" | "}" if partners[index] != usize::MAX => index = partners[index],
            "namespace" | "extern" | "else" | "do" | "try" => return true,
            "return" => return false,
            "=" if index == 0 || !items[index - 1].is("operator") => return false,
            "const" | "volatile" | "noexcept" | "override" | "final" | "&" | "&&" => {}
            "->" | ":" | "requires" => {
                has_colon |= code == ":";
                is_after_parameters = true;
            }
            _ if !has_parameters && !names_a_macro(code) => is_after_parameters = false,
            _ => {}
        }
        is_empty = false;
    }
    is_empty || has_parameters
}

fn starts_with_a_macro(items: &[Item<'_>]) -> bool {
    let Some((name, before)) = items.split_last() else {
        return false;
    };
    name.code().is_some_and(names_a_macro) && !follows_a_result_type(codes_backwards(before))
}

fn without_empty_statements(items: Vec<Item<'_>>) -> Vec<Item<'_>> {
    let partners = partners(&items);
    let mut is_dropped = vec![false; items.len()];
    let mut may_drop = false;
    let mut closed = None;
    for (index, item) in items.iter().enumerate() {
        if matches!(item, Item::Comment(_)) {
            continue;
        }
        if item.is("}") {
            may_drop = true;
            closed = Some(partners[index]);
        } else if item.is(";") && may_drop {
            is_dropped[index] = closed.take().is_none_or(|open| {
                open != usize::MAX && may_lose_its_semicolon(&items, &partners, open)
            });
        } else {
            may_drop = false;
        }
    }
    kept(items, &is_dropped)
}

fn without_trailing_commas(items: Vec<Item<'_>>, keeps_lists: bool) -> Vec<Item<'_>> {
    let mut is_dropped = vec![false; items.len()];
    for (index, item) in items.iter().enumerate() {
        if item.is("}")
            && let Some(comma) = trailing_comma(&items[..index])
            && !(keeps_lists && ends_with_a_list_macro(&items[..comma]))
        {
            is_dropped[comma] = true;
        }
    }
    kept(items, &is_dropped)
}

fn ends_with_a_list_macro(items: &[Item<'_>]) -> bool {
    let code: Vec<&str> = items
        .iter()
        .rev()
        .take(4096)
        .filter_map(Item::code)
        .collect();
    let mut depth = 0_usize;
    let Some(open) = code.iter().position(|code| {
        match *code {
            ")" => depth += 1,
            "(" => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0
    }) else {
        return false;
    };
    code[open] == "("
        && code
            .get(open + 1)
            .is_some_and(|name| starts_with_a_letter(name))
        && code
            .get(open + 2)
            .is_none_or(|before| matches!(*before, "," | "{" | ")"))
}

fn trailing_comma(items: &[Item<'_>]) -> Option<usize> {
    let mut at = items.len();
    while at > 0 {
        at -= 1;
        match &items[at] {
            Item::Comment(_) => {}
            Item::DirectiveEnd => {
                while at > 0 && !items[at].is("#") {
                    at -= 1;
                }
            }
            Item::Code(code) if code == "," => return Some(at),
            _ => return None,
        }
    }
    None
}

fn without_double_parentheses<'a>(style: &FormatStyle, items: Vec<Item<'a>>) -> Vec<Item<'a>> {
    let partners = partners(&items);
    let mut is_dropped = vec![false; items.len()];
    let returns = style.remove_parentheses == RemoveParenthesesStyle::ReturnStatement;
    let deduced = bodies_that_deduce_references(&items, &partners);
    let lambdas = bodies_with_their_own_results(&items, &partners);
    let is_argument_of_a_macro = arguments_of_macros(&items, &partners);
    let is_argument_of_a_declaration = arguments_of_declarations(&items, &partners);
    for (open, &close) in partners.iter().enumerate() {
        if close == usize::MAX || close < open || !items[open].is("(") {
            continue;
        }
        let before = items[..open]
            .iter()
            .rev()
            .find(|item| !matches!(item, Item::Comment(_)))
            .and_then(Item::code);
        let content = &items[open + 1..close];
        let may_declare = is_argument_of_a_declaration[open]
            && matches!(codes_backwards(content).next(), Some(Some(")" | "]")));
        if is_argument_of_a_macro[open] || may_declare || holds_comma_or_fold(content) {
            continue;
        }
        let is_inside_a_type = open > 1
            && items[open - 1].is("(")
            && items[open - 2].code().is_some_and(|name| {
                matches!(
                    name,
                    "decltype"
                        | "typeof"
                        | "__typeof__"
                        | "__typeof"
                        | "typeof_unqual"
                        | "__attribute__"
                        | "__attribute"
                )
            });
        if is_inside_a_type {
            continue;
        }
        let is_doubled = open > 0 && items[open - 1].is("(") && partners[open - 1] == close + 1;
        let is_returned = returns
            && matches!(before, Some("return" | "co_return"))
            && items[close + 1..]
                .iter()
                .find(|next| !matches!(next, Item::Comment(_)))
                .is_some_and(|next| next.is(";"))
            && !content.is_empty()
            && !is_deduced(&deduced, &lambdas, open);
        let is_argument = matches!(before, Some("(" | ","))
            && items
                .get(close + 1)
                .and_then(Item::code)
                .is_some_and(|next| matches!(next, ")" | "," | "}"))
            && !(holds_an_angle(content.iter().filter_map(Item::code))
                && is_in_angles(codes_backwards(&items[..open])));
        if is_doubled || is_returned || is_argument {
            is_dropped[open] = true;
            is_dropped[close] = true;
        }
    }
    kept(items, &is_dropped)
}

fn arguments_of_declarations(items: &[Item<'_>], partners: &[usize]) -> Vec<bool> {
    let mut is_argument = vec![false; items.len()];
    for (index, item) in items.iter().enumerate().skip(2) {
        let end = partners[index];
        if !item.is("(") || end == usize::MAX || !names_a_variable(&items[..index]) {
            continue;
        }
        let mut at = index + 1;
        while at < end {
            is_argument[at] = true;
            at = if items[at].is("(") && partners[at] != usize::MAX {
                partners[at] + 1
            } else {
                at + 1
            };
        }
    }
    is_argument
}

fn codes_backwards<'i>(items: &'i [Item<'_>]) -> impl Iterator<Item = Option<&'i str>> {
    items
        .iter()
        .rev()
        .filter(|item| !matches!(item, Item::Comment(_)))
        .map(Item::code)
}

fn names_a_variable(items: &[Item<'_>]) -> bool {
    starts_a_declaration(codes_backwards(items))
}

fn arguments_of_macros(items: &[Item<'_>], partners: &[usize]) -> Vec<bool> {
    let local: FxHashSet<&str> = items
        .windows(2)
        .filter(|pair| pair[1] == Item::FunctionMacro)
        .filter_map(|pair| pair[0].code())
        .collect();
    let mut is_argument = vec![false; items.len()];
    let mut end = 0;
    for (index, item) in items.iter().enumerate() {
        is_argument[index] = index < end;
        if index >= end
            && item.is("(")
            && partners[index] != usize::MAX
            && let Some(name) = index.checked_sub(1).and_then(|at| items[at].code())
            && (names_a_macro(name) || local.contains(name))
        {
            end = partners[index];
        }
    }
    is_argument
}

fn is_deduced(deduced: &[Range<usize>], lambdas: &[Range<usize>], at: usize) -> bool {
    let innermost = |bodies: &[Range<usize>]| {
        bodies
            .iter()
            .filter(|body| body.contains(&at))
            .map(|body| body.start)
            .max()
    };
    innermost(deduced).is_some_and(|start| Some(start) >= innermost(lambdas))
}

fn body_after(items: &[Item<'_>], partners: &[usize], at: usize) -> Option<Range<usize>> {
    let open = at
        + items
            .get(at..)?
            .iter()
            .position(|item| item.is("{") || item.is(";"))?;
    let end = partners[open];
    (items[open].is("{") && end != usize::MAX).then_some(open..end)
}

fn bodies_with_their_own_results(items: &[Item<'_>], partners: &[usize]) -> Vec<Range<usize>> {
    let starts_a_body = |index: usize| {
        if items[index].is("struct") || items[index].is("class") || items[index].is("union") {
            return true;
        }
        let open = partners[index];
        items[index].is("]")
            && open != usize::MAX
            && !items[open + 1].is("[")
            && !open
                .checked_sub(1)
                .and_then(|before| items[before].code())
                .is_some_and(|before| {
                    matches!(before, ")" | "]")
                        || starts_with_a_letter(before)
                            && before != "return"
                            && before != "co_return"
                })
    };
    (0..items.len())
        .filter(|&index| starts_a_body(index))
        .filter_map(|index| {
            let mut at = index + 1;
            loop {
                let code = items.get(at)?.code();
                match code {
                    Some("{") if partners[at] != usize::MAX => return Some(at..partners[at]),
                    Some("(" | "[") if partners[at] != usize::MAX => at = partners[at] + 1,
                    Some(";" | ")" | "]" | "}" | "{" | "=") => return None,
                    _ => at += 1,
                }
            }
        })
        .collect()
}

fn names_of_deduced_types<'i>(items: &'i [Item<'_>]) -> FxHashSet<&'i str> {
    let mut found: Vec<&str> = Vec::new();
    let mut users: FxHashMap<&str, Vec<&str>> = FxHashMap::default();
    for part in items.split(|item| *item == Item::DirectiveEnd) {
        let Some(define) = part.iter().rposition(|item| item.is("define")) else {
            continue;
        };
        let Some((name, body)) = part
            .get(define + 1..)
            .and_then(<[Item<'_>]>::split_first)
            .and_then(|(name, body)| Some((name.code()?, body)))
        else {
            continue;
        };
        if body
            .windows(3)
            .any(|w| w[0].is("decltype") && w[1].is("(") && w[2].is("auto"))
        {
            found.push(name);
        }
        for word in body.iter().filter_map(Item::code) {
            users.entry(word).or_default().push(name);
        }
    }
    let mut names = FxHashSet::default();
    while let Some(name) = found.pop() {
        if names.insert(name) {
            found.extend(users.get(name).into_iter().flatten());
        }
    }
    names
}

fn bodies_that_deduce_references(items: &[Item<'_>], partners: &[usize]) -> Vec<Range<usize>> {
    let names = names_of_deduced_types(items);
    (0..items.len())
        .filter(|&at| {
            items[at].is("decltype")
                && items.get(at + 1).is_some_and(|next| next.is("("))
                && items.get(at + 2).is_some_and(|next| next.is("auto"))
                || items[at].code().is_some_and(|code| names.contains(code))
        })
        .filter(|&at| !is_defined(&items[..at]) && names_a_result(items, partners, at))
        .filter_map(|at| body_after(items, partners, at))
        .collect()
}

fn names_a_result(items: &[Item<'_>], partners: &[usize], at: usize) -> bool {
    if at > 0 && items[at - 1].is("->") {
        return true;
    }
    let mut index = at;
    while let Some(before) = index.checked_sub(1) {
        index = before;
        match items[index].code() {
            Some(")" | "]" | "}") if partners[index] != usize::MAX => index = partners[index],
            Some(";" | "{" | "}") => break,
            Some("(") => return false,
            _ => {}
        }
    }
    !is_in_angles(codes_backwards(&items[..at]))
}

fn is_defined(before: &[Item<'_>]) -> bool {
    before
        .iter()
        .rev()
        .take_while(|item| **item != Item::DirectiveEnd)
        .take(4096)
        .any(|item| item.is("define"))
}

fn holds_comma_or_fold(content: &[Item<'_>]) -> bool {
    let mut depth = 0_usize;
    content.iter().any(|item| match item.code() {
        Some("(" | "[" | "{") => {
            depth += 1;
            false
        }
        Some(")" | "]" | "}") => {
            depth = depth.saturating_sub(1);
            false
        }
        Some("," | "...") => depth == 0,
        _ => false,
    })
}

fn start_of_specifiers(items: &[Item<'_>]) -> usize {
    let skip_group = |close: usize, opener: &str, closer: &str| {
        let mut depth = 0_usize;
        let mut parentheses = 0_usize;
        for index in (0..=close).rev() {
            if closer == ">" && items[index].is(")") {
                parentheses += 1;
            } else if closer == ">" && items[index].is("(") {
                parentheses = parentheses.saturating_sub(1);
            } else if parentheses > 0 {
                continue;
            } else if items[index].is(closer) {
                depth += 1;
            } else if items[index].is(opener) {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            } else if items[index].is(";") {
                return None;
            }
        }
        None
    };
    let mut start = items.len();
    while start > 0 {
        let previous = start - 1;
        match &items[previous] {
            Item::Comment(_) => start = previous,
            Item::Code(code) => match code.as_ref() {
                ">" => match skip_group(previous, "<", ">") {
                    Some(open) => start = open,
                    None => break,
                },
                ")" => match skip_group(previous, "(", ")") {
                    Some(open)
                        if open > 0
                            && matches!(
                                items[open - 1].code(),
                                Some(
                                    "decltype"
                                        | "typeof"
                                        | "__typeof__"
                                        | "alignas"
                                        | "_Alignas"
                                        | "__attribute__"
                                        | "__declspec"
                                        | "_BitInt"
                                        | "_Atomic"
                                        | "explicit"
                                )
                            ) =>
                    {
                        start = open;
                    }
                    _ => break,
                },
                "]" => match skip_group(previous, "[", "]") {
                    Some(open) if items.get(open + 1).is_some_and(|next| next.is("[")) => {
                        start = open;
                    }
                    _ => break,
                },
                "template" if previous > 0 && items[previous - 1].is("::") => start = previous,
                "return" | "co_return" | "co_yield" | "co_await" | "case" | "goto" | "throw"
                | "new" | "delete" | "else" | "do" | "operator" | "sizeof" | "using"
                | "template" => break,
                code if code == "::"
                    || code
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphabetic() || c == '_') =>
                {
                    start = previous;
                }
                _ => break,
            },
            _ => break,
        }
    }
    while matches!(items.get(start), Some(Item::Comment(_))) {
        start += 1;
    }
    start
}

fn with_qualifiers_in_front<'a>(order: &[String], items: Vec<Item<'a>>) -> Vec<Item<'a>> {
    let mut out: Vec<Item<'a>> = Vec::with_capacity(items.len());
    let mut moved: Vec<(usize, Item<'a>)> = Vec::new();
    let mut items = items.into_iter().peekable();
    while let Some(item) = items.next() {
        let opens_nothing = !items.peek().is_some_and(|next| next.is("<"));
        let is_qualifier = item
            .code()
            .is_some_and(|code| code != "type" && order.iter().any(|name| name == code));
        let follows_a_class_key = out
            .last()
            .and_then(Item::code)
            .is_some_and(|code| matches!(code, "struct" | "class" | "enum" | "union"));
        if is_qualifier && opens_nothing && !follows_a_class_key {
            moved.push((start_of_specifiers(&out), item));
        } else {
            out.push(item);
        }
    }
    moved.sort_unstable();
    let mut merged = Vec::with_capacity(out.len() + moved.len());
    let mut moved = moved.into_iter().peekable();
    for (index, item) in out.into_iter().enumerate() {
        while let Some((_, qualifier)) = moved.next_if(|(at, _)| *at <= index) {
            merged.push(qualifier);
        }
        merged.push(item);
    }
    merged.extend(moved.map(|(_, qualifier)| qualifier));
    with_joined_comments(merged)
}

fn with_joined_comments(items: Vec<Item<'_>>) -> Vec<Item<'_>> {
    let mut out: Vec<Item<'_>> = Vec::with_capacity(items.len());
    for item in items {
        if let (Item::Comment(comment), Some(Item::Comment(last))) = (&item, out.last_mut()) {
            append(last, comment);
        } else {
            out.push(item);
        }
    }
    out
}

fn with_sorted_attributes(items: Vec<Item<'_>>) -> Vec<Item<'_>> {
    let mut out = Vec::with_capacity(items.len());
    let mut rest = items.into_iter().peekable();
    while let Some(item) = rest.next() {
        let starts = item.is("property") && out.last().is_some_and(|last: &Item<'_>| last.is("@"));
        out.push(item);
        if !starts || !rest.peek().is_some_and(|next| next.is("(")) {
            continue;
        }
        let mut attributes = vec![String::new()];
        let mut closing = None;
        for item in rest.by_ref().skip(1) {
            if item.is(")") {
                closing = Some(item);
                break;
            }
            if item.is(",") {
                attributes.push(String::new());
            } else if let Some(last) = attributes.last_mut() {
                last.push_str(&describe(&item));
                last.push(' ');
            }
        }
        attributes.sort_unstable();
        attributes.dedup();
        out.extend(
            attributes
                .into_iter()
                .map(|attribute| Item::Code(attribute.into())),
        );
        out.extend(closing);
    }
    out
}

fn using_declaration(items: &[Item<'_>]) -> Option<usize> {
    let end = items.iter().position(|item| item.is(";"))?;
    let line = &items[1..end];
    let is_plain = !line.is_empty()
        && !line[0].is("namespace")
        && !line[0].is("enum")
        && line.iter().all(|item| {
            item.code()
                .is_some_and(|code| !matches!(code, "=" | "#" | "{"))
        });
    is_plain.then_some(end)
}

fn with_sorted_usings(items: Vec<Item<'_>>) -> Vec<Item<'_>> {
    let mut out: Vec<Item<'_>> = Vec::with_capacity(items.len());
    let mut index = 0;
    while index < items.len() {
        let item = &items[index];
        if item.is("using")
            && let Some(length) = using_declaration(&items[index..])
        {
            let line = items[index..index + length]
                .iter()
                .filter_map(Item::code)
                .collect::<Vec<_>>()
                .join(" ");
            match out.last_mut() {
                Some(Item::Usings(lines, _)) => lines.push(line),
                Some(Item::Comment(comment)) => {
                    let comment = std::mem::take(comment);
                    out.pop();
                    match out.last_mut() {
                        Some(Item::Usings(lines, comments)) => {
                            comments.push_str(&comment);
                            lines.push(line);
                        }
                        _ => out.push(Item::Usings(vec![line], comment)),
                    }
                }
                _ => out.push(Item::Usings(vec![line], String::new())),
            }
            index += length + 1;
            continue;
        }
        match (item, out.last_mut()) {
            (Item::Comment(comment), Some(Item::Usings(_, comments))) => {
                comments.push_str(comment);
            }
            _ => out.push(item.clone()),
        }
        index += 1;
    }
    for item in &mut out {
        if let Item::Usings(lines, comments) = item {
            lines.sort_unstable();
            lines.dedup();
            *comments = sorted_words(comments);
        }
    }
    out
}

fn without_braces<'a>(items: &[Item<'a>]) -> Vec<Item<'a>> {
    with_joined_comments(
        items
            .iter()
            .filter(|item| !item.is("{") && !item.is("}"))
            .cloned()
            .collect(),
    )
}

fn ended_calls(items: &[Item<'_>], ended: &EndedCalls<'_>) -> Vec<bool> {
    let called = |index: usize| {
        items[index].code().filter(|name| {
            starts_with_a_letter(name) && items.get(index + 1).is_some_and(|next| next.is("("))
        })
    };
    let mut totals: FxHashMap<&str, usize> = FxHashMap::default();
    for name in (0..items.len()).filter_map(called) {
        *totals.entry(name).or_default() += 1;
    }
    let mut counts: FxHashMap<&str, usize> = FxHashMap::default();
    (0..items.len())
        .map(|index| {
            called(index).is_some_and(|name| {
                let count = counts.entry(name).or_default();
                *count += 1;
                ended.has(name, *count, totals[name])
            })
        })
        .collect()
}

fn braced<'a>(
    style: &FormatStyle,
    items: &[Item<'a>],
    ended: &EndedCalls<'_>,
) -> Option<Vec<Item<'a>>> {
    let items: Vec<Item<'a>> = items
        .iter()
        .filter(|item| !matches!(item, Item::Comment(_)))
        .cloned()
        .collect();
    let is_ended = ended_calls(&items, ended);
    let mut braces = Braces {
        is_ended,
        loops: style
            .for_each_macros
            .iter()
            .chain(&style.if_macros)
            .cloned()
            .collect(),
        out: Vec::with_capacity(items.len()),
        items,
        at: 0,
    };
    while braces.at < braces.items.len() {
        braces.token()?;
    }
    Some(braces.out)
}

struct Braces<'a> {
    is_ended: Vec<bool>,
    loops: FxHashSet<String>,
    items: Vec<Item<'a>>,
    at: usize,
    out: Vec<Item<'a>>,
}

impl Braces<'_> {
    fn sees(&self, code: &str) -> bool {
        self.items.get(self.at).is_some_and(|item| item.is(code))
    }

    fn is_keyword(&self, name: &str) -> bool {
        matches!(
            name,
            "if" | "for"
                | "while"
                | "switch"
                | "do"
                | "else"
                | "try"
                | "catch"
                | "return"
                | "__except"
        ) || self.loops.contains(name)
    }

    fn copy(&mut self) {
        self.out.extend(self.items.get(self.at).cloned());
        self.at += 1;
    }

    fn copy_directives(&mut self) {
        while self.sees("#") {
            while self.at < self.items.len() && self.items[self.at] != Item::DirectiveEnd {
                self.copy();
            }
            self.copy();
        }
    }

    fn group(&mut self, close: &str) -> Option<()> {
        self.copy();
        while self.at < self.items.len() && !self.sees(close) {
            if self.sees("}") || self.sees(")") {
                return Some(());
            }
            self.token()?;
        }
        self.copy();
        Some(())
    }

    fn token(&mut self) -> Option<()> {
        if is_too_deep_to_lay_out() || is_spent() {
            return None;
        }
        self.copy_directives();
        match self.items.get(self.at).and_then(Item::code) {
            Some("{") => self.group("}")?,
            Some("(") => self.group(")")?,
            Some("if" | "for" | "while" | "switch") => self.control()?,
            Some(name) if self.loops.contains(name) => self.control()?,
            Some("else") => {
                self.copy();
                self.body()?;
            }
            Some("do") => {
                self.copy();
                self.body()?;
                if self.sees("while") {
                    self.copy();
                    if self.sees("(") {
                        self.group(")")?;
                    }
                }
            }
            _ => self.copy(),
        }
        Some(())
    }

    fn control(&mut self) -> Option<()> {
        let is_if = self.sees("if");
        self.copy();
        while self.at < self.items.len() && !["(", "{", "}", ";"].iter().any(|code| self.sees(code))
        {
            self.copy();
        }
        if self.sees("(") {
            self.group(")")?;
        }
        self.body()?;
        if is_if && self.sees("else") {
            self.copy();
            self.body()?;
        }
        Some(())
    }

    fn body(&mut self) -> Option<()> {
        self.copy_directives();
        let mut end = self.at;
        while self.items.get(end).is_some_and(|item| item.is("["))
            && self.items.get(end + 1).is_some_and(|item| item.is("["))
        {
            end += self.items[end..]
                .iter()
                .position(|item| item.is("]"))
                .map_or(self.items.len(), |close| close + 2);
        }
        let is_a_hint = self
            .items
            .get(self.at + 2)
            .and_then(Item::code)
            .is_some_and(|name| matches!(name, "likely" | "unlikely"));
        if is_a_hint || self.items.get(end).is_some_and(|item| item.is("{")) {
            while self.at < end {
                self.copy();
            }
        }
        if self.sees("{") {
            return self.group("}");
        }
        if self.sees(";") {
            self.out.push(Item::new("{"));
            self.copy();
            self.out.push(Item::new("}"));
            return Some(());
        }
        self.out.push(Item::new("{"));
        self.statement()?;
        if self.sees(";") && self.out.last().is_some_and(|last| last.is("}")) {
            self.copy();
        }
        self.out.push(Item::new("}"));
        Some(())
    }

    fn goes_on(&self) -> bool {
        self.items
            .get(self.at)
            .and_then(Item::code)
            .is_some_and(|code| {
                matches!(
                    code,
                    "." | "->"
                        | "<<"
                        | ">>"
                        | "||"
                        | "&&"
                        | "?"
                        | ":"
                        | "="
                        | "=="
                        | "!="
                        | ","
                        | ")"
                        | ";"
                )
            })
    }

    fn ends_without_semicolon(&mut self) -> Option<bool> {
        let mut brace = self.at;
        while self
            .items
            .get(brace)
            .and_then(Item::code)
            .is_some_and(|code| {
                matches!(
                    code,
                    "asm" | "_asm" | "__asm" | "__asm__" | "volatile" | "__volatile__"
                )
            })
        {
            brace += 1;
        }
        if self.sees("@") {
            brace += 2;
        }
        if brace > self.at && self.items.get(brace).is_some_and(|item| item.is("{")) {
            while self.at < brace {
                self.copy();
            }
            self.group("}")?;
            return Some(!self.sees("@"));
        }
        let is_call = self
            .items
            .get(self.at)
            .and_then(Item::code)
            .is_some_and(|name| starts_with_a_letter(name) && !self.is_keyword(name))
            && self.items.get(self.at + 1).is_some_and(|next| next.is("("));
        if !is_call {
            return Some(false);
        }
        let at = self.at;
        self.copy();
        self.group(")")?;
        let is_ended = !self.goes_on() && self.is_ended.get(at) == Some(&true);
        let mut has_body = !is_ended && self.sees("{");
        if has_body {
            let open = self.at;
            self.group("}")?;
            let mut depth = 0_usize;
            let holds_statements = self.items[open..self.at.min(self.items.len())]
                .iter()
                .filter_map(Item::code)
                .any(|code| {
                    match code {
                        "{" | "(" | "[" => depth += 1,
                        "}" | ")" | "]" => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    depth == 1 && matches!(code, ";" | "}")
                });
            let goes_on = self.goes_on()
                || !holds_statements && ["[", "+", "-"].iter().any(|code| self.sees(code));
            has_body = !goes_on;
        }
        Some(
            has_body
                || self.at >= self.items.len()
                || self.sees("}")
                || self.sees("else")
                || is_ended,
        )
    }

    fn starts_a_statement(&self) -> bool {
        self.items
            .get(self.at)
            .and_then(Item::code)
            .is_some_and(|code| {
                matches!(code, "#" | "::" | "++" | "--")
                    || starts_with_a_letter(code)
                        && !matches!(code, "and" | "or" | "xor" | "bitand" | "bitor" | "not_eq")
            })
    }

    fn statement(&mut self) -> Option<()> {
        self.copy_directives();
        if self.ends_without_semicolon()? {
            return Some(());
        }
        let tries = self.sees("try") || self.sees("__try");
        while self.at < self.items.len() && !self.sees("}") {
            let is_control = self
                .items
                .get(self.at)
                .and_then(Item::code)
                .is_some_and(|code| {
                    matches!(code, "if" | "for" | "while" | "switch") || self.loops.contains(code)
                });
            let ends = self.sees(";");
            let closes = tries && self.sees("{");
            let is_ended_call = self.sees("(")
                && self
                    .at
                    .checked_sub(1)
                    .and_then(|name| self.is_ended.get(name))
                    == Some(&true);
            self.token()?;
            if is_ended_call && self.starts_a_statement() {
                return Some(());
            }
            if ends {
                return Some(());
            }
            if is_control {
                return Some(());
            }
            if closes
                && !["catch", "__except", "__finally"]
                    .iter()
                    .any(|code| self.sees(code))
            {
                return Some(());
            }
        }
        Some(())
    }
}
