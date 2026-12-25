use super::ast::Pos;
use super::budget::Budget;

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
    budget: Budget,
    pub(crate) items: Vec<Report>,
}

impl Reports {
    pub(crate) fn new(rule: &'static str, budget: &Budget) -> Self {
        Self {
            rule,
            budget: budget.clone(),
            items: Vec::new(),
        }
    }

    pub(crate) fn add(&mut self, pos: Pos, message: impl Into<String>) {
        let message = message.into();
        if self.budget.spend(message.len()) {
            self.items.push(Report {
                line: pos.line,
                column: pos.col,
                message,
                rule: self.rule,
            });
        }
    }
}
