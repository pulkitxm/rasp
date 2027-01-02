use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result};
use serde_json::Value as Json;

use super::{Files, Source, remove_source};

const SHOWN: usize = 10;
pub(super) const SKIPPED: &str = "skipped ";
const FORMATTED_BY_BIOME: [&str; 16] = [
    "js",
    "jsx",
    "mjs",
    "cjs",
    "ts",
    "tsx",
    "mts",
    "cts",
    "json",
    "jsonc",
    "jsonld",
    "webapp",
    "webmanifest",
    "css",
    "graphql",
    "gql",
];
const MARKUP_OF_BIOME: [&str; 5] = ["html", "htm", "vue", "svelte", "astro"];
const SWIFT_REPORTS: Proof = Proof::Run {
    args: &["lint", "--format", "json"],
    row: |row| {
        row.contains("\"rule\":\"swift-format/")
            .then(|| row.to_owned())
    },
};
const IN_A_DIFF: [char; 5] = ['+', '-', ' ', '@', '\\'];

#[derive(Debug, Clone, Copy)]
pub(crate) enum Proof {
    Run {
        args: &'static [&'static str],
        row: fn(&str) -> Option<String>,
    },
    Loads,
    Format,
    FormatBesidePrettier,
    Swift,
    #[cfg(feature = "js")]
    Scripts,
    #[cfg(feature = "js")]
    Biome,
}

#[derive(Debug)]
pub(crate) struct Move {
    pub(crate) source: Source,
    pub(crate) path: &'static [&'static str],
    pub(crate) beside: &'static [&'static str],
    pub(crate) table: toml::Table,
    pub(crate) native: Option<toml::Table>,
    pub(crate) proof: Proof,
    pub(crate) is_draft: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Moved {
    pub(crate) sources: Vec<Source>,
    pub(crate) notes: Vec<String>,
}

pub(crate) fn config_path(files: &Files) -> PathBuf {
    let name = crate::config::FILE_NAMES
        .into_iter()
        .find(|name| files.has(name))
        .unwrap_or(crate::config::FILE_NAMES[0]);
    files.path(name)
}

#[cfg(feature = "js")]
pub(super) fn table(files: &Files, path: &[&str]) -> Result<Option<toml::Table>> {
    let text = files.read(&config_path(files))?;
    let found = text.and_then(|text| at(&text, path));
    Ok(found.and_then(|found| found.as_table().cloned()))
}

#[cfg(feature = "js")]
fn with_native(text: String, native: &toml::Table, source: &mut Source) -> Result<String> {
    if native.is_empty() {
        return Ok(text);
    }
    super::native::merged(&text, native, source)
}

#[cfg(not(feature = "js"))]
fn with_native(text: String, _: &toml::Table, _: &mut Source) -> Result<String> {
    Ok(text)
}

fn at(text: &str, path: &[&str]) -> Option<toml::Value> {
    let mut current = toml::Value::Table(text.parse().ok()?);
    for key in path {
        current = current.as_table_mut()?.remove(*key)?;
    }
    Some(current)
}

fn already_there(existing: Option<&str>, path: &[&str], beside: &[&str]) -> toml::Table {
    let mut known = existing
        .and_then(|text| at(text, path))
        .and_then(|known| known.as_table().cloned())
        .unwrap_or_default();
    known.retain(|key, _| !beside.contains(&key));
    known
}

#[cfg(feature = "js")]
fn without_extra(mut known: toml::Table, moved: &toml::Table) -> toml::Table {
    let wanted = moved.get("rules").and_then(toml::Value::as_table);
    if let Some(rules) = known.get_mut("rules").and_then(toml::Value::as_table_mut) {
        rules.retain(|rule, level| {
            level.as_str() != Some("off") || wanted.is_some_and(|wanted| wanted.contains_key(rule))
        });
        if rules.is_empty() && wanted.is_none() {
            drop(known.remove("rules"));
        }
    }
    known
}

fn written(existing: Option<&str>, path: &[&str], table: toml::Table) -> Result<String> {
    let nested = path.iter().rev().fold(table, |table, key| {
        toml::Table::from_iter([((*key).to_owned(), toml::Value::Table(table))])
    });
    let added = toml::to_string_pretty(&nested).context("cannot write the settings as TOML")?;
    let text = match existing.map(str::trim_end) {
        Some(existing) if at(existing, path).is_some() => beside_others(existing, path, &added)?,
        Some(existing) if !existing.is_empty() => format!("{existing}\n\n{added}"),
        _ => added,
    };
    drop(crate::config::Config::parse(
        &text,
        Path::new(crate::config::FILE_NAMES[0]),
    )?);
    Ok(text)
}

