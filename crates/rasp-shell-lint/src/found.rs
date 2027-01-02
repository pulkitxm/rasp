use crate::rules::Rule;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Error,
    Warning,
    Info,
    Style,
}

impl Level {
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "error" => Some(Self::Error),
            "warning" => Some(Self::Warning),
            "info" => Some(Self::Info),
            "style" => Some(Self::Style),
            _ => None,
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Style => "style",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

impl Edit {
    #[must_use]
    pub fn insert(at: usize, text: &str) -> Self {
        Self::replace((at, at), text)
    }

    #[must_use]
    pub fn replace(span: (usize, usize), text: &str) -> Self {
        Self {
            start: span.0,
            end: span.1,
            text: text.to_owned(),
        }
    }

    #[must_use]
    pub fn around(span: (usize, usize), quote: &str) -> Vec<Self> {
        vec![Self::insert(span.0, quote), Self::insert(span.1, quote)]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub code: u16,
    pub level: Level,
    pub start: usize,
    pub end: usize,
    pub message: String,
    pub fix: Vec<Edit>,
}

#[derive(Debug)]
pub struct Found {
    rules: &'static [Rule],
    findings: Vec<Finding>,
}

impl Found {
    pub(crate) const fn new(rules: &'static [Rule]) -> Self {
        Self {
            rules,
            findings: Vec::new(),
        }
    }

    pub fn add(&mut self, code: u16, span: (usize, usize), message: impl Into<String>) {
        self.fixed(code, span, message, Vec::new());
    }

    pub fn fixed(
        &mut self,
        code: u16,
        span: (usize, usize),
        message: impl Into<String>,
        fix: Vec<Edit>,
    ) {
        let rule = self.rules.iter().find(|rule| rule.code == code);
        debug_assert!(rule.is_some(), "SC{code} is not listed for its check");
        self.findings.push(Finding {
            code,
            level: rule.map_or(Level::Warning, |rule| rule.level),
            start: span.0,
            end: span.1,
            message: message.into(),
            fix,
        });
    }

    pub fn at_level(
        &mut self,
        code: u16,
        level: Level,
        span: (usize, usize),
        message: impl Into<String>,
    ) {
        self.add(code, span, message);
        if let Some(finding) = self.findings.last_mut() {
            finding.level = level;
        }
    }

    pub(crate) fn into_findings(self) -> Vec<Finding> {
        self.findings
    }
}
