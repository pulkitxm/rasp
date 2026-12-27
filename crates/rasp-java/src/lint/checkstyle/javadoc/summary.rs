use super::scan::Shape;
use super::tree::{Doc, Kind, Node, is_blank, is_space};
use crate::lint::{File, Finding};

const RULE: &str = "SummaryJavadoc";

pub struct Forbidden<'t> {
    pub is_forbidden: &'t dyn Fn(&str) -> bool,
    pub longest: usize,
    pub reads_sentence: bool,
    pub ends_with_period: bool,
}

impl Forbidden<'_> {
    fn has(&self, doc: &Doc<'_>, first: usize, last: usize) -> bool {
        (self.is_forbidden)(&plain(doc, first, last, self.longest))
    }

    fn has_return(&self, doc: &Doc<'_>, index: usize) -> bool {
        let last = doc.nodes[index].last;
        let text = || format!("Returns {}", plain(doc, index + 1, last, self.longest));
        self.reads_sentence && (self.is_forbidden)(&text())
    }

    fn has_first(&self, doc: &Doc<'_>) -> bool {
        if self.reads_sentence {
            (self.is_forbidden)(&sentence(doc))
        } else {
            self.has(doc, 1, doc.description())
        }
    }
}

pub const GOOGLE: Forbidden<'static> = Forbidden {
    is_forbidden: &is_forbidden,
    longest: 2000,
    reads_sentence: false,
    ends_with_period: true,
};

pub fn check(file: &File<'_>, doc: &Doc<'_>, forbidden: &Forbidden<'_>, found: &mut Vec<Finding>) {
    let links = links(doc);
    let mut report = |at: u32, message: &str| {
        let mut finding = file.finding(RULE, at, message.to_owned());
        let before = links.partition_point(|link| *link < at);
        let link = before.checked_sub(1).and_then(|last| links.get(last));
        if link.is_some_and(|link| file.line(*link) == finding.line) {
            finding.column = finding.column.map(|column| column + 1);
        }
        found.push(finding);
    };
    let start = doc.nodes.get(1).map_or(doc.start, |first| first.start);
    let summaries = summaries(doc);
    for index in summaries
        .iter()
        .filter(|index| !is_good_summary(doc, **index, forbidden))
    {
        let message = if forbidden.ends_with_period {
            "Write a full sentence that ends with a period in `{@summary}`"
        } else {
            "Write a summary in `{@summary}`"
        };
        report(doc.nodes[*index].start, message);
    }
    let returns = returns(doc);
    for (index, is_filled) in &returns {
        let at = doc.nodes[*index].start;
        if !is_filled {
            report(at, "Say what is returned in `{@return}`");
        } else if forbidden.has_return(doc, *index) {
            report(at, "Start `{@return}` with a different phrase");
        }
    }
    if !summaries.is_empty() || !returns.is_empty() || is_inherited(doc) {
        return;
    }
    if !forbidden.ends_with_period {
        if !has_text(doc) {
            report(start, "Start the comment with a summary");
        }
    } else if !has_sentence(doc) {
        let message = "Start the comment with a summary sentence that ends with a period";
        report(start, message);
    } else if forbidden.has_first(doc) {
        report(
            start,
            "Start the summary with a capitalized fragment, not with a filler phrase",
        );
    }
}

fn links(doc: &Doc<'_>) -> Vec<u32> {
    let mut links = Vec::new();
    for (index, block) in doc.blocks().filter(|(_, block)| doc.tag(block) == "see") {
        let first = doc.nodes.get(index + 1..block.last).and_then(|inside| {
            let mut inside = inside.iter();
            inside.find(|node| match node.kind {
                Kind::Text => !is_blank(doc.text(node)),
                Kind::Newline | Kind::Asterisk | Kind::Stars => false,
                _ => true,
            })
        });
        if let Some(node) = first.filter(|node| matches!(node.kind, Kind::Element(_))) {
            links.push(node.start);
        }
    }
    links
}

