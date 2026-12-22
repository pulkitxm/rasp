use super::config::Indent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndentingBehavior {
    None,
    FirstLine,
    AllLines,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verbatim {
    pub indenting_behavior: IndentingBehavior,
    pub lines: Vec<String>,
    pub leading_whitespace_counts: Vec<usize>,
}

impl Verbatim {
    pub fn new(_text: &str, _indenting_behavior: IndentingBehavior) -> Self {
        todo!()
    }

    pub fn print(&self, _indent: &[Indent]) -> String {
        todo!()
    }
}
