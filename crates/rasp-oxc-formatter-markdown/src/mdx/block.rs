use oxc_formatter_core::spec::parse_front_matter;

use super::{
    ahead::{Ahead, Mark},
    ast::{Align, Kind, Node, Point},
    chars::{at, find, is_blank, line_end, skip_blank, skip_byte, trim, whitespace_len},
    entity::decode_escaped,
    html,
    parser::{Eater, Parser},
    script::{Script, expression_end, markup_across, module_end, tag_end},
};

const TAB: usize = 4;

pub fn blank_line(value: &str) -> usize {
    let mut index = 0;
    while index < value.len() {
        let end = skip_blank(value, index);
        if end == value.len() {
            return end;
        }
        if at(value, end) != b'\n' {
            break;
        }
        index = end + 1;
    }
    index
}

struct Indented {
    len: usize,
    value: String,
}

fn indented_code(value: &str) -> Option<Indented> {
    let mut len = 0;
    let mut content = String::new();
    let mut queued = String::new();
    let mut index = 0;
    while index < value.len() {
        let body = if value[index..].starts_with("    ") {
            index + TAB
        } else if at(value, index) == b'\t' {
            index + 1
        } else {
            let end = skip_blank(value, index);
            if at(value, end) != b'\n' {
                break;
            }
            queued.push('\n');
            index = end + 1;
            continue;
        };
        if body >= value.len() {
            break;
        }
        content.push_str(&queued);
        queued.clear();
        let end = line_end(value, body);
        content.push_str(&value[body..end]);
        len = end;
        queued.push('\n');
        index = end + 1;
    }
    let trimmed = content.trim_end_matches('\n');
    (!content.is_empty()).then(|| Indented { len, value: trimmed.to_string() })
}

struct Fence<'v> {
    indent: usize,
    marker: u8,
    count: usize,
    flag: &'v str,
    end: usize,
}

fn fence_open(value: &str) -> Option<Fence<'_>> {
    let indent = skip_blank(value, 0);
    let marker = at(value, indent);
    if !matches!(marker, b'~' | b'`') {
        return None;
    }
    let after = skip_byte(value, indent, marker);
    let count = after - indent;
    if count < 3 {
        return None;
    }
    let start = skip_blank(value, after);
    let end = line_end(value, start);
    if marker == b'`' && value[start..end].contains('`') {
        return None;
    }
    let flag = &value[start..end];
    Some(Fence { indent, marker, count, flag, end })
}

struct Fenced {
    len: usize,
    lang: Option<String>,
    meta: Option<String>,
    value: String,
}

fn fenced_code(value: &str) -> Option<Fenced> {
    let open = fence_open(value)?;
    let mut lines: Vec<&str> = Vec::new();
    let mut index = open.end;
    while index < value.len() {
        let start = index + 1;
        let end = line_end(value, start);
        let line = &value[start..end];
        let indent = skip_byte(line, 0, b' ');
        let fence = skip_byte(line, indent, open.marker);
        index = end;
        if indent < TAB && fence - indent >= open.count && skip_blank(line, fence) == line.len() {
            break;
        }
        lines.push(&line[indent.min(open.indent)..]);
    }
    let (lang, meta) = open.flag.split_at(open.flag.find([' ', '\t']).unwrap_or(open.flag.len()));
    let (lang, meta) = (lang.to_string(), meta.trim_start_matches([' ', '\t']).to_string());
    Some(Fenced {
        len: index,
        lang: Some(lang).filter(|lang| !lang.is_empty()),
        meta: Some(meta).filter(|meta| !meta.is_empty()),
        value: lines.join("\n"),
    })
}

fn math_open(value: &str) -> Option<(usize, usize, usize, usize)> {
    let indent = skip_byte(value, 0, b' ');
    let after = skip_byte(value, indent, b'$');
    if after - indent < 2 {
        return None;
    }
    let start = skip_byte(value, after, b' ');
    let end = find(value, start, b'\n')?;
    (!value[start..end].contains('$')).then_some((indent, after - indent, start, end))
}

fn math(value: &str) -> Option<(usize, String)> {
    let (indent, count, start, end) = math_open(value)?;
    let mut content = Vec::new();
    if start != end {
        content.push(&value[start..end]);
    }
    let next_end = |index: usize| find(value, index + 1, b'\n').unwrap_or(value.len());
    let mut index = end + 1;
    let mut stop = next_end(index);
    while index < value.len() {
        let line = &value[index..stop.max(index)];
        let trimmed = line.trim_end_matches(' ');
        let body = trimmed.trim_end_matches('$');
        let closing = trimmed.len() - body.len() >= count && !body.contains('$');
        let line = if closing { body } else { line };
        let skip = skip_byte(line, 0, b' ').min(indent);
        let line = &line[skip..];
        let line = if closing { line.trim_end_matches(' ') } else { line };
        if !closing || !line.is_empty() {
            content.push(line);
        }
        if closing {
            break;
        }
        index = stop + 1;
        stop = next_end(index);
    }
    Some((stop, content.join("\n")))
}

