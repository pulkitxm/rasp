use std::path::{Path, PathBuf};

use serde_json::Value as Json;

use super::config::{KnipConfig, strings};

const FILES: &[&str] = &[
    ".depcheckrc",
    ".depcheckrc.json",
    ".depcheckrc.yaml",
    ".depcheckrc.yml",
];

const ONLY_OUTPUT: &[&str] = &["config", "json", "oneline", "quiet"];

fn plain(key: &str) -> String {
    key.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

fn find(root: &Path) -> Option<(PathBuf, Option<Json>)> {
    let manifest = root.join("package.json");
    let package = crate::engine::read_text(&manifest)
        .ok()
        .and_then(|text| serde_json::from_str::<Json>(&text).ok());
    if let Some(settings) = package.as_ref().and_then(|all| all.get("depcheck")) {
        return Some((manifest, Some(settings.clone())));
    }
    let path = FILES
        .iter()
        .map(|name| root.join(name))
        .find(|path| path.is_file())?;
    let settings = crate::engine::read_text(&path)
        .ok()
        .and_then(|text| serde_yaml_ng::from_str::<Json>(&text).ok());
    Some((path, settings))
}

fn as_regex(pattern: &str) -> Option<String> {
    let mut regex = String::from("/^");
    let mut chars = pattern.chars().peekable();
    let mut open = 0_usize;
    while let Some(c) = chars.next() {
        match c {
            '!' | '(' | ')' | '[' | ']' | '\\' | '+' => return None,
            '*' if chars.next_if_eq(&'*').is_some() => regex.push_str(".*"),
            '*' => regex.push_str("[^/]*"),
            '?' => regex.push_str("[^/]"),
            '{' => {
                open += 1;
                regex.push_str("(?:");
            }
            '}' if open > 0 => {
                open -= 1;
                regex.push(')');
            }
            ',' if open > 0 => regex.push('|'),
            c => regex.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
        }
    }
    regex.push_str("$/");
    (open == 0).then_some(regex)
}

pub(crate) fn load(root: &Path) -> Option<KnipConfig> {
    let (path, settings) = find(root)?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    let mut config = KnipConfig::default();
    let Some(Json::Object(settings)) = settings else {
        config.unread.push(format!(
            "{name} sets up depcheck and is not an object that rasp can read, so it is not followed"
        ));
        return Some(config);
    };
    for (written, value) in &settings {
        match plain(written).as_str() {
            "ignores" => {
                for pattern in strings(Some(value)).unwrap_or_default() {
                    if let Some(regex) = as_regex(&pattern) {
                        config.root.ignore_dependencies.push(regex);
                    } else {
                        config.unread.push(format!(
                            "{name} ignores `{pattern}` for depcheck, a pattern that rasp does not follow"
                        ));
                    }
                }
            }
            "skipmissing" if value.as_bool() == Some(true) => {
                config.exclude.push("unlisted".to_owned());
            }
            key if ONLY_OUTPUT.contains(&key) || value.as_bool() == Some(false) => {}
            _ => config.unread.push(format!(
                "{name} sets `{written}` for depcheck, which rasp does not read"
            )),
        }
    }
    Some(config)
}

pub(crate) fn file_name(root: &Path) -> Option<String> {
    let (path, _) = find(root)?;
    let name = path.file_name()?.to_string_lossy();
    Some(if name == "package.json" {
        "the `depcheck` key of package.json".to_owned()
    } else {
        name.into_owned()
    })
}

pub(super) fn left_unread(root: &Path, used: &str) -> Option<String> {
    let (path, _) = find(root)?;
    let name = path.file_name()?.to_string_lossy();
    Some(format!(
        "{name} sets up depcheck and is not read, because {used} sets up knip"
    ))
}

#[cfg(test)]
mod tests {
    use super::super::config::matches_name;
    use super::as_regex;

    #[test]
    fn patterns_match_names_as_minimatch_does() {
        for (pattern, name, matches) in [
            ("eslint-*", "eslint-config-a", true),
            ("eslint-*", "eslint", false),
            ("*", "@types/node", false),
            ("*", "react", true),
            ("@types/*", "@types/node", true),
            ("@types/**", "@types/node", true),
            ("{react,vue}-dom", "vue-dom", true),
            ("lodash.merge", "lodashxmerge", false),
        ] {
            let regex = as_regex(pattern).unwrap();
            assert_eq!(matches_name(&[regex], name), matches, "{pattern} {name}");
        }
        for pattern in ["!react", "@(a|b)", "[ab]c", "{a,b"] {
            assert_eq!(as_regex(pattern), None, "{pattern}");
        }
    }
}
