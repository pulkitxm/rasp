use super::scan::Shape;
use super::tree::{Doc, Kind, Node, is_blank, is_space};
use crate::lint::{File, Finding};
use std::collections::HashSet;

const BLOCK_ELEMENTS: [&str; 15] = [
    "address",
    "blockquote",
    "div",
    "dl",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ol",
    "p",
    "pre",
    "table",
    "ul",
];

pub const DESCRIBED: [&str; 6] = [
    "param",
    "return",
    "throws",
    "exception",
    "since",
    "deprecated",
];

pub fn line_finding(file: &File<'_>, rule: &'static str, at: u32, message: &str) -> Finding {
    Finding {
        line: file.line(at),
        column: None,
        rule,
        message: message.to_owned(),
    }
}

#[derive(Clone, Copy)]
pub struct Paragraphs {
    pub allows_line: bool,
    pub reports_all: bool,
}

pub fn paragraphs(file: &File<'_>, doc: &Doc<'_>, options: Paragraphs, found: &mut Vec<Finding>) {
    let mut report = |at: u32, message: &str| {
        found.push(file.finding("JavadocParagraph", at, message.to_owned()));
    };
    let description = doc.description();
    let hidden = hidden(doc);
    let mut content = 0;
    let mut newline = None;
    let mut started = false;
    for (index, node) in doc.nodes.iter().enumerate() {
        let described = index < description;
        let parent = doc.nodes[node.parent].kind;
        let visible = !node.in_closed && !node.in_inline;
        match node.kind {
            Kind::Newline => {
                let loose =
                    parent == Kind::Element(Shape::Unclosed) || (node.parent == 0 && described);
                if content <= index {
                    content = next_content(doc, index);
                }
                if loose && doc.is_blank_line(index) && is_word(doc, content) {
                    report(
                        node.start,
                        "Put `<p>` before the first word of this paragraph",
                    );
                }
                if visible {
                    newline = Some(index);
                }
            }
            Kind::Element(Shape::Closed | Shape::Unclosed)
                if described
                    && !node.in_closed
                    && !hidden[index]
                    && doc.element(node).eq_ignore_ascii_case("p") =>
            {
                let separated = !node.in_inline
                    && newline.is_some_and(|newline| {
                        doc.is_blank_line(newline)
                            && file.line(doc.nodes[newline].start) + 1 == file.line(node.start)
                    });
                let place = if !started {
                    Some("Remove `<p>` from the first paragraph")
                } else if !separated {
                    Some("Put an empty line before `<p>`")
                } else {
                    None
                };
                let next = after_opening(doc, index);
                let is_apart = next == Next::Space || next == Next::Line && !options.allows_line;
                let space = is_apart.then_some("Put `<p>` directly before the first word");
                let is_read = options.reports_all || next == Next::Element;
                let is_block = is_read && precedes_block(doc, index);
                let block = is_block.then_some("Remove `<p>` before this block element");
                let messages = [place, space, block].into_iter().flatten();
                let count = if options.reports_all { 3 } else { 1 };
                for message in messages.take(count) {
                    report(node.start, message);
                }
            }
            _ => {}
        }
        let is_word = match node.kind {
            Kind::Text => !is_blank(doc.text(node)),
            Kind::Inline => true,
            _ => false,
        };
        if is_word
            && parent == Kind::Element(Shape::Unclosed)
            && newline.is_some_and(|newline| doc.nodes[newline].parent == node.parent)
        {
            newline = None;
        }
        started |= match node.kind {
            Kind::Text => !is_blank(doc.text(node)),
            Kind::Root | Kind::Newline | Kind::NameNewline | Kind::Asterisk | Kind::Stars => false,
            _ => true,
        };
    }
}

fn hidden(doc: &Doc<'_>) -> Vec<bool> {
    let mut unclosed = vec![false; doc.nodes.len()];
    let mut hidden = vec![false; doc.nodes.len()];
    for (index, node) in doc.nodes.iter().enumerate().skip(1) {
        let outer = doc.nodes[node.parent].kind;
        unclosed[index] = unclosed[node.parent] || outer == Kind::Element(Shape::Unclosed);
        hidden[index] = hidden[node.parent] || outer == Kind::Inline && unclosed[node.parent];
    }
    hidden
}