struct Heading {
    depth: usize,
    start: usize,
    content_end: usize,
    len: usize,
}

fn atx_heading(value: &str) -> Option<Heading> {
    let indent = skip_blank(value, 0);
    let after = skip_byte(value, indent, b'#');
    let depth = after - indent;
    if !(1..=6).contains(&depth) {
        return None;
    }
    let start = skip_blank(value, after);
    if start == after && start < value.len() && at(value, start) != b'\n' {
        return None;
    }
    let end = line_end(value, start);
    let line = &value[start..end];
    let text = line.trim_end_matches([' ', '\t']);
    let open = text.trim_end_matches('#');
    let content = open.trim_end_matches([' ', '\t']);
    let is_closed = open.is_empty() || content.len() < open.len();
    let content_end = start + if is_closed { content.len() } else { text.len() };
    Some(Heading { depth, start, content_end, len: end })
}

fn setext_heading(value: &str) -> Option<Heading> {
    let start = skip_byte(value, 0, b' ').min(3);
    let end = line_end(value, start);
    let marker = at(value, end + 1);
    if end == value.len() || !matches!(marker, b'=' | b'-') {
        return None;
    }
    let len = skip_byte(value, end + 1, marker);
    if len < value.len() && at(value, len) != b'\n' {
        return None;
    }
    let content = value[start..end].trim_end_matches([' ', '\t']);
    let depth = if marker == b'=' { 1 } else { 2 };
    Some(Heading { depth, start, content_end: start + content.len(), len })
}

fn thematic_break(value: &str) -> Option<usize> {
    let start = skip_blank(value, 0);
    let marker = at(value, start);
    if !matches!(marker, b'*' | b'-' | b'_') {
        return None;
    }
    let end = line_end(value, start);
    let line = &value.as_bytes()[start..end];
    (line.iter().all(|&b| b == marker || b == b' ')
        && memchr::memchr_iter(marker, line).count() >= 3)
        .then_some(end)
}

fn html_block(value: &str) -> Option<(html::BlockClose, bool, usize)> {
    let start = skip_blank(value, 0);
    if at(value, start) != b'<' {
        return None;
    }
    let end = line_end(value, start + 1);
    let (close, interrupts) = html::block_open(&value[start..end]).or_else(|| {
        let tag = tag_end(value, start)?;
        (is_blank(&value[tag..line_end(value, tag)]) && ends_before(value, tag))
            .then_some((html::BlockClose::EmptyLine, false))
    })?;
    Some((close, interrupts, end))
}

fn html_len(value: &str) -> Option<usize> {
    let (close, _, first_end) = html_block(value)?;
    let start = skip_blank(value, 0);
    let mut index = first_end;
    let mut scanned = start;
    if close.test(&value[start..first_end]) {
        return Some(index);
    }
    while index < value.len() {
        let next = line_end(value, index + 1);
        let line = &value[index + 1..next];
        if close.test(line) {
            if close == html::BlockClose::EmptyLine
                && let Some(end) = markup_across(value, &mut scanned, index)
            {
                index = line_end(value, end);
                continue;
            }
            if !line.is_empty() {
                index = next;
            }
            break;
        }
        index = next;
    }
    if close == html::BlockClose::EmptyLine
        && let Some(end) = before_parted_block(value, start, index)
    {
        return Some(end);
    }
    Some(index)
}

fn before_parted_block(value: &str, mut index: usize, end: usize) -> Option<usize> {
    let mut list = None;
    while index < end {
        let Some(tag) = markup_line_end(&value[index..]).map(|len| index + len) else {
            index = line_end(value, index) + 1;
            continue;
        };
        list = None;
        index = tag + 1;
        if index >= end {
            break;
        }
        if let Some(code) = fenced_code(&value[index..]) {
            if index + code.len > end {
                return Some(tag);
            }
            index += code.len + 1;
        } else if let Some(content) = list_content(&value[index..line_end(value, index)]) {
            list = Some((tag, content));
        }
    }
    let (tag, content) = list?;
    let next = end + value[end..].len() - value[end..].trim_start_matches('\n').len();
    (skip_byte(value, next, b' ') - next >= content).then_some(tag)
}

fn list_content(line: &str) -> Option<usize> {
    let (digits, _) = list_start(line)?;
    let marker = skip_blank(line, 0) + digits.map_or(0, str::len) + 1;
    Some(skip_blank(line, marker)).filter(|&content| content < line.len())
}

