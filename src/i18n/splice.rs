use std::ops::Range;

use super::formats::{Node, open_quote, yaml_key};
use super::plural;

pub(crate) type Steps = Vec<(String, bool)>;

fn child<'n>(node: &'n Node, name: &str) -> Option<&'n Node> {
    match node {
        Node::Map(items) => {
            let mut named = items.iter().rev().filter(|(key, _)| key == name);
            named.next().map(|(_, value)| value)
        }
        Node::Seq(items) => items.get(name.parse::<usize>().ok()?),
        Node::Str(_) | Node::Other(_) => None,
    }
}

fn existing(node: &Node, key: &str, separator: &str) -> Option<Steps> {
    let is_list = matches!(node, Node::Seq(_));
    if child(node, key).is_some() {
        return Some(vec![(key.to_owned(), is_list)]);
    }
    if separator.is_empty() {
        return None;
    }
    key.match_indices(separator).find_map(|(at, _)| {
        let (name, rest) = (key.get(..at)?, key.get(at + separator.len()..)?);
        let mut steps = vec![(name.to_owned(), is_list)];
        steps.extend(existing(child(node, name)?, rest, separator)?);
        Some(steps)
    })
}

fn beside_other(source: &Node, key: &str, separator: &str) -> Option<Steps> {
    ["_", separator].into_iter().find_map(|joint| {
        let (base, form) = key.rsplit_once(joint).filter(|_| !joint.is_empty())?;
        if !plural::is_category(form) {
            return None;
        }
        let mut steps = existing(source, &format!("{base}{joint}other"), separator)?;
        let last = &mut steps.last_mut()?.0;
        let stem = last.strip_suffix("other")?.to_owned();
        *last = format!("{stem}{form}");
        Some(steps)
    })
}

fn is_open(root: &Node, steps: &[(String, bool)]) -> bool {
    let mut current = Some(root);
    steps.iter().all(|(name, is_list)| {
        let is_open = match current {
            None => true,
            Some(Node::Seq(_)) => *is_list,
            Some(Node::Map(_)) => !is_list,
            Some(Node::Str(_)) => false,
            Some(Node::Other(text)) => text.is_empty(),
        };
        current = current.and_then(|node| child(node, name));
        is_open
    })
}

fn is_flat(node: &Node) -> bool {
    matches!(node, Node::Map(items) if items.iter().any(|(key, _)| key.contains('.'))
        && items.iter().all(|(_, value)| !matches!(value, Node::Map(_))))
}

fn steps_of(root: &Node, source: Option<&Node>, key: &str, separator: &str, flat: bool) -> Steps {
    let found = existing(root, key, separator).or_else(|| {
        let steps = existing(source?, key, separator);
        let steps = steps.or_else(|| beside_other(source?, key, separator))?;
        is_open(root, &steps).then_some(steps)
    });
    if let Some(steps) = found {
        return steps;
    }
    if flat || separator.is_empty() || is_flat(root) {
        return vec![(key.to_owned(), false)];
    }
    let mut steps = Vec::new();
    let mut current = Some(root);
    let mut rest = key;
    while let Some((name, tail)) = rest.split_once(separator) {
        let next = current.and_then(|node| child(node, name));
        if matches!(next, Some(Node::Str(_) | Node::Other(_))) {
            break;
        }
        steps.push((name.to_owned(), matches!(current, Some(Node::Seq(_)))));
        current = next;
        rest = tail;
    }
    steps.push((rest.to_owned(), matches!(current, Some(Node::Seq(_)))));
    steps
}

fn put(node: &mut Node, steps: &[(String, bool)], value: &str) -> bool {
    let Some(((name, is_list), rest)) = steps.split_first() else {
        *node = Node::Str(value.to_owned());
        return true;
    };
    if matches!(node, Node::Other(text) if text.is_empty()) {
        *node = if *is_list {
            Node::Seq(Vec::new())
        } else {
            Node::Map(Vec::new())
        };
    }
    let empty = || Node::Other(String::new());
    let slot = match node {
        Node::Map(items) => {
            let at = items.iter().rposition(|(key, _)| key == name);
            let at = at.unwrap_or_else(|| {
                items.push((name.clone(), empty()));
                items.len() - 1
            });
            items.get_mut(at).map(|(_, value)| value)
        }
        Node::Seq(items) => name.parse::<usize>().ok().and_then(|at| {
            if at == items.len() {
                items.push(empty());
            }
            items.get_mut(at)
        }),
        Node::Str(_) | Node::Other(_) => None,
    };
    slot.is_some_and(|slot| put(slot, rest, value))
}

