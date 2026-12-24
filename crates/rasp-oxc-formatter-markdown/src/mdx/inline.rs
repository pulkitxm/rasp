use super::{
    ast::{Kind, Node, Point, ReferenceKind},
    chars::{at, find, is_blank, skip_byte, skip_whitespace, trim, whitespace_len},
    entity::{decode, decode_escaped, is_escapable, pieces},
    html,
    parser::{Eater, Parser},
    script::{Script, expression_end, tag_end},
};

fn starts_ignoring_case(value: &str, prefix: &str) -> bool {
    value
        .as_bytes()
        .get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix.as_bytes()))
}

fn is_email_text(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.' | b'_')
}

fn char_len(value: &str, index: usize) -> usize {
    value.get(index..).and_then(|rest| rest.chars().next()).map_or(1, char::len_utf8)
}

fn is_word_char(value: &str, index: usize) -> bool {
    value
        .get(index..)
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn next_special(value: &str) -> usize {
    let bytes = value.as_bytes();
    let mut index = 1;
    let mut min = value.len();
    while index < bytes.len() {
        let hit = match bytes[index] {
            b'\\' | b'<' | b'[' | b'*' | b'_' | b'`' | b'$' | b'{' => true,
            b'!' => bytes.get(index + 1) == Some(&b'['),
            b'~' => bytes.get(index + 1) == Some(&b'~'),
            b'w' => bytes[index..].starts_with(b"www."),
            b'h' => {
                bytes[index..].starts_with(b"http://") || bytes[index..].starts_with(b"https://")
            }
            b'\n' => {
                while index > 1 && bytes[index - 1] == b' ' {
                    index -= 1;
                }
                true
            }
            _ => false,
        };
        if hit {
            min = index;
            break;
        }
        index += 1;
    }
    let mut limit = min;
    while limit < bytes.len() && is_email_text(bytes[limit]) {
        limit += 1;
    }
    let mut from = 1;
    while let Some(sign) = find(value, from, b'@').filter(|sign| *sign <= limit) {
        let mut start = sign;
        while start > from && is_email_text(bytes[start - 1]) {
            start -= 1;
        }
        if start < sign {
            return min.min(start);
        }
        from = sign + 1;
    }
    min
}

fn auto_link(value: &str) -> Option<(usize, bool)> {
    let mut index = 1;
    loop {
        if index >= value.len() || whitespace_len(value, index) > 0 {
            return None;
        }
        match at(value, index) {
            b'>' => return None,
            b'@' => break,
            b':' if at(value, index + 1) == b'/' => break,
            _ => index += char_len(value, index),
        }
    }
    if index == 1 {
        return None;
    }
    let email = at(value, index) == b'@';
    if !email && at(value, index + 2) != b'/' {
        return None;
    }
    index += if email { 1 } else { 2 };
    let start = index;
    while index < value.len() && at(value, index) != b'>' && whitespace_len(value, index) == 0 {
        index += char_len(value, index);
    }
    (index > start && at(value, index) == b'>').then_some((index, email))
}

fn url(value: &str) -> Option<usize> {
    let start = if value.starts_with("www.") {
        4
    } else if starts_ignoring_case(value, "http://") {
        7
    } else if starts_ignoring_case(value, "https://") {
        8
    } else {
        return None;
    };
    let mut index = start;
    let mut previous = Some(start - 1);
    let mut dots = Vec::new();
    let mut last = 0;
    while index < value.len() {
        last = at(value, index);
        if last == b'.' {
            if previous == Some(index - 1) {
                break;
            }
            dots.push(index);
            previous = Some(index);
        } else if !last.is_ascii_alphanumeric() && !matches!(last, b'-' | b'_') {
            break;
        }
        index += 1;
    }
    if last == b'.' {
        dots.pop();
        index -= 1;
    }
    if dots.is_empty() {
        return None;
    }
    let tail = if dots.len() < 2 { start } else { dots[dots.len() - 2] + 1 };
    if value.get(tail..index)?.contains('_') {
        return None;
    }
    let path = index;
    let mut end = index;
    while index < value.len() && at(value, index) != b'<' && whitespace_len(value, index) == 0 {
        let byte = at(value, index);
        index += char_len(value, index);
        if !matches!(byte, b'!' | b'*' | b',' | b'.' | b':' | b'?' | b'_' | b'~') {
            end = index;
        }
    }
    index = end;
    if at(value, index - 1) == b')' {
        let open = value[path..index].matches('(').count();
        let mut close = value[path..index].matches(')').count();
        while close > open {
            index = path + value[path..index].rfind(')')?;
            close -= 1;
        }
    }
    if at(value, index - 1) == b';' {
        index -= 1;
        if at(value, index - 1).is_ascii_alphabetic() {
            let mut end = index - 1;
            while end > 0 && at(value, end).is_ascii_alphabetic() {
                end -= 1;
            }
            if at(value, end) == b'&' {
                index = end;
            }
        }
    }
    Some(index)
}

fn email(value: &str) -> Option<usize> {
    let mut index = value.bytes().take_while(|b| is_email_text(*b)).count();
    if index == 0 || at(value, index) != b'@' {
        return None;
    }
    index += 1;
    let mut first_dot = None;
    let mut code = b'@';
    while index < value.len() {
        code = at(value, index);
        if !code.is_ascii_alphanumeric() && !matches!(code, b'-' | b'.' | b'_') {
            break;
        }
        index += 1;
        if code == b'.' {
            first_dot.get_or_insert(index);
        }
    }
    let dot = first_dot?;
    if dot == index || matches!(code, b'-' | b'_') {
        return None;
    }
    Some(if code == b'.' { index - 1 } else { index })
}

struct Resource<'v> {
    len: usize,
    content: (usize, usize),
    url: &'v str,
    title: Option<&'v str>,
}

