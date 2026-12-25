use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value};

use super::{Imported, Origin};
use crate::config::{Config, FILE_NAMES};
use crate::pipeline::config::{DEFAULT_PIPELINE, Shell, Task};
use crate::pipeline::validate;

const BOM: &str = "\u{feff}";
const END: &str = "[rasp-ci-import-end-of-file]\n";

#[derive(Debug)]
pub(super) struct Target {
    root: PathBuf,
    name: &'static str,
    before: String,
    config: Config,
    owned: BTreeSet<String>,
    taken: BTreeSet<String>,
}

#[derive(Debug)]
pub(super) struct Change {
    root: PathBuf,
    name: &'static str,
    before: String,
    after: String,
}

impl Target {
    pub(super) fn allow(&self) -> Vec<String> {
        self.config.ci.allow.clone()
    }

    pub(super) fn read(root: &Path, origins: &[Origin]) -> Result<Self> {
        let name = FILE_NAMES
            .into_iter()
            .find(|name| root.join(name).is_file())
            .unwrap_or("rasp.toml");
        let path = root.join(name);
        let before = if path.is_file() {
            std::fs::read_to_string(&path).with_context(|| format!("cannot read {name}"))?
        } else {
            String::new()
        };
        let config = Config::parse(before.trim_start_matches(BOM), &path)?;
        if config
            .tasks
            .get(DEFAULT_PIPELINE)
            .is_some_and(|task| task.source.is_none())
        {
            bail!(
                "{name} has a task named `{DEFAULT_PIPELINE}`, the name of the pipeline to import into; rename the task first"
            );
        }
        let owned: BTreeSet<String> = config
            .tasks
            .iter()
            .filter(|(_, task)| {
                task.source
                    .as_ref()
                    .is_some_and(|source| origins.iter().any(|origin| origin.made(source)))
            })
            .map(|(name, _)| name.clone())
            .collect();
        let taken = config
            .tasks
            .keys()
            .filter(|name| !owned.contains(*name))
            .chain(config.pipelines.keys())
            .cloned()
            .chain(std::iter::once(DEFAULT_PIPELINE.to_owned()))
            .collect();
        Ok(Self {
            root: root.to_path_buf(),
            name,
            before,
            config,
            owned,
            taken,
        })
    }

    pub(super) fn has_owned(&self) -> bool {
        !self.owned.is_empty()
    }

    pub(super) const fn taken(&self) -> &BTreeSet<String> {
        &self.taken
    }

    pub(super) fn own(&self) -> BTreeSet<String> {
        self.config
            .pipelines
            .get(DEFAULT_PIPELINE)
            .into_iter()
            .flat_map(|pipeline| &pipeline.tasks)
            .filter(|name| {
                self.config
                    .tasks
                    .get(*name)
                    .is_some_and(|task| task.source.is_none())
            })
            .cloned()
            .collect()
    }