fn is_layout(doc: &Doc<'_>, node: &Node) -> bool {
    match node.kind {
        Kind::Text => is_blank(doc.text(node)),
        Kind::Inline | Kind::Comment => false,
        _ => true,
    }
}

fn summaries(doc: &Doc<'_>) -> Vec<usize> {
    let mut found = Vec::new();
    let mut filled = vec![false; doc.nodes.len()];
    let mut reference = None;
    for (index, node) in doc.nodes.iter().enumerate().skip(1) {
        let is_filled = filled[node.parent];
        if node.kind == Kind::Inline && !is_filled && doc.tag(node) == "summary" {
            found.push(index);
        }
        let parent = &doc.nodes[node.parent];
        if matches!(node.kind, Kind::Element(_))
            && !is_filled
            && parent.kind == Kind::Block
            && doc.tag(parent) == "see"
            && reference.is_none_or(|reference| reference < node.parent)
        {
            reference = Some(index);
        }
        if is_layout(doc, node) {
            continue;
        }
        let mut outer = node.parent;
        while !filled[outer] {
            filled[outer] = true;
            if reference == Some(outer) || doc.nodes[outer].kind == Kind::Block {
                break;
            }
            outer = doc.nodes[outer].parent;
        }
    }
    found
}

fn is_good_summary(doc: &Doc<'_>, summary: usize, forbidden: &Forbidden<'_>) -> bool {
    let end = doc.nodes[summary].last;
    let mut index = summary + 1;
    let mut good = false;
    let mut has_any = false;
    while index < end {
        let node = &doc.nodes[index];
        if node.kind == Kind::Inline {
            good = false;
            has_any = true;
            index = node.last;
            continue;
        }
        if !is_layout(doc, node) {
            good = doc.text(node).trim_end().ends_with('.');
            has_any = true;
        }
        index += 1;
    }
    if !forbidden.ends_with_period {
        return has_any;
    }
    good && !forbidden.has(doc, summary + 1, end)
}

fn is_inherited(doc: &Doc<'_>) -> bool {
    for (_, node) in doc.children(0) {
        match node.kind {
            Kind::Inline if doc.tag(node) == "inheritDoc" => return true,
            Kind::Element(_) | Kind::Block => return false,
            Kind::Text if !is_blank(doc.text(node)) => return false,
            _ => {}
        }
    }
    false
}

fn returns(doc: &Doc<'_>) -> Vec<(usize, bool)> {
    let is_return = |node: &Node| node.kind == Kind::Inline && doc.tag(node) == "return";
    if !doc.nodes.iter().any(is_return) {
        return Vec::new();
    }
    let mut filled = 0_usize;
    let before: Vec<usize> = doc
        .nodes
        .iter()
        .map(|node| {
            let count = filled;
            filled += usize::from(!is_layout(doc, node));
            count
        })
        .collect();
    doc.nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| is_return(node))
        .map(|(index, node)| {
            let end = before.get(node.last).copied().unwrap_or(filled);
            (index, end > before[index] + 1)
        })
        .collect()
}

fn ends_sentence(text: &str) -> bool {
    text.match_indices('.')
        .any(|(at, _)| text[at + 1..].chars().next().is_none_or(is_space))
}

fn has_sentence(doc: &Doc<'_>) -> bool {
    let mut started = false;
    for (index, node) in doc.children(0) {
        let visible = match node.kind {
            Kind::Block => return false,
            Kind::Text => index..index + 1,
            Kind::Element(Shape::Closed | Shape::Unclosed) if !started => index..node.last,
            _ => continue,
        };
        for index in visible {
            let inner = &doc.nodes[index];
            if inner.kind == Kind::Text && !inner.in_inline {
                let text = doc.text(inner);
                if ends_sentence(text) {
                    return true;
                }
                if text.contains('.') {
                    return has_any_sentence(doc);
                }
                started |= !is_blank(text);
            }
        }
    }
    false
}

