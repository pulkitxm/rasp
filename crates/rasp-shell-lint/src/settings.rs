use std::path::{Path, PathBuf};

use crate::dialect::Dialect;
use crate::directive::{self, Setting, contains};
use crate::found::Level;
use crate::rules::Rule;

#[derive(Debug, Clone)]
pub struct Settings {
    pub dialect: Option<Dialect>,
    pub disabled: Vec<(u16, u16)>,
    pub included: Vec<(u16, u16)>,
    pub enabled: Vec<String>,
    pub severity: Level,
    pub source_paths: Vec<String>,
    pub external_sources: bool,
    pub extended_analysis: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dialect: None,
            disabled: Vec::new(),
            included: Vec::new(),
            enabled: Vec::new(),
            severity: Level::Style,
            source_paths: Vec::new(),
            external_sources: false,
            extended_analysis: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub code: u16,
    pub level: Level,
    pub start: usize,
    pub message: String,
}

impl Settings {
    pub fn apply(&mut self, setting: &Setting) {
        match setting {
            Setting::Disable(ranges) => self.disabled.extend(ranges),
            Setting::Enable(names) => self.enabled.extend_from_slice(names),
            Setting::Shell(name) => self.dialect = Dialect::from_name(name).or(self.dialect),
            Setting::SourcePath(path) => self.source_paths.push(path.clone()),
            Setting::ExternalSources(on) => self.external_sources = *on,
            Setting::ExtendedAnalysis(on) => self.extended_analysis = *on,
            Setting::Source(_) | Setting::NoSwitch(_) | Setting::Unknown(_) => {}
        }
    }

    pub fn read_rc(&mut self, text: &str) -> Vec<Problem> {
        let mut found = Vec::new();
        let mut start = 0;
        for line in text.split_inclusive('\n') {
            let (settings, wrong) = directive::settings(line, start);
            let no_switch = settings.iter().find_map(|(at, setting)| match setting {
                Setting::NoSwitch(key) => {
                    Some((at + key.len() + 1, format!("{key} is either true or false")))
                }
                _ => None,
            });
            if let Some((at, reason)) = no_switch.or(wrong) {
                return vec![Problem {
                    code: 1134,
                    level: Level::Error,
                    start: at,
                    message: format!("this file is not used, because {reason}"),
                }];
            }
            found.extend(settings);
            start += line.len();
        }
        let mut problems = Vec::new();
        for (at, setting) in &found {
            if let Setting::Unknown(key) = setting {
                problems.push(Problem {
                    code: 1107,
                    level: Level::Warning,
                    start: *at,
                    message: format!("{key} is not a setting and has no effect"),
                });
            }
            self.apply(setting);
        }
        problems
    }

    #[must_use]
    pub fn reports(&self, code: u16) -> bool {
        if self.included.is_empty() {
            !contains(&self.disabled, code)
        } else {
            contains(&self.included, code)
        }
    }

    #[must_use]
    pub fn enables(&self, rule: &Rule) -> bool {
        rule.optional.is_none() || self.enabled.iter().any(|name| rule.is_named(name))
    }
}

#[must_use]
pub fn find_rc(folder: &Path, home: Option<&Path>, config: Option<&Path>) -> Option<PathBuf> {
    let beside = folder.ancestors().flat_map(|folder| {
        [".shellcheckrc", "shellcheckrc"]
            .into_iter()
            .map(|name| folder.join(name))
    });
    let personal = home.map(|home| home.join(".shellcheckrc"));
    let shared = config.map(|config| config.join("shellcheckrc"));
    beside
        .chain(personal)
        .chain(shared)
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn a_settings_file_is_used_as_a_whole_or_not_at_all() {
        let mut settings = Settings::default();
        let problems =
            settings.read_rc("# all\n\ndisable=SC2086,SC2034 # why\nfoo=1\nenable=all\n");
        assert!(!settings.reports(2034));
        assert!(settings.reports(2035));
        assert_eq!(settings.enabled, ["all"]);
        assert_eq!((problems[0].code, problems[0].start), (1107, 35));

        let mut settings = Settings::default();
        let problems = settings.read_rc("disable=SC2086\ndisable=foo\n");
        assert_eq!((problems[0].code, problems[0].start), (1134, 23));
        assert!(settings.reports(2086));

        let problems = settings.read_rc("external-sources=x\n");
        assert_eq!((problems[0].code, problems[0].start), (1134, 17));
    }
}