fn next_content(doc: &Doc<'_>, newline: usize) -> usize {
    let after = doc.nodes.get(newline + 1..).unwrap_or_default();
    let skipped = after
        .iter()
        .take_while(|node| matches!(node.kind, Kind::Newline | Kind::Asterisk))
        .count();
    newline + 1 + skipped
}

fn is_word(doc: &Doc<'_>, index: usize) -> bool {
    doc.nodes
        .get(index)
        .is_some_and(|node| node.kind == Kind::Text && !is_blank(doc.text(node)))
}

#[derive(PartialEq, Eq)]
enum Next {
    Word,
    Space,
    Line,
    Element,
}

fn after_tag<'d>(doc: &'d Doc<'_>, element: usize) -> &'d [Node] {
    let tag = doc.nodes.get(element + 1);
    let after = tag.map_or(usize::MAX, |tag| tag.last);
    doc.nodes.get(after..).unwrap_or_default()
}

fn after_opening(doc: &Doc<'_>, element: usize) -> Next {
    let mut nodes = after_tag(doc, element).iter();
    match nodes.find(|node| node.kind != Kind::Comment) {
        None => Next::Space,
        Some(node) => match node.kind {
            Kind::Newline => Next::Line,
            Kind::Block => Next::Space,
            Kind::Text if doc.text(node).starts_with(' ') => Next::Space,
            Kind::Element(_) => Next::Element,
            _ => Next::Word,
        },
    }
}

fn precedes_block(doc: &Doc<'_>, element: usize) -> bool {
    let mut nodes = after_tag(doc, element).iter();
    let next = nodes.find(|node| match node.kind {
        Kind::Comment | Kind::Newline | Kind::Asterisk | Kind::Stars => false,
        Kind::Text => !is_blank(doc.text(node)),
        _ => true,
    });
    next.is_some_and(|next| {
        next.kind == Kind::Element(Shape::Closed) && BLOCK_ELEMENTS.contains(&doc.element(next))
    })
}

pub fn order(file: &File<'_>, doc: &Doc<'_>, order: &[&str], found: &mut Vec<Finding>) {
    let mut highest = 0;
    for (_, block) in doc.blocks() {
        let name = doc.tag(block);
        let Some(rank) = order.iter().position(|tag| *tag == name) else {
            continue;
        };
        if rank < highest {
            let message = format!("Move `@{name}` before `@{}`", order[highest]);
            found.push(line_finding(file, "AtclauseOrder", block.start, &message));
        }
        highest = highest.max(rank);
    }
}

pub fn spacing(file: &File<'_>, doc: &Doc<'_>, reads_first_line: bool, found: &mut Vec<Finding>) {
    let Some((index, block)) = doc.blocks().next() else {
        return;
    };
    let stars = reads_first_line.then(|| follows_stars(doc, index));
    let follows = stars.flatten();
    if !follows.unwrap_or_else(|| follows_blank_line(doc, index)) {
        let message = "Put an empty line before the block tags";
        let rule = "RequireEmptyLineBeforeBlockTagGroup";
        found.push(line_finding(file, rule, block.start, message));
    }
}

pub fn single(
    file: &File<'_>,
    doc: &Doc<'_>,
    ignored: &[&str],
    counts_inline: bool,
    found: &mut Vec<Finding>,
) {
    if file.line(doc.start) != file.line(doc.end) {
        return;
    }
    let mut tags = doc.nodes.iter().filter(|node| {
        let is_tag = node.kind == Kind::Block || counts_inline && node.kind == Kind::Inline;
        is_tag && !ignored.contains(&doc.tag(node))
    });
    if let Some(tag) = tags.next() {
        let message = "Put a comment with block tags on more than one line";
        found.push(line_finding(file, "SingleLineJavadoc", tag.start, message));
    }
}

