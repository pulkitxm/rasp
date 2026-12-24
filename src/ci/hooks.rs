use std::io::Write as _;
use std::path::Path;

use anyhow::{Context as _, Result};
use toml_edit::{Array, ArrayOfTables, InlineTable, Item, Table, Value};

use super::settings::{File, table};
use crate::hooks::config::HookConfig;

#[derive(Debug)]
struct Check {
    hook: &'static str,
    name: &'static str,
    run: &'static str,
    glob: &'static [&'static str],
    covered_by: &'static [&'static str],
}

const CHECKS: &[Check] = &[
    Check {
        hook: "pre-commit",
        name: "format",
        run: "rasp fmt --check --staged",
        glob: &[],
        covered_by: &["rasp fmt"],
    },
    Check {
        hook: "pre-commit",
        name: "lint",
        run: "rasp lint --staged",
        glob: &[],
        covered_by: &["rasp lint"],
    },
    Check {
        hook: "pre-commit",
        name: "spell",
        run: "rasp spell --staged",
        glob: &[],
        covered_by: &["rasp spell"],
    },
    Check {
        hook: "pre-commit",
        name: "schema",
        run: "rasp schema validate {staged_files}",
        glob: &["**/*.json", "**/*.toml", "**/*.yaml", "**/*.yml"],
        covered_by: &["rasp schema"],
    },
    Check {
        hook: "pre-push",
        name: "local ci",
        run: "rasp ci --push",
        glob: &[],
        covered_by: &["rasp ci", "rasp run"],
    },
];
const HOOKS: &[&str] = &["pre-commit", "pre-push"];
const DEFAULTS: &[&str] = &["fail_fast", "stage_fixed"];

impl Check {
    fn is_covered(&self, hook: Option<&HookConfig>) -> bool {
        hook.is_some_and(|hook| {
            hook.commands
                .iter()
                .any(|command| self.covered_by.iter().any(|run| command.run.contains(run)))
        })
    }

    fn table(&self) -> Table {
        let mut table = Table::new();
        drop(table.insert("name", toml_edit::value(self.name)));
        if !self.glob.is_empty() {
            drop(table.insert(
                "glob",
                toml_edit::value(Array::from_iter(self.glob.iter().copied())),
            ));
        }
        drop(table.insert("run", toml_edit::value(self.run)));
        table
    }

    fn is(&self, name: Option<&str>, run: Option<&str>) -> bool {
        name == Some(self.name) && run == Some(self.run)
    }
}

fn new_hook(name: &str) -> Table {
    let mut hook = Table::new();
    if name == "pre-commit" {
        for key in DEFAULTS {
            drop(hook.insert(key, toml_edit::value(false)));
        }
    } else {
        hook.set_implicit(true);
    }
    hook
}

fn push(commands: &mut Item, check: &Check) -> Result<()> {
    if let Some(list) = commands.as_array_of_tables_mut() {
        list.push(check.table());
        return Ok(());
    }
    commands
        .as_array_mut()
        .context("the commands of a hook in rasp.toml are not a list")?
        .push(Value::InlineTable(check.table().into_inline_table()));
    Ok(())
}

pub(crate) fn add(root: &Path) -> Result<()> {
    let file = File::read(root)?;
    let config = file.config()?;
    let missing: Vec<&Check> = CHECKS
        .iter()
        .filter(|check| !check.is_covered(config.hooks.get(check.hook)))
        .collect();
    let change = file.edited(|document| {
        let hooks = table(document, "hooks", file.name)?;
        for check in &missing {
            let hook = hooks
                .entry(check.hook)
                .or_insert_with(|| Item::Table(new_hook(check.hook)));
            if let Some(inline) = hook.as_inline_table().map(InlineTable::clone) {
                *hook = Item::Table(inline.into_table());
            }
            let hook = hook
                .as_table_mut()
                .with_context(|| format!("hooks.{} is not a table", check.hook))?;
            let commands = hook
                .entry("commands")
                .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
            push(commands, check)?;
        }
        Ok(())
    })?;
    change.write()?;
    let mut out = std::io::stdout().lock();
    for check in CHECKS {
        let is_new = missing.iter().any(|new| new.run == check.run);
        writeln!(
            out,
            "{} {}: {}",
            check.hook,
            if is_new { "runs" } else { "already covers" },
            if is_new { check.run } else { check.name }
        )?;
    }
    Ok(())
}

fn without(commands: &mut Item, checks: &[&Check]) -> bool {
    let is_ours =
        |name: Option<&str>, run: Option<&str>| checks.iter().any(|check| check.is(name, run));
    if let Some(list) = commands.as_array_of_tables_mut() {
        list.retain(|table| {
            !is_ours(
                table.get("name").and_then(Item::as_str),
                table.get("run").and_then(Item::as_str),
            )
        });
        return list.is_empty();
    }
    commands.as_array_mut().is_some_and(|list| {
        list.retain(|value| {
            let field = |key: &str| value.as_inline_table()?.get(key)?.as_str();
            !is_ours(field("name"), field("run"))
        });
        list.is_empty()
    })
}

pub(crate) fn remove(root: &Path) -> Result<()> {
    let file = File::read(root)?;
    let change = file.edited(|document| {
        let Some(hooks) = document.get_mut("hooks").and_then(Item::as_table_mut) else {
            return Ok(());
        };
        for name in HOOKS {
            let checks: Vec<&Check> = CHECKS.iter().filter(|check| check.hook == *name).collect();
            let Some(hook) = hooks.get_mut(name).and_then(Item::as_table_mut) else {
                continue;
            };
            let Some(commands) = hook.get_mut("commands") else {
                continue;
            };
            if !without(commands, &checks) {
                continue;
            }
            drop(hook.remove("commands"));
            let is_ours = hook
                .iter()
                .all(|(key, value)| DEFAULTS.contains(&key) && value.as_bool() == Some(false));
            if is_ours {
                drop(hooks.remove(name));
            }
        }
        if hooks.is_empty() {
            drop(document.remove("hooks"));
        }
        Ok(())
    })?;
    let mut out = std::io::stdout().lock();
    if change.is_empty() {
        writeln!(out, "{} has no local CI hooks", change.shown())?;
    } else {
        change.write()?;
        writeln!(out, "removed the local CI hooks from {}", change.shown())?;
    }
    Ok(())
}
