use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::risk::{self, Project};

const DEEPEST: usize = 8;
const MOST_FILLED: usize = 1_000_000;
const MOST_NAMES: usize = 512;
const MOST_IN_A_RANGE: usize = 100;

fn after<'a>(rest: &'a [String], flags: &[&str]) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut words = rest.iter().take_while(|word| *word != "--").peekable();
    while let Some(word) = words.next() {
        if let Some((flag, value)) = word.split_once('=')
            && flags.contains(&flag)
        {
            found.push(value);
        } else if flags.contains(&word.as_str()) {
            while let Some(value) = words.next_if(|word| !word.starts_with('-')) {
                found.push(value);
            }
        }
    }
    found
}

fn is_given(rest: &[String], flags: &[&str]) -> bool {
    rest.iter()
        .take_while(|word| *word != "--")
        .any(|word| flags.contains(&word.split('=').next().unwrap_or_default()))
}

fn split_outside_braces(text: &str) -> Vec<String> {
    let mut depth = 0_usize;
    let mut parts = vec![String::new()];
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' | '\n' if depth == 0 => {
                parts.push(String::new());
                continue;
            }
            _ => {}
        }
        if let Some(last) = parts.last_mut() {
            last.push(c);
        }
    }
    parts
        .iter()
        .map(|part| part.split_whitespace().collect::<String>())
        .filter(|part| !part.is_empty())
        .collect()
}

fn spread(name: &str, depth: usize) -> Vec<String> {
    let Some((before, rest)) = name.split_once('{').filter(|_| depth < DEEPEST) else {
        return vec![name.to_owned()];
    };
    let Some((inside, after)) = rest.split_once('}') else {
        return vec![name.to_owned()];
    };
    inside
        .split(',')
        .flat_map(|choice| in_range(choice.trim()))
        .flat_map(|choice| spread(&format!("{before}{choice}{after}"), depth + 1))
        .take(MOST_NAMES)
        .collect()
}

fn in_range(choice: &str) -> Vec<String> {
    let ends = choice
        .split_once('-')
        .and_then(|(first, last)| {
            let first: usize = first.parse().ok()?;
            Some(first..=last.parse().ok()?)
        })
        .filter(|ends| !ends.is_empty() && ends.end() - ends.start() < MOST_IN_A_RANGE);
    ends.map_or_else(
        || vec![choice.to_owned()],
        |ends| ends.map(|number| number.to_string()).collect(),
    )
}

fn environments(text: &str) -> Vec<String> {
    split_outside_braces(text)
        .iter()
        .flat_map(|name| spread(name, 0))
        .take(MOST_NAMES)
        .collect()
}

type Section = BTreeMap<String, String>;

fn sections(text: &str) -> BTreeMap<String, Section> {
    let mut found: BTreeMap<String, Section> = BTreeMap::new();
    let mut section = String::new();
    let mut key = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with(['#', ';']) {
            continue;
        }
        let is_more = line.starts_with([' ', '\t']);
        if let Some(name) = trimmed
            .strip_prefix('[')
            .and_then(|name| name.strip_suffix(']'))
            .filter(|_| !is_more)
        {
            name.clone_into(&mut section);
            key.clear();
            _ = found.entry(section.clone()).or_default();
        } else if is_more && !key.is_empty() {
            let value = found
                .entry(section.clone())
                .or_default()
                .entry(key.clone())
                .or_default();
            value.push('\n');
            value.push_str(trimmed);
        } else if let Some((name, value)) = line.split_once('=') {
            name.trim().clone_into(&mut key);
            drop(
                found
                    .entry(section.clone())
                    .or_default()
                    .insert(key.clone(), value.trim().to_owned()),
            );
        }
    }
    found
}