fn beside_others(existing: &str, path: &[&str], added: &str) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = existing.parse()?;
    let mut more: toml_edit::DocumentMut = added.parse()?;
    let items: Vec<(String, toml_edit::Item)> = table_at(&mut more, path).map_or_default(|table| {
        table
            .iter()
            .map(|(key, item)| (key.to_owned(), item.clone()))
            .collect()
    });
    if let Some(table) = table_at(&mut doc, path) {
        for (key, mut item) in items {
            if let Some(table) = item.as_table_mut() {
                table.set_position(None);
            }
            drop(table.insert(&key, item));
        }
    }
    Ok(doc.to_string())
}

pub(super) fn table_at<'d>(
    doc: &'d mut toml_edit::DocumentMut,
    path: &[&str],
) -> Option<&'d mut dyn toml_edit::TableLike> {
    let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    for key in path {
        table = table.get_mut(key)?.as_table_like_mut()?;
    }
    Some(table)
}

pub(crate) fn apply(
    files: &mut Files,
    steps: Vec<Move>,
    dry_run: bool,
    remove_sources: bool,
) -> Result<Moved> {
    let mut moved = Moved::default();
    let mode = Mode {
        dry_run,
        remove_sources,
    };
    let mut open = BTreeSet::new();
    for step in steps {
        let place = step.path.join(".");
        let count = moved.sources.len();
        one(files, step, &mut moved, mode, &open)?;
        let mut added = moved.sources.iter().skip(count);
        if added.any(|source| !source.complete()) {
            _ = open.insert(place);
        }
    }
    Ok(moved)
}

#[derive(Debug, Clone, Copy)]
struct Mode {
    dry_run: bool,
    remove_sources: bool,
}

fn one(
    files: &mut Files,
    step: Move,
    moved: &mut Moved,
    mode: Mode,
    open: &BTreeSet<String>,
) -> Result<()> {
    let Mode {
        dry_run,
        remove_sources,
    } = mode;
    let Move {
        mut source,
        path,
        beside,
        table,
        native,
        proof,
        is_draft,
    } = step;
    let native = native.unwrap_or_default();
    if table.is_empty() && native.is_empty() && !source.complete() {
        moved.sources.push(source);
        return Ok(());
    }
    let config = config_path(files);
    let shown = files.shown(&config);
    let place = path.join(".");
    let existing = files.read(&config)?;
    let mut known = already_there(existing.as_deref(), path, beside);
    #[cfg(feature = "js")]
    if matches!(proof, Proof::Biome) {
        known = without_extra(known, &table);
    }
    let is_there = !known.is_empty();
    if is_there && known != table {
        source.imported.clear();
        source.lost(
            source.name.clone(),
            format!("{shown} already has a [{place}] table with other settings"),
        );
        moved.sources.push(source);
        return Ok(());
    }
    let text = match existing {
        Some(text) if is_there => Ok(text),
        existing => written(existing.as_deref(), path, table),
    };
    let text = text.and_then(|text| with_native(text, &native, &mut source));
    let text = match text {
        Ok(text) => text,
        Err(error) => {
            source.imported.clear();
            source.lost(source.name.clone(), format!("{error:#}"));
            moved.sources.push(source);
            return Ok(());
        }
    };
    let mut next = Files::new(&files.top);
    next.changed.clone_from(&files.changed);
    drop(next.read(&config)?);
    if !is_there || !native.is_empty() {
        next.write(config, text);
        next.format();
    }
    #[cfg(feature = "js")]
    let is_removed_here = !matches!(proof, Proof::Biome) || (dry_run && !open.contains("fmt"));
    #[cfg(not(feature = "js"))]
    let is_removed_here = true;
    let removal = source
        .removal
        .as_ref()
        .filter(|_| is_draft || (remove_sources && is_removed_here && source.complete()));
    let removed = removal
        .map(|removal| remove_source(&mut next, removal))
        .transpose()?
        .flatten();
    if dry_run {
        if !matches!(proof, Proof::Loads) {
            moved.notes.push(format!(
                "not proven in a dry run: whether {} finds the same with [{place}]",
                command_line(proof)
            ));
        }
        files.changed = next.changed;
        if !is_draft || !source.complete() {
            moved.sources.push(source);
        }
        return Ok(());
    }
    #[cfg(feature = "js")]
    if matches!(proof, Proof::Biome) {
        let is_removed = remove_sources && !open.contains("fmt");
        return settled(files, &next, source, moved, is_removed);
    }
    #[cfg(not(feature = "js"))]
    let _ = open;
    match prove(&next, proof)? {
        Verdict::Same(count) => {
            *files = Files::new(&next.top);
            moved.notes.push(proven(proof, &place, count));
            if is_draft && source.complete() {
                return Ok(());
            }
            moved.notes.extend(removed.filter(|_| !is_draft));
            if !is_draft && remove_sources && !source.complete() {
                moved.notes.push(kept(&source));
            }
        }
        Verdict::Other(lines) => {
            source.imported.clear();
            source.removal = None;
            source.lost(
                source.name.clone(),
                format!(
                    "{} would find something else, so {} stays in use and {shown} is unchanged",
                    command_line(proof),
                    source.name
                ),
            );
            moved.notes.extend(lines);
        }
    }
    moved.sources.push(source);
    Ok(())
}