fn indent_at(text: &str, at: usize) -> Option<&str> {
    let start = text.get(..at)?.rfind('\n').map_or(0, |newline| newline + 1);
    let before = text.get(start..at)?;
    before.trim().is_empty().then_some(before)
}

struct Member {
    name: Option<String>,
    start: usize,
    value: Range<usize>,
}

fn blank_until(text: &str, at: usize) -> usize {
    let rest = text.get(at..).unwrap_or_default();
    at + rest.len() - rest.trim_start().len()
}

fn json_end(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut depth, mut end) = (0_usize, at);
    loop {
        match bytes.get(end)? {
            b'"' => {
                end += 1;
                while *bytes.get(end)? != b'"' {
                    end += if bytes.get(end) == Some(&b'\\') { 2 } else { 1 };
                }
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.checked_sub(1)?,
            _ if depth == 0 => {
                let rest = bytes.get(end..)?;
                let is_end = |byte: &u8| b",]}".contains(byte) || byte.is_ascii_whitespace();
                return Some(end + rest.iter().position(is_end).unwrap_or(rest.len()));
            }
            _ => {}
        }
        end += 1;
        if depth == 0 {
            return Some(end);
        }
    }
}

fn members(text: &str, open: usize) -> Option<(Vec<Member>, usize)> {
    let is_map = text.as_bytes().get(open)? == &b'{';
    let mut found = Vec::new();
    let mut at = blank_until(text, open + 1);
    loop {
        match text.as_bytes().get(at)? {
            b'}' | b']' => return Some((found, at)),
            b',' => at = blank_until(text, at + 1),
            _ => {
                let start = at;
                let mut name = None;
                if is_map {
                    let end = json_end(text, at)?;
                    name = Some(serde_json::from_str(text.get(at..end)?).ok()?);
                    at = blank_until(text, blank_until(text, end) + 1);
                }
                let end = json_end(text, at)?;
                found.push(Member {
                    name,
                    start,
                    value: at..end,
                });
                at = blank_until(text, end);
            }
        }
    }
}

fn json_literal(text: &str) -> String {
    serde_json::Value::String(text.to_owned()).to_string()
}

fn json_entry(steps: &[(String, bool)], value: &str, lead: Option<(&str, &str)>) -> String {
    let Some(((name, is_list), rest)) = steps.split_first() else {
        return json_literal(value);
    };
    let label = if *is_list {
        String::new()
    } else {
        format!("{}: ", json_literal(name))
    };
    let Some((_, inner_is_list)) = rest.first() else {
        return format!("{label}{}", json_literal(value));
    };
    let (open, close) = if *inner_is_list {
        ('[', ']')
    } else {
        ('{', '}')
    };
    lead.map_or_else(
        || format!("{label}{open}{}{close}", json_entry(rest, value, None)),
        |(indent, unit)| {
            let deeper = format!("{indent}{unit}");
            let inner = json_entry(rest, value, Some((&deeper, unit)));
            format!("{label}{open}\n{deeper}{inner}\n{indent}{close}")
        },
    )
}

fn json_put(text: &mut String, steps: &[(String, bool)], value: &str, unit: &str) -> Option<()> {
    let mut open = text.find('{')?;
    let mut steps = steps;
    loop {
        let ((name, _), rest) = steps.split_first()?;
        let (found, close) = members(text, open)?;
        let index = name.parse::<usize>().ok();
        let member = found.iter().enumerate().rev().find(|(at, member)| {
            let own = member.name.as_ref();
            own.map_or_else(|| Some(*at) == index, |own| own == name)
        });
        if let Some((_, member)) = member {
            if rest.is_empty() {
                text.replace_range(member.value.clone(), &json_literal(value));
                return Some(());
            }
            open = member.value.start;
            steps = rest;
            continue;
        }
        if let Some(last) = found.last() {
            let indent = indent_at(text, last.start).map(str::to_owned);
            let lead = indent.as_deref().map(|indent| (indent, unit));
            let entry = json_entry(steps, value, lead);
            let joint = indent
                .as_deref()
                .map_or_else(|| ", ".to_owned(), |indent| format!(",\n{indent}"));
            text.insert_str(last.value.end, &format!("{joint}{entry}"));
        } else {
            let line = text
                .get(..open)?
                .rfind('\n')
                .map_or(0, |newline| newline + 1);
            let rest = text.get(line..open)?;
            let outer = rest.get(..rest.len() - rest.trim_start().len())?.to_owned();
            let inner = format!("{outer}{unit}");
            let entry = json_entry(steps, value, Some((&inner, unit)));
            text.replace_range(open + 1..close, &format!("\n{inner}{entry}\n{outer}"));
        }
        return Some(());
    }
}

