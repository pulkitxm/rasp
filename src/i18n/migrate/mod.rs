mod code;
mod request;
mod settings;
mod value;

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::CstRootNode;
use serde_json::{Map, Value};

use self::code::Moved;
use self::request::Request;
use super::{MigrateArgs, discover, formats, generate};
use crate::migrate::Files;
use crate::style::{Style, plural, visible};

const LISTS: [&str; 3] = ["dependencies", "devDependencies", "peerDependencies"];

#[derive(Debug, Default)]
struct Found {
    settings: Map<String, Value>,
    request: Option<(PathBuf, Request)>,
    is_typed: bool,
    lost: BTreeSet<(String, usize, String)>,
    changed: usize,
}

pub(crate) fn run(args: &MigrateArgs) -> Result<ExitCode> {
    let root = std::env::current_dir()?.canonicalize()?;
    let mut files = Files::new(&root);
    let package = files.path("package.json");
    let text = files
        .read(&package)?
        .context("found no package.json here; run this in the folder of the Next.js app")?;
    if !lists_next_intl(&text)? {
        crate::footer::say("Found no next-intl in package.json");
        return Ok(ExitCode::SUCCESS);
    }
    let everything = discover::code_files(&root, &crate::config::Config::default())?;
    let mut found = Found::default();
    let resolver = crate::deadcode::js::resolver(false);
    for (path, rel) in &everything {
        let Some(text) = code_of(path) else {
            continue;
        };
        let moved = if code::concerns(&text) {
            code::moved(path, &text, &resolver)
        } else {
            None
        };
        match moved {
            Some(moved) => found.take(&mut files, path, rel, moved)?,
            None if text.contains("next-intl") => {
                let line = line_of(&text, "next-intl");
                let what = "`next-intl` is still named here".to_owned();
                _ = found.lost.insert((rel.clone(), line, what));
            }
            None => {}
        }
    }
    let config = settings::write(&root, &mut files, &mut found, &resolver)?;
    let is_free = !found.names_package(&files, &everything)?;
    if is_free {
        files.write(package.clone(), without_next_intl(&text)?);
    }
    let shown: BTreeSet<PathBuf> = files.changed_paths().map(Path::to_path_buf).collect();
    let generated = generate::generate(&root, &config, &mut files);
    let notes = match &generated {
        Ok(generated) => generated.notes.clone(),
        Err(error) => vec![format!("`rasp i18n generate` cannot run yet: {error:#}")],
    };
    let mut out = rasp_write::stdout().lock();
    if args.write {
        crate::keep::refuse_now(shown.iter())?;
        files.save()?;
        for name in shown.iter().map(|path| files.shown(path)) {
            writeln!(out, "{}", visible(&name))?;
        }
    } else {
        files.print_diff(&shown, &mut out)?;
    }
    found.print(&mut out, &notes)?;
    if let Ok(generated) = &generated {
        let verb = if args.write { "wrote" } else { "would write" };
        writeln!(
            out,
            "{verb} the typed texts to {}",
            visible(&generated.folder)
        )?;
    }
    if !is_free {
        writeln!(
            out,
            "kept next-intl in package.json, because code still imports it"
        )?;
    }
    let count = plural(found.changed, "file");
    let left = plural(found.lost.len() + notes.len(), "thing");
    crate::footer::say(if args.write {
        format!("Moved {count}, {left} to look at")
    } else {
        format!("Would move {count}, {left} to look at; add --write to do it")
    });
    Ok(ExitCode::SUCCESS)
}

fn code_of(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_str()?;
    let is_code = matches!(
        extension,
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "mts" | "cts" | "mdx"
    );
    is_code.then(|| formats::read_text(path).ok()).flatten()
}

fn line_of(text: &str, what: &str) -> usize {
    text.find(what)
        .map_or(1, |start| formats::line_at(text, start))
}

fn lists_next_intl(package: &str) -> Result<bool> {
    let json: Value = serde_json::from_str(package).context("invalid package.json")?;
    let mut lists = LISTS.iter().filter_map(|list| json.get(list));
    Ok(lists.any(|list| list.get("next-intl").is_some()))
}

fn without_next_intl(text: &str) -> Result<String> {
    let package =
        CstRootNode::parse(text, &ParseOptions::default()).context("invalid package.json")?;
    let object = package.object_value_or_set();
    for list in LISTS {
        if let Some(property) = object
            .object_value(list)
            .and_then(|list| list.get("next-intl"))
        {
            property.remove();
        }
    }
    Ok(package.to_string())
}

impl Found {
    fn take(&mut self, files: &mut Files, path: &Path, rel: &str, moved: Moved) -> Result<()> {
        let lost = moved.lost.into_iter();
        self.lost
            .extend(lost.map(|(line, what)| (rel.to_owned(), line, what)));
        self.is_typed |= moved.is_typed;
        for (name, value) in moved.settings {
            _ = self.settings.entry(name).or_insert(value);
        }
        if let Some(mut request) = moved.request {
            let lost = std::mem::take(&mut request.lost).into_iter();
            self.lost
                .extend(lost.map(|(line, what)| (rel.to_owned(), line, what)));
            self.request = Some((path.to_path_buf(), request));
        }
        if let Some(text) = moved.text {
            self.changed += 1;
            drop(files.read(path)?);
            if moved.is_empty {
                files.remove(path.to_path_buf());
            } else {
                files.write(path.to_path_buf(), text);
            }
        }
        Ok(())
    }

    fn names_package(&self, files: &Files, everything: &[(PathBuf, String)]) -> Result<bool> {
        for (path, _) in everything {
            if code_of(path).is_none() {
                continue;
            }
            let text = files.read(path)?.unwrap_or_default();
            let is_named = ["\"next-intl", "'next-intl"]
                .iter()
                .any(|start| text.contains(start));
            if is_named {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn print(&self, out: &mut impl std::io::Write, notes: &[String]) -> Result<()> {
        let style = Style::stdout();
        if self.lost.is_empty() && notes.is_empty() {
            return Ok(());
        }
        writeln!(out, "not moved, or different after the move:")?;
        for (rel, line, what) in &self.lost {
            writeln!(
                out,
                "  {} {}",
                style.yellow(&visible(&format!("{rel}:{line}"))),
                visible(what)
            )?;
        }
        for note in notes {
            writeln!(out, "  {}", visible(note))?;
        }
        Ok(())
    }
}
