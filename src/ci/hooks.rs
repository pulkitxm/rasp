use std::io::Write as _;
use std::path::Path;

use anyhow::{Context as _, Result};
use toml_edit::{ArrayOfTables, Item, RawString, Table, TableLike, Value};

use super::settings::{File, notes_above, put_at_end, table};
use crate::config::FILE_NAMES;
use crate::hooks::config::HookConfig;
use crate::hooks::git;

#[derive(Debug)]
struct Check {
    hook: &'static str,
    name: &'static str,
    run: &'static str,
    verb: &'static str,
}

const CHECKS: &[Check] = &[
    Check {
        hook: "pre-commit",
        name: "format",
        run: "rasp fmt --check --staged",
        verb: "fmt",
    },
    Check {
        hook: "pre-commit",
        name: "lint",
        run: "rasp lint --staged",
        verb: "lint",
    },
    Check {
        hook: "pre-commit",
        name: "spell",
        run: "rasp spell --staged",
        verb: "spell",
    },
    Check {
        hook: "pre-commit",
        name: "schema",
        run: "rasp schema validate --staged",
        verb: "schema",
    },
    Check {
        hook: "pre-push",
        name: "local ci",
        run: "rasp ci --push",
        verb: "ci",
    },
];
const HOOKS: &[&str] = &["pre-commit", "pre-push"];
const DEFAULTS: &[&str] = &["fail_fast", "stage_fixed"];

fn does(command: &str, verb: &str) -> bool {
    command.split(['&', '|', ';', '\n']).any(|part| {
        let mut words = part.split_whitespace().skip_while(|word| *word != "rasp");
        let given: Vec<&str> = words.by_ref().skip(1).collect();
        if verb == "ci" {
            return match given.as_slice() {
                ["ci", rest @ ..] => {
                    !rest.iter().any(|word| word.starts_with("--job"))
                        && rest.first().is_none_or(|word| word.starts_with('-'))
                }
                ["run", rest @ ..] => rest.contains(&"ci"),
                _ => false,
            };
        }
        let Some((first, rest)) = given.split_first() else {
            return false;
        };
        let rest = rest.strip_prefix(&["validate"]).unwrap_or(rest);
        *first == verb
            && rest
                .iter()
                .all(|word| word.starts_with('-') || word.starts_with('{'))
    })
}

impl Check {
    fn is_covered(&self, hook: Option<&HookConfig>, place: &str) -> bool {
        hook.is_some_and(|hook| {
            hook.commands.iter().any(|command| {
                let root = command.root.as_deref().unwrap_or_default();
                let is_narrowed = command.skip.is_some()
                    || command.regex.is_some()
                    || command.exclude_regex.is_some()
                    || [&command.glob, &command.shebang, &command.exclude]
                        .iter()
                        .any(|list| !list.is_empty());
                let wanted = if self.verb == "ci" { place } else { "" };
                does(&command.run, self.verb) && !is_narrowed && root == wanted
            })
        })
    }

    fn table(&self, place: &str) -> Table {
        let mut table = Table::new();
        drop(table.insert("name", toml_edit::value(self.name)));
        if self.verb == "ci" && !place.is_empty() {
            drop(table.insert("root", toml_edit::value(place)));
            drop(table.insert("always_run", toml_edit::value(true)));
        }
        drop(table.insert("run", toml_edit::value(self.run)));
        table
    }

    fn wrote(&self, entry: &dyn TableLike, text: &str, place: &str) -> bool {
        let own = self.table(place);
        let is_same = |(key, value): (&str, &Item)| {
            entry.get(key).is_some_and(|given| {
                given.as_str() == value.as_str() && given.as_bool() == value.as_bool()
            })
        };
        own.iter().count() == entry.iter().count() && own.iter().all(is_same) && !text.contains('#')
    }
}