fn resource(value: &str, open: usize) -> Option<Resource<'_>> {
    let start = open + 1;
    let mut index = start;
    let mut depth = 0usize;
    let content_end = loop {
        if index >= value.len() {
            return None;
        }
        match at(value, index) {
            b'\\' => index += char_len(value, index + 1),
            b'[' => depth += 1,
            b']' if depth > 0 => depth -= 1,
            b']' if at(value, index + 1) == b'(' => break index,
            b']' => return None,
            _ => {}
        }
        index += 1;
    };
    index = skip_whitespace(value, content_end + 2);
    let url;
    if at(value, index) == b'<' {
        let end = index + 1 + memchr::memchr2(b'>', b'\n', &value.as_bytes()[index + 1..])?;
        if at(value, end) != b'>' {
            return None;
        }
        url = &value[index + 1..end];
        index = end + 1;
    } else {
        let begin = index;
        let mut depth = 0usize;
        while index < value.len() && whitespace_len(value, index) == 0 {
            match at(value, index) {
                b'(' => depth += 1,
                b')' if depth == 0 => break,
                b')' => depth -= 1,
                b'\\' => index += 1,
                _ => {}
            }
            index += char_len(value, index);
        }
        index = index.min(value.len());
        url = value.get(begin..index)?;
    }
    let after = skip_whitespace(value, index);
    let quote = at(value, after);
    let mut title = None;
    let spaced = after > index;
    index = after;
    if spaced && matches!(quote, b'"' | b'\'' | b'(') {
        let close = if quote == b'(' { b')' } else { quote };
        let begin = index + 1;
        index = begin;
        while index < value.len() && at(value, index) != close {
            if at(value, index) == b'\\' {
                index += 1;
            }
            index += 1;
        }
        if index >= value.len() {
            return None;
        }
        title = Some(&value[begin..index]).filter(|title| !title.is_empty());
        index = skip_whitespace(value, index + 1);
    }
    (at(value, index) == b')').then_some(Resource {
        len: index + 1,
        content: (start, content_end),
        url,
        title,
    })
}

