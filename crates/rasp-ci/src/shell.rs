use crate::Severity;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dialect {
    Sh,
    Bash,
    Dash,
    Ksh,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Script {
    pub text: String,
    pub dialect: Option<Dialect>,
    pub excluded: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub code: u32,
    pub severity: Severity,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

pub trait ShellLinter: Sync {
    fn lint(&self, scripts: &[Script]) -> Result<Vec<Vec<Issue>>, String>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NoShellLinter;

impl ShellLinter for NoShellLinter {
    fn lint(&self, scripts: &[Script]) -> Result<Vec<Vec<Issue>>, String> {
        Ok(vec![Vec::new(); scripts.len()])
    }
}
