use std::sync::Arc;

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
    pub text: Arc<str>,
    pub dialect: Option<Dialect>,
    pub excluded: &'static [u32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub code: u32,
    pub severity: Severity,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PythonScript {
    pub text: Arc<str>,
    pub masks: Arc<[String]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonIssue {
    pub code: String,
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