struct Line {
    indent: usize,
    is_item: bool,
    name: String,
    parent: Option<usize>,
    after: usize,
    end: usize,
}

fn yaml_entries(text: &str) -> Vec<Line> {
    let mut found: Vec<Line> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut block: Option<usize> = None;
    let mut quote = None;
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end();
        let trimmed = content.trim_start();
        let indent = content.len() - trimmed.len();
        let begin = start;
        start += line.len();
        if trimmed.is_empty() {
            continue;
        }
        let is_quoted = quote.is_some();
        if is_quoted {
            quote = open_quote(content, quote);
        }
        let is_block = is_quoted || block.is_some_and(|outer| indent > outer);
        if !is_block {
            block = None;
            if trimmed.starts_with('#') || trimmed.starts_with("---") || content == "..." {
                continue;
            }
        }
        let mut column = indent;
        let mut rest = trimmed;
        let mut added = Vec::new();
        while !is_block && (rest == "-" || rest.starts_with("- ")) {
            let after = rest.get(1..).unwrap_or_default();
            added.push((column, None, after));
            rest = after.trim_start();
            column += 1 + after.len() - rest.len();
        }
        if let Some((name, after)) = yaml_key(rest).filter(|_| !is_block) {
            added.push((column, Some(name), after));
        }
        let first = added.first().map(|(at, name, _)| (*at, name.is_none()));
        while let (Some((at, is_item)), Some(outer)) =
            (first, open.last().and_then(|at| found.get(*at)))
        {
            if outer.indent < at || outer.indent == at && is_item && !outer.is_item {
                break;
            }
            _ = open.pop();
        }
        let end = begin + content.len();
        for at in &open {
            if let Some(outer) = found.get_mut(*at) {
                outer.end = end;
            }
        }
        if let Some((column, _, after)) = added.last() {
            let value = after.trim();
            quote = open_quote(value, None);
            if value.starts_with(['|', '>']) {
                block = Some(*column);
            }
        }
        for (column, name, after) in added {
            let parent = open.last().copied();
            let is_item = name.is_none();
            let name = name.unwrap_or_else(|| {
                let last = found.iter().rfind(|line| line.parent == parent);
                let last = last.and_then(|line| line.name.parse::<usize>().ok());
                last.map_or(0, |last| last + 1).to_string()
            });
            open.push(found.len());
            found.push(Line {
                indent: column,
                is_item,
                name,
                parent,
                after: end - after.len(),
                end,
            });
        }
    }
    found
}

fn yaml_comment(old: &str) -> &str {
    if old.contains('\n') {
        return "";
    }
    let is_start = |at: &usize| {
        let before = old.get(..*at).unwrap_or_default();
        before.ends_with([' ', '\t']) && open_quote(before.trim_start(), None).is_none()
    };
    let start = old.match_indices('#').map(|(at, _)| at).find(is_start);
    let value = old.get(..start.unwrap_or(old.len())).unwrap_or_default();
    old.get(value.trim_end().len()..).unwrap_or_default()
}

fn yaml_scalar(text: &str, is_quoted: bool) -> String {
    const WORDS: &[&str] = &["y", "n", "yes", "no", "on", "off", "true", "false", "null"];
    let is_plain = !is_quoted
        && text.starts_with(char::is_alphabetic)
        && !text.ends_with([':', ' ', '\t'])
        && !text.contains(": ")
        && !text.contains(" #")
        && !text.contains(char::is_control)
        && !WORDS.contains(&text.to_lowercase().as_str());
    if is_plain {
        text.to_owned()
    } else {
        json_literal(text)
    }
}