fn place_of(top: &Path, from: &Path) -> String {
    let (top, from) = (git::real(top), git::real(from));
    from.ancestors()
        .take_while(|folder| *folder != top)
        .find(|folder| FILE_NAMES.iter().any(|name| folder.join(name).is_file()))
        .and_then(|folder| folder.strip_prefix(&top).ok())
        .map_or_default(|place| place.to_string_lossy().replace('\\', "/"))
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

fn push(commands: &mut Item, check: &Check, place: &str) -> Result<()> {
    if let Some(list) = commands.as_array_of_tables_mut() {
        list.push(check.table(place));
        return Ok(());
    }
    commands
        .as_array_mut()
        .context("the commands of a hook in rasp.toml are not a list")?
        .push(Value::InlineTable(check.table(place).into_inline_table()));
    Ok(())
}

pub(crate) fn add(root: &Path, from: &Path) -> Result<()> {
    let place = &place_of(root, from);
    let file = File::read(root)?;
    let config = file.config()?;
    let missing: Vec<&Check> = CHECKS
        .iter()
        .filter(|check| !check.is_covered(config.hooks.get(check.hook), place))
        .collect();
    let change = file.edited(|document| {
        let hooks = table(document, "hooks", file.name)?;
        for check in &missing {
            let hook = hooks
                .entry(check.hook)
                .or_insert_with(|| Item::Table(new_hook(check.hook)));
            if let Some(inline) = hook.as_inline_table().cloned() {
                *hook = Item::Table(inline.into_table());
            }
            let hook = hook
                .as_table_mut()
                .with_context(|| format!("hooks.{} is not a table", check.hook))?;
            let commands = hook
                .entry("commands")
                .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
            push(commands, check, place)?;
        }
        Ok(())
    })?;
    change.write()?;
    let mut out = std::io::stdout().lock();
    if !missing.is_empty() {
        writeln!(
            out,
            "wrote the hooks to {}",
            root.join(change.shown()).display()
        )?;
    }
    for check in CHECKS {
        let is_new = missing.iter().any(|new| new.run == check.run);
        let within = if check.verb == "ci" && !place.is_empty() {
            format!(" in {place}")
        } else {
            String::new()
        };
        writeln!(
            out,
            "{} {}: {}{within}",
            check.hook,
            if is_new { "runs" } else { "already covers" },
            if is_new { check.run } else { check.name }
        )?;
    }
    Ok(())
}

fn without(commands: &mut Item, checks: &[&Check], place: &str, kept: &mut String) -> bool {
    if let Some(list) = commands.as_array_of_tables_mut() {
        list.retain(|table| {
            let text = table.to_string();
            let is_ours = checks.iter().any(|check| check.wrote(table, &text, place));
            if is_ours {
                kept.push_str(&notes_above(table));
            }
            !is_ours
        });
        return list.is_empty();
    }
    let Some(list) = commands.as_array_mut() else {
        return false;
    };
    let mut at = 0;
    while let Some(value) = list.get(at) {
        let is_ours = value.as_inline_table().is_some_and(|table| {
            let mut bare = table.clone();
            bare.decor_mut().clear();
            let text = bare.to_string();
            checks.iter().any(|check| check.wrote(table, &text, place))
        });
        if !is_ours {
            at += 1;
            continue;
        }
        let removed = list.remove(at);
        let above = text_of(removed.decor().prefix()) + &text_of(removed.decor().suffix());
        if let Some(next) = list.get_mut(at) {
            let joined = joined(&above, &text_of(next.decor().prefix()));
            next.decor_mut().set_prefix(joined);
        } else {
            let joined = joined(&above, &text_of(Some(list.trailing())));
            list.set_trailing(joined);
        }
    }
    if list.is_empty() {
        for line in text_of(Some(list.trailing())).lines() {
            if line.trim_start().starts_with('#') {
                kept.push_str(line.trim());
                kept.push('\n');
            }
        }
    }
    list.is_empty()
}

fn text_of(text: Option<&RawString>) -> String {
    text.and_then(RawString::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn joined(above: &str, below: &str) -> String {
    if above.contains('#') || below.contains('#') {
        above.to_owned() + below.trim_start()
    } else {
        below.to_owned()
    }
}

fn pushes_of_others(hooks: &Table, place: &str) -> Vec<String> {
    let Some(commands) = hooks.get("pre-push").and_then(|hook| hook.get("commands")) else {
        return Vec::new();
    };
    let mut entries: Vec<&dyn TableLike> = Vec::new();
    if let Some(list) = commands.as_array_of_tables() {
        entries.extend(list.iter().map(|table| -> &dyn TableLike { table }));
    }
    if let Some(list) = commands.as_array() {
        let tables = list.iter().filter_map(Value::as_inline_table);
        entries.extend(tables.map(|table| -> &dyn TableLike { table }));
    }
    let field = |entry: &dyn TableLike, key: &str| {
        let value = entry.get(key).and_then(Item::as_str);
        value.unwrap_or_default().to_owned()
    };
    entries
        .into_iter()
        .filter(|entry| does(&field(*entry, "run"), "ci"))
        .map(|entry| field(entry, "root"))
        .filter(|root| root != place)
        .collect()
}

pub(crate) fn remove(root: &Path, from: &Path) -> Result<bool> {
    let place = &place_of(root, from);
    let file = File::read(root)?;
    let mut kept = String::new();
    let mut others = Vec::new();
    let change = file.edited(|document| {
        let Some(hooks) = document.get_mut("hooks").and_then(Item::as_table_mut) else {
            return Ok(());
        };
        others = pushes_of_others(hooks, place);
        for name in HOOKS {
            let checks: Vec<&Check> = CHECKS
                .iter()
                .filter(|check| check.hook == *name)
                .filter(|check| check.verb == "ci" || others.is_empty())
                .collect();
            let Some(hook) = hooks.get_mut(name).and_then(Item::as_table_mut) else {
                continue;
            };
            let above = notes_above(hook);
            let Some(commands) = hook.get_mut("commands") else {
                continue;
            };
            let mut inside = String::new();
            let is_empty = without(commands, &checks, place, &mut inside);
            if is_empty {
                drop(hook.remove("commands"));
            }
            let is_gone = is_empty
                && !hook.to_string().contains('#')
                && hook
                    .iter()
                    .all(|(key, value)| DEFAULTS.contains(&key) && value.as_bool() == Some(false));
            if is_gone {
                kept.push_str(&above);
                drop(hooks.remove(name));
            }
            kept.push_str(&inside);
        }
        if hooks.is_empty() && hooks.is_implicit() {
            kept.insert_str(0, &notes_above(hooks));
            drop(document.remove("hooks"));
        }
        put_at_end(document, &kept);
        Ok(())
    })?;
    let mut out = std::io::stdout().lock();
    if change.is_empty() {
        writeln!(out, "{} has no local CI hooks to remove", change.shown())?;
    } else {
        change.write()?;
        writeln!(
            out,
            "removed the local CI hooks from {}",
            root.join(change.shown()).display()
        )?;
    }
    let after = change.config()?;
    for check in CHECKS {
        let commands = after.hooks.get(check.hook).map_or_default(|hook| {
            hook.commands
                .iter()
                .filter(|command| command.run == check.run)
                .collect::<Vec<_>>()
        });
        for command in commands {
            let folder = command.root.as_deref().unwrap_or_default();
            let why = if others
                .iter()
                .any(|other| check.verb != "ci" || other == folder)
            {
                let names: Vec<&str> = others.iter().map(|name| shown(name)).collect();
                format!("it belongs to the project in {}", names.join(", "))
            } else {
                "it has settings or comments of your own; delete it by hand".to_owned()
            };
            writeln!(out, "kept `{}` in {}: {why}", check.run, check.hook)?;
        }
    }
    Ok(!change.is_empty())
}

const fn shown(place: &str) -> &str {
    if place.is_empty() {
        "the top folder"
    } else {
        place
    }
}

#[cfg(test)]
mod tests {
    use super::does;

    #[test]
    fn only_a_whole_run_covers_a_check() {
        for (command, verb) in [
            ("rasp ci", "ci"),
            ("rasp ci --push", "ci"),
            ("npm test && rasp run ci --affected main", "ci"),
            ("rasp fmt --staged", "fmt"),
            ("rasp lint {staged_files}", "lint"),
            ("rasp schema validate --staged", "schema"),
        ] {
            assert!(does(command, verb), "{command}");
        }
        for (command, verb) in [
            ("rasp run docs", "ci"),
            ("rasp ci --job unit", "ci"),
            ("rasp ci import", "ci"),
            ("echo rasp ci-notes", "ci"),
            ("rasp lint docs", "lint"),
            ("rasp fmt", "lint"),
        ] {
            assert!(!does(command, verb), "{command}");
        }
    }
}
