use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use regex::Regex;
use serde_json::Value;

const ELSEWHERE: [&str; 9] = [
    "aria-label",
    "cargo-machete",
    "lint-staged",
    "maximum-scale",
    "no-debugger",
    "pre-commit",
    "pretty-quick",
    "simple-git-hooks",
    "third_party",
];

const BEFORE_ITS_COMMAND: (&str, &str) = ("rasp-deploy/", "deploy");

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n")
}

fn below(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        .map(|entry| entry.unwrap().path())
        .collect();
    found.sort();
    found
}

fn last(path: &Path) -> String {
    path.file_name().unwrap().to_str().unwrap().to_owned()
}

fn skills() -> Vec<PathBuf> {
    below(&repository().join("plugin/skills"))
}

fn documents() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for skill in skills() {
        let name = last(&skill);
        for path in below(&skill) {
            if path.is_dir() {
                assert_eq!(last(&path), "references", "{name}");
                for path in below(&path) {
                    found.push((format!("{name}/references/{}", last(&path)), read(&path)));
                }
            } else {
                assert_eq!(last(&path), "SKILL.md", "{name}");
                found.push((format!("{name}/SKILL.md"), read(&path)));
            }
        }
    }
    found
}

fn documents_for_this_program() -> Vec<(String, String)> {
    let (skill, command) = BEFORE_ITS_COMMAND;
    let folder = tempfile::tempdir().unwrap();
    let help = rasp(folder.path(), &[command, "--help"].map(str::to_owned));
    let mut found = documents();
    if !help.status.success() || !said(&help).contains(&format!("Usage: rasp {command}")) {
        found.retain(|(file, _)| !file.starts_with(skill));
    }
    found
}

fn front_matter(text: &str) -> BTreeMap<String, String> {
    let (head, _) = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .expect("front matter");
    head.lines()
        .map(|line| {
            let (key, value) = line.split_once(": ").expect(line);
            (key.to_owned(), value.to_owned())
        })
        .collect()
}

fn blocks(text: &str) -> Vec<(String, String)> {
    let block = Regex::new(r"(?s)```([a-z]*)\n(.*?)```").unwrap();
    block
        .captures_iter(text)
        .map(|found| (found[1].to_owned(), found[2].to_owned()))
        .collect()
}

fn inline(text: &str) -> Vec<String> {
    let block = Regex::new("(?s)```.*?```").unwrap();
    let code = Regex::new("`([^`\n]+)`").unwrap();
    code.captures_iter(&block.replace_all(text, ""))
        .map(|found| found[1].to_owned())
        .collect()
}

fn runs(value: &toml::Value, found: &mut Vec<String>) {
    match value {
        toml::Value::Table(table) => {
            for (key, value) in table {
                match value {
                    toml::Value::String(text) if key == "run" => found.push(text.clone()),
                    value => runs(value, found),
                }
            }
        }
        toml::Value::Array(items) => {
            for item in items {
                runs(item, found);
            }
        }
        _ => {}
    }
}

fn commands(text: &str) -> BTreeSet<String> {
    let mut found = inline(text);
    for (lang, block) in blocks(text) {
        match lang.as_str() {
            "sh" => found.extend(block.lines().map(str::to_owned)),
            "toml" => runs(&toml::from_str(&block).unwrap(), &mut found),
            _ => {}
        }
    }
    found
        .into_iter()
        .filter(|line| line.starts_with("rasp "))
        .collect()
}

