use crate::pos::Pos;

pub(crate) type Res<T> = Result<T, ParseError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cause {
    Syntax,
    Dialect,
    Depth,
}

#[derive(Debug)]
pub struct ParseError(Box<Report>);

#[derive(Debug)]
struct Report {
    pos: Pos,
    text: String,
    cause: Cause,
}

impl ParseError {
    fn because(cause: Cause, pos: Pos, text: String) -> Self {
        Self(Box::new(Report { pos, text, cause }))
    }

    pub(crate) fn new(pos: Pos, text: String) -> Self {
        Self::because(Cause::Syntax, pos, text)
    }

    pub(crate) fn other_dialect(pos: Pos, text: String) -> Self {
        Self::because(Cause::Dialect, pos, text)
    }

    pub(crate) fn too_deep(pos: Pos, text: String) -> Self {
        Self::because(Cause::Depth, pos, text)
    }

    #[must_use]
    pub fn pos(&self) -> Pos {
        self.0.pos
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.0.text
    }

    #[must_use]
    pub fn is_other_dialect(&self) -> bool {
        self.0.cause == Cause::Dialect
    }

    #[must_use]
    pub fn is_too_deep(&self) -> bool {
        self.0.cause == Cause::Depth
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.0.pos, self.0.text)
    }
}

impl std::error::Error for ParseError {}

pub(crate) fn quoted(text: &str) -> String {
    let raw = text
        .chars()
        .all(|c| c == '\t' || !(c == '`' || c == '\u{feff}' || c.is_control()));
    if raw {
        return format!("`{text}`");
    }
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}
