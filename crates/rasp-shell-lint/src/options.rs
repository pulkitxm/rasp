use std::path::PathBuf;

use crate::dialect::Dialect;
use crate::directive::{self, Setting};
use crate::found::Level;
use crate::settings::Settings;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SettingsFile {
    #[default]
    Nearest,
    Unused,
    Named(PathBuf),
}

struct Known {
    short: Option<char>,
    long: &'static str,
    value: Value,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Needed,
    Attached,
    Unwanted,
}

const fn known(short: Option<char>, long: &'static str, value: Value) -> Known {
    Known { short, long, value }
}

const KNOWN: [Known; 17] = [
    known(Some('a'), "check-sourced", Value::Unwanted),
    known(Some('C'), "color", Value::Attached),
    known(Some('i'), "include", Value::Needed),
    known(Some('e'), "exclude", Value::Needed),
    known(None, "extended-analysis", Value::Needed),
    known(Some('f'), "format", Value::Needed),
    known(None, "list-optional", Value::Unwanted),
    known(None, "norc", Value::Unwanted),
    known(None, "rcfile", Value::Needed),
    known(Some('o'), "enable", Value::Needed),
    known(Some('P'), "source-path", Value::Needed),
    known(Some('s'), "shell", Value::Needed),
    known(Some('S'), "severity", Value::Needed),
    known(Some('W'), "wiki-link-count", Value::Needed),
    known(Some('x'), "external-sources", Value::Unwanted),
    known(Some('V'), "version", Value::Unwanted),
    known(None, "files-from", Value::Needed),
];

const PATHS_END: &[char] = if cfg!(windows) { &[';'] } else { &[':', ';'] };

impl Settings {
    pub fn read_options(&mut self, text: &str) -> Result<SettingsFile, String> {
        let mut file = SettingsFile::default();
        let mut words = text.split_whitespace();
        while let Some(word) = words.next() {
            if let Some(long) = word.strip_prefix("--") {
                let (name, attached) = match long.split_once('=') {
                    Some((name, value)) => (name, Some(value)),
                    None => (long, None),
                };
                let option = find(name).ok_or_else(|| format!("{word} is not an option"))?;
                let value = match option.value {
                    Value::Needed => attached.or_else(|| words.next()),
                    Value::Attached | Value::Unwanted => attached,
                };
                self.set(option, value, &mut file)?;
                continue;
            }
            let mut rest = word
                .strip_prefix('-')
                .filter(|rest| !rest.is_empty())
                .ok_or_else(|| format!("{word} is not an option"))?;
            while let Some(letter) = rest.chars().next() {
                rest = rest.get(letter.len_utf8()..).unwrap_or_default();
                let option = KNOWN
                    .iter()
                    .find(|option| option.short == Some(letter))
                    .ok_or_else(|| format!("-{letter} is not an option"))?;
                if option.value == Value::Unwanted {
                    self.set(option, None, &mut file)?;
                    continue;
                }
                let attached = Some(rest).filter(|rest| !rest.is_empty());
                let value = match option.value {
                    Value::Needed => attached.or_else(|| words.next()),
                    Value::Attached | Value::Unwanted => attached,
                };
                self.set(option, value, &mut file)?;
                break;
            }
        }
        Ok(file)
    }

    fn set(
        &mut self,
        option: &Known,
        value: Option<&str>,
        file: &mut SettingsFile,
    ) -> Result<(), String> {
        let name = option.long;
        let needed = value.unwrap_or_default();
        if option.value == Value::Needed && needed.is_empty() {
            return Err(format!("--{name} needs a value"));
        }
        match name {
            "include" => self.included.extend(directive::codes(needed)?),
            "exclude" => self.disabled.extend(directive::codes(needed)?),
            "extended-analysis" | "enable" => self.apply(&Setting::new(name, needed)?),
            "norc" => *file = SettingsFile::Unused,
            "rcfile" => *file = SettingsFile::Named(needed.into()),
            "source-path" => self
                .source_paths
                .extend(needed.split(PATHS_END).map(str::to_owned)),
            "shell" => {
                let dialect = Dialect::from_name(needed);
                self.dialect = Some(dialect.ok_or_else(|| format!("{needed} is not a shell"))?);
            }
            "severity" => {
                self.severity = Level::from_name(needed)
                    .ok_or_else(|| format!("{needed} is not a severity"))?;
            }
            "external-sources" => self.apply(&Setting::ExternalSources(true)),
            "files-from" => return Err("--files-from names other files to check".to_owned()),
            _ => {}
        }
        Ok(())
    }
}

fn find(name: &str) -> Option<&'static Known> {
    let mut found = KNOWN.iter().filter(|option| option.long.starts_with(name));
    KNOWN
        .iter()
        .find(|option| option.long == name)
        .or_else(|| found.next().filter(|_| found.next().is_none()))
}

#[cfg(test)]
mod tests {
    use super::SettingsFile;
    use crate::{Dialect, Level, Settings};

    #[test]
    fn options_are_read_like_those_of_a_command() {
        let mut settings = Settings::default();
        let file = settings.read_options(
            "-xe SC2086,2034 --exclude=SC2000-SC2002 -sdash --sev warning -o all -P a:b --norc",
        );
        assert_eq!(file, Ok(SettingsFile::Unused));
        assert!(settings.external_sources);
        for code in [2086, 2034, 2001] {
            assert!(!settings.reports(code), "{code}");
        }
        assert!(settings.reports(2003));
        assert_eq!(settings.dialect, Some(Dialect::Dash));
        assert_eq!(settings.severity, Level::Warning);
        assert_eq!(settings.enabled, ["all"]);
        if cfg!(windows) {
            assert_eq!(settings.source_paths, ["a:b"]);
        } else {
            assert_eq!(settings.source_paths, ["a", "b"]);
        }
        assert_eq!(
            settings.read_options("--rcfile x/rc -C -f gcc -a"),
            Ok(SettingsFile::Named("x/rc".into()))
        );
    }

    #[test]
    fn an_included_code_can_still_be_turned_off() {
        let mut settings = Settings::default();
        drop(settings.read_options("-i SC2086,SC2034").unwrap());
        assert!(settings.reports(2086) && !settings.reports(2035));
        drop(settings.read_rc("disable=SC2086\n"));
        assert!(!settings.reports(2086) && settings.reports(2034));
    }

    #[test]
    fn options_that_mean_nothing_are_named() {
        for (text, reason) in [
            ("--foo", "--foo is not an option"),
            ("a.sh", "a.sh is not an option"),
            ("--e SC2086", "--e is not an option"),
            ("-e", "--exclude needs a value"),
            ("-s fish", "fish is not a shell"),
            ("-xq", "-q is not an option"),
        ] {
            assert_eq!(
                Settings::default().read_options(text),
                Err(reason.to_owned()),
                "{text}"
            );
        }
    }
}