pub fn descriptions(file: &File<'_>, doc: &Doc<'_>, tags: &[&str], found: &mut Vec<Finding>) {
    for (index, block) in doc.blocks() {
        let name = doc.tag(block);
        if tags.contains(&name) && is_empty(doc, index) {
            let message = format!("Describe `@{name}` or remove it");
            let rule = "NonEmptyAtclauseDescription";
            found.push(line_finding(file, rule, block.start, &message));
        }
    }
}

#[derive(Clone, Copy)]
pub struct Continuations {
    pub offset: usize,
    pub skips_first: bool,
}

impl Continuations {
    fn indent(self, line: &str) -> usize {
        let blanks = |line: &str| line.chars().take_while(|c| is_space(*c)).count();
        let mut rest = line.chars();
        if self.skips_first && rest.next().is_some() {
            1 + blanks(rest.as_str())
        } else {
            blanks(line)
        }
    }
}

pub fn continuations(
    file: &File<'_>,
    doc: &Doc<'_>,
    options: Continuations,
    found: &mut Vec<Finding>,
) {
    for (index, _) in doc.blocks() {
        continuation(file, doc, index, options, found);
    }
}

fn follows_stars(doc: &Doc<'_>, block: usize) -> Option<bool> {
    let nodes = doc.nodes.get(1..block)?;
    let (first, rest) = nodes.split_first().filter(|(it, _)| it.is_asterisk())?;
    let mut lines = rest.iter().filter(|node| node.kind == Kind::Newline);
    if lines.next().is_none() || lines.next().is_some() {
        return None;
    }
    let [newline, star, space] = rest else {
        return Some(false);
    };
    Some(newline.kind == Kind::Newline && star.kind == first.kind && space.kind == Kind::Text)
}

fn follows_blank_line(doc: &Doc<'_>, block: usize) -> bool {
    let is_space = |node: &&Node| node.kind == Kind::Text && is_blank(doc.text(node));
    let mut before = doc
        .nodes
        .get(1..block)
        .unwrap_or_default()
        .iter()
        .rev()
        .peekable();
    if before.peek().is_some_and(is_space) {
        before.next();
    }
    let starred = before.peek().is_some_and(|node| node.is_asterisk());
    if starred {
        before.next();
    }
    let Some(newline) = before.next().filter(|node| node.kind == Kind::Newline) else {
        return false;
    };
    let spaced = before.peek().is_some_and(is_space);
    if spaced {
        before.next();
    }
    let gap = |node: &Node| is_blank(doc.between(node.end, newline.start));
    before
        .next()
        .map_or(starred && !spaced, |node| match node.kind {
            _ if !gap(node) => false,
            Kind::Asterisk if !spaced => true,
            Kind::Asterisk | Kind::Stars => before.next().is_some(),
            kind => kind == Kind::Newline,
        })
}

pub fn is_empty(doc: &Doc<'_>, block: usize) -> bool {
    doc.children(block).all(|(_, node)| match node.kind {
        Kind::Text => is_blank(doc.text(node)),
        Kind::Newline | Kind::NameNewline | Kind::Asterisk | Kind::Stars | Kind::Argument => true,
        _ => false,
    })
}

fn is_code_block(doc: &Doc<'_>, node: &Node) -> bool {
    matches!(node.kind, Kind::Element(Shape::Closed | Shape::Unclosed))
        && doc.element(node).eq_ignore_ascii_case("pre")
}

fn leads_to_code_block(doc: &Doc<'_>, first: usize, filled: bool) -> bool {
    let is_block = |at: usize| {
        doc.nodes
            .get(at)
            .is_some_and(|node| is_code_block(doc, node))
    };
    let text = doc.nodes.get(first).filter(|node| node.kind == Kind::Text);
    is_block(first)
        || is_block(first + 1) && text.is_some_and(|text| filled || is_blank(doc.text(text)))
}

