use crate::dialect::Dialect;
use crate::directive::{self, Setting, contains};
use crate::found::Level;
use crate::rules::Rule;

#[derive(Debug, Clone)]
pub struct Settings {
    pub dialect: Option<Dialect>,
    pub usual_dialect: Option<Dialect>,
    pub disabled: Vec<(u16, u16)>,
    pub included: Vec<(u16, u16)>,
    pub enabled: Vec<String>,
    pub severity: Level,
    pub source_paths: Vec<String>,
    pub external_sources: bool,
    pub extended_analysis: bool,
    pub most_steps: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dialect: None,
            usual_dialect: None,
            disabled: Vec::new(),
            included: Vec::new(),
            enabled: Vec::new(),
            severity: Level::Style,
            source_paths: Vec::new(),
            external_sources: false,
            extended_analysis: true,
            most_steps: 30_000_000,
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

impl Problem {
    #[must_use]
    pub fn fatal(start: usize, reason: &str) -> Self {
        Self {
            code: 1134,
            level: Level::Error,
            start,
            message: format!("this file is not used, because {reason}"),
        }
    }

    #[must_use]
    pub fn unknown(key: &str, start: usize) -> Self {
        Self {
            code: 1107,
            level: Level::Warning,
            start,
            message: format!("{key} is not a setting and has no effect"),
        }
    }

    #[must_use]
    pub fn is_fatal(&self) -> bool {
        self.level == Level::Error
    }
}

impl Settings {
    pub fn apply(&mut self, setting: &Setting) {
        match setting {
            Setting::Disable(ranges) => self.disabled.extend(ranges),
            Setting::Enable(names) => self.enabled.extend_from_slice(names),
            Setting::Shell(name) => {
                self.usual_dialect = Dialect::from_name(name).or(self.usual_dialect);
            }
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
                Setting::NoSwitch(key) => Some((at + key.len() + 1, directive::not_a_switch(key))),
                _ => None,
            });
            if let Some((at, reason)) = no_switch.or(wrong) {
                return vec![Problem::fatal(at, &reason)];
            }
            found.extend(settings);
            start += line.len();
        }
        let mut problems = Vec::new();
        for (at, setting) in &found {
            if let Setting::Unknown(key) = setting {
                problems.push(Problem::unknown(key, *at));
            }
            self.apply(setting);
        }
        problems
    }

    #[must_use]
    pub fn reports(&self, code: u16) -> bool {
        !contains(&self.disabled, code)
            && (self.included.is_empty() || contains(&self.included, code))
    }

    #[must_use]
    pub fn enables(&self, rule: &Rule) -> bool {
        rule.optional.is_none() || self.enabled.iter().any(|name| rule.is_named(name))
    }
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
