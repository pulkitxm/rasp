use super::comments::sorted_words;
use super::{Item, describe, trailing_commas_may_change};
use crate::style::{
    FormatStyle, QualifierAlignmentStyle, RemoveParenthesesStyle, SortUsingDeclarationsOptions,
};

const MAX_DEPTH: usize = 1000;

pub(super) fn difference<'a>(
    style: &FormatStyle,
    left: Vec<Item<'a>>,
    right: Vec<Item<'a>>,
) -> Option<String> {
    let may_change_braces = style.insert_braces || style.remove_braces_llvm;
    let left = normalized(style, left);
    let right = normalized(style, right);
    if may_change_braces {
        return compared(&without_braces(&left), &without_braces(&right)).or_else(|| {
            match (braced(&left), braced(&right)) {
                (Some(left), Some(right)) => compared(&left, &right),
                _ => Some("the braces are nested too deep to compare".to_owned()),
            }
        });
    }
    compared(&left, &right)
}

fn compared(left: &[Item<'_>], right: &[Item<'_>]) -> Option<String> {
    if let Some((a, b)) = left.iter().zip(right).find(|(a, b)| a != b) {
        return Some(format!("{} became {}", describe(a), describe(b)));
    }
    let extra = left.get(right.len()).or_else(|| right.get(left.len()))?;
    Some(format!("{} is only on one side", describe(extra)))
}

fn normalized<'a>(style: &FormatStyle, mut items: Vec<Item<'a>>) -> Vec<Item<'a>> {
    if style.remove_semicolon {
        items = without_empty_statements(items);
    }
    if trailing_commas_may_change(style) {
        items = without_trailing_commas(items);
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
                lines.dedup();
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
    let mut index = open;
    while index > 0 {
        index -= 1;
        let Some(code) = items[index].code() else {
            continue;
        };
        match code {
            ";" | "{" => break,
            "}" if is_empty || partners[index] == usize::MAX => break,
            ")" if is_after_parameters && partners[index] != usize::MAX => {
                has_parameters = true;
                index = partners[index];
            }
            ")" | "]" | "}" if partners[index] != usize::MAX => index = partners[index],
            "namespace" | "extern" | "else" | "do" | "try" => return true,
            "=" if !has_parameters => return false,
            "const" | "volatile" | "noexcept" | "override" | "final" | "&" | "&&" => {}
            "->" | ":" => is_after_parameters = true,
            _ if !has_parameters => is_after_parameters = false,
            _ => {}
        }
        is_empty = false;
    }
    is_empty || has_parameters
}

fn without_empty_statements(items: Vec<Item<'_>>) -> Vec<Item<'_>> {
    let partners = partners(&items);
    let mut is_dropped = vec![false; items.len()];
    let mut may_drop = false;
    let mut needs_one = false;
    for (index, item) in items.iter().enumerate() {
        if matches!(item, Item::Comment(_)) {
            continue;
        }
        if item.is("}") {
            may_drop = true;
            needs_one = partners[index] == usize::MAX
                || !may_lose_its_semicolon(&items, &partners, partners[index]);
        } else if item.is(";") && may_drop {
            is_dropped[index] = !std::mem::take(&mut needs_one);
        } else {
            may_drop = false;
        }
    }
    kept(items, &is_dropped)
}

fn without_trailing_commas(items: Vec<Item<'_>>) -> Vec<Item<'_>> {
    let mut is_dropped = vec![false; items.len()];
    for (index, item) in items.iter().enumerate() {
        if item.is("}")
            && let Some(comma) = trailing_comma(&items[..index])
        {
            is_dropped[comma] = true;
        }
    }
    kept(items, &is_dropped)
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
    let deduces_references = items
        .windows(3)
        .any(|w| w[0].is("decltype") && w[1].is("(") && w[2].is("auto"));
    let returns =
        style.remove_parentheses == RemoveParenthesesStyle::ReturnStatement && !deduces_references;
    for (open, &close) in partners.iter().enumerate() {
        if close == usize::MAX || close < open || !items[open].is("(") {
            continue;
        }
        let before = open.checked_sub(1).and_then(|before| items[before].code());
        let content = &items[open + 1..close];
        if holds_comma_or_fold(content) {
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
            && items.get(close + 1).is_some_and(|next| next.is(";"))
            && !content.is_empty();
        let is_argument = matches!(before, Some("(" | ","))
            && items
                .get(close + 1)
                .and_then(Item::code)
                .is_some_and(|next| matches!(next, ")" | ","));
        if is_doubled || is_returned || is_argument {
            is_dropped[open] = true;
            is_dropped[close] = true;
        }
    }
    kept(items, &is_dropped)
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
        for index in (0..=close).rev() {
            if items[index].is(closer) {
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

fn with_qualifiers_in_front<'a>(order: &[String], items: Vec<Item<'a>>) -> Vec<Item<'a>> {
    let mut out: Vec<Item<'a>> = Vec::with_capacity(items.len());
    let mut moved: Vec<(usize, Item<'a>)> = Vec::new();
    for item in items {
        let is_qualifier = item
            .code()
            .is_some_and(|code| code != "type" && order.iter().any(|name| name == code));
        if is_qualifier {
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
    merged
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
    items
        .iter()
        .filter(|item| !item.is("{") && !item.is("}"))
        .cloned()
        .collect()
}

fn braced<'a>(items: &[Item<'a>]) -> Option<Vec<Item<'a>>> {
    let mut braces = Braces {
        items: items
            .iter()
            .filter(|item| !matches!(item, Item::Comment(_)))
            .cloned()
            .collect(),
        at: 0,
        out: Vec::with_capacity(items.len()),
        depth: 0,
    };
    while braces.at < braces.items.len() {
        braces.token()?;
    }
    Some(braces.out)
}

struct Braces<'a> {
    items: Vec<Item<'a>>,
    at: usize,
    out: Vec<Item<'a>>,
    depth: usize,
}

impl Braces<'_> {
    fn sees(&self, code: &str) -> bool {
        self.items.get(self.at).is_some_and(|item| item.is(code))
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
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        self.copy_directives();
        match self.items.get(self.at).and_then(Item::code) {
            Some("{") => self.group("}")?,
            Some("(") => self.group(")")?,
            Some("if" | "for" | "while" | "switch") => self.control()?,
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
        self.depth -= 1;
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
        while self.sees("[") || self.sees("likely") || self.sees("unlikely") || self.sees("]") {
            self.copy();
        }
        if self.sees("{") {
            return self.group("}");
        }
        if self.sees(";") {
            self.copy();
            return Some(());
        }
        self.out.push(Item::new("{"));
        self.statement()?;
        self.out.push(Item::new("}"));
        Some(())
    }

    fn statement(&mut self) -> Option<()> {
        self.copy_directives();
        let tries = self.sees("try");
        while self.at < self.items.len() && !self.sees("}") {
            let is_control = ["if", "for", "while", "switch", "do"]
                .iter()
                .find(|code| self.sees(code))
                .copied();
            let ends = self.sees(";");
            let closes = tries && self.sees("{");
            self.token()?;
            if ends {
                return Some(());
            }
            if is_control.is_some_and(|code| code != "do") {
                return Some(());
            }
            if closes && !self.sees("catch") {
                return Some(());
            }
        }
        Some(())
    }
}