fn list_start(value: &str) -> Option<(Option<&str>, u8)> {
    let start = skip_blank(value, 0);
    let (digits, marker_at) = if matches!(at(value, start), b'*' | b'+' | b'-') {
        (None, start)
    } else {
        let len = value[start..].bytes().take_while(u8::is_ascii_digit).count();
        let end = start + len;
        if len == 0 || !matches!(at(value, end), b'.' | b')') {
            return None;
        }
        (Some(&value[start..end]), end)
    };
    let next = marker_at + 1;
    (next >= value.len() || matches!(at(value, next), b' ' | b'\t' | b'\n'))
        .then(|| (digits, at(value, marker_at)))
}

fn blockquote_open(value: &str) -> bool {
    at(value, skip_blank(value, 0)) == b'>'
}

struct Definition<'v> {
    len: usize,
    label: &'v str,
    url: &'v str,
    title: Option<&'v str>,
}

fn definition<'v>(value: &'v str, ahead: &mut Ahead<'_>) -> Option<Definition<'v>> {
    let start = skip_blank(value, 0);
    if at(value, start) != b'[' || at(value, start + 1) == b'^' {
        return None;
    }
    let mut index = ahead.find(value, start + 1, Mark::Unescaped(b']'))?;
    let label = &value[start + 1..index];
    if label.is_empty() || at(value, index + 1) != b':' {
        return None;
    }
    let skip_lines = |mut index: usize| {
        while matches!(at(value, index), b' ' | b'\t' | b'\n') {
            index += 1;
        }
        index
    };
    index = skip_lines(index + 2);
    let mut url = "";
    if at(value, index) == b'<' {
        let end = index
            + 1
            + value[index + 1..].bytes().take_while(|b| !matches!(b, b'>' | b'[' | b']')).count();
        if at(value, end) != b'>' {
            return None;
        }
        url = &value[index + 1..end];
        index = end + 1;
    }
    if url.is_empty() {
        let begin = index;
        while index < value.len()
            && !matches!(at(value, index), b'[' | b']')
            && whitespace_len(value, index) == 0
        {
            index += value[index..].chars().next().map_or(1, char::len_utf8);
        }
        url = &value[begin..index];
    }
    if url.is_empty() {
        return None;
    }
    let after_url = index;
    index = skip_lines(index);
    let close = match at(value, index) {
        quote @ (b'"' | b'\'') => quote,
        b'(' => b')',
        _ => 0,
    };
    let mut title = None;
    if close == 0 {
        index = after_url;
    } else if index == after_url {
        return None;
    } else {
        let begin = index + 1;
        index = begin;
        while index < value.len() && at(value, index) != close {
            if at(value, index) == b'\n' {
                index += 1;
                if at(value, index) == b'\n' || at(value, index) == close {
                    return None;
                }
            }
            index += 1;
        }
        if at(value, index) != close {
            return None;
        }
        title = Some(&value[begin..index]).filter(|title| !title.is_empty());
        index += 1;
    }
    index = skip_blank(value, index);
    (index >= value.len() || at(value, index) == b'\n').then_some(Definition {
        len: index,
        label,
        url,
        title,
    })
}

struct TableShape<'v> {
    len: usize,
    rows: Vec<&'v str>,
    delimiter: &'v str,
    align: Vec<Option<Align>>,
}

fn table(value: &str) -> Option<TableShape<'_>> {
    let mut index = 0;
    let mut lines = Vec::new();
    let mut end = 0;
    while index <= value.len() {
        let stop = line_end(value, index);
        if value.as_bytes().get(index + 1..stop).is_none_or(|line| !line.contains(&b'|')) {
            break;
        }
        lines.push(&value[index..stop]);
        end = stop;
        index = stop + 1;
    }
    if lines.len() < 2 {
        return None;
    }
    let delimiter = lines.remove(1);
    let mut align = Vec::new();
    let mut current: Option<Option<Align>> = None;
    let mut first = None;
    let mut dash = false;
    let mut index = 0;
    while index < delimiter.len() {
        match at(delimiter, index) {
            b'|' => {
                dash = false;
                match current.take() {
                    None if first == Some(false) => return None,
                    None => {}
                    Some(found) => align.push(found),
                }
                first = Some(false);
            }
            b'-' => {
                dash = true;
                current = Some(current.flatten());
            }
            b':' => {
                current = Some(Some(match current {
                    Some(Some(Align::Left)) => Align::Center,
                    Some(None) if dash => Align::Right,
                    _ => Align::Left,
                }));
            }
            _ => match whitespace_len(delimiter, index) {
                0 => return None,
                len => index += len - 1,
            },
        }
        index += 1;
    }
    align.extend(current);
    (!align.is_empty()).then_some(TableShape { len: end, rows: lines, delimiter, align })
}

