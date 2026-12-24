use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value};

use super::Imported;
use crate::ci::settings::{Change, File, table};
use crate::config::Config;
use crate::pipeline::config::{DEFAULT_PIPELINE, Shell, Task};

#[derive(Debug)]
pub(super) struct Target {
    file: File,
    config: Config,
    taken: BTreeSet<String>,
}

impl Target {
    pub(super) fn read(root: &Path) -> Result<Self> {
        let file = File::read(root)?;
        let config = file.config()?;
        if config
            .tasks
            .get(DEFAULT_PIPELINE)
            .is_some_and(|task| task.source.is_none())
        {
            bail!(
                "{} has a task named `{DEFAULT_PIPELINE}`, the name of the pipeline to import into; rename the task first",
                file.name
            );
        }
        let taken = config
            .tasks
            .iter()
            .filter(|(_, task)| task.source.is_none())
            .map(|(name, _)| name)
            .chain(config.pipelines.keys())
            .cloned()
            .chain(std::iter::once(DEFAULT_PIPELINE.to_owned()))
            .collect();
        Ok(Self {
            file,
            config,
            taken,
        })
    }

    pub(super) const fn taken(&self) -> &BTreeSet<String> {
        &self.taken
    }

    fn still_used(&self, imported: &Imported) -> BTreeSet<String> {
        let mut used: BTreeSet<String> = self
            .config
            .tasks
            .values()
            .filter(|task| task.source.is_none())
            .flat_map(|task| task.deps.iter())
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
            self.config
                .tasks
                .get(name)
                .is_some_and(|task| task.source.is_some())
                && !imported.tasks.iter().any(|(new, _)| new == name)
        });
        used
    }

    pub(super) fn with(&self, imported: &Imported) -> Result<Change> {
        let kept = self.still_used(imported);
        let owned: BTreeSet<&String> = self
            .config
            .tasks
            .iter()
            .filter(|(_, task)| task.source.is_some())
            .map(|(name, _)| name)
            .collect();
        let change = self.file.edited(|document| {
            let tasks = table(document, "tasks", self.file.name)?;
            for name in owned.iter().filter(|name| !kept.contains(**name)) {
                if !imported.tasks.iter().any(|(new, _)| new == *name) {
                    drop(tasks.remove(name));
                }
            }
            for (name, task) in &imported.tasks {
                if self.config.tasks.get(name) == Some(task) {
                    continue;
                }
                let mut written = written(task)?;
                if let Some(old) = tasks.get(name).and_then(Item::as_table) {
                    *written.decor_mut() = old.decor().clone();
                    written.set_position(old.position());
                }
                drop(tasks.insert(name, Item::Table(written)));
            }
            self.pipeline(document, imported, &owned)
        })?;
        let config = change.config()?;
        for (name, task) in &imported.tasks {
            if config.tasks.get(name) != Some(task) {
                bail!(
                    "the task {name} does not survive a round trip through {}; nothing was written",
                    self.file.name
                );
            }
        }
        Ok(change)
    }

    fn pipeline(
        &self,
        document: &mut DocumentMut,
        imported: &Imported,
        owned: &BTreeSet<&String>,
    ) -> Result<()> {
        let old = self.config.pipelines.get(DEFAULT_PIPELINE);
        let mut names: Vec<String> = old
            .map_or_default(|old| old.tasks.clone())
            .into_iter()
            .filter(|name| !owned.contains(name))
            .collect();
        for name in &imported.pipeline {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        let pipelines = table(document, "pipelines", self.file.name)?;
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
                    self.file.name
                )
            })?;
        if old.is_none_or(|old| old.tasks != names) {
            let mut listed = Value::from(Array::from_iter(names));
            if let Some(old) = pipeline.get("tasks").and_then(Item::as_value) {
                *listed.decor_mut() = old.decor().clone();
            }
            drop(pipeline.insert("tasks", Item::Value(listed)));
        }
        if imported.one_at_a_time && old.is_none_or(|old| old.parallel.is_none()) {
            drop(pipeline.insert("parallel", toml_edit::value(1)));
        }
        Ok(())
    }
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
