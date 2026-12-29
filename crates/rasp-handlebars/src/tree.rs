use crate::front_matter::FrontMatter;
use crate::syntax::{Call, Mustache, Strip};

#[derive(Debug)]
pub(crate) struct Node<'a> {
    pub(crate) kind: NodeKind<'a>,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

#[derive(Debug)]
pub(crate) enum NodeKind<'a> {
    FrontMatter(FrontMatter<'a>),
    Doctype(&'a str),
    Text(&'a str),
    Comment(&'a str),
    MustacheComment(MustacheComment<'a>),
    Mustache(Mustache<'a>),
    Block(Box<BlockNode<'a>>),
    Element(Box<Element<'a>>),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct MustacheComment<'a> {
    pub(crate) value: &'a str,
    pub(crate) strip: Strip,
}

#[derive(Debug)]
pub(crate) struct BlockNode<'a> {
    pub(crate) call: Call<'a>,
    pub(crate) block_params: Vec<&'a str>,
    pub(crate) program: Vec<Node<'a>>,
    pub(crate) inverse: Option<Vec<Node<'a>>>,
    pub(crate) open_strip: Strip,
    pub(crate) inverse_strip: Strip,
    pub(crate) close_strip: Strip,
}

#[derive(Debug, Default)]
pub(crate) struct Element<'a> {
    pub(crate) tag: String,
    pub(crate) self_closing: bool,
    pub(crate) attributes: Vec<Attribute<'a>>,
    pub(crate) modifiers: Vec<(usize, Call<'a>)>,
    pub(crate) comments: Vec<(usize, MustacheComment<'a>)>,
    pub(crate) block_params: Vec<String>,
    pub(crate) children: Vec<Node<'a>>,
}

#[derive(Debug)]
pub(crate) struct Attribute<'a> {
    pub(crate) name: String,
    pub(crate) value: Value<'a>,
    pub(crate) start: usize,
}

#[derive(Debug)]
pub(crate) enum Value<'a> {
    None,
    Text(String),
    Mustache(Mustache<'a>),
    Concat(Vec<Part<'a>>),
}

#[derive(Debug)]
pub(crate) enum Part<'a> {
    Text(String),
    Mustache(Mustache<'a>),
}

const VOID_TAGS: [&str; 16] = [
    "area", "base", "br", "col", "command", "embed", "hr", "img", "input", "keygen", "link",
    "meta", "param", "source", "track", "wbr",
];

pub(crate) fn is_void_tag(tag: &str) -> bool {
    VOID_TAGS.contains(&tag)
}

pub(crate) fn starts_upper(tag: &str) -> bool {
    tag.chars()
        .next()
        .is_some_and(|c| c.len_utf16() == 2 || c.to_uppercase().eq(std::iter::once(c)))
}

impl Node<'_> {
    pub(crate) fn is_blank(&self) -> bool {
        matches!(self.kind, NodeKind::Text(text) if crate::text::is_blank(text))
    }
}

impl<'a> Element<'a> {
    pub(crate) fn is_component(&self) -> bool {
        !self.tag.starts_with(':') && (starts_upper(&self.tag) || self.tag.contains('.'))
    }

    pub(crate) fn has_no_end_tag(&self) -> bool {
        self.self_closing
            || is_void_tag(&self.tag.to_lowercase()) && !starts_upper(&self.tag)
            || self.is_component() && self.children.iter().all(Node::is_blank)
    }

    pub(crate) fn plain_code(&self) -> Option<&'a str> {
        match self.children.as_slice() {
            [
                Node {
                    kind: NodeKind::Text(text),
                    ..
                },
            ] if self.holds_code() => Some(text),
            _ => None,
        }
    }

    pub(crate) fn holds_code(&self) -> bool {
        matches!(self.tag.as_str(), "style" | "script")
    }

    pub(crate) fn attribute(&self, name: &str) -> Option<&Value<'a>> {
        let mut attributes = self.attributes.iter();
        attributes
            .find(|attribute| attribute.name == name)
            .map(|attribute| &attribute.value)
    }
}

impl Value<'_> {
    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Self::None => Some(""),
            Self::Text(text) => Some(text),
            _ => None,
        }
    }
}