fn fill(text: &str, all: &BTreeMap<String, Section>, depth: usize, left: &Cell<usize>) -> String {
    let mut out = String::new();
    left.set(left.get().saturating_sub(text.len() + 1));
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let Some((inside, next)) = after.split_once('}') else {
            out.push('{');
            rest = after;
            continue;
        };
        rest = next;
        let of_a_section = inside
            .strip_prefix('[')
            .and_then(|inside| inside.split_once(']'))
            .and_then(|(section, key)| all.get(section)?.get(key));
        match inside {
            _ if of_a_section.is_some() && depth < DEEPEST && left.get() > 0 => {
                let value = of_a_section.map_or("", String::as_str);
                out.push_str(&fill(value, all, depth + 1, left));
            }
            "envpython" => out.push_str("python"),
            "/" | "\\" => out.push('/'),
            "toxinidir" | "tox_root" => out.push('.'),
            _ if inside.starts_with("posargs") => {
                out.push_str(inside.split_once(':').map_or("", |(_, given)| given));
            }
            _ if inside.starts_with("env:") => {
                out.push_str(inside.splitn(3, ':').nth(2).unwrap_or_default());
            }
            _ if inside.contains(',') || !in_range(inside).contains(&inside.to_owned()) => {
                out.push('{');
                out.push_str(inside);
                out.push('}');
            }
            _ => out.push_str(".tox/dir"),
        }
    }
    out.push_str(rest);
    out
}

fn is_for(factors: &str, environment: &str, left: &Cell<usize>) -> bool {
    let own: Vec<&str> = environment.split('-').collect();
    let named = environments(factors);
    left.set(left.get().saturating_sub(named.len() + factors.len()));
    named.iter().any(|wanted| {
        wanted.split('-').all(|factor| {
            factor
                .strip_prefix('!')
                .map_or_else(|| own.contains(&factor), |other| !own.contains(&other))
        })
    })
}

fn own_line<'a>(line: &'a str, environment: &str, left: &Cell<usize>) -> Option<&'a str> {
    let is_a_factor = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.,!{} ".contains(c))
    };
    match line.split_once(':') {
        Some((factors, command))
            if is_a_factor(factors) && (command.is_empty() || command.starts_with(' ')) =>
        {
            is_for(factors, environment, left).then_some(command)
        }
        _ => Some(line),
    }
}

const COMMANDS: &[&str] = &["commands_pre", "commands", "commands_post"];

fn in_ini(text: &str, wanted: &[String]) -> Option<Vec<String>> {
    let left = Cell::new(MOST_FILLED);
    let all = sections(text);
    let listed = all
        .get("tox")
        .and_then(|tox| tox.get("envlist").or_else(|| tox.get("env_list")));
    let wanted: Vec<String> = if wanted.is_empty() {
        listed.map_or_else(
            || vec!["py".to_owned()],
            |listed| environments(&fill(listed, &all, 0, &left)),
        )
    } else {
        wanted.to_vec()
    };
    let named: Vec<(BTreeSet<String>, &Section)> = all
        .iter()
        .filter_map(|(name, section)| Some((name.strip_prefix("testenv:")?, section)))
        .map(|(name, section)| (environments(name).into_iter().collect(), section))
        .collect();
    let mut lines = Vec::new();
    for environment in &wanted {
        let own = named.iter().find(|(names, _)| names.contains(environment));
        for key in COMMANDS {
            if left.get() == 0 {
                return None;
            }
            let value = own
                .and_then(|(_, section)| section.get(*key))
                .or_else(|| all.get("testenv")?.get(*key));
            let text = value.map_or_else(String::new, |value| fill(value, &all, 0, &left));
            lines.extend(
                text.replace("\\\n", " ")
                    .lines()
                    .filter_map(|line| own_line(line, environment, &left))
                    .map(|line| line.trim().trim_start_matches(['-', '!']).trim().to_owned()),
            );
        }
    }
    let mut known = BTreeSet::new();
    lines.retain(|line| known.insert(line.clone()));
    (left.get() > 0 && wanted.len() < MOST_NAMES).then_some(lines)
}

