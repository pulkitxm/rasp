use oxc_formatter_yaml::yaml_parser::ast::{
    BlockScalar, Content, FlowSequenceEntry, MappingItem, Node, Root,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    OpenBrace,
    CloseBrace,
    OpenBracket,
    CloseBracket,
    Comma,
    Colon,
    Dash,
    Question,
    Plain,
    Quoted,
    BlockHeader,
    BlockText,
    Anchor,
    Tag,
    Alias,
    Comment,
    DocumentStart,
    DocumentEnd,
    Directive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Token {
    pub(super) kind: Kind,
    pub(super) start: usize,
    pub(super) end: usize,
}

pub(super) fn tokens(source: &str, root: &Root<'_>) -> Vec<Token> {
    let mut known = Known {
        source,
        tokens: Vec::new(),
    };
    for comment in &root.comments {
        known.add(Kind::Comment, comment.span.start, comment.span.end);
    }
    for document in &root.children {
        for directive in &document.head.directives {
            known.add(Kind::Directive, directive.span.start, directive.span.end);
        }
        if let Some(span) = document.directives_end_marker {
            known.add(Kind::DocumentStart, span.start, span.end);
        }
        if let Some(span) = document.document_end_marker {
            known.add(Kind::DocumentEnd, span.start, span.end);
        }
        known.below(document.body.content.as_deref());
    }
    let mut known = known.tokens;
    known.sort_by_key(|token| token.start);
    with_indicators(source, known)
}

fn with_indicators(source: &str, known: Vec<Token>) -> Vec<Token> {
    let mut all = Vec::with_capacity(known.len() * 2);
    let mut at = 0;
    for token in known {
        add_indicators(source, at, token.start, &mut all);
        at = at.max(token.end);
        all.push(token);
    }
    add_indicators(source, at, source.len(), &mut all);
    all
}

fn add_indicators(source: &str, start: usize, end: usize, all: &mut Vec<Token>) {
    let between = source.as_bytes().get(start..end).unwrap_or_default();
    for (offset, byte) in between.iter().enumerate() {
        let kind = match byte {
            b'{' => Kind::OpenBrace,
            b'}' => Kind::CloseBrace,
            b'[' => Kind::OpenBracket,
            b']' => Kind::CloseBracket,
            b',' => Kind::Comma,
            b':' => Kind::Colon,
            b'-' => Kind::Dash,
            b'?' => Kind::Question,
            _ => continue,
        };
        all.push(Token {
            kind,
            start: start + offset,
            end: start + offset + 1,
        });
    }
}

struct Known<'a> {
    source: &'a str,
    tokens: Vec<Token>,
}

impl Known<'_> {
    fn add(&mut self, kind: Kind, start: u32, end: u32) {
        if end > start {
            self.tokens.push(Token {
                kind,
                start: start as usize,
                end: end as usize,
            });
        }
    }

    fn below(&mut self, node: Option<&Node<'_>>) {
        let Some(node) = node else {
            return;
        };
        if let Some(anchor) = node.props.anchor {
            self.add(Kind::Anchor, anchor.span.start, anchor.span.end);
        }
        if let Some(tag) = node.props.tag {
            self.add(Kind::Tag, tag.span.start, tag.span.end);
        }
        let span = node.content.span();
        match &node.content {
            Content::Plain(_) => self.add(Kind::Plain, span.start, span.end),
            Content::QuoteSingle(_) | Content::QuoteDouble(_) => {
                self.add(Kind::Quoted, span.start, span.end);
            }
            Content::BlockLiteral(block) | Content::BlockFolded(block) => self.block(block),
            Content::Alias(_) => self.add(Kind::Alias, span.start, span.end),
            Content::Mapping(mapping) => self.items(&mapping.children),
            Content::FlowMapping(mapping) => self.items(&mapping.children),
            Content::Sequence(list) => {
                for item in &list.children {
                    self.below(item.content.as_deref());
                }
            }
            Content::FlowSequence(list) => {
                for entry in &list.children {
                    match entry {
                        FlowSequenceEntry::Item(node) => self.below(Some(node)),
                        FlowSequenceEntry::Pair(item) => self.items(std::slice::from_ref(item)),
                    }
                }
            }
        }
    }

    fn items(&mut self, items: &[MappingItem<'_>]) {
        for item in items {
            self.below(item.key_content());
            self.below(item.value_content());
        }
    }

    fn block(&mut self, block: &BlockScalar) {
        let start = block.span.start;
        let header = self
            .source
            .get(start as usize..block.content_start as usize)
            .unwrap_or_default();
        let length = header
            .find(char::is_whitespace)
            .unwrap_or(header.len());
        let end = block.span.start as usize + length;
        self.tokens.push(Token {
            kind: Kind::BlockHeader,
            start: start as usize,
            end,
        });
        self.add(Kind::BlockText, block.content_start, block.span.end);
    }
}
