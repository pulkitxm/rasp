use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{CONFIGS, is_home, loads_more, options};

pub(in crate::tools) fn is_in_the_setup_of(path: &Path) -> bool {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let named = path.parent().map(Path::to_path_buf);
    let real = named.as_deref().and_then(|dir| dir.canonicalize().ok());
    let mut seen = HashSet::new();
    let above = |dir: &PathBuf| {
        dir.ancestors()
            .take_while(|dir| !is_home(dir))
            .any(|dir| loads_more(&options(dir)) || is_in_the_configs_of(dir, &mut seen))
    };
    loads_more(&options(Path::new("."))) || named.iter().chain(&real).any(above)
}

fn is_in_the_configs_of(dir: &Path, seen: &mut HashSet<PathBuf>) -> bool {
    let mut waiting: Vec<PathBuf> = CONFIGS
        .iter()
        .map(|name| dir.join(name))
        .filter(|config| rasp_write::exists(config))
        .collect();
    while let Some(config) = waiting.pop() {
        if !seen.insert(config.clone()) {
            continue;
        }
        let text = rasp_write::is_file(&config).then(|| rasp_write::own_text(&config));
        let Some(parents) = text.flatten().and_then(|text| parents(&text)) else {
            return true;
        };
        let dir = config.parent().unwrap_or(dir);
        for parent in parents {
            let parent = dir.join(parent);
            if !rasp_write::exists(&parent) {
                return true;
            }
            waiting.push(parent);
        }
    }
    false
}

fn parents(text: &str) -> Option<Vec<String>> {
    let text = text.replace("\r\n", "\n");
    if text.contains("<%") || text.contains(['\r', '\u{85}', '\u{2028}', '\u{2029}', '\u{feff}']) {
        return None;
    }
    let mut parents = Vec::new();
    let mut key = "";
    for line in text.lines() {
        let line = without_comment(line);
        if line.is_empty() {
            continue;
        }
        if line == "---" {
            key = "";
            continue;
        }
        let value = if line.starts_with([' ', '\t']) || line.starts_with("- ") {
            (!key.is_empty()).then_some(line)?
        } else {
            let (name, value) = key_of(line)?;
            key = name;
            value
        };
        match key {
            "require" | "plugins" => {
                let is_name = |c| matches!(c, '-' | '/');
                drop(words(value, &[',', ':'], is_name)?);
            }
            "inherit_gem" => {
                let is_path = |c| matches!(c, '-' | '/' | '.' | '@');
                let words = words(value, &[',', ':'], is_path)?;
                if words.iter().any(|word| word.contains("..")) {
                    return None;
                }
            }
            "inherit_from" => {
                let is_path = |c| matches!(c, '-' | '/' | '.' | '@' | ' ');
                parents.extend(words(value, &[','], is_path)?);
            }
            _ => {}
        }
    }
    Some(parents)
}

fn without_comment(line: &str) -> &str {
    let mut before = ' ';
    let end = line.find(|c: char| {
        let is_comment = c == '#' && matches!(before, ' ' | '\t');
        before = c;
        is_comment
    });
    let text = end.and_then(|end| line.get(..end)).unwrap_or(line);
    text.trim_end()
}

fn key_of(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once(':')?;
    let key = unquoted(key.trim_end())?;
    let is_plain = key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.chars().all(|c| is_word(c) || matches!(c, '-' | '/'));
    let is_apart = value.is_empty() || value.starts_with([' ', '\t']);
    (is_plain && is_apart).then_some((key, value))
}

fn words(value: &str, between: &[char], is_part: impl Fn(char) -> bool) -> Option<Vec<String>> {
    let mut value = value.trim();
    while let Some(item) = value.strip_prefix("- ") {
        value = item.trim_start();
    }
    value
        .split(between)
        .map(|word| {
            let is_bracket_or_space = |c: char| matches!(c, '[' | '{' | ']' | '}' | ' ' | '\t');
            let word = unquoted(word.trim_matches(is_bracket_or_space))?;
            let is_plain = word.chars().all(|c| is_word(c) || is_part(c)) && !word.starts_with('/');
            is_plain.then(|| word.to_owned())
        })
        .filter(|word| word.as_ref().is_none_or(|word| !word.is_empty()))
        .collect()
}

fn unquoted(text: &str) -> Option<&str> {
    for quote in ['"', '\''] {
        if let Some(rest) = text.strip_prefix(quote) {
            return rest
                .strip_suffix(quote)
                .filter(|text| !text.contains(quote));
        }
    }
    Some(text)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::parents;

    #[test]
    fn a_config_that_can_load_code_is_told_from_one_that_cannot() {
        for harmless in [
            "",
            "---\n# require: ./x\nAllCops:\n  NewCops: enable\n  Exclude:\n    - '../x/**/*'\n",
            "require: rubocop-rails\r\nplugins:\r\n  - rubocop-rspec # here\r\n",
            "plugins: [rubocop-rake, 'rubocop-md']\n\"Layout/LineLength\":\n  Max: 90\n",
            "plugins:\n- rubocop-x:\n    enabled: true\n    plugin_class_name: A::B\n",
            "require:\n  - rubocop/cop/internal_affairs\n",
            "inherit_gem:\n  acme-style: [config/a.yml, 'b.yml']\n",
            "Style/X:\n  Note: \"require: ./x\"\n",
        ] {
            assert_eq!(parents(harmless), Some(Vec::new()), "{harmless}");
        }
        for code in [
            "require: ./x\n",
            "require: ../x\n",
            "require: /tmp/x\n",
            "require: rubocop/../../tmp/x\n",
            "require:\n  - rubocop-rails\n  - \"./x\"\n",
            "require: &a ./x\n",
            "require: !!str ./x\n",
            "require: |\n  ./x\n",
            "require: [rubocop-rails, ./x.rb]\n",
            "\"re\\x71uire\": ./x\n",
            "? require\n: ./x\n",
            "{require: ./x}\n",
            "--- {require: ./x}\n",
            "  require: ./x\n",
            "A: &a\n  require: ./x\n<<: *a\n",
            "!!str require: ./x\n",
            "A: 1\rrequire: ./x\n",
            "A: 1\u{2028}require: ./x\n",
            "%YAML 1.1\n---\nA: 1\n",
            "plugins:\n  - mine:\n      require_path: ./x\n",
            "plugins: \"rubocop #/../x\"\n",
            "inherit_from: https://example.com/a.yml\n",
            "inherit_from: 'a*.yml'\n",
            "inherit_gem:\n  acme: ../../x.yml\n",
            "A: <%= 1 %>\n",
        ] {
            assert_eq!(parents(code), None, "{code}");
        }
        assert_eq!(
            parents("inherit_from:\n  - .rubocop_todo.yml\n  - 'config/my own.yml'\n"),
            Some(vec![
                ".rubocop_todo.yml".to_owned(),
                "config/my own.yml".to_owned()
            ])
        );
    }
}