fn last_line(doc: &Doc<'_>, end: usize) -> usize {
    let mut index = end;
    while let Some(node) = index.checked_sub(1).and_then(|at| doc.nodes.get(at)) {
        index -= 1;
        match node.kind {
            Kind::Newline => return index,
            Kind::Asterisk | Kind::Stars => {}
            Kind::Text if is_blank(doc.text(node)) => {}
            _ => break,
        }
    }
    end
}

fn continuation(
    file: &File<'_>,
    doc: &Doc<'_>,
    block: usize,
    options: Continuations,
    found: &mut Vec<Finding>,
) {
    let offset = options.offset;
    let mut index = block + 1;
    let last = doc.nodes[block].last;
    let mut filled = HashSet::new();
    let mut referred = doc.tag(&doc.nodes[block]) != "see";
    while index < last {
        let node = &doc.nodes[index];
        let is_content = match node.kind {
            Kind::Text => !is_blank(doc.text(node)),
            Kind::Element(_) if referred => true,
            Kind::Element(_) => {
                referred = true;
                false
            }
            Kind::Inline => true,
            _ => false,
        };
        if is_content {
            filled.insert(node.parent);
        }
        if matches!(node.kind, Kind::Inline | Kind::Element(Shape::Void))
            || is_code_block(doc, node)
        {
            index = if node.kind == Kind::Element(Shape::Unclosed) {
                last_line(doc, node.last)
            } else {
                node.last
            };
            continue;
        }
        index += 1;
        if node.kind == Kind::Newline
            && let Some(asterisk) = doc.nodes.get(index)
            && asterisk.is_asterisk()
        {
            let end = file
                .source
                .get(asterisk.end as usize..doc.end as usize)
                .unwrap_or_default();
            let line = end.split(['\n', '\r']).next().unwrap_or_default();
            let kind = |at: usize| doc.nodes.get(at).map(|node| node.kind);
            let next = kind(index + 1);
            let is_first = options.skips_first
                && matches!(next, Some(Kind::Element(_) | Kind::Inline | Kind::Comment))
                && !filled.contains(&node.parent)
                && (node.parent == block || next == Some(Kind::Inline));
            if options.indent(line) <= offset
                && (line.starts_with(is_space) || next == Some(Kind::Text) || is_first)
                && !is_blank(line)
                && kind(index + 2) != Some(Kind::Block)
                && (is_first || !leads_to_code_block(doc, index + 1, filled.contains(&node.parent)))
            {
                let message =
                    format!("Indent the continuation of a block tag by at least {offset} spaces");
                let rule = "JavadocTagContinuationIndentation";
                found.push(line_finding(file, rule, asterisk.start, &message));
            }
        }
    }
}

pub fn alignment(
    file: &File<'_>,
    doc: &Doc<'_>,
    nodes: &[Node],
    indentation: u32,
    found: &mut Vec<Finding>,
) {
    let begin = doc.start.saturating_sub(3);
    let first = doc.nodes.get(1).filter(|first| {
        first.is_asterisk() && first.start > doc.start && file.line(first.start) == file.line(begin)
    });
    let expected = first.map_or(file.column(begin) + indentation, |first| {
        if first.kind == Kind::Stars {
            0
        } else {
            file.column(first.start)
        }
    });
    let mut align = |at: u32| {
        if file.column(at) != expected {
            let message = "Align this asterisk with the first one of the comment".to_owned();
            found.push(file.finding("JavadocLeadingAsteriskAlign", at, message));
        }
    };
    for node in nodes {
        if node.is_asterisk() && file.line(node.start) != file.line(begin) {
            align(node.start);
        }
    }
    if file.line(doc.end) != file.line(begin) && file.is_first_on_line(doc.end) {
        align(doc.end);
    }
}

pub fn asterisks(file: &File<'_>, doc: &Doc<'_>, found: &mut Vec<Finding>) {
    for at in &doc.missing {
        let rule = "JavadocMissingLeadingAsterisk";
        found.push(line_finding(
            file,
            rule,
            *at,
            "Start this line with an asterisk",
        ));
    }
}