fn proven(proof: Proof, place: &str, count: usize) -> String {
    if matches!(proof, Proof::Loads) {
        return format!("rasp reads [{place}], compare what `rasp lint` finds with the old tool");
    }
    let found = crate::style::plural(count, "finding");
    if matches!(proof, Proof::FormatBesidePrettier) {
        return format!(
            "`rasp fmt` finds the same with [{place}] as with the Biome config, and with the Prettier config for the files that Biome leaves alone: {found}"
        );
    }
    format!(
        "{} finds the same before and after [{place}]: {found}",
        command_line(proof)
    )
}

fn kept(source: &Source) -> String {
    let lost = source.skipped.iter().filter(|skip| skip.lost).count();
    format!(
        "kept {}: {} not imported",
        source.name,
        crate::style::plural(lost, "setting")
    )
}

#[cfg(feature = "js")]
fn settled(
    files: &mut Files,
    next: &Files,
    mut source: Source,
    moved: &mut Moved,
    is_removed: bool,
) -> Result<()> {
    let kept = next.originals()?;
    let settled = super::biome::settle(next, &config_path(next));
    *files = Files::new(&next.top);
    let settled = match settled {
        Ok(settled) => {
            kept.keep();
            settled
        }
        Err(error) => {
            kept.restore()?;
            source.imported.clear();
            source.removal = None;
            source.lost(
                source.name.clone(),
                format!("`rasp lint` fails with them, so nothing was written: {error:#}"),
            );
            moved.sources.push(source);
            return Ok(());
        }
    };
    moved.notes.extend(settled.notes);
    if let Some(why) = settled.unproven {
        source.lost("the proof", why);
    }
    if is_removed
        && source.complete()
        && let Some(removal) = &source.removal
    {
        moved.notes.extend(remove_source(files, removal)?);
        files.save()?;
        *files = Files::new(&next.top);
    }
    moved.sources.push(source);
    Ok(())
}

fn command_line(proof: Proof) -> String {
    match proof {
        Proof::Run { args, .. } => {
            let words: Vec<&str> = args
                .iter()
                .take_while(|word| !word.starts_with('-'))
                .copied()
                .collect();
            format!("`rasp {}`", words.join(" "))
        }
        Proof::Format | Proof::FormatBesidePrettier => "`rasp fmt`".to_owned(),
        Proof::Swift => "`rasp fmt` together with `rasp lint`".to_owned(),
        Proof::Loads => "`rasp lint`".to_owned(),
        #[cfg(feature = "js")]
        Proof::Scripts | Proof::Biome => "`rasp lint`".to_owned(),
    }
}

enum Verdict {
    Same(usize),
    Other(Vec<String>),
}

fn prove(next: &Files, proof: Proof) -> Result<Verdict> {
    let before = match findings_before(&next.top, proof) {
        Ok(found) => found,
        Err(error) => {
            return Ok(Verdict::Other(vec![format!(
                "  not proven: {} fails already before the move: {error:#}",
                command_line(proof)
            )]));
        }
    };
    let kept = next.originals()?;
    if let Err(error) = next.save_on_trial() {
        kept.restore()?;
        return Err(error);
    }
    let after = findings(&next.top, proof);
    match after {
        Ok(after) if after == before => {
            kept.keep();
            let skipped = before.iter().filter(|row| row.starts_with(SKIPPED));
            Ok(Verdict::Same(before.len() - skipped.count()))
        }
        Ok(after) => {
            kept.restore()?;
            let lines = |label: &str, found: &BTreeSet<String>, other: &BTreeSet<String>| {
                let only: Vec<&String> = found.difference(other).collect();
                let more = only.len().saturating_sub(SHOWN);
                let mut lines: Vec<String> = only
                    .into_iter()
                    .take(SHOWN)
                    .map(|row| format!("  only {label}: {row}"))
                    .collect();
                if more > 0 {
                    lines.push(format!("  only {label}: {more} more"));
                }
                lines
            };
            let mut found = lines("before", &before, &after);
            found.extend(lines("after", &after, &before));
            Ok(Verdict::Other(found))
        }
        Err(error) => {
            kept.restore()?;
            Ok(Verdict::Other(vec![format!(
                "  not proven: {} fails after the move: {error:#}",
                command_line(proof)
            )]))
        }
    }
}