struct Reference<'v> {
    len: usize,
    content: (usize, usize),
    label: &'v str,
    kind: ReferenceKind,
}

fn reference(value: &str, open: usize) -> Option<Reference<'_>> {
    let start = open + 1;
    if at(value, start) == b'^' {
        return None;
    }
    let mut index = start;
    let mut depth = 0usize;
    let mut bracketed = false;
    while index < value.len() {
        match at(value, index) {
            b'[' => {
                bracketed = true;
                depth += 1;
            }
            b']' if depth == 0 => break,
            b']' => depth -= 1,
            b'\\' => index += 1,
            _ => {}
        }
        index += char_len(value, index);
    }
    if at(value, index) != b']' {
        return None;
    }
    let content = value.get(start..index)?;
    let end = index;
    index += 1;
    let mut kind = ReferenceKind::Shortcut;
    let mut label = content;
    if at(value, index) == b'[' {
        let begin = index + 1;
        index = begin;
        while index < value.len() && !matches!(at(value, index), b'[' | b']') {
            if at(value, index) == b'\\' {
                index += 1;
            }
            index += char_len(value, index);
        }
        index = index.min(value.len());
        if at(value, index) != b']' {
            return (!bracketed && !content.is_empty()).then_some(Reference {
                len: end + 1,
                content: (start, end),
                label,
                kind,
            });
        }
        if index > begin {
            kind = ReferenceKind::Full;
            label = value.get(begin..index)?;
        } else {
            kind = ReferenceKind::Collapsed;
        }
        index += 1;
    } else if content.is_empty() {
        return None;
    }
    if kind != ReferenceKind::Full && bracketed {
        return None;
    }
    Some(Reference { len: index, content: (start, end), label, kind })
}

fn strong(value: &str) -> Option<usize> {
    let marker = at(value, 0);
    if at(value, 1) != marker {
        return None;
    }
    let mut index = 2;
    while index < value.len() {
        if at(value, index) == marker
            && at(value, index + 1) == marker
            && at(value, index + 2) != marker
        {
            return (!is_blank(&value[2..index])).then_some(index);
        }
        if at(value, index) == b'\\' {
            index += 1;
        }
        index += char_len(value, index);
    }
    None
}

fn emphasis(value: &str) -> Option<usize> {
    let marker = at(value, 0);
    let is_spaced = value[1..].starts_with(char::is_whitespace);
    if is_spaced && marker == b'*' {
        return None;
    }
    let mut index = 1;
    let mut character = 0;
    while index < value.len() {
        let previous = character;
        character = at(value, index);
        if character == marker {
            index += 1;
            character = at(value, index);
            if character != marker {
                let queue = &value[1..index - 1];
                if is_blank(queue) || previous == marker {
                    return None;
                }
                if queue.ends_with(char::is_whitespace) != is_spaced {
                    continue;
                }
                if marker == b'_' && is_word_char(value, index) {
                    continue;
                }
                return Some(index - 1);
            }
        }
        if character == b'\\' {
            index += 1;
            character = at(value, index);
        }
        index += char_len(value, index);
    }
    None
}

fn deletion(value: &str) -> Option<usize> {
    if !value.starts_with("~~") || whitespace_len(value, 2) > 0 {
        return None;
    }
    let mut from = 2;
    while let Some(found) = value.get(from..).and_then(|rest| rest.find("~~")) {
        let close = from + found;
        let preceding = value[2..close].chars().next_back();
        if preceding.is_none_or(|c| !oxc_markdown_parser::unicode::is_whitespace(c)) {
            return Some(close);
        }
        from = close + 1;
    }
    None
}

