pub(crate) mod availability;
mod json;
pub(crate) mod lexer;
pub(crate) mod parser;
pub(crate) mod sema;
pub(crate) mod types;
mod untrusted;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExprError {
    pub(crate) message: String,
    pub(crate) line: usize,
    pub(crate) column: usize,
}
