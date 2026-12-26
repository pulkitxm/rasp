use std::fmt;

pub mod buf;
#[cfg(test)]
#[path = "../../../tests/support/growth.rs"]
mod growth;
pub mod hcl;
pub mod limit;
pub mod proto;
pub mod text;
pub mod tflint;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for Error {}
