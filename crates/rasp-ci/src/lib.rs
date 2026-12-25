pub mod actions;
pub mod docker;
pub mod shell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warning,
    Info,
    Style,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub rule: String,
    pub severity: Severity,
    pub line: usize,
    pub column: usize,
    pub end_column: usize,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unchecked {
    Commands { runs: usize, line: usize },
    Scripts { runs: usize, line: usize },
    Workflow,
    Nesting,
}

#[derive(Debug, Clone, Default)]
pub struct Checked {
    pub findings: Vec<Finding>,
    pub unchecked: Vec<Unchecked>,
}

impl std::fmt::Display for Unchecked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Commands { runs, line } => write!(
                f,
                "the commands of {runs} RUN take too much work to read, the first at line {line}"
            ),
            Self::Scripts { runs, line } => write!(
                f,
                "its RUN instructions and variables are too many, so the scripts of {runs} RUN were not checked, the first at line {line}"
            ),
            Self::Workflow => f.write_str(
                "it is too large to check completely, because its aliases, lists and expressions expand to more work than one file may take",
            ),
            Self::Nesting => f.write_str(
                "its YAML, an expression or a JSON text is nested too deeply to be checked",
            ),
        }
    }
}