fn footnote_label(value: &str) -> Option<(usize, usize)> {
    let start = skip_blank(value, 0);
    if !value[start..].starts_with("[^") {
        return None;
    }
    let label = start + 2;
    let len = value[label..]
        .bytes()
        .position(|b| matches!(b, b'\n' | b'\t' | b' ' | b']'))
        .filter(|&len| len > 0)?;
    let end = label + len;
    (at(value, end) == b']' && at(value, end + 1) == b':').then_some((label, end))
}

fn interrupts_paragraph(value: &str) -> bool {
    thematic_break(value).is_some()
        || list_start(value).is_some_and(|(digits, _)| digits.is_none_or(|digits| digits == "1"))
        || atx_heading(value).is_some()
        || fence_open(value).is_some()
        || blockquote_open(value)
        || html_block(value).is_some_and(|(_, interrupts, _)| interrupts)
        || math_open(value).is_some()
}

fn interrupts_list(line: &str) -> bool {
    atx_heading(line).is_some() || fence_open(line).is_some() || thematic_break(line).is_some()
}

fn markup_line_end(value: &str) -> Option<usize> {
    let tag = tag_end(value, skip_blank(value, 0))?;
    let end = line_end(value, tag);
    is_blank(&value[tag..end]).then_some(end)
}

fn interrupts_blockquote(value: &str) -> bool {
    indented_code(value).is_some()
        || fence_open(value).is_some()
        || atx_heading(value).is_some()
        || setext_heading(value).is_some()
        || thematic_break(value).is_some()
        || html_block(value).is_some_and(|(_, interrupts, _)| interrupts)
        || list_start(value).is_some_and(|(digits, _)| digits.is_none_or(|digits| digits == "1"))
        || math_open(value).is_some()
}

fn interrupts_footnote(value: &str) -> bool {
    blank_line(value) > 0
        || fence_open(value).is_some()
        || blockquote_open(value)
        || atx_heading(value).is_some()
        || thematic_break(value).is_some()
        || list_start(value).is_some_and(|(digits, _)| digits.is_none_or(|digits| digits == "1"))
        || setext_heading(value).is_some()
        || html_block(value).is_some_and(|(_, interrupts, _)| interrupts)
        || definition(value, &mut Ahead::new(value)).is_some()
        || table(value).is_some()
        || footnote_label(value).is_some()
}

fn slice_utf16(value: &str, from: usize, units: usize) -> &str {
    if value.len() <= units {
        return &value[from..];
    }
    let mut seen = 0;
    let end = value
        .char_indices()
        .find(|(_, c)| {
            seen += c.len_utf16();
            seen > units
        })
        .map_or(value.len(), |(index, _)| index);
    value.get(from..end).unwrap_or("")
}

struct FootnoteLine {
    start: usize,
    content_start: usize,
    content_end: usize,
    end: usize,
}

fn footnote_lines(value: &str, body: usize) -> Vec<FootnoteLine> {
    let mut lines: Vec<FootnoteLine> = Vec::new();
    let mut start = 0;
    let mut index = body;
    loop {
        let mut indent = 0;
        let mut content_start = (start == 0).then_some(body);
        while matches!(at(value, index), b' ' | b'\t') && indent <= TAB {
            indent += if at(value, index) == b' ' { 1 } else { TAB - indent % TAB };
            if indent > TAB {
                content_start = Some(index);
            }
            index += 1;
        }
        let stop = line_end(value, index);
        if index < stop && indent <= TAB {
            if indent < TAB
                && let Some(line) = lines.last()
                && (line.content_start == line.content_end
                    || interrupts_footnote(slice_utf16(value, index, 1024)))
            {
                break;
            }
            content_start = Some(index);
        }
        let more = stop < value.len();
        lines.push(FootnoteLine {
            start,
            content_start: content_start.unwrap_or(stop),
            content_end: stop,
            end: if more { stop + 1 } else { stop },
        });
        if !more {
            break;
        }
        start = stop + 1;
        index = start;
    }
    while lines.last().is_some_and(|line| line.content_start == line.content_end) {
        lines.pop();
    }
    lines
}

struct Item<'v> {
    value: Vec<&'v str>,
    indent: usize,
    trail: Vec<&'v str>,
}