fn words(command: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut quote = None;
    for character in command.chars() {
        match (quote, character) {
            (Some(open), _) if open == character => quote = None,
            (None, '"' | '\'') => quote = Some(character),
            (None, ' ') => words.push(String::new()),
            (None, '>' | '|') => break,
            _ => words.last_mut().unwrap().push(character),
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

fn rasp(folder: &Path, args: &[String]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(folder)
        .env_remove("GITHUB_ACTIONS")
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn has_option(help: &str, name: &str) -> bool {
    help.lines()
        .map(str::trim_start)
        .filter(|line| line.starts_with('-'))
        .any(|line| line.split([' ', ',', '=', '[']).any(|word| word == name))
}

struct Program {
    folder: tempfile::TempDir,
    help: BTreeMap<Vec<String>, String>,
}

impl Program {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
            help: BTreeMap::new(),
        }
    }

    fn help(&mut self, command: &[String]) -> &str {
        let folder = self.folder.path();
        self.help.entry(command.to_vec()).or_insert_with(|| {
            let args = [command, &["--help".to_owned()]].concat();
            let output = rasp(folder, &args);
            assert!(output.status.success(), "{args:?}: {}", said(&output));
            String::from_utf8(output.stdout).unwrap()
        })
    }

    fn read(&mut self, line: &str) -> Result<Vec<String>, String> {
        let mut command: Vec<String> = Vec::new();
        let mut is_command = true;
        for word in words(line).split_off(1) {
            let help = self.help(&command);
            if let Some(flag) = word.strip_prefix('-') {
                is_command = false;
                let name = word.split_once('=').map_or(word.as_str(), |(name, _)| name);
                let short: String = word.chars().take(2).collect();
                let is_known =
                    has_option(help, name) || (!flag.starts_with('-') && has_option(help, &short));
                if word != "--" && !is_known {
                    return Err(format!("`{line}`: no option {name}"));
                }
                continue;
            }
            let listed = help
                .split("\nCommands:\n")
                .nth(1)
                .map(|rest| rest.split("\n\n").next().unwrap_or_default());
            let is_listed = listed.is_some_and(|list| {
                list.lines()
                    .any(|line| line.trim_start().split(' ').next() == Some(&word))
            });
            if is_command && is_listed {
                command.push(word);
            } else if is_command
                && listed.is_some()
                && (command.is_empty() || !help.contains("\nArguments:\n"))
            {
                return Err(format!("`{line}`: no command {word}"));
            } else {
                is_command = false;
            }
        }
        Ok(command)
    }
}

#[test]
fn every_command_and_option_in_the_skills_exists() {
    let mut program = Program::new();
    for wrong in [
        "rasp lnt",
        "rasp check --fixx",
        "rasp hooks instal",
        "rasp lint --no-such-option",
        "rasp fmt --checks",
        "rasp grep --no-such-option x",
    ] {
        assert!(program.read(wrong).is_err(), "{wrong}");
    }
    let mut mistakes = Vec::new();
    let mut count = 0;
    let mut used: BTreeMap<String, BTreeSet<Vec<String>>> = BTreeMap::new();
    for (file, text) in documents_for_this_program() {
        let skill = file.split('/').next().unwrap();
        for command in commands(&text) {
            count += 1;
            match program.read(&command) {
                Ok(command) => {
                    let _ = used.entry(skill.to_owned()).or_default().insert(command);
                }
                Err(mistake) => mistakes.push(format!("{file}: {mistake}")),
            }
        }
    }
    for (file, text) in documents_for_this_program() {
        let known = &used[file.split('/').next().unwrap()];
        for option in inline(&text).iter().filter(|code| code.starts_with('-')) {
            let name = option.split([' ', '=']).next().unwrap();
            let is_known = known
                .iter()
                .any(|command| has_option(program.help(command), name));
            if !is_known && name != "--no-verify" {
                mistakes.push(format!("{file}: no command it uses has {option}"));
            }
        }
    }
    assert!(count > 100, "only {count} commands were found");
    assert!(mistakes.is_empty(), "{}", mistakes.join("\n"));
}

#[test]
fn every_config_in_the_skills_is_one_that_rasp_reads() {
    for (file, text) in documents_for_this_program() {
        for (lang, block) in blocks(&text) {
            assert!(
                ["sh", "toml", "dotenv"].contains(&lang.as_str()),
                "{file}: a block of {lang:?}"
            );
            if lang != "toml" {
                continue;
            }
            let folder = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(folder.path().join(".git")).unwrap();
            std::fs::write(folder.path().join("rasp.toml"), &block).unwrap();
            let check = ["schema", "validate", "rasp.toml"].map(str::to_owned);
            for args in [&check[..], &["tasks".to_owned()]] {
                let output = rasp(folder.path(), args);
                assert!(output.status.success(), "{file}: {block}{}", said(&output));
            }
        }
    }
}

fn named(schema: &Value, names: &mut BTreeSet<String>) {
    match schema {
        Value::Object(table) => {
            for (key, value) in table {
                if key == "properties" {
                    names.extend(value.as_object().unwrap().keys().cloned());
                }
                if key == "const" || key == "enum" {
                    let values = value
                        .as_array()
                        .cloned()
                        .unwrap_or_else(|| vec![value.clone()]);
                    names.extend(values.iter().filter_map(Value::as_str).map(str::to_owned));
                }
                named(value, names);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| named(item, names)),
        _ => {}
    }
}

fn schema() -> Value {
    serde_json::from_str(&read(&repository().join("schema/rasp.schema.json"))).unwrap()
}

fn has_table(schema: &Value, at: &Value, path: &[&str]) -> bool {
    let Some((first, rest)) = path.split_first() else {
        return true;
    };
    let reference = at.get("$ref").and_then(Value::as_str);
    if let Some(name) = reference.and_then(|name| name.strip_prefix("#/$defs/")) {
        return has_table(schema, &schema["$defs"][name], path);
    }
    let inner = ["anyOf", "oneOf", "allOf"]
        .iter()
        .filter_map(|key| at.get(key).and_then(Value::as_array))
        .flatten()
        .chain(at.get("items"));
    if inner.into_iter().any(|at| has_table(schema, at, path)) {
        return true;
    }
    if let Some(next) = at.get("properties").and_then(|known| known.get(first)) {
        return has_table(schema, next, rest);
    }
    at.get("additionalProperties")
        .is_some_and(|next| next.is_object() && has_table(schema, next, rest))
}

#[test]
fn every_setting_and_rule_named_in_the_skills_exists() {
    let schema = schema();
    let mut settings = BTreeSet::new();
    named(&schema, &mut settings);
    let output = rasp(&repository(), &["rules", "--json"].map(str::to_owned));
    let rules: Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut known = settings.clone();
    known.extend(ELSEWHERE.map(str::to_owned));
    known.extend(skills().iter().map(|skill| last(skill)));
    let rules = rules.as_array().unwrap().iter();
    known.extend(rules.map(|rule| rule["id"].as_str().unwrap().to_owned()));
    let rule = Regex::new(r#"(?:"`|<code>)(?:i18n/)?([a-z]+(?:-[a-z]+)+)(?:`"|</code>)"#).unwrap();
    for page in [
        "data/guides/env.ts",
        "data/guides/i18n.ts",
        "data/guides/schema.ts",
        "pages/docs/audit.astro",
    ] {
        let text = read(&repository().join("site/src").join(page));
        known.extend(rule.captures_iter(&text).map(|found| found[1].to_owned()));
    }
    let table = Regex::new(r"^\[\[?([a-z0-9_.<>-]+)\]\]?$").unwrap();
    let assignment = Regex::new("^([A-Za-z_-]+) = ").unwrap();
    let id = Regex::new("^[a-z]+([_-][a-z]+)+$").unwrap();
    let mut mistakes = Vec::new();
    for (file, text) in documents_for_this_program() {
        for code in inline(&text) {
            let is_table = |name: &str| {
                let path: Vec<&str> = name.split('.').collect();
                path == ["tool", "ruff"] || has_table(&schema, &schema, &path)
            };
            let is_right = table
                .captures(&code)
                .is_none_or(|found| is_table(&found[1]))
                && assignment
                    .captures(&code)
                    .is_none_or(|found| settings.contains(&found[1]))
                && (!id.is_match(&code) || known.contains(&code));
            if !is_right {
                mistakes.push(format!("{file}: {code}"));
            }
        }
    }
    let keys = read(&repository().join("plugin/skills/rasp-tasks/references/keys.md"));
    let row = Regex::new(r"(?m)^\| `([a-z_]+)` \|").unwrap();
    for section in keys.split("\n## `[").skip(1) {
        let (name, rest) = section.split_once(".<name>]`").unwrap();
        for found in row.captures_iter(rest.split("\n## ").next().unwrap()) {
            if !has_table(&schema, &schema, &[name, "any", &found[1]]) {
                mistakes.push(format!("{name}: {}", &found[1]));
            }
        }
    }
    assert!(mistakes.is_empty(), "{}", mistakes.join("\n"));
}

#[test]
fn every_link_in_the_skills_works() {
    let link = Regex::new(r"\]\(([^)]+)\)").unwrap();
    let address = Regex::new(r"https?://[^\s`)|\x22]+").unwrap();
    let folder = repository().join("plugin/skills");
    let mut linked = BTreeSet::new();
    let documents = documents();
    for (file, text) in &documents {
        for found in link.captures_iter(text) {
            if !found[1].starts_with("https://") {
                let path = folder.join(file).parent().unwrap().join(&found[1]);
                assert!(path.is_file(), "{file}: {}", &found[1]);
                let skill = file.split('/').next().unwrap();
                let _ = linked.insert(format!("{skill}/{}", &found[1]));
            }
        }
        for found in address.find_iter(text) {
            let url = found.as_str();
            let own = [
                ("https://rasp.pulkit.page/docs/", "site/src/pages/docs"),
                ("https://raw.githubusercontent.com/pulkitxm/rasp/main/", ""),
                ("https://rasp.pulkit.page/install.sh", "install.sh"),
            ];
            if url == "https://example.com" || url.starts_with("https://example.com/") {
                continue;
            }
            let Some((start, place)) = own.iter().find(|(start, _)| url.starts_with(start)) else {
                panic!("{file}: {url} leads to a place that no test knows");
            };
            let rest = url.trim_start_matches(start).trim_end_matches('/');
            let path = [*place, rest]
                .into_iter()
                .filter(|part| !part.is_empty())
                .fold(repository(), |path, part| path.join(part));
            assert!(
                path.exists() || path.with_extension("astro").is_file(),
                "{file}: {url}"
            );
        }
    }
    for (file, _) in documents {
        assert!(
            file.ends_with("/SKILL.md") || linked.contains(&file),
            "no skill leads to {file}"
        );
    }
}

#[test]
fn every_skill_says_when_to_take_it_and_what_each_exit_code_means() {
    let name = Regex::new("^[a-z0-9]+(-[a-z0-9]+)*$").unwrap();
    for skill in skills() {
        let folder = last(&skill);
        let text = read(&skill.join("SKILL.md"));
        let front = front_matter(&text);
        let keys: Vec<&str> = front.keys().map(String::as_str).collect();
        assert_eq!(keys, ["description", "name"], "{folder}");
        assert_eq!(front["name"], folder);
        assert!(name.is_match(&folder) && folder.len() <= 64, "{folder}");
        let description = &front["description"];
        assert!(description.chars().count() <= 1024, "{folder}");
        assert_eq!(
            description.matches(" Use ").count(),
            1,
            "{folder}: {description}"
        );
        assert!(description.contains(". Use "), "{folder}: {description}");
        assert!(
            !description.contains(": ")
                && !description.contains(" #")
                && !description.contains('<'),
            "{folder}: YAML and agents read {description} in another way"
        );
        for code in ["0", "1", "2"] {
            assert!(
                text.contains(&format!("xit `{code}`")),
                "{folder}: exit {code}"
            );
        }
    }
}

#[test]
fn the_skills_program_and_the_plugin_find_every_skill_in_one_place() {
    let root = repository();
    let market: Value =
        serde_json::from_str(&read(&root.join(".claude-plugin/marketplace.json"))).unwrap();
    let mut found = Vec::new();
    for plugin in market["plugins"].as_array().unwrap() {
        let source = plugin["source"].as_str().unwrap();
        let folder = root
            .join(source.strip_prefix("./").expect(source))
            .join("skills");
        for skill in below(&folder) {
            assert!(skill.join("SKILL.md").is_file(), "{}", skill.display());
            found.push(front_matter(&read(&skill.join("SKILL.md")))["name"].clone());
        }
    }
    let names: Vec<String> = skills().iter().map(|skill| last(skill)).collect();
    assert_eq!(found, names);
    assert!(names.len() >= 15, "{names:?}");
    let output = Command::new("git")
        .args(["ls-files", "--", "*SKILL.md", "*skill.md"])
        .current_dir(&root)
        .output()
        .unwrap();
    for file in String::from_utf8(output.stdout).unwrap().lines() {
        assert!(file.starts_with("plugin/skills/"), "a second place: {file}");
    }
}
