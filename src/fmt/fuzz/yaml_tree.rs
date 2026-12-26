use oxc_allocator::Allocator;
use oxc_formatter_yaml::ast::{
    BlockScalar, Chomping, Content, FlowSequenceEntry, MappingItem, Node,
};

pub(super) fn units(text: &str) -> Option<Vec<String>> {
    let text = text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let allocator = Allocator::default();
    let parsed = oxc_formatter_yaml::parse_for_format(&allocator, &text).ok()?;
    let mut tree = Tree {
        source: &text,
        units: Vec::new(),
    };
    for document in &parsed.root.children {
        let is_bare = document.head.directives.is_empty() && document.body.content.is_none();
        if is_bare && document.directives_end_marker.is_none() {
            continue;
        }
        tree.push("document");
        for directive in &document.head.directives {
            let words = directive.parameters.iter().copied();
            tree.units.push(format!("%{}", directive.name));
            tree.units.extend(words.map(str::to_owned));
        }
        tree.node(document.body.content.as_deref());
    }
    Some(tree.units)
}

struct Tree<'a> {
    source: &'a str,
    units: Vec<String>,
}

impl Tree<'_> {
    fn push(&mut self, unit: &str) {
        self.units.push(unit.to_owned());
    }

    fn slice(&self, start: u32, end: u32) -> &str {
        self.source
            .get(start as usize..end as usize)
            .unwrap_or_default()
    }

    fn node(&mut self, node: Option<&Node<'_>>) {
        let Some(node) = node else {
            self.push("null");
            return;
        };
        let anchor = node.props.anchor.map(|anchor| anchor.span);
        let tag = node.props.tag.map(|tag| tag.span);
        for span in [anchor, tag].into_iter().flatten() {
            let prop = self.slice(span.start, span.end).to_owned();
            self.units.push(prop);
        }
        let span = node.content.span();
        let raw = self.slice(span.start, span.end);
        let inside = |raw: &str| {
            let end = raw.len().max(2) - 1;
            raw.get(1..end).unwrap_or_default().to_owned()
        };
        let value = match &node.content {
            Content::Plain(_) if raw.trim().is_empty() => "null".to_owned(),
            Content::Plain(_) => format!("plain {}", folded(raw, false)),
            Content::QuoteSingle(_) => {
                format!("text {}", folded(&inside(raw), false).replace("''", "'"))
            }
            Content::QuoteDouble(_) => format!("text {}", unescaped(&folded(&inside(raw), true))),
            Content::BlockLiteral(block) => format!("text {}", self.block(block, false)),
            Content::BlockFolded(block) => format!("text {}", self.block(block, true)),
            Content::Alias(_) => raw.to_owned(),
            Content::Mapping(mapping) => return self.items(&mapping.children),
            Content::FlowMapping(mapping) => return self.items(&mapping.children),
            Content::Sequence(sequence) => {
                self.push("[");
                for item in &sequence.children {
                    self.node(item.content.as_deref());
                }
                self.push("]");
                return;
            }
            Content::FlowSequence(sequence) => {
                self.push("[");
                for entry in &sequence.children {
                    match entry {
                        FlowSequenceEntry::Item(node) => self.node(Some(node)),
                        FlowSequenceEntry::Pair(item) => self.items(std::slice::from_ref(&**item)),
                    }
                }
                self.push("]");
                return;
            }
        };
        self.units.push(value);
    }

    fn items(&mut self, items: &[MappingItem<'_>]) {
        self.push("{");
        for item in items {
            self.node(item.key_content());
            self.push(":");
            self.node(item.value_content());
        }
        self.push("}");
    }

    fn block(&self, block: &BlockScalar, folds: bool) -> String {
        let indent = block.content_indent as usize;
        let raw = self.slice(block.content_start, block.span.end);
        let lines: Vec<&str> = raw
            .split('\n')
            .map(|line| {
                let spaces = line.len() - line.trim_start_matches(' ').len();
                &line[spaces.min(indent)..]
            })
            .collect();
        let shown = lines
            .iter()
            .rposition(|line| !line.is_empty())
            .map_or(0, |at| at + 1);
        let mut value = String::new();
        let is_deep = |line: &str| line.starts_with([' ', '\t']);
        let mut above: Option<&str> = None;
        let mut blanks = 0;
        for line in &lines[..shown] {
            if line.is_empty() {
                blanks += 1;
                continue;
            }
            let joins = folds && above.is_some_and(|above| !is_deep(above) && !is_deep(line));
            match (joins, blanks) {
                (true, 0) => value.push(' '),
                (true, _) => value.push_str(&"\n".repeat(blanks)),
                (false, _) => {
                    value.push_str(&"\n".repeat(blanks + usize::from(above.is_some())));
                }
            }
            value.push_str(line);
            above = Some(line);
            blanks = 0;
        }
        let ends = lines.len() - shown;
        match block.chomping {
            Chomping::Keep => value.push_str(&"\n".repeat(ends)),
            Chomping::Clip if ends > 0 && shown > 0 => value.push('\n'),
            Chomping::Clip | Chomping::Strip => {}
        }
        value
    }
}

