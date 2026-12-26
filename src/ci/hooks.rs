use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::Path;

use anyhow::{Context as _, Result};
use toml_edit::{ArrayOfTables, Item, RawString, Table, TableLike, Value};

use super::settings::{File, close_up, expand, notes_above, put_at_end, table};
use crate::config::{Config, FILE_NAMES};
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
        run: PUSH_CHECK,
        verb: "ci",
    },
];
pub(crate) const PUSH_CHECK: &str = "rasp ci --push";
pub(crate) const ONCE_MOVED: &str = "when it moved, run `rasp hooks install --local-ci` in its new folder, then delete what is left of the old one in rasp.toml by hand";
const HOOKS: &[&str] = &["pre-commit", "pre-push"];
const DEFAULTS: &[&str] = &["fail_fast", "stage_fixed"];

fn does(command: &str, verb: &str) -> bool {
    const HARMLESS: &[&str] = &[
        "--check",
        "--fail-fast",
        "--fix",
        "--force",
        "--no-cache",
        "--no-fail-fast",
        "--parallel",
        "--push",
        "--record",
        "--staged",
        "--verbose",
        "-j",
        "-v",
        "{files}",
        "{staged_files}",
    ];
    let parts: Vec<Vec<&str>> = command
        .split("&&")
        .map(|part| {
            let words = part.split_whitespace();
            words.skip_while(|word| word.contains('=')).collect()
        })
        .collect();
    let is_plain = !command.replace("&&", "").contains('&')
        && !command.contains(['|', ';', '\n', '`', '$', '(', '!', '"', '\''])
        && !parts
            .iter()
            .any(|words| matches!(words.first(), Some(&("cd" | "pushd" | "exit"))));
    is_plain
        && parts.iter().any(|words| {
            let ["rasp", given @ ..] = words.as_slice() else {
                return false;
            };
            let rest = match (verb, given) {
                ("ci", ["ci", rest @ ..] | ["run", "ci", rest @ ..])
                | ("schema", ["schema", "validate", rest @ ..]) => rest,
                (_, [first, rest @ ..]) if verb != "ci" && *first == verb => rest,
                _ => return false,
            };
            rest.iter()
                .all(|word| HARMLESS.contains(word) || word.parse::<usize>().is_ok())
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
                does(&command.run, self.verb) && !is_narrowed && root == place
            })
        })
    }

    fn table(&self, place: &str) -> Table {
        let mut table = Table::new();
        drop(table.insert("name", toml_edit::value(self.name)));
        if !place.is_empty() {
            drop(table.insert("root", toml_edit::value(place)));
            if self.verb == "ci" {
                drop(table.insert("always_run", toml_edit::value(true)));
            }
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
    let list = commands
        .as_array_mut()
        .context("the commands of a hook in rasp.toml are not a list")?;
    let trailing = text_of(Some(list.trailing()));
    let mut entry = Value::InlineTable(check.table(place).into_inline_table());
    let end = list.len().checked_sub(1).and_then(|at| list.get_mut(at));
    let indent = end.as_ref().map_or_else(
        || "  ".to_owned(),
        |end| {
            let above = text_of(end.decor().prefix());
            let indent = above.rsplit_once('\n').map(|(_, indent)| indent.to_owned());
            indent.unwrap_or_else(|| "  ".to_owned())
        },
    );
    let behind = end.map_or_default(|end| {
        let behind = text_of(end.decor().suffix());
        end.decor_mut().set_suffix("");
        behind
    });
    let between = behind + &trailing;
    if between.contains('\n') {
        let above = between.trim_end();
        entry.decor_mut().set_prefix(format!("{above}\n{indent}"));
        list.set_trailing("\n");
        list.set_trailing_comma(true);
        list.push_formatted(entry);
    } else {
        list.push(entry);
    }
    Ok(())
}

pub(crate) fn is_gone(top: &Path, folder: &str) -> bool {
    let files = FILE_NAMES.map(|name| format!("{folder}/{name}"));
    !folder.is_empty()
        && !files.iter().any(|file| top.join(file).is_file())
        && git::text(top, &["ls-files", "--", &files[0], &files[1]])
            .is_ok_and(|tracked| tracked.is_empty())
}

fn take_out(hooks: &mut Table, is_wanted: &dyn Fn(&str) -> bool) -> String {
    let mut kept = String::new();
    for name in HOOKS {
        let is_ours = |entry: &dyn TableLike, text: &str| {
            let folder = entry.get("root").and_then(Item::as_str).unwrap_or_default();
            is_wanted(folder)
                && CHECKS
                    .iter()
                    .any(|check| check.hook == *name && check.wrote(entry, text, folder))
        };
        let Some(item) = hooks.get_mut(name) else {
            continue;
        };
        let mut changed = item.clone();
        expand(&mut changed);
        let Some(hook) = changed.as_table_mut() else {
            continue;
        };
        let above = notes_above(hook);
        let (removed, inside) = take_from(hook, &is_ours);
        if removed == 0 {
            continue;
        }
        let text = hook.to_string() + &text_of(hook.decor().suffix());
        let is_new = hook.len() == DEFAULTS.len() || hook.is_empty() && hook.is_implicit();
        let is_gone = is_new
            && !text.contains('#')
            && hook
                .iter()
                .all(|(key, value)| DEFAULTS.contains(&key) && value.as_bool() == Some(false));
        *item = changed;
        close_up(hooks, name);
        if is_gone {
            kept.push_str(&above);
            drop(hooks.remove(name));
        }
        kept.push_str(&inside);
    }
    kept
}

pub(crate) fn add(root: &Path, from: &Path) -> Result<()> {
    let place = &place_of(root, from);
    let file = File::read(root)?;
    let config = file.config()?;
    let missing: Vec<&Check> = CHECKS
        .iter()
        .filter(|check| !check.is_covered(config.hooks.get(check.hook), place))
        .collect();
    let gone = gone_in(&config, root);
    let is_first = !written(&config).any(|(_, folder)| folder == place);
    let change = file.edited(|document| {
        let hooks = table(document, "hooks", file.name)?;
        let kept = take_out(hooks, &|folder| is_first && gone.contains(folder));
        for check in &missing {
            let hook = hooks
                .entry(check.hook)
                .or_insert_with(|| Item::Table(new_hook(check.hook)));
            expand(hook);
            close_up(hooks, check.hook);
            let hook = hooks
                .get_mut(check.hook)
                .context("the hook is gone")?
                .as_table_mut()
                .with_context(|| format!("hooks.{} is not a table", check.hook))?;
            let commands = hook
                .entry("commands")
                .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
            push(commands, check, place)?;
        }
        put_at_end(document, &kept);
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
        let within = if place.is_empty() {
            String::new()
        } else {
            format!(" in {place}")
        };
        writeln!(
            out,
            "{} {}: {}{within}",
            check.hook,
            if is_new { "runs" } else { "already covers" },
            if is_new { check.run } else { check.name }
        )?;
    }
    let left = gone_in(&change.config()?, root);
    for folder in gone.difference(&left) {
        writeln!(
            out,
            "removed the hooks for {folder}, where no project is left; when it moved, run this in its new folder too"
        )?;
    }
    for folder in &left {
        writeln!(
            out,
            "kept the hooks for {folder}, where no project is left; {ONCE_MOVED}"
        )?;
    }
    Ok(())
}

fn written(config: &Config) -> impl Iterator<Item = (&'static str, &str)> {
    CHECKS.iter().flat_map(|check| {
        let hook = config.hooks.get(check.hook);
        let commands = hook.map_or_default(|hook| hook.commands.as_slice());
        let ours = commands.iter().filter(|command| command.run == check.run);
        ours.map(|command| (check.run, command.root.as_deref().unwrap_or_default()))
    })
}

fn gone_in(config: &Config, root: &Path) -> BTreeSet<String> {
    written(config)
        .filter(|(run, folder)| *run == PUSH_CHECK && is_gone(root, folder))
        .map(|(_, folder)| folder.to_owned())
        .collect()
}

fn without(
    commands: &mut Item,
    is_ours: &dyn Fn(&dyn TableLike, &str) -> bool,
    kept: &mut String,
) -> usize {
    if let Some(list) = commands.as_array_of_tables_mut() {
        let before = list.len();
        list.retain(|table| {
            let text = table.to_string() + &text_of(table.decor().suffix());
            let is_ours = is_ours(table, &text);
            if is_ours {
                kept.push_str(&notes_above(table));
            }
            !is_ours
        });
        return before - list.len();
    }
    let Some(list) = commands.as_array_mut() else {
        return 0;
    };
    let before = list.len();
    let mut at = 0;
    while let Some(value) = list.get(at) {
        let is_ours = value.as_inline_table().is_some_and(|table| {
            let mut bare = table.clone();
            bare.decor_mut().clear();
            is_ours(table, &bare.to_string())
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
            let end = if joined.contains('\n') { "\n" } else { "" };
            list.set_trailing(joined.trim_end().to_owned() + end);
        }
    }
    before - list.len()
}

fn take_from(hook: &mut Table, is_ours: &dyn Fn(&dyn TableLike, &str) -> bool) -> (usize, String) {
    let mut kept = String::new();
    let above = hook
        .key("commands")
        .map_or_default(|key| text_of(key.leaf_decor().prefix()));
    let Some(commands) = hook.get_mut("commands") else {
        return (0, kept);
    };
    let removed = without(commands, is_ours, &mut kept);
    let is_done = match &*commands {
        Item::ArrayOfTables(list) => list.is_empty(),
        Item::Value(Value::Array(list)) => {
            let around = above
                + &text_of(list.decor().prefix())
                + &text_of(list.decor().suffix())
                + &text_of(Some(list.trailing()));
            list.is_empty() && !around.contains('#')
        }
        _ => false,
    };
    if removed > 0 && is_done {
        drop(hook.remove("commands"));
    }
    (removed, kept)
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

pub(crate) fn remove(root: &Path, from: &Path) -> Result<bool> {
    let place = &place_of(root, from);
    let file = File::read(root)?;
    let change = file.edited(|document| {
        let mut kept;
        let Some(hooks) = document.get_mut("hooks").and_then(Item::as_table_mut) else {
            return Ok(());
        };
        kept = take_out(hooks, &|folder| folder == place);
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
            let why = if folder == place {
                "it has settings or comments of your own; delete it by hand".to_owned()
            } else if is_gone(root, folder) {
                format!("there is no project in {folder} any more; {ONCE_MOVED}")
            } else {
                format!("it belongs to the project in {}", shown(folder))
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
            ("CI=1 rasp ci", "ci"),
            ("FOO=1 rasp ci -j 4 --no-fail-fast", "ci"),
            ("rasp fmt {files}", "fmt"),
            ("npm test && rasp run ci", "ci"),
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
            ("echo rasp ci", "ci"),
            ("rasp ci || true", "ci"),
            ("rasp ci --plan", "ci"),
            ("rasp ci --affected", "ci"),
            ("rasp ci --config other.toml", "ci"),
            ("rasp ci; echo done", "ci"),
            ("rasp ci | tee log", "ci"),
            ("rasp ci & wait", "ci"),
            ("cd web && rasp ci", "ci"),
            ("echo \"a && rasp ci && b\"", "ci"),
            ("true && exit 0 && rasp ci", "ci"),
            ("! rasp ci", "ci"),
            ("rasp ci -h", "ci"),
            ("rasp lint docs", "lint"),
            ("rasp fmt", "lint"),
        ] {
            assert!(!does(command, verb), "{command}");
        }
    }
}