fn list_items(value: &str) -> (Vec<Item<'_>>, usize) {
    let marker = list_start(value).map_or(0, |(_, marker)| marker);
    let mut items: Vec<Item<'_>> = Vec::new();
    let mut blank: Vec<&str> = Vec::new();
    let mut index = 0;
    let mut len = 0;
    let mut empty = false;
    while index < value.len() {
        let start = index;
        let next = line_end(value, index);
        let mut size = 0;
        while matches!(at(value, index), b' ' | b'\t') {
            size += if at(value, index) == b'\t' { TAB - size % TAB } else { 1 };
            index += 1;
        }
        let item_indent = items.last().map(|item| item.indent);
        let mut indented = item_indent.is_some_and(|indent| size >= indent);
        let mut current = 0;
        if !indented {
            let c = at(value, index);
            if matches!(c, b'*' | b'+' | b'-') {
                current = c;
                index += 1;
                size += 1;
            } else {
                let digits = value[index..].bytes().take_while(u8::is_ascii_digit).count();
                let c = at(value, index + digits);
                index += digits + 1;
                if digits > 0 && matches!(c, b'.' | b')') {
                    current = c;
                    size += digits + 1;
                }
            }
            if current != 0 {
                match at(value, index) {
                    b'\t' => {
                        size += TAB - size % TAB;
                        index += 1;
                    }
                    b' ' => {
                        let spaces = skip_byte(value, index, b' ') - index;
                        let taken = if spaces > TAB { 1 } else { spaces };
                        index += taken;
                        size += taken;
                    }
                    b'\n' => {}
                    _ if index >= value.len() => {}
                    _ => current = 0,
                }
            }
        }
        let prefixed = current != 0;
        if prefixed {
            if current != marker {
                break;
            }
        } else {
            if let Some(indent) = item_indent {
                indented = size >= indent || size > TAB;
            }
            index = start;
        }
        let line = &value[start..next];
        let content = value.get(index..next).unwrap_or("");
        if matches!(current, b'*' | b'-') && thematic_break(line).is_some() {
            break;
        }
        let previous_empty = empty;
        empty = !prefixed && is_blank(content);
        if indented && let Some(item) = items.last_mut() {
            item.value.append(&mut blank);
            item.value.push(line);
        } else if prefixed {
            if !blank.is_empty()
                && let Some(item) = items.last_mut()
            {
                item.value.push("");
                item.trail = std::mem::take(&mut blank);
            }
            items.push(Item { value: vec![line], indent: size, trail: Vec::new() });
        } else if empty {
            blank.push(line);
            index = next + 1;
            continue;
        } else {
            if previous_empty || interrupts_list(line) || markup_line_end(&value[start..]).is_some()
            {
                break;
            }
            let Some(item) = items.last_mut() else { break };
            item.value.append(&mut blank);
            item.value.push(line);
        }
        len = next;
        index = next + 1;
    }
    (items, len)
}

fn indentation(line: &str) -> (usize, Vec<usize>) {
    let mut indent = 0;
    let mut stops = Vec::new();
    for (index, byte) in line.bytes().enumerate() {
        match byte {
            b'\t' => indent = (indent + TAB) / TAB * TAB,
            b' ' => indent += 1,
            _ => break,
        }
        stops.resize(indent, index);
    }
    (indent, stops)
}

fn remove_indentation<'v>(lines: &[&'v str], mut minimum: usize) -> Vec<&'v str> {
    let measured: Vec<_> = lines.iter().map(|line| indentation(line)).collect();
    for (line, (indent, _)) in lines.iter().zip(&measured).skip(1) {
        if is_blank(line) {
            continue;
        }
        if *indent == 0 {
            return lines.to_vec();
        }
        minimum = minimum.min(*indent);
    }
    lines
        .iter()
        .zip(&measured)
        .map(|(line, (_, stops))| match minimum.min(stops.len()) {
            0 => line,
            stop => &line[stops[stop - 1] + 1..],
        })
        .collect()
}

fn list_item_body(value: &str) -> (Vec<usize>, String) {
    let start = skip_blank(value, 0);
    let marker_end = if matches!(at(value, start), b'*' | b'+' | b'-') {
        start + 1
    } else {
        start + value[start..].bytes().take_while(u8::is_ascii_digit).count() + 1
    };
    let padding = match at(value, marker_end) {
        b'\t' => 1,
        b' ' => match skip_byte(value, marker_end, b' ') - marker_end {
            spaces if spaces > TAB => 1,
            spaces => spaces,
        },
        _ => 0,
    };
    let bullet = marker_end + padding;
    let marker = &value[start..marker_end];
    let small =
        marker.strip_suffix('.').is_some_and(|digits| digits.trim_start_matches('0').len() <= 1);
    let widened = marker.len() + usize::from(small && bullet % 2 == 1);
    let hanging =
        format!("{}{}{}", &value[..start], " ".repeat(widened), &value[marker_end..bullet]);
    let lines: Vec<&str> = value.split('\n').collect();
    let rest = &lines[0][bullet..];
    let mut trimmed = remove_indentation(&lines, indentation(&hanging).0);
    trimmed[0] = rest;
    let offsets = std::iter::once(bullet)
        .chain(lines.iter().zip(&trimmed).skip(1).map(|(line, cut)| line.len() - cut.len()))
        .collect();
    (offsets, trimmed.join("\n"))
}

fn is_spread(value: &str) -> bool {
    let end = super::chars::trim_end(value).len();
    value[..end].contains("\n\n")
}

