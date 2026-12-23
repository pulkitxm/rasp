mod classes;
mod filters;
mod known;
mod modules;
mod options;
mod pattern;
mod source;
mod sun;
mod suppressions;
mod xml;
mod xpath;

use super::super::File;
use crate::token::SyntaxError;
pub use filters::Files;
use filters::{Active, Filter, Subject};
pub use known::Known;
use modules::{GROUPS, Reader};
pub use options::Options;
pub use pattern::Pattern;
use source::{Found, Source};
use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;
pub use suppressions::Suppressions;
pub use xml::expanded;
pub(in crate::lint) use xpath::{Word, regular, words};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Module {
    pub name: String,
    pub properties: Vec<(String, String)>,
    pub messages: Vec<String>,
    pub children: Vec<Self>,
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
    class: String,
    id: Option<String>,
    severity: Severity,
    message: Option<String>,
    quoted: Option<String>,
    is_tree: bool,
    tab_width: usize,
    reads_text: bool,
    check: Check,
}

impl Rule {
    fn subject(&self) -> Subject<'_> {
        Subject {
            class: &self.class,
            id: self.id.as_deref(),
            severity: self.severity,
            is_tree: self.is_tree,
        }
    }
}

pub struct Config {
    rules: Vec<Rule>,
    filters: Vec<Filter>,
    readers: Vec<Reader>,
    trees: usize,
    has_comments: bool,
    is_latin: bool,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Config").finish_non_exhaustive()
    }
}

struct Shared<'m> {
    files: Files<'m>,
    severity: Option<&'m str>,
    tab_width: usize,
    reads_java: bool,
    is_tree: bool,
}