    fn still_used(&self, imported: &Imported) -> BTreeSet<String> {
        let mut used: BTreeSet<String> = self
            .config
            .tasks
            .iter()
            .filter(|(name, _)| !self.owned.contains(*name))
            .flat_map(|(_, task)| task.deps.iter())
            .chain(
                self.config
                    .pipelines
                    .iter()
                    .filter(|(name, _)| *name != DEFAULT_PIPELINE)
                    .flat_map(|(_, pipeline)| pipeline.tasks.iter()),
            )
            .map(|name| {
                name.trim_start_matches('^')
                    .split('#')
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect();
        let mut queue: Vec<String> = used.iter().cloned().collect();
        while let Some(name) = queue.pop() {
            for dep in self
                .config
                .tasks
                .get(&name)
                .into_iter()
                .flat_map(|task| &task.deps)
            {
                if used.insert(dep.clone()) {
                    queue.push(dep.clone());
                }
            }
        }
        used.retain(|name| {
            self.owned.contains(name) && !imported.tasks.iter().any(|(new, _)| new == name)
        });
        used
    }

    pub(super) fn with(&self, imported: &Imported) -> Result<Change> {
        let has_bom = self.before.starts_with(BOM);
        let has_crlf = self.before.contains("\r\n");
        let text = self.before.trim_start_matches(BOM).replace("\r\n", "\n");
        let mut document: DocumentMut = if text.trim_end().is_empty() {
            DocumentMut::new()
        } else {
            format!("{}\n{END}", text.trim_end())
                .parse()
                .with_context(|| format!("invalid {}", self.name))?
        };
        let kept = self.still_used(imported);
        let mut comments = String::new();
        let tasks = table(&mut document, "tasks", self.name)?;
        for name in self.owned.iter().filter(|name| !kept.contains(*name)) {
            if !imported.tasks.iter().any(|(new, _)| new == name)
                && let Some(old) = tasks.remove(name)
            {
                comments.push_str(&comments_of(&old));
            }
        }
        for (name, task) in &imported.tasks {
            if self.config.tasks.get(name) == Some(task) {
                continue;
            }
            let mut written = written(task)?;
            if let Some(old) = tasks.get(name).and_then(Item::as_table) {
                keep_comments(old, &mut written);
            }
            drop(tasks.insert(name, Item::Table(written)));
        }
        self.pipeline(&mut document, imported)?;
        if !comments.is_empty()
            && let Some(end) = document
                .get_mut(END.trim_matches(['[', ']', '\n']))
                .and_then(Item::as_table_mut)
        {
            let before = end
                .decor()
                .prefix()
                .and_then(|prefix| prefix.as_str())
                .unwrap_or_default()
                .to_owned();
            end.decor_mut().set_prefix(format!("{before}\n{comments}"));
        }
        let mut after = document.to_string().replace(END, "");
        if !after.ends_with('\n') {
            after.push('\n');
        }
        let after = if text.is_empty() {
            after.trim_start_matches('\n').to_owned()
        } else {
            after
        };
        let after = crate::agents::setup::keep_formatted(&self.root, self.name, &text, after);
        let after = if has_crlf {
            after.replace('\n', "\r\n")
        } else {
            after
        };
        let after = if has_bom {
            format!("{BOM}{after}")
        } else {
            after
        };
        let config = Config::parse(after.trim_start_matches(BOM), &self.root.join(self.name))
            .context("the imported tasks do not make a valid rasp.toml; nothing was written")?;
        if let Err(why) = validate(&config)
            && validate(&self.config).is_ok()
        {
            bail!(
                "rasp could not run the {} this import makes ({why:#}); nothing was written",
                self.name
            );
        }
        for (name, task) in &imported.tasks {
            if config.tasks.get(name) != Some(task) {
                bail!(
                    "the task {name} does not survive a round trip through {}; nothing was written",
                    self.name
                );
            }
        }
        Ok(Change {
            root: self.root.clone(),
            name: self.name,
            before: self.before.clone(),
            after,
        })
    }

    fn pipeline(&self, document: &mut DocumentMut, imported: &Imported) -> Result<()> {
        let old = self.config.pipelines.get(DEFAULT_PIPELINE);
        let mut names: Vec<String> = old
            .map_or_default(|old| old.tasks.clone())
            .into_iter()
            .filter(|name| !self.owned.contains(name))
            .collect();
        for name in &imported.pipeline {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        let pipelines = table(document, "pipelines", self.name)?;
        if names.is_empty() {
            drop(pipelines.remove(DEFAULT_PIPELINE));
            return Ok(());
        }
        if pipelines.get(DEFAULT_PIPELINE).is_none() {
            let mut pipeline = Table::new();
            drop(pipeline.insert(
                "description",
                toml_edit::value("What the hosted CI runs, on this machine"),
            ));
            drop(pipeline.insert("fail_fast", toml_edit::value(false)));
            drop(pipelines.insert(DEFAULT_PIPELINE, Item::Table(pipeline)));
        }
        let pipeline = pipelines
            .get_mut(DEFAULT_PIPELINE)
            .and_then(Item::as_table_like_mut)
            .with_context(|| {
                format!(
                    "pipelines.{DEFAULT_PIPELINE} in {} is not a table",
                    self.name
                )
            })?;
        if old.is_none_or(|old| old.tasks != names) {
            if let Some(listed) = pipeline.get_mut("tasks").and_then(Item::as_array_mut) {
                relist(listed, &names);
            } else {
                drop(pipeline.insert("tasks", Item::Value(Value::from(Array::from_iter(names)))));
            }
        }
        if imported.one_at_a_time && old.is_none_or(|old| old.parallel.is_none()) {
            drop(pipeline.insert("parallel", toml_edit::value(1)));
        }
        Ok(())
    }
}

fn relist(listed: &mut Array, names: &[String]) {
    let before = std::mem::replace(listed, Array::new());
    listed.set_trailing_comma(before.trailing_comma());
    *listed.decor_mut() = before.decor().clone();
    let trailing = before.trailing().as_str().unwrap_or_default().to_owned();
    let mut carried = String::new();
    for value in &before {
        let prefix = value
            .decor()
            .prefix()
            .and_then(|prefix| prefix.as_str())
            .unwrap_or_default();
        let is_kept = value
            .as_str()
            .is_some_and(|name| names.iter().any(|wanted| wanted == name));
        if is_kept {
            let mut value = value.clone();
            if !carried.is_empty() {
                value
                    .decor_mut()
                    .set_prefix(after_comments(&carried, prefix));
                carried.clear();
            }
            listed.push_formatted(value);
        } else if let Some((comments, _)) = prefix
            .rsplit_once('\n')
            .filter(|(comments, _)| comments.contains('#'))
        {
            carried.push_str(comments);
        }
    }
    listed.set_trailing(if carried.is_empty() {
        trailing
    } else {
        after_comments(&carried, &trailing)
    });
    let decor = listed
        .get(listed.len().saturating_sub(1))
        .and_then(|last| last.decor().prefix())
        .and_then(|prefix| prefix.as_str())
        .and_then(|prefix| prefix.rsplit_once('\n'))
        .map(|(_, indent)| format!("\n{indent}"));
    for name in names {
        if listed.iter().any(|value| value.as_str() == Some(name)) {
            continue;
        }
        if let Some(prefix) = &decor {
            listed.push_formatted(Value::from(name.as_str()).decorated(prefix.as_str(), ""));
        } else {
            listed.push(name.as_str());
        }
    }
}

fn after_comments(comments: &str, text: &str) -> String {
    let is_apart = text.starts_with('\n') || text.trim_start().starts_with('#');
    let line = if is_apart { "" } else { "\n" };
    format!("{comments}{line}{text}")
}

fn comment_lines(text: Option<&toml_edit::RawString>) -> String {
    text.and_then(|text| text.as_str())
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('#'))
        .fold(String::new(), |all, line| all + line + "\n")
}

fn comments_of(item: &Item) -> String {
    let Some(table) = item.as_table() else {
        return String::new();
    };
    let mut found = comment_lines(table.decor().prefix());
    found.push_str(&comment_lines(table.decor().suffix()));
    for (key, item) in table {
        let above = table.key(key).and_then(|key| key.leaf_decor().prefix());
        found.push_str(&comment_lines(above));
        let beside = item.as_value().and_then(|value| value.decor().suffix());
        found.push_str(&comment_lines(beside));
    }
    found
}

fn keep_comments(old: &Table, written: &mut Table) {
    *written.decor_mut() = old.decor().clone();
    written.set_position(old.position());
    let mut lost = String::new();
    for (name, item) in old {
        let above = old.key(name).map(|key| key.leaf_decor().clone());
        let beside = item.as_value().map(|value| value.decor().clone());
        if let Some((mut key, value)) = written.get_key_value_mut(name) {
            if let Some(above) = above {
                *key.leaf_decor_mut() = above;
            }
            if let (Some(beside), Some(value)) = (beside, value.as_value_mut()) {
                *value.decor_mut() = beside;
            }
        } else {
            lost.push_str(&comment_lines(
                above.as_ref().and_then(|decor| decor.prefix()),
            ));
            lost.push_str(&comment_lines(
                beside.as_ref().and_then(|decor| decor.suffix()),
            ));
        }
    }
    if !lost.is_empty() {
        let before = written
            .decor()
            .prefix()
            .and_then(|prefix| prefix.as_str())
            .unwrap_or("\n")
            .to_owned();
        written.decor_mut().set_prefix(format!("{before}{lost}"));
    }
}

fn table<'a>(document: &'a mut DocumentMut, key: &str, file: &str) -> Result<&'a mut Table> {
    let item = document.entry(key).or_insert_with(|| {
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    });
    if let Some(inline) = item.as_inline_table() {
        let comment = comment_lines(inline.decor().suffix());
        let mut table = inline.clone().into_table();
        if !comment.is_empty() {
            table
                .decor_mut()
                .set_suffix(format!(" {}", comment.trim_end()));
            table.set_implicit(false);
        }
        *item = Item::Table(table);
    }
    item.as_table_mut()
        .with_context(|| format!("{key} in {file} is not a table"))
}

