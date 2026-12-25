use super::comments::{append, sorted_words};
use super::{Item, describe, describe_change, trailing_commas_may_change};
use crate::budget::{is_spent, is_too_deep_to_lay_out, vec_for};
use crate::include_sorter::is_header;
use crate::macros::{LITERAL, Names, Piece, Statements};
use crate::nesting::Branches;
use crate::style::{
    EnumTrailingCommaStyle, FormatStyle, QualifierAlignmentStyle, RemoveParenthesesStyle,
    SortUsingDeclarationsOptions,
};
use crate::token::{
    follows_a_result_type, holds_an_angle, is_a_declaration, is_a_declaration_with_a_scope,
    is_a_hint, is_behind_parameters, is_decltype, is_in_angles, may_name_a_macro,
    may_need_double_parentheses, names_a_macro, starts_a_declaration, takes_a_type,
};
use crate::using_sorter::{UsedName, used_names};
use rustc_hash::{FxHashMap, FxHashSet};
use std::ops::Range;

pub(super) fn difference<'a>(
    style: &FormatStyle,
    left: Vec<Item<'a>>,
    right: Vec<Item<'a>>,
    names: &Names<'_>,
) -> Option<String> {
    let may_change_braces = style.insert_braces || style.remove_braces_llvm;
    let left = normalized(style, left, names);
    let right = normalized(style, right, names);
    if may_change_braces {
        if braces_in_conditions(&left) != braces_in_conditions(&right) {
            return Some("a brace and its partner are not in the same `#if`".to_owned());
        }
        let same_statements = |left: &[Item<'a>], right: &[Item<'a>]| match (
            braced(style, left, names),
            braced(style, right, names),
        ) {
            (Some((left, bare)), Some((right, now_bare))) => compared(&left, &right)
                .or_else(|| (now_bare > bare).then(|| "a declaration lost its braces".to_owned())),
            _ => Some("the braces are nested too deep".to_owned()),
        };
        return compared(&without_braces(&left), &without_braces(&right))
            .or_else(|| same_statements(&left, &right))
            .or_else(|| {
                if left == right {
                    return None;
                }
                (0..branches(&left)).find_map(|branch| {
                    same_statements(&in_branch(&left, branch), &in_branch(&right, branch))
                })
            });
    }
    compared(&left, &right)
}

const MOST_BRANCHES: usize = 8;
const MOST_DEPENDENCIES: usize = 100_000;
const MOST_CLASS_CODES: usize = 4096;

fn starts_a_branch(code: &str) -> bool {
    matches!(code, "else" | "elif" | "elifdef" | "elifndef")
}

fn conditions<'i>(items: &'i [Item<'_>]) -> impl Iterator<Item = (usize, &'i str)> {
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.is("#"))
        .filter_map(|(at, _)| Some((at, code_at(items, at + 1)?)))
        .filter(|(_, code)| {
            matches!(*code, "if" | "ifdef" | "ifndef" | "endif") || starts_a_branch(code)
        })
}

fn branches(items: &[Item<'_>]) -> usize {
    let mut open = Vec::new();
    let mut most = 0;
    for (_, code) in conditions(items) {
        if starts_a_branch(code) {
            if let Some(count) = open.last_mut() {
                *count += 1;
            }
        } else if code == "endif" {
            open.pop();
        } else {
            open.push(1_usize);
        }
        most = most.max(open.last().map_or(0, |count| count + 1));
    }
    most.min(MOST_BRANCHES)
}

fn in_branch<'a>(items: &[Item<'a>], branch: usize) -> Vec<Item<'a>> {
    let mut picked = vec_for(items.len());
    let mut open: Vec<(usize, bool)> = Vec::new();
    let mut from = 0;
    for (at, code) in conditions(items) {
        if open.iter().all(|(_, is_picked)| *is_picked) {
            picked.extend_from_slice(items.get(from..at).unwrap_or_default());
        }
        match code {
            "endif" => {
                open.pop();
            }
            _ if starts_a_branch(code) => {
                if let Some((index, is_picked)) = open.last_mut() {
                    *index += 1;
                    *is_picked = *index == branch || code == "else" && *index < branch;
                }
            }
            _ => open.push((0, branch == 0)),
        }
        let end = items
            .iter()
            .skip(at)
            .position(|item| *item == Item::DirectiveEnd);
        from = end.map_or(items.len(), |length| at + length + 1);
    }
    if open.iter().all(|(_, is_picked)| *is_picked) {
        picked.extend_from_slice(items.get(from..).unwrap_or_default());
    }
    picked
}

