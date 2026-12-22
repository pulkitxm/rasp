use super::ast::Pos;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) message: String,
    pub(crate) rule: &'static str,
}

#[derive(Debug)]
pub(crate) struct Reports {
    rule: &'static str,
    pub(crate) items: Vec<Report>,
}

impl Reports {
    pub(crate) const fn new(rule: &'static str) -> Self {
        Self {
            rule,
            items: Vec::new(),
        }
    }

    pub(crate) fn add(&mut self, pos: Pos, message: impl Into<String>) {
        self.items.push(Report {
            line: pos.line,
            column: pos.col,
            message: message.into(),
            rule: self.rule,
        });
    }
}