fn script(text: &str) -> Result<Item> {
    let is_plain = text.contains('\n')
        && !text.contains("'''")
        && !text.ends_with('\'')
        && !text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t');
    if !is_plain {
        return Ok(toml_edit::value(text));
    }
    let value: Value = format!("'''\n{text}'''")
        .parse()
        .context("cannot write the script as TOML")?;
    Ok(Item::Value(value))
}

fn written(task: &Task) -> Result<Table> {
    let mut table = Table::new();
    let mut put = |key: &str, item: Item| drop(table.insert(key, item));
    let list = |items: &[String]| toml_edit::value(Array::from_iter(items.iter().cloned()));
    if let Some(description) = &task.description {
        put("description", toml_edit::value(description));
    }
    if let Some(source) = &task.source {
        put("source", toml_edit::value(source));
    }
    if task.setup {
        put("setup", toml_edit::value(true));
    }
    if !task.deps.is_empty() {
        put("deps", list(&task.deps));
    }
    if let Some(inputs) = &task.inputs {
        put("inputs", list(inputs));
    }
    if !task.creates.is_empty() {
        put("creates", list(&task.creates));
    }
    if !task.outputs.is_empty() {
        put("outputs", list(&task.outputs));
    }
    if let Some(cache) = task.cache {
        put("cache", toml_edit::value(cache));
    }
    if !task.env.is_empty() {
        let mut env = InlineTable::new();
        for (name, value) in &task.env {
            drop(env.insert(name, value.into()));
        }
        put("env", toml_edit::value(env));
    }
    if !task.pass_env.is_empty() {
        put("pass_env", list(&task.pass_env));
    }
    if let Some(shell) = task.shell {
        put(
            "shell",
            toml_edit::value(match shell {
                Shell::Sh => "sh",
                Shell::Bash => "bash",
                Shell::Pwsh => "pwsh",
            }),
        );
    }
    if let Some(run) = &task.run {
        put("run", script(run)?);
    }
    Ok(table)
}

impl Change {
    pub(super) const fn shown(&self) -> &'static str {
        self.name
    }

    pub(super) fn is_empty(&self) -> bool {
        self.before == self.after
    }

    pub(super) fn diff(&self) -> String {
        crate::fmt::unified_diff(self.name, &self.before, &self.after)
    }

    pub(super) fn write(&self) -> Result<()> {
        if self.is_empty() {
            return Ok(());
        }
        let path = self.root.join(self.name);
        if std::fs::metadata(&path).is_ok_and(|file| file.permissions().readonly()) {
            bail!("{} is read-only; nothing was written", self.name);
        }
        crate::write::replace(&path, &self.after)
            .with_context(|| format!("cannot write {}", self.name))
    }
}