fn braces_in_conditions(items: &[Item<'_>]) -> Vec<isize> {
    let mut balances = Vec::new();
    let mut open = Vec::new();
    let mut balance = 0;
    for (index, item) in items.iter().enumerate() {
        match item.code() {
            Some("{") => balance += 1,
            Some("}") => balance -= 1,
            Some("#") => match code_at(items, index + 1) {
                Some("if" | "ifdef" | "ifndef") => open.push(std::mem::take(&mut balance)),
                Some("else" | "elif" | "elifdef" | "elifndef") => {
                    balances.push(std::mem::take(&mut balance));
                }
                Some("endif") => {
                    balances.push(balance);
                    balance = open.pop().unwrap_or_default();
                }
                _ => {}
            },
            _ => {}
        }
    }
    balances.push(balance);
    balances
}

fn compared(left: &[Item<'_>], right: &[Item<'_>]) -> Option<String> {
    if let Some((a, b)) = left.iter().zip(right).find(|(a, b)| a != b) {
        return Some(describe_change(a, b));
    }
    let extra = left.get(right.len()).or_else(|| right.get(left.len()))?;
    Some(format!("{} is only on one side", describe(extra)))
}

pub(super) fn normalized<'a>(
    style: &FormatStyle,
    mut items: Vec<Item<'a>>,
    names: &Names<'_>,
) -> Vec<Item<'a>> {
    if style.remove_semicolon {
        items = with_joined_comments(without_empty_statements(items, names));
    }
    if trailing_commas_may_change(style) {
        let keeps_lists = style.enum_trailing_comma != EnumTrailingCommaStyle::Remove;
        items = without_trailing_commas(items, keeps_lists, names);
    }
    if style.remove_parentheses != RemoveParenthesesStyle::Leave {
        loop {
            let known = items.len();
            items = without_double_parentheses(style, items);
            if items.len() == known || is_spent() {
                break;
            }
        }
        items = with_joined_comments(items);
    }
    if style.qualifier_alignment != QualifierAlignmentStyle::Leave {
        items = with_qualifiers_in_front(&style.qualifier_order, items, names);
    }
    if !style.objc_property_attribute_order.is_empty() {
        items = with_sorted_attributes(items);
    }
    if style.sort_using_declarations != SortUsingDeclarationsOptions::Never {
        items = with_sorted_usings(&items, &style.loop_macros().collect());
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

fn is_at(items: &[Item<'_>], index: usize, code: &str) -> bool {
    items.get(index).is_some_and(|item| item.is(code))
}

fn code_at<'i>(items: &'i [Item<'_>], index: usize) -> Option<&'i str> {
    items.get(index)?.code()
}

fn code_before<'i>(items: &'i [Item<'_>], index: usize) -> Option<&'i str> {
    code_at(items, index.checked_sub(1)?)
}

fn up_to<'i, 'a>(items: &'i [Item<'a>], end: usize) -> &'i [Item<'a>] {
    items.get(..end).unwrap_or(items)
}

fn partner(partners: &[Option<usize>], index: usize) -> Option<usize> {
    partners.get(index).copied().flatten()
}

fn mark(marks: &mut [bool], index: usize) {
    if let Some(mark) = marks.get_mut(index) {
        *mark = true;
    }
}

fn partners(items: &[Item<'_>]) -> Vec<Option<usize>> {
    let mut partners = vec![None; items.len()];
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
        if let Some(at) = open.iter().rposition(|&(_, code)| code == opener)
            && let Some((start, _)) = open.drain(at..).next()
        {
            for (at, partner) in [(start, index), (index, start)] {
                if let Some(known) = partners.get_mut(at) {
                    *known = Some(partner);
                }
            }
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

fn may_lose_its_semicolon(
    items: &[Item<'_>],
    partners: &[Option<usize>],
    names: &Names<'_>,
    open: usize,
) -> bool {
    let mut has_parameters = false;
    let mut is_after_parameters = true;
    let mut is_empty = true;
    let mut has_colon = false;
    let mut index = open;
    while index > 0 {
        index -= 1;
        if items.get(index) == Some(&Item::DirectiveEnd)
            && let Some(hash) = start_of_directive(up_to(items, index))
        {
            index = hash;
            continue;
        }
        let Some(code) = code_at(items, index) else {
            continue;
        };
        if let Some(template) = start_of_a_template(items, partners, index) {
            index = template;
            continue;
        }
        let partner = partner(partners, index);
        match code {
            ";" | "{" => break,
            "}" if is_empty || partner.is_none() => break,
            "}" if items
                .get(index + 1)
                .and_then(Item::code)
                .is_some_and(|next| {
                    starts_with_a_letter(next)
                        && !is_behind_parameters(next)
                        && !matches!(next, "else" | "while" | "catch")
                }) =>
            {
                break;
            }
            "struct" | "class" | "union" | "enum"
                if has_colon && !matches!(code_before(items, index), Some("<" | ",")) =>
            {
                return false;
            }
            ")" | "]" | "}" if let Some(partner) = partner => {
                index = partner;
                if code == ")" && is_after_parameters {
                    if !has_parameters
                        && starts_with_a_macro(
                            initialized_by(items, partners, index)
                                .unwrap_or_else(|| up_to(items, index)),
                            names,
                        )
                    {
                        return false;
                    }
                    has_parameters = true;
                }
            }
            "namespace" | "extern" => return true,
            "else" | "do" | "try" => return is_empty,
            "return" | "co_return" | "co_yield" => return false,
            "throw" if code_at(items, index + 1) != Some("(") => return false,
            "=" | "co_await" if code_before(items, index) != Some("operator") => return false,
            "&" | "&&" => {}
            _ if is_behind_parameters(code) => {}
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

fn start_of_a_template(
    items: &[Item<'_>],
    partners: &[Option<usize>],
    end: usize,
) -> Option<usize> {
    let mut depth = 0_usize;
    let mut at = end + 1;
    for _ in 0..MOST_CLASS_CODES {
        at = at.checked_sub(1)?;
        match code_at(items, at) {
            Some(">") => depth += 1,
            Some(">>") => depth += 2,
            Some("<") => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    let template = at.checked_sub(1)?;
                    return is_at(items, template, "template").then_some(template);
                }
            }
            Some(")" | "]" | "}") if depth > 0 => at = partner(partners, at)?,
            Some(";" | "{") => return None,
            _ if depth == 0 => return None,
            _ => {}
        }
    }
    None
}

fn initialized_by<'i>(
    items: &'i [Item<'_>],
    partners: &[Option<usize>],
    parenthesis: usize,
) -> Option<&'i [Item<'i>]> {
    let mut at = parenthesis;
    while let Some(before) = at.checked_sub(1) {
        at = before;
        match code_at(items, at) {
            Some(")" | "]") => at = partner(partners, at)?,
            Some("}") if is_at(items, at + 1, ",") => at = partner(partners, at)?,
            Some(";" | "{" | "}" | "(" | "?") => return None,
            Some(":") => {
                let mut end = at.checked_sub(1)?;
                while code_at(items, end) != Some(")") {
                    code_at(items, end)
                        .filter(|code| matches!(*code, "noexcept" | "const" | "volatile"))?;
                    end = end.checked_sub(1)?;
                }
                return Some(up_to(items, partner(partners, end)?));
            }
            _ => {}
        }
    }
    None
}

fn starts_with_a_macro(items: &[Item<'_>], names: &Names<'_>) -> bool {
    let Some((name, before)) = items.split_last() else {
        return false;
    };
    name.code()
        .is_some_and(|name| names_a_macro(name) || names.defined.contains(name))
        && !follows_a_result_type(codes_backwards(before))
}

fn without_empty_statements<'a>(items: Vec<Item<'a>>, names: &Names<'_>) -> Vec<Item<'a>> {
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
            closed = Some(partner(&partners, index));
        } else if item.is(";") && may_drop {
            let may_lose = closed.take().is_none_or(|open| {
                open.is_some_and(|open| may_lose_its_semicolon(&items, &partners, names, open))
            });
            if may_lose {
                mark(&mut is_dropped, index);
            }
        } else {
            may_drop = false;
        }
    }
    kept(items, &is_dropped)
}

fn without_trailing_commas<'a>(
    items: Vec<Item<'a>>,
    keeps_lists: bool,
    names: &Names<'_>,
) -> Vec<Item<'a>> {
    let mut is_dropped = vec![false; items.len()];
    let in_directive = directives(&items);
    for (index, item) in items.iter().enumerate() {
        if item.is("}")
            && in_directive.get(index) == Some(&false)
            && let Some(comma) = trailing_comma(up_to(&items, index))
            && !(keeps_lists && ends_with_a_list_macro(up_to(&items, comma), names))
        {
            mark(&mut is_dropped, comma);
        }
    }
    with_joined_comments(kept(items, &is_dropped))
}

fn ends_with_a_list_macro(items: &[Item<'_>], names: &Names<'_>) -> bool {
    let code: Vec<&str> = items
        .iter()
        .rev()
        .take(4096)
        .filter_map(Item::code)
        .collect();
    if code.first().is_some_and(|last| names.ends_a_list(last)) {
        return true;
    }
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
    code.get(open) == Some(&"(")
        && code
            .get(open + 1)
            .is_some_and(|name| starts_with_a_letter(name))
        && (code
            .get(open + 1)
            .is_some_and(|name| names.ends_a_list(name))
            || code
                .get(open + 2)
                .is_none_or(|before| matches!(*before, "," | "{" | ")")))
}

pub fn start_of_directive(items: &[Item<'_>]) -> Option<usize> {
    items
        .iter()
        .enumerate()
        .rev()
        .take_while(|(_, item)| **item != Item::DirectiveEnd)
        .filter(|(_, item)| item.is("#"))
        .last()
        .map(|(at, _)| at)
}

fn trailing_comma(items: &[Item<'_>]) -> Option<usize> {
    let mut end = items.len();
    while end > 0 {
        let at = end - 1;
        end = at;
        match items.get(at)? {
            Item::Comment(_) => {}
            Item::DirectiveEnd => end = start_of_directive(up_to(items, at))?,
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
    let local = defined_macros(&items);
    let is_argument_of_a_macro = arguments_of(&items, &partners, |name| {
        may_need_double_parentheses(name) || local.contains(name)
    });
    let is_argument_of_a_call = arguments_of(&items, &partners, may_name_a_macro);
    let is_argument_of_a_declaration = arguments_of_declarations(&items, &partners);
    let is_marked = |marks: &[bool], index: usize| marks.get(index) != Some(&false);
    for (open, close) in partners.iter().enumerate() {
        let Some(close) = *close else {
            continue;
        };
        if is_spent() {
            break;
        }
        let Some(content) = items.get(open + 1..close) else {
            continue;
        };
        if !is_at(&items, open, "(") {
            continue;
        }
        let before = codes_backwards(up_to(&items, open)).next().flatten();
        let may_declare = is_marked(&is_argument_of_a_declaration, open)
            && matches!(codes_backwards(content).next(), Some(Some(")" | "]")));
        let holds_arguments =
            is_marked(&is_argument_of_a_call, open) && holds_a_comma_outside_parentheses(content);
        if is_marked(&is_argument_of_a_macro, open)
            || may_declare
            || holds_arguments
            || holds_comma_or_fold(content)
        {
            continue;
        }
        let is_code = |index: &usize| !matches!(items.get(*index), Some(Item::Comment(_)));
        let outer = (0..open)
            .rev()
            .find(is_code)
            .filter(|&outer| is_at(&items, outer, "("));
        let next = (close + 1..items.len()).find(is_code);
        let is_inside_a_type = outer
            .and_then(|outer| code_before(&items, outer))
            .is_some_and(takes_a_type);
        if is_inside_a_type {
            continue;
        }
        let is_doubled =
            next.is_some() && outer.is_some_and(|outer| partner(&partners, outer) == next);
        let is_returned = returns
            && matches!(before, Some("return" | "co_return"))
            && next.is_some_and(|next| is_at(&items, next, ";"))
            && !content.is_empty()
            && !is_deduced(&deduced, &lambdas, open);
        let is_argument = matches!(before, Some("(" | ","))
            && next
                .and_then(|next| code_at(&items, next))
                .is_some_and(|next| matches!(next, ")" | "," | "}"))
            && !(holds_an_angle(content.iter().filter_map(Item::code))
                && is_in_angles(codes_backwards(up_to(&items, open))));
        if is_doubled || is_returned || is_argument {
            mark(&mut is_dropped, open);
            mark(&mut is_dropped, close);
        }
    }
    kept(items, &is_dropped)
}

fn arguments_of_declarations(items: &[Item<'_>], partners: &[Option<usize>]) -> Vec<bool> {
    let mut is_argument = vec![false; items.len()];
    for (index, item) in items.iter().enumerate().skip(2) {
        let Some(end) = partner(partners, index)
            .filter(|_| item.is("(") && names_a_variable(up_to(items, index)))
        else {
            continue;
        };
        let mut at = index + 1;
        while at < end {
            mark(&mut is_argument, at);
            at = partner(partners, at)
                .filter(|_| is_at(items, at, "("))
                .unwrap_or(at)
                + 1;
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

fn defined_macros<'i>(items: &'i [Item<'_>]) -> FxHashSet<&'i str> {
    (0..items.len())
        .filter(|&at| is_at(items, at, "#") && is_at(items, at + 1, "define"))
        .filter_map(|at| code_at(items, at + 2))
        .collect()
}

fn arguments_of(
    items: &[Item<'_>],
    partners: &[Option<usize>],
    is_wanted: impl Fn(&str) -> bool,
) -> Vec<bool> {
    let mut is_argument = vec![false; items.len()];
    let mut end = 0;
    for (index, (item, is_argument)) in items.iter().zip(&mut is_argument).enumerate() {
        *is_argument = index < end;
        if index >= end
            && item.is("(")
            && let Some(close) = partner(partners, index)
            && code_before(items, index).is_some_and(&is_wanted)
        {
            end = close;
        }
    }
    is_argument
}

fn holds_a_comma_outside_parentheses(content: &[Item<'_>]) -> bool {
    let mut depth = 0_usize;
    content.iter().any(|item| {
        match item.code() {
            Some("(") => depth += 1,
            Some(")") => depth = depth.saturating_sub(1),
            Some(",") => return depth == 0,
            _ => {}
        }
        false
    })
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

fn body_after(items: &[Item<'_>], partners: &[Option<usize>], at: usize) -> Option<Range<usize>> {
    let open = at
        + items
            .get(at..)?
            .iter()
            .position(|item| item.is("{") || item.is(";"))?;
    let end = partner(partners, open)?;
    is_at(items, open, "{").then_some(open..end)
}

fn bodies_with_their_own_results(
    items: &[Item<'_>],
    partners: &[Option<usize>],
) -> Vec<Range<usize>> {
    let starts_a_body = |index: usize| match code_at(items, index) {
        Some("struct" | "class" | "union") => true,
        Some("]") => partner(partners, index).is_some_and(|open| {
            !is_at(items, open + 1, "[")
                && !code_before(items, open).is_some_and(|before| {
                    matches!(before, ")" | "]")
                        || starts_with_a_letter(before)
                            && before != "return"
                            && before != "co_return"
                })
        }),
        _ => false,
    };
    (0..items.len())
        .filter(|&index| starts_a_body(index))
        .filter_map(|index| {
            let mut at = index + 1;
            loop {
                let code = items.get(at)?.code();
                match (code, partner(partners, at)) {
                    (Some("{"), Some(end)) => return Some(at..end),
                    (Some("(" | "["), Some(end)) => at = end + 1,
                    (Some(";" | ")" | "]" | "}" | "{" | "="), _) => return None,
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
        if body.windows(3).any(|words| is_deduced_type(words, 0)) {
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

fn is_deduced_type(items: &[Item<'_>], at: usize) -> bool {
    code_at(items, at).is_some_and(is_decltype)
        && is_at(items, at + 1, "(")
        && is_at(items, at + 2, "auto")
}

fn bodies_that_deduce_references(
    items: &[Item<'_>],
    partners: &[Option<usize>],
) -> Vec<Range<usize>> {
    let names = names_of_deduced_types(items);
    (0..items.len())
        .filter(|&at| {
            is_deduced_type(items, at)
                || code_at(items, at).is_some_and(|code| names.contains(code))
        })
        .filter(|&at| !is_defined(up_to(items, at)) && names_a_result(items, partners, at))
        .filter_map(|at| body_after(items, partners, at))
        .collect()
}

fn names_a_result(items: &[Item<'_>], partners: &[Option<usize>], at: usize) -> bool {
    if code_before(items, at) == Some("->") {
        return true;
    }
    let mut index = at;
    while let Some(before) = index.checked_sub(1) {
        index = before;
        match (code_at(items, index), partner(partners, index)) {
            (Some(")" | "]" | "}"), Some(open)) => index = open,
            (Some(";" | "{" | "}"), _) => break,
            (Some("("), _) => return false,
            _ => {}
        }
    }
    !is_in_angles(codes_backwards(up_to(items, at)))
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

fn start_of_specifiers(items: &[Item<'_>], names: &Names<'_>) -> usize {
    let skip_group = |close: usize, opener: &str, closer: &str| {
        let mut depth = 0_usize;
        let mut parentheses = 0_usize;
        for (index, item) in items.iter().enumerate().take(close + 1).rev() {
            if closer == ">" && item.is(")") {
                parentheses += 1;
            } else if closer == ">" && item.is("(") {
                parentheses = parentheses.saturating_sub(1);
            } else if parentheses == 0 {
                if item.is(closer) {
                    depth += 1;
                } else if item.is(opener) {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(index);
                    }
                } else if item.is(";") {
                    return None;
                }
            }
        }
        None
    };
    let mut start = items.len();
    while let Some(previous) = start.checked_sub(1)
        && let Some(item) = items.get(previous)
    {
        match item {
            Item::Code(code) => match code.as_ref() {
                name if names.is_unlike_a_type(name) => break,
                ">" => match skip_group(previous, "<", ">") {
                    Some(open) => start = open,
                    None => break,
                },
                ")" => match skip_group(previous, "(", ")") {
                    Some(open)
                        if matches!(
                            code_before(items, open),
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
                "template" if code_before(items, previous) == Some("::") => start = previous,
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
    start
}

fn with_qualifiers_in_front<'a>(
    order: &[String],
    items: Vec<Item<'a>>,
    names: &Names<'_>,
) -> Vec<Item<'a>> {
    let mut out: Vec<Item<'a>> = vec_for(items.len());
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
            moved.push((start_of_specifiers(&out, names), item));
        } else {
            out.push(item);
        }
    }
    moved.sort_unstable();
    let mut merged = vec_for(out.len() + moved.len());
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
    let mut out: Vec<Item<'_>> = vec_for(items.len());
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
    let mut out = vec_for(items.len());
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
    let line = items.get(1..end)?;
    let is_plain = line
        .first()
        .is_some_and(|first| !first.is("namespace") && !first.is("enum"))
        && line.iter().all(|item| {
            item.code()
                .is_some_and(|code| !matches!(code, "=" | "#" | "{"))
        });
    is_plain.then_some(end)
}

fn last_code(items: &[Item<'_>]) -> Option<usize> {
    items
        .iter()
        .rposition(|item| !matches!(item, Item::Comment(_)))
}

fn is_a_body(
    items: &[Item<'_>],
    partners: &[Option<usize>],
    loops: &FxHashSet<&str>,
    start: usize,
    end: usize,
) -> bool {
    let Some(mut before) = last_code(up_to(items, start)) else {
        return false;
    };
    let next = items
        .iter()
        .skip(end)
        .find(|item| !matches!(item, Item::Comment(_)));
    if is_at(items, before, "{") && next.is_some_and(|next| next.is("}")) {
        let Some(header) = last_code(up_to(items, before)) else {
            return false;
        };
        before = header;
    }
    while is_at(items, before, ":")
        && code_before(items, before).is_some_and(starts_with_a_letter)
        && let Some(label) = before.checked_sub(1)
        && let Some(header) = last_code(up_to(items, label))
    {
        before = header;
    }
    match code_at(items, before) {
        Some("else" | "do" | "]") => true,
        Some(")") => partner(partners, before).is_some_and(|open| {
            let mut words = up_to(items, open).iter().rev().filter_map(Item::code);
            words.next().is_some_and(|word| {
                matches!(word, "if" | "for" | "while" | "switch")
                    || loops.contains(word)
                    || matches!(word, "constexpr" | "co_await" | "consteval")
            })
        }),
        _ => false,
    }
}

fn belongs_to_an_attribute(items: &[Item<'_>], open: usize, close: usize) -> bool {
    let Some(name) = open.checked_sub(1) else {
        return false;
    };
    let comes_before_a_name = code_at(items, close + 1).is_some_and(|next| {
        starts_with_a_letter(next)
            && !names_a_macro(next)
            && !is_behind_parameters(next)
            && !matches!(next, "try" | "requires")
    });
    let is_behind_the_key = matches!(code_before(items, name), Some("class" | "struct" | "union"));
    comes_before_a_name
        || is_behind_the_key
        || code_at(items, name).is_some_and(|name| {
            names_a_macro(name)
                || matches!(name, "alignas" | "_Alignas" | "__declspec" | "(")
                || name.starts_with("__attribute")
        })
}

fn opens_a_class(
    items: &[Item<'_>],
    partners: &[Option<usize>],
    in_directive: &[bool],
    brace: usize,
) -> bool {
    let mut has_parameters = false;
    let mut angles = 0_usize;
    let mut at = brace;
    for _ in 0..MOST_CLASS_CODES {
        let Some(before) = at.checked_sub(1) else {
            return false;
        };
        at = before;
        if in_directive.get(at).copied().unwrap_or_default() {
            continue;
        }
        let Some(code) = code_at(items, at) else {
            continue;
        };
        match code {
            ")" | "]" | "}" => {
                let ends_a_body = code == "}"
                    && !matches!(code_at(items, at + 1), Some(">" | ">>" | "," | ")" | "::"));
                let Some(open) = partner(partners, at).filter(|_| !ends_a_body) else {
                    return false;
                };
                has_parameters |=
                    code == ")" && angles == 0 && !belongs_to_an_attribute(items, open, at);
                at = open;
            }
            ";" | "{" => return false,
            "->" if angles == 0 => return false,
            ">" => angles += 1,
            ">>" => angles += 2,
            "<" => angles = angles.saturating_sub(1),
            ":" => has_parameters = false,
            "class" | "struct" | "union"
                if angles == 0 && !matches!(code_before(items, at), Some("<" | ",")) =>
            {
                return !has_parameters;
            }
            _ => {}
        }
    }
    false
}

fn directives(items: &[Item<'_>]) -> Vec<bool> {
    let mut is_open = false;
    items
        .iter()
        .map(|item| {
            is_open = (is_open || item.is("#")) && !matches!(item, Item::DirectiveEnd);
            is_open
        })
        .collect()
}

struct UsingLine {
    text: String,
    in_class: bool,
}

fn dependencies(lines: &[UsingLine], defined: &FxHashSet<&str>) -> Vec<String> {
    let names: Vec<_> = lines
        .iter()
        .map(|line| used_names(line.text.split(' '), line.in_class))
        .collect();
    let mut users: FxHashMap<&str, Vec<(usize, &str)>> = FxHashMap::default();
    for (at, (line, names)) in lines.iter().zip(&names).enumerate() {
        for scope in names.iter().flat_map(|name| &name.scopes) {
            users.entry(scope).or_default().push((at, &line.text));
        }
    }
    let mut found = Vec::new();
    for (at, (line, names)) in lines.iter().zip(&names).enumerate() {
        let line = &line.text;
        let users = names.iter().filter_map(|name| users.get(name.introduced?));
        for &(place, user) in users.flatten().filter(|(_, user)| user != line) {
            if found.len() > MOST_DEPENDENCIES {
                return lines.iter().map(|line| line.text.clone()).collect();
            }
            found.push(if at < place {
                format!("{line} before {user}")
            } else {
                format!("{user} before {line}")
            });
        }
    }
    let reads_a_macro = |names: &Vec<UsedName<'_>>| {
        names.iter().any(|name| {
            let mut words = name.scopes.iter().chain(&name.introduced);
            words.any(|word| defined.contains(word))
        })
    };
    if names.iter().any(reads_a_macro) {
        let mut place = 0_usize;
        for (line, names) in lines.iter().zip(&names) {
            let is_fixed = reads_a_macro(names);
            place += usize::from(is_fixed);
            found.push(format!("{} at {place}", line.text));
            place += usize::from(is_fixed);
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

fn with_sorted_usings<'a>(items: &[Item<'a>], loops: &FxHashSet<&str>) -> Vec<Item<'a>> {
    if !items.iter().any(|item| item.is("using")) {
        return items.to_vec();
    }
    let partners = partners(items);
    let in_directive = directives(items);
    let defined: FxHashSet<&str> = (0..items.len())
        .filter(|&at| is_at(items, at, "#"))
        .filter_map(|at| {
            let mut words = items.get(at + 1..)?.iter().filter_map(Item::code);
            words.next().filter(|word| *word == "define")?;
            words.next()
        })
        .collect();
    let mut classes: Vec<bool> = Vec::new();
    let mut branches = Branches::default();
    let mut groups: Vec<Vec<UsingLine>> = Vec::new();
    let mut follows_a_body = false;
    let mut out: Vec<Item<'_>> = vec_for(items.len());
    let mut index = 0;
    while let Some(rest) = items.get(index..)
        && let Some(item) = rest.first()
    {
        if item.is("using")
            && let Some(length) = using_declaration(rest)
        {
            let text = up_to(rest, length)
                .iter()
                .filter_map(Item::code)
                .collect::<Vec<_>>()
                .join(" ");
            let in_class = classes.last().copied().unwrap_or_default();
            let line = UsingLine { text, in_class };
            let end = index + length + 1;
            let is_a_body = is_a_body(items, &partners, loops, index, end);
            let comment = if follows_a_body {
                None
            } else {
                match out.last_mut() {
                    Some(Item::Comment(comment)) => {
                        let comment = std::mem::take(comment);
                        out.pop();
                        Some(comment)
                    }
                    _ => None,
                }
            };
            match (out.last_mut(), groups.last_mut()) {
                (Some(Item::Usings(_, comments)), Some(group)) if !follows_a_body => {
                    comments.extend(comment);
                    group.push(line);
                }
                _ => {
                    out.push(Item::Usings(Vec::new(), comment.unwrap_or_default()));
                    groups.push(vec![line]);
                }
            }
            follows_a_body = is_a_body;
            index = end;
            continue;
        }
        if in_directive.get(index).copied().unwrap_or_default() {
            if item.is("#")
                && let Some(word) = rest.iter().skip(1).find_map(Item::code)
            {
                branches.read(word, &mut classes, |_| false);
            }
        } else if item.is("{") {
            classes.push(opens_a_class(items, &partners, &in_directive, index));
        } else if item.is("}") {
            classes.pop();
        }
        match (item, out.last_mut()) {
            (Item::Comment(comment), Some(Item::Usings(_, comments))) if !follows_a_body => {
                comments.push_str(comment);
            }
            _ => out.push(item.clone()),
        }
        follows_a_body &= item.is("}") || matches!(item, Item::Comment(_));
        index += 1;
    }
    let mut groups = groups.into_iter();
    for item in &mut out {
        if let Item::Usings(lines, comments) = item {
            let group = groups.next().unwrap_or_default();
            let kept_in_order = dependencies(&group, &defined);
            lines.extend(group.into_iter().map(|line| line.text));
            lines.sort_unstable();
            lines.dedup();
            lines.extend(kept_in_order);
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

fn pieces<'i>(items: &'i [Item<'_>]) -> impl Iterator<Item = Piece<'i>> {
    let mut is_directive = false;
    items.iter().map(move |item| {
        is_directive |= item.is("#");
        match item {
            Item::DirectiveEnd => {
                is_directive = false;
                Piece::Directive
            }
            _ if is_directive => Piece::Directive,
            Item::Includes(..) | Item::FunctionMacro => Piece::Directive,
            Item::Comment(_) => Piece::Comment,
            Item::Text(_) => Piece::Code(LITERAL),
            Item::Code(code) if code.contains('"') => Piece::Code(LITERAL),
            Item::Code(code) => Piece::Code(code),
            Item::Usings(..) | Item::LineEnd | Item::Unbraced => Piece::Code(";"),
        }
    })
}

fn braced<'a>(
    style: &FormatStyle,
    items: &[Item<'a>],
    names: &Names<'_>,
) -> Option<(Vec<Item<'a>>, usize)> {
    let items: Vec<Item<'a>> = items
        .iter()
        .filter(|item| !matches!(item, Item::Comment(_)))
        .cloned()
        .collect();
    let loops: FxHashSet<&str> = style.loop_macros().collect();
    let mut braces = Braces {
        statements: Statements::read(pieces(&items), names, &loops),
        loops,
        out: vec_for(items.len()),
        bare_declarations: 0,
        may_be_c: style.may_be_c,
        items: &items,
        at: 0,
    };
    while braces.at < braces.items.len() {
        braces.token()?;
    }
    Some((braces.out, braces.bare_declarations))
}

struct Braces<'i, 'a> {
    statements: Statements,
    loops: FxHashSet<&'i str>,
    items: &'i [Item<'a>],
    at: usize,
    out: Vec<Item<'a>>,
    bare_declarations: usize,
    may_be_c: bool,
}

impl Braces<'_, '_> {
    fn sees(&self, code: &str) -> bool {
        self.items.get(self.at).is_some_and(|item| item.is(code))
    }

    fn copy(&mut self) {
        self.out.extend(self.items.get(self.at).cloned());
        self.at += 1;
    }

    fn copy_directives(&mut self) {
        while self.sees("#") {
            while self
                .items
                .get(self.at)
                .is_some_and(|item| *item != Item::DirectiveEnd)
            {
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
        if self.sees("#") {
            self.copy_directives();
            return Some(());
        }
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
            end += self
                .items
                .iter()
                .skip(end)
                .position(|item| item.is("]"))
                .map_or(self.items.len(), |close| close + 2);
        }
        let attributes = self.items.get(self.at..end).unwrap_or_default();
        let is_a_hint = !attributes.is_empty()
            && attributes
                .iter()
                .filter_map(Item::code)
                .all(|code| matches!(code, "[" | "]" | ",") || is_a_hint(code));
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
        let (start, opened) = (self.at, self.out.len());
        self.out.push(Item::new("{"));
        self.statement()?;
        let is_before_an_else = self
            .items
            .iter()
            .skip(self.at + 1)
            .find(|item| **item != Item::LineEnd)
            .is_some_and(|next| next.is("else"));
        if self.sees(";") && !is_before_an_else && self.out.last().is_some_and(|last| last.is("}"))
        {
            self.copy();
        }
        let body = self.items.get(start..).unwrap_or_default();
        let mut codes = body.iter().filter_map(Item::code);
        if !self.statements.may_be_several(&(start..self.at)) {
            let is_bare = if is_a_hint {
                matches!(body.first(), Some(Item::Usings(..)))
                    || is_a_declaration_with_a_scope(&mut codes)
            } else {
                self.may_be_c && is_a_declaration(&mut codes)
            };
            self.bare_declarations += usize::from(is_bare);
            self.out.push(Item::new("}"));
        } else if let Some(brace) = self.out.get_mut(opened) {
            *brace = Item::Unbraced;
        }
        Some(())
    }

    fn ends_with_a_block(&mut self) -> Option<bool> {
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
        Some(false)
    }

    fn statement(&mut self) -> Option<()> {
        self.copy_directives();
        if self.ends_with_a_block()? {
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
            let ends = self.sees(";") || matches!(self.items.get(self.at), Some(Item::Usings(..)));
            let closes = tries && self.sees("{");
            self.token()?;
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