fn yaml_entry(steps: &[(String, bool)], value: &str, indent: &str, unit: &str) -> String {
    let Some(((name, is_list), rest)) = steps.split_first() else {
        return value.to_owned();
    };
    let label = if *is_list {
        "-".to_owned()
    } else {
        format!("{}:", yaml_scalar(name, false))
    };
    if rest.is_empty() {
        return format!("\n{indent}{label} {value}");
    }
    let inner = yaml_entry(rest, value, &format!("{indent}{unit}"), unit);
    format!("\n{indent}{label}{inner}")
}

fn yaml_put(text: &mut String, steps: &[(String, bool)], value: &str, unit: &str) {
    let lines = yaml_entries(text);
    let quoted = lines.iter().filter(|line| {
        let value = text.get(line.after..line.end).unwrap_or_default();
        value.trim_start().starts_with('"')
    });
    let value = yaml_scalar(value, quoted.count() * 2 > lines.len());
    let mut parent = None;
    let mut steps = steps;
    while let Some(((name, _), rest)) = steps.split_first() {
        let mut inside = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.parent == parent);
        let Some((at, line)) = inside.rfind(|(_, line)| line.name == *name) else {
            break;
        };
        if rest.is_empty() {
            let old = line.after..line.end;
            let comment = yaml_comment(text.get(old.clone()).unwrap_or_default());
            let new = format!(" {value}{comment}");
            text.replace_range(old, &new);
            return;
        }
        parent = Some(at);
        steps = rest;
    }
    let last = lines.iter().rfind(|line| line.parent == parent);
    let outer = parent.and_then(|at| lines.get(at));
    if let Some(last) = last {
        let entry = yaml_entry(steps, &value, &" ".repeat(last.indent), unit);
        text.insert_str(last.end, &entry);
        return;
    }
    let Some(outer) = outer else {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(yaml_entry(steps, &value, "", unit).trim_start());
        text.push('\n');
        return;
    };
    let indent = format!("{}{unit}", " ".repeat(outer.indent));
    let entry = yaml_entry(steps, &value, &indent, unit);
    let old = outer.after..outer.end;
    let comment = yaml_comment(text.get(old.clone()).unwrap_or_default());
    let new = format!("{comment}{entry}");
    text.replace_range(old, &new);
}

pub(crate) struct Catalog<'a> {
    pub(crate) separator: &'a str,
    pub(crate) flat: bool,
    pub(crate) unit: &'a str,
    pub(crate) root: Option<&'a str>,
    pub(crate) source: Option<&'a Node>,
}

pub(crate) enum Put {
    InPlace,
    Apart(Vec<Steps>),
}

impl Catalog<'_> {
    pub(crate) fn put(
        &self,
        text: &mut String,
        additions: &[(&str, &str)],
        mut tree: Node,
        read: fn(&str) -> Option<Node>,
        is_json: bool,
    ) -> Result<Put, String> {
        let mut is_in_place = true;
        let mut places = Vec::new();
        for (key, value) in additions {
            let steps: Steps = {
                let inside = self.root.map_or(Some(&tree), |root| child(&tree, root));
                let empty = Node::Map(Vec::new());
                let inside = inside.unwrap_or(&empty);
                let own = steps_of(inside, self.source, key, self.separator, self.flat);
                let root = self.root.map(|root| (root.to_owned(), false));
                root.into_iter().chain(own).collect()
            };
            if is_json {
                is_in_place &= json_put(text, &steps, value, self.unit).is_some();
            } else {
                yaml_put(text, &steps, value, self.unit);
            }
            if !put(&mut tree, &steps, value) {
                return Err(format!("`{key}` has no place in the file"));
            }
            places.push(steps);
        }
        if is_in_place && read(text).as_ref() == Some(&tree) {
            Ok(Put::InPlace)
        } else {
            Ok(Put::Apart(places))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::yaml_entries;

    #[test]
    fn the_items_of_every_list_are_counted_from_zero() {
        let text = "a:\n- x\n- - y\n  - z\n- k: 1\n  l: 2\n- w\nb:\n  - v\n  - u\n";
        let names: Vec<String> = yaml_entries(text)
            .into_iter()
            .map(|line| line.name)
            .collect();
        assert_eq!(
            names,
            ["a", "0", "1", "0", "1", "2", "k", "l", "3", "b", "0", "1"]
        );
    }
}