fn is_parted(item: &str, first_line: usize, children: &[Node], has_next: bool) -> bool {
    let lines: Vec<&str> = item.split('\n').collect();
    let is_blank =
        |index: usize| index > 0 && lines.get(index).is_some_and(|l| l.trim().is_empty());
    (has_next && is_blank(lines.len() - 1))
        || children
            .iter()
            .skip(1)
            .any(|child| is_blank((child.position.start.line - 1).saturating_sub(first_line)))
}

fn space_items(items: &mut [Node], parted: &[bool]) {
    let is_loose = parted.contains(&true);
    let prints_loose =
        items.iter().any(|item| matches!(item.kind, Kind::ListItem { spread: true, .. }));
    if is_loose == prints_loose {
        return;
    }
    for (item, parted) in items.iter_mut().zip(parted) {
        if let Kind::ListItem { spread, .. } = &mut item.kind {
            *spread = *parted;
        }
    }
}

fn paragraph_len(value: &str) -> usize {
    let mut scanned = 0;
    let mut end = paragraph_end(value);
    while end < value.len()
        && !is_blank(&value[end + 1..line_end(value, end + 1)])
        && let Some(after) = markup_across(value, &mut scanned, end)
    {
        end = paragraph_end_from(value, after);
    }
    end
}

fn paragraph_end(value: &str) -> usize {
    paragraph_end_from(value, 0)
}

fn ends_before(value: &str, limit: usize) -> bool {
    paragraph_end_between(value, 0, limit).is_some()
}

fn paragraph_end_from(value: &str, from: usize) -> usize {
    paragraph_end_between(value, from, value.len()).unwrap_or(value.len())
}

fn paragraph_end_between(value: &str, from: usize, limit: usize) -> Option<usize> {
    let mut index = find(value, from, b'\n');
    while let Some(at_newline) = index.filter(|&newline| newline < limit) {
        if at(value, at_newline + 1) == b'\n' {
            return Some(at_newline);
        }
        let mut size = 0;
        let mut position = at_newline + 1;
        let mut character = b'\n';
        while position < value.len() {
            character = at(value, position);
            match character {
                b'\t' => {
                    size = TAB;
                    break;
                }
                b' ' => size += 1,
                _ => break,
            }
            position += 1;
        }
        let next = find(value, at_newline + 1, b'\n');
        if size >= TAB && character != b'\n' {
            index = next;
            continue;
        }
        if interrupts_paragraph(&value[at_newline + 1..]) {
            return Some(at_newline);
        }
        if next.is_some_and(|next| is_blank(&value[at_newline..next])) {
            return Some(at_newline);
        }
        index = next;
    }
    None
}

fn es_syntax(value: &str) -> Option<(usize, bool)> {
    let export = value.starts_with("export ");
    (export || value.starts_with("import "))
        .then(|| module_end(value))
        .flatten()
        .map(|end| (end, export))
}

fn expression_block(value: &str) -> Option<(usize, usize)> {
    let start = skip_blank(value, 0);
    if at(value, start) != b'{' {
        return None;
    }
    let end = expression_end(value, start, Script::Expression)?;
    let line = line_end(value, end);
    (is_blank(&value[end..line]) && ends_before(value, end)).then_some((start, end))
}