fn folded(raw: &str, escapes: bool) -> String {
    let blank = [' ', '\t'];
    let mut lines = raw.split('\n');
    let mut value = lines.next().unwrap_or_default().to_owned();
    let mut blanks = 0;
    let mut is_joined = false;
    for line in lines {
        let slashes = value.len() - value.trim_end_matches('\\').len();
        let is_whole = !escapes || slashes.is_multiple_of(2);
        if !is_joined && is_whole {
            value.truncate(value.trim_end_matches(blank).len());
        }
        is_joined = true;
        let text = line.trim_start_matches(blank);
        if text.is_empty() {
            blanks += 1;
            continue;
        }
        if blanks > 0 {
            value.push_str(&"\n".repeat(blanks));
        } else if is_whole {
            value.push(' ');
        } else {
            value.push('\n');
        }
        value.push_str(text);
        blanks = 0;
        is_joined = false;
    }
    if is_joined {
        value.push_str(&if blanks > 1 {
            "\n".repeat(blanks - 1)
        } else {
            " ".to_owned()
        });
    }
    value
}

fn unescaped(text: &str) -> String {
    let mut value = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            value.push(c);
            continue;
        }
        let Some(kind) = chars.next() else { break };
        let digits = match kind {
            'x' => 2,
            'u' => 4,
            'U' => 8,
            _ => 0,
        };
        if digits > 0 {
            let code: String = chars.by_ref().take(digits).collect();
            let decoded = u32::from_str_radix(&code, 16).ok().and_then(char::from_u32);
            value.push(decoded.unwrap_or('\u{fffd}'));
            continue;
        }
        value.push(match kind {
            '\n' => continue,
            '0' => '\0',
            'a' => '\u{7}',
            'b' => '\u{8}',
            't' | '\t' => '\t',
            'n' => '\n',
            'v' => '\u{b}',
            'f' => '\u{c}',
            'r' => '\r',
            'e' => '\u{1b}',
            'N' => '\u{85}',
            '_' => '\u{a0}',
            'L' => '\u{2028}',
            'P' => '\u{2029}',
            other => other,
        });
    }
    value
}

#[test]
fn the_yaml_tree_finds_what_changes_a_value() {
    for (before, after) in [
        ("a: ' b'\n", "a: 'b'\n"),
        ("a: |1\n b\n", "a: |1\n  b\n"),
        ("a: >\n  b\n\n  c\n", "a: >\n  b\n  c\n"),
        ("a: \"b\\\n  c\"\n", "a: \"b\n  c\"\n"),
        ("- a:\n  b:\n", "- a:\n    b:\n"),
        ("a: |+\n  b\n\n", "a: |+\n  b\n"),
        ("? a\n: b\n", "? a\n? b\n"),
        ("&a b: c\n", "b: c\n"),
    ] {
        assert_ne!(units(before), units(after), "{before:?} {after:?}");
        assert!(units(after).is_some(), "{after:?}");
    }
    for (before, after) in [
        ("a:   'b  c'\n", "a: \"b  c\"\n"),
        ("{a: b, c}\n", "a: b\nc:\n"),
        ("a: >\n  b\n  c\n", "a: >\n    b c\n"),
        ("a: b\n  c\n\n  d\n", "a: b c\n\n  d\n"),
        ("\t\n: a\n", ": a\n"),
        ("a: \"b \\\n   c\"\n", "a: \"b c\"\n"),
        ("\t\\ \no\n", "\\\no\n"),
    ] {
        assert_eq!(units(before), units(after), "{before:?} {after:?}");
        assert!(units(after).is_some(), "{after:?}");
    }
}