fn findings_before(top: &Path, proof: Proof) -> Result<BTreeSet<String>> {
    if !matches!(proof, Proof::FormatBesidePrettier) {
        return findings(top, proof);
    }
    let biome = crate::fmt::BIOME_FILES
        .iter()
        .find(|name| top.join(name).is_file())
        .context("biome.json is gone")?;
    let settings = crate::fmt::biome_settings(&top.join(biome));
    let formats_markup = settings
        .as_ref()
        .and_then(|settings| settings.pointer("/html/formatter/enabled"))
        == Some(&Json::Bool(true));
    let is_of_biome = |row: &String| {
        let file = row.lines().next().unwrap_or_default();
        let extension = Path::new(file).extension().and_then(|it| it.to_str());
        extension.is_some_and(|it| {
            FORMATTED_BY_BIOME.contains(&it) || (formats_markup && MARKUP_OF_BIOME.contains(&it))
        })
    };
    let mut found = formatting(top, &["--config", biome])?;
    found.retain(is_of_biome);
    let others = formatting(top, &[])?;
    found.extend(others.into_iter().filter(|row| !is_of_biome(row)));
    Ok(found)
}

fn findings(top: &Path, proof: Proof) -> Result<BTreeSet<String>> {
    let (args, row) = match proof {
        Proof::Run { args, row } => (args, row),
        Proof::Loads => return Ok(BTreeSet::new()),
        Proof::Format | Proof::FormatBesidePrettier => return formatting(top, &[]),
        Proof::Swift => {
            let mut found = formatting(top, &[])?;
            found.extend(findings(top, SWIFT_REPORTS)?);
            return Ok(found);
        }
        #[cfg(feature = "js")]
        Proof::Scripts | Proof::Biome => {
            let report = serde_json::from_slice::<Json>(&crate::oxlint::report(top)?)?;
            let mut found = BTreeSet::new();
            rows(&report, "", |row| Some(row.to_owned()), &mut found);
            return Ok(found);
        }
    };
    let output = Command::new(std::env::current_exe()?)
        .args(args)
        .current_dir(top)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .output()
        .context("cannot start rasp again")?;
    let report = serde_json::from_slice::<Json>(&output.stdout).map_err(|_| {
        let said = String::from_utf8_lossy(&output.stderr);
        let first = said.lines().next().unwrap_or("no report").to_owned();
        anyhow::anyhow!(first)
    })?;
    let mut found = BTreeSet::new();
    rows(&report, "", row, &mut found);
    Ok(found)
}

fn names_an_old_config(name: &str) -> bool {
    name == "package.json"
        || crate::fmt::BIOME_FILES.contains(&name)
        || [".prettierrc", "prettier.config."]
            .iter()
            .any(|start| name.starts_with(start))
}

fn formatting(top: &Path, options: &[&str]) -> Result<BTreeSet<String>> {
    let output = Command::new(std::env::current_exe()?)
        .args(["fmt", "--diff"])
        .args(options)
        .current_dir(top)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .stdin(Stdio::null())
        .output()
        .context("cannot start rasp again")?;
    let said = String::from_utf8_lossy(&output.stdout);
    if output.status.code().is_none_or(|code| code > 1) && said.is_empty() {
        let error = String::from_utf8_lossy(&output.stderr);
        let first = error.lines().next().unwrap_or("no report").to_owned();
        anyhow::bail!(first);
    }
    let mut found = BTreeSet::new();
    let mut lines = said.lines().peekable();
    while let Some(line) = lines.next() {
        let Some(file) = line.strip_prefix("--- ") else {
            continue;
        };
        let file = file.strip_prefix("a/").unwrap_or(file).to_owned();
        let mut change = String::new();
        while let Some(line) =
            lines.next_if(|line| line.starts_with(IN_A_DIFF) && !line.starts_with("--- "))
        {
            change.push('\n');
            change.push_str(line);
        }
        let is_config = Path::new(&file).file_name().is_some_and(|name| {
            crate::config::names_a_file(name) || name.to_str().is_some_and(names_an_old_config)
        });
        if !is_config {
            _ = found.insert(format!("{file}{change}"));
        }
    }
    Ok(found)
}

fn rows(value: &Json, place: &str, row: fn(&str) -> Option<String>, found: &mut BTreeSet<String>) {
    match value {
        Json::Array(items) => found.extend(
            items
                .iter()
                .filter_map(|item| row(&format!("{place}{item}"))),
        ),
        Json::Object(fields) => {
            for (key, value) in fields {
                rows(value, &format!("{place}{key} "), row, found);
            }
        }
        _ => {}
    }
}
