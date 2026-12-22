pub mod checkstyle;
mod file;
pub mod pmd;

pub use file::File;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub line: u32,
    pub column: Option<u32>,
    pub rule: &'static str,
    pub message: String,
}