impl Parser<'_> {
    pub fn tokenize_block(&mut self, value: &str, at: Point) -> Vec<Node> {
        let mut nodes = Vec::new();
        if !self.enter() {
            self.leave();
            return nodes;
        }
        let mut eater = self.eater(value, at);
        while !eater.value.is_empty() && self.failure.is_none() {
            let before = eater.value.len();
            self.block(&mut eater, &mut nodes);
            if eater.value.len() == before {
                self.fail("a block could not be read");
            }
            if !nodes.is_empty() {
                self.started();
            }
        }
        self.leave();
        nodes
    }

    fn after(&self, eater: &Eater<'_>, len: usize) -> Point {
        self.point(eater.line, eater.column + len)
    }

    fn block(&mut self, eater: &mut Eater<'_>, out: &mut Vec<Node>) {
        let value = eater.value;
        if self.at_start
            && let Some(front_matter) = parse_front_matter(value)
        {
            if self.in_block {
                self.fail("a nested block starts with front matter");
            }
            let position = self.eat(eater, front_matter.raw.len());
            out.push(Node::new(Kind::FrontMatter, position));
            return;
        }
        let blank = blank_line(value);
        if blank > 0 {
            self.eat(eater, blank);
            return;
        }
        if !self.in_block
            && let Some((len, export)) = es_syntax(value)
        {
            let position = self.eat(eater, len);
            let code = value[..len].to_string();
            out.push(Node::new(
                if export { Kind::Export(code) } else { Kind::Import(code) },
                position,
            ));
            return;
        }
        if let Some((start, end)) = expression_block(value) {
            self.eat(eater, start);
            let position = self.eat(eater, end - start);
            out.push(Node::new(Kind::Expression(value[start..end].to_string()), position));
            return;
        }
        if let Some(code) = indented_code(value) {
            let position = self.eat(eater, code.len);
            let kind = Kind::Code { lang: None, meta: None, value: code.value, indented: false };
            out.push(Node::new(kind, position));
            return;
        }
        if let Some(code) = fenced_code(value) {
            let position = self.eat(eater, code.len);
            let Fenced { lang, meta, value, .. } = code;
            out.push(Node::new(Kind::Code { lang, meta, value, indented: false }, position));
            return;
        }
        if let Some((len, content)) = math(value) {
            let position = self.eat(eater, len);
            out.push(Node::new(Kind::Math(content), position));
            return;
        }
        if blockquote_open(value) {
            self.blockquote(eater, out);
            return;
        }
        if let Some(heading) = atx_heading(value) {
            self.heading(eater, &heading, out);
            return;
        }
        if let Some(len) = thematic_break(value) {
            let position = self.eat(eater, len);
            out.push(Node::new(Kind::ThematicBreak, position));
            return;
        }
        if let Some((digits, _)) = list_start(value) {
            self.list(eater, digits, out);
            return;
        }
        if let Some(heading) = setext_heading(value) {
            self.heading(eater, &heading, out);
            return;
        }
        if let Some(len) = html_len(value) {
            let position = self.eat(eater, len);
            out.push(Node::new(Kind::Html(value[..len].to_string()), position));
            return;
        }
        if let Some((start, end)) = footnote_label(value) {
            self.footnote_definition(eater, (start, end), out);
            return;
        }
        if let Some(definition) = definition(value, &mut eater.ahead) {
            let position = self.eat(eater, definition.len);
            let kind = Kind::Definition {
                label: definition.label.to_string(),
                url: decode_escaped(definition.url, false),
                title: definition.title.map(|title| decode_escaped(title, true)),
            };
            out.push(Node::new(kind, position));
            return;
        }
        if let Some(shape) = table(value) {
            self.table(eater, shape, out);
            return;
        }
        let content = value[..paragraph_len(value)].trim_end_matches('\n');
        let now = self.now(eater);
        let children = self.tokenize_inline(content, now);
        let position = self.eat(eater, content.len());
        out.push(Node::with(Kind::Paragraph, position, children));
    }

    fn heading(&mut self, eater: &mut Eater<'_>, heading: &Heading, out: &mut Vec<Node>) {
        let content = &eater.value[heading.start..heading.content_end];
        let now = self.after(eater, heading.start);
        let children = self.tokenize_inline(content, now);
        let position = self.eat(eater, heading.len);
        out.push(Node::with(Kind::Heading(heading.depth), position, children));
    }

    fn blockquote(&mut self, eater: &mut Eater<'_>, out: &mut Vec<Node>) {
        let value = eater.value;
        let now = self.now(eater);
        let mut index = 0;
        let mut len = 0;
        let mut contents = Vec::new();
        let mut indents = Vec::new();
        while index < value.len() {
            let start = index;
            let next = line_end(value, index);
            let mark = skip_blank(value, index);
            let prefixed = at(value, mark) == b'>';
            if prefixed {
                index = mark + 1;
                if at(value, index) == b' ' {
                    index += 1;
                }
            }
            let content = &value[index..next];
            if !prefixed && (trim(content).is_empty() || interrupts_blockquote(&value[index..])) {
                break;
            }
            indents.push(index - start);
            contents.push(content);
            len = next;
            index = next + 1;
        }
        let mut position = self.eat(eater, len);
        for (line, indent) in indents.into_iter().enumerate() {
            self.add_offset(now.line + line, indent);
        }
        let outer = std::mem::replace(&mut self.in_block, true);
        let children = self.tokenize_block(&contents.join("\n"), now);
        self.in_block = outer;
        position.end = self.now(eater);
        out.push(Node::with(Kind::Blockquote, position, children));
    }

    fn list(&mut self, eater: &mut Eater<'_>, digits: Option<&str>, out: &mut Vec<Node>) {
        let start = digits.map_or(Some(0), |digits| digits.parse().ok().filter(|n| *n < 1 << 53));
        let Some(start) = start else {
            self.fail("a list starts at a very large number");
            return;
        };
        let value = eater.value;
        let (items, len) = list_items(value);
        let mut probe = Eater::new(value, eater.line, eater.column);
        let position = self.eat(&mut probe, len);
        let outer = std::mem::replace(&mut self.in_block, true);
        let mut children = Vec::with_capacity(items.len());
        let mut parted = Vec::with_capacity(items.len());
        let count = items.len();
        for (index, item) in items.into_iter().enumerate() {
            let content = item.value.join("\n");
            let now = self.now(eater);
            let mut position = self.eat_str(eater, &content);
            let node = self.list_item(&content, now);
            position.end = self.now(eater);
            parted.push(is_parted(&content, now.line, &node.children, index + 1 < count));
            children.push(Node { position, ..node });
            let mut trail = item.trail.join("\n");
            if index + 1 < count {
                trail.push('\n');
            }
            self.eat_str(eater, &trail);
        }
        self.in_block = outer;
        space_items(&mut children, &parted);
        let kind =
            Kind::List { ordered: digits.is_some(), start, aligned: false, indented_code: false };
        out.push(Node::with(kind, position, children));
    }

    fn list_item(&mut self, value: &str, now: Point) -> Node {
        let (offsets, mut body) = list_item_body(value);
        for (line, amount) in offsets.into_iter().enumerate() {
            self.add_offset(now.line + line, amount);
        }
        let mut checked = None;
        if let [b'[', mark @ (b' ' | b'X' | b'\t' | b'x'), b']', b' ' | b'\t', ..] = body.as_bytes()
        {
            checked = Some(matches!(mark, b'x' | b'X'));
            self.add_offset(now.line, 4);
            body.drain(..4);
        }
        let spread = is_spread(&body) || value.ends_with('\n');
        let children = self.tokenize_block(&body, now);
        Node::with(Kind::ListItem { spread, checked }, super::ast::Position::default(), children)
    }

    fn footnote_definition(
        &mut self,
        eater: &mut Eater<'_>,
        (start, end): (usize, usize),
        out: &mut Vec<Node>,
    ) {
        let value = eater.value;
        let now = self.now(eater);
        let lines = footnote_lines(value, end + 2);
        let len = lines.last().map_or(end + 2, |line| line.content_end);
        let mut position = self.eat(eater, len);
        let mut content = String::new();
        for (index, line) in lines.iter().enumerate() {
            self.add_offset(now.line + index, line.content_start - line.start);
            content.push_str(&value[line.content_start..line.end]);
        }
        let outer = std::mem::replace(&mut self.in_block, true);
        let children = self.tokenize_block(&content, now);
        self.in_block = outer;
        position.end = self.now(eater);
        out.push(Node::with(
            Kind::FootnoteDefinition(value[start..end].to_string()),
            position,
            children,
        ));
    }

    fn table(&mut self, eater: &mut Eater<'_>, shape: TableShape<'_>, out: &mut Vec<Node>) {
        let mut probe = Eater::new(eater.value, eater.line, eater.column);
        let position = self.eat(&mut probe, shape.len);
        let mut rows = Vec::with_capacity(shape.rows.len());
        for (index, line) in shape.rows.iter().enumerate() {
            if index > 0 {
                self.eat_str(eater, "\n");
            }
            rows.push(self.table_row(eater, line));
            if index == 0 {
                self.eat_str(eater, "\n");
                self.eat_str(eater, shape.delimiter);
            }
        }
        out.push(Node::with(Kind::Table(shape.align), position, rows));
    }

    fn table_row(&mut self, eater: &mut Eater<'_>, line: &str) -> Node {
        let mut probe = Eater::new(eater.value, eater.line, eater.column);
        let position = self.eat_str(&mut probe, line);
        let mut cells = Vec::new();
        let mut cell_start = None;
        let mut cell_end = 0;
        let mut preamble = true;
        let mut index = 0;
        while index <= line.len() {
            let byte = at(line, index);
            let ended = index == line.len();
            if !ended && matches!(byte, b' ' | b'\t') {
                if cell_start.is_none() {
                    self.eat(eater, 1);
                }
                index += 1;
                continue;
            }
            if ended || byte == b'|' {
                let width = usize::from(!ended);
                if preamble {
                    self.eat(eater, width);
                } else {
                    let start = cell_start.take();
                    let content = start.map_or("", |start| &line[start..cell_end]);
                    let mut gap = start.map_or(0, |_| index - cell_end);
                    let mut len = content.len();
                    if start.is_some() || !ended {
                        if gap > 1 {
                            let kept = usize::from(!ended);
                            len += gap - kept;
                            gap = kept;
                        }
                        let now = self.now(eater);
                        let children = self.tokenize_inline(content, now);
                        let position = self.eat(eater, len);
                        cells.push(Node::with(Kind::TableCell, position, children));
                    }
                    self.eat(eater, gap + width);
                }
            } else {
                cell_start.get_or_insert(index);
                if byte == b'\\' && index + 1 < line.len() {
                    index += line[index + 1..].chars().next().map_or(1, char::len_utf8);
                }
                cell_end = index + 1;
            }
            preamble = false;
            index += 1;
        }
        Node::with(Kind::TableRow, position, cells)
    }
}
