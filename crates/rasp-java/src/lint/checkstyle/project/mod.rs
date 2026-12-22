mod modules;
mod options;
mod pattern;
mod source;
mod xml;

use super::super::File;
use crate::token::SyntaxError;
use modules::GROUPS;
use options::Options;
use source::{Found, Source};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Module {
    pub name: String,
    pub properties: Vec<(String, String)>,
    pub messages: Vec<String>,
    pub children: Vec<Module>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reported {
    pub rule: String,
    pub severity: Severity,
    pub line: u32,
    pub column: Option<u32>,
    pub message: String,
}

type Check = Box<dyn Fn(&Source<'_, '_>, &mut Found<'_>) + Send + Sync>;
type Build = fn(&mut Options<'_>) -> Check;

struct Rule {
    name: String,
    severity: Severity,
    message: Option<String>,
    is_tree: bool,
    reads_text: bool,
    check: Check,
}

pub struct Config {
    rules: Vec<Rule>,
    tab_width: usize,
}

struct Shared<'m> {
    severity: Option<&'m str>,
    tab_width: usize,
    reads_java: bool,
    is_tree: bool,
}

pub fn short_name(name: &str) -> &str {
    let name = match name.strip_prefix("com.puppycrawl.tools.checkstyle.") {
        Some(inner) => inner.rsplit('.').next().unwrap_or(inner),
        None => name,
    };
    name.strip_suffix("Check").unwrap_or(name)
}

fn builder(name: &str) -> Option<Build> {
    let known = GROUPS.iter().copied().flatten();
    known
        .copied()
        .find(|(known, _)| *known == short_name(name))
        .map(|(_, build)| build)
}

impl Config {
    pub fn new(root: &Module) -> Result<Self, Vec<String>> {
        let mut config = Self {
            rules: Vec::new(),
            tab_width: 8,
        };
        let mut missing = Vec::new();
        let shared = Shared {
            severity: None,
            tab_width: 8,
            reads_java: true,
            is_tree: false,
        };
        if short_name(&root.name) != "Checker" {
            return Err(vec![root.name.clone()]);
        }
        config.group(root, &shared, &mut missing);
        if missing.is_empty() {
            Ok(config)
        } else {
            missing.sort();
            missing.dedup();
            Err(missing)
        }
    }

    fn group<'m>(&mut self, group: &'m Module, outer: &Shared<'m>, missing: &mut Vec<String>) {
        let mut shared = Shared {
            is_tree: short_name(&group.name) == "TreeWalker",
            ..*outer
        };
        for (name, value) in &group.properties {
            if value.contains("${") {
                missing.push(format!("{}.{name}", short_name(&group.name)));
            }
            match name.as_str() {
                "severity" => shared.severity = Some(value),
                "fileExtensions" => shared.reads_java &= has_java(value),
                "tabWidth" if value.trim().parse::<usize>().is_ok_and(|width| width > 0) => {
                    shared.tab_width = value.trim().parse().unwrap_or(8);
                }
                "charset" if value.eq_ignore_ascii_case("utf-8") => {}
                "localeLanguage" | "localeCountry" | "cacheFile" | "haltOnException" => {}
                _ => missing.push(format!("{}.{name}", short_name(&group.name))),
            }
        }
        if shared.is_tree && shared.tab_width != self.tab_width && !self.rules.is_empty() {
            missing.push("TreeWalker.tabWidth".to_owned());
        }
        self.tab_width = shared.tab_width;
        for module in &group.children {
            if !shared.is_tree && short_name(&module.name) == "TreeWalker" {
                self.group(module, &shared, missing);
            } else {
                self.module(module, &shared, missing);
            }
        }
    }

    fn module(&mut self, module: &Module, shared: &Shared<'_>, missing: &mut Vec<String>) {
        let name = short_name(&module.name);
        let Some(build) = builder(&module.name).filter(|_| module.children.is_empty()) else {
            missing.push(name.to_owned());
            return;
        };
        let mut options = Options::new(&module.properties);
        let id = options.given("id").unwrap_or(name).to_owned();
        let severity = options
            .given("severity")
            .or(shared.severity)
            .unwrap_or("error");
        let severity = match severity.trim().to_ascii_lowercase().as_str() {
            "ignore" => None,
            "info" => Some(Severity::Info),
            "warning" => Some(Severity::Warning),
            "error" => Some(Severity::Error),
            _ => {
                missing.push(format!("{name}.severity"));
                None
            }
        };
        let reads_java = options.given("fileExtensions").is_none_or(has_java);
        let check = build(&mut options);
        let unknown = options.unknown();
        missing.extend(
            unknown
                .into_iter()
                .map(|property| format!("{name}.{property}")),
        );
        if let Some(severity) = severity
            && reads_java
            && shared.reads_java
        {
            let message = match module.messages.as_slice() {
                [message] if !message.contains('{') => Some(message.clone()),
                _ => None,
            };
            self.rules.push(Rule {
                name: id,
                severity,
                message,
                is_tree: shared.is_tree,
                reads_text: matches!(name, "Regexp" | "RegexpSinglelineJava"),
                check,
            });
        }
    }

    pub fn check(&self, path: &str, text: &str) -> Result<Vec<Reported>, SyntaxError> {
        let mut file = File::new(path, text)?;
        file.tab_width = self.tab_width;
        let has_code = file.next(0).is_some();
        let source = Source::new(&file);
        let mut all = Vec::new();
        let rules = self.rules.iter();
        for rule in rules.filter(|rule| has_code || !rule.is_tree || rule.reads_text) {
            let mut found = Found::new(&file);
            (rule.check)(&source, &mut found);
            all.extend(found.into_findings().into_iter().map(|finding| Reported {
                rule: rule.name.clone(),
                severity: rule.severity,
                line: finding.line,
                column: finding.column,
                message: rule.message.clone().unwrap_or(finding.message),
            }));
        }
        all.sort_by(|a, b| (a.line, a.column, &a.rule).cmp(&(b.line, b.column, &b.rule)));
        all.dedup();
        Ok(all)
    }
}

fn has_java(extensions: &str) -> bool {
    let words = extensions.split(',').map(str::trim);
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.is_empty()
        || words
            .iter()
            .any(|word| word.trim_start_matches('.') == "java")
}