#[must_use]
pub fn short_name(name: &str) -> &str {
    let name = name
        .strip_prefix("com.puppycrawl.tools.checkstyle.")
        .map_or(name, |inner| inner.rsplit('.').next().unwrap_or(inner));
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
    #[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
    pub fn new(root: &Module) -> Result<Self, Vec<String>> {
        Self::with_files(root, &|_| None)
    }

    #[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
    pub fn with_files(root: &Module, files: Files<'_>) -> Result<Self, Vec<String>> {
        let mut config = Self {
            rules: Vec::new(),
            filters: Vec::new(),
            readers: Vec::new(),
            trees: 0,
            has_comments: false,
            is_latin: false,
        };
        let mut missing = Vec::new();
        let shared = Shared {
            files,
            severity: None,
            tab_width: 8,
            reads_java: true,
            is_tree: false,
        };
        if short_name(&root.name) != "Checker" {
            return Err(vec![root.name.clone()]);
        }
        config.group(root, &shared, &mut missing);
        if !config.has_clear_filters() {
            missing.push("SuppressionXpathSingleFilter.message".to_owned());
        }
        if config.trees > 1 && config.filters.iter().any(Filter::is_for_tree) {
            missing.push("TreeWalker".to_owned());
        }
        if missing.is_empty() {
            Ok(config)
        } else {
            missing.sort();
            missing.dedup();
            Err(missing)
        }
    }

    fn has_clear_filters(&self) -> bool {
        self.rules.iter().all(|rule| {
            let subject = rule.subject();
            let mut filters = self.filters.iter();
            filters.all(|filter| filter.is_clear_for(&subject, rule.quoted.as_deref()))
        })
    }

    fn group<'m>(&mut self, group: &'m Module, outer: &Shared<'m>, missing: &mut Vec<String>) {
        let mut shared = Shared {
            is_tree: short_name(&group.name) == "TreeWalker",
            ..*outer
        };
        self.trees += usize::from(shared.is_tree);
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
                "charset" if value.eq_ignore_ascii_case("iso-8859-1") => self.is_latin = true,
                "localeLanguage" | "localeCountry" | "cacheFile" | "haltOnException" => {}
                _ => missing.push(format!("{}.{name}", short_name(&group.name))),
            }
        }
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
        if let Some(is_allowed) = filters::is_allowed(name, shared.is_tree) {
            let mut options = Options::with_files(&module.properties, shared.files);
            let filter = filters::build(name, &mut options, shared.severity, shared.files);
            self.filters.push(filter);
            let unknown = options.unknown().into_iter();
            missing.extend(unknown.map(|property| format!("{name}.{property}")));
            if !is_allowed || !module.children.is_empty() {
                missing.push(name.to_owned());
            }
            return;
        }
        let is_placed = module.children.is_empty() && classes::is_in_place(name, shared.is_tree);
        let Some(build) = builder(&module.name).filter(|_| is_placed) else {
            missing.push(name.to_owned());
            return;
        };
        self.has_comments |= classes::reads_comments(name, &module.properties);
        let mut options = Options::with_files(&module.properties, shared.files);
        let id = options.given("id").map(str::to_owned);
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
        let formats = module.properties.iter().rev();
        let mut formats = formats.filter(|(name, _)| name.trim() == "format");
        let format = formats.next().map(|(_, format)| format.as_str());
        let quoted = filters::quotes_name(name, format, &module.messages);
        let check = build(&mut options);
        self.readers.extend(options.reader());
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
                name: id.clone().unwrap_or_else(|| name.to_owned()),
                class: classes::class_name(name),
                id,
                severity,
                message,
                quoted,
                is_tree: shared.is_tree,
                tab_width: shared.tab_width,
                reads_text: matches!(name, "NoCodeInFile" | "Regexp" | "RegexpSinglelineJava"),
                check,
            });
        }
    }

    pub fn firsts<'p>(&self, paths: impl IntoIterator<Item = &'p str>) -> Vec<bool> {
        let mut folders = HashSet::new();
        let mut is_first = |path: &'p str| {
            let is_module = path.rsplit(['/', '\\']).next() == Some("module-info.java");
            let is_read = !is_module && !self.filters.iter().any(|filter| filter.excludes(path));
            is_read && folders.insert(Path::new(path).parent())
        };
        paths.into_iter().map(&mut is_first).collect()
    }

    pub fn text<'b>(&self, bytes: &'b [u8]) -> Cow<'b, str> {
        if self.is_latin && !bytes.is_ascii() {
            Cow::Owned(bytes.iter().copied().map(char::from).collect())
        } else {
            String::from_utf8_lossy(bytes)
        }
    }

    #[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
    pub fn check(&self, path: &str, text: &str) -> Result<Vec<Reported>, SyntaxError> {
        self.check_file(path, text, false)
    }

    #[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
    pub fn check_first(&self, path: &str, text: &str) -> Result<Vec<Reported>, SyntaxError> {
        self.check_file(path, text, true)
    }

    fn check_file(
        &self,
        path: &str,
        text: &str,
        is_first: bool,
    ) -> Result<Vec<Reported>, SyntaxError> {
        if self.filters.iter().any(|filter| filter.excludes(path)) {
            return Ok(Vec::new());
        }
        let mut widths: Vec<usize> = self.rules.iter().map(|rule| rule.tab_width).collect();
        widths.sort_unstable();
        widths.dedup();
        let mut all = Vec::new();
        for width in widths {
            let mut file = File::new(path, text)?;
            file.tab_width = width;
            self.run(&file, is_first, &mut all)?;
        }
        all.sort_by(|a, b| (a.line, a.column, &a.rule).cmp(&(b.line, b.column, &b.rule)));
        all.dedup();
        Ok(all)
    }

    fn run<'f>(
        &'f self,
        file: &'f File<'f>,
        is_first: bool,
        all: &mut Vec<Reported>,
    ) -> Result<(), SyntaxError> {
        let has_code = file.next(0).is_some();
        let mut source = Source::new(file, &self.readers, self.has_comments);
        source.is_first = is_first;
        let filters = Active::new(&self.filters, &source)?;
        let rules = self.rules.iter();
        let rules = rules.filter(|rule| rule.tab_width == file.tab_width);
        for rule in rules.filter(|rule| has_code || !rule.is_tree || rule.reads_text) {
            let subject = rule.subject();
            let hidden = filters.hidden(&subject);
            if hidden.everything {
                continue;
            }
            let mut found = Found::new(file);
            (rule.check)(&source, &mut found);
            for finding in found.into_findings()? {
                if hidden.has(&finding, &subject, &source)? {
                    continue;
                }
                all.push(Reported {
                    rule: rule.name.clone(),
                    severity: rule.severity,
                    line: finding.line,
                    column: finding.column,
                    message: rule.message.clone().unwrap_or(finding.message),
                });
            }
        }
        Ok(())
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