fn code_span(value: &str) -> Option<(usize, &str)> {
    let open = skip_byte(value, 0, b'`');
    let mut index = open;
    let close = loop {
        let start = find(value, index, b'`')?;
        index = skip_byte(value, start, b'`');
        if index - start == open {
            break start;
        }
    };
    let content = &value[open..close];
    let padded = |c: Option<&u8>| matches!(c, Some(b' ' | b'\n'));
    let bytes = content.as_bytes();
    let stripped = content.len() > 2
        && padded(bytes.first())
        && padded(bytes.last())
        && bytes.iter().any(|b| !matches!(b, b' ' | b'\n'));
    Some((index, if stripped { &content[1..content.len() - 1] } else { content }))
}

fn inline_math(value: &str) -> Option<(usize, &str)> {
    let double = at(value, 1) == b'$';
    let start = if double { 2 } else { 1 };
    if matches!(at(value, start), b' ' | b'\t') {
        return None;
    }
    let mut index = start;
    while index < value.len() {
        let next = at(value, index + 1);
        match at(value, index) {
            b'$' if !matches!(at(value, index - 1), b' ' | b'\t')
                && !next.is_ascii_digit()
                && (!double || next == b'$') =>
            {
                let end = index + if double { 2 } else { 1 };
                return Some((end, value.get(start..index).unwrap_or("")));
            }
            b'\\' => index += 1,
            _ => {}
        }
        index += 1;
    }
    None
}

fn es_comment(value: &str) -> Option<(usize, &str)> {
    let open = skip_whitespace(value, 1);
    if !value[open..].starts_with("/*") {
        return None;
    }
    let start = open + 2;
    let end = start + value[start..].find("*/")?;
    let close = skip_whitespace(value, end + 2);
    (at(value, close) == b'}').then(|| (close + 1, trim(&value[start..end])))
}

fn liquid(value: &str) -> Option<usize> {
    let (open, close) = match at(value, 1) {
        b'%' => (2, "%}"),
        b'{' => (2, "}}"),
        _ => return None,
    };
    value[open..].find(close).map(|found| open + found + 2)
}

fn wiki_link(value: &str) -> Option<(usize, &str)> {
    let body = value.strip_prefix("[[")?;
    let first = body.chars().next()?.len_utf8();
    let end = first + body[first..].find("]]")?;
    Some((end + 4, trim(&body[..end])))
}

