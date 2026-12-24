pub const NO_OFFSET: usize = usize::MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub line: usize,
    pub column: usize,
    pub offset: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub start: Point,
    pub end: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReferenceKind {
    Shortcut,
    Collapsed,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordKind {
    NonCjk,
    CjLetter,
    KLetter,
    CjkPunctuation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Root,
    Paragraph,
    Heading(usize),
    ThematicBreak,
    Blockquote,
    List { ordered: bool, start: u64, aligned: bool, indented_code: bool },
    ListItem { spread: bool, checked: Option<bool> },
    Code { lang: Option<String>, meta: Option<String>, value: String, indented: bool },
    Html(String),
    Jsx(String),
    Import(String),
    Export(String),
    FrontMatter,
    Math(String),
    Definition { label: String, url: String, title: Option<String> },
    FootnoteDefinition(String),
    Table(Vec<Option<Align>>),
    TableRow,
    TableCell,
    Text { value: String, mergeable: bool },
    Break,
    EsComment(String),
    Expression(String),
    Liquid(String),
    WikiLink(String),
    Link { url: String, title: Option<String> },
    Image { alt: String, raw_alt: String, url: String, title: Option<String> },
    LinkReference { label: String, kind: ReferenceKind },
    ImageReference { label: String, alt: String, raw_alt: String, kind: ReferenceKind },
    FootnoteReference(String),
    Strong,
    Emphasis,
    Delete,
    InlineCode(String),
    InlineMath(String),
    Sentence { spaced_cjk: bool },
    Word { value: String, kind: WordKind, leading_punctuation: bool, trailing_punctuation: bool },
    Whitespace(&'static str),
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub position: Position,
    pub children: Vec<Node>,
}

impl Node {
    pub fn new(kind: Kind, position: Position) -> Self {
        Self { kind, position, children: Vec::new() }
    }

    pub fn with(kind: Kind, position: Position, children: Vec<Self>) -> Self {
        Self { kind, position, children }
    }

    pub fn is_list(&self) -> bool {
        matches!(self.kind, Kind::List { .. })
    }

    pub fn is_indented_code(&self) -> bool {
        matches!(self.kind, Kind::Code { indented: true, .. })
    }
}