fn quoted(word: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_./=:,+@{}".contains(c);
    if word.chars().all(is_plain) && !word.is_empty() {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

fn words_of(line: &toml::Value) -> String {
    match line {
        toml::Value::String(line) => line.clone(),
        toml::Value::Array(words) => words
            .iter()
            .filter_map(toml::Value::as_str)
            .map(quoted)
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

fn in_toml(tox: &toml::Value, wanted: &[String]) -> Vec<String> {
    let listed = || {
        let names = tox.get("env_list").and_then(toml::Value::as_array);
        names.map_or_else(
            || vec!["py".to_owned()],
            |names| {
                names
                    .iter()
                    .filter_map(|name| Some(name.as_str()?.to_owned()))
                    .collect()
            },
        )
    };
    let wanted = if wanted.is_empty() {
        listed()
    } else {
        wanted.to_vec()
    };
    let mut lines = Vec::new();
    for environment in &wanted {
        for key in COMMANDS {
            let own = tox
                .get("env")
                .and_then(|env| env.get(environment)?.get(*key));
            let value = own.or_else(|| tox.get("env_run_base")?.get(*key));
            let commands = value.and_then(toml::Value::as_array);
            lines.extend(commands.into_iter().flatten().map(words_of));
        }
    }
    lines
}

fn risk_of_tox(rest: &[String], project: &Project) -> Option<String> {
    let from_outside = project
        .values_of("TOXENV")
        .iter()
        .map(String::as_str)
        .filter(|_| !is_given(rest, &["-e", "--env"]));
    let wanted: Vec<String> = after(rest, &["-e", "--env"])
        .into_iter()
        .chain(from_outside)
        .flat_map(environments)
        .collect();
    let given = after(rest, &["-c", "--conf"]);
    let table = |text: &str| toml::from_str::<toml::Value>(text).ok();
    let of_pyproject = |file: &str| {
        let whole = table(&project.script(file)?)?;
        let tox = whole.get("tool")?.get("tox")?;
        Some(tox.get("legacy_tox_ini").map_or_else(
            || Some(in_toml(tox, &wanted)),
            |text| in_ini(text.as_str().unwrap_or_default(), &wanted),
        ))
    };
    let of_file = |file: &str| {
        if file.ends_with("pyproject.toml") {
            of_pyproject(file)
        } else if Path::new(file).extension().is_some_and(|end| end == "toml") {
            Some(Some(in_toml(&table(&project.script(file)?)?, &wanted)))
        } else {
            Some(in_ini(&project.script(file)?, &wanted))
        }
    };
    let lines = given.first().map_or_else(
        || {
            ["tox.ini", "pyproject.toml", "tox.toml"]
                .iter()
                .find_map(|file| of_file(file))
        },
        |file| of_file(file),
    );
    let Some(lines) = lines? else {
        return Some(risk::TOO_MANY.to_owned());
    };
    lines.iter().find_map(|line| risk::risk_in(line, project))
}

struct Block {
    name: String,
    aliases: Vec<String>,
    is_default: bool,
    text: String,
}

fn without_comments(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

fn python_blocks(text: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut is_open = false;
    for line in without_comments(text).lines() {
        let is_decorator = line.starts_with('@');
        let defines = line
            .strip_prefix("def ")
            .and_then(|rest| rest.split_once('('))
            .map(|(name, _)| name.trim());
        if (is_decorator || defines.is_some()) && !is_open {
            blocks.push(Block {
                name: String::new(),
                aliases: Vec::new(),
                is_default: false,
                text: String::new(),
            });
            is_open = true;
        }
        let Some(block) = blocks.last_mut() else {
            continue;
        };
        if is_open {
            let is_a_session = is_decorator && line.contains("session");
            block.is_default |= is_a_session;
            if line.replace(' ', "").contains("default=False") {
                block.is_default = false;
            }
            if let Some((_, given)) = line.split_once("name=")
                && let Some(alias) = given.split(['"', '\'']).nth(1)
            {
                block.aliases.push(alias.to_owned());
            }
        }
        if let Some(name) = defines {
            name.clone_into(&mut block.name);
            is_open = false;
        }
        block.text.push_str(line);
        block.text.push('\n');
    }
    blocks
}

fn quoted_after(text: &str, start: &str) -> Option<Vec<String>> {
    let (_, rest) = text.split_once(start)?;
    let (_, rest) = rest.split_once(['[', '('])?;
    let (inside, _) = rest.split_once([']', ')'])?;
    Some(
        inside
            .split(['"', '\''])
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect(),
    )
}

fn reached(blocks: &[Block], wanted: &[String], calls: impl Fn(&Block, &Block) -> bool) -> String {
    let is_named = |block: &Block, name: &str| {
        block.name == name || block.aliases.iter().any(|alias| alias == name)
    };
    let mut taken: Vec<usize> = Vec::new();
    let mut open: Vec<usize> = (0..blocks.len())
        .filter(|at| {
            blocks
                .get(*at)
                .is_some_and(|block| wanted.iter().any(|name| is_named(block, name)))
        })
        .collect();
    while let Some(at) = open.pop() {
        if taken.contains(&at) {
            continue;
        }
        taken.push(at);
        let Some(block) = blocks.get(at) else {
            continue;
        };
        open.extend(
            blocks
                .iter()
                .enumerate()
                .filter(|(_, other)| calls(block, other))
                .map(|(at, _)| at),
        );
    }
    taken
        .iter()
        .filter_map(|at| Some(blocks.get(*at)?.text.as_str()))
        .collect()
}

fn risk_of_nox(rest: &[String], project: &Project) -> Option<String> {
    let file = after(rest, &["-f", "--noxfile"]);
    let file = file.first().copied().unwrap_or("noxfile.py");
    let text = project.script(file)?;
    let blocks = python_blocks(&text);
    let given: Vec<String> = after(rest, &["-s", "-e", "--session", "--sessions"])
        .iter()
        .flat_map(|names| names.split([',', ' ']))
        .map(
            |name| match name.split_once('(').map_or(name, |(name, _)| name) {
                name if name.contains('.') => name
                    .rsplit_once('-')
                    .map_or(name, |(name, _)| name)
                    .to_owned(),
                name => name.to_owned(),
            },
        )
        .collect();
    let all = || {
        blocks
            .iter()
            .filter(|block| block.is_default)
            .map(|block| block.name.clone())
            .collect()
    };
    let wanted = if given.is_empty() {
        quoted_after(&text, "options.sessions").unwrap_or_else(all)
    } else {
        given
    };
    let text = reached(&blocks, &wanted, |from, to| {
        !to.name.is_empty()
            && (from.text.contains(&format!("{}(", to.name))
                || from.text.contains("notify(") && from.text.contains(&format!("\"{}\"", to.name)))
    });
    risk::risk_of_text("noxfile.py", &text, project)
}

fn ruby_name(text: &str) -> Option<(String, &str)> {
    let text = text.trim_start_matches(['(', ' ']);
    let quote = text
        .chars()
        .next()
        .filter(|c| matches!(c, '"' | '\'' | ':'))?;
    let inside = text.get(1..)?;
    let inside = if quote == ':' {
        inside.strip_prefix(['"', '\'']).unwrap_or(inside)
    } else {
        inside
    };
    let end = inside
        .find(|c: char| !(c.is_ascii_alphanumeric() || "_-:.?!".contains(c)))
        .unwrap_or(inside.len());
    let name = inside.get(..end)?;
    Some((name.trim_end_matches(':').to_owned(), inside.get(end..)?))
}

fn ruby_blocks(text: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut spaces: Vec<(usize, String)> = Vec::new();
    let mut inside: Option<usize> = None;
    for line in without_comments(text).lines() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if let Some(from) = inside {
            if let Some(block) = blocks.last_mut() {
                block.text.push_str(trimmed);
                block.text.push('\n');
            }
            if indent <= from && trimmed.starts_with("end") {
                inside = None;
            }
            continue;
        }
        if trimmed.starts_with("end") {
            spaces.retain(|(from, _)| *from < indent);
        }
        if let Some(rest) = trimmed.strip_prefix("namespace ") {
            if let Some((name, _)) = ruby_name(rest) {
                spaces.push((indent, name));
            }
            continue;
        }
        let Some(rest) = trimmed
            .strip_prefix("task")
            .or_else(|| trimmed.strip_prefix("multitask"))
            .filter(|rest| rest.starts_with([' ', '(']))
        else {
            continue;
        };
        let rest = rest.trim_start_matches(['(', ' ']);
        let name = ruby_name(rest).map(|(name, _)| name).or_else(|| {
            let (name, _) = rest.split_once(':')?;
            Some(name.trim().to_owned())
        });
        let Some(name) = name else {
            continue;
        };
        let name = spaces
            .iter()
            .map(|(_, space)| space.as_str())
            .chain([name.as_str()])
            .collect::<Vec<_>>()
            .join(":");
        blocks.push(Block {
            name,
            aliases: Vec::new(),
            is_default: false,
            text: format!("{trimmed}\n"),
        });
        let has_a_body =
            trimmed.ends_with(" do") || trimmed.contains(" do |") && !trimmed.contains(" end");
        inside = has_a_body.then_some(indent);
    }
    blocks
}

fn risk_of_rake(rest: &[String], project: &Project) -> Option<String> {
    if is_given(
        rest,
        &["-T", "--tasks", "-P", "--prereqs", "-n", "--dry-run"],
    ) {
        return None;
    }
    let given = after(rest, &["-f", "--rakefile"]);
    let files = given.first().map_or_else(
        || {
            ["Rakefile", "rakefile", "Rakefile.rb"]
                .iter()
                .map(|name| (*name).to_owned())
                .chain(project.matching("rakelib/*.rake"))
                .chain(project.matching("tasks/*.rake"))
                .chain(project.matching("lib/tasks/*.rake"))
                .collect()
        },
        |file| vec![(*file).to_owned()],
    );
    let blocks: Vec<Block> = files
        .iter()
        .filter_map(|file| project.script(file))
        .flat_map(|text| ruby_blocks(&text))
        .collect();
    let mut wanted: Vec<String> = rest
        .iter()
        .filter(|word| !word.starts_with('-') && !word.contains('='))
        .map(|word| word.split('[').next().unwrap_or(word).to_owned())
        .collect();
    if wanted.is_empty() {
        wanted.push("default".to_owned());
    }
    let text = reached(&blocks, &wanted, |from, to| {
        let last = to.name.rsplit(':').next().unwrap_or(&to.name);
        let head = from.text.lines().next().unwrap_or_default();
        let deps = head.split_once("=>").or_else(|| {
            let (_, deps) = head.split_once(':')?;
            Some(("", deps))
        });
        let deps = deps.map_or("", |(_, deps)| deps);
        let is_a_dep = deps
            .split(|c: char| !(c.is_ascii_alphanumeric() || "_-:.?!".contains(c)))
            .any(|word| {
                let word = word.trim_matches(':');
                word == to.name || word == last
            });
        let is_called = [&to.name, last]
            .iter()
            .flat_map(|name| {
                [
                    format!("Task[\"{name}\"]"),
                    format!("Task['{name}']"),
                    format!("Task[:{name}]"),
                ]
            })
            .any(|call| from.text.contains(&call));
        is_a_dep && to.name != from.name || is_called
    });
    risk::risk_of_text("Rakefile", &text, project)
}

fn risk_of_alias(rest: &[String], project: &Project) -> Option<String> {
    let verb = rest.iter().find(|word| !word.starts_with(['-', '+']))?;
    let text = [".cargo/config.toml", ".cargo/config"]
        .iter()
        .find_map(|file| project.script(&format!("$RASP_ROOT/{file}")))?;
    let config: toml::Value = toml::from_str(&text).ok()?;
    let line = words_of(config.get("alias")?.get(verb)?);
    let is_itself = line.split_whitespace().next() == Some(verb.as_str());
    (!is_itself).then(|| risk::risk_in(&format!("cargo {line}"), project))?
}

const LONGEST: usize = 10_000;

fn is_named(name: &str, table: &toml::Table) -> bool {
    table.get("key").and_then(toml::Value::as_str) == Some(name)
}

fn in_overrides<'a>(name: &str, from: &'a toml::Value, found: &mut Vec<&'a toml::Value>) {
    match from {
        toml::Value::Table(table) if is_named(name, table) => found.extend(table.get("value")),
        toml::Value::Table(table) => table
            .values()
            .for_each(|value| in_overrides(name, value, found)),
        toml::Value::Array(values) => values
            .iter()
            .for_each(|value| in_overrides(name, value, found)),
        _ => {}
    }
}

fn hatch_script(name: &str, environment: &str, project: &Project) -> Option<Vec<String>> {
    let table = |file: &str| toml::from_str::<toml::Value>(&project.script(file)?).ok();
    let own = table("hatch.toml");
    let whole = table("pyproject.toml");
    let all = own
        .as_ref()
        .and_then(|own| own.get("envs"))
        .or_else(|| whole.as_ref()?.get("tool")?.get("hatch")?.get("envs"))?;
    let mut environment = environment.split('.').next()?.to_owned();
    for _ in 0..DEEPEST {
        let own = all.get(&environment);
        let script = own.and_then(|own| own.get("scripts")?.get(name));
        if let Some(script) = script {
            let mut values = vec![script];
            if let Some(overrides) = own.and_then(|own| own.get("overrides")) {
                in_overrides(name, overrides, &mut values);
            }
            return Some(values.into_iter().flat_map(lines_of).collect());
        }
        let is_alone = own
            .and_then(|own| own.get("detached"))
            .is_some_and(|detached| detached.as_bool() == Some(true));
        if is_alone || environment == "default" {
            return None;
        }
        environment = own
            .and_then(|own| own.get("template")?.as_str())
            .unwrap_or("default")
            .to_owned();
    }
    None
}

fn lines_of(script: &toml::Value) -> Vec<String> {
    match script {
        toml::Value::String(line) => vec![line.clone()],
        toml::Value::Array(lines) => lines
            .iter()
            .filter_map(|line| Some(line.as_str()?.to_owned()))
            .collect(),
        _ => Vec::new(),
    }
}

fn pdm_script(name: &str, project: &Project) -> Option<Vec<String>> {
    let whole: toml::Value = toml::from_str(&project.script("pyproject.toml")?).ok()?;
    let all = whole.get("tool")?.get("pdm")?.get("scripts")?;
    let script = all.get(name).filter(|_| name != "_")?;
    let own = |script: &toml::Value| {
        let part = |key: &str| script.get(key);
        part("composite").map_or_else(
            || {
                let run = part("cmd").or_else(|| part("shell")).unwrap_or(script);
                let call = part("call").is_some().then(|| "$call".to_owned());
                vec![call.unwrap_or_else(|| words_of(run))]
            },
            lines_of,
        )
    };
    let hook = |when: &str| all.get(format!("{when}_{name}"));
    let all = [hook("pre"), Some(script), hook("post")];
    Some(all.into_iter().flatten().flat_map(own).collect())
}

fn with_arguments(line: &str, given: &str, appends: bool) -> String {
    let mut out = String::new();
    let mut rest = line;
    let mut is_told = false;
    while let Some((before, after)) = rest.split_once("{args") {
        let Some((otherwise, next)) = after.split_once('}') else {
            break;
        };
        out.push_str(before);
        out.push_str(if given.is_empty() {
            otherwise.trim_start_matches(':')
        } else {
            given
        });
        is_told = true;
        rest = next;
    }
    out.push_str(rest);
    if appends && !is_told && !given.is_empty() {
        out.push(' ');
        out.push_str(given);
    }
    out
}

pub(super) fn risk_of_own_script(
    manager: &str,
    given: &[String],
    project: &Project,
) -> Option<risk::Judged> {
    let skipped = given
        .iter()
        .take_while(|word| word.starts_with(['+', '-']))
        .count();
    let (called, arguments) = given.get(skipped..)?.split_first()?;
    let arguments: Vec<String> = arguments.iter().map(|word| quoted(word)).collect();
    let arguments = arguments.join(" ");
    let is_hatch = manager == "hatch";
    let (environment, name) = called
        .split_once(':')
        .filter(|_| is_hatch)
        .unwrap_or(("default", called));
    let find = |name: &str| {
        if is_hatch {
            hatch_script(name, environment, project)
        } else {
            pdm_script(name, project)
        }
    };
    let lines = find(name)?;
    if arguments.len() > LONGEST || project.is_endless() {
        return Some(Err(risk::TOO_MANY.to_owned()));
    }
    if !project.first_visit(&format!("{manager}:{called} {arguments}")) {
        return Some(Ok(()));
    }
    let project = project.deeper();
    let why = lines.iter().find_map(|line| {
        let line = with_arguments(line, &arguments, !is_hatch);
        let line = line.trim_start_matches("- ");
        let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
        let is_another = first != name && find(first).is_some();
        let line = if is_another && is_hatch {
            format!("hatch run {environment}:{first} {rest}")
        } else if is_another {
            format!("pdm run {first} {rest}")
        } else {
            line.to_owned()
        };
        risk::risk_in(&line, &project)
    });
    Some(risk::judged(why))
}

pub(super) fn risk_of_runner(name: &str, rest: &[String], project: &Project) -> Option<String> {
    let judge = match name {
        "tox" => risk_of_tox,
        "nox" => risk_of_nox,
        "rake" => risk_of_rake,
        "cargo" => risk_of_alias,
        _ => return None,
    };
    let what = format!("{name} {}", rest.join("\0"));
    project.publishes(what, |project| judge(rest, project))
}
