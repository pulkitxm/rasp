use crate::pos::Pos;

pub(crate) type Res<T> = Result<T, ParseError>;

#[derive(Debug)]
pub(crate) struct ParseError(Box<Report>);

#[derive(Debug)]
struct Report {
    pos: Pos,
    text: String,
    too_deep: bool,
}

impl ParseError {
    pub(crate) fn new(pos: Pos, text: String) -> Self {
        Self(Box::new(Report {
            pos,
            text,
            too_deep: false,
        }))
    }

    pub(crate) fn too_deep(pos: Pos, text: String) -> Self {
        Self(Box::new(Report {
            pos,
            text,
            too_deep: true,
        }))
    }

    pub(crate) fn is_too_deep(&self) -> bool {
        self.0.too_deep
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