fn has_text(doc: &Doc<'_>) -> bool {
    let is_text =
        |node: &Node| node.kind == Kind::Text && !node.in_inline && !is_blank(doc.text(node));
    let description = doc
        .children(0)
        .take_while(|(_, node)| node.kind != Kind::Block);
    description
        .into_iter()
        .any(|(index, node)| match node.kind {
            Kind::Text => is_text(node),
            Kind::Element(Shape::Closed | Shape::Unclosed) => {
                doc.nodes[index..node.last].iter().any(is_text)
            }
            _ => false,
        })
}

fn has_any_sentence(doc: &Doc<'_>) -> bool {
    let mut at = doc.start;
    for node in &doc.nodes {
        if node.kind == Kind::Text {
            if ends_token(doc.between(at, node.start)) || ends_sentence(doc.text(node)) {
                return true;
            }
            at = node.end;
        }
    }
    ends_token(doc.between(at, doc.end))
}

fn ends_token(text: &str) -> bool {
    text.match_indices('.').any(|(at, _)| {
        text[at + 1..]
            .chars()
            .next()
            .is_none_or(|c| is_space(c) || c == '}')
    })
}

fn sentence_end(text: &str, ends_in_tag: bool) -> Option<usize> {
    let mut dots = text.match_indices('.').map(|(at, _)| at);
    dots.find(|at| {
        let next = text[at + 1..].chars().next();
        next.is_none_or(|c| is_space(c) || ends_in_tag && c == '}')
    })
}

fn sentence(doc: &Doc<'_>) -> String {
    let last = doc.description();
    let end = doc.nodes.get(last).map_or(doc.end, |block| block.start);
    let mut text = String::new();
    let mut at = doc.start;
    for node in doc.nodes.get(1..last).unwrap_or_default() {
        let is_break = matches!(node.kind, Kind::Newline | Kind::Asterisk);
        if !is_break && node.kind != Kind::Text {
            continue;
        }
        let inside = if is_break { " " } else { doc.text(node) };
        for (part, is_tag) in [(doc.between(at, node.start), true), (inside, false)] {
            let end = sentence_end(part, is_tag);
            collapse(&mut text, &part[..end.unwrap_or(part.len())]);
            if end.is_some() {
                text.truncate(text.trim_end().len());
                return text;
            }
        }
        at = node.end;
    }
    let rest = doc.between(at, end);
    collapse(
        &mut text,
        &rest[..sentence_end(rest, true).unwrap_or(rest.len())],
    );
    text.truncate(text.trim_end().len());
    text
}

fn collapse(text: &mut String, part: &str) {
    for c in part.chars() {
        if !is_space(c) {
            text.push(c);
        } else if !text.is_empty() && !text.ends_with(' ') {
            text.push(' ');
        }
    }
}

fn plain(doc: &Doc<'_>, first: usize, last: usize, longest: usize) -> String {
    let mut text = String::new();
    let mut index = first;
    while let Some(node) = doc.nodes.get(index).filter(|_| index < last) {
        if text.len() > longest {
            break;
        }
        let is_break = matches!(
            node.kind,
            Kind::Newline | Kind::NameNewline | Kind::Asterisk
        );
        let part = if is_break { " " } else { doc.text(node) };
        for c in part.chars().take(longest) {
            if !is_space(c) {
                text.push(c);
            } else if !text.is_empty() && !text.ends_with(' ') {
                text.push(' ');
            }
        }
        index = node.last;
    }
    text.truncate(text.trim_end().len());
    text
}

fn is_forbidden(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_lowercase())
        || text.starts_with("@return the")
        || text.starts_with("This method returns ")
        || text
            .strip_prefix("A {@code ")
            .and_then(|rest| rest.split_once('}'))
            .is_some_and(|(name, rest)| {
                !name.is_empty()
                    && name.chars().all(|c| c.is_ascii_alphanumeric())
                    && rest.starts_with(" is a ")
            })
}