impl Parser<'_> {
    pub fn tokenize_inline(&mut self, value: &str, at: Point) -> Vec<Node> {
        let mut nodes = Vec::new();
        if !self.enter() {
            self.leave();
            return nodes;
        }
        let mut eater = self.eater(value, at);
        while !eater.value.is_empty() && self.failure.is_none() {
            let before = eater.value.len();
            if self.text_only || !self.construct(&mut eater, &mut nodes) {
                self.text(&mut eater, &mut nodes);
            }
            if eater.value.len() == before {
                self.fail("inline text could not be read");
            }
        }
        self.leave();
        nodes
    }

    fn text(&mut self, eater: &mut Eater<'_>, out: &mut Vec<Node>) {
        let value = eater.value;
        let len = if self.text_only { value.len() } else { next_special(value) };
        for piece in pieces(&value[..len], true) {
            let position = self.eat(eater, piece.source.len());
            let mergeable = position.start.line != position.end.line
                || piece
                    .value
                    .as_ref()
                    .is_none_or(|value| value.encode_utf16().count() == piece.source.len());
            let value = piece.value.unwrap_or_else(|| piece.source.to_string());
            add_text(out, Node::new(Kind::Text { value, mergeable }, position));
        }
    }

    fn shifted(&self, eater: &Eater<'_>, by: usize) -> Point {
        self.point(eater.line, eater.column + by)
    }

    fn follows_letter(&self, eater: &Eater<'_>) -> bool {
        self.source
            .get(..self.shifted(eater, 0).offset)
            .and_then(|before| before.chars().next_back())
            .is_some_and(char::is_alphanumeric)
    }

    fn push(&mut self, eater: &mut Eater<'_>, len: usize, kind: Kind, out: &mut Vec<Node>) -> bool {
        let position = self.eat(eater, len);
        out.push(Node::new(kind, position));
        true
    }

    fn wrap(
        &mut self,
        eater: &mut Eater<'_>,
        len: usize,
        (start, end): (usize, usize),
        kind: Kind,
        out: &mut Vec<Node>,
    ) -> bool {
        let Some(content) = eater.value.get(start..end) else {
            self.fail("a construct ends inside a character");
            return true;
        };
        let now = self.shifted(eater, start);
        let children = self.tokenize_inline(content, now);
        let position = self.eat(eater, len);
        out.push(Node::with(kind, position, children));
        true
    }

    fn link_text(
        &mut self,
        eater: &mut Eater<'_>,
        len: usize,
        content: (usize, usize),
        url: String,
        out: &mut Vec<Node>,
    ) -> bool {
        let link = std::mem::replace(&mut self.in_link, true);
        let text = std::mem::replace(&mut self.text_only, true);
        self.wrap(eater, len, content, Kind::Link { url, title: None }, out);
        self.in_link = link;
        self.text_only = text;
        true
    }

    fn construct(&mut self, eater: &mut Eater<'_>, out: &mut Vec<Node>) -> bool {
        let value = eater.value;
        let first = at(value, 0);
        if !self.in_link && is_email_text(first) {
            if let Some(len) = url(value) {
                let decoded = decode(&value[..len], false);
                let url =
                    if value.starts_with("www.") { format!("http://{decoded}") } else { decoded };
                return self.link_text(eater, len, (0, len), url, out);
            }
            if let Some(len) = email(value) {
                let url = format!("mailto:{}", decode(&value[..len], false));
                return self.link_text(eater, len, (0, len), url, out);
            }
        }
        match first {
            b'\\' if value.len() > 1 && is_escapable(at(value, 1)) => {
                if at(value, 1) == b'\n' {
                    return self.push(eater, 2, Kind::Break, out);
                }
                let position = self.eat(eater, 2);
                let kind = Kind::Text { value: value[1..2].to_string(), mergeable: false };
                add_text(out, Node::new(kind, position));
                true
            }
            b'<' => self.angle(eater, out),
            b'[' | b'!' => self.bracket(eater, out),
            b'_' if self.follows_letter(eater) => false,
            b'*' | b'_' => {
                if let Some(end) = strong(value) {
                    return self.wrap(eater, end + 2, (2, end), Kind::Strong, out);
                }
                match emphasis(value) {
                    Some(end) => self.wrap(eater, end + 1, (1, end), Kind::Emphasis, out),
                    None => false,
                }
            }
            b'~' => match deletion(value) {
                Some(end) => self.wrap(eater, end + 2, (2, end), Kind::Delete, out),
                None => false,
            },
            b'`' => match code_span(value) {
                Some((len, code)) => self.push(eater, len, Kind::InlineCode(code.to_string()), out),
                None => false,
            },
            b' ' => {
                let end = skip_byte(value, 0, b' ');
                end >= 2 && at(value, end) == b'\n' && self.push(eater, end + 1, Kind::Break, out)
            }
            b'$' => match inline_math(value) {
                Some((len, math)) => self.push(eater, len, Kind::InlineMath(math.to_string()), out),
                None => false,
            },
            b'{' => {
                if let Some((len, comment)) = es_comment(value)
                    && !comment.contains('\n')
                {
                    return self.push(eater, len, Kind::EsComment(comment.to_string()), out);
                }
                if let Some(len) = expression_end(value, 0, Script::Expression) {
                    let kind = Kind::Expression(without_indent(&value[..len]));
                    return self.push(eater, len, kind, out);
                }
                match liquid(value) {
                    Some(len) => self.push(eater, len, Kind::Liquid(value[..len].to_string()), out),
                    None => false,
                }
            }
            _ => false,
        }
    }

    fn angle(&mut self, eater: &mut Eater<'_>, out: &mut Vec<Node>) -> bool {
        let value = eater.value;
        if !self.in_link
            && let Some((end, email)) = auto_link(value)
        {
            let mut start = 1;
            let mut link = value[1..end].to_string();
            if email {
                if starts_ignoring_case(&link, "mailto:") {
                    start += "mailto:".len();
                } else {
                    link.insert_str(0, "mailto:");
                }
            }
            let url = decode(&link, false);
            return self.link_text(eater, end + 1, (start, end), url, out);
        }
        let Some(len) = html::tag(value).or_else(|| tag_end(value, 0)) else { return false };
        if !self.in_link && starts_ignoring_case(value, "<a ") {
            self.in_link = true;
        } else if self.in_link && starts_ignoring_case(value, "</a>") {
            self.in_link = false;
        }
        self.push(eater, len, Kind::Html(value[..len].to_string()), out)
    }

    fn bracket(&mut self, eater: &mut Eater<'_>, out: &mut Vec<Node>) -> bool {
        let value = eater.value;
        let image = at(value, 0) == b'!';
        if !image && let Some((len, contents)) = wiki_link(value) {
            return self.push(eater, len, Kind::WikiLink(contents.to_string()), out);
        }
        let open = usize::from(image);
        if at(value, open) != b'[' {
            return false;
        }
        if (image || !self.in_link)
            && let Some(found) = resource(value, open)
        {
            let url = decode_escaped(found.url, false);
            let title = found.title.map(|title| decode_escaped(title, true));
            if image {
                let raw_alt = value[found.content.0..found.content.1].to_string();
                let alt = decode_escaped(&raw_alt, true);
                return self.push(eater, found.len, Kind::Image { alt, raw_alt, url, title }, out);
            }
            let outer = std::mem::replace(&mut self.in_link, true);
            self.wrap(eater, found.len, found.content, Kind::Link { url, title }, out);
            self.in_link = outer;
            return true;
        }
        if !image && at(value, 1) == b'^' {
            let end = value[2..]
                .bytes()
                .position(|b| matches!(b, b'\n' | b'\t' | b' ' | b']'))
                .map(|len| len + 2);
            if let Some(end) = end.filter(|&end| end > 2 && at(value, end) == b']') {
                let label = value[2..end].to_string();
                return self.push(eater, end + 1, Kind::FootnoteReference(label), out);
            }
        }
        let Some(found) = reference(value, open) else { return false };
        if !image && self.in_link {
            return false;
        }
        let label = found.label.to_string();
        if image {
            let raw_alt = value[found.content.0..found.content.1].to_string();
            let alt = decode_escaped(&raw_alt, true);
            let kind = Kind::ImageReference { label, alt, raw_alt, kind: found.kind };
            return self.push(eater, found.len, kind, out);
        }
        let outer = std::mem::replace(&mut self.in_link, true);
        let kind = Kind::LinkReference { label, kind: found.kind };
        self.wrap(eater, found.len, found.content, kind, out);
        self.in_link = outer;
        true
    }
}

pub fn add_text(out: &mut Vec<Node>, node: Node) {
    if let Kind::Text { value, mergeable: true } = &node.kind
        && let Some(last) = out.last_mut()
        && let Kind::Text { value: previous, mergeable: true } = &mut last.kind
    {
        previous.push_str(value);
        last.position.end = node.position.end;
        return;
    }
    out.push(node);
}

fn without_indent(code: &str) -> String {
    let crosses_lines = |line: &str| line.matches('"').count() % 2 == 1;
    if code.contains('`') || code.contains("/*") || code.lines().any(crosses_lines) {
        return code.to_string();
    }
    code.split('\n').map(|line| line.trim_start_matches([' ', '\t'])).collect::<Vec<_>>().join("\n")
}
