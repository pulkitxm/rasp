use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use ruff_db::diagnostic::SecondaryCode;
pub use ruff_linter::registry::Rule;
use ruff_linter::settings::LinterSettings;
use ruff_source_file::SourceFile;
use strum::IntoEnumIterator as _;

use crate::diagnostics::Diagnostics;
use crate::findings::Packed;

#[derive(Debug, Clone, Default)]
pub struct Chosen {
    on: Vec<Rule>,
    off: Vec<Rule>,
    pub(crate) key: u64,
}

impl Chosen {
    pub fn new(on: Vec<Rule>, off: Vec<Rule>) -> Self {
        let mut hasher = DefaultHasher::new();
        for rules in [&on, &off] {
            let names: Vec<&str> = rules.iter().map(|rule| rule.name().as_str()).collect();
            names.hash(&mut hasher);
        }
        Self {
            on,
            off,
            key: hasher.finish(),
        }
    }

    pub(crate) fn applied(&self, settings: &LinterSettings) -> LinterSettings {
        let mut settings = settings.clone();
        for rule in &self.on {
            if !settings.rules.enabled(*rule) {
                settings.rules.enable(*rule, true);
            }
        }
        for rule in &self.off {
            settings.rules.disable(*rule);
        }
        settings
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Levels {
    pub rules: fn(&Path) -> Option<Arc<Chosen>>,
    pub is_warning: fn(&Path, &str) -> bool,
}

static LEVELS: OnceLock<Levels> = OnceLock::new();

pub fn choose_rules_with(levels: Levels) {
    _ = LEVELS.set(levels);
}

pub(crate) fn of(path: &Path) -> Option<Arc<Chosen>> {
    (LEVELS.get()?.rules)(path)
}

fn is_warning(path: Option<&str>, code: Option<&str>) -> bool {
    LEVELS
        .get()
        .zip(path.zip(code))
        .is_some_and(|(levels, (path, code))| (levels.is_warning)(Path::new(path), code))
}

pub(crate) fn only_warnings(found: &Diagnostics) -> bool {
    LEVELS.get().is_some()
        && found.inner.iter().all(|diagnostic| {
            let span = diagnostic.primary_span();
            let file = span.as_ref().and_then(|span| span.as_ruff_file());
            let code = diagnostic.secondary_code().map(SecondaryCode::as_str);
            is_warning(file.map(SourceFile::name), code.or(Some(diagnostic.name())))
        })
        && found
            .recalled
            .iter()
            .flat_map(Packed::findings)
            .all(|finding| is_warning(finding.path, finding.code))
}

fn id(rule: Rule) -> String {
    rule.noqa_code()
        .map_or_else(|| rule.name().to_string(), |code| code.to_string())
}

pub fn rule(given: &str) -> Option<Rule> {
    Rule::from_code(given)
        .ok()
        .or_else(|| Rule::iter().find(|rule| id(*rule) == given))
        .filter(|rule| !rule.is_removed())
}

pub fn ids() -> Vec<String> {
    Rule::iter()
        .filter(|rule| !rule.is_removed())
        .map(id)
        .collect()
}
